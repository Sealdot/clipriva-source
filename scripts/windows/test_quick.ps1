#requires -Version 7.2
# No desktop access. Never import or invoke the disposable VM driver here.
$ErrorActionPreference = 'Stop'
$driver = [IO.File]::ReadAllText((Join-Path $PSScriptRoot 'disposable.ps1'))
$config = Get-Content "$PSScriptRoot/../../src-tauri/tauri.windows.conf.json" -Raw | ConvertFrom-Json
$title = ($config.app.windows | Where-Object label -eq 'quick-paste').title
if (!$title -or !$driver.Contains('title.ToString() == "' + $title + '"')) { throw 'Quick title mismatch' }
$quick = $driver.Substring($driver.IndexOf("C01 hotkey"))
if ($quick -match '\.(SetFocus|SetForegroundWindow|ShowWindow)\(') {
  throw 'C01 must wait for application focus'
}
. "$PSScriptRoot/quick-check.ps1"

# Script-scoped synthetic provider. Each observation gets a different field
# instance even when the same logical document is still attached.
$sample = @{
  windows=1; target=$true; owner=$true; top=$true; visible=$true; fg=$true
  rootRead=$true; docRead=$true; rootNodes=25; inputs=1; ancestry=$true; docVisible=$true; docNodes=15
  live=$true; enabled=$true; focus=$true; onScreen=$true; input=$true
  clear=$false; loading=$false; empty=$false; error=$false; buttons=2; usable=2
  connected=$true; stillActive=$true
}
$doc = 'a'
$reads = 0
function Read-ClipQuick($State, $Count) {
  foreach ($key in $sample.Keys) { $State[$key] = $sample[$key] }
  $script:reads++
  return @{ Field=$reads; Identity=$doc }
}
function Assert-ClipResult([bool]$Expected, [int]$Count) {
  $field = Get-ClipQuickField $Count
  if (($null -ne $field) -ne $Expected -or ($Expected -and $field -ne $reads)) {
    throw 'Unexpected field or stale observation'
  }
  if ($script:detail -notmatch '^(\w+=(True|False|\d+)\s*)+$') { throw 'Unsafe diagnostics' }
}
function Assert-ClipReject($Changes, $Count) {
  $saved = $sample.Clone()
  try {
    foreach ($key in $Changes.Keys) { $sample[$key] = $Changes[$key] }
    Assert-ClipResult $false $Count
  } finally { $script:sample = $saved }
}
$script:quickIdentity = $null
Assert-ClipReject @{focus=$false} 2
Assert-ClipResult $true 2
Assert-ClipResult $true 2
# Reproduce the observed loss of top-level descendants even when the old
# document and input still appear populated and focused.
Assert-ClipReject @{fg=$false; rootNodes=0; inputs=0} 2
Assert-ClipReject @{rootNodes=0; inputs=0} 2
foreach ($key in 'rootRead','docRead','target','owner','top','visible','fg','ancestry','docVisible','live',
                  'enabled','focus','onScreen','input','connected','stillActive') {
  Assert-ClipReject @{$key=$false} 2
}
foreach ($key in 'clear','loading','empty') { Assert-ClipReject @{$key=$true} 2 }
foreach ($key in 'windows','inputs') { Assert-ClipReject @{$key=2} 2 }
foreach ($key in 'buttons','usable') { Assert-ClipReject @{$key=1} 2 }
Assert-ClipReject @{docNodes=0} 2
$sample.clear = $true
$sample.buttons = $sample.usable = 1
$doc = 'b'
Assert-ClipResult $false 1
$doc = 'a'
Assert-ClipResult $true 1
Assert-ClipReject @{focus=$false} 1
Assert-ClipReject @{connected=$false} 1
Assert-ClipReject @{buttons=2; usable=2} 1
Assert-ClipReject @{clear=$false} 1
Assert-ClipReject @{stillActive=$false} 1
$sample.error = $true
$rejected = $false
try { $null = Get-ClipQuickField 1 } catch { $rejected = $_.Exception.Message -eq 'Search IPC failed' }
if (!$rejected) { throw 'Ignored IPC failure' }
"PASS $reads synthetic quick-window observations"
