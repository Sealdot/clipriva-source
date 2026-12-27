#requires -Version 7.2
# DESTRUCTIVE to the session clipboard. Only for a disposable, fresh GitHub-hosted VM.
# No arbitrary paths or clipboard contents are echoed. Never run on a shared desktop.
param([Parameter(Mandatory)][string]$Exe, [switch]$DisposableGitHubRunner)
$ErrorActionPreference = 'Stop'
if (!$DisposableGitHubRunner -or $env:GITHUB_ACTIONS -ne 'true' -or
    $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:CLIPRIVA_ISOLATED_SMOKE -or $env:WEBVIEW2_USER_DATA_FOLDER -or
    [Threading.Thread]::CurrentThread.ApartmentState -ne 'STA') {
  throw 'Requires a fresh, dedicated GitHub-hosted Windows VM and pwsh -STA'
}
$Exe = (Resolve-Path -LiteralPath $Exe).Path
$profilePath = Join-Path ([Environment]::GetFolderPath('LocalApplicationData')) 'com.clipriva.desktop.windows-preview'
if ((Test-Path -LiteralPath $profilePath) -or (Get-Process -Name ClipRiva -ErrorAction SilentlyContinue)) {
  throw 'Refusing to reuse a profile or process'
}
Add-Type -AssemblyName UIAutomationClient,UIAutomationTypes,System.Windows.Forms
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
public static class QAClip {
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
function Send-ClipTestKey([string]$Keys) {
  Assert-ClipOwner ([QAClip]::GetForegroundWindow())
  [Windows.Forms.SendKeys]::SendWait($Keys)
  Start-Sleep -Milliseconds 350
}
function Find-ClipControl([string]$Name) {
  Assert-ClipOwner $script:window
  $ui = [Windows.Automation.AutomationElement]::FromHandle($script:window)
  $cond = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
  $ui.FindFirst([Windows.Automation.TreeScope]::Descendants,$cond)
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
  $stage = 'C01 capture and C05 contention'
  $first = '橙色纸船 07'
  [Windows.Forms.Clipboard]::SetText($first)
  if (![QAClip]::OpenClipboard($nullHandle)) { throw 'contention fixture unavailable' }
  try { Start-Sleep -Milliseconds 950 } finally { [void][QAClip]::CloseClipboard() }
  Wait-ClipCondition { Test-ClipCount 1 }
  [Windows.Forms.Clipboard]::SetText('蓝色笔记 12')
  Wait-ClipCondition { Test-ClipCount 2 }
  Send-ClipTestKey '^+j'
  Wait-ClipCondition { [QAClip]::GetForegroundWindow() -ne $script:main }
  $script:window = [QAClip]::GetForegroundWindow()
  Assert-ClipOwner $script:window
  Wait-ClipCondition { $null -ne (Find-ClipControl '搜索历史') }
  $inputBox = Find-ClipControl '搜索历史'
  $inputBox.SetFocus()
  $value = $inputBox.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
  $value.SetValue('纸船')
  # A fixed delay can fire Enter during an IPC refresh. Wait for the two
  # synthetic rows to filter down to one actionable result.
  Wait-ClipCondition {
    Assert-ClipOwner $script:window
    $ui = [Windows.Automation.AutomationElement]::FromHandle($script:window)
    $matchesName = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,'恢复到剪贴板')
    $value.Current.Value -ceq '纸船' -and
      $ui.FindAll([Windows.Automation.TreeScope]::Descendants,$matchesName).Count -eq 1
  }
  Send-ClipTestKey '{ENTER}'
  Wait-ClipCondition { [Windows.Forms.Clipboard]::GetText() -ceq $first }
  $script:window = $script:main
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 2)) { throw 'loop' }
  $check = python -c "import sqlite3,sys,pathlib; db=sqlite3.connect(pathlib.Path(sys.argv[1]).as_uri()+'?mode=ro',uri=True); print(db.execute('SELECT COUNT(*) FROM clipboard_occurrences').fetchone()[0])" (Join-Path $profilePath 'clipriva.sqlite3') 2>$null
  if ($LASTEXITCODE -ne 0 -or $check -ne '2') { throw 'duplicate occurrence' }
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
  if (!$script:child.WaitForExit(8000)) { throw 'quit failed' }
  Start-ClipPreview
  Wait-ClipCondition { $null -ne (Find-ClipControl '暂无剪贴历史') }
  if (!(Test-ClipCount 0)) { throw 'restart failed' }
  Invoke-ClipControl '偏好设置'
  Invoke-ClipControl '退出 ClipRiva'
  if (!$script:child.WaitForExit(8000)) { throw 'quit failed' }
  'PASS disposable Windows clipboard, hotkey and UI integration'
} catch {
  throw "Disposable check failed at $stage"
} finally {
  [void][QAClip]::UnregisterHotKey($nullHandle,7024)
  if ($script:child -and !$script:child.HasExited) { $script:child.Kill() }
}
