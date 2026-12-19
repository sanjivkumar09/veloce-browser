$ErrorActionPreference = "Stop"
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo build --release
Write-Host "Release binary: target\release\veloce-browser.exe"
