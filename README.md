# Veloce Browser (Phase 1)

A performance-first, resource-efficient native desktop web browser for Windows 10 and Windows 11 (x64), built with **Rust**, **Win32 (`windows-rs`)**, **Microsoft WebView2 Evergreen**, and **SQLite**.

## Key Features (Phase 1)

- **Native Lightweight Chrome**: Direct Win32 + double-buffered GDI/DirectWrite UI with zero Electron/Node.js or secondary web UI overhead.
- **Multi-Tab Browsing**: Create, close, switch, and drag/reorder tabs, plus `Ctrl+Shift+T` recently-closed tab restoration.
- **Smart Omnibox**: Combined URL validation and configurable search-query detection (DuckDuckGo, Google, Bing, Brave Search, Startpage).
- **Navigation & Controls**: Back, Forward, Reload/Stop, DevTools (`F12` / `Ctrl+Shift+I`), Fullscreen (`F11`), Popup/new-window handling.
- **Resource-First Lifecycle**: Shared WebView2 environment per profile, lazy tab initialization, safe `TrySuspend` for eligible background tabs, and immediate controller disposal on close.
- **Customization**: Light, Dark, and System-automatic themes, custom accent colors, configurable startup behavior, and default search engine.
- **Nonblocking Persistence**: Background SQLite worker (WAL mode) for history, bookmarks, settings, and session state.

## Keyboard Shortcuts

| Shortcut | Action |
| :--- | :--- |
| `Ctrl+T` | New tab |
| `Ctrl+W` | Close active tab |
| `Ctrl+Shift+T` | Reopen last closed tab |
| `Ctrl+L` / `Alt+D` | Focus address bar |
| `Ctrl+R` / `F5` | Reload active tab |
| `Escape` | Stop loading (or exit fullscreen) |
| `Ctrl+Tab` / `Ctrl+Shift+Tab` | Next / Previous tab |
| `F11` | Toggle fullscreen |
| `F12` / `Ctrl+Shift+I` | Open WebView2 DevTools |
| `Alt+Left` / `Alt+Right` | Back / Forward |

## Building & Running

### Prerequisites
- Windows 10 / 11 (x64)
- Rust stable (`x86_64-pc-windows-msvc`)
- Visual Studio 2022 Build Tools (MSVC + Windows 10/11 SDK)
- Microsoft Edge WebView2 Evergreen Runtime (pre-installed on Windows 11)

### Commands
```powershell
# Development build & run
.\scripts\dev.ps1

# Optimized release build
.\scripts\release.ps1

# Run unit & integration tests
cargo test
```

See [ARCHITECTURE.md](ARCHITECTURE.md), [PERFORMANCE.md](PERFORMANCE.md), [SECURITY.md](SECURITY.md), and [ROADMAP.md](ROADMAP.md) for details.
