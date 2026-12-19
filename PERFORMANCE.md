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


## Phase 5 Multi-Tab & Shield Benchmarks (Windows 11 x64, i5-12500H, 15.6 GB RAM, WebView2 159.0.4402.72)

### Multi-Tab Memory & Process-Tree Comparison (`benchmarks/run_phase5_suite.ps1`)
Measured on deterministic local fixtures (`/static.html`, `/js.html`, `/dom.html`) across 5 runs for Veloce and 3 runs each for Chrome and Edge (complete process tree):

| Browser | Tabs | Procs | Private Median (MB) | Working Set Median (MB) | Notes |
|---|---:|---:|---:|---:|---|
| Veloce | 1 | 7 | 144.02 | 329.88 | First nav 333.88 ms; 50-cycle settled 143.53 MB |
| Chrome | 1 | 13 | 353.50 | 706.23 | Fresh `--user-data-dir` profile |
| Edge | 1 | 17 | 487.99 | 951.41 | Fresh `--user-data-dir` profile |
| Veloce | 5 | 11 | 258.74 | 566.08 | Switch median 5.01 ms |
| Chrome | 5 | 17 | 435.00 | 897.77 | — |
| Edge | 5 | 21 | 577.14 | 1145.84 | — |
| Veloce | 10 | 16 | 386.07 | 847.41 | 9/9 background tabs suspended |
| Chrome | 10 | 22 | 519.31 | 1118.84 | — |
| Edge | 10 | 26 | 718.30 | 1394.74 | — |
| Veloce | 20 | 26 | 574.82 | 1298.91 | After 50 close cycles + 1.5s settle: 574.30 MB |
| Chrome | 20 | 32 | 716.29 | 1596.61 | — |
| Edge | 20 | 36 | 919.51 | 1890.89 | — |

### Veloce Shield Overhead (`/shield_test.html` with ad & tracker scripts)
| Mode | Nav (ms) | Private (MB) | Working Set (MB) | Checked | Blocked Ads | Blocked Trackers | Avg Match (µs) |
|---|---:|---:|---:|---:|---:|---:|---:|
| Off | 1070.41 | 143.15 | 330.26 | 0 | 0 | 0 | 0.00 |
| Balanced | 915.75 | 145.22 | 332.05 | 4 | 1 | 1 | 29.20 |
| Strict | 316.14 | 146.06 | 332.56 | 5 | 1 | 2 | 18.16 |

- **Memory Overhead**: `+2.07 MB` private memory in `Balanced` (`+2.91 MB` in `Strict`) over `Off`.
- **Match Latency**: `18.16–29.20 µs` average per intercepted request.
