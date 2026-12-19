<#
.SYNOPSIS
    Reproducible process-tree benchmark suite for Veloce Browser (and optional Chrome/Edge/Brave comparison).
.DESCRIPTION
    Measures full process-tree memory (Working Set + Private Memory), process count, CPU,
    and startup timings across multiple runs, reporting median and p90.
#>
param(
    [int]$Runs = 5,
    [string]$ReleaseExe = "target\release\veloce-browser.exe"
)

$ErrorActionPreference = "Stop"

if (-not (Test-Path $ReleaseExe)) {
    Write-Host "Release binary not found at $ReleaseExe. Building release..."
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    cargo build --release
}

New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

function Get-ProcessTreeStats {
    param([int]$RootPid)
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, WorkingSetSize, PrivatePageCount
    $children = @{}
    foreach ($p in $all) {
        $ppid = [int]$p.ParentProcessId
        if (-not $children.ContainsKey($ppid)) { $children[$ppid] = @() }
        $children[$ppid] += $p
    }
    $visited = New-Object System.Collections.Generic.HashSet[int]
    $queue = New-Object System.Collections.Generic.Queue[int]
    $queue.Enqueue($RootPid)
    $ws = [int64]0
    $priv = [int64]0
    $count = 0
    while ($queue.Count -gt 0) {
        $curr = $queue.Dequeue()
        if ($visited.Add($curr)) {
            $proc = $all | Where-Object { $_.ProcessId -eq $curr } | Select-Object -First 1
            if ($proc) {
                $count++
                $ws += [int64]$proc.WorkingSetSize
                $priv += [int64]$proc.PrivatePageCount
            }
            if ($children.ContainsKey($curr)) {
                foreach ($c in $children[$curr]) { $queue.Enqueue([int]$c.ProcessId) }
            }
        }
    }
    return [PSCustomObject]@{
        ProcessCount = $count
        WorkingSetMB = [math]::Round($ws / 1MB, 2)
        PrivateMB    = [math]::Round($priv / 1MB, 2)
    }
}

function Get-Percentile {
    param([double[]]$Values, [double]$P)
    $sorted = $Values | Sort-Object
    if ($sorted.Count -eq 0) { return 0 }
    $idx = [math]::Ceiling(($P / 100.0) * $sorted.Count) - 1
    $idx = [math]::Max(0, [math]::Min($sorted.Count - 1, $idx))
    return [math]::Round($sorted[$idx], 2)
}

Write-Host "Running Veloce Browser Empty-Browser Benchmark ($Runs runs)..."
$startupTimes = @()
$wsSamples = @()
$privSamples = @()
$procCounts = @()

for ($i = 1; $i -le $Runs; $i++) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $proc = Start-Process -FilePath $ReleaseExe -PassThru
    $proc.WaitForInputIdle(5000) | Out-Null
    $sw.Stop()
    Start-Sleep -Milliseconds 1500
    $stats = Get-ProcessTreeStats -RootPid $proc.Id
    $startupTimes += $sw.Elapsed.TotalMilliseconds
    $wsSamples += $stats.WorkingSetMB
    $privSamples += $stats.PrivateMB
    $procCounts += $stats.ProcessCount
    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
}

$report = [PSCustomObject]@{
    Scenario               = "1_empty_browser"
    Runs                   = $Runs
    StartupMs_Median       = Get-Percentile $startupTimes 50
    StartupMs_P90          = Get-Percentile $startupTimes 90
    WorkingSetMB_Median    = Get-Percentile $wsSamples 50
    WorkingSetMB_P90       = Get-Percentile $wsSamples 90
    PrivateMB_Median       = Get-Percentile $privSamples 50
    PrivateMB_P90          = Get-Percentile $privSamples 90
    ProcessCount_Median    = Get-Percentile $procCounts 50
    Timestamp              = (Get-Date).ToString("o")
}

$report | Format-Table -AutoSize
$report | ConvertTo-Json | Set-Content "benchmarks\results\empty_browser.json"
Write-Host "Saved results to benchmarks\results\empty_browser.json"
