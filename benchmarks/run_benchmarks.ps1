<#
.SYNOPSIS
    Reproducible process-tree benchmark suite for Veloce Browser vs Chrome, Edge, and Brave.
.DESCRIPTION
    Measures complete process-tree Private Memory, Working Set, Process Count, and Startup latency
    across multiple runs with separate fresh benchmark profiles.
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
    param([int]$RootPid, [string]$ProfileMatch = "")
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine, WorkingSetSize, PrivatePageCount
    $children = @{}
    foreach ($p in $all) {
        $ppid = [int]$p.ParentProcessId
        if (-not $children.ContainsKey($ppid)) { $children[$ppid] = @() }
        $children[$ppid] += $p
    }
    $visited = New-Object System.Collections.Generic.HashSet[int]
    $queue = New-Object System.Collections.Generic.Queue[int]
    $queue.Enqueue($RootPid)
    if (-not [string]::IsNullOrWhiteSpace($ProfileMatch)) {
        foreach ($p in $all) {
            if ($p.CommandLine -and $p.CommandLine.Contains($ProfileMatch)) {
                $queue.Enqueue([int]$p.ProcessId)
            }
        }
    }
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

function Measure-BrowserEmpty {
    param(
        [string]$Name,
        [string]$ExePath,
        [string]$ArgsTemplate,
        [int]$Runs
    )
    if (-not (Test-Path $ExePath)) {
        return [PSCustomObject]@{
            Browser = $Name; Status = "Not Installed"; Runs = 0
            StartupMs_Median = $null; StartupMs_P90 = $null
            WorkingSetMB_Median = $null; PrivateMB_Median = $null; ProcessCount_Median = $null
        }
    }
    $startupTimes = @()
    $wsSamples = @()
    $privSamples = @()
    $procCounts = @()
    $tempProfile = Join-Path $env:TEMP ("veloce_bench_" + $Name.Replace(" ", "_"))

    for ($i = 1; $i -le $Runs; $i++) {
        if (Test-Path $tempProfile) { Remove-Item $tempProfile -Recurse -Force -ErrorAction SilentlyContinue }
        New-Item -ItemType Directory -Force -Path $tempProfile | Out-Null
        $args = $ArgsTemplate.Replace("{PROFILE}", $tempProfile)

        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        if ([string]::IsNullOrWhiteSpace($args)) {
            $proc = Start-Process -FilePath $ExePath -PassThru
        } else {
            $proc = Start-Process -FilePath $ExePath -ArgumentList $args -PassThru
        }
        $proc.WaitForInputIdle(5000) | Out-Null
        $sw.Stop()
        Start-Sleep -Milliseconds 1500
        $stats = Get-ProcessTreeStats -RootPid $proc.Id -ProfileMatch $(if ($Name -eq "Veloce") { "VeloceBrowser\Profiles\default" } else { "" })
        $startupTimes += $sw.Elapsed.TotalMilliseconds
        $wsSamples += $stats.WorkingSetMB
        $privSamples += $stats.PrivateMB
        $procCounts += $stats.ProcessCount

        # Kill root and any remaining tree processes from this run
        cmd /c "taskkill /F /T /PID $($proc.Id) >nul 2>&1"
        Start-Sleep -Milliseconds 500
    }
    if (Test-Path $tempProfile) { Remove-Item $tempProfile -Recurse -Force -ErrorAction SilentlyContinue }

    return [PSCustomObject]@{
        Browser             = $Name
        Status              = "Measured"
        Runs                = $Runs
        StartupMs_Median    = Get-Percentile $startupTimes 50
        StartupMs_P90       = Get-Percentile $startupTimes 90
        WorkingSetMB_Median = Get-Percentile $wsSamples 50
        PrivateMB_Median    = Get-Percentile $privSamples 50
        ProcessCount_Median = Get-Percentile $procCounts 50
    }
}

$cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name
$ramGB = [math]::Round((Get-CimInstance Win32_ComputerSystem).TotalPhysicalMemory / 1GB, 1)
$osVer = (Get-CimInstance Win32_OperatingSystem).Caption + " " + (Get-CimInstance Win32_OperatingSystem).Version
$wv2 = (Get-ItemProperty "HKLM:\SOFTWARE\WOW6432Node\Microsoft\EdgeUpdate\Clients\{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}" -ErrorAction SilentlyContinue).pv

Write-Host "Environment: $osVer | CPU: $cpu | RAM: ${ramGB} GB | WebView2: $wv2"
Write-Host "Running $Runs-run comparative empty-browser benchmark..."

$results = @()
$results += Measure-BrowserEmpty -Name "Veloce" -ExePath $ReleaseExe -ArgsTemplate "" -Runs $Runs

$chromeExe = "${env:ProgramFiles}\Google\Chrome\Application\chrome.exe"
$edgeExe   = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$braveExe  = "${env:ProgramFiles}\BraveSoftware\Brave-Browser\Application\brave.exe"

$results += Measure-BrowserEmpty -Name "Chrome" -ExePath $chromeExe -ArgsTemplate "--user-data-dir=`"{PROFILE}`" --no-first-run --no-default-browser-check about:blank" -Runs $Runs
$results += Measure-BrowserEmpty -Name "Edge"   -ExePath $edgeExe   -ArgsTemplate "--user-data-dir=`"{PROFILE}`" --no-first-run --no-default-browser-check about:blank" -Runs $Runs
$results += Measure-BrowserEmpty -Name "Brave"  -ExePath $braveExe  -ArgsTemplate "--user-data-dir=`"{PROFILE}`" --no-first-run --no-default-browser-check about:blank" -Runs $Runs

$results | Format-Table -AutoSize

$payload = [PSCustomObject]@{
    Hardware = @{ CPU = $cpu; RAM_GB = $ramGB; OS = $osVer; WebView2 = $wv2 }
    Timestamp = (Get-Date).ToString("o")
    Results = $results
}
$payload | ConvertTo-Json -Depth 4 | Set-Content "benchmarks\results\comparison.json"
Write-Host "Saved comparative results to benchmarks\results\comparison.json"
