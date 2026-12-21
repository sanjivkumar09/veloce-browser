# Changelog

## [0.6.0] - 2026-12-20 (Download Experience Upgrade)
### Added
- **Automatic Floating Download Popup** (`src/ui/download_popup.rs`): Native `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED` Win32/Direct2D popup positioned below the Downloads toolbar icon with fade + slide-down animation, 5-second auto-dismiss (paused on hover/focus), Escape/click-outside dismissal, latest 5 downloads, file-type badges, live progress/speed/ETA/percentage, Pause/Resume/Cancel/Retry/Open/Show-in-folder controls, and `"Show all downloads"`.
- **Animated Downloads Toolbar Icon** (`src/ui/chrome.rs`, `src/ui/d2d.rs`): Champagne circular progress ring, indeterminate arc animation, active count badge, start pulse, completion checkmark animation, paused/error indicators, and dynamic multi-line hover tooltip.
- **Real-Time Download Engine** (`src/core/downloads.rs`, `src/engine/webview2.rs`, `src/storage/sqlite.rs`): Centralized `DownloadManager` with 3-second rolling-average speed calculation, ~200ms UI refresh cadence, `EstimatedEndTimeChanged`, `CanResume`, human-readable `InterruptReason` mapping, COM event token cleanup, SQLite v4 schema migration, and consistent decimal byte/speed/ETA formatting (`B`, `KB`, `MB`, `GB`, `TB`).
- **Redesigned Downloads Library (`veloce://downloads`)** (`src/ui/internal_pages.rs`): Grouped sections (`Active downloads`, `Today`, `Yesterday`, `Previous downloads`), search, `"Open downloads folder"`, `"Clear download history"`, borderless rows with file-type badges, inline contextual actions (`Pause`/`Resume`/`Cancel`, `Open file`/`Show in folder`/`Copy link`/`Remove`, `Retry`), and progress bars restricted to active transfers.
- **Background Lifecycle & Safe Exit**: Originating tab closure preserves active WebView2 download operations; closing the last window with active downloads prompts for confirmation (`Continue downloading` vs `Cancel downloads and exit`).

## [0.5.0] - 2026-12-19 (Phase 5)
### Added
- **Veloce Shield Content Blocker** (`src/core/shield.rs`): `adblock-rust` (`adblock v0.13.9`) integrated with WebView2 `WebResourceRequested` (`AddWebResourceRequestedFilter` + `CreateWebResourceResponse` 403) supporting `Off`, `Balanced`, and `Strict` modes, per-site exclusions, real per-tab ad/tracker block counts, and background HTTPS filter-list updates (`curl.exe --proto =https --tlsv1.2 --max-filesize 10485760`).
- **Veloce Shield Toolbar Icon & Native Panel** (`src/ui/chrome.rs`, `src/ui/shield_panel.rs`): Shield icon inside the omnibox opening a compact native `ShieldPanelWindow` with host status, real ad/tracker block counts, per-site toggle, mode selector, and shortcut to Privacy & Security settings.
- **Origin-Specific Site Permission Manager** (`src/core/permissions.rs`): `Ask` / `Allow` / `Deny` rules per `(origin, PermissionKind)` with `Persistent` vs `SessionOnly` scopes and strict private-mode isolation.
- **Browsing Data Controls** (`src/core/browsing_data.rs`, `src/engine/webview2.rs`): `ICoreWebView2Profile2::ClearBrowsingData` / `ClearBrowsingDataInTimeRange` + SQLite history clearing for Last Hour / All Time.
- **Privacy & Security Settings Controls** (`src/ui/settings_window.rs`): Interactive Shield mode toggles, HTTPS filter-list update button, `Revoke All Site Permissions`, and `Clear Data (Last Hour / All Time)`.
- **Phase 5 Benchmark Suite** (`benchmarks/run_phase5_suite.ps1`): Fixed 1-tab URL count, added 5/10/20-tab Veloce vs Chrome vs Edge comparisons, 1.5s settling for 50-cycle recovery, and Shield Off/Balanced/Strict overhead measurement.

