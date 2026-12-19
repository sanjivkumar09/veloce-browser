# Performance Engineering & Benchmarking — Veloce Browser

## Engineering Targets (Reference Hardware)

Reference hardware: **Intel Core i5-12500H, 16 GB RAM, NVIDIA RTX 3050, Windows x64**.

| Metric | Target | Notes |
| :--- | :--- | :--- |
| Cold startup time | < 2,000 ms | Process launch to interactive window |
| Warm startup time | < 1,000 ms | Cached binaries & Evergreen runtime |
| Idle CPU usage | < 1.0% | Single tab on `about:blank`, no background polling |
| Tab switching latency | < 50 ms | Active tab controller swap + chrome repaint |
| Memory leak on repeated open/close | 0 persistent growth | Immediate `ICoreWebView2Controller::Close()` |

## Architectural Optimizations

1. **One Shared WebView2 Environment per Profile**: Avoids spawning duplicate browser/GPU/network service trees across tabs.
2. **Lazy WebView2 Initialization**: Restored session tabs stay `Unloaded` with zero WebView2 controller allocated until activated.
3. **Safe Background Tab Suspension**: Background tabs eligible for suspension (no active audio, no active downloads, not locked) invoke `ICoreWebView2_3::TrySuspend` to release renderer working set.
4. **Zero UI-Thread Blocking**: All SQLite reads/writes run on a dedicated background thread in WAL mode; settings persistence is debounced (400 ms).
5. **Event-Driven Win32 Loop**: No timer polling in idle state; `WM_PAINT` is double-buffered and invalidated only on state changes.
6. **Release Profile**: LTO (`lto = "thin"`), `codegen-units = 1`, `opt-level = 3`, `strip = "symbols"`.

## Reproducible Benchmark Suite

Run the automated Windows process-tree benchmark suite:

```powershell
.\benchmarks\run_benchmarks.ps1
```

The script measures the **entire process tree** (the `veloce-browser.exe` host process plus all child `msedgewebview2.exe` processes) across 8 scenarios:
1. Empty browser
2. One loaded webpage
3. Five loaded tabs
4. Ten loaded tabs
5. Twenty loaded tabs
6. Repeated tab opening and closing
7. Suspended background tabs
8. Browser shutdown and session restoration

It computes **median, p90, and p95** across multiple runs and optionally compares against installed Chrome, Edge, and Brave using identical URLs.

> **Benchmark Results Status**: See `benchmarks/results/` after running `.\benchmarks\run_benchmarks.ps1`. Results are never fabricated; unrun scenarios are marked pending.
