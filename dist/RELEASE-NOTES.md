# Veloce Browser v0.1.0 Release Notes

## Highlights
- **Native Windows Performance:** Rust + Win32 + Direct2D/DirectWrite + WebView2 Evergreen architecture with lazy tab initialization, bounded favicon/wallpaper caches, and zero idle CPU rendering.
- **Champagne & Graphite Modern Classic UI:** Center-focused New Tab page with `Champagne-Center.jpg` wallpaper, circular shortcuts with drag-and-drop & full editing, Recent Websites popover, and live Customize panel.
- **Toolbar & Navigation Polish:** Integrated Chrome-style Home button beside the address bar, themed Modern Classic three-dot menu anchored below the menu button, hover tooltips on toolbar/tab controls, and Google default search.
- **True HTML5 Video Fullscreen:** Borderless monitor fullscreen via `ContainsFullScreenElementChanged`, covering the taskbar cleanly while preserving playback and restoring window placement on `Escape`.
- **Veloce Shield:** Built-in `adblock-rust` network & cosmetic filtering with per-site exceptions and real-time counters.
- **Profiles, Workspaces & Tab Groups:** Isolated persistent profiles, Private & Guest windows, tab groups, pinned tabs, and vertical/horizontal tab layouts.
