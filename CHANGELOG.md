# Changelog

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
