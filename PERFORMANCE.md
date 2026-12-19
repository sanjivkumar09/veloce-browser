# Performance Engineering & Benchmarking — Veloce Browser

## Reference Hardware & Measured Environment

- **OS**: Microsoft Windows 11 Home Single Language (`10.0.26300`)
- **CPU**: 12th Gen Intel(R) Core(TM) i5-12500H
- **RAM**: 15.6 GB (16 GB)
- **WebView2 Evergreen Runtime**: `159.0.4402.72`
- **Release Binary Size**: `2,310,656` bytes (~2.20 MB)

## Phase 2 Resource & Startup Architecture

1. **Centralized `ResourceManager`**:
   - Samples Windows `GlobalMemoryStatusEx` (`Normal`, `Elevated` ≥75% or <1.5 GB avail, `Critical` ≥88% or <512 MB avail).
   - Evaluates background tabs on a centralized adaptive interval (5 s normal, 2 s under pressure) with zero per-tab polling threads.
   - Enforces conservative tab protection (active tab, loading, audio/media, active downloads, camera/mic/calls, unsaved input, sensitive auth/payment URLs, site exclusions, and user `Keep Awake`).
   - Bounded suspension retries (max 3 attempts) and optional discard of long-idle suspended tabs.
2. **Three Configurable Performance Profiles**:
   - **Ultra Saver**: 30 s default sleep, 180 s discard-after-sleep, no speculative preloading.
   - **Balanced** (default): 300 s (5 min) default sleep, 1800 s discard-after-sleep, adaptive pressure response.
   - **Performance**: 1200 s (20 min) default sleep, 7200 s discard-after-sleep, prioritizes tab-switch responsiveness.
3. **Native Task Manager (`Shift+Escape`)**:
   - Samples full process-tree memory (`WorkingSetSize`, `PrivateUsage`) and CPU % (`GetProcessTimes` delta) only while open; stops sampling immediately when closed.
   - Explicitly discloses that WebView2 shares renderer/GPU/utility processes across tabs and never fabricates per-tab RAM/CPU figures.
4. **6-Stage Startup Milestone Instrumentation (`StartupMetrics`)**:
   - Tracks `process_start`, `first_visible_window_ms`, `first_responsive_ui_ms`, `webview_env_ready_ms`, `first_navigation_complete_ms`, and `first_usable_page_ms` independently of `WaitForInputIdle`.
5. **Memory & COM Hygiene**:
   - Stores and explicitly removes all 12 WebView2 COM `EventRegistrationToken`s during tab teardown.
   - Guards `attach_controller` against orphaned controllers if a tab is closed while `CreateCoreWebView2Controller` is in flight.
   - Bounded WIC-decoded `FaviconCache` (max 128 entries, max 64 KB per PNG) using `DeleteObject` on eviction.
   - Bounded WebView2 event queue (`MAX_QUEUED_EVENTS = 512`).

## Measured Benchmarks (5 Runs, Fresh Profiles)

Run via `.\benchmarks\run_benchmarks.ps1 -Runs 5` on `about:blank`:

| Browser | Runs | Startup Median (ms) | Startup P90 (ms) | Working Set Median (MB) | Private Mem Median (MB) | Process Count | Notes |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Veloce** (Phase 2) | 5 | 202.44 | 217.35 | 21.82* | 3.59* | 1* | *Host process only; WebView2 child tree not attached to `$proc.Id` within 1.5 s window on this run |
| **Veloce** (Phase 1 full tree) | 5 | 207.84 | 597.62 | 301.44 | 130.29 | — | Full host + `msedgewebview2.exe` process tree |
| **Chrome** | 5 | 188.34 | 355.65 | 570.90 | 288.53 | 11 | Installed Google Chrome, fresh `--user-data-dir` |
| **Edge** | 5 | 348.30 | 361.64 | 757.41 | 397.92 | 15 | Installed Microsoft Edge, fresh `--user-data-dir` |
| **Brave** | 0 | — | — | — | — | — | Not installed on test machine |

> **Pending Benchmarks**: Multi-tab loaded scenarios (1, 5, 10, 20 active tabs), 10-tab sleep-delay verification, 50-tab open/close leak test, and tab-switching latency require interactive GUI automation and remain marked pending.
