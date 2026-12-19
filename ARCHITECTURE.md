# Architecture — Veloce Browser (Phase 1)

## 1. UI Framework Evaluation & Technical Decision

Before implementation, we evaluated the available Rust-native Windows UI frameworks against three criteria: **performance** (startup time, memory, binary size, idle CPU), **maintainability** (upstream support, ecosystem stability), and **WebView2 compatibility** (`HWND` parenting, resize, DPI scaling, z-order/airspace, keyboard accelerators).

| Framework | Startup & Memory | WebView2 Compatibility | Maintainability | Verdict |
| :--- | :--- | :--- | :--- | :--- |
| **Direct Win32 + Direct2D/GDI (`windows-rs`)** | Minimal (~2–4 MB binary, sub-50 ms window creation, zero extra GPU swapchain) | Native `HWND` hosting, zero airspace issues, direct `SetBounds`, `PerMonitorV2` DPI, `AcceleratorKeyPressed` | Official Microsoft `windows` crate | **Selected** |
| **WinUI 3 (`windows-apps-rs`)** | Heavy XAML runtime + Windows App SDK (~50–100 MB), slower cold start | Good, but Rust WinRT projections for WinUI 3 are experimental | Low in Rust | Rejected |
| **egui (`eframe`)** | Continuous/retained GPU loop + extra D3D/OpenGL context alongside Chromium | Poor: WebView2 child `HWND` occludes egui popups/menus (airspace problem) | Good | Rejected |
| **iced / slint / floem** | Extra retained-mode widget tree + GPU context | Airspace/z-order occlusion with child `HWND`s; requires workarounds for overlays | Medium | Rejected |
| **tauri / wry** | Uses a second WebView2 instance for the UI | Violates the single-engine / no-secondary-web-UI constraint | Good | Rejected |

### Decision
We selected **Direct Win32 + Double-Buffered GDI/DirectWrite (`windows` crate)** for the native chrome, paired with **native Win32 child `EDIT` control** (subclassed for omnibox IME, clipboard, selection, and keyboard shortcuts) and **`webview2-com`** for WebView2 Evergreen hosting.

## 2. Modular Component Architecture

Business logic is decoupled from Win32 `HWND` rendering in `src/core/`, while `src/platform/` handles Win32 windowing, custom chrome painting, DPI, and WebView2 COM integration:

```text
src/
├── main.rs                  # Entry point, single-instance/startup timing, Win32 message loop
├── core/
│   ├── tab.rs               # Tab state machine (Unloaded..Closed), lifecycle eligibility rules
│   ├── resource_manager.rs  # Centralized ResourceManager, memory pressure, performance profiles
│   ├── favicon_cache.rs     # Bounded LRU WIC-decoded favicon cache (128 entries, 64 KB cap)
│   ├── navigation.rs        # URL validation, search-query detection, URI safety filter
│   ├── session.rs           # Session snapshot & lazy-restoration model
│   ├── profile.rs           # Profile directory isolation & paths
│   ├── settings.rs          # Versioned settings schema (v1), debounced persistence
│   ├── history.rs           # History & bookmarks domain models
│   ├── downloads.rs         # Download tracking & safe filename/path validation
│   ├── permissions.rs       # Permission policy & site-isolation enforcement
│   ├── performance.rs       # Process tree memory/CPU sampling & startup/switch metrics
│   ├── diagnostics.rs       # Crash recovery markers & structured diagnostics (no PII)
│   └── theme.rs             # Light, Dark, System theme resolution & accent color palette
├── storage/
│   └── sqlite.rs            # Nonblocking background SQLite worker (WAL mode)
├── engine/
│   └── webview2.rs          # Shared WebView2 environment, lazy controller creation, suspension
└── ui/
    ├── window.rs            # Main Win32 window, PerMonitorV2 DPI, DWM dark mode, fullscreen
    ├── chrome.rs            # Compact tab strip, toolbar buttons, loading indicator, theme colors
    ├── omnibox.rs           # Subclassed Win32 EDIT control for URL/search & shortcuts
    └── settings_panel.rs    # Native inline settings panel (theme, accent, search engine, startup)
```

## 3. Event-Driven Concurrency Model

- **UI Thread**: Runs the Win32 message loop (`GetMessageW` / `TranslateMessage` / `DispatchMessageW`) and hosts WebView2 STA COM callbacks. Zero blocking I/O or SQLite queries ever run on the UI thread.
- **Storage Worker Thread**: A single dedicated background thread receives write/query commands over `std::sync::mpsc` and executes SQLite operations in WAL mode, notifying the UI thread via `PostMessageW` only when results are needed.
- **Debounced Persistence**: Settings changes are coalesced in memory and flushed to disk/SQLite after a 400 ms debounce window (or immediately on graceful shutdown).

## 4. Tab Lifecycle & Resource Management

Each tab tracks an explicit lifecycle state:

`Unloaded` → `Loading` → `Active` ↔ `Background` → `Suspended` → `Discarded` → `Restoring` → `Closed`

- **Shared Environment**: One `ICoreWebView2Environment` per profile is shared across compatible tabs.
- **Lazy Initialization**: Restored session tabs start in `Unloaded` with zero WebView2 controller allocated until selected.
- **Safe Suspension**: Background tabs are only eligible for `TrySuspend` when they are not playing audio/media, have no active downloads, and are not in a protected state. If eligibility cannot be established, the tab remains running.
- **Immediate Disposal**: Closing a tab immediately calls `ICoreWebView2Controller::Close()` and drops COM references to prevent orphaned `msedgewebview2.exe` processes.
