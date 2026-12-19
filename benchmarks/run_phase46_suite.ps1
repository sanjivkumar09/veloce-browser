$ErrorActionPreference = "Stop"
$Exe = "target\release\veloce-browser.exe"
New-Item -ItemType Directory -Force -Path "benchmarks\results" | Out-Null

# Start local deterministic HTTP fixture server with /shutdown endpoint
$srvJob = Start-Job -ScriptBlock {
    $l = New-Object System.Net.HttpListener
    $l.Prefixes.Add("http://127.0.0.1:19001/")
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
            default { "<!doctype html><html><head><title>Static Fixture</title></head><body><h1>Veloce Deterministic Fixture</h1><p>Loaded cleanly.</p></body></html>" }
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

$u1 = "http://127.0.0.1:19001/static.html"
$u2 = "http://127.0.0.1:19001/js.html"
$u3 = "http://127.0.0.1:19001/dom.html"

$scenarios = @(
    @{ Name = "1_tab";   Tabs = 1;  Extra = "--bench-switch" },
    @{ Name = "5_tabs";  Tabs = 5;  Extra = "--bench-switch" },
    @{ Name = "10_tabs"; Tabs = 10; Extra = "--bench-switch --bench-suspend-after-ms 500" },
    @{ Name = "20_tabs"; Tabs = 20; Extra = "--bench-close-cycle 50" }
)

$summary = @()
foreach ($sc in $scenarios) {
    $outJson = "benchmarks\results\veloce_$($sc.Name).json"
    Remove-Item $outJson -ErrorAction SilentlyContinue
    $prof = "bench46_$($sc.Name)"
    $urlsArg = if ($sc.Tabs -eq 1) { "--url $u1" } else { "--url $u1 --url $u2 --url $u3 --bench-tabs $($sc.Tabs)" }
    $argStr = "--profile $prof $urlsArg $($sc.Extra) --test-bench-output $outJson --bench-exit"
    $p = Start-Process -FilePath $Exe -ArgumentList $argStr -PassThru
    $p.WaitForExit(35000) | Out-Null
    if (-not $p.HasExited) { cmd /c "taskkill /F /T /PID $($p.Id) >nul 2>&1" }
    if (Test-Path $outJson) {
        $j = Get-Content $outJson -Raw | ConvertFrom-Json
        $summary += [PSCustomObject]@{
            Scenario        = $sc.Name
            TabsTotal       = $j.total_tabs
            TabsCompleted   = $j.tabs_completed_nav
            Procs           = $j.loaded_process_count
            WorkingSetMB    = [math]::Round($j.loaded_working_set_mb, 2)
            PrivateMB       = [math]::Round($j.loaded_private_mb, 2)
            AfterPrivateMB  = [math]::Round($j.after_private_mb, 2)
            SwitchMedianMs  = [math]::Round($j.tab_switch_median_ms, 2)
            SuspendedTabs   = $j.suspended_tabs
            Close50Ms       = [math]::Round($j.close_cycle_total_ms, 2)
        }
    }
    Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\$prof" -Recurse -Force -ErrorAction SilentlyContinue
}

$summary | Format-Table -AutoSize
$summary | ConvertTo-Json | Set-Content "benchmarks\results\phase46_multitab.json"

# Public website compatibility check
$pubJson = "benchmarks\results\public_compat.json"
Remove-Item $pubJson -ErrorAction SilentlyContinue
$pubArgs = "--profile bench46_pub --url https://example.com --url https://www.wikipedia.org --url https://github.com --url https://doc.rust-lang.org --url https://www.google.com --bench-exit --test-bench-output $pubJson"
$pp = Start-Process -FilePath $Exe -ArgumentList $pubArgs -PassThru
$pp.WaitForExit(35000) | Out-Null
if (-not $pp.HasExited) { cmd /c "taskkill /F /T /PID $($pp.Id) >nul 2>&1" }
if (Test-Path $pubJson) {
    Write-Host "Public compatibility result:"
    Get-Content $pubJson
}
Remove-Item "$env:LOCALAPPDATA\VeloceBrowser\Profiles\bench46_pub" -Recurse -Force -ErrorAction SilentlyContinue

# Cleanly stop HTTP server
try { Invoke-WebRequest -Uri "http://127.0.0.1:19001/shutdown" -TimeoutSec 2 | Out-Null } catch {}
Wait-Job $srvJob -Timeout 3 | Out-Null
Remove-Job $srvJob -Force -ErrorAction SilentlyContinue
