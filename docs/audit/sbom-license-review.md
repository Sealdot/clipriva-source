# SBOM and transitive-license review

## Development dependencies (2026-12-29)

On Windows x64, pnpm 11.28.6 resolved Vite 8.4.6, undici 8.14.1 and parse5
8.1.1 with `pnpm update --lockfile-only --ignore-scripts --registry=https://registry.npmjs.org --depth Infinity vite undici parse5`.
Only Vite changed in the direct development dependencies. The eight production
Node packages and the Rust lockfile are unchanged.

The previous full and development audits each listed the same 16 advisories
(one critical, six high, eight moderate and one low). The production audit was
clean. [GHSA-p4f5-76q4-ffq7](https://github.com/advisories/GHSA-p4f5-76q4-ffq7)
concerns an exposed Vite development server. The project binds it to 127.0.0.1
and packages static assets. No development server ran during this review.
After the update, `pnpm audit`, `pnpm audit --dev` and `pnpm audit --prod`
each returned zero advisories against the public npm registry.

All 26 new or changed archives matched the registry and lockfile SHA-512
integrities. Their declared licenses were MIT (24), BSD-2-Clause (1) and
BSD-3-Clause (1). Vite's optional `napi-windows-process-start-time` 0.1.0
contains Windows x64 and ARM64 native modules, an MIT license and no install
script. It belongs to the build environment. The portable app requires no
new runtime package, permission or data access.

The frozen Windows installation yielded 117 Node components. The MSVC graph
still contained 241 Rust registry packages. The license review found no missing
metadata, unsupported licenses or restricted licenses without an alternative.
The counts below refer to earlier snapshots.

## Windows text preview 1

The locked review found 115 installed Windows pnpm components and 241 Windows MSVC Rust
registry packages. The two macOS graphs contained 321 ARM64 and 322 Intel registry packages.
The all-platform Rust graph contained 503 registry packages. No reviewed graph had missing,
unsupported or restricted-without-alternative metadata. The downloaded archives matched
all 503 registry checksums, including 78 new or updated entries relative to c0e8b04.
The JS API 2.13.0 integrity matched the npm registry. The replacement time dependency
already existed in the lock and offers MIT or Apache-2.0 licensing.
The Windows instance check now uses the already locked dirs 7.0.0 directly, with the same
MIT or Apache-2.0 alternatives. Only the root dependency edge changed. There is no new
registry package, feature or notice requirement from this change.
The two all-target r-efi entries retain an unrestricted option. The Windows graph includes
unmodified MPL-2.0 components. The ZIP provides their source locations, license texts and
separate Microsoft loader attribution. See [the Windows record](../windows/validation.md).
This is separate from security review and from verification of the final signed or published artifact.

### GTK lockfile review (2026-12-29)

The crates.io index marked field-offset 0.3.6 and 0.3.7 as yanked. The lock now
selects 0.3.8 for gtk 0.19.0. Its archive SHA-256 matches the registry entry,
`ad8997c5852f91b33ca373ba3682ce7bb3f17e42f92b801a138cd9ecec0b596c`.
The crate retains MIT OR Apache-2.0 licensing and drops its rustc_version edge.
No other package version changed. All 503 locked registry archives matched
their index checksums. The GTK dependency is absent from the Windows MSVC,
macOS ARM64 and macOS Intel graphs. Direct dependencies and shipped Windows
notice requirements are unchanged.

A registry withdrawal can have a null advisory. The gate blocks yanked packages
even outside the current target, missing IDs, malformed records and unreviewed
warnings. Run `python3 -B scripts/test_review_rust_advisories.py` to exercise the
policy with synthetic reports. For a release review use a fresh crates.io index
and RustSec database. A cached index may predate a withdrawal.

## Remaining PRs rerun (2026-10-16)

[The compatibility review](remaining-prs-review-2026-10-16.md) records 117 installed Node
components, 315 macOS ARM64 Rust registry components and 514 all-platform Rust registry
components. Fresh reports have no missing, unsupported or restricted-without-permissive-
alternative declarations. All 57 added/updated Rust crate downloads match locked checksums.
The application Node graph is unchanged. The isolated CI bootstrap separately reviews one
MIT pnpm 11.28.6 component with matching registry integrity and zero npm advisory findings;
it replaces the old 11.9.0 tool pin with a high-severity advisory. Full and production
application npm audits report zero findings. Fresh
RustSec reports zero vulnerabilities and two reviewed warnings, reduced from seven because
the updated runtime removes five unmaintained Unicode crates. Both retained warnings are
absent from the macOS target graph; this does not authorize unsupported Linux distribution.

## PRs #17–#22 combined rerun (2026-10-16)

[The combined review](dependency-prs-17-22-review-2026-10-16.md) records fresh installed
Node metadata (117 components), macOS ARM64 Rust (317 registry components) and all-platform
Rust (518 registry components). All reviewed graphs have zero missing, unsupported or
restricted-without-permissive-alternative declarations. All 12 added/updated npm versions
match official registry integrity values and declare MIT, ISC or Apache-2.0/MIT alternatives.
Lucide’s installed license also retains the MIT notice for Feather-derived icons; preserve
both notices when redistributing them. Both all-platform r-efi entries retain permissive
alternatives to LGPL. Full and production-only npm audits have zero findings. Rust code and
lockfile are unchanged; prior per-PR CI RustSec warnings remain separate historical evidence.

## JSDOM 30.1.2 rerun (2026-10-09)

[The PR #11 review](jsdom-30.1.2-review-2026-10-09.md) records fresh installed Node
(115 components), macOS ARM64 Rust (317 registry components) and all-platform Rust
(518 registry components) license evidence. All reviewed graphs have zero missing,
unsupported or restricted-without-permissive-alternative declarations. The 22 new/updated
npm versions declare MIT, MIT-0, BSD-2-Clause or BlueOak-1.0.0 and match public registry
integrity values. Rust dependencies are unchanged; both all-platform `r-efi` entries retain
permissive alternatives to LGPL. Full npm audit removes all 16 baseline package-advisory
entries (including four high severity entries); full and production-only scopes now report
zero findings. Node 24.15.0 and strict pnpm engine validation replace the unsupported
24.14.0 pin. See the focused review for inspectable evidence and remaining release limits.

## Vitest 5.0.3 rerun (2026-10-09)

[The PR #9 review](vitest-5.0.3-review-2026-10-09.md) records fresh installed Node
(119 components), macOS ARM64 Rust (317 registry components) and all-platform Rust
(518 registry components) license evidence. All reviewed graphs have zero missing,
unsupported or restricted-without-permissive-alternative declarations. All 14 new/updated
locked npm versions declare MIT and match registry integrity. The Rust lockfile is unchanged;
both all-platform `r-efi` entries retain permissive alternatives to LGPL. Full npm audit
findings decrease from 18 to 16 package-advisory entries, removing the old Vitest/mocker
redirect-mock entries, with no new affected package/version/advisory tuple. Four existing
high severity development/test entries remain; production-only audit has zero findings.
The focused review records migration decisions and remaining release coverage.

## React Testing Library 16.3.3 rerun (2026-10-09)

[The PR #13 review](react-testing-library-16.3.3-review-2026-10-09.md) records fresh Node
(129 installed components), macOS ARM64 Rust (317 registry components) and all-platform
Rust (518 registry components) license metadata. All reviewed graphs have zero missing,
unsupported or restricted-without-permissive-alternative declarations. The updated test
library declares MIT and matches its locked registry integrity. Peer and transitive versions
are unchanged. The reports retain both all-platform `r-efi` permissive alternatives and
legacy expression normalizations. Full npm security findings remain unchanged from main:
18 package-advisory entries, including four high severity entries in development/test
dependencies; the production-only scope has zero findings. See the review for inspectable
evidence, commands and release-coverage limits.

## Vite 8.3.2 rerun (2026-10-09)

[The PR #14 review](vite-8.3.2-review-2026-10-09.md) records fresh installed-platform Node
(129 components), macOS ARM64 Rust (317 components) and all-platform Rust (518 components)
license metadata. No missing, unsupported or restricted-without-permissive-alternative
declaration was found. All 22 added/updated npm versions were separately checked against
registry declarations and locked integrity values. The review also records the failing
full npm audit: existing development/test findings decrease from 20 to 18 (high: 5 to 4),
without new affected package/version/advisory tuples. Production-only npm audit remains zero.
This is license evidence and a scoped security comparison, not a full vulnerability pass.

## Tauri CLI 2.12.1 rerun (2026-10-09)

[The PR #12 review](tauri-cli-2.12.1-review-2026-10-09.md) records fresh Node (127 installed
components), macOS ARM64 Rust (317 registry components) and all-platform Rust (518 registry
components) license metadata. All reviewed graphs have zero missing, unsupported, or
restricted-without-permissive-alternative declarations. The two all-platform `r-efi` entries
retain MIT/Apache-2.0 alternatives to LGPL. All 12 upgraded CLI/platform npm packages declare
`Apache-2.0 OR MIT` and match their locked integrity values. Portable component reports,
lockfile hashes, reproduction commands and coverage limits are linked from that review.
Final candidate tests and CI artifacts remain separate evidence; these license results do
not establish native compatibility or binary-release readiness.

## Public source preview rerun (2026-10-08)

The preview based on `b4ec2fe` adds `Apache-2.0` to both project manifests, without changing
direct dependencies or either lockfile. CI reruns installed-platform Node license metadata and
both macOS target and all-platform locked/all-feature Cargo metadata. Portable reports list
each component license, missing/unsupported/restricted findings, legacy slash normalizations and
lockfile digests. Exact final commit/run are in the Release evidence; historical counts below
are not substituted for a current run. Node optional packages for other platforms and binary
notices remain separate coverage. See [the public preview record](source-public-preview-2026-10-08.md).

- **Review date:** 2026-08-23
- **Source baseline:** the `codex/clipriva-2.0-smart-workflows` candidate commit containing this
  review; its manifest and lockfile diff changes only ClipRiva's own version from `1.5.0` to
  `2.0.0-alpha.1`
- **Purpose:** release-preparation evidence for the lockfiles; not legal advice and not a
  substitute for an artifact-specific notice review.

## 2026-10-08 private target review

The [private runner verification](source-ci-verification-2026-10-08.md) supplies fresh
current-platform pnpm license metadata (127 components) and the reachable all-features
`aarch64-apple-darwin` Cargo target graph (317 registry components). No manifest, direct
dependency or lockfile changes in this round. Original license expressions and the 23
Cargo legacy slash-to-OR normalizations remain inspectable in portable runner evidence.
The corrected target review has no missing, restricted-without-alternative or unsupported
declaration in that scope; exact final commit results and lockfile hashes are in the handoff.

This does not refresh the unselected platform graphs. The historical 518-crate table below
and the earlier 127-entry Node metadata count must not be described as a new all-platform
pass: the current Node lockfile has 227 package entries, of which the target review covers
127. The source candidate still requires exact binary NOTICE review and a separate Rust
vulnerability scan before a future binary release.

## Inputs and reproducible commands

The committed [`pnpm-lock.yaml`](../../pnpm-lock.yaml) and
[`src-tauri/Cargo.lock`](../../src-tauri/Cargo.lock) define the dependency sets. The following
commands produced the metadata summary below on the stated baseline:

```bash
pnpm install --frozen-lockfile
pnpm licenses list --json
cargo metadata --manifest-path src-tauri/Cargo.toml --locked --format-version 1
```

Run them again after any lockfile change. The generated JSON contains local absolute paths and is
therefore deliberately not committed as a portable release artifact.

## Results

| Ecosystem | Components reviewed | Missing license metadata | Detected GPL/AGPL/SSPL/Commons-Clause/non-commercial declaration |
| --- | ---: | ---: | ---: |
| Node.js | 127 unique package/version entries | 0 | 0 |
| Rust | 518 unique registry package/version entries | 0 | 0 |

The 2026-08-23 rerun found no direct-dependency or resolved third-party version change:
`pnpm-lock.yaml` is byte-unchanged, while the only `Cargo.lock` diff is ClipRiva's own package
version. Fresh current-platform `pnpm licenses` metadata covered 125 installed entries with zero
missing metadata and zero reviewed restricted-license finding; the byte-unchanged lockfile retains
the previously reviewed 127-entry all-platform result in the table. Fresh offline Cargo metadata
for the distributable `aarch64-apple-darwin` graph covered 317 registry entries with the same
zero/zero result. The unchanged all-target lock graph therefore retains the previously reviewed
518-entry result below; an attempted all-target source refresh was stopped after the crate mirror
timed out while fetching non-macOS GTK sources. This limitation does not hide a dependency-set
change, but the final release environment must still rerun the all-target command.

The 2026-08-12 rerun adds the macOS-only direct dependency `objc2-vision` 0.3.2 for explicit local
image-text extraction. Its metadata declares `Zlib OR Apache-2.0 OR MIT`. Default features are off;
only the Vision request/observation APIs used by the manual extractor are enabled. The resolved
Rust registry set grows from 517 to 518 package/version entries. Node remains at 127. Both sets have
zero missing-license metadata and zero declaration lacking a permissive alternative among the
reviewed restricted-license patterns.

Node metadata used MIT (100), Apache-2.0 (7), ISC (4), BSD variants (4), MPL-2.0 (2), MIT-0 (2),
CC0-1.0 (1), BlueOak-1.0.0 (1), and compatible multi-license expressions (6). Rust metadata is
primarily MIT/Apache-2.0 variants, with BSD, Zlib, Unicode-3.0, MPL-2.0, Boost-1.0, ISC, Unlicense,
and other multi-license expressions present in the transitive graph.

Before this OCR change, the all-target Rust graph contained 517 entries. An earlier change made
`block2` 0.6.2 (MIT) a direct macOS dependency for the Network.framework path-monitor callback;
that exact crate/version was already present transitively, so that declaration did not grow the
resolved package set. The earlier Rust increase is associated with the Local Link direct
`mdns-sd` 0.20.3,
`snow` 0.10.0, `subtle` 2.6.1, `x25519-dalek` 2.0.1, `zeroize` 1.9.0 and macOS-only
`security-framework` 3.7.0 dependencies plus their transitive graphs. Their metadata declares only
Apache-2.0/MIT alternatives or BSD-3-Clause. No new missing-license or restricted-license finding
was recorded. The v1.5 candidate starts Local Link networking only after explicit user enable;
dependency presence and loopback tests still do not establish real-Mac delivery, encryption or Beta
readiness. The current rerun found no missing metadata and no declaration lacking a permissive
alternative among the reviewed GPL/AGPL/SSPL/Commons-Clause/non-commercial patterns. `r-efi`
5.3.0/6.0.0 declare `MIT OR Apache-2.0 OR LGPL-2.1-or-later`; the distributable build may select
the MIT or Apache-2.0 alternative, so this is recorded as a multi-license notice obligation rather
than a restricted-license finding.

The 2026-08-12 commands completed successfully with Cargo HTTP multiplexing disabled. The generated
Node and Rust JSON metadata stayed outside the repository because it contains local absolute paths.

## Interpretation and release requirements

1. This is metadata evidence, not a conclusion that every dependency can be redistributed in every
   form. A package's declared SPDX expression can be incomplete or may carry notice obligations.
2. Review `THIRD_PARTY_NOTICES.md`, bundled SQLite obligations, and every dependency shipped in the
   final macOS artifact before release. Tooling and test-only packages are not necessarily shipped.
3. Pay particular attention to MPL-2.0 and Unicode-3.0 entries when preparing final notices and to
   target-specific Rust dependencies selected by the release build.
4. Run the package-manager and Rust vulnerability scans in the final release environment; neither a
   license report nor a lockfile alone establishes vulnerability status.
5. Preserve the two lockfiles in the release tag and attach a regenerated SBOM in the chosen
   artifact format if distribution policy requires one.
