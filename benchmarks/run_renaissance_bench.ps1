$ErrorActionPreference = "Stop"
$Exe = "target\release\veloce-browser.exe"
New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

# 1. Native New-Tab Host Memory & Startup (5 runs)
$ntpPrivs = @()
$ntpWs = @()
$visMs = @()
$respMs = @()
for ($i = 1; $i -le 5; $i++) {
    $prof = "vr_ntp_$i"
    $out = "benchmarks\results\vr_ntp_$i.json"
    Remove-Item $out -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $Exe -ArgumentList "--profile $prof --test-bench-output $out --bench-exit" -PassThru
    $p.WaitForExit(15000) | Out-Null
    if (-not $p.HasExited) { cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1" }
    if (Test-Path $out) {
        $j = Get-Content $out -Raw | ConvertFrom-Json
        $ntpPrivs += [double]$j.loaded_private_mb
        $ntpWs += [double]$j.loaded_working_set_mb
        if ($j.first_visible_window_ms) { $visMs += [double]$j.first_visible_window_ms }
        if ($j.first_responsive_ui_ms) { $respMs += [double]$j.first_responsive_ui_ms }
    }
    Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\$prof" -Recurse -Force -ErrorAction SilentlyContinue
}

# 2. Idle CPU check over 3s on native NTP
$pIdle = Start-Process -FilePath $Exe -ArgumentList "--profile vr_idle" -PassThru
Start-Sleep -Seconds 2
$cpu0 = (Get-Process -Id $pIdle.Id).CPU
Start-Sleep -Seconds 3
$procIdle = Get-Process -Id $pIdle.Id
$cpu1 = $procIdle.CPU
$idleCpuPct = [math]::Round((($cpu1 - $cpu0) / 3.0 / [Environment]::ProcessorCount) * 100.0, 3)
$idlePrivMB = [math]::Round($procIdle.PrivateMemorySize64 / 1MB, 2)
cmd /c "taskkill /F /T /PID $($pIdle.Id) >nul 2>&1"
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\vr_idle" -Recurse -Force -ErrorAction SilentlyContinue

function Med($arr) {
    $s = $arr | Sort-Object
    if ($s.Count -eq 0) { return 0 }
    return [math]::Round($s[[int][math]::Floor($s.Count / 2)], 2)
}

$res = [PSCustomObject]@{
    NtpPrivateMedianMB    = Med $ntpPrivs
    NtpWorkingSetMedianMB = Med $ntpWs
    FirstVisibleMedianMs  = Med $visMs
    FirstResponsiveMedMs  = Med $respMs
    IdleHostPrivateMB     = $idlePrivMB
    IdleCpuPercent        = $idleCpuPct
}
$res | Format-Table -AutoSize
$res | ConvertTo-Json | Set-Content "benchmarks\results\renaissance_bench.json"
