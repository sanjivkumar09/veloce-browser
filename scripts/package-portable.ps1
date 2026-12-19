$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
$RelDir = Join-Path $Root "target\x86_64-pc-windows-msvc\release"
$DistDir = Join-Path $Root "dist"
$Stage = Join-Path $env:TEMP ("VelocePortableStage_" + [guid]::NewGuid().ToString("N"))

try {
    New-Item -ItemType Directory -Force -Path $DistDir | Out-Null
    New-Item -ItemType Directory -Force -Path $Stage | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $Stage "assets\branding") | Out-Null
    New-Item -ItemType Directory -Force -Path (Join-Path $Stage "LICENSES") | Out-Null

    Copy-Item (Join-Path $RelDir "veloce-browser.exe") $Stage
    $loader = Join-Path $RelDir "WebView2Loader.dll"
    if (Test-Path $loader) { Copy-Item $loader $Stage }

    Copy-Item (Join-Path $Root "assets\branding\veloce.ico") (Join-Path $Stage "assets\branding")
    Copy-Item (Join-Path $Root "assets\branding\Champagne-Center.jpg") (Join-Path $Stage "assets\branding")
    if (Test-Path (Join-Path $DistDir "LICENSES")) {
        Copy-Item (Join-Path $DistDir "LICENSES\*") (Join-Path $Stage "LICENSES") -Recurse
    }

    # Explicit portable mode marker: stores UserData\Profiles alongside the executable
    Set-Content -Path (Join-Path $Stage "portable.flag") -Value "portable=true" -Encoding ASCII

    $PortableReadme = @"
Veloce Browser (Portable x64)
=============================

1. Extract this entire folder anywhere (for example, Desktop or a USB drive).
2. Run veloce-browser.exe.
3. Because portable.flag is present in this folder, your profiles, bookmarks,
   history, and settings are stored locally in .\UserData\Profiles without
   touching any installed Veloce Browser profile in %LOCALAPPDATA%\VeloceBrowser.

Prerequisite:
- Windows 10/11 (x64) with Microsoft Edge WebView2 Evergreen Runtime.
  If missing, download the official Evergreen Bootstrapper from:
  https://developer.microsoft.com/en-us/microsoft-edge/webview2/
"@
    Set-Content -Path (Join-Path $Stage "README.txt") -Value $PortableReadme -Encoding UTF8

    $ZipPath = Join-Path $DistDir "Veloce-Portable-x64.zip"
    if (Test-Path $ZipPath) { Remove-Item $ZipPath -Force }
    Compress-Archive -Path (Join-Path $Stage "*") -DestinationPath $ZipPath -CompressionLevel Optimal
    Write-Host "Portable ZIP built: $ZipPath"
} finally {
    if (Test-Path $Stage) { Remove-Item $Stage -Recurse -Force -ErrorAction SilentlyContinue }
}
