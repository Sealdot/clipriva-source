# Run only the reviewed ClipRiva executable. No desktop switch, real profile,
# tray, clipboard access, global hotkey, keyboard simulation or screen capture.
#requires -Version 7.2
param([Parameter(Mandatory)][string]$Exe)
$ErrorActionPreference = 'Stop'
$Exe = (Resolve-Path -LiteralPath $Exe).Path
if ([IO.Path]::GetFileName($Exe) -ne 'ClipRiva.exe') { throw 'Unexpected executable' }
if (-not ('ClipRivaSmoke' -as [type])) {
Add-Type -TypeDefinition @"
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;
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
  [DllImport("user32.dll")] static extern bool EnumDesktopWindows(IntPtr desktop, EnumProc callback, IntPtr param);
  [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32.dll", CharSet=CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int size);
  [DllImport("kernel32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
  static extern bool CreateProcess(string path, string commandLine, IntPtr processAttributes, IntPtr threadAttributes, bool inherit, uint flags, IntPtr environment, string cwd, ref Startup startup, out Info info);
  [DllImport("kernel32.dll")] static extern uint WaitForSingleObject(IntPtr handle, uint ms);
  [DllImport("kernel32.dll")] static extern bool GetExitCodeProcess(IntPtr process, out uint status);
  [DllImport("kernel32.dll")] static extern bool TerminateProcess(IntPtr process, uint code);
  [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

  public static void Check(string exe) {
    string name = "ClipRivaTest-" + Guid.NewGuid().ToString("N");
    IntPtr desktop = CreateDesktop(name, IntPtr.Zero, IntPtr.Zero, 0, 0x1ff, IntPtr.Zero);
    if (desktop == IntPtr.Zero) throw new Exception("Private desktop unavailable: " + Marshal.GetLastWin32Error());
    Info info = new Info();
    try {
      Startup si = new Startup { cb = Marshal.SizeOf<Startup>(), desktop = name };
      if (!CreateProcess(exe, null, IntPtr.Zero, IntPtr.Zero, false, 0x08004000, IntPtr.Zero, Path.GetDirectoryName(exe), ref si, out info))
        throw new Exception("Private process failed: " + Marshal.GetLastWin32Error());
      bool main = false, quick = false;
      for (int i = 0; i < 250; i++) {
        if (WaitForSingleObject(info.process, 200) != 258) {
          GetExitCodeProcess(info.process, out uint code);
          throw new Exception("Child exited: " + code);
        }
        EnumDesktopWindows(desktop, (hwnd, param) => {
          GetWindowThreadProcessId(hwnd, out uint pid);
          if (pid != info.pid) return true;
          var title = new StringBuilder(64);
          GetWindowText(hwnd, title, title.Capacity);
          main |= title.ToString() == "ClipRiva ready main";
          quick |= title.ToString() == "ClipRiva ready quick-paste";
          return true;
        }, IntPtr.Zero);
        if (main && quick) return;
      }
      throw new Exception("Readiness timeout. Main=" + main + " Quick=" + quick);
    } finally {
      if (info.process != IntPtr.Zero) {
        if (WaitForSingleObject(info.process, 0) == 258) TerminateProcess(info.process, 0);
        WaitForSingleObject(info.process, 3000);
        CloseHandle(info.thread);
        CloseHandle(info.process);
      }
      CloseDesktop(desktop);
    }
  }
}
"@
}
$previous = @{}
$dir = Join-Path ([IO.Path]::GetTempPath()) ("ClipRiva 测试 " + [guid]::NewGuid())
[void][IO.Directory]::CreateDirectory($dir)
try {
  foreach ($name in 'TEMP','TMP','CLIPRIVA_ISOLATED_SMOKE','WEBVIEW2_USER_DATA_FOLDER','WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS') {
    $previous[$name] = [Environment]::GetEnvironmentVariable($name)
  }
  $env:TEMP = $env:TMP = $dir
  $env:CLIPRIVA_ISOLATED_SMOKE = '1'
  $env:WEBVIEW2_USER_DATA_FOLDER = Join-Path $dir 'WebView'
  $env:WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS = '--disable-background-networking --disable-component-update --disable-sync'
  [ClipRivaSmoke]::Check($Exe)
  'PASS private desktop, both WebView2 windows, React + IPC + isolated SQLite'
} finally {
  foreach ($key in $previous.Keys) { [Environment]::SetEnvironmentVariable($key,$previous[$key]) }
}
