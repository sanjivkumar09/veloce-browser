# Security Policy & Architecture — Veloce Browser

## Password & Credential Management Policy

- Veloce delegates optional password autosave and autofill to WebView2's Chromium/DPAPI-protected profile storage (`ICoreWebView2Settings4::SetIsPasswordAutosaveEnabled` and `SetIsGeneralAutofillEnabled`), **disabled by default** (`false`) until explicitly enabled by the user.
- Plaintext passwords are **never** stored in Veloce's SQLite database or written to diagnostic logs.
- External browser cookies, active authentication tokens, and passwords are **never** silently extracted during data migration; only bookmarks and history URLs (validated via `is_safe_navigation_uri`) are imported through explicit user action.

## Private Browsing (`--private`)

- Private windows use `ICoreWebView2ControllerOptions::SetIsInPrivateModeEnabled(true)` paired with an isolated ephemeral `UserDataFolder` cleaned up on exit.
- Veloce writes **zero** persistent history, recently closed tabs, or session snapshots in private mode.
- Downloaded files, intentionally saved bookmarks, and external network/ISP records may still remain on disk or upstream. Private browsing does not make a user anonymous online.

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


## Phase 5: Veloce Shield & Privacy Hardening
- **Request-Level Content Blocking (`adblock-rust` v0.13.9)**:
  - Integrates `adblock::Engine` (`FilterSet` + `Engine::new_with_filter_set`) with WebView2 `AddWebResourceRequestedFilter("*", COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)` and `WebResourceRequested`, returning HTTP `403` via `CreateWebResourceResponse` for blocked advertising and tracking requests.
  - **Modes**: `Off`, `Balanced` (default, compatibility-first), and `Strict` (additional telemetry/tracker blocking). Top-level `document` navigations are never blocked in `Off` or `Balanced` modes.
  - **No MITM Proxy / No Security Weakening**: TLS certificate validation, Chromium site isolation, and WebView2 sandboxing remain unmodified.
  - **HTTPS Filter Updates**: `fetch_https_filter_list` enforces `https://` (`--proto =https --tlsv1.2 --max-filesize 10485760`), runs off the UI thread, and keeps the previous compiled snapshot intact if download or parsing fails.
  - **Engine Limitation**: WebView2 `WebResourceRequested` intercepts page-initiated subresources (`script`, `image`, `xmlhttprequest`, `subdocument`, etc.); background service-worker fetches outside active `ICoreWebView2` tab contexts are not intercepted by this handler.
- **Origin-Specific Permissions (`PermissionsManager`)**:
  - Supports `Ask` (`DefaultPrompt`), `Allow`, and `Deny` per `(origin, PermissionKind)` with `Persistent` vs `SessionOnly` scope.
  - Private browsing windows enforce `is_private = true` so private permission decisions never persist to normal profile settings.
- **Browsing Data Clearing (`ICoreWebView2Profile2`)**:
  - Supports clearing Cookies, Disk Cache, Site Storage (DOM), Download History, Autofill, and Passwords via `ClearBrowsingData` / `ClearBrowsingDataInTimeRange` scoped strictly to the active WebView2 profile, plus SQLite history deletion (`clear_history_since`).
- **Honest Scope**: Phishing protection, malware scanning, and anti-fingerprinting are not claimed or implemented in Phase 5.
