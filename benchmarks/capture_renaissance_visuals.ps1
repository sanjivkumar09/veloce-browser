Add-Type -AssemblyName System.Drawing
Add-Type -AssemblyName System.Windows.Forms
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class VrWin {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X, Y; }
    public delegate bool EnumWindowsProc(IntPtr hWnd, IntPtr lParam);
    [DllImport("user32.dll")] public static extern bool EnumWindows(EnumWindowsProc lpEnumFunc, IntPtr lParam);
    [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr hWnd, out uint lpdwProcessId);
    [DllImport("user32.dll", CharSet=CharSet.Auto)] public static extern int GetClassName(IntPtr hWnd, StringBuilder lpClassName, int nMaxCount);
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr hWnd, out RECT r);
    [DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr hWnd, ref POINT p);
    [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr hWnd);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int X, int Y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint dwFlags, uint dx, uint dy, uint dwData, int dwExtraInfo);
    [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr hWnd);
    public static List<string> ListProcWindows(uint pid) {
        var res = new List<string>();
        EnumWindows((h, l) => {
            uint p; GetWindowThreadProcessId(h, out p);
            if (p == pid && IsWindowVisible(h)) {
                var sb = new StringBuilder(128);
                GetClassName(h, sb, 128);
                res.Add(h.ToString() + ":" + sb.ToString());
            }
            return true;
        }, IntPtr.Zero);
        return res;
    }
}
"@

$Exe = "target\release\veloce-browser.exe"
New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

function Click-Client($hwnd, $cx96, $cy96) {
    $pt = New-Object VrWin+POINT
    $pt.X = $cx96; $pt.Y = $cy96
    [VrWin]::ClientToScreen($hwnd, [ref]$pt) | Out-Null
    [VrWin]::SetCursorPos($pt.X, $pt.Y) | Out-Null
    Start-Sleep -Milliseconds 100
    [VrWin]::mouse_event(0x0002, 0, 0, 0, 0)
    [VrWin]::mouse_event(0x0004, 0, 0, 0, 0)
}
function Capture-Win($hwnd, $outPath) {
    $r = New-Object VrWin+RECT
    [VrWin]::GetWindowRect($hwnd, [ref]$r) | Out-Null
    $w = [math]::Max(1, $r.Right - $r.Left)
    $h = [math]::Max(1, $r.Bottom - $r.Top)
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
}

# 1. Dark NTP + Customization Studio + Light NTP + TaskMgr + Manager
$p = Start-Process -FilePath $Exe -ArgumentList "--profile vr_shotA" -PassThru
Start-Sleep -Seconds 2
$hwnd = $p.MainWindowHandle
[VrWin]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 400
Capture-Win $hwnd "benchmarks\results\vr_ntp_dark.png"

# Click TaskManager toolbar button (from right in 96-DPI: menu(30), settings(62), fs(94), prof(126), tm(158))
$r = New-Object VrWin+RECT
[VrWin]::GetWindowRect($hwnd, [ref]$r) | Out-Null
$w96 = $r.Right - $r.Left
$h96 = $r.Bottom - $r.Top

Click-Client $hwnd ($w96 - 165) 58
Start-Sleep -Milliseconds 600
$tmLine = ([VrWin]::ListProcWindows($p.Id)) | Where-Object { $_ -like "*VeloceTaskManagerWindow*" } | Select-Object -First 1
if ($tmLine) {
    $tm = [IntPtr]([long]($tmLine.Split(":")[0]))
    Capture-Win $tm "benchmarks\results\vr_task_manager.png"
}

# Click Downloads button (from right: menu, settings, fs, prof, tm, devtools, downloads ~225)
[VrWin]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 200
Click-Client $hwnd ($w96 - 230) 58
Start-Sleep -Milliseconds 600
$mgLine = ([VrWin]::ListProcWindows($p.Id)) | Where-Object { $_ -like "*VeloceManagerWindow*" } | Select-Object -First 1
if ($mgLine) {
    $mg = [IntPtr]([long]($mgLine.Split(":")[0]))
    Capture-Win $mg "benchmarks\results\vr_manager.png"
}

# Click Customize pill on bottom-right of NTP -> Customization Studio
[VrWin]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 200
Click-Client $hwnd ($w96 - 70) ($h96 - 40)
Start-Sleep -Milliseconds 700
$swLine = ([VrWin]::ListProcWindows($p.Id)) | Where-Object { $_ -like "*VeloceSettingsWindow*" } | Select-Object -First 1
if ($swLine) {
    $sw = [IntPtr]([long]($swLine.Split(":")[0]))
    [VrWin]::SetForegroundWindow($sw) | Out-Null
    Start-Sleep -Milliseconds 300
    Capture-Win $sw "benchmarks\results\vr_settings_studio.png"
    # Click "Light" theme button (middle of 3 buttons on top row of Appearance)
    Click-Client $sw 380 68
    Start-Sleep -Milliseconds 400
    [VrWin]::SetForegroundWindow($hwnd) | Out-Null
    Start-Sleep -Milliseconds 300
    Capture-Win $hwnd "benchmarks\results\vr_ntp_light.png"
}

cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1"
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\vr_shotA" -Recurse -Force -ErrorAction SilentlyContinue

# 2. Loaded website with integrated borderless frame
$p2 = Start-Process -FilePath $Exe -ArgumentList "--profile vr_shotB --url https://example.com" -PassThru
Start-Sleep -Seconds 3
[VrWin]::SetForegroundWindow($p2.MainWindowHandle) | Out-Null
Start-Sleep -Milliseconds 300
Capture-Win $p2.MainWindowHandle "benchmarks\results\vr_loaded_horizontal.png"
cmd /c "taskkill /F /T /PID $($p2.Id) >nul 2>&1"
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\vr_shotB" -Recurse -Force -ErrorAction SilentlyContinue
