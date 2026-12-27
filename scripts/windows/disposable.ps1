#requires -Version 7.2
# DESTRUCTIVE to the session clipboard. Only for a disposable, fresh GitHub-hosted VM.
# No arbitrary paths or clipboard contents are echoed. Never run on a shared desktop.
param(
  [Parameter(Mandatory)][string]$Exe,
  [switch]$DisposableGitHubRunner,
  [ValidateSet('Unicode','ValuePattern')][string]$QueryDriver = 'Unicode'
)
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot/hosted.ps1"
$profilePath = Assert-ClipHostedRunner -DisposableGitHubRunner:$DisposableGitHubRunner
if ([Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') { throw 'Requires pwsh -STA' }
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ([IO.Path]::GetFileName($Exe) -ne 'ClipRiva.exe') { throw 'Unexpected executable' }
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class QAClip {
  // x64 INPUT union starts at byte 8. Only the fixed fixture can be typed.
  [StructLayout(LayoutKind.Explicit, Size=40)]
  struct Input {
    [FieldOffset(0)] public uint type;
    [FieldOffset(10)] public ushort scan;
    [FieldOffset(12)] public uint flags;
  }
  [DllImport("user32.dll")] static extern uint SendInput(uint count, Input[] events, int size);
  public static void TypeQuery(IntPtr window, uint expected) {
    Input[] events = new Input[4];
    int i = 0;
    foreach (char c in "纸船") {
      events[i++] = new Input { type=1, scan=c, flags=4 }; // KEYEVENTF_UNICODE
      events[i++] = new Input { type=1, scan=c, flags=6 }; // + KEYEVENTF_KEYUP
    }
    if (window == IntPtr.Zero || GetForegroundWindow() != window ||
        GetWindowThreadProcessId(window, out uint owner) == 0 || owner != expected ||
        SendInput(4, events, Marshal.SizeOf<Input>()) != 4) throw new Exception("Query input failed");
  }
  [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr w,int id,uint mod,uint key);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr w,int id);
  [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr w);
  [DllImport("user32.dll")] public static extern bool CloseClipboard();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr w,int how);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w,out uint pid);
}
"@
function Wait-ClipCondition([scriptblock]$Condition) {
  for ($i=0; $i -lt 80; $i++) {
    if ($script:child.HasExited) {
      $script:detail = "child exit=$($script:child.ExitCode)"
      throw 'Unexpected exit'
    }
    if (& $Condition) { return }
    Start-Sleep -Milliseconds 200
  }
  throw 'Timed out'
}
function Assert-ClipOwner([IntPtr]$Window) {
  [uint32]$owner = 0
  [void][QAClip]::GetWindowThreadProcessId($Window,[ref]$owner)
  if (!$Window -or $owner -ne $script:child.Id) { throw 'Unexpected foreground process' }
}
function Assert-ClipForeground {
  Assert-ClipOwner $script:window
  if ([QAClip]::GetForegroundWindow() -ne $script:window) { throw 'Unexpected foreground window' }
}
function Send-ClipTestKey([string]$Keys) {
  Assert-ClipForeground
  [Windows.Forms.SendKeys]::SendWait($Keys)
  Start-Sleep -Milliseconds 350
}
function Find-ClipControl([string]$Name) {
  Assert-ClipOwner $script:window
  $ui = [Windows.Automation.AutomationElement]::FromHandle($script:window)
  $cond = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
  $ui.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
}
function Test-ClipResults([int]$Count) {
  Assert-ClipForeground
  $ui = [Windows.Automation.AutomationElement]::FromHandle($script:window)
  $byName = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'恢复到剪贴板')
  $buttons = $ui.FindAll([Windows.Automation.TreeScope]::Descendants,$byName)
  $usable = 0
  foreach ($button in $buttons) {
    $item = $button.Current
    if ($item.ControlType -eq [Windows.Automation.ControlType]::Button -and
        $item.IsEnabled -and !$item.IsOffscreen) { $usable++ }
  }
  $filtered = $Count -eq 1
  $query = if ($filtered) { '纸船' } else { '' }
  $label = if ($filtered) { '匹配结果，1 条' } else { '快速搜索，2 条' }
  $applied = $value.Current.Value -ceq $query
  $focused = $inputBox.Current.HasKeyboardFocus
  $clear = $null -ne (Find-ClipControl '清除搜索')
  $region = $null -ne (Find-ClipControl $label)
  $loading = $null -ne (Find-ClipControl '正在读取')
  $empty = $null -ne (Find-ClipControl '没有匹配的记录')
  $failed = $null -ne (Find-ClipControl '本地数据读取失败，请重试')
  $script:detail = "input=$applied focus=$focused clear=$clear region=$region loading=$loading empty=$empty error=$failed buttons=$($buttons.Count) usable=$usable"
  if ($failed) { throw 'Search IPC failed' }
  # A provider may omit the region node. Always require the actual enabled
  # buttons, the React-controlled clear action and the focused input.
  return $applied -and $focused -and ($clear -eq $filtered) -and !$loading -and !$empty -and
    $buttons.Count -eq $Count -and $usable -eq $Count
}
function Invoke-ClipControl([string]$Name) {
  Wait-ClipCondition { $null -ne (Find-ClipControl $Name) }
  $button = Find-ClipControl $Name
  $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke()
  Start-Sleep -Milliseconds 450
}
function Start-ClipPreview {
  $script:child = Start-Process -FilePath $Exe -PassThru -WindowStyle Hidden
  Wait-ClipCondition { $script:child.Refresh(); $script:child.MainWindowHandle -ne 0 }
  $script:main = $script:window = $script:child.MainWindowHandle
  Assert-ClipOwner $script:main
  [void][QAClip]::ShowWindow($script:main,5)
  [void][QAClip]::SetForegroundWindow($script:main)
}
function Test-ClipCount([int]$Count) {
  # Do not select or print any history content. Check rows and write-back loops.
  $dbFile = Join-Path $profilePath 'clipriva.sqlite3'
  $result = python -c "import sqlite3,sys,pathlib; db=sqlite3.connect(pathlib.Path(sys.argv[1]).as_uri()+'?mode=ro',uri=True); print(db.execute('SELECT COUNT(*) FROM clipboard_items WHERE deleted_at IS NULL').fetchone()[0])" $dbFile 2>$null
  ($LASTEXITCODE -eq 0 -and $result -eq "$Count")
}
function Test-ClipFixtures([int]$Uses) {
  # Return a boolean only. Check both exact synthetic rows, uses and occurrences.
  $dbFile = Join-Path $profilePath 'clipriva.sqlite3'
  $code = @"
import sqlite3,sys,pathlib
db=sqlite3.connect(pathlib.Path(sys.argv[1]).as_uri()+'?mode=ro',uri=True)
rows=db.execute('SELECT COUNT(*), SUM(content=? AND copy_count=?), SUM(content=? AND copy_count=0) FROM clipboard_items WHERE deleted_at IS NULL', ('\u6a59\u8272\u7eb8\u8239 07', int(sys.argv[2]), '\u84dd\u8272\u7b14\u8bb0 12')).fetchone()
events=db.execute('SELECT COUNT(*) FROM clipboard_occurrences').fetchone()[0]
print(int(rows == (2,1,1) and events == 2))
"@
  $result = python -c $code $dbFile $Uses 2>$null
  return $LASTEXITCODE -eq 0 -and $result -eq '1'
}
$detail = ''
$stage = 'register conflict'
$nullHandle = [IntPtr]::Zero
if (![QAClip]::RegisterHotKey($nullHandle,7024,6,32)) { throw 'Cannot reserve default chord' }
try {
  $stage = 'C07 conflict and rebind'
  Start-ClipPreview
  Invoke-ClipControl '快捷键不可用，点此更改'
  Wait-ClipCondition { $null -ne (Find-ClipControl '快捷键') }
  (Find-ClipControl '快捷键').SetFocus()
  Send-ClipTestKey '{HOME}{DOWN}{DOWN}{ENTER}'
  Invoke-ClipControl '应用快捷键'
  Wait-ClipCondition { $null -ne (Find-ClipControl '快捷键已生效') }
  Invoke-ClipControl '剪贴历史'
  $stage = 'consent'
  [Windows.Forms.Clipboard]::SetText('pre-consent fixture')
  Invoke-ClipControl '启用采集'
  Wait-ClipCondition { $null -ne (Find-ClipControl '暂停采集') }
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 0)) { throw 'retroactive read' }
  $stage = 'C05 first capture after contention'
  $first = '橙色纸船 07'
  [Windows.Forms.Clipboard]::SetText($first)
  if (![QAClip]::OpenClipboard($nullHandle)) { throw 'contention fixture unavailable' }
  try { Start-Sleep -Milliseconds 950 } finally { [void][QAClip]::CloseClipboard() }
  Wait-ClipCondition { Test-ClipCount 1 }
  $stage = 'C01 second capture'
  [Windows.Forms.Clipboard]::SetText('蓝色笔记 12')
  Wait-ClipCondition { Test-ClipCount 2 }
  $stage = 'C01 verify two distinct fixtures before search'
  if (!(Test-ClipFixtures 0)) { throw 'Fixture mismatch' }
  $stage = 'C01 hotkey and quick input'
  Send-ClipTestKey '^+j'
  Wait-ClipCondition { [QAClip]::GetForegroundWindow() -ne $script:main }
  $script:window = [QAClip]::GetForegroundWindow()
  Assert-ClipOwner $script:window
  Wait-ClipCondition { $null -ne (Find-ClipControl '搜索历史') }
  $inputBox = Find-ClipControl '搜索历史'
  $inputBox.SetFocus()
  $value = $inputBox.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
  $stage = 'C01 two unfiltered actions'
  Wait-ClipCondition { Test-ClipResults 2 }
  Write-Output "C01 initial $detail"
  $stage = "C01 $QueryDriver input"
  Assert-ClipForeground
  if (!$inputBox.Current.HasKeyboardFocus) { throw 'Search lost focus' }
  if ($QueryDriver -eq 'ValuePattern') {
    $value.SetValue('纸船')
  } else {
    [QAClip]::TypeQuery($script:window, $script:child.Id)
  }
  $stage = "C01 $QueryDriver unique match"
  Wait-ClipCondition { Test-ClipResults 1 }
  Write-Output "C01 filtered $QueryDriver $detail"
  $stage = 'C01 focused Enter and exact readback'
  if (!$inputBox.Current.HasKeyboardFocus -or $value.Current.Value -cne '纸船') { throw 'Search changed' }
  Send-ClipTestKey '{ENTER}'
  Wait-ClipCondition { [Windows.Forms.Clipboard]::GetText() -ceq $first }
  $script:window = $script:main
  $stage = 'C01 stable history and single use'
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 2) -or !(Test-ClipFixtures 1)) { throw 'Write-back mismatch' }
  Write-Output 'C01 exact readback, two original rows, two occurrences, one use'
  $detail = ''
  $stage = 'C02 and C03'
  Invoke-ClipControl '暂停采集'
  [Windows.Forms.Clipboard]::SetText('不要记录这段虚构文字 508')
  Start-Sleep -Seconds 1
  Invoke-ClipControl '恢复采集'
  Start-Sleep -Seconds 1
  [Windows.Forms.Clipboard]::SetText(('password='+'TEST_ONLY_'+'123456'))
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 2)) { throw 'pause or filter failed' }
  [Windows.Forms.Clipboard]::SetText('冲突后再试 📎')
  Wait-ClipCondition { Test-ClipCount 3 }
  $stage = 'C06 clear, exit and reopen'
  Invoke-ClipControl '清空历史'
  Invoke-ClipControl '移入回收站'
  Wait-ClipCondition { Test-ClipCount 0 }
  Invoke-ClipControl '偏好设置'
  Invoke-ClipControl '退出 ClipRiva'
  if (!$script:child.WaitForExit(8000) -or $script:child.ExitCode -ne 0) { throw 'quit failed' }
  Start-ClipPreview
  Wait-ClipCondition { $null -ne (Find-ClipControl '暂无剪贴历史') }
  if (!(Test-ClipCount 0)) { throw 'restart failed' }
  Invoke-ClipControl '偏好设置'
  Invoke-ClipControl '退出 ClipRiva'
  if (!$script:child.WaitForExit(8000) -or $script:child.ExitCode -ne 0) { throw 'quit failed' }
  'PASS disposable Windows clipboard, hotkey and UI integration'
} catch {
  $line = $_.InvocationInfo.ScriptLineNumber
  throw "Disposable check failed at $stage (line $line) $detail"
} finally {
  [void][QAClip]::UnregisterHotKey($nullHandle,7024)
  if ($script:child -and !$script:child.HasExited) { $script:child.Kill() }
}