## [0.4.0] - 2026-12-19 (Phase 4)
### Added
- Native Library & Profiles Manager (`Ctrl+Shift+O` Bookmarks, `Ctrl+H` History, `Ctrl+J` Downloads, Profiles & Import).
- Netscape Bookmark HTML import/export and Chromium (Chrome, Edge, Brave) Bookmarks & History migration importer with URI safety filtering.
- Full WebView2 Download Management (`ICoreWebView2DownloadOperation` pause/resume/cancel, collision-safe filenames, executable warnings, Open/Show in Folder).
- Isolated Multi-Profile Registry (`--profile <name>`) and Private Browsing (`--private` + `SetIsInPrivateModeEnabled(true)`).
- Native Browser Menu (`☰` / `⚙`) and Tab Context Menus (`Duplicate`, `Pin`, `Mute`, `Close Others`, `Close to Right`, `Close`).
- Everyday navigation commands: Find in Page (`Ctrl+F`), Zoom (`Ctrl++`, `Ctrl+-`, `Ctrl+0`), Print (`Ctrl+P`).

### Fixed
- Separated `veloce://newtab` (Native New-Tab experience) from genuine `about:blank` web content.
- Bounded `EventQueue::critical` (`MAX_CRITICAL_EVENTS = 4096`) with overflow diagnostics.

## [0.3.0] - 2026-12-19 (Phase 3)
### Added
- Design tokens & UI densities (`Compact` and `Comfortable`) across Light, Dark, and System themes.
- Horizontal and Vertical tab layouts (`Ctrl+B` or Settings) with collapsible/resizable sidebar, compact icon mode, pinned tabs, and horizontal tab overflow scrolling.
- Workspaces (create, switch, persist) and collapsible Tab Groups with custom labels and colors.
- Native GDI/WIC New-Tab Experience (clock, search prompt, workspace quick-switcher, user shortcuts, frequent sites, bounded wallpaper cache) with zero WebView2 renderer overhead.
- Searchable 9-category Native Settings Window (`Ctrl+,` or `⚙`) and customizable `ShortcutMap` with conflict and Windows-reserved-shortcut detection.
- Optional Bookmarks Bar and customizable toolbar button visibility with reset.

### Fixed
- `EventQueue` split into non-dropping critical lifecycle events and per-tab coalesced high-frequency updates.
- WebView2 process-tree attribution via `ICoreWebView2::BrowserProcessId` and `ICoreWebView2Environment8::GetProcessInfos`.
- Automatic tab discarding made opt-in (`auto_discard_suspended_tabs = false`) with confirmation warning on manual discard.

## [0.2.0] - 2026-12-19 (Phase 2)
### Added
- Centralized `ResourceManager` with `GlobalMemoryStatusEx` memory-pressure detection and adaptive evaluation intervals.
- Configurable Performance Profiles (`Ultra Saver`, `Balanced`, `Performance`) with live switching and SQLite persistence.
- Native Browser Task Manager (`Shift+Escape` and `TM` toolbar button) showing full process-tree memory, CPU%, system RAM load, tab lifecycle states, and interactive `Activate` / `Suspend` / `Discard` / `Keep Awake` / `Close Tab` actions.
- Bounded WIC-decoded `FaviconCache` (128 entries) rendered via `AlphaBlend` in the native tab strip.
- 6-stage startup milestone instrumentation (`StartupMetrics`) and process-tree CPU sampling (`CpuSampler`).
- Comparative PowerShell benchmark runner (`benchmarks/run_benchmarks.ps1`) against Chrome, Edge, and Brave.

### Fixed
- Explicit removal of all WebView2 COM `EventRegistrationToken`s during tab teardown.
- Guard against orphaned WebView2 controllers when tabs close while controller creation is in flight.
- Bounded WebView2 event queue (`MAX_QUEUED_EVENTS = 512`) and user-initiated popup filtering.

## [0.1.0] - 2026-12-19 (Phase 1)
### Added
- Initial Rust + Win32 (`windows-rs`) + WebView2 (`webview2-com`) + SQLite (`rusqlite`) architecture.
- Modular core components for tabs, navigation, sessions, profiles, settings (v1 schema), history/bookmarks, downloads, permissions, performance, diagnostics, and themes.
- Native Win32 browser window with custom-drawn tab strip, toolbar, loading bar, subclassed omnibox, and inline settings panel.
- Shared WebView2 environment per profile, lazy tab initialization, safe `TrySuspend` support, and `ProcessFailed` crash isolation.
- Reproducible PowerShell benchmark suite (`benchmarks/run_benchmarks.ps1`) and GitHub Actions Windows CI workflow.
