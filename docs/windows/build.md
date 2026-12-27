# Build and verify the Windows x64 preview

Target Windows 11 x64 with Microsoft Edge WebView2 Runtime. Use a **fresh** checkout of
the exact candidate with Git line ending conversion disabled, no .env files and no signing
material. The preview is a portable, unsigned ZIP. The existing macOS release scripts
and tags retain their original scope.

## Toolchain

- Node 24.15.0, pnpm 11.28.6 from tools/ci-pnpm, Rust 1.97.1 x86_64-pc-windows-msvc with
  rustfmt and clippy. Keep both application lockfiles and the CI bootstrap lock.
- Visual Studio 2022 C++ x64 tools and Windows SDK. Use a developer shell if they are not
  on PATH. Local validation used MSVC 14.44.35207, linker 14.44.35230 and SDK 10.0.26100.0.
- PowerShell 7.2 or newer and Python 3.11 or newer. Local packaging used Python 3.12.14
  with zlib 1.3.2. Rust standard library copyright notices must be installed with rustc.
- Online access for dependency setup and pinned license texts. No app runtime download.
  In CI start with a dedicated GitHub-hosted Windows VM. Install the pinned Node version,
  then run in a new PowerShell process from the repository root.

```powershell
$ErrorActionPreference = 'Stop'
rustup toolchain install 1.97.1-x86_64-pc-windows-msvc --profile minimal --component clippy,rustfmt
$job = Join-Path ([IO.Path]::GetTempPath()) ("ClipRiva 验收 " + [guid]::NewGuid())
$bootstrap = Join-Path $job 'pnpm'
New-Item -ItemType Directory -Path $bootstrap -Force | Out-Null
Copy-Item tools/ci-pnpm/package*.json $bootstrap
npm.cmd ci --prefix $bootstrap --ignore-scripts --registry=https://registry.npmjs.org
if ($LASTEXITCODE) { throw 'pnpm install failed' }
$env:PATH = "$bootstrap\node_modules\.bin;$env:PATH"
$env:TEMP = $env:TMP = $job
$dest = Join-Path $job 'release'
./scripts/windows/build.ps1 -Output $dest -RunChecks
$zip = Get-Item "$dest\*.zip"
$expected = (Get-Content "$($zip.FullName).sha256" -Raw).Split(' ')[0]
if ((Get-FileHash -LiteralPath $zip.FullName).Hash -ne $expected) { throw 'ZIP mismatch' }
$clean = Join-Path $job '解压 复验'
Expand-Archive -LiteralPath $zip.FullName -DestinationPath $clean
$exe = Join-Path $clean ClipRiva.exe
# Default on the local validation machine. For a dedicated hosted VM use
# the explicit VM command in step 2 below instead, chosen before launching.
./scripts/windows/smoke.ps1 -Exe $exe
git status --porcelain
```

The script runs frozen pnpm installation, locked Cargo fetch, optional full checks
(`pwsh -NoProfile -File scripts/windows/test_quick.ps1`, `pwsh -NoProfile -File scripts/windows/test_main.ps1`,
`python -B scripts/windows/test_package.py`,
`pnpm check`, locked Cargo check,
`pnpm lint:rust`, `pnpm test:rust`), target license review,
`pnpm tauri build --no-bundle --ci -- --locked` and packaging. Use two Cargo jobs.
It remaps project, Cargo and target paths, sets a fixed source epoch and passes /Brepro
to the linker. Use fresh absolute output and target directories. Build from the exact
commit in a clean checkout and verify the tracked and untracked status again afterwards.

The two pinned notice downloads use a 60-second socket timeout. HTTP 408, 429, 500,
502, 503, 504 and transient connection or timeout failures get at most three retries,
after 1, 2 and 4 seconds. The packager checks SHA-256 before atomically caching
the response and verifies cached bytes again before use. A mismatched digest,
permanent error or exhausted retry budget stops packaging. The tests mock all I/O
to the network. They never substitute mock licenses into the archive.

Only the ZIP, .zip.sha256 and .files.sha256 belong in release assets. **Never upload
build-cache**, target, raw package metadata, profiles, test databases, caches, logs or
credential material. The individual manifest uses UTF-8 without BOM, LF and a final LF,
with rows ordered by relative filename (ordinal). Each row is lowercase SHA-256,
two spaces, decimal byte length, two spaces, then the ZIP-relative filename. The ZIP
uses fixed 2025-01-01 00:00:00 entry times. Compare extracted files first across machines.
Compiler, SDK, Rust toolchain packaging, compression and OS differences can change bytes.

