#requires -Version 7.2
# Synthetic UI provider only. No import of the interactive VM script.
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/main-check.ps1"
$stage = 'test'
$invalidated = 0
function Wait-ClipCondition([scriptblock]$Condition) {
  for ($i=0; $i -lt 8; $i++) { if (& $Condition) { return } }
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

function Assert-ClipState([bool]$Expected, [bool]$Result) {
  if ($Result -ne $Expected) { throw "Unexpected decision in case $script:cases" }
  if ($script:detail -notmatch '^(\w+=(True|False|\d+)\s*)+$') { throw 'Unsafe state output' }
  $script:cases++
}
function Test-ClipMutations($Sample, [scriptblock]$Check) {
  Assert-ClipState $true (& $Check $Sample)
  foreach ($key in $Sample.Keys) {
    $changed = $Sample.Clone()
    $changed[$key] = if ($Sample[$key] -is [bool]) { !$Sample[$key] } else { $Sample[$key]+1 }
    Assert-ClipState $false (& $Check $changed)
  }
}
$main = @{windows=1; same=$true; owned=$true; top=$true; visible=$true; active=$true}
Test-ClipMutations $main { param($s) Test-ClipMainState $s }
$main.active = $false
Assert-ClipState $true (Test-ClipMainState $main -BeforeActivation)
$main.owned = $false
Assert-ClipState $false (Test-ClipMainState $main -BeforeActivation)
$empty = @{active=$true; loaded=$true; empty=$true; clearDisabled=$true; restore=0; confirm=0
  liveZero=$true; recycledThree=$true; enabled=$true; unpaused=$true; rebound=$true}
Test-ClipMutations $empty { param($s) Test-ClipEmptyState $s }
# A restarted profile with correct counts and a background window cannot pass.
$empty.active = $false
$empty.empty = $false
Assert-ClipState $false (Test-ClipEmptyState $empty)
$initial = @{active=$true; enabled=$false; liveZero=$true; rebound=$false; combo=$true}
Test-ClipMutations ($initial + @{conflict=$true; pending=$false; saved=$false}) {
  param($s) Test-ClipBindingState $s Conflict
}
Test-ClipMutations ($initial + @{pending=$true; saved=$false}) {
  param($s) Test-ClipBindingState $s Selected
}
$initial.rebound = $true
Test-ClipMutations ($initial + @{pending=$false; saved=$true; conflict=$false}) {
  param($s) Test-ClipBindingState $s Saved
}
$initial.combo = $false
Test-ClipMutations ($initial + @{history=$true; warning=$false}) {
  param($s) Test-ClipBindingState $s History
}

$field = [pscustomobject]@{}
$field | Add-Member -MemberType ScriptMethod -Name SetFocus -Value { $script:focusCalls++ }
function Read-ClipCombo {
  $script:reads++
  if ($mode -eq 'missing') { return }
  $id = if ($mode -eq 'replaced' -and $reads -ge 3) { 2 } else { 1 }
  $focus = ($mode -eq 'already' -or $focusCalls -gt 0) -and $mode -ne 'unfocused'
  return @{Field=$field; Focused=$focus; Identity=$id}
}
function Send-ClipTestKey([string]$Keys) {
  Assert-ClipForeground
  if ($Keys -cne '{HOME}{DOWN}{DOWN}{ENTER}') { throw 'Unexpected test input' }
  $script:keyCalls++
}
foreach ($mode in 'normal','already','missing','unfocused','replaced','inactive') {
  $reads = $focusCalls = $keyCalls = 0
  $foreground = $mode -ne 'inactive'
  $expected = $mode -in 'normal','already'
  try { Select-ClipShortcut; $ok = $true } catch { $ok = $false }
  if ($ok -ne $expected -or $keyCalls -ne [int]$expected -or $focusCalls -gt 1 -or
      ($mode -in 'already','inactive','missing' -and $focusCalls)) { throw "Unexpected selector action $mode" }
  $cases++
}
function Test-ClipReadback([int]$Busy, [string]$Mode, [int]$ExpectedReads, [bool]$Success) {
  $script:readCount = 0
  $fixture = "synthetic-é"
  try {
    Wait-ClipExactText $fixture {
      $script:readCount++
      if ($readCount -le $Busy) {
        throw [Runtime.InteropServices.ExternalException]::new('synthetic',0x800401D0)
      }
      switch ($Mode) {
        'other' { throw [Runtime.InteropServices.ExternalException]::new('synthetic',0x80004005) }
        'type' { throw [Exception]::new('synthetic') }
        'different' { return 'synthetic-other' }
        'normalized' { return "synthetic-e$([char]0x301)" }
        'missing' { return }
        'exact' { return $fixture }
      }
    }
    $ok = $true
  } catch {
    if ($_.Exception.Message -match 'synthetic') { throw 'Leaked reader detail' }
    $ok = $false
  }
  if ($readCount -ne $ExpectedReads) { throw 'Unexpected read attempts' }
  Assert-ClipState $Success $ok
}
Test-ClipReadback 0 exact 1 $true
Test-ClipReadback 2 exact 3 $true
Test-ClipReadback 5 exact 6 $true
Test-ClipReadback 6 exact 6 $false
foreach ($kind in 'other','type','different','normalized','missing') {
  Test-ClipReadback 1 $kind 2 $false
}
function Test-ClipLoadCase([string]$Label, [string]$Signal, [bool]$Success, [int]$Tries=1) {
  $script:observations = 0
  function Test-ClipVisibleName($Root, [string]$Name) {
    if ($Name -eq '本地数据读取失败，请重试') {
      if ($Label -eq 'provider') {
        throw [Runtime.InteropServices.COMException]::new('synthetic',0x80004005)
      }
      if ($Label -eq 'stale' -and $observations -eq 1) {
        throw [Runtime.InteropServices.COMException]::new('synthetic',0x80040201)
      }
      if ($Label -eq 'pageThenStale') { return $true }
    } elseif ($Label -eq 'pageThenStale') {
      throw [Runtime.InteropServices.COMException]::new('synthetic',0x80040201)
    }
    return $Name -eq $Label -or $Name -eq '搜索历史'
  }
  function Read-ClipButton([string]$Name) {
    return @{Pattern=if ($Label -ne $Name) { $true }}
  }
  try {
    Wait-ClipObservation {
      $script:observations++
      Test-ClipLoaded 'fake root' '暂停采集'
    }
    $ok = $true
  } catch { $ok = $false }
  if ($observations -ne $Tries -or !$script:detail.Contains($Signal)) {
    throw "Unexpected observation in case $script:cases"
  }
  Assert-ClipState $Success $ok
}
Test-ClipLoadCase 'ok' 'loaded=True' $true
Test-ClipLoadCase '正在读取…' 'loading=True' $false 8
Test-ClipLoadCase '暂停采集' 'capture=False' $false 8
Test-ClipLoadCase '偏好设置' 'prefs=False' $false 8
Test-ClipLoadCase '本地数据读取失败，请重试' 'pageError=True' $false
Test-ClipLoadCase '读取失败' 'unknownFailure=True' $false
Test-ClipLoadCase '本地服务初始化失败' 'startupFailure=True' $false
Test-ClipLoadCase '采集状态读取失败' 'stateFailure=True' $false
Test-ClipLoadCase '历史查询失败' 'searchFailure=True' $false
Test-ClipLoadCase '窗口就绪确认失败' 'readyFailure=True' $false
Test-ClipLoadCase '本地加载失败' 'otherFailure=True' $false
Test-ClipLoadCase 'provider' 'pageError=False providerError=True stale=False' $false
Test-ClipLoadCase 'stale' 'loaded=True' $true 2
Test-ClipLoadCase 'pageThenStale' 'pageError=True providerError=True stale=True' $false
"PASS $cases synthetic main-window action cases"
