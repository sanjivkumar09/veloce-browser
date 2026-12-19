use std::time::Instant;

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessTreeMetrics {
    pub process_count: usize,
    pub total_working_set_bytes: u64,
    pub total_private_bytes: u64,
}

#[derive(Debug, Clone)]
pub struct StartupMetrics {
    pub process_start: Instant,
    pub window_ready_ms: Option<f64>,
    pub webview_env_ready_ms: Option<f64>,
    pub first_page_usable_ms: Option<f64>,
}

impl StartupMetrics {
    pub fn new() -> Self {
        Self {
            process_start: Instant::now(),
            window_ready_ms: None,
            webview_env_ready_ms: None,
            first_page_usable_ms: None,
        }
    }

    pub fn elapsed_ms(&self) -> f64 {
        self.process_start.elapsed().as_secs_f64() * 1000.0
    }
}

impl Default for StartupMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// Samples the full process tree rooted at the current process (Rust host + WebView2 children).
#[cfg(windows)]
pub fn sample_process_tree() -> ProcessTreeMetrics {
    use std::collections::{HashMap, HashSet};
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
    };

    let root_pid = unsafe { GetCurrentProcessId() };
    let Ok(snapshot) = (unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) }) else {
        return ProcessTreeMetrics::default();
    };

    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut entry = PROCESSENTRY32W {
        dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };

    unsafe {
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                children
                    .entry(entry.th32ParentProcessID)
                    .or_default()
                    .push(entry.th32ProcessID);
                if Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
    }

    let mut tree_pids = HashSet::new();
    let mut queue = vec![root_pid];
    while let Some(pid) = queue.pop() {
        if tree_pids.insert(pid) {
            if let Some(kids) = children.get(&pid) {
                queue.extend(kids.iter().copied());
            }
        }
    }

    let mut metrics = ProcessTreeMetrics {
        process_count: tree_pids.len(),
        ..Default::default()
    };

    for pid in tree_pids {
        let Ok(handle) = (unsafe {
            OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                false,
                pid,
            )
        }) else {
            continue;
        };
        let mut pmc = PROCESS_MEMORY_COUNTERS_EX::default();
        let size = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        if unsafe { GetProcessMemoryInfo(handle, &mut pmc as *mut _ as *mut _, size) }.is_ok() {
            metrics.total_working_set_bytes += pmc.WorkingSetSize as u64;
            metrics.total_private_bytes += pmc.PrivateUsage as u64;
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    }

    metrics
}

#[cfg(not(windows))]
pub fn sample_process_tree() -> ProcessTreeMetrics {
    ProcessTreeMetrics::default()
}
