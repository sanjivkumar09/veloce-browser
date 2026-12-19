# Changelog

## [0.1.0] - 2026-12-19 (Phase 1)
### Added
- Initial Rust + Win32 (`windows-rs`) + WebView2 (`webview2-com`) + SQLite (`rusqlite`) architecture.
- Modular core components for tabs, navigation, sessions, profiles, settings (v1 schema), history/bookmarks, downloads, permissions, performance, diagnostics, and themes.
- Native Win32 browser window with custom-drawn tab strip, toolbar, loading bar, subclassed omnibox, and inline settings panel.
- Shared WebView2 environment per profile, lazy tab initialization, safe `TrySuspend` support, and `ProcessFailed` crash isolation.
- Reproducible PowerShell benchmark suite (`benchmarks/run_benchmarks.ps1`) and GitHub Actions Windows CI workflow.
