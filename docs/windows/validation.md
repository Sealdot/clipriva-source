# Windows preview 1 validation and known issues

## Windows preview 1 package

The [x64 build](https://github.com/Sealdot/clipriva-source/actions/runs/52439507607)
used product commit [03115c4](https://github.com/Sealdot/clipriva-source/commit/03115c47d127613d1cb45bc142791192dbcf7bc4).
The release tag adds CI maintenance and documentation. It keeps the application code,
dependency locks and packaging scripts from that build. Verify the portable ZIP against
the SHA-256 in the [release notes](https://github.com/Sealdot/clipriva-source/releases/tag/v2.0.0-alpha.1-windows-preview.1).
A separate build on Windows produced different executable bytes. Only the tested CI ZIP
is covered by these results.

### Tests on the distributed ZIP

The [clipboard checks](https://github.com/Sealdot/clipriva-source/actions/runs/52441807304)
covered 32 cases, including first-copy handling, pause and resume, source exclusions,
delayed rendering and competing writes. The
[integration checks](https://github.com/Sealdot/clipriva-source/actions/runs/52442226409)
covered 12 cases, including Microsoft Pinyin on Windows Server 2022 and 2025.
An [ARM64 Windows 11 preflight](https://github.com/Sealdot/clipriva-source/actions/runs/52443520581/job/162232130262)
found a first-run setup window in front of the desktop. That job skipped the interactive
cases and contributes no passes to the Windows 11 desktop results.

The x64 package was also checked on a local Windows 11 x64 desktop with an
isolated, temporary app profile, a separate WebView2 profile and synthetic text.
This was an interactive desktop run. The hosted-only scripts remained unchanged.

| Action | Observed result |
| --- | --- |
| Pause, resume, open and quit from the tray | No copy made while paused entered history after resuming. Open returned to the original window. Quit closed both windows and exited with code 0. |
| Microsoft Pinyin | A real candidate selection committed Chinese text. Enter during composition kept search open, with no clipboard write or usage increase. Selection was verified from the committed text and active IME. The candidate panel itself was unavailable through UI Automation. |
| Switch applications | Quick Paste stayed hidden. Clipboard and usage were unchanged. |
| Click outside the popup | The separate test window received focus and Quick Paste stayed hidden. No clipboard write or usage increase occurred. |
| Escape | Quick Paste stayed hidden. Clipboard and usage were unchanged. |
| Restore with Enter | Two records filtered to one selected match. One Enter produced one matching clipboard write and one use on that item. The other item's usage stayed at zero. The popup stayed hidden and both row and event counts remained at two. |
| Lock Windows | A session event and a separate session state check confirmed the lock. Both app windows were still alive. Quick Paste was hidden on all 58 samples over more than four seconds. |

Capture was paused and the original clipboard was restored before the lock.
The application remained running until the final observation. A subsequent
cleanup check confirmed that the temporary profile and test processes were gone.

An initial automation attempt stopped before the tray action. Another stopped
before Enter because the driver could not confirm a unique result. The successful
runs verified the actual menu owner and the selected match before acting.
These checks cover one Windows 11 configuration. They do not establish
compatibility with every Windows build, input method or WebView2 version.

### Intermittent focus loss in a hosted test

In one [Windows Server 2022 run](https://github.com/Sealdot/clipriva-source/actions/runs/52439507607/job/162223956439),
Quick Paste closed after the test changed the search input through UI Automation
and before it pressed Enter. The same ZIP and test passed on
[three fresh machines](https://github.com/Sealdot/clipriva-source/actions/runs/52441355329)
and in the [original job on retry](https://github.com/Sealdot/clipriva-source/actions/runs/52439507607/job/162225639132).
The cause remains unknown. If the popup closes unexpectedly, reopen Quick Paste,
repeat the search and check the selection before pressing Enter.

## Repeatable tests

| Case | Evidence | Scope |
| --- | --- | --- |
| C01 | Rust fake + SQLite and React | Two captures, serialized Quick Paste results, Chinese substring, one selected ID, one write, no repeated read or simulated paste |
| C02 | Rust fake + SQLite | Consent, verified empty start, unavailable or ambiguous zero, pause and resume, stale probes, first change and duplicate polling |
| C03 | Rust fake + SQLite | Synthetic secret blocked before history, search and diagnostic export, content-free status |
| C04 | Rust fake + SQLite | Normalized exclusions, denied and unknown owners, skip notice and no owner saved on an allowed record |
| C05 | Rust fake + SQLite | Busy read retry, repeated polls, consecutive duplicate and supplementary Unicode |
| C06 | Temporary SQLite on disk and React | Chinese/space path, reopening, recycle, restore, clear, permanent deletion and both search paths |
| C07 | Rust fake and React | Registration failure is nonfatal, settings offer rebinding, old binding preserved on failure, Quick Paste remains available |

The search regression suite controls IPC completion order. It covers reopening with the
same or a cleared query, typing, clearing, history changes, pagination and late errors.
Row, icon and keyboard actions are unavailable until the current request succeeds.
A native input event after a programmatic value change must reach search even if React's
change tracker already saw the value. With only a DOM mutation and no event, the next
copy intent refreshes the query and cannot restore the previous selection. These are
synthetic DOM regressions. Recovery, composition and Escape use synthetic events. The package tests simulate
HTTP 503 and timeouts, recovery, permanent failures and corrupted notices or cache entries.

The native smoke test uses real Tauri, WebView2 and SQLite with isolated storage.
It cannot verify the shell tray, actual OS clipboard, process attribution, key conflicts,
IME interaction, long-running idle behavior, OS network policy or focus changes in a real
session. The disposable script covers selected OS cases. An unexecuted script is never
a pass. No real user clipboard or library is a test fixture.

## Hosted runner observations

On the e8b0cc2 candidate, hosted Server 2022 and 2025 exited with code 101 on the
private desktop launch. The same package in isolated mode acknowledged both windows
in their interactive VM sessions on ASCII and Chinese/space paths. The comparisons
do not identify the cause. Keep local private-desktop results separate from the
explicit hosted launch in [the build guide](build.md).

With the same candidate, the disposable scenario reached two active SQLite rows,
then timed out before Enter. The input value and focus alone did not establish a
successful search. A field edit, a React update, a completed query and accessible
restore actions are distinct checks. The revised test verifies the fixtures, the
two-to-one action transition, exact readback, usage and occurrence counts. A failed
or unexecuted driver remains unverified even if another path passes.

On c18d0cf one readback raced the Windows clipboard owner after Enter. The
disposable driver now waits for dismissal, then compares the exact text using
ordinal equality. Only an external error with CLIPBRD_E_CANT_OPEN (0x800401D0)
permits another read, up to six attempts. A different result, other exception or
timeout fails. Enter is never replayed. The database assertions are independent.

On fa435ad, the hosted isolated launches succeeded. The disposable checks stopped
**before input** on both Server images. In the instrumented comparison the quick
window already had a focused input and two actions. After a redundant UIA SetFocus,
foreground ownership changed and the top-level tree lost its descendants, while the
previously obtained document still reported two actions. This observation alone
cannot establish that the window hid, the data disappeared or either driver ran.

After native focus verification, the app emits the open event. React clears
the query, refreshes results and focuses the field on the next frame. Only the quick
window hides on focus loss. The test waits for that normal sequence. Each observation
checks the process, unique configured quick title, top-level handle, visibility and
foreground. It resolves the current search field, walks its raw ancestors back to that
handle, and counts actions in the live WebView document. It reconnects to the root
after enumeration and checks the same document and input identities before each
action. Disappearing elements invalidate the full observation during bounded waits.
Failures at an action stop the test. No control text, runtime IDs or handles are logged.
Use the stage, dispatch flags and counts to separate pre-input failures from later ones.

## Instance, focus and cleanup regressions

On 075432b, both hosted images passed the initial focus check and Unicode restore.
ValuePattern input was followed by a hidden window before Enter. The timing alone
does not identify the cause. The Windows runtime now distinguishes WebView focus
events from loss of the native foreground. A different or unknown foreground
dismisses Quick Paste. For a transfer inside the foreground window it rechecks
native keyboard focus after 80 ms.

On 1b9ab9c both input drivers restored the selected fixture. In a separate hosted
Windows 11 ARM64 compatibility run the popup stayed visible without ever confirming
foreground ownership. This did not exercise switching away after a successful open.
The Windows guard now starts with each open. It hides the WebView before showing
the host, requests the foreground at most once, then verifies the foreground, active
window and keyboard focus before revealing history. It can move focus from its
active host into the child. A visible popup keeps one pending check even if no blur
arrives. Close, Escape, restore and reopening invalidate previous checks. No timer
activates a top-level window. Isolated smoke skips this interactive path. Recheck
denied activation, both input drivers, lock screen and switching away separately
on fresh interactive VMs.

The same candidate could exit 101 on duplicate launch. Tauri 2.13.1 panics when its
setup hook returns an error. Reserve the original local profile before Tauri startup
and treat only a sharing violation on the exclusive lock as a duplicate. The Windows
tests use a separate test process and temporary directory. They cover repeated
contention, handle release on normal and abrupt exit, invalid paths, denied access
and skipping profile lookup in isolated mode. Normal launch also checks the database
and preferences before the event loop. No profile data or OS error text is printed.

The C06 action failure was intermittent. The old bulk confirmation shared its
accessible name with per-row actions. It now has its own name. Readiness checks
may reacquire a stale control before dispatch. Each action is sent once. A known
provider disappearance during dispatch is reported and requires independent proof
of the expected transition, including a clean process exit for each quit. Unexpected
errors or missing postconditions fail the test.

On 1b9ab9c, VM checks after restart observed zero active rows and three recycled
rows while the selected main window was in the background. The prior combined
check did not establish UI readiness or data loss. The dedicated driver now
verifies the unique process-owned main window, activation, current foreground
and loaded controls separately. It requires a visible empty heading or the same
text in a visible document range, disabled clear action, zero restore and confirm
actions, correct read-only counts and persisted settings. It then opens settings
and verifies a second clean exit. C07 uses persistent pending and saved UI states
plus the read-only preference and actual shortcut action. Its previous intermittent
timeout did not identify the failing control. Run both drivers again on each image.

## Empty baseline and restart observations

On c18d0cf, a hosted x64 compatibility run on Windows 11 ARM64 missed the
first copy with an initial sequence of zero. A prefilled comparison passed.
The fake port reproduces the dropped first change. Recheck a fresh empty VM,
an unavailable clipboard and a prefilled VM separately. Do not write anything
to manufacture a zero sequence. See the [baseline rules](../privacy/data-flow.md).

On cbf5db7 the fresh empty and prefilled cases passed in hosted testing. A
separate comparison held an earlier write open across opt-in or resume. Closing
alone advanced the sequence and caused one unwanted row and one occurrence in
all four runs on Server 2025 x64 and Windows 11 ARM64 running the x64 build.
With an unknown zero baseline, a poll between Empty and Set could also consume
an intermediate sequence and expose the first completed value.

Five fake-writer regressions reproduced the issue before the fix. They use
temporary SQLite files for enable, resume, startup, exclusion changes and
recovery from an unavailable zero. Require zero read attempts, rows and
occurrences for the skipped transaction. After one more copy and repeated
polls require one row, one occurrence, zero uses and no stored source. Reopen
the database and verify normal and quick search. Additional cases cover a
changing sample, completion between poll and open, ordinary contention with
an established baseline, stale requests, privacy filters and restoration.
Repeat the held-writer cases and both controls on fresh isolated VMs. The
synthetic tests cannot certify native writer timing.

One Server 2022 run stopped during the first history check on restart. Later
comparisons passed. The reported line alone cannot distinguish a visible page
error from a provider exception or establish data loss. In Tauri 2.13.1 setup
creates configured WebViews before the application hook registers Runtime.
The Windows state and search handlers now wait asynchronously for registration
when needed. The startup test queues both reads from both windows across two
initializations. This closes an ordering gap. The cause of the hosted failure
remains unconfirmed.

The UI withholds results until the first window acknowledgement succeeds.
Failures use fixed initialization, state, search or acknowledgement labels.
The VM driver distinguishes these from a missing UIA root or a provider error.
Only a stale element during observation permits reacquisition. Seeing a page
error fails the run even if the provider subsequently disconnects. Repeat the
full restart, foreground, empty history, recycle count, preferences and clean
exit checks on both hosted images with both query drivers.

## Delayed clipboard owners

Hosted checks of 79d2400 on Server 2025 x64 and Windows 11 ARM64 running the
x64 build found a difference while a synthetic owner handled WM_RENDERFORMAT.
Pausing alone allowed the first SetClipboardData to succeed. Resuming before
delivery or saving exclusions could produce error 1418 and require another
render. Those observations did not establish data loss or disclosure.

The Windows adapter tests use channels and in-memory SQLite. They model an
overlapping open whose close ends the original request. Before serialization,
pause alone passed and the resume, both exclusion and manual restore cases
needed two renders. Also check close ordering, failed open, a newer baseline
before the old result arrives and contention immediately after delivery.
Require a fresh sample before the next poll when available and keep an
unconfirmed boundary conservative.

Repeat on disposable VMs with synthetic text only. Hold the owner callback
until the requested policy is saved. Exercise pause alone, pause then resume,
and both matching and unrelated exclusions. Require the first delivery to
succeed, the second consumer to see the format with one render in total and
no old row or occurrence. The next allowed copy must yield one row and one
occurrence with zero uses and no stored source. Check that a competing manual
restore reports busy and only a later explicit retry writes once. The model
does not establish native callback behavior.

## Dependency and privacy review

The first native build failure was a missing MSVC linker. After providing the x64 C++ tools,
CRT libraries and SDK, the baseline exposed 11 Unix-only automation errors. Windows now
excludes the service and CLI. Both lockfiles were kept. The original Tauri build rejected
different API and clipboard plugin minor versions. The JS API now uses 2.13.0 with
Tauri 2.13.1 and the non-Windows Rust clipboard plugin is aligned at 2.4.2.
There is no version-check override in the build.

The original Rust lock had nine vulnerability entries with cargo-audit 0.22.2 and RustSec
snapshot 3efcfee55d810116c8a14adfd04077b56cf006b0. The targeted refresh updates
the bundled SQLite binding to rusqlite 0.41.1 with fallible_uint for existing checked
u64/usize conversions and libsqlite3-sys 0.39.1, plus affected Tauri dependencies,
serialization, URL handling and non-Windows Local Link dependencies. No SQL schema,
wire format or application secrets changed. Re-test Mac clipboard operations, migrations
and Local Link separately. No Windows result establishes Mac compatibility.

The first candidate still failed the repository's advisory review for RUSTSEC-2026-0543.
Removing the direct chrono dependency alone left an optional chrono entry in Cargo.lock
through tauri-utils and serde_with. Tauri 2.13.1 and tauri-build 2.8.1 select tauri-utils
2.11.1, which requests only serde_with macros without its default features. The lockfile
no longer contains chrono. The minimum Rust version rises to 1.92. The lock uses
cargo-platform 0.3.3 to stay within this floor. The validation toolchain stays at 1.97.1.

The existing time 0.3.54 crate now handles UTC parsing and arithmetic. Stored timestamps
remain RFC 3339 with three fractional digits and Z. Tests cover offsets, leap-day and
year boundaries, epoch milliseconds, retention recalculation on existing SQLite rows
and the separate recycle window. Diagnostic dates remain UTC. The Mac test suite adds
Local Link trust expiry and duration checks. Run those tests on macOS.

At the same RustSec snapshot the revised lock reports zero vulnerabilities and zero
warnings without changing the review script or adding exceptions. Recheck at release.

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
