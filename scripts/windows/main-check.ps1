# The VM driver and synthetic tests share the same transition checks.
# Reacquire an unavailable element only while observing the UI.
# Never replay Invoke, even on a provider error.
function Test-ClipMainState($State, [switch]$BeforeActivation) {
  $script:detail = "windows=$($State.windows) same=$($State.same) owned=$($State.owned) top=$($State.top) visible=$($State.visible) active=$($State.active)"
  return $State.windows -eq 1 -and $State.same -and $State.owned -and $State.top -and
    $State.visible -and ($BeforeActivation -or $State.active)
}

function Test-ClipLoaded($Root, [string]$CaptureButton) {
  # A page failure is terminal, even if its provider detaches during diagnosis.
  $pageError = $false
  $stageFlags = [ordered]@{startupFailure='本地服务初始化失败'; stateFailure='采集状态读取失败'
    searchFailure='历史查询失败'; readyFailure='窗口就绪确认失败'; otherFailure='本地加载失败'}
  $flag = 'unknownFailure'
  try {
    $pageError = (Test-ClipVisibleName $Root '本地数据读取失败，请重试') -or
      (Test-ClipVisibleName $Root '读取失败')
    foreach ($key in $stageFlags.Keys) {
      if (Test-ClipVisibleName $Root $stageFlags[$key]) {
        $pageError = $true
        $flag = $key
        break
      }
    }
    if (!$pageError) {
      $loading = (Test-ClipVisibleName $Root '正在读取') -or (Test-ClipVisibleName $Root '正在读取…')
      $search = Test-ClipVisibleName $Root '搜索历史'
      $prefs = $null -ne (Read-ClipButton '偏好设置').Pattern
      $capture = $null -ne (Read-ClipButton $CaptureButton).Pattern
      $loaded = !$loading -and $search -and $prefs -and $capture
      $script:detail = "loaded=$loaded loading=$loading search=$search prefs=$prefs capture=$capture"
      return $loaded
    }
  } catch {
    $stale = $_.Exception.GetBaseException().HResult -eq 0x80040201
    $script:detail = "loaded=False pageError=$pageError providerError=True stale=$stale"
    if (!$pageError) { throw }
    throw 'Page failed before provider error'
  }
  $script:detail = "loaded=False pageError=True providerError=False $flag=True"
  throw 'History read failed'
}

function Test-ClipEmptyState($State) {
  $script:detail = ($State.Keys | ForEach-Object { "$_=$($State[$_])" }) -join ' '
  return $State.active -and $State.loaded -and $State.empty -and $State.clearDisabled -and
    $State.restore -eq 0 -and $State.confirm -eq 0 -and $State.liveZero -and
    $State.recycledThree -and $State.enabled -and $State.unpaused -and $State.rebound
}

function Test-ClipBindingState($State, [ValidateSet('Conflict','Selected','Saved','History')]$Step) {
  $script:detail = ($State.Keys | ForEach-Object { "$_=$($State[$_])" }) -join ' '
  if (!$State.active -or $State.enabled -or !$State.liveZero) { return $false }
  switch ($Step) {
    Conflict { return $State.combo -and $State.conflict -and !$State.pending -and !$State.saved -and !$State.rebound }
    Selected { return $State.combo -and $State.pending -and !$State.saved -and !$State.rebound }
    Saved    { return $State.combo -and $State.saved -and !$State.pending -and !$State.conflict -and $State.rebound }
    History  { return $State.history -and !$State.warning -and !$State.combo -and $State.rebound }
  }
}

function Select-ClipShortcut {
  $slot = @{}
  Wait-ClipObservation {
    $slot.Control = Read-ClipCombo
    return $null -ne $slot.Control
  }
  Assert-ClipForeground
  if (!$slot.Control.Focused) { $slot.Control.Field.SetFocus() }
  $script:stage = 'C07 verify shortcut selector focus'
  Wait-ClipObservation {
    $now = Read-ClipCombo
    return $now -and $now.Focused -and $now.Identity -ceq $slot.Control.Identity
  }
  $script:stage = 'C07 select new shortcut'
  $now = Read-ClipCombo
  if (!$now -or !$now.Focused -or $now.Identity -cne $slot.Control.Identity) {
    throw 'Changed shortcut selector'
  }
  Send-ClipTestKey '{HOME}{DOWN}{DOWN}{ENTER}'
}

function Wait-ClipObservation([scriptblock]$Observe) {
  Wait-ClipCondition {
    try { return (& $Observe) }
    catch {
      if ($_.Exception.GetBaseException().HResult -ne 0x80040201) { throw }
      $script:invalidated++
      return $false
    }
  }
}

# Read only after the popup has closed. The caller supplies the only clipboard
# access, inside the disposable VM guard. Never repeat the Enter action.
function Wait-ClipExactText([string]$Expected, [scriptblock]$ReadText) {
  $attempt = @{ busy=0 }
  Wait-ClipCondition {
    try {
      $observed = & $ReadText
    } catch {
      $errorInfo = $_.Exception.GetBaseException()
      if ($errorInfo -isnot [Runtime.InteropServices.ExternalException] -or
          $errorInfo.HResult -ne 0x800401D0) {
        $script:detail = "busyReads=$($attempt.busy) readError=True"
        throw 'Unexpected readback error'
      }
      $attempt.busy++
      $script:detail = "busyReads=$($attempt.busy)"
      if ($attempt.busy -ge 6) { throw 'Readback still busy' }
      return $false
    }
    $exact = $observed -is [string] -and [string]::Equals($observed,$Expected,[StringComparison]::Ordinal)
    $script:detail = "busyReads=$($attempt.busy) exact=$exact"
    if (!$exact) { throw 'Readback mismatch' }
    return $true
  }
}

function Get-ClipReadyButton([string]$Name) {
  $button = Read-ClipButton $Name
  $script:detail = "matches=$($button.Matches) enabled=$($button.Enabled) visible=$($button.Visible)"
  if ($button.Matches -eq 1 -and $button.Enabled -and $button.Visible) {
    return $button.Pattern
  }
}

function Invoke-ClipChecked([string]$Name, [scriptblock]$Confirmed, [switch]$Quit) {
  $slot = @{}
  $script:detail = 'attempted=False'
  Wait-ClipObservation {
    $slot.Pattern = Get-ClipReadyButton $Name
    return $null -ne $slot.Pattern
  }
  Assert-ClipForeground
  $script:detail += ' attempted=True'
  try {
    $slot.Pattern.Invoke()
  } catch {
    $hr = $_.Exception.GetBaseException().HResult
    $script:detail += " invokeError=$hr"
    # UIA_E_ELEMENTNOTAVAILABLE when a view disappears, or a disconnect
    # during process teardown. Neither proves that the action succeeded.
    $disconnect = $Quit -and $hr -in 0x80010108,0x800706BA,0x800706BE
    if ($hr -ne 0x80040201 -and !$disconnect) { throw }
    Write-Output "$script:stage provider detached $script:detail"
  }
  if ($Quit) {
    if (!$script:child.WaitForExit(8000)) { throw 'Exit timeout' }
    $script:detail += " exit=$($script:child.ExitCode)"
    if ($script:child.ExitCode -ne 0) { throw 'Non-zero exit' }
  } else {
    Wait-ClipObservation {
      Assert-ClipForeground
      return (& $Confirmed)
    }
  }
  Write-Output "$script:stage confirmed=True invalidated=$script:invalidated $script:detail"
}