## Acceptance and release gates

1. Confirm the version with `node scripts/check-release-version.mjs`. Verify lockfile
   changes, all-platform and target licenses, `pnpm audit --prod`, the current RustSec
   database and the repository's redacted history review. The original macOS workflow
   remains mandatory for shared dependencies. See [scope and residual risks](validation.md).
2. Smoke-test the clean extraction with smoke.ps1. It creates a private desktop, never
   switches desktops and requires both windows to acknowledge a native status and SQLite
   search round trip. The dedicated smoke mode disables capture, writes, tray and hotkeys
   independently of desktop isolation. A different desktop alone shares clipboard resources.
   On a **fresh, dedicated GitHub-hosted Windows x64 VM only**, select the following
   path up front to launch in that VM's interactive session. It uses Process.Start
   instead of a private desktop, retains isolated mode and checks for a fresh profile.
   Neither path retries the other. Record failures separately. An early exit (including
   zero), missing ready window or failed test stop is a failure.

```powershell
pwsh -NoProfile -File scripts/windows/smoke.ps1 -Exe $exe -DisposableGitHubRunner
if ($LASTEXITCODE) { throw 'Hosted isolated startup failed' }
```

3. **Only on a disposable GitHub-hosted Windows VM with its own interactive session**,
   after the smoke process has exited, run the following in the same job. This replaces
   the VM clipboard, reserves a key, uses UI Automation and exercises keyboard input only
   while the test app owns the foreground. No key is sent to a paste target. The script
   refuses a pre-existing profile or app. A noninteractive runner, unresponsive accessibility
   tree or failed focus check is an incomplete test. Never relax the guards on a user machine.

```powershell
pwsh -NoProfile -STA -File scripts/windows/disposable.ps1 -Exe $exe -DisposableGitHubRunner
if ($LASTEXITCODE) { throw 'Disposable integration incomplete' }
```

   The default driver sends only the fixed Unicode search fixture to the focused search
   input. In a **second fresh job**, append `-QueryDriver ValuePattern` to the disposable
   command to exercise the original UI Automation edit. Both drivers require two live
   actions, one match after filtering, focused Enter, exact clipboard readback, one use
   and no extra occurrence. There is no fallback between drivers. Compare the stage,
   input, focus, clear action, region, load/error and button counts without logging text.
   A passing Unicode test cannot certify the ValuePattern path or a Chinese IME.
   Run both drivers on each target image, one clean VM per combination. Keep
   `hosted.ps1`, `quick-check.ps1` and `main-check.ps1` next to the driver. The synthetic
   `test_quick.ps1` uses no desktop, keyboard or clipboard. It checks the decision
   to allow input and rejects stale, detached, hidden or unfocused controls.
   The noninteractive `test_main.ps1` covers unique actions and provider disconnects.
   The VM driver checks a second launch before consent. Require exit code 0, the
   original instance still in front, and no extra process. After restoring, check
   popup dismissal. C06 requires three recycled records and an empty active history
   before and after restart. Any failed stage invalidates the run.

   The opted-in driver can activate its own uniquely identified main window. If
   a normal foreground request is denied, it may move the VM pointer and click
   that window's title bar once, only after verifying ownership, visibility,
   the window under the pointer and a native title-bar hit. An ambiguous target
   fails the run. No activation fallback applies to the Quick Paste window.
   C07 checks the conflict, focused selector, pending choice, saved binding,
   return to history and actual shortcut opening. A transient toast cannot pass it.

4. On a disposable Windows 11 session also check the tray open, pause, resume and exit
   actions, key conflict messages, IME composition, brokered owner exclusions, offline
   startup, renderer permissions, repeat launches and shutdown. Check dismissal on
   switching applications, clicking outside, locking the session, Escape and restoration. Record only counts and
   outcomes. Never export fixture contents in evidence.
5. After independent review, retest the actual merge and downloaded package. Preserve Mac
   links, mark Windows as an unsigned prerelease with an independent tag, publish hashes
   and describe only completed tests. The owner controls promotion. These scripts never
   sign, tag, push, upload or change repository metadata.
