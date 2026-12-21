# Veloce Browser 2.0 — Feature Matrix (Phase 0 Audit)

Baseline audited at branch `veloce-v2` (branched from `fix/browser-interaction-engine` @ `a83b5e4154804aaff41832d7ce0160b92c5cae83`, `veloce-browser.exe` = `8,221,696` bytes, 48/48 unit tests passing).

| Feature Area | Status | Notes / Location |
|---|---|---|
| Core Win32 + Direct2D + WebView2 + SQLite Architecture | IMPLEMENTED AND VERIFIED | `src/ui/window.rs`, `src/engine/webview2.rs`, `src/storage/sqlite.rs` |
| Tab Lifecycle, Pin, Mute, Duplicate, Reopen, Vertical/Horizontal, Groups | IMPLEMENTED AND VERIFIED | `src/core/tab.rs`, `src/ui/chrome.rs` (48 tests pass) |
| Tab Drag-to-Reorder & Tear-Off to New Window | IMPLEMENTED AND VERIFIED | `src/ui/window.rs`, `src/ui/window_helpers.rs` |
| Session Restore & Crash Recovery | IMPLEMENTED AND VERIFIED | `src/core/session.rs`, `src/core/diagnostics.rs` |
| Multi-Browser, Multi-Profile Migration & Onboarding (`veloce://welcome`) | IMPLEMENTED AND VERIFIED | `src/core/migration.rs`, `src/ui/migration_ui.rs` |
| Download Popup, Progress Ring & `veloce://downloads` | IMPLEMENTED AND VERIFIED | `src/core/downloads.rs`, `src/ui/download_popup.rs` |
| Veloce Shield Content Blocker (`adblock-rust`) & Site-Info Popover | IMPLEMENTED AND VERIFIED | `src/core/shield.rs`, `src/ui/shield_panel.rs`, `src/core/permissions.rs` |
| Native Center-Focused New Tab Page (`veloce://newtab`) | IMPLEMENTED AND VERIFIED | `src/ui/new_tab.rs` |
| Native Task Manager (`Shift+Esc`) & ResourceManager | IMPLEMENTED AND VERIFIED | `src/core/resource_manager.rs`, `src/ui/task_manager.rs` |
| Omnibox Local Suggestions & Switch-to-Tab | IMPLEMENTED AND VERIFIED | `src/ui/omnibox.rs`, `src/ui/omnibox_popup.rs` |
| Reader Mode (`F9`), Quick Mute, Userscripts, Session JSON Export/Import | IMPLEMENTED BUT UNVERIFIED | Implemented in `window.rs` / `settings.rs`; needs interactive verification |
| Online Search Suggestions, Paste & Go, Clear Button, Inline Autocomplete | MISSING | Planned for Phase 2 |
| Veloce Command Palette (`Ctrl+Space`) | MISSING | Planned for Phase 3 |
| Dedicated Tab Search (`Ctrl+Shift+A`) & Tab Hover Previews | MISSING | Planned for Phase 4 |
| Split-Screen Browsing | MISSING | Planned for Phase 5 |
| Collapsible Smart Sidebar | MISSING | Planned for Phase 6 |
| Workspaces 2.0 (Templates, Duplicate, Save/Restore) | PARTIALLY IMPLEMENTED | Basic workspaces in `src/core/workspace.rs`; Phase 7 expands |
| Performance Dashboard (`veloce://performance`) & Battery Saver | MISSING | Planned for Phase 8 |
| Picture-in-Picture & Global Media Controls | MISSING | Planned for Phase 10 |
| Screenshot Tool, QR Generator, Notes, Calculator, Translation | MISSING | Planned for Phase 11 |
| Veloce Focus Mode | MISSING | Planned for Phase 12 |
| Extension Management (`veloce://extensions`) | MISSING | Planned for Phase 13 |
| Shield 2.0 Dashboard & Permission Center | PARTIALLY IMPLEMENTED | Planned for Phase 14 |
| Design System 2.0 (6 Named Themes) | PARTIALLY IMPLEMENTED | Light/Dark/System + accents exist; 6 named themes in Phase 16 |
| Windows UIA Accessibility, Jump Lists, Taskbar Progress | MISSING | Planned for Phase 19 |
| Signed Auto-Updater | PARTIALLY IMPLEMENTED | Basic release check exists; manifest/signature verification in Phase 20 |
| Veloce Sync & Account Architecture | MISSING | Planned for Phase 21 |
| Optional Local Ollama AI Assistant | MISSING | Planned for Phase 22 |
| Android Foundation | BLOCKED | Requires separate Android SDK/NDK project (Phase 23) |
