# Veloce Browser (Phase 4)

A performance-first, resource-efficient native desktop web browser for Windows 10 and Windows 11 (x64), built with **Rust**, **Win32 (`windows-rs`)**, **Microsoft WebView2 Evergreen**, and **SQLite**.

## Key Features

- **Native Lightweight Chrome**: Direct Win32 + double-buffered GDI UI (~2.50 MB release binary) with Horizontal and Vertical tab layouts, Compact/Comfortable densities, Light/Dark/System themes, and custom accent colors.
- **Native New-Tab Experience (`veloce://newtab`)**: Clock, search prompt, workspace quick-switcher, shortcuts, and optional frequent sites with zero WebView2 renderer overhead until navigation.
- **Workspaces, Tab Groups & Pinned Tabs**: Organize tabs into workspaces and collapsible color-labeled groups without sacrificing session persistence.
- **Library & Profiles (`Ctrl+Shift+O`, `Ctrl+H`, `Ctrl+J`)**: Native Bookmarks Manager (Netscape HTML import/export), History Manager (search, delete, clear by time range), Downloads Manager (WebView2 progress/pause/resume/cancel, collision-safe naming), Multi-Profile isolation (`--profile`), and Private Browsing (`--private`).
- **Adaptive Resource Management & Task Manager (`Shift+Escape`)**: `Ultra Saver`, `Balanced`, and `Performance` profiles, conservative tab protection, and live process-tree memory/CPU monitoring.
- **Migration Importer**: Explicitly authorized read-only import of Bookmarks and History from Chrome, Edge, and Brave.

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


## Phase 5 Highlights
- Built-in **Veloce Shield** (`adblock-rust` v0.13.9) with `Off` / `Balanced` / `Strict` modes, per-site exclusions, native Shield popup panel, and HTTPS filter-list updates.
- Centralized **Site Permission Manager** with origin-scoped `Persistent` / `SessionOnly` rules and private-mode isolation.
- **Clear Browsing Data** controls backed by `ICoreWebView2Profile2` and SQLite history pruning.
