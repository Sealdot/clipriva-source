#!/usr/bin/env python3
"""Fail new/unreviewed advisory findings, including target-reachable unsoundness."""
import json
from pathlib import Path
import sys


REVIEWED_MAINTENANCE = {
    "RUSTSEC-2024-0370", "RUSTSEC-2025-0081", "RUSTSEC-2025-0075",
    "RUSTSEC-2025-0080", "RUSTSEC-2025-0100", "RUSTSEC-2025-0098",
}


def review_warning(kind, finding, reachable):
    if not isinstance(finding, dict) or finding.get("kind", kind) != kind:
        raise ValueError(f"invalid {kind} warning record")
    package = finding.get("package")
    if not isinstance(package, dict) or not all(
        isinstance(package.get(key), str) and package[key].strip() for key in ("name", "version")
    ):
        raise ValueError(f"invalid package in {kind} warning")
    name, version = package["name"], package["version"]
    label = f"{kind} {name}@{version}"
    # Registry withdrawals have no RustSec ID and apply to the entire lock.
    if kind == "yanked":
        raise ValueError(f"{label} requires a lockfile update")
    advisory = finding.get("advisory")
    identifier = advisory.get("id") if isinstance(advisory, dict) else None
    if not isinstance(identifier, str) or not identifier.strip():
        raise ValueError(f"{label} has a missing advisory ID")

    present = (name, version) in reachable
    if kind == "unmaintained" and identifier in REVIEWED_MAINTENANCE:
        decision = "Reviewed transitive maintenance risk; no patched version in advisory. Track upstream; frozen source preview only."
    elif kind == "unsound" and identifier == "RUSTSEC-2024-0429" and not present:
        decision = "glib 0.18.5 is absent from the macOS target graph; unsupported Linux GTK graph only. Linux use requires remediation."
    else:
        raise ValueError(f"unapproved {label} ({identifier}, target reachable={present})")
    return {"advisory": identifier, "package": name, "version": version, "kind": kind,
            "reachable_on_runner_target": present, "decision": decision}


def main():
    folder = Path(sys.argv[1])
    raw = Path(sys.argv[2])
    output = folder / "rust-advisory-review.json"
    # A failed rerun must not leave earlier success evidence in place.
    output.unlink(missing_ok=True)
    audit = json.loads((raw / "rust-audit.json").read_text(encoding="utf-8-sig"))
    licenses = json.loads((folder / "dependency-licenses.json").read_text(encoding="utf-8-sig"))
    reachable = {(p["name"], p["version"]) for p in licenses["rust"]["packages"]}
    vulnerabilities = audit["vulnerabilities"]
    if (vulnerabilities["count"] != 0 or vulnerabilities["found"] is not False
            or vulnerabilities.get("list", []) != []):
        raise ValueError("audit reports vulnerabilities or inconsistent findings")
    if audit.get("settings", {}).get("ignore", []) != []:
        raise ValueError("audit contains ignored advisories")
    # cargo-audit can return success despite registry timeouts. Incomplete is not a pass.
    if "error:" in (raw / "rust-audit-errors.txt").read_text(encoding="utf-8-sig").lower():
        raise ValueError("incomplete cargo-audit run, check registry errors")
    decisions = []
    if not isinstance(audit["warnings"], dict):
        raise ValueError("invalid warnings collection")
    for kind, findings in audit["warnings"].items():
        if not isinstance(findings, list):
            raise ValueError(f"invalid {kind} findings")
        for finding in findings:
            decisions.append(review_warning(kind, finding, reachable))
    result = {"commit": licenses["commit"], "target": licenses["target"], "database": audit["database"],
              "vulnerabilities": 0, "warnings": decisions, "ignored_advisories": [], "complete": True}
    output.write_text(json.dumps(result, indent=2) + "\n", encoding="utf-8")
    print("RustSec: zero vulnerability entries;", len(decisions), "explicitly reviewed warnings; no ignored advisories")


if __name__ == "__main__":
    try:
        main()
    except (ValueError, KeyError, TypeError, AttributeError, OSError) as error:
        raise SystemExit(f"RustSec review blocked: {error}") from None
