# Windows preview 1 validation and known issues

Public source baseline 01e3b08773bc1f305f8484830dc1609d0aeaf31b. Application version
2.0.0-alpha.1. The Windows candidate is a separate unsigned text-only preview. Final
commit, tool versions, counts and artifact digests belong to the external handoff for
that exact commit. Re-run [the build and release checklist](build.md) after merging.

## Repeatable tests

| Case | Evidence | Scope |
| --- | --- | --- |
| C01 | Rust fake + SQLite and React | Two captures, search by Chinese substring, Enter restores one selected ID, no repeated read or simulated paste |
| C02 | Rust fake + SQLite | Pre-consent, pending probe, pause, resume, next copy and unchanged baseline |
| C03 | Rust fake + SQLite | Synthetic secret blocked before history, search and diagnostic export, content-free status |
| C04 | Rust fake + SQLite | Normalized exclusions, denied and unknown owners, skip notice and no owner saved on an allowed record |
| C05 | Rust fake + SQLite | Busy read retry, repeated polls, consecutive duplicate and supplementary Unicode |
| C06 | Temporary SQLite on disk and React | Chinese/space path, reopening, recycle, restore, clear, permanent deletion and both search paths |
| C07 | Rust fake and React | Registration failure is nonfatal, settings offer rebinding, old binding preserved on failure, Quick Paste remains available |

The native smoke test uses real Tauri, WebView2 and SQLite with isolated storage.
It cannot verify the shell tray, actual OS clipboard, process attribution, key conflicts,
IME interaction, long-running idle behavior, OS network policy or focus changes in a real
session. The disposable script covers selected OS cases. An unexecuted script is never
a pass. No real user clipboard or library is a test fixture.

## Dependency and privacy review

The first native build failure was a missing MSVC linker. After providing the x64 C++ tools,
CRT libraries and SDK, the baseline exposed 11 Unix-only automation errors. Windows now
excludes the service and CLI. Both lockfiles were kept. The original Tauri build rejected
different API and clipboard plugin minor versions. The root JS API now shares the existing
2.12.3 resolution and the non-Windows Rust clipboard plugin is aligned at 2.4.2.
There is no version-check override in the build.

The original Rust lock had nine vulnerability entries with cargo-audit 0.22.2 and RustSec
snapshot 3efcfee55d810116c8a14adfd04077b56cf006b0. The targeted refresh updates
the bundled SQLite binding to rusqlite 0.41.1 with fallible_uint for existing checked
u64/usize conversions and libsqlite3-sys 0.39.1, plus affected Tauri dependencies,
serialization, URL handling and non-Windows Local Link dependencies. No SQL schema,
wire format or application secrets changed. Re-test Mac clipboard operations, migrations
and Local Link separately. No Windows result establishes Mac compatibility.

The refreshed lock reported zero vulnerability entries and three warnings at that snapshot.
The chrono 0.4.46 maintenance warning RUSTSEC-2026-0543 affects both targets. UTC timestamps
and expiry depend on it. Evaluate a maintained replacement with retention and migration tests.
The original review script treats new maintenance advisories as blocking until separately
reviewed. proc-macro-error and glib warnings are outside the Windows and ARM64 Mac graphs.
Do not claim a clean security gate from the vulnerability count alone. Review again at release.

[License metadata](../audit/sbom-license-review.md) includes build dependencies. The ZIP
also carries deduplicated license texts. For missing crate-level files the packager uses the
common workspace licenses for alloc-stdlib and tauri-plugin, MPL-2.0 text for selectors and
pinned upstream MIT text for webview2-rs. The static x64 loader must match the pinned
Microsoft NuGet package byte for byte. The app uses the existing project branding.
There is no signing material, updater or installer in the ZIP.

The [data-flow supplement](../privacy/data-flow.md) describes the opt-in boundary.
Known limitations include missed intermediate rapid changes, heuristic secret checks,
brokered or inaccessible owner names, unencrypted local storage, manual paste and
limited visible result sets. A profile already in use cannot be opened a second time.
See [the user guide](guide.md) for installation, updates, limits and removal.
