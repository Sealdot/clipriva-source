#requires -Version 7.2
param(
  [Parameter(Mandatory)][string]$Output,
  [string]$Python = 'python',
  [switch]$RunChecks
)
$ErrorActionPreference = 'Stop'
$repo = (Resolve-Path "$PSScriptRoot\..\..").Path
$Output = [IO.Path]::GetFullPath($Output)
if ($Output.StartsWith("$repo\", [StringComparison]::OrdinalIgnoreCase)) { throw 'Use an external output directory' }
$cache = Join-Path $Output 'build-cache'
[void][IO.Directory]::CreateDirectory($cache)
function Assert-ClipExit {
  if ($LASTEXITCODE -ne 0) { throw "Build command failed ($LASTEXITCODE)" }
}
Push-Location $repo
try {
  if ((node --version) -ne 'v24.15.0' -or (pnpm.cmd --version) -ne '11.28.6' -or
      (rustc --version) -notmatch '^rustc 1\.97\.1 ' -or
      (rustc -vV) -notcontains 'host: x86_64-pc-windows-msvc') { throw 'Check pinned Windows x64 tools' }
  $env:CARGO_BUILD_JOBS = '2'
  $env:RUST_TEST_THREADS = '2'
  $env:VITEST_MAX_WORKERS = '2'
  $env:RAYON_NUM_THREADS = '2'
  $env:PYTHONUTF8 = '1'
  if (!$env:CARGO_HOME) { $env:CARGO_HOME = Join-Path $HOME '.cargo' }
  if (!$env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR = Join-Path $cache 'target' }
  $env:TAURI_ENV_PLATFORM = 'windows'
  $env:SOURCE_DATE_EPOCH = '1735689600'
  pnpm.cmd install --frozen-lockfile
  Assert-ClipExit
  $cargo = @('--manifest-path','src-tauri/Cargo.toml','--locked')
  cargo fetch @cargo --target x86_64-pc-windows-msvc
  Assert-ClipExit
  if ($RunChecks) {
    & "$PSScriptRoot/test_quick.ps1"
    & "$PSScriptRoot/test_main.ps1"
    & $Python -B scripts/windows/test_package.py
    Assert-ClipExit
    pnpm.cmd check
    Assert-ClipExit
    cargo check @cargo
    Assert-ClipExit
    pnpm.cmd lint:rust
    Assert-ClipExit
    pnpm.cmd test:rust
    Assert-ClipExit
  }
  $meta = Join-Path $cache 'cargo-win.json'
  $node = Join-Path $cache 'node.json'
  cargo metadata @cargo --all-features --filter-platform x86_64-pc-windows-msvc --format-version 1 > $meta
  Assert-ClipExit
  pnpm.cmd licenses list --json > $node
  Assert-ClipExit
  & $Python scripts/review-dependency-licenses.py --node-metadata $node --cargo-metadata $meta --target x86_64-pc-windows-msvc --commit (git rev-parse HEAD) --output $cache
  Assert-ClipExit
  $env:CARGO_ENCODED_RUSTFLAGS = @("--remap-path-prefix=$repo=/src",
    "--remap-path-prefix=$env:CARGO_HOME=/cargo","--remap-path-prefix=$env:CARGO_TARGET_DIR=/target",
    "-C","link-arg=/Brepro") -join [char]31
  $env:CARGO_NET_OFFLINE = 'true'
  pnpm.cmd tauri build --no-bundle --ci -- --locked
  Assert-ClipExit
  $exe = Join-Path $env:CARGO_TARGET_DIR 'release\clipriva.exe'
  & $Python scripts/windows/package.py --exe $exe --output $Output --metadata $meta --cache $cache
  Assert-ClipExit
} finally {
  Pop-Location
}
