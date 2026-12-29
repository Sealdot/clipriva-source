# Dependency and license inventory

The 2026-12-29 [development dependency review](sbom-license-review.md#development-dependencies-2026-12-29)
updates Vite to 8.4.6 and refreshes the locked test dependencies undici and parse5.
All eight production Node packages retain their versions. The dated reviews below
describe the graphs at the time of each review.

Windows preview 1 uses Tauri 2.13.1, tauri-build 2.8.1, JS API 2.13.0 and time 0.3.54.
These changes remove chrono from the lockfile as well as the active graphs.
The minimum Rust version is 1.92. Validation uses the existing pinned Rust 1.97.1.
See [the Windows review](../windows/validation.md) for the lockfile changes.
mdns-sd, snow, subtle, tokio, x25519-dalek, zeroize, the clipboard plugin and autostart
are no longer direct Windows dependencies. Some libraries, including tokio, remain transitive.
Windows has no changes to macOS-specific Objective-C or Keychain dependencies.

Remaining-PR update (2026-10-16): Tauri 2.12.1 / build tooling 2.7.1, global-shortcut
2.4.0, mdns-sd 0.21.5, sha2 0.11.0, x25519-dalek 3.0.0 and tokio 1.53.2. The runtime
and plugin graph requires Rust 1.90; validation remains pinned to 1.97.1. See the
[compatibility review and fresh evidence](remaining-prs-review-2026-10-16.md).

PRs #17–#22 review (2026-10-16): five direct npm dependencies update as listed below;
Rust dependencies are unchanged. See the [combined review and fresh component evidence](dependency-prs-17-22-review-2026-10-16.md).

JSDOM update (2026-10-09, PR #11): the development/test environment resolves to 30.1.2
(MIT) with its updated DOM/CSS/HTTP graph. Node is pinned to 24.15.0 to satisfy its engine
requirements. See the [fresh license, runtime and security review](jsdom-30.1.2-review-2026-10-09.md).

Vitest update (2026-10-09, PR #9): the development/test runner now resolves to 5.0.3
(MIT) with its updated test-tool graph. See the [migration review, fresh license evidence
and remaining security findings](vitest-5.0.3-review-2026-10-09.md).

React Testing Library update (2026-10-09, PR #13): the development/test dependency now
resolves to 16.3.3 (MIT). No peer or transitive dependency version changes. See the
[fresh Node/Rust license review and security findings](react-testing-library-16.3.3-review-2026-10-09.md).

Vite update (2026-10-09, PR #14): Vite resolves to 8.3.2 with the updated Rolldown/build
graph. See the [fresh component review and recorded security findings](vite-8.3.2-review-2026-10-09.md).

Tauri CLI update (2026-10-09, PR #12): the development/build CLI now resolves to 2.12.1.
Its 11 platform packages update to the same version; no direct application or Rust dependency
changes. See the [fresh license review and scope](tauri-cli-2.12.1-review-2026-10-09.md).

Public source preview (2026-10-08): no direct product dependency or resolved version changes.
Manifest changes add project license metadata only. `cargo-audit` 0.22.2 (MIT OR Apache-2.0)
and RustSec advisory data (CC0-1.0) are downloaded CI tooling, not product dependencies.
See [the public preview record](source-public-preview-2026-10-08.md).

- **Assessment date:** 2026-08-12
- **Scope:** direct dependencies resolved by `pnpm-lock.yaml` and `src-tauri/Cargo.lock`. The lock
  files remain the authoritative transitive dependency set. This inventory is not legal advice.

## Node.js dependencies

| Dependency | Version | Purpose | License | Direct | Risk |
| --- | --- | --- | --- | --- | --- |
| `@tanstack/react-query` | 5.101.4 | Frontend query/cache state | MIT | Yes | Low |
| `@tauri-apps/api` | 2.13.0 | Typed frontend access to Tauri | Apache-2.0 OR MIT | Yes | Low |
| `@tauri-apps/plugin-clipboard-manager` | 2.4.2 | Clipboard plugin bindings | MIT OR Apache-2.0 | Yes | Low |
| `lucide-react` | 1.55.0 | UI icons | ISC; Feather-derived icons retain MIT notices | Yes | Low |
| `react` | 19.2.8 | UI runtime | MIT | Yes | Low |
| `react-dom` | 19.2.8 | Browser rendering | MIT | Yes | Low |
| `@biomejs/biome` | 2.5.5 | Format/lint checks | MIT OR Apache-2.0 | Yes, development | Low |
| `@tauri-apps/cli` | 2.12.1 | Tauri development/build CLI | Apache-2.0 OR MIT | Yes, development | Low |
| `@testing-library/jest-dom` | 7.0.1 | DOM test assertions | MIT | Yes, development | Low |
| `@testing-library/react` | 16.3.3 | React component tests | MIT | Yes, development | Low |
| `@types/node` | 26.6.5 | Node.js types | MIT | Yes, development | Low |
| `@types/react` | 19.2.17 | React types | MIT | Yes, development | Low |
| `@types/react-dom` | 19.2.3 | React DOM types | MIT | Yes, development | Low |
| `@vitejs/plugin-react` | 6.0.4 | Vite React integration | MIT | Yes, development | Low |
| `jsdom` | 30.1.2 | Browser-like test environment | MIT | Yes, development | Low |
| `typescript` | 7.0.2 | Type checking | Apache-2.0 | Yes, development | Low |
| `vite` | 8.4.6 | Frontend development/build | MIT | Yes, development | Low |
| `vitest` | 5.0.4 | Test runner | MIT | Yes, development | Low |
| `pnpm` | 11.28.6 | Isolated integrity-locked CI package-manager bootstrap; replaces vulnerable 11.9.0 tool pin | MIT | Yes, CI tooling only | Low; separately locked in tools/ci-pnpm/package-lock.json, not shipped |

## Rust dependencies

| Dependency | Version | Purpose | License | Direct | Risk |
| --- | --- | --- | --- | --- | --- |
| `block2` | 0.6.2 | Own the copied Objective-C block used by the macOS Network.framework Local Link path monitor callback | MIT | Yes, macOS | Low; already present in the locked transitive graph, now explicit because production code uses its API directly |
| `mdns-sd` | 0.21.5 | Native allow-listed Bonjour/mDNS discovery for explicitly enabled Local Link | Apache-2.0 OR MIT | Yes | Medium; network-boundary code, default-off Preview/Alpha and real-Mac gate required |
| `objc2` | 0.6.4 | macOS Objective-C bindings | MIT | Yes, macOS | Low |
| `objc2-app-kit` | 0.3.2 | macOS AppKit bindings | MIT | Yes, macOS | Low |
| `objc2-foundation` | 0.3.2 | macOS Foundation bindings | MIT | Yes, macOS | Low |
| `objc2-vision` | 0.3.2 | Manual local image-text extraction through macOS Vision | Zlib OR Apache-2.0 OR MIT | Yes, macOS | Low; system-framework binding only, no remote model, network route or new permission |
| `dirs` | 7.0.0 | Resolve the same Windows local profile as Tauri before window creation | MIT OR Apache-2.0 | Yes, Windows only | Low, already locked through Tauri |
| `rusqlite` | 0.41.1 | SQLite persistence | MIT | Yes | Low |
| `serde` | 1.0.230 | Serialization | MIT OR Apache-2.0 | Yes | Low |
| `serde_json` | 1.0.157 | JSON serialization | MIT OR Apache-2.0 | Yes | Low |
| `sha2` | 0.11.0 | Content hashing | MIT OR Apache-2.0 | Yes | Low |
| `snow` | 0.10.3 | Noise XX handshake and encrypted framing for explicitly paired Local Link peers | Apache-2.0 OR MIT | Yes | Medium; security-critical protocol code, loopback is not real-Mac evidence |
| `subtle` | 2.6.1 | Constant-time comparison for identity/fingerprint validation | BSD-3-Clause | Yes | Medium; security-sensitive comparison primitive |
| `tauri` | 2.13.1 | Desktop runtime | MIT OR Apache-2.0 | Yes | Low |
| `tauri-build` | 2.8.1 | Tauri build integration | MIT OR Apache-2.0 | Yes, build | Low |
| `tauri-plugin-autostart` | 2.5.1 | Optional launch-at-login | MIT OR Apache-2.0 | Yes | Low |
| `tauri-plugin-clipboard-manager` | 2.4.2 | Native clipboard integration | MIT OR Apache-2.0 | Yes | Low |
| `tauri-plugin-global-shortcut` | 2.4.0 | Global shortcut support | MIT OR Apache-2.0 | Yes | Low |
| `thiserror` | 2.0.24 | Error definitions | MIT OR Apache-2.0 | Yes | Low |
| `time` | 0.3.54 | UTC storage, expiry and Local Link timestamps | MIT OR Apache-2.0 | Yes | Existing locked crate, UTC compatibility tested |
| `tokio` | 1.54.2 | Async runtime | MIT | Yes | Low |
| `uuid` | 1.24.0 | Local identifiers | MIT OR Apache-2.0 | Yes | Low |
| `windows-sys` | 0.61.2 | Win32 text clipboard, owner query, memory handles and popup focus checks | MIT OR Apache-2.0 | Yes, Windows only | Sensitive native I/O, isolated adapter and no raw web permission |
| `x25519-dalek` | 3.0.0 | X25519 static-key generation and public-key derivation for the candidate identity | BSD-3-Clause | Yes | Medium; security-critical identity primitive |
| `zeroize` | 1.9.0 | Clear owned Local Link identity and pending-plaintext buffers on drop | Apache-2.0 OR MIT | Yes | Medium; best-effort secret-buffer hygiene, not a platform memory guarantee |
| `security-framework` | 3.7.0 | Store the versioned Local Link identity in macOS Keychain | MIT OR Apache-2.0 | Yes, macOS | Medium; OS credential-store lifecycle and accessibility require real-Mac review |

## Other materials and unresolved checks

| Item | Status | Risk | Required follow-up |
| --- | --- | --- | --- |
| SQLite | Bundled through `rusqlite`; no separately committed binary found | Low | Keep its license notice in the final third-party review. |
| macOS frameworks | Used through Tauri/Objective-C bindings; not committed to this repository | Low | Validate distribution obligations during signed-release preparation. |
| Application icons and screenshots | Stored in `src-tauri/icons/`, `assets/`, and `docs/assets/`; confirmed by Sealdot404 as self-owned, Codex-assisted, and human-reviewed | Low | Reconfirm the provenance of every new asset; the brand policy controls name/logo use. |
| Fonts, illustrations, audio, copied external code | No separate third-party asset declaration found | Medium | Require provenance review before public release; do not assume a future asset is redistributable. |
| Transitive Node/Rust dependencies | Locked but not individually listed in this direct-dependency inventory | Medium | Run a full SBOM/license scan in the release environment before public release. |

No direct dependency has a GPL, AGPL, SSPL, Commons Clause, non-commercial, or source-unavailable
license according to the installed package/crate metadata reviewed for this inventory. Recheck when
the lockfiles change.

## Private source CI tooling (2026-10-08)

No direct product dependency changes in this verification round. The existing GitHub CI
workflow additionally uses `actions/upload-artifact` v4.6.2, pinned to
`ea165f8d65b6e75b540449e92b4886f43607fa02`; its upstream license is MIT. It stores only
portable source-check evidence for 30 days and is not bundled in ClipRiva. The target
metadata coverage and remaining all-platform/binary obligations are in
[source-ci-verification-2026-10-08.md](source-ci-verification-2026-10-08.md).
