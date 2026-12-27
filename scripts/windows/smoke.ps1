# Run only the reviewed ClipRiva executable. No desktop switch, real profile,
# tray, clipboard access, global hotkey, keyboard simulation or screen capture.
#requires -Version 7.2
param([Parameter(Mandatory)][string]$Exe, [switch]$DisposableGitHubRunner)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ([IO.Path]::GetFileName($Exe) -ne 'ClipRiva.exe') { throw 'Unexpected executable' }
if ($DisposableGitHubRunner) {
  . "$PSScriptRoot/hosted.ps1"
  $profilePath = Assert-ClipHostedRunner -DisposableGitHubRunner:$DisposableGitHubRunner
}
if (-not ('ClipRivaSmoke' -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Diagnostics;
using System.IO;

public static class ClipRivaSmoke {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)]
  struct Startup {
    public int cb;
    public string reserved, desktop, title;
    public int x, y, width, height, columns, rows, fill, flags;
    public short show, count;
    public IntPtr data, input, output, error;
  }
  [StructLayout(LayoutKind.Sequential)]
  struct Info { public IntPtr process, thread; public uint pid, tid; }
  delegate bool EnumProc(IntPtr hwnd, IntPtr param);
  [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern IntPtr CreateDesktop(string name, IntPtr device, IntPtr mode, uint flags, uint access, IntPtr security);
  [DllImport("user32.dll")] static extern bool CloseDesktop(IntPtr desktop);
  [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc callback, IntPtr param);
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desktop, EnumProc callback, IntPtr param);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int size);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern bool CreateProcess(string path, string commandLine, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string cwd, ref Startup startup, out Info info);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out uint status);
  [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

  static uint ExitCode(IntPtr handle) {
    if (!GetExitCodeProcess(handle, out uint code)) throw new Exception("Exit status unavailable");
    return code;
  }

  public static void Check(string exe, bool hosted) {
    string mode = hosted ? "hosted/Process.Start" : "private/CreateProcess";
    string name = "ClipRivaTest-" + Guid.NewGuid().ToString("N");
    if (Environment.GetEnvironmentVariable("CLIPRIVA_ISOLATED_SMOKE") != "1")
      throw new Exception("Missing isolated smoke mode");
    IntPtr desktop = IntPtr.Zero;
    Process child = null;
    Info info = new Info();
    try {
      if (hosted) {
        child = Process.Start(new ProcessStartInfo(exe) {
          UseShellExecute = false, CreateNoWindow = true, WorkingDirectory = Path.GetDirectoryName(exe)
        });
        if (child == null) throw new Exception("Hosted launch failed");
        info.process = child.Handle;
        info.pid = (uint)child.Id;
      } else {
        desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x1ff, IntPtr.Zero);
        if (desktop == IntPtr.Zero) throw new Exception("Private desktop unavailable: " + Marshal.GetLastWin32Error());
        Startup si = new Startup { cb = Marshal.SizeOf<Startup>(), desktop = name };
        if (!CreateProcess(exe, null, IntPtr.Zero, IntPtr.Zero, false, 0x08004000, IntPtr.Zero, Path.GetDirectoryName(exe), ref si, out info))
          throw new Exception("Private process failed: " + Marshal.GetLastWin32Error());
      }
      bool main = false, quick = false;
      int windows = 0;
      string State() => mode + " windows=" + windows + " main=" + main + " quick=" + quick;
      for (int i = 0; i < 250; i++) {
        uint wait = WaitForSingleObject(info.process, 200);
        if (wait == 0) throw new Exception(State() + " early exit=" + ExitCode(info.process));
        if (wait != 258) throw new Exception(State() + " child wait failed");
        main = quick = false;
        windows = 0;
        EnumProc observe = (hwnd, param) => {
          GetWindowThreadProcessId(hwnd, out uint pid);
          if (pid != info.pid) return true;
          windows++;
          var title = new StringBuilder(64);
          GetWindowText(hwnd, title, title.Capacity);
          main |= title.ToString() == "ClipRiva ready main";
          quick |= title.ToString() == "ClipRiva ready quick-paste";
          return true;
        };
        bool ok = hosted ? EnumWindows(observe, IntPtr.Zero) : EnumDesktopWindows(desktop, observe, IntPtr.Zero);
        if (!ok) throw new Exception(State() + " window enumeration failed");
        if (!main || !quick) continue;
        // The test process has no tray. Stop it only after both live windows
        // acknowledged IPC in the same pass. This is not a graceful quit test.
        if (WaitForSingleObject(info.process, 0) != 258 || !TerminateProcess(info.process, 0) ||
            WaitForSingleObject(info.process, 3000) != 0 || ExitCode(info.process) != 0)
          throw new Exception(State() + " unexpected stop, status=" + ExitCode(info.process));
        return;
      }
      throw new Exception(State() + " readiness timeout");
    } finally {
      if (info.process != IntPtr.Zero && WaitForSingleObject(info.process, 0) == 258) {
        TerminateProcess(info.process, 1);
        WaitForSingleObject(info.process, 3000);
      }
      if (child != null) child.Dispose();
      else if (info.process != IntPtr.Zero) {
        CloseHandle(info.thread);
        CloseHandle(info.process);
      }
      if (desktop != IntPtr.Zero) CloseDesktop(desktop);
    }
  }
}
"@
}
$previous = @{}
$tempRoot = if ($DisposableGitHubRunner) { $env:RUNNER_TEMP } else { [IO.Path]::GetTempPath() }
$dir = Join-Path $tempRoot ("ClipRiva 测试 " + [guid]::NewGuid())
New-Item -ItemType Directory -Path $dir -ErrorAction Stop | Out-Null
try {
  foreach ($name in 'TEMP','TMP','CLIPRIVA_ISOLATED_SMOKE','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
  }
  $env:TEMP = $env:TMP = $dir
  $env:CLIPRIVA_ISOLATED_SMOKE = '1'
  $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $dir 'WebView'
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--disable-background-networking --disable-component-update --disable-sync'
  if (Test-Path -LiteralPath $env:WEBVIEW2_USER_DATA_FOLDER) { throw 'Reused WebView profile' }
  [ClipRivaSmoke]::Check($Exe, $DisposableGitHubRunner.IsPresent)
  if ($DisposableGitHubRunner -and (Test-Path -LiteralPath $profilePath)) { throw 'Unexpected app profile' }
  $mode = if ($DisposableGitHubRunner) { 'hosted session' } else { 'private desktop' }
  "PASS $mode, both WebView2 windows, React + IPC + isolated SQLite, test stop=0"
} finally {
  foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key]) }
}
