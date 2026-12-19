$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$IsccCandidates = @(
    "$env:LOCALAPPDATA\Programs\Inno\ISCC.exe",
    "$env:LOCALAPPDATA\Programs\Inno Setup 6\ISCC.exe",
    "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe",
    "$env:ProgramFiles\Inno Setup 6\ISCC.exe"
)
$Iscc = $IsccCandidates | Where-Object { Test-Path $_ } | Select-Object -First 1
if (-not $Iscc) {
    $cmd = Get-Command iscc.exe -ErrorAction SilentlyContinue
    if ($cmd) { $Iscc = $cmd.Source }
}
if (-not $Iscc) {
    throw "Inno Setup 6 (ISCC.exe) not found. Install Inno Setup 6 and re-run."
}

$IssPath = Join-Path $Root "installer\veloce.iss"
if (-not (Test-Path $IssPath)) { throw "Missing $IssPath" }

$DistDir = Join-Path $Root "dist"
New-Item -ItemType Directory -Force -Path $DistDir | Out-Null

Write-Host "Compiling Windows installer with $Iscc..."
& $Iscc $IssPath
if ($LASTEXITCODE -ne 0) { throw "ISCC.exe failed with exit code $LASTEXITCODE" }

$SetupExe = Join-Path $DistDir "Veloce-Setup-x64.exe"
if (-not (Test-Path $SetupExe)) { throw "Installer output missing: $SetupExe" }

$Cert = Get-ChildItem Cert:\CurrentUser\My -CodeSigningCert -ErrorAction SilentlyContinue | Select-Object -First 1
$SignTool = Get-ChildItem "C:\Program Files (x86)\Windows Kits\10\bin\*\x64\signtool.exe" -ErrorAction SilentlyContinue | Select-Object -First 1
if ($Cert -and $SignTool) {
    Write-Host "Signing installer with certificate $($Cert.Thumbprint)..."
    & $SignTool.FullName sign /fd SHA256 /sha1 $Cert.Thumbprint /tr http://timestamp.digicert.com /td SHA256 $SetupExe
    if ($LASTEXITCODE -ne 0) { throw "signtool failed" }
} else {
    Write-Host "No code-signing certificate configured; leaving installer unsigned for local testing."
}

Write-Host "Installer built: $SetupExe"
