# C06 has one dispatch per step. Reacquire an unavailable element only
# while observing the UI. Never replay Invoke, even on a provider error.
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
  Wait-ClipCondition {
    try {
      $slot.Pattern = Get-ClipReadyButton $Name
      return $null -ne $slot.Pattern
    } catch {
      if ($_.Exception.GetBaseException().HResult -ne 0x80040201) { throw }
      $script:invalidated++
      return $false
    }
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
    Wait-ClipCondition {
      Assert-ClipForeground
      try { return (& $Confirmed) }
      catch {
        if ($_.Exception.GetBaseException().HResult -ne 0x80040201) { throw }
        $script:invalidated++
        return $false
      }
    }
  }
  Write-Output "$script:stage confirmed=True invalidated=$script:invalidated $script:detail"
}
