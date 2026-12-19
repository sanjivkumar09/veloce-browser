# Security Policy & Architecture — Veloce Browser

## Threat Model

All external webpage content is treated as **untrusted**. Veloce Browser enforces a strict trust boundary between remote web content executing inside Microsoft Edge WebView2 (Chromium sandboxed renderer processes) and the native Rust/Win32 host process.

## Security Controls (Phase 1)

1. **No Unrestricted Native Bridge**:
   - `ICoreWebView2Settings::SetIsScriptEnabled` remains standard for web compatibility, while `SetAreHostObjectsAllowed(false)` and `SetIsWebMessageEnabled(false)` (unless explicitly scoped in future internal pages) prevent remote pages from invoking host objects or native Win32 APIs.
2. **Navigation & URI Validation (`core::navigation`)**:
   - Only `https://`, `http://`, `about:blank`, and safe internal routes are permitted for user/tab navigation.
   - Dangerous schemes (`javascript:`, `vbscript:`, `data:text/html`, `file://` from untrusted external redirects, `ms-msdt:`, `shell:`, etc.) are blocked or rejected at the navigation boundary.
3. **TLS & Sandbox Integrity**:
   - Certificate validation, site isolation, and WebView2 renderer sandboxing are **never** disabled or relaxed for performance.
   - Evergreen WebView2 Runtime is used so Chromium security patches are delivered automatically by Windows/Edge Update.
4. **Profile Isolation (`core::profile`)**:
   - Each profile uses a dedicated `user_data_folder` and dedicated SQLite database (`veloce.db`), preventing cross-profile cookie, cache, or history leakage.
5. **Safe Download Handling (`core::downloads`)**:
   - Download filenames are sanitized (stripping path traversal `..`, `/`, `\`, and reserved Windows device names `CON`, `PRN`, `AUX`, `NUL`, `COM1`–`COM9`, `LPT1`–`LPT9`) before saving to the user's Downloads directory.
6. **Permission Requests (`core::permissions`)**:
   - WebView2 permission requests (camera, microphone, geolocation, notifications, clipboard) are explicitly evaluated by `PermissionsManager` rather than silently auto-approved.
7. **Privacy & Diagnostics (`core::diagnostics`)**:
   - Passwords, authentication tokens, cookies, and full query strings are **never** written to diagnostic logs.
8. **Renderer Crash Isolation**:
   - `ProcessFailed` events on `ICoreWebView2` are handled per-tab: the affected tab transitions to an error/crashed state without terminating the host browser process or other tabs.
