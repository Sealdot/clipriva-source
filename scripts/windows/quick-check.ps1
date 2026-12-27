# Keep only the validated identity between observations. A UIA reference
# from before a wait must not authorize input after a focus or tree change.
function Get-ClipQuickField([ValidateSet(1,2)][int]$Count) {
  $s = [ordered]@{
    windows=0; target=$false; owner=$false; top=$false; visible=$false; fg=$false
    rootRead=$false; rootNodes=0; inputs=0; ancestry=$false; docVisible=$false
    docRead=$false; docNodes=0; live=$false; enabled=$false; focus=$false
    onScreen=$false; input=$false; clear=$false; region=$false; loading=$false
    empty=$false; error=$false; buttons=0; usable=0; same=$false; connected=$false; stillActive=$false
  }
  try {
    $current = Read-ClipQuick $s $Count
    if ($s.error) { throw 'Search IPC failed' }
    if (!$current -or !$current.Identity) { return }
    $s.same = if ($script:quickIdentity) {
      $script:quickIdentity -ceq $current.Identity
    } else { $Count -eq 2 }
    if ($s.windows -ne 1 -or !$s.target -or !$s.owner -or !$s.top -or !$s.visible -or !$s.fg -or
        !$s.rootRead -or !$s.rootNodes -or $s.inputs -ne 1 -or !$s.ancestry -or !$s.docVisible -or
        !$s.docRead -or !$s.docNodes -or !$s.live -or !$s.enabled -or !$s.focus -or !$s.onScreen -or
        !$s.input -or $s.clear -ne ($Count -eq 1) -or $s.loading -or $s.empty -or
        $s.buttons -ne $Count -or $s.usable -ne $Count -or !$s.same -or !$s.connected -or !$s.stillActive) { return }
    $script:quickIdentity = $current.Identity
    return $current.Field
  } finally {
    $script:detail = ($s.Keys | ForEach-Object { "$_=$($s[$_])" }) -join ' '
  }
}
