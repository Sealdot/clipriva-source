"""Exercise the Rust advisory gate with isolated synthetic reports."""
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).with_name("review-rust-advisories.py")


class AdvisoryReview(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.folder = Path(tmp.name)
        self.report = self.folder / "rust-advisory-review.json"
        self.audit = {
            "database": {"advisory-count": 2},
            "vulnerabilities": {"count": 0, "found": False, "list": []},
            "warnings": {},
            "settings": {"ignore": []},
        }
        self.packages = [{"name": "example", "version": "1.0.0"}]
        self.errors = ""

    def run_gate(self, *, optimize=False):
        licenses = {"rust": {"packages": self.packages}, "target": "synthetic", "commit": "fixture"}
        for file, data in [("rust-audit.json", self.audit), ("dependency-licenses.json", licenses)]:
            (self.folder / file).write_text(json.dumps(data), encoding="utf-8")
        (self.folder / "rust-audit-errors.txt").write_text(self.errors, encoding="utf-8")
        flags = ["-O"] if optimize else []
        return subprocess.run(
            [sys.executable, "-B", *flags, SCRIPT, self.folder, self.folder],
            capture_output=True, text=True, check=False,
        )

    def blocked(self, *reasons, optimize=False):
        result = self.run_gate(optimize=optimize)
        self.assertNotEqual(result.returncode, 0)
        self.assertNotIn("Traceback", result.stderr)
        for reason in reasons:
            self.assertIn(reason, result.stderr)
        self.assertFalse(self.report.exists())

    def accepted(self):
        result = self.run_gate()
        self.assertEqual(result.returncode, 0, result.stderr)
        evidence = json.loads(self.report.read_text(encoding="utf-8"))
        self.assertTrue(evidence["complete"])
        self.assertEqual(evidence["ignored_advisories"], [])
        self.assertEqual(evidence["vulnerabilities"], 0)
        return evidence["warnings"]

    def test_clean_then_yanked_without_advisory_removes_stale_pass(self):
        self.assertEqual(self.accepted(), [])
        self.audit["warnings"] = {"yanked": [{
            "kind": "yanked", "package": {"name": "field-offset", "version": "0.3.6"},
            "advisory": None,
        }]}
        self.blocked("yanked", "field-offset@0.3.6")

    def test_yanked_with_reviewed_id_still_blocks_off_target(self):
        self.audit["warnings"] = {"yanked": [{
            "package": {"name": "synthetic", "version": "0.1.0"},
            "advisory": {"id": "RUSTSEC-2024-0370"},
        }]}
        self.blocked("yanked", "synthetic@0.1.0")

    def test_missing_advisory_or_id(self):
        for fields in [{}, {"advisory": None}, {"advisory": {}}, {"advisory": {"id": " "}}]:
            with self.subTest(fields=fields):
                self.audit["warnings"] = {"unmaintained": [{"package": self.packages[0], **fields}]}
                self.blocked("missing advisory ID", "example@1.0.0")

    def test_unknown_warning_kind_or_id(self):
        for kind, identifier in [("future", "RUSTSEC-2024-0370"), ("unmaintained", "RUSTSEC-9999-0001"),
                                 ("unsound", "RUSTSEC-9999-0002")]:
            with self.subTest(kind=kind):
                self.audit["warnings"] = {kind: [{"package": self.packages[0], "advisory": {"id": identifier}}]}
                self.blocked(kind, identifier, "example@1.0.0", optimize=True)

    def test_malformed_or_misclassified_warning(self):
        for findings in [None, {}, [None], [{}], [{"kind": "yanked", "package": self.packages[0],
                                                    "advisory": {"id": "RUSTSEC-2024-0370"}}]]:
            with self.subTest(findings=findings):
                self.audit["warnings"] = {"unmaintained": findings}
                self.blocked("unmaintained")

    def test_existing_decisions_and_reachability(self):
        reviewed = ["RUSTSEC-2024-0370", "RUSTSEC-2025-0081", "RUSTSEC-2025-0075",
                    "RUSTSEC-2025-0080", "RUSTSEC-2025-0100", "RUSTSEC-2025-0098"]
        glib = {"name": "glib", "version": "0.18.5"}
        self.audit["warnings"] = {
            "unmaintained": [{"package": self.packages[0], "advisory": {"id": item}} for item in reviewed],
            "unsound": [{"package": glib, "advisory": {"id": "RUSTSEC-2024-0429"}}],
        }
        decisions = self.accepted()
        self.assertEqual([item["advisory"] for item in decisions], reviewed + ["RUSTSEC-2024-0429"])
        self.assertEqual([item["reachable_on_runner_target"] for item in decisions], [True] * 6 + [False])
        self.packages.append(glib)
        self.blocked("unsound", "RUSTSEC-2024-0429", "glib@0.18.5", optimize=True)

    def test_vulnerabilities_and_registry_errors_always_block(self):
        for field, value in [("count", 1), ("found", True), ("list", [{}])]:
            with self.subTest(field=field):
                original = self.audit["vulnerabilities"][field]
                self.audit["vulnerabilities"][field] = value
                self.blocked("vulnerabilities", optimize=True)
                self.audit["vulnerabilities"][field] = original
        self.errors = "ERROR: registry timeout"
        self.blocked("incomplete", optimize=True)

    def test_ignored_advisories_block(self):
        self.audit["settings"]["ignore"] = ["RUSTSEC-9999-0001"]
        self.blocked("ignored")


if __name__ == "__main__":
    unittest.main()
