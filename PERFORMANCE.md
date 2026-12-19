# Performance Engineering & Benchmarking — Veloce Browser

## Reference Hardware & Measured Environment

- **OS**: Microsoft Windows 11 Home Single Language (`10.0.26300`)
- **CPU**: 12th Gen Intel(R) Core(TM) i5-12500H
- **RAM**: 15.6 GB (16 GB)
- **WebView2 Evergreen Runtime**: `159.0.4402.72`
- **Phase 3 Release Binary Size**: `2,434,048` bytes (~2.32 MB)

## Phase 3 Performance & Resource Architecture

1. **Native New-Tab Experience (Zero WebView2 Overhead on Empty/New Tabs)**:
   - `about:blank` and `veloce://newtab` render natively in GDI/WIC (`src/ui/new_tab.rs`) without spawning a WebView2 controller or renderer until the user navigates to a webpage.
2. **Accurate WebView2 Process-Tree Accounting**:
   - Uses `ICoreWebView2::BrowserProcessId` and `ICoreWebView2Environment8::GetProcessInfos` (`WebView2Host::webview2_process_pids`) alongside Win32 `CreateToolhelp32Snapshot` so reparented `msedgewebview2.exe` processes are never missed.
3. **Coalesced Non-Dropping Event Queue (`EventQueue`)**:
   - Critical lifecycle events (`EnvironmentReady`, `ControllerReady`, `NavigationStarting`, `NavigationCompleted`, `NewWindowRequested`, `ProcessFailed`, `DownloadStarted`, `SuspendResult`, `AcceleratorKey`) are never dropped.
   - High-frequency per-tab updates (`SourceChanged`, `HistoryChanged`, `DocumentTitleChanged`, `FaviconBytes`, `AudibleChanged`) coalesce in-place per `TabId`.
4. **Opt-In Destructive Discard**:
   - Automatic discarding of suspended tabs is opt-in (`auto_discard_suspended_tabs = false` by default); ordinary nondestructive `TrySuspend` remains the default.

## Measured Benchmarks (5 Runs, Fresh Profiles)

Run via `.\benchmarks\run_benchmarks.ps1 -Runs 5` on `about:blank`:

| Browser | Runs | Startup Median (ms) | Startup P90 (ms) | Working Set Median (MB) | Private Mem Median (MB) | Process Count | Notes |
| :--- | :---: | :---: | :---: | :---: | :---: | :---: | :--- |
| **Veloce (Phase 3 Native NTP)** | 5 | **114.23** | **202.10** | **18.26** | **3.05** | **1** | Native New-Tab dashboard; 0 WebView2 renderers until navigation |
| **Veloce (Phase 1 WebView2 Tree)** | 5 | 207.84 | 597.62 | 301.44 | 130.29 | — | Full host + `msedgewebview2.exe` process tree |
| **Chrome** | 5 | 165.10 | 189.64 | 579.57 | 293.61 | 11 | Installed Google Chrome, fresh `--user-data-dir` |
| **Edge** | 5 | 178.41 | 200.46 | 773.29 | 406.57 | 14 | Installed Microsoft Edge, fresh `--user-data-dir` |
| **Brave** | 0 | — | — | — | — | — | Not installed on test machine |

### UI-Overhead Regression Gate
- **Host Private Memory**: `3.05 MB` (well within the `25 MB` regression budget).
- **Startup Latency**: `114.23 ms` median (45% faster than Phase 1 baseline `207.84 ms`, zero regression).
