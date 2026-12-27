"""Create an allow-listed portable ZIP from a locked Windows build (Python 3.11+)."""
import argparse
import io
import json
import os
import re
import subprocess
import time
import zipfile
from hashlib import sha256
from pathlib import Path
from tempfile import NamedTemporaryFile
from urllib.error import HTTPError, URLError
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[2]
NAME = "ClipRiva-2.0.0-alpha.1-windows-preview.1-win-x64"
SDK = "https://api.nuget.org/v3-flatcontainer/microsoft.web.webview2/1.0.3800.47/microsoft.web.webview2.1.0.3800.47.nupkg"
BINDINGS = "https://raw.githubusercontent.com/wravery/webview2-rs/edc2caf886175ccaebe86078c9cfe1ae2a187328/LICENSE"


def digest(data):
    return sha256(data).hexdigest()


def download_notice(url):
    # Only transient transport failures merit a retry. Never change origins
    # or treat a digest mismatch as a network problem.
    for attempt in range(4):
        try:
            with urlopen(url, timeout=60) as response:
                return response.read()
        except HTTPError as exc:
            exc.close()
            if exc.code not in (408, 429, 500, 502, 503, 504) or attempt == 3:
                raise
        except URLError as exc:
            if not isinstance(exc.reason, (TimeoutError, ConnectionError)) or attempt == 3:
                raise
        except (TimeoutError, ConnectionError):
            if attempt == 3:
                raise
        time.sleep(2 ** attempt)


def fetch(cache, url, expected):
    path = cache / expected
    if not path.exists():
        data = download_notice(url)
        if digest(data) != expected:
            raise ValueError("Notice source digest mismatch")
        tmp = NamedTemporaryFile(dir=cache, delete=False)
        pending = Path(tmp.name)
        try:
            with tmp:
                tmp.write(data)
            pending.replace(path)
        finally:
            pending.unlink(missing_ok=True)
    data = path.read_bytes()
    if digest(data) != expected:
        raise ValueError("Notice cache digest mismatch")
    return data


def utf8(value):
    return (value.replace("\r\n", "\n").replace("\r", "\n").rstrip() + "\n").encode()


def license_files(folder):
    return [p for p in sorted(folder.iterdir(), key=lambda p: p.name)
            if p.is_file() and re.match(r"^(LICEN[CS]E|COPYING|NOTICE|COPYRIGHT|UNLICENSE)", p.name, re.I)]


def notices(meta, cache):
    # Metadata is already platform filtered. Conservatively include build dependencies.
    items = [p for p in meta["packages"] if p["source"]]
    roots = {p["name"]: Path(p["manifest_path"]).parent for p in items}
    if {"mdns-sd", "snow", "tauri-plugin-clipboard-manager", "tauri-plugin-autostart"} & roots.keys():
        raise ValueError("Unexpected Windows dependency")
    licenses = {}
    lines = ["ClipRiva Windows preview", "Conservative Windows target inventory including build tools.",
             "Unmodified MPL components are available as source at the listed crates.io URLs.",
             "SQLite (bundled by libsqlite3-sys) is public domain: https://sqlite.org/copyright.html",
             "Rust standard library notices accompany this file. WebView2 Runtime is a system prerequisite.", ""]

    def add(title, texts):
        if not texts:
            raise ValueError("Missing redistribution text for " + title)
        refs = []
        for text in texts:
            body = utf8(text).decode()
            label = digest(body.encode())[:16]
            if label in licenses and licenses[label] != body:
                raise ValueError("Duplicate notice identifier")
            licenses[label] = body
            refs.append(label)
        lines.append(title + " | " + " ".join(refs))

    def bodies(folder):
        return [p.read_text(encoding="utf-8-sig") for p in license_files(folder)]

    # These workspace subcrates omit a file included at their upstream root.
    common = fetch(cache, BINDINGS, "0dcf41516e608bbcb6cdc5229feb7b86fe4a643b85e7df251133c93408fdac73").decode()
    fallback = {"alloc-stdlib": "alloc-no-stdlib", "selectors": "cssparser", "tauri-plugin": "tauri"}
    for p in sorted(items, key=lambda p: (p["name"], p["version"])):
        name, version = p["name"], p["version"]
        files = bodies(Path(p["manifest_path"]).parent)
        if not files and name in fallback:
            files = bodies(roots[fallback[name]])
        if not files and name in {"webview2-com", "webview2-com-macros", "webview2-com-sys"}:
            files = [common]
        add(f"{name} {version} | {p['license']} | https://crates.io/api/v1/crates/{name}/{version}/download", files)

    nodes = ROOT / "node_modules"
    for name in ("@tauri-apps/api", "lucide-react", "react", "react-dom", "scheduler"):
        folder = nodes / name
        if name == "scheduler":
            folder = (nodes / "react-dom").resolve().parent / name
        package = json.loads((folder / "package.json").read_bytes())
        add(f"{name} {package['version']} | {package['license']}", bodies(folder))

    sdk = fetch(cache, SDK, "56c9f26bdd07916a2d1949fb58a5c7e434dfa1173577dca879206050c4e718db")
    with zipfile.ZipFile(io.BytesIO(sdk)) as archive:
        loader = archive.read("build/native/x64/WebView2LoaderStatic.lib")
        if loader != (roots["webview2-com-sys"] / "x64/WebView2LoaderStatic.lib").read_bytes():
            raise ValueError("Re-review WebView2 loader")
        add("Microsoft.Web.WebView2 1.0.3800.47 (static x64 loader)",
            [archive.read(name).decode("utf-8-sig") for name in ("LICENSE.txt", "NOTICE.txt")])
    for key, body in licenses.items():
        lines.extend(["", "=== " + key + " ===", body])
    return utf8("\n".join(lines))


