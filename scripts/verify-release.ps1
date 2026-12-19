$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$DistDir = Join-Path $Root "dist"
$Exe = Join-Path $Root "target\x86_64-pc-windows-msvc\release\veloce-browser.exe"
$Setup = Join-Path $DistDir "Veloce-Setup-x64.exe"
$Zip = Join-Path $DistDir "Veloce-Portable-x64.zip"
$SumsPath = Join-Path $DistDir "SHA256SUMS.txt"

foreach ($f in @($Exe, $Setup, $Zip)) {
    if (-not (Test-Path $f)) { throw "Missing deliverable: $f" }
    if ((Get-Item $f).Length -lt 102400) { throw "Deliverable unexpectedly small: $f" }
}

$lines = @(
    ((Get-FileHash $Setup -Algorithm SHA256).Hash.ToLower() + "  Veloce-Setup-x64.exe"),
    ((Get-FileHash $Zip -Algorithm SHA256).Hash.ToLower() + "  Veloce-Portable-x64.zip"),
    ((Get-FileHash $Exe -Algorithm SHA256).Hash.ToLower() + "  veloce-browser.exe")
)
Set-Content -Path $SumsPath -Value $lines -Encoding ASCII

Write-Host "=== Release Verification ==="
Get-Content $SumsPath
Write-Host ("Exe version: " + (Get-Item $Exe).VersionInfo.ProductName + " " + (Get-Item $Exe).VersionInfo.FileVersion)
