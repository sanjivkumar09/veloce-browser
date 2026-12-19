$ErrorActionPreference = "Stop"
$Root = Split-Path -Parent $PSScriptRoot
Push-Location $Root
try {
    $env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
    Get-Process veloce-browser -ErrorAction SilentlyContinue | Stop-Process -Force

    Write-Host "[1/4] Checking formatting..."
    cargo fmt --check
    if ($LASTEXITCODE -ne 0) { throw "cargo fmt --check failed" }

    Write-Host "[2/4] Running strict Clippy..."
    cargo clippy --locked --all-targets -- -D warnings
    if ($LASTEXITCODE -ne 0) { throw "cargo clippy failed" }

    Write-Host "[3/4] Running automated unit & integration tests..."
    cargo test --locked
    if ($LASTEXITCODE -ne 0) { throw "cargo test failed" }

    Write-Host "[4/4] Building optimized x86_64-pc-windows-msvc release..."
    cargo build --locked --release --target x86_64-pc-windows-msvc
    if ($LASTEXITCODE -ne 0) { throw "cargo build --release failed" }

    $exe = Join-Path $Root "target\x86_64-pc-windows-msvc\release\veloce-browser.exe"
    if (-not (Test-Path $exe)) { throw "Missing release binary at $exe" }
    Write-Host "Release build succeeded: $exe"
} finally {
    Pop-Location
}
