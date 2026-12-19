$ErrorActionPreference = "Stop"
$Exe = "target\release\veloce-browser.exe"
New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

function Get-ProcessTreePids([int]$RootPid) {
    $all = Get-CimInstance Win32_Process -Property ProcessId, ParentProcessId | Select-Object ProcessId, ParentProcessId
    $pids = New-Object System.Collections.Generic.HashSet[int]
    $queue = New-Object System.Collections.Generic.Queue[int]
    $pids.Add($RootPid) | Out-Null
    $queue.Enqueue($RootPid)
    while ($queue.Count -gt 0) {
        $cur = $queue.Dequeue()
        foreach ($row in $all) {
            if ($row.ParentProcessId -eq $cur -and -not $pids.Contains([int]$row.ProcessId)) {
                $pids.Add([int]$row.ProcessId) | Out-Null
                $queue.Enqueue([int]$row.ProcessId)
            }
        }
    }
    return @($pids)
}

function Measure-TreeMemoryMB([int]$RootPid) {
    $pids = Get-ProcessTreePids $RootPid
    $ws = 0L
    $priv = 0L
    $count = 0
    foreach ($pidVal in $pids) {
        $p = Get-Process -Id $pidVal -ErrorAction SilentlyContinue
        if ($p) {
            $ws += $p.WorkingSet64
            $priv += $p.PrivateMemorySize64
            $count++
        }
    }
    return @{
        Procs = $count
        WorkingSetMB = [math]::Round($ws / 1MB, 2)
        PrivateMB = [math]::Round($priv / 1MB, 2)
    }
}

function Get-MedianAndP90([double[]]$Values) {
    if (-not $Values -or $Values.Count -eq 0) { return @{ Median = 0; P90 = 0 } }
    $sorted = $Values | Sort-Object
    $n = $sorted.Count
    $med = if ($n % 2 -eq 1) { $sorted[[int]($n / 2)] } else { ($sorted[$n/2 - 1] + $sorted[$n/2]) / 2.0 }
    $p90Idx = [math]::Min($n - 1, [math]::Floor(0.9 * ($n - 1)))
    return @{
        Median = [math]::Round($med, 2)
        P90    = [math]::Round($sorted[$p90Idx], 2)
    }
}

$srvJob = Start-Job -ScriptBlock {
    $l = New-Object System.Net.HttpListener
    $l.Prefixes.Add("http://127.0.0.1:19002/")
    $l.Start()
    while ($l.IsListening) {
        $ctx = $l.GetContext()
        $path = $ctx.Request.Url.AbsolutePath
        if ($path -eq "/shutdown") {
            $ctx.Response.StatusCode = 200
            $ctx.Response.Close()
            break
        }
        $body = switch ($path) {
            "/js.html" { "<!doctype html><html><head><title>JS Workload</title></head><body><div id='out'></div><script>const arr=[];for(let i=0;i<5000;i++)arr.push(i*i);document.getElementById('out').textContent='Computed '+arr.length;</script></body></html>" }
            "/dom.html" { "<!doctype html><html><head><title>DOM Workload</title></head><body><ul id='u'></ul><script>const u=document.getElementById('u');for(let i=0;i<200;i++){const li=document.createElement('li');li.textContent='Row '+i;u.appendChild(li);}</script></body></html>" }
            "/shield_test.html" { "<!doctype html><html><head><title>Shield Fixture</title><script src='https://doubleclick.net/ad.js'></script><script src='https://www.google-analytics.com/analytics.js'></script><script src='https://sentry.io/api/0/store/'></script></head><body><h1>Veloce Shield Fixture</h1><p>Done</p></body></html>" }
            default { "<!doctype html><html><head><title>Static Fixture</title></head><body><h1>Veloce Static Fixture</h1><p>Loaded cleanly.</p></body></html>" }
        }
        $bytes = [System.Text.Encoding]::UTF8.GetBytes($body)
        $ctx.Response.ContentType = "text/html"
        $ctx.Response.ContentLength64 = $bytes.Length
        $ctx.Response.OutputStream.Write($bytes, 0, $bytes.Length)
        $ctx.Response.Close()
    }
    $l.Stop()
}

Start-Sleep -Milliseconds 500
$u1 = "http://127.0.0.1:19002/static.html"
$u2 = "http://127.0.0.1:19002/js.html"
$u3 = "http://127.0.0.1:19002/dom.html"
$uShield = "http://127.0.0.1:19002/shield_test.html"

$tabCounts = @(1, 5, 10, 20)
$veloceRows = @()

