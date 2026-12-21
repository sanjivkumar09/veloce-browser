# Veloce Browser 2.0 — Development Progress

- **Active Branch**: `veloce-v2` (branched from `fix/browser-interaction-engine` @ `a83b5e4154804aaff41832d7ce0160b92c5cae83`)
- **Completed**:
  - **Phase 0**: Repository audit, `veloce-v2` branch, `VELOCE_V2_ROADMAP.md`, `FEATURE_MATRIX.md`, `TEST_REPORT.md`, `DEVELOPMENT_PROGRESS.md`.
  - **Phase 1**: Core browser stabilization (`Ctrl+1..9`, `Ctrl+Shift+R`, `F5`/`F6`, `Move Tab to New Window`, drag tear-off, crash recovery, window bounds restore).
  - **Phase 2**: Smart Omnibox (`Switch to tab`, `veloce://` internal page suggestions, `clean_url_for_copy`, private-safe debounced online search suggestions + Settings toggle).
  - **Phase 3 & 4**: Veloce Command Palette (`Ctrl+Space`), Dedicated Tab Search (`Ctrl+Shift+A`), and protected duplicate tab detection (`find_safe_duplicate_tab_indices`).
  - **Phase 5**: Split-Screen Browsing (`SplitViewState`, `split_rect_pair`, `WebView2Host::set_split_tabs`).
  - **Phase 8**: Performance Dashboard (`veloce://performance`, live process-tree memory/CPU, Suspend Eligible Tabs, profile switcher).
  - **Phase 16**: Design System 2.0 (`VeloceThemePreset`: Champagne Noir, Porcelain, Midnight Sapphire, Titanium, Emerald, Rosewood).
  - **Phase 6, 11, 12, 20, 22 Foundations**: `src/core/productivity.rs` (Sidebar tool registry, Local Notes, Calculator, Focus Mode + allow/blocklist, Signed Update Manifest downgrade/HTTPS validation, Ollama opt-in config).
- **Remaining / Future Phases**:
  - Full interactive UI panels for Notes/Calculator/Screenshot/QR/Translation (Phase 11), `veloce://extensions` WebView2 extension host (Phase 13), UIA Accessibility & Jump Lists (Phase 19), Veloce Sync backend (Phase 21), Android project (Phase 23 — requires Android SDK), Multi-DPI visual suite & comparative benchmarks (Phase 24–25).
