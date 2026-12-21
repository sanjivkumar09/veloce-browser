# Veloce Browser 2.0 — Test Report

## Current Run (`veloce-v2`)
- **Date**: 2026-12-21
- **Command**: `.\Build-Veloce.cmd` (`cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test`, `cargo build --release --target x86_64-pc-windows-msvc`)
- **Unit & Integration Tests**: **53 passed, 0 failed, 0 ignored**
  - Includes 5 isolated multi-browser, multi-profile migration tests (1/5/10 profiles, nested bookmarks, 1,250-entry batched history, duplicate names, repeated-import dedup, cancellation rollback, corrupted/locked DBs, zero credential transfer).
  - Includes navigation/clean-URL/online-suggestion guard tests, fuzzy command palette & duplicate-tab protection tests, focus mode & calculator tests, and update manifest downgrade/HTTPS validation tests.
- **Release Artifacts**:
  - `target\x86_64-pc-windows-msvc\release\veloce-browser.exe`
  - `dist\Veloce-Setup-x64.exe`
  - `dist\Veloce-Portable-x64.zip`
  - `dist\SHA256SUMS.txt`
