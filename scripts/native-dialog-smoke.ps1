# Test a release build on an interactive Windows desktop. Only click the
# new process's own windows. GPUI draws the toolbar in logical pixels.
param([Parameter(Mandatory)][string]$Exe, [string]$Work = [IO.Path]::GetTempPath())
$Exe = (Resolve-Path -LiteralPath $Exe -ErrorAction Stop).Path
$ErrorActionPreference = 'Stop'
Add-Type -TypeDefinition @'
using System;
using System.Text;
using System.Runtime.InteropServices;
public static class InjektTestWindow {
  private delegate bool WindowEnum(IntPtr hwnd, IntPtr arg);
  [DllImport("user32")] private static extern bool EnumWindows(WindowEnum callback, IntPtr arg);
  [DllImport("user32")] private static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
  [DllImport("user32", CharSet=CharSet.Unicode)] private static extern int GetClassName(IntPtr hwnd, StringBuilder name, int size);
  [DllImport("user32")] private static extern bool IsWindowVisible(IntPtr hwnd);
  [DllImport("user32")] public static extern bool IsWindow(IntPtr hwnd);
  [DllImport("user32")] public static extern bool IsWindowEnabled(IntPtr hwnd);
  [DllImport("user32")] public static extern bool PostMessage(IntPtr hwnd, uint message, IntPtr wParam, IntPtr lParam);
  [DllImport("user32")] public static extern uint GetDpiForWindow(IntPtr hwnd);
  [DllImport("user32")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
  [DllImport("user32")] private static extern bool EnumChildWindows(IntPtr parent, WindowEnum callback, IntPtr arg);
  [DllImport("user32")] private static extern int GetDlgCtrlID(IntPtr hwnd);
  [DllImport("user32", CharSet=CharSet.Unicode)] private static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wParam, string text, uint flags, uint timeout, out IntPtr result);
  // UI Automation can expose the native Edit and Button as generic panes.
  // Match by control ID and class, since the dialog reuses IDs for other widgets.
  private static IntPtr Control(IntPtr dialog, int id, string cls) {
    IntPtr found=IntPtr.Zero;
    EnumChildWindows(dialog, (w, arg) => {
      if (GetDlgCtrlID(w)==id && IsWindowVisible(w) && IsWindowEnabled(w)) {
        var name=new StringBuilder(128); GetClassName(w,name,128);
        if (name.ToString()==cls) { found=w; return false; }
      }
      return true;
    },IntPtr.Zero);
    return found;
  }
  public static bool SetPath(IntPtr dialog, string path) {
    var edit=Control(dialog,1001,"Edit");
    if (edit==IntPtr.Zero) edit=Control(dialog,1148,"Edit");
    var button=Control(dialog,1,"Button");
    if (edit==IntPtr.Zero || button==IntPtr.Zero) return false;
    IntPtr result;
    if (SendMessageTimeout(edit,0x000C,IntPtr.Zero,path,2,2500,out result)==IntPtr.Zero || result==IntPtr.Zero)
      throw new InvalidOperationException("The test file name could not be entered");
    return PostMessage(button,0x00F5,IntPtr.Zero,IntPtr.Zero);
  }
  public static IntPtr Dialog(uint processId) {
    IntPtr found=IntPtr.Zero;
    EnumWindows((w, arg) => {
      uint id; GetWindowThreadProcessId(w, out id);
      if (id == processId && IsWindowVisible(w)) {
        var name=new StringBuilder(128); GetClassName(w,name,128);
        if (name.ToString()=="#32770") { found=w; return false; }
      }
      return true;
    },IntPtr.Zero);
    return found;
  }
}
'@
[void][InjektTestWindow]::SetThreadDpiAwarenessContext([IntPtr](-4))
$env:RUST_BACKTRACE = '1'
$testDir = Join-Path $Work ('native-' + [guid]::NewGuid().ToString('N'))
[void](New-Item -ItemType Directory -Path $testDir)

