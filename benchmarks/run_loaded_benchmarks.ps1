$ErrorActionPreference = "Stop"
$ReleaseExe = "target\release\veloce-browser.exe"
New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

function Get-FullTreeStats {
    param([int]$RootPid, [string]$ProfileMarker = "")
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
    if (-not [string]::IsNullOrWhiteSpace($ProfileMarker)) {
        foreach ($p in $all) {
            if ($p.CommandLine -and $p.CommandLine.Contains($ProfileMarker)) {
                $queue.Enqueue([int]$p.ProcessId)
            }
        }
    }
    $ws = [int64]0; $priv = [int64]0; $count = 0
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

# Start lightweight local HTTP fixture server in background job
$listenerJob = Start-Job -ScriptBlock {
    $l = New-Object System.Net.HttpListener
    $l.Prefixes.Add("http://127.0.0.1:18999/")
    $l.Start()
    $html = "<!doctype html><html><head><title>Veloce Benchmark Fixture</title><style>body{font-family:Segoe UI,sans-serif;background:#111827;color:#f3f4f6;padding:40px}</style></head><body><h1>Veloce Benchmark Page</h1><p>Deterministic loaded webpage fixture.</p><script>window.__loaded=true;</script></body></html>"
    $bytes = [System.Text.Encoding]::UTF8.GetBytes($html)
    for ($i = 0; $i -lt 50; $i++) {
        $ctx = $l.GetContext()
        $ctx.Response.ContentType = "text/html"
        $ctx.Response.ContentLength64 = $bytes.Length
        $ctx.Response.OutputStream.Write($bytes, 0, $bytes.Length)
        $ctx.Response.Close()
    }
    $l.Stop()
}

Start-Sleep -Milliseconds 400
$url = "http://127.0.0.1:18999/fixture.html"

function Measure-LoadedBrowser {
    param([string]$Name, [string]$Exe, [string]$ArgList, [string]$Marker, [int]$Runs)
    if (-not (Test-Path $Exe)) { return $null }
    $ws = @(); $priv = @(); $procs = @(); $ms = @()
    for ($i = 1; $i -le $Runs; $i++) {
        $sw = [System.Diagnostics.Stopwatch]::StartNew()
        $p = Start-Process -FilePath $Exe -ArgumentList $ArgList -PassThru
        $p.WaitForInputIdle(5000) | Out-Null
        $sw.Stop()
        Start-Sleep -Milliseconds 2500
        $st = Get-FullTreeStats -RootPid $p.Id -ProfileMarker $Marker
        $ms += [math]::Round($sw.Elapsed.TotalMilliseconds, 2)
        $ws += $st.WorkingSetMB
        $priv += $st.PrivateMB
        $procs += $st.ProcessCount
        cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1"
        Start-Sleep -Milliseconds 500
    }
    $med = { param($a) $s = $a | Sort-Object; $s[[math]::Floor($s.Count/2)] }
    return [PSCustomObject]@{
        Browser             = $Name
        Runs                = $Runs
        StartupMs_Median    = (& $med $ms)
        WorkingSetMB_Median = (& $med $ws)
        PrivateMB_Median    = (& $med $priv)
        ProcessCount_Median = (& $med $procs)
        ValidWebTree        = ((& $med $procs) -gt 1)
    }
}

$benchProfile = "bench_loaded_v45"
$res = @()
$res += Measure-LoadedBrowser -Name "Veloce (1 Loaded Tab)" -Exe $ReleaseExe -ArgList "--profile $benchProfile --url $url" -Marker $benchProfile -Runs 3
$res += Measure-LoadedBrowser -Name "Chrome (1 Loaded Tab)" -Exe "${env:ProgramFiles}\Google\Chrome\Application\chrome.exe" -ArgList "--user-data-dir=`"$env:TEMP\veloce_cmp_chrome`" --no-first-run --no-default-browser-check $url" -Marker "veloce_cmp_chrome" -Runs 3
$res += Measure-LoadedBrowser -Name "Edge (1 Loaded Tab)"   -Exe "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe" -ArgList "--user-data-dir=`"$env:TEMP\veloce_cmp_edge`" --no-first-run --no-default-browser-check $url" -Marker "veloce_cmp_edge" -Runs 3

$res | Format-Table -AutoSize
$res | ConvertTo-Json | Set-Content "benchmarks\results\loaded_comparison.json"

Stop-Job $listenerJob -ErrorAction SilentlyContinue
Remove-Job $listenerJob -Force -ErrorAction SilentlyContinue
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\$benchProfile" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$env:TEMP\veloce_cmp_chrome" -Recurse -Force -ErrorAction SilentlyContinue
Remove-Item "$env:TEMP\veloce_cmp_edge" -Recurse -Force -ErrorAction SilentlyContinue
