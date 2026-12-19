Add-Type -AssemblyName System.Drawing
Add-Type @"
using System;
using System.Text;
using System.Collections.Generic;
using System.Runtime.InteropServices;
public class WinApi {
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

function Click-At($x, $y) {
    [WinApi]::SetCursorPos($x, $y) | Out-Null
    Start-Sleep -Milliseconds 100
    [WinApi]::mouse_event(0x0002, 0, 0, 0, 0)
    [WinApi]::mouse_event(0x0004, 0, 0, 0, 0)
}
function Capture-Rect($left, $top, $w, $h, $outPath) {
    $bmp = New-Object System.Drawing.Bitmap($w, $h)
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($left, $top, 0, 0, (New-Object System.Drawing.Size($w, $h)))
    $bmp.Save($outPath, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose()
    $bmp.Dispose()
}

$p = Start-Process -FilePath "target\release\veloce-browser.exe" -ArgumentList "--profile shot5 --url https://example.com" -PassThru
Start-Sleep -Seconds 3
$hwnd = $p.MainWindowHandle
[WinApi]::SetForegroundWindow($hwnd) | Out-Null
Start-Sleep -Milliseconds 300

$pt = New-Object WinApi+POINT
$pt.X = 147; $pt.Y = 58
[WinApi]::ClientToScreen($hwnd, [ref]$pt) | Out-Null
Write-Host "Shield target screen:" $pt.X $pt.Y
Click-At $pt.X $pt.Y
Start-Sleep -Milliseconds 700

$wins = [WinApi]::ListProcWindows($p.Id)
Write-Host "Windows after shield click:" ($wins -join ", ")

$r = New-Object WinApi+RECT
[WinApi]::GetWindowRect($hwnd, [ref]$r) | Out-Null
Capture-Rect $r.Left $r.Top ($r.Right - $r.Left) ($r.Bottom - $r.Top) "benchmarks\results\screenshot_shield.png"

$spLine = $wins | Where-Object { $_ -like "*VeloceShieldPanel*" } | Select-Object -First 1
if ($spLine) {
    $sp = [IntPtr]([long]($spLine.Split(":")[0]))
    [WinApi]::SetForegroundWindow($sp) | Out-Null
    Start-Sleep -Milliseconds 150
    $spr = New-Object WinApi+RECT
    [WinApi]::GetWindowRect($sp, [ref]$spr) | Out-Null
    Click-At ($spr.Left + [int](($spr.Right - $spr.Left) / 2)) ($spr.Bottom - 62)
    Start-Sleep -Milliseconds 700
}
$wins2 = [WinApi]::ListProcWindows($p.Id)
Write-Host "Windows after settings click:" ($wins2 -join ", ")
$swLine = $wins2 | Where-Object { $_ -like "*VeloceSettingsWindow*" } | Select-Object -First 1
if ($swLine) {
    $sw = [IntPtr]([long]($swLine.Split(":")[0]))
    [WinApi]::SetForegroundWindow($sw) | Out-Null
    Start-Sleep -Milliseconds 300
    $sr = New-Object WinApi+RECT
    [WinApi]::GetWindowRect($sw, [ref]$sr) | Out-Null
    Capture-Rect $sr.Left $sr.Top ($sr.Right - $sr.Left) ($sr.Bottom - $sr.Top) "benchmarks\results\screenshot_privacy_settings.png"
}

cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1"
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\shot5" -Recurse -Force -ErrorAction SilentlyContinue
