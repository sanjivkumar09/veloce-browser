# Veloce Browser — Installation Guide

## Option 1: Windows Installer (`Veloce-Setup-x64.exe`)
1. Run `Veloce-Setup-x64.exe` (no administrator privileges required; installs per-user to `%LOCALAPPDATA%\Programs\Veloce`).
2. If Microsoft Edge WebView2 Evergreen Runtime is not already present, Setup automatically downloads, verifies Microsoft's Authenticode signature, and installs it.
3. Choose whether to create a Desktop shortcut, then click **Install**.
4. To make Veloce your default browser, check the optional post-install prompt or open **Windows Settings > Apps > Default apps > Veloce Browser**.
5. To upgrade, run a newer `Veloce-Setup-x64.exe` — all profiles, bookmarks, history, shortcuts, and sessions in `%LOCALAPPDATA%\VeloceBrowser` are preserved.

## Option 2: Portable Edition (`Veloce-Portable-x64.zip`)
1. Extract `Veloce-Portable-x64.zip` to any folder.
2. Run `veloce-browser.exe`.
3. `portable.flag` isolates portable user data into `.\UserData\Profiles` inside the extracted folder.
