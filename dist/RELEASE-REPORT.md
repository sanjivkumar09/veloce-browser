# Veloce Browser v0.1.0 — Final Release Report

## 1. Release Artifacts
- **Version:** `0.1.0` (`0.1.0.0`)
- **Architecture:** Windows x64 (`x86_64-pc-windows-msvc`)
- **Installer:** `dist\Veloce-Setup-x64.exe` (`5,948,600` bytes)
- **Portable ZIP:** `dist\Veloce-Portable-x64.zip` (`4,830,143` bytes)
- **Release Binary:** `target\x86_64-pc-windows-msvc\release\veloce-browser.exe` (`7,966,720` bytes)
- **Digital Signature Status:** **Unsigned** (no commercial Authenticode certificate configured on this build machine).
- **SHA-256 Checksums (`dist\SHA256SUMS.txt`):**
  - `Veloce-Setup-x64.exe`: `7c4aec149c93942451cdc36622cb85c0c14bda8b008ac11c611cb89210d6f8d9`
  - `Veloce-Portable-x64.zip`: `40d16c9b2834c572d5eadd2d50953cc65e4af40b7029c0b7df8f55b1fbacdb1b`
  - `veloce-browser.exe`: `a66f9218df188ea908212dcb896dd4337cf69e0136be30dd4ee3a5bfccdb164d`

## 2. Verification & Automated Tests
- `cargo fmt --check`: **Passed**
- `cargo clippy --locked --all-targets -- -D warnings`: **Passed (0 warnings)**
- `cargo test --locked`: **38 passed, 0 failed**
- `cargo build --locked --release --target x86_64-pc-windows-msvc`: **Passed (0 warnings)**
- **Portable ZIP Verification:** Extracted to an isolated temp directory, launched `veloce-browser.exe`, verified `UserData\Profiles\default\veloce.db` was created locally via `portable.flag` without touching `%LOCALAPPDATA%\VeloceBrowser`, and closed cleanly.
- **Installer Verification:** Ran silent clean install (`Veloce-Setup-x64.exe /VERYSILENT /DIR=...`), launched installed `veloce-browser.exe --private https://example.com`, ran silent upgrade install, and ran silent uninstall (`unins000.exe`) verifying binary removal and user profile preservation.

## 3. Measured Process-Tree Performance (Release x64)
| Workload | Host Private (MB) | Full Process Tree (MB) | Process Count | Notes |
|---|---:|---:|---:|---|
| Native New Tab | 74.3 | 74.3 | 1 | `171.8 ms` launch-to-HWND; zero WebView2 renderer |
| 1 Loaded Tab (`example.com`) | 45.1 | 210.1 | 7 | WebView2 runtime + renderer |
| 5 Loaded Tabs | 45.4 | 310.0 | 11 | ~25 MB incremental per tab |
| 10 Loaded Tabs | 45.7 | 433.3 | 16 | Stable host memory |
| 50-Tab Open/Close Stress | 68.8 | 68.8 | 1 | Returned to 1 process; zero leak |

## 4. Known Limitations & Public Distribution Readiness
- **Code Signing:** Both `veloce-browser.exe` and `Veloce-Setup-x64.exe` are currently **unsigned**; Windows SmartScreen will display an unrecognized-app warning until signed with an EV/OV Authenticode certificate.
- **Status:**
  1. Successfully compiled: **Yes**
  2. Successfully packaged: **Yes**
  3. Successfully installed and tested locally: **Yes**
  4. Ready for public distribution: **Pending Authenticode code signing** (recommended before public download).