function Wait-Until($label, [scriptblock]$test) {
    $limit = (Get-Date).AddSeconds(18)
    do { if (& $test) { return }; Start-Sleep -Milliseconds 150 } while ((Get-Date) -lt $limit)
    throw "Timed out waiting for $label"
}
function Start-TestApp($name) {
    $errFile = Join-Path $testDir ($name + '.stderr')
    $proc = Start-Process -FilePath $Exe -WorkingDirectory $testDir -RedirectStandardError $errFile -RedirectStandardOutput (Join-Path $testDir ($name + '.stdout')) -PassThru
    $null = $proc.Handle
    Wait-Until "main window ($name)" { $proc.Refresh(); if ($proc.HasExited) { throw "Startup failed ($name)" }; $proc.MainWindowHandle -ne 0 }
    Start-Sleep -Milliseconds 1100
    return $proc
}
function Click-Client([IntPtr]$handle, $x, $y) {
    $scale = [InjektTestWindow]::GetDpiForWindow($handle) / 96.0
    $packed = [IntPtr]([int]($scale * $x) -bor ([int]($scale * $y) -shl 16))
    [void][InjektTestWindow]::PostMessage($handle, 0x200, [IntPtr]0, $packed)
    Start-Sleep -Milliseconds 75
    [void][InjektTestWindow]::PostMessage($handle, 0x201, [IntPtr]1, $packed)
    Start-Sleep -Milliseconds 75
    [void][InjektTestWindow]::PostMessage($handle, 0x202, [IntPtr]0, $packed)
    Start-Sleep -Milliseconds 250
}
function File-Dialog($proc) {
    Wait-Until 'owned file dialog' {
        if ($proc.HasExited) { throw 'The application quit before showing the dialog' }
        [InjektTestWindow]::Dialog($proc.Id) -ne [IntPtr]::Zero
    }
    Start-Sleep -Milliseconds 600
    return [InjektTestWindow]::Dialog($proc.Id)
}
function Accept-Path([IntPtr]$dialog, [string]$path) {
    Wait-Until 'filename and confirmation controls' { [InjektTestWindow]::SetPath($dialog,$path) }
}
function Close-TestApp($proc, [IntPtr]$window) {
    if (!$proc.HasExited -and [InjektTestWindow]::IsWindow($window)) {
        $modal = [InjektTestWindow]::Dialog($proc.Id)
        if ($modal -ne [IntPtr]::Zero) {
            [void][InjektTestWindow]::PostMessage($modal, 0x111, [IntPtr]2, [IntPtr]0)
            Start-Sleep -Milliseconds 350
        }
        [void][InjektTestWindow]::PostMessage($window,0x10,[IntPtr]0,[IntPtr]0)
        Wait-Until 'test window closed' { ![InjektTestWindow]::IsWindow($window) }
        if (!$proc.WaitForExit(5000)) { throw 'Test process did not exit' }
        if ($null -ne $proc.ExitCode -and $proc.ExitCode -ne 0) { throw "Unexpected exit code $($proc.ExitCode)" }
    }
}
$path = Join-Path $testDir 'native-create.dat'
"Fixture directory: $testDir"
$app = Start-TestApp 'first'
$main = $app.MainWindowHandle
try {
    Click-Client $main 38 66
    $dialog = File-Dialog $app
    Start-Sleep -Seconds 6
    $app.Refresh()
    if ($app.HasExited -or ![InjektTestWindow]::IsWindow($dialog) -or [InjektTestWindow]::IsWindowEnabled($main)) {
        throw 'The owned Save dialog did not stay open across timer ticks.'
    }
    "Save dialog remained open for six seconds"
    [void][InjektTestWindow]::PostMessage($dialog, 0x111, [IntPtr]2, [IntPtr]0)
    Wait-Until 'cancel' { ![InjektTestWindow]::IsWindow($dialog) -and [InjektTestWindow]::IsWindowEnabled($main) }
    Start-Sleep -Milliseconds 450
    if (Get-ChildItem -LiteralPath $testDir -Filter '*.dat') { throw 'Cancel created a file' }
    "Cancel returned to the app"
    Click-Client $main 38 66
    $dialog = File-Dialog $app
    Accept-Path $dialog $path
    Wait-Until 'saved database' { [IO.File]::Exists($path) -and ![InjektTestWindow]::IsWindow($dialog) }
    Start-Sleep -Milliseconds 900
    $b = [IO.File]::ReadAllBytes($path)
    if ($b.Length -lt 48 -or [Text.Encoding]::ASCII.GetString($b,4,4) -ne 'INJ2') { throw 'Unexpected database file' }
    "Created a valid INJ2 header, $($b.Length) bytes"
} finally { Close-TestApp $app $main }
# Only move the temporary fixture's lock file after the first process exits.
# A new lock proves the Open action actually reached the storage engine.
$lock = "$path.injekt-lock"
Move-Item -LiteralPath $lock -Destination "$lock.first"
$app = Start-TestApp 'reopen'
$main = $app.MainWindowHandle
try {
    Click-Client $main 108 66
    $dialog = File-Dialog $app
    Start-Sleep -Seconds 5
    Accept-Path $dialog $path
    Wait-Until 'open dialog completion' { ![InjektTestWindow]::IsWindow($dialog) -and [InjektTestWindow]::IsWindowEnabled($main) }
    Wait-Until 'second process accessed the selected database' { [IO.File]::Exists($lock) }
    Start-Sleep -Seconds 3
    if ([Convert]::ToBase64String($b) -ne [Convert]::ToBase64String([IO.File]::ReadAllBytes($path))) {
        throw 'Opening the database changed its contents'
    }
    $app.Refresh()
    if ($app.HasExited -or !$app.Responding) { throw 'The reopened app stopped responding' }
    "A fresh process reopened the file and remained responsive"
} finally { Close-TestApp $app $main }
$errors = Get-ChildItem -LiteralPath $testDir -Filter '*.stderr' | Select-String -Pattern 'panicked|already borrowed|cannot unwind'
if ($errors) { throw 'A Rust panic was logged in the candidate' }
"PASS: native create, cancel and reopen"
