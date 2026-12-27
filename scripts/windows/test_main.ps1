#requires -Version 7.2
# Synthetic UI provider only. No import of the interactive VM script.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/main-check.ps1"
$stage = 'test'
$invalidated = 0
function Wait-ClipCondition([scriptblock]$Condition) {
  for ($i=0; $i -lt 3; $i++) { if (& $Condition) { return } }
  throw 'Timed out'
}
function Assert-ClipForeground { if (!$foreground) { throw 'Inactive' } }
function Read-ClipButton {
  if ($stale) {
    $script:stale = $false
    throw [Runtime.InteropServices.COMException]::new('Stale',0x80040201)
  }
  return @{
    Matches=$matchesCount; Enabled=$enabled; Visible=$visible
    Pattern={
      $script:calls++
      if ($hrToThrow) { throw [Runtime.InteropServices.COMException]::new('Synthetic',$hrToThrow) }
    }
  }
}
function Test-ClipStep([bool]$Expected, [int]$Dispatches, [switch]$Quit) {
  $script:calls = 0
  $ok = $false
  try { Invoke-ClipChecked 'fixture' { $effect } -Quit:$Quit | Out-Null; $ok = $true } catch { $ok = $false }
  if ($ok -ne $Expected -or $script:calls -ne $Dispatches) { throw 'Unexpected action result' }
  $script:cases++
}
$cases = 0
$child = [pscustomobject]@{ExitCode=0}
$child | Add-Member -MemberType ScriptMethod -Name WaitForExit -Value { return $exited }
$exited = $enabled = $visible = $foreground = $effect = $true
$hrToThrow = 0
$matchesCount = 2
Test-ClipStep $false 0
$matchesCount = 1
foreach ($key in 'enabled','visible','foreground') {
  Set-Variable -Name $key -Value $false
  Test-ClipStep $false 0
  Set-Variable -Name $key -Value $true
}
$stale = $true
Test-ClipStep $true 1
if ($invalidated -ne 1) { throw 'Missing invalidation' }
$hrToThrow = 0x80040201
Test-ClipStep $true 1
$effect = $false
Test-ClipStep $false 1
$effect = $true
$hrToThrow = 0x80010108
Test-ClipStep $false 1
Test-ClipStep $true 1 -Quit
$child.ExitCode = 101
Test-ClipStep $false 1 -Quit
$child.ExitCode = 0
$exited = $false
Test-ClipStep $false 1 -Quit
$exited = $true
$hrToThrow = 0x80004005
Test-ClipStep $false 1 -Quit
"PASS $cases synthetic main-window action cases"