foreach ($n in $tabCounts) {
    $privs = @()
    $wss = @()
    $navs = @()
    $procs = 0
    $afterPriv = 0
    $suspendCount = 0
    $switchMed = 0
    for ($run = 1; $run -le 5; $run++) {
        $outJson = "benchmarks\results\p5_v_${n}_${run}.json"
        Remove-Item $outJson -ErrorAction SilentlyContinue
        $prof = "bench5_v_${n}_${run}"
        $urlsArg = if ($n -eq 1) { "--url $u1" } else { "--url $u1 --url $u2 --url $u3 --bench-tabs $n" }
        $extra = if ($n -eq 10) { "--bench-switch --bench-suspend-after-ms 500" } elseif ($n -eq 20) { "--bench-close-cycle 50" } else { "--bench-switch" }
        $p = Start-Process -FilePath $Exe -ArgumentList "--profile $prof $urlsArg $extra --test-bench-output $outJson --bench-exit" -PassThru
        $p.WaitForExit(35000) | Out-Null
        if (-not $p.HasExited) { cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1" }
        if (Test-Path $outJson) {
            $j = Get-Content $outJson -Raw | ConvertFrom-Json
            $privs += [double]$j.loaded_private_mb
            $wss += [double]$j.loaded_working_set_mb
            $navs += [double]$j.first_navigation_complete_ms
            $procs = $j.loaded_process_count
            $afterPriv = [math]::Round($j.after_private_mb, 2)
            $suspendCount = $j.suspended_tabs
            $switchMed = [math]::Round($j.tab_switch_median_ms, 2)
        }
        Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\$prof" -Recurse -Force -ErrorAction SilentlyContinue
    }
    $pm = Get-MedianAndP90 $privs
    $wm = Get-MedianAndP90 $wss
    $nm = Get-MedianAndP90 $navs
    $veloceRows += [PSCustomObject]@{
        Browser = "Veloce"
        Tabs = $n
        Procs = $procs
        PrivateMedMB = $pm.Median
        PrivateP90MB = $pm.P90
        WorkingSetMedMB = $wm.Median
        FirstNavMedMs = $nm.Median
        SwitchMs = $switchMed
        Suspended = $suspendCount
        After50CloseMB = $afterPriv
    }
}

$competitors = @(
    @{ Name = "Chrome"; Path = "C:\Program Files\Google\Chrome\Application\chrome.exe" },
    @{ Name = "Edge";   Path = "C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe" }
)

$compRows = @()
foreach ($comp in $competitors) {
    if (-not (Test-Path $comp.Path)) { continue }
    foreach ($n in $tabCounts) {
        $privs = @()
        $wss = @()
        $procs = 0
        $urls = @()
        for ($i = 0; $i -lt $n; $i++) {
            $urls += switch ($i % 3) { 0 { $u1 } 1 { $u2 } default { $u3 } }
        }
        for ($run = 1; $run -le 3; $run++) {
            $tmpProf = Join-Path $env:TEMP "veloce_cmp_$($comp.Name)_${n}_${run}"
            Remove-Item $tmpProf -Recurse -Force -ErrorAction SilentlyContinue
            New-Item -ItemType Directory -Force -Path $tmpProf | Out-Null
            $argList = @("--user-data-dir=`"$tmpProf`"", "--no-first-run", "--no-default-browser-check", "--new-window") + $urls
            $p = Start-Process -FilePath $comp.Path -ArgumentList $argList -PassThru
            Start-Sleep -Seconds 4
            $mem = Measure-TreeMemoryMB $p.Id
            $privs += [double]$mem.PrivateMB
            $wss += [double]$mem.WorkingSetMB
            $procs = $mem.Procs
            cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1"
            Start-Sleep -Milliseconds 400
            Remove-Item $tmpProf -Recurse -Force -ErrorAction SilentlyContinue
        }
        $pm = Get-MedianAndP90 $privs
        $wm = Get-MedianAndP90 $wss
        $compRows += [PSCustomObject]@{
            Browser = $comp.Name
            Tabs = $n
            Procs = $procs
            PrivateMedMB = $pm.Median
            PrivateP90MB = $pm.P90
            WorkingSetMedMB = $wm.Median
        }
    }
}

# Shield Off vs Balanced vs Strict comparison
$shieldRows = @()
foreach ($mode in @("off", "balanced", "strict")) {
    $outJson = "benchmarks\results\p5_shield_${mode}.json"
    Remove-Item $outJson -ErrorAction SilentlyContinue
    $prof = "bench5_shield_${mode}"
    $p = Start-Process -FilePath $Exe -ArgumentList "--profile $prof --bench-shield $mode --url $uShield --test-bench-output $outJson --bench-exit" -PassThru
    $p.WaitForExit(20000) | Out-Null
    if (-not $p.HasExited) { cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1" }
    if (Test-Path $outJson) {
        $j = Get-Content $outJson -Raw | ConvertFrom-Json
        $shieldRows += [PSCustomObject]@{
            Mode = $j.shield_mode
            NavMs = [math]::Round($j.first_navigation_complete_ms, 2)
            PrivateMB = [math]::Round($j.loaded_private_mb, 2)
            WorkingSetMB = [math]::Round($j.loaded_working_set_mb, 2)
            Checked = $j.shield_checked
            BlockedAds = $j.shield_blocked_ads
            BlockedTrackers = $j.shield_blocked_trackers
            AvgMatchUs = [math]::Round($j.shield_avg_match_us, 2)
        }
    }
    Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\$prof" -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "=== Veloce 1/5/10/20 Tabs (5 runs each) ==="
$veloceRows | Format-Table -AutoSize
Write-Host "=== Chrome & Edge 1/5/10/20 Tabs (3 runs each) ==="
$compRows | Format-Table -AutoSize
Write-Host "=== Veloce Shield Overhead & Blocking ==="
$shieldRows | Format-Table -AutoSize

@{
    veloce = $veloceRows
    competitors = $compRows
    shield = $shieldRows
} | ConvertTo-Json -Depth 4 | Set-Content "benchmarks\results\phase5_results.json"

try { Invoke-WebRequest -Uri "http://127.0.0.1:19002/shutdown" -TimeoutSec 2 | Out-Null } catch {}
Wait-Job $srvJob -Timeout 3 | Out-Null
Remove-Job $srvJob -Force -ErrorAction SilentlyContinue