def main():
    parser = argparse.ArgumentParser()
    for name in ("exe", "output", "metadata", "cache"):
        parser.add_argument("--" + name, type=Path, required=True)
    args = parser.parse_args()
    args.cache.mkdir(exist_ok=True, parents=True)
    args.output.mkdir(exist_ok=True, parents=True)
    archive = args.output / (NAME + ".zip")
    rust = Path(subprocess.check_output(["rustc", "--print", "sysroot"], text=True).strip())
    files = {name: utf8((ROOT / name).read_text(encoding="utf-8")) for name in
             ("LICENSE", "NOTICE", "THIRD_PARTY_NOTICES.md", "TRADEMARK.md")}
    files["ClipRiva.exe"] = args.exe.read_bytes()
    files["README.md"] = utf8((ROOT / "docs/windows/guide.md").read_text(encoding="utf-8"))
    files["DEPENDENCIES.txt"] = notices(json.loads(args.metadata.read_bytes()), args.cache)
    files["RUST-COPYRIGHT.html"] = utf8((rust / "share/doc/rust/COPYRIGHT-library.html").read_text(encoding="utf-8"))
    for data in files.values():
        for path in [str(ROOT), str(Path.home()), os.getenv("CARGO_HOME"), str(args.output)]:
            if path and any(p.encode(enc) in data for p in (path, path.replace("\\", "/")) for enc in ("utf-8", "utf-16-le")):
                raise ValueError("Local path found in payload")
    manifest = []
    with zipfile.ZipFile(archive, "x", zipfile.ZIP_DEFLATED, compresslevel=9) as out:
        for name, data in sorted(files.items()):
            info = zipfile.ZipInfo(name, (2025, 1, 1, 0, 0, 0))
            info.create_system = 0
            info.external_attr = 0x20
            out.writestr(info, data, zipfile.ZIP_DEFLATED, compresslevel=9)
            manifest.append(f"{digest(data)}  {len(data)}  {name}")
    with zipfile.ZipFile(archive) as check:
        if check.namelist() != sorted(files) or any(check.read(k) != v for k, v in files.items()):
            raise ValueError("ZIP verification failed")
    archive.with_suffix(".files.sha256").write_bytes(utf8("\n".join(manifest)))
    checksum = digest(archive.read_bytes())
    archive.with_suffix(".zip.sha256").write_bytes(utf8(f"{checksum}  {archive.name}"))
    print(archive.name, checksum)


if __name__ == "__main__":
    main()
