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

## Phase 2 (Current — Adaptive Performance & Resource Management)
- [x] Centralized `ResourceManager` with Windows `GlobalMemoryStatusEx` pressure detection
- [x] Three configurable performance profiles (`Ultra Saver`, `Balanced`, `Performance`)
- [x] Conservative tab protection (audio, downloads, capture/calls, unsaved input, auth/payment URLs, site exclusions, Keep Awake)
- [x] Native Browser Task Manager (`Shift+Escape`) with honest process-tree memory/CPU attribution
- [x] Explicit COM `EventRegistrationToken` cleanup & orphaned controller prevention
- [x] Bounded WIC-decoded favicon cache (`FaviconCache`) rendered in the native tab strip
- [x] 6-stage startup milestone instrumentation
- [ ] Multi-tab interactive UI automation & screenshot harness for 5/10/20-tab real-site comparisons

## Phase 3 (Current — Advanced Power & User Features)
- [x] Multi-profile switcher UI
- [x] Site-specific permission & content-blocking controls (Omnibox Site-Info popover + Veloce Shield)
- [x] Session & workspace JSON export/import + crash recovery prompt
- [x] Reader Mode (`F9`), quick mute-all audible tabs, and built-in Userscripts
- [x] In-app update check & Autofill/Password settings controls
- [ ] Memory/CPU per-tab task manager overlay
