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
. "$PSScriptRoot/quick-check.ps1"
. "$PSScriptRoot/main-check.ps1"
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
    [FieldOffset(20)] public uint mouseFlags;
  }
  [DllImport("user32.dll")] static extern uint SendInput(uint count, Input[] events, int size);
  public static void TypeQuery(IntPtr window, uint expected) {
    Input[] events = new Input[4];
    int i = 0;
    foreach (char c in "纸船") {
      events[i++] = new Input { type=1, scan=c, flags=4 }; // KEYEVENTF_UNICODE
      events[i++] = new Input { type=1, scan=c, flags=6 }; // + KEYEVENTF_KEYUP
    }
    if (!Active(window, expected) ||
        SendInput(4, events, Marshal.SizeOf<Input>()) != 4) throw new Exception("Query input failed");
  }
  [DllImport("user32.dll")] public static extern bool RegisterHotKey(IntPtr w,int id,uint mod,uint key);
  [DllImport("user32.dll")] public static extern bool UnregisterHotKey(IntPtr w,int id);
  [DllImport("user32.dll")] public static extern bool OpenClipboard(IntPtr w);
  [DllImport("user32.dll")] public static extern bool CloseClipboard();
  [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
  delegate bool EnumProc(IntPtr w, IntPtr param);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr param);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)]
  static extern int GetWindowText(IntPtr w, System.Text.StringBuilder text, int size);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr w, uint flags);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsIconic(IntPtr w);
  public static bool Top(IntPtr w) => w != IntPtr.Zero && GetAncestor(w, 2) == w;
  public static bool Visible(IntPtr w) => IsWindowVisible(w) && !IsIconic(w);
  public static bool Active(IntPtr w, uint expected) =>
    Top(w) && Visible(w) && GetWindowThreadProcessId(w, out uint owner) != 0 &&
    owner == expected && GetForegroundWindow() == w;

  // Match the configured top-level title only inside this instance. Include
  // hidden windows in the count so loss of visibility is reported separately.
  public static int QuickWindows(uint expected, out IntPtr target) {
    return CountWindows(expected, true, out target);
  }
  public static int MainWindows(uint expected, out IntPtr target) {
    return CountWindows(expected, false, out target);
  }
  static int CountWindows(uint expected, bool quick, out IntPtr target) {
    IntPtr found = IntPtr.Zero;
    int count = 0;
    if (!EnumWindows((w, _) => {
      if (GetWindowThreadProcessId(w, out uint owner) != 0 && owner == expected) {
        var title = new System.Text.StringBuilder(64);
        GetWindowText(w, title, title.Capacity);
        if (quick ? title.ToString() == "ClipRiva 快速搜索" : title.ToString() == "ClipRiva") {
          count++; found = w;
        }
      }
      return true;
    }, IntPtr.Zero)) throw new Exception("Window enumeration failed");
    target = count == 1 ? found : IntPtr.Zero;
    return count;
  }
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w,int how);
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr w);
  [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr w);
  [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr w,out uint pid);
  public static bool Main(IntPtr w, uint expected) =>
    Top(w) && MainWindows(expected, out IntPtr found) == 1 && found == w;
  public static void ShowMain(IntPtr w, uint expected) {
    if (!Main(w, expected)) throw new Exception("Changed main window");
    if (!IsWindowVisible(w)) ShowWindow(w, 4); // SW_SHOWNOACTIVATE
  }

  // Dedicated VM only. If Windows declines a normal foreground request,
  // allow one verified non-client title-bar click. Never click client content.
  [StructLayout(LayoutKind.Sequential)]
  struct TitleBar {
    public uint size;
    public int left, top, right, bottom;
    public uint state, reserved, minimize, maximize, help, close;
  }
  [StructLayout(LayoutKind.Sequential)] struct Point { public int x, y; }
  [DllImport("user32.dll")] static extern bool GetTitleBarInfo(IntPtr w, ref TitleBar bar);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point pt);
  [DllImport("user32.dll")] static extern bool GetCursorPos(out Point pt);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)]
  static extern IntPtr SendMessageTimeout(IntPtr w, uint message, IntPtr wp, IntPtr lp,
    uint flags, uint timeout, out UIntPtr result);
  static bool Caption(IntPtr w, uint expected, Point pt) {
    if (!Main(w,expected) || !Visible(w) || !IsWindowEnabled(w) || WindowFromPoint(pt) != w ||
        pt.x < short.MinValue || pt.x > short.MaxValue || pt.y < short.MinValue || pt.y > short.MaxValue)
      return false;
    var lp = new IntPtr((pt.x & 65535) | (pt.y << 16));
    return SendMessageTimeout(w, 0x84, IntPtr.Zero, lp, 3, 300, out UIntPtr hit) != IntPtr.Zero &&
      hit.ToUInt64() == 2; // WM_NCHITTEST == HTCAPTION
  }
  public static int ActivateMain(IntPtr w, uint expected) {
    if (!Main(w,expected) || !Visible(w) || !IsWindowEnabled(w)) return -1;
    if (Active(w,expected)) return 0;
    if (SetForegroundWindow(w) || Active(w,expected)) return 1;
    var bar = new TitleBar { size = (uint)Marshal.SizeOf<TitleBar>() };
    if (!GetTitleBarInfo(w, ref bar) || (bar.state & 0x18001) != 0 ||
        bar.right <= bar.left || bar.bottom <= bar.top) return -2;
    var pt = new Point { x=(bar.left+bar.right)/2, y=(bar.top+bar.bottom)/2 };
    if (!Caption(w,expected,pt) || !SetCursorPos(pt.x,pt.y) ||
        !GetCursorPos(out Point now) || now.x != pt.x || now.y != pt.y ||
        !Caption(w,expected,now)) return -3;
    if (Active(w,expected)) return 1;
    Input[] click = { new Input { mouseFlags=2 }, new Input { mouseFlags=4 } };
    return SendInput(2,click,Marshal.SizeOf<Input>()) == 2 ? 2 : -4;
  }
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
  if ($Window -eq [IntPtr]::Zero -or $owner -ne $script:child.Id) { throw 'Unexpected foreground process' }
}
function Assert-ClipForeground {
  Assert-ClipOwner $script:window
  if ($script:window -eq $script:main -and ![QAClip]::Main($script:main,$script:child.Id)) {
    throw 'Main window no longer unique'
  }
  if (![QAClip]::Active($script:window,$script:child.Id)) { throw 'Unexpected foreground window' }
}
function Send-ClipTestKey([string]$Keys) {
  Assert-ClipForeground
  [Windows.Forms.SendKeys]::SendWait($Keys)
}
function Find-ClipNodes($Root, [string]$Name) {
  $filter = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty,$Name)
  return ,$Root.FindAll([Windows.Automation.TreeScope]::Descendants,$filter)
}
function Read-ClipQuick($State, [int]$Count) {
  $w = [IntPtr]::Zero
  $State.windows = [QAClip]::QuickWindows($script:child.Id,[ref]$w)
  if ($State.windows -ne 1 -or $w -eq [IntPtr]::Zero -or $w -eq $script:main) { return }
  if ($script:window -eq [IntPtr]::Zero) { $script:window = $w }
  [uint32]$owner = 0
  [void][QAClip]::GetWindowThreadProcessId($w,[ref]$owner)
  $State.target = $w -eq $script:window
  $State.owner = $owner -eq $script:child.Id
  $State.top = [QAClip]::Top($w)
  $State.visible = [QAClip]::Visible($w)
  $State.fg = [QAClip]::GetForegroundWindow() -eq $w
  if (!$State.target -or !$State.owner -or !$State.top -or !$State.visible -or !$State.fg) { return }

  $scope = [Windows.Automation.TreeScope]::Descendants
  $all = [Windows.Automation.Condition]::TrueCondition
  $root = [Windows.Automation.AutomationElement]::FromHandle($w)
  $State.rootNodes = $root.FindAll($scope,$all).Count
  $State.rootRead = $true
  $fields = Find-ClipNodes $root '搜索历史'
  $State.inputs = $fields.Count
  if (!$State.rootNodes -or $State.inputs -ne 1) { return }
  $field = $fields[0]
  $State.focus = $field.Current.HasKeyboardFocus
  $State.enabled = $field.Current.IsEnabled
  $State.onScreen = !$field.Current.IsOffscreen
  if ($field.Current.ControlType -ne [Windows.Automation.ControlType]::Edit) { return }

  # Anchor the current input to its WebView document and native top-level
  # window. A disconnected provider can still report focus and old results.
  $walker = [Windows.Automation.TreeWalker]::RawViewWalker
  $node = $field
  $doc = $null
  for ($depth=0; $depth -lt 48; $depth++) {
    $node = $walker.GetParent($node)
    if (!$node) { break }
    if (!$doc -and $node.Current.ControlType -eq [Windows.Automation.ControlType]::Document) { $doc = $node }
    if ($node.Current.NativeWindowHandle -eq $w.ToInt64()) {
      $State.ancestry = $null -ne $doc
      break
    }
  }
  if (!$State.ancestry) { return }
  $State.docVisible = !$doc.Current.IsOffscreen
  $State.docNodes = $doc.FindAll($scope,$all).Count
  $State.docRead = $true
  $edits = Find-ClipNodes $doc '搜索历史'
  $State.live = $edits.Count -eq 1 -and [Windows.Automation.Automation]::Compare($field,$edits[0])
  if (!$State.live -or !$State.docVisible) { return }

  $buttons = Find-ClipNodes $doc '恢复到剪贴板'
  $State.buttons = $buttons.Count
  foreach ($button in $buttons) {
    $item = $button.Current
    if ($item.ControlType -eq [Windows.Automation.ControlType]::Button -and
        $item.IsEnabled -and !$item.IsOffscreen) { $State.usable++ }
  }
  $query = if ($Count -eq 1) { '纸船' } else { '' }
  $label = if ($Count -eq 1) { '匹配结果，1 条' } else { '快速搜索，2 条' }
  $State.clear = (Find-ClipNodes $doc '清除搜索').Count -gt 0
  $State.region = (Find-ClipNodes $doc $label).Count -gt 0
  $State.loading = (Find-ClipNodes $doc '正在读取').Count -gt 0
  $State.empty = (Find-ClipNodes $doc '没有匹配的记录').Count -gt 0
  $State.error = (Find-ClipNodes $doc '本地数据读取失败，请重试').Count -gt 0
  $value = $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
  $State.input = $value.Current.Value -ceq $query
  $docId = $doc.GetRuntimeId()
  $fieldId = $field.GetRuntimeId()
  if (!$docId.Length -or !$fieldId.Length) { return }
  $identity = ($docId -join ',') + '/' + ($fieldId -join ',')
  # Reconnect after reading results. Neither a retained document nor a
  # previously focused edit is proof that this window is still usable.
  $fresh = [Windows.Automation.AutomationElement]::FromHandle($w)
  $now = Find-ClipNodes $fresh '搜索历史'
  $State.connected = $now.Count -eq 1 -and [Windows.Automation.Automation]::Compare($field,$now[0])
  if (!$State.connected) { return }
  $State.stillActive = $now[0].Current.HasKeyboardFocus -and !$now[0].Current.IsOffscreen -and
    $now[0].Current.IsEnabled -and !$doc.Current.IsOffscreen -and [QAClip]::Active($w,$script:child.Id)
  return @{ Field=$now[0]; Identity=$identity }
}
function Wait-ClipQuick([int]$Expected) {
  Wait-ClipCondition {
    try { return $null -ne (Get-ClipQuickField $Expected) }
    catch [Windows.Automation.ElementNotAvailableException] {
      # A row vanished during enumeration. Discard the entire sample. A
      # timeout or a provider error at the actual action remains fatal.
      $script:invalidated++
      return $false
    }
  }
}
function Read-ClipButton([string]$Name) {
  if ($script:window -ne $script:main) { throw 'Main window required' }
  Assert-ClipForeground
  $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
  $nodes = Find-ClipNodes $root $Name
  $buttons = @(foreach ($node in $nodes) {
    if ($node.Current.ControlType -eq [Windows.Automation.ControlType]::Button) { $node }
  })
  $result = @{ Matches=$buttons.Count; Enabled=$false; Visible=$false; Pattern=$null }
  if ($buttons.Count -eq 1) {
    $result.Enabled = $buttons[0].Current.IsEnabled
    $result.Visible = !$buttons[0].Current.IsOffscreen
    if ($result.Enabled -and $result.Visible) {
      $result.Pattern = $buttons[0].GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern)
    }
  }
  return $result
}
function Read-ClipProfile {
  # Read-only predicates. Never return stored values or history text.
  $dbFile = Join-Path $profilePath 'clipriva.sqlite3'
  $code = @"
import pathlib,sqlite3,sys
db=sqlite3.connect(pathlib.Path(sys.argv[1]).as_uri()+'?mode=ro',uri=True)
row=db.execute('''SELECT
 (SELECT COUNT(*) FROM clipboard_items WHERE deleted_at IS NULL)=0,
 (SELECT COUNT(*) FROM clipboard_items WHERE deleted_at IS NOT NULL)=3,
 onboarding_completed=1, capture_paused=0, quick_paste_shortcut='Ctrl+Shift+J'
 FROM capture_preferences WHERE singleton=1''').fetchone()
print(''.join(str(i) for i in row))
"@
  $bits = python -c $code $dbFile 2>$null
  if ($LASTEXITCODE -ne 0 -or $bits -notmatch '^[01]{5}$') { throw 'Profile read failed' }
  return @{liveZero=$bits[0] -eq '1'; recycledThree=$bits[1] -eq '1'; enabled=$bits[2] -eq '1';
    unpaused=$bits[3] -eq '1'; rebound=$bits[4] -eq '1'}
}
function Test-ClipVisibleName($Root, [string]$Name) {
  foreach ($node in (Find-ClipNodes $Root $Name)) {
    if (!$node.Current.IsOffscreen) { return $true }
  }
  return $false
}
function Test-ClipEmptyHeading($Root) {
  # Some providers merge a heading into the document text. Require the
  # exact message in a visible range, never just absence of restore actions.
  $text = '暂无剪贴历史'
  if ((Find-ClipNodes $Root $text).Count) { return Test-ClipVisibleName $Root $text }
  $filter = [Windows.Automation.PropertyCondition]::new(
    [Windows.Automation.AutomationElement]::ControlTypeProperty,[Windows.Automation.ControlType]::Document)
  $docs = $Root.FindAll([Windows.Automation.TreeScope]::Descendants,$filter)
  if ($docs.Count -ne 1 -or $docs[0].Current.IsOffscreen) { return $false }
  $pattern = $null
  if (!$docs[0].TryGetCurrentPattern([Windows.Automation.TextPattern]::Pattern,[ref]$pattern)) {
    return $false
  }
  foreach ($range in $pattern.GetVisibleRanges()) {
    $hit = $range.FindText($text,$false,$false)
    if ($hit -and $hit.GetBoundingRectangles().Length -gt 0) { return $true }
  }
  return $false
}
function Test-ClipLoaded($Root, [string]$CaptureButton) {
  if (Test-ClipVisibleName $Root '本地数据读取失败，请重试') { throw 'History read failed' }
  return !(Test-ClipVisibleName $Root '正在读取') -and !(Test-ClipVisibleName $Root '正在读取…') -and
    (Test-ClipVisibleName $Root '搜索历史') -and
    $null -ne (Read-ClipButton '偏好设置').Pattern -and
    $null -ne (Read-ClipButton $CaptureButton).Pattern
}
function Test-ClipEmpty {
  Assert-ClipForeground
  $s = Read-ClipProfile
  $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
  $s.loaded = Test-ClipLoaded $root '暂停采集'
  $s.empty = Test-ClipEmptyHeading $root
  $clear = Read-ClipButton '清空历史'
  $s.clearDisabled = $clear.Matches -eq 1 -and $clear.Visible -and !$clear.Enabled
  $s.restore = (Find-ClipNodes $root '恢复到剪贴板').Count
  $s.confirm = (Find-ClipNodes $root '全部移入回收站').Count
  $s.active = [QAClip]::Active($script:main,$script:child.Id)
  return Test-ClipEmptyState $s
}
function Read-ClipCombo {
  Assert-ClipForeground
  $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
  $fields = Find-ClipNodes $root '快捷键'
  $script:detail = "selectors=$($fields.Count)"
  if ($fields.Count -ne 1) { return }
  $field = $fields[0]
  $item = $field.Current
  $usable = $item.ControlType -eq [Windows.Automation.ControlType]::ComboBox -and
    $item.IsEnabled -and !$item.IsOffscreen -and $item.IsKeyboardFocusable
  $script:detail += " usable=$usable focused=$($item.HasKeyboardFocus)"
  if (!$usable) { return }
  $id = $field.GetRuntimeId()
  if (!$id.Length) { return }
  return @{Field=$field; Identity=($id -join ','); Focused=$item.HasKeyboardFocus}
}
function Test-ClipBinding([string]$Step) {
  Assert-ClipForeground
  $s = Read-ClipProfile
  $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
  $s.combo = $null -ne (Read-ClipCombo)
  $s.conflict = Test-ClipVisibleName $root '当前快捷键不可用'
  $s.pending = Test-ClipVisibleName $root '待应用 Ctrl + Shift + J'
  $s.saved = Test-ClipVisibleName $root '已生效 Ctrl + Shift + J'
  $s.warning = Test-ClipVisibleName $root '快捷键不可用，点此更改'
  $s.history = Test-ClipLoaded $root '启用采集'
  $s.active = [QAClip]::Active($script:main,$script:child.Id)
  return Test-ClipBindingState $s $Step
}
function Read-ClipMainState {
  $w = [IntPtr]::Zero
  $count = [QAClip]::MainWindows($script:child.Id,[ref]$w)
  [uint32]$owner = 0
  if ($w -ne [IntPtr]::Zero) { [void][QAClip]::GetWindowThreadProcessId($w,[ref]$owner) }
  return @{ windows=$count; same=$w -eq $script:main; owned=$owner -eq $script:child.Id
    top=[QAClip]::Top($w); visible=[QAClip]::Visible($w); active=[QAClip]::Active($w,$script:child.Id) }
}
function Start-ClipPreview([string]$Case, [string]$CaptureButton) {
  $script:stage = "$Case launch"
  $script:detail = ''
  $script:main = $script:window = [IntPtr]::Zero
  $script:child = Start-Process -FilePath $Exe -PassThru -WindowStyle Hidden
  $script:stage = "$Case unique main window"
  Wait-ClipCondition {
    $w = [IntPtr]::Zero
    $count = [QAClip]::MainWindows($script:child.Id,[ref]$w)
    $script:detail = "windows=$count top=$([QAClip]::Top($w))"
    if ($count -ne 1 -or ![QAClip]::Top($w)) { return $false }
    $script:main = $script:window = $w
    return $true
  }
  Assert-ClipOwner $script:main
  $script:stage = "$Case main visible and owned"
  [QAClip]::ShowMain($script:main,$script:child.Id)
  Confirm-ClipMain $Case $CaptureButton
}
function Confirm-ClipMain([string]$Case, [string]$CaptureButton) {
  $script:stage = "$Case confirm main identity"
  if ($script:window -ne $script:main) { throw 'Main required' }
  Wait-ClipCondition { Test-ClipMainState (Read-ClipMainState) -BeforeActivation }
  $script:stage = "$Case main activation"
  $method = [QAClip]::ActivateMain($script:main,$script:child.Id)
  $script:detail += " activation=$method"
  if ($method -lt 0) { throw 'Refused activation' }
  $script:stage = "$Case confirm foreground"
  Wait-ClipCondition { Test-ClipMainState (Read-ClipMainState) }
  Write-Output "$script:stage activation=$method $script:detail"
  $script:stage = "$Case history loaded"
  Wait-ClipObservation {
    Assert-ClipForeground
    $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
    $ready = Test-ClipLoaded $root $CaptureButton
    $script:detail = "loaded=$ready"
    return $ready
  }
  Assert-ClipForeground
  Write-Output "$script:stage $script:detail"
}
function Test-ClipSecondLaunch {
  # This is only called on the guarded VM, with capture still disabled.
  Assert-ClipForeground
  $second = Start-Process -FilePath $Exe -PassThru -WindowStyle Hidden
  try {
    if (!$second.WaitForExit(8000)) { throw 'Second launch timeout' }
    $script:detail = "duplicateExit=$($second.ExitCode) primaryAlive=$(!$script:child.HasExited)"
    if ($second.ExitCode -ne 0 -or $script:child.HasExited) { throw 'Unexpected instance state' }
    Assert-ClipForeground
    Wait-ClipObservation { $null -ne (Read-ClipButton '启用采集').Pattern }
    if (@(Get-Process -Name ClipRiva).Count -ne 1) { throw 'Unexpected process count' }
    Write-Output "Instance $script:detail"
    $script:detail = ''
  } finally {
    if (!$second.HasExited) { $second.Kill() }
    $second.Dispose()
  }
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
$invalidated = 0
$querySent = $enterSent = $false
$stage = 'register conflict'
$nullHandle = [IntPtr]::Zero
if (![QAClip]::RegisterHotKey($nullHandle,7024,6,32)) { throw 'Cannot reserve default chord' }
try {
  Start-ClipPreview 'C07 initial' '启用采集'
  $stage = 'C07 conflict warning'
  Wait-ClipObservation { $null -ne (Get-ClipReadyButton '快捷键不可用，点此更改') }
  $stage = 'C07 open conflict settings'
  Invoke-ClipChecked '快捷键不可用，点此更改' { Test-ClipBinding Conflict }
  $stage = 'C07 focus shortcut selector'
  Select-ClipShortcut
  $stage = 'C07 verify pending shortcut before save'
  Wait-ClipObservation { Test-ClipBinding Selected }
  Write-Output "$stage $detail"
  $stage = 'C07 save and verify persisted binding'
  Invoke-ClipChecked '应用快捷键' { Test-ClipBinding Saved }
  $stage = 'C07 return to history without conflict'
  Invoke-ClipChecked '剪贴历史' { Test-ClipBinding History }
  $stage = 'second launch before consent'
  Test-ClipSecondLaunch
  $stage = 'consent'
  [Windows.Forms.Clipboard]::SetText('pre-consent fixture')
  Invoke-ClipChecked '启用采集' { $null -ne (Read-ClipButton '暂停采集').Pattern }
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
  $stage = 'C07 verify saved binding before C01 hotkey'
  if (!(Read-ClipProfile).rebound) { throw 'Binding changed' }
  $stage = 'C01 hotkey and quick input'
  Send-ClipTestKey '^+j'
  $script:quickIdentity = $null
  $script:window = [IntPtr]::Zero
  # The app focuses search on open. Asking UIA to focus it again can detach
  # the accessible tree. Wait for readiness, then recheck at each action.
  $stage = 'C01 two unfiltered actions'
  Wait-ClipQuick 2
  Write-Output 'C07 rebound shortcut opened the focused quick window'
  Write-Output "C01 initial invalidated=$invalidated $detail"
  $stage = "C01 $QueryDriver input"
  $field = Get-ClipQuickField 2
  if (!$field) { throw 'Quick window changed before input' }
  if ($QueryDriver -eq 'ValuePattern') {
    $value = $field.GetCurrentPattern([Windows.Automation.ValuePattern]::Pattern)
    Assert-ClipForeground
    if (!$field.Current.HasKeyboardFocus -or $field.Current.IsOffscreen) { throw 'Search lost focus' }
    $value.SetValue('纸船')
  } else {
    [QAClip]::TypeQuery($script:window, $script:child.Id)
  }
  $querySent = $true
  $stage = "C01 $QueryDriver unique match"
  Wait-ClipQuick 1
  Write-Output "C01 filtered $QueryDriver invalidated=$invalidated $detail"
  $stage = 'C01 focused Enter'
  if ($null -eq (Get-ClipQuickField 1)) { throw 'Quick window changed before Enter' }
  Send-ClipTestKey '{ENTER}'
  $enterSent = $true
  $stage = 'C01 popup dismissed after restore'
  Wait-ClipCondition { ![QAClip]::Visible($script:window) }
  $stage = 'C01 exact readback after dismissal'
  Wait-ClipExactText $first { [Windows.Forms.Clipboard]::GetText() }
  Write-Output "$stage $detail"
  $script:window = $script:main
  $stage = 'C01 stable history and single use'
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 2) -or !(Test-ClipFixtures 1)) { throw 'Write-back mismatch' }
  Write-Output 'C01 exact readback, two original rows, two occurrences, one use'
  $detail = ''
  Confirm-ClipMain 'C02 return' '暂停采集'
  $stage = 'C02 pause'
  Invoke-ClipChecked '暂停采集' { $null -ne (Read-ClipButton '恢复采集').Pattern }
  [Windows.Forms.Clipboard]::SetText('不要记录这段虚构文字 508')
  Start-Sleep -Seconds 1
  $stage = 'C02 resume'
  Invoke-ClipChecked '恢复采集' { $null -ne (Read-ClipButton '暂停采集').Pattern }
  Start-Sleep -Seconds 1
  $stage = 'C03 sensitive filter'
  [Windows.Forms.Clipboard]::SetText(('password='+'TEST_ONLY_'+'123456'))
  Start-Sleep -Seconds 1
  if (!(Test-ClipCount 2)) { throw 'pause or filter failed' }
  [Windows.Forms.Clipboard]::SetText('冲突后再试 📎')
  Wait-ClipCondition { Test-ClipCount 3 }
  $stage = 'C06 refreshed history before clear'
  Wait-ClipObservation {
    Assert-ClipForeground
    $root = [Windows.Automation.AutomationElement]::FromHandle($script:main)
    (Find-ClipNodes $root '恢复到剪贴板').Count -eq 3 -and
      (Find-ClipNodes $root '全部移入回收站').Count -eq 0
  }
  $stage = 'C06 open bulk confirmation'
  Invoke-ClipChecked '清空历史' {
    $null -ne (Read-ClipButton '全部移入回收站').Pattern -and (Test-ClipCount 3)
  }
  $stage = 'C06 confirm all three moved to recycle bin'
  Invoke-ClipChecked '全部移入回收站' { Test-ClipEmpty }
  $stage = 'C06 open preferences before restart'
  Invoke-ClipChecked '偏好设置' { $null -ne (Read-ClipButton '退出 ClipRiva').Pattern }
  $stage = 'C06 clean exit before restart'
  Invoke-ClipChecked '退出 ClipRiva' -Quit
  $stage = 'C06 reopen the same profile'
  Start-ClipPreview 'C06 restart' '暂停采集'
  $stage = 'C06 verify empty history and three recycled rows'
  Wait-ClipObservation { Test-ClipEmpty }
  Write-Output "$stage $detail"
  $stage = 'C06 open preferences after restart'
  Invoke-ClipChecked '偏好设置' { $null -ne (Read-ClipButton '退出 ClipRiva').Pattern }
  $stage = 'C06 final clean exit'
  Invoke-ClipChecked '退出 ClipRiva' -Quit
  'PASS disposable Windows clipboard, hotkey and UI integration'
} catch {
  $line = $_.InvocationInfo.ScriptLineNumber
  if ($stage -like 'C01 *') {
    $active = !$script:child.HasExited -and [QAClip]::Active($script:window,$script:child.Id)
    Write-Output "C01 querySent=$querySent enterSent=$enterSent activeNow=$active invalidated=$invalidated $detail"
  }
  if ($stage -like 'C06 *' -or $stage -like 'C07 *') {
    Write-Output "Main alive=$(!$script:child.HasExited) invalidated=$invalidated $detail"
  }
  throw "Disposable check failed at $stage (line $line) $detail"
} finally {
  [void][QAClip]::UnregisterHotKey($nullHandle,7024)
  if ($script:child -and !$script:child.HasExited) { $script:child.Kill() }
}
