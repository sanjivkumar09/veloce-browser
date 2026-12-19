use std::collections::HashMap;
use std::time::Instant;

#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessTreeMetrics {
    pub process_count: usize,
    pub total_working_set_bytes: u64,
    pub total_private_bytes: u64,
    pub cpu_percent: f64,
    pub includes_webview_processes: bool,
}

#[derive(Debug, Clone)]
pub struct StartupMetrics {
    pub process_start: Instant,
    pub first_visible_window_ms: Option<f64>,
    pub first_responsive_ui_ms: Option<f64>,
    pub webview_env_ready_ms: Option<f64>,
    pub first_navigation_complete_ms: Option<f64>,
    pub first_usable_page_ms: Option<f64>,
}

impl StartupMetrics {
    pub fn new() -> Self {
        Self {
            process_start: Instant::now(),
            first_visible_window_ms: None,
            first_responsive_ui_ms: None,
            webview_env_ready_ms: None,
            first_navigation_complete_ms: None,
            first_usable_page_ms: None,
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

#[derive(Default)]
pub struct CpuSampler {
    prev_proc_time_100ns: HashMap<u32, u64>,
    prev_wall_time: Option<Instant>,
    num_cpus: usize,
}

impl CpuSampler {
    pub fn new() -> Self {
        let num_cpus = std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1);
        Self {
            prev_proc_time_100ns: HashMap::new(),
            prev_wall_time: None,
            num_cpus,
        }
    }

    pub fn sample(&mut self, extra_root_pids: &[u32]) -> ProcessTreeMetrics {
        sample_process_tree_internal(Some(self), extra_root_pids)
    }
}

/// Samples the full process tree rooted at the current process (Rust host + WebView2 children).
#[allow(dead_code)]
pub fn sample_process_tree() -> ProcessTreeMetrics {
    sample_process_tree_internal(None, &[])
}

#[cfg(windows)]
fn sample_process_tree_internal(
    sampler: Option<&mut CpuSampler>,
    extra_root_pids: &[u32],
) -> ProcessTreeMetrics {
    use std::collections::{HashMap, HashSet};
    use windows::Win32::Foundation::{CloseHandle, FILETIME};
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    use windows::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};
    use windows::Win32::System::Threading::{
        GetCurrentProcessId, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_VM_READ,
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
    queue.extend(extra_root_pids.iter().copied().filter(|&p| p != 0));
    while let Some(pid) = queue.pop() {
        if tree_pids.insert(pid) {
            if let Some(kids) = children.get(&pid) {
                queue.extend(kids.iter().copied());
            }
        }
    }

    let mut metrics = ProcessTreeMetrics {
        process_count: tree_pids.len(),
        includes_webview_processes: !extra_root_pids.is_empty() || tree_pids.len() > 1,
        ..Default::default()
    };

    let mut current_cpu_times: HashMap<u32, u64> = HashMap::new();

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
        if sampler.is_some() {
            let mut creation = FILETIME::default();
            let mut exit = FILETIME::default();
            let mut kernel = FILETIME::default();
            let mut user = FILETIME::default();
            if unsafe { GetProcessTimes(handle, &mut creation, &mut exit, &mut kernel, &mut user) }
                .is_ok()
            {
                let k = ((kernel.dwHighDateTime as u64) << 32) | (kernel.dwLowDateTime as u64);
                let u = ((user.dwHighDateTime as u64) << 32) | (user.dwLowDateTime as u64);
                current_cpu_times.insert(pid, k.saturating_add(u));
            }
        }
        unsafe {
            let _ = CloseHandle(handle);
        }
    }

    if let Some(s) = sampler {
        let now = Instant::now();
        if let Some(prev_wall) = s.prev_wall_time {
            let elapsed_100ns = now.duration_since(prev_wall).as_secs_f64() * 10_000_000.0;
            if elapsed_100ns > 0.0 {
                let mut delta_proc_100ns: u64 = 0;
                for (&pid, &curr) in &current_cpu_times {
                    if let Some(&prev) = s.prev_proc_time_100ns.get(&pid) {
                        delta_proc_100ns =
                            delta_proc_100ns.saturating_add(curr.saturating_sub(prev));
                    }
                }
                let raw = (delta_proc_100ns as f64) / (elapsed_100ns * s.num_cpus as f64) * 100.0;
                metrics.cpu_percent = raw.clamp(0.0, 100.0);
            }
        }
        s.prev_proc_time_100ns = current_cpu_times;
        s.prev_wall_time = Some(now);
    }

    metrics
}

#[cfg(not(windows))]
fn sample_process_tree_internal(_sampler: Option<&mut CpuSampler>) -> ProcessTreeMetrics {
    ProcessTreeMetrics::default()
}
