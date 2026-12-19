# Roadmap — Veloce Browser

## Phase 1 (Current — Core Browser Foundation)
- [x] Architecture & Win32/WebView2 technology selection
- [x] Modular core (`tab`, `navigation`, `session`, `profile`, `settings`, `history`, `downloads`, `permissions`, `performance`, `diagnostics`, `theme`)
- [x] Native Win32 chrome (tab strip, toolbar, omnibox, settings panel)
- [x] WebView2 Evergreen integration with shared environment & lazy tab loading
- [x] Light, Dark, and System themes + custom accent colors
- [x] Configurable search engines & startup preferences
- [x] Keyboard shortcuts (`Ctrl+T`, `Ctrl+W`, `Ctrl+Shift+T`, `Ctrl+L`, `Ctrl+R`, `Ctrl+Tab`, `F11`, `F12`)
- [x] Nonblocking SQLite storage & reproducible process-tree benchmark suite

## Phase 2 (Planned — Customization & Productivity)
- Vertical tab layout & tab groups / workspaces
- Compact vs. comfortable interface density toggle
- Customizable toolbar button layout
- Optional bookmarks bar & interactive bookmark manager UI
- Custom keyboard shortcut remapping
- Download manager flyout UI & pause/resume controls
- Custom New Tab Page (lightweight native/local)

## Phase 3 (Planned — Advanced Power & Extensions)
- Multi-profile switcher UI
- Site-specific permission & content-blocking controls
- Session & workspace export/import
- Memory/CPU per-tab task manager overlay
