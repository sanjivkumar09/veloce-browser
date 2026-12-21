#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod engine;
mod storage;
mod ui;

#[cfg(any(debug_assertions, feature = "bench"))]
use std::path::PathBuf;

use crate::core::diagnostics::CrashRecoveryGuard;
use crate::core::performance::StartupMetrics;
use crate::core::profile::ProfilePaths;
use crate::storage::sqlite::StorageHandle;
use crate::ui::window::BenchConfig;

fn main() {
    let startup_metrics = StartupMetrics::new();

    unsafe {
        let _ = windows::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(
            windows::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
        );
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_APARTMENTTHREADED,
        );
    }

    ProfilePaths::sweep_abandoned_private_dirs();

    let mut args = std::env::args().skip(1);
    let mut is_private = false;
    let mut is_guest = false;
    let mut profile_name = "default".to_string();
    let mut initial_urls: Vec<String> = Vec::new();
    #[cfg_attr(not(any(debug_assertions, feature = "bench")), allow(unused_mut))]
    let mut bench = BenchConfig::default();

    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--private" => is_private = true,
            "--guest" => is_guest = true,
            "--profile" => {
                if let Some(name) = args.next() {
                    profile_name = name;
                }
            }
            "--url" => {
                if let Some(u) = args.next() {
                    initial_urls.push(u);
                }
            }
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--test-bench-output" => {
                if let Some(p) = args.next() {
                    bench.output_path = Some(PathBuf::from(p));
                }
            }
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-tabs" => {
                if let Some(n) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                    bench.target_tabs = Some(n);
                }
            }
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-switch" => bench.switch_tabs = true,
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-suspend-after-ms" => {
                if let Some(ms) = args.next().and_then(|s| s.parse::<u64>().ok()) {
                    bench.suspend_wait_ms = Some(ms);
                }
            }
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-close-cycle" => {
                if let Some(n) = args.next().and_then(|s| s.parse::<usize>().ok()) {
                    bench.close_cycles = n;
                }
            }
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-exit" => bench.exit_after_load = true,
            #[cfg(any(debug_assertions, feature = "bench"))]
            "--bench-shield" => {
                if let Some(m) = args.next() {
                    bench.shield_mode = match m.to_ascii_lowercase().as_str() {
                        "off" => Some(crate::core::shield::ShieldMode::Off),
                        "strict" => Some(crate::core::shield::ShieldMode::Strict),
                        _ => Some(crate::core::shield::ShieldMode::Balanced),
                    };
                }
            }
            _ if !arg.starts_with('-') => initial_urls.push(arg),
            _ => {}
        }
    }

    if let Some(target) = bench.target_tabs {
        if !initial_urls.is_empty() && initial_urls.len() < target {
            let base = initial_urls.clone();
            while initial_urls.len() < target {
                let u = &base[initial_urls.len() % base.len()];
                initial_urls.push(u.clone());
            }
        }
    }

    let profile = if is_private {
        ProfilePaths::ephemeral_private()
    } else if is_guest {
        ProfilePaths::ephemeral_guest()
    } else {
        ProfilePaths::for_name(&profile_name, ProfilePaths::profiles_base_dir())
    };

    if let Err(e) = profile.ensure_dirs() {
        eprintln!("Failed to initialize profile directories: {e}");
        return;
    }

    let unclean_previous = CrashRecoveryGuard::check_and_mark_running(&profile.crash_marker_path);

    let (storage, settings, session) =
        match StorageHandle::open(&profile.database_path, is_private || is_guest) {
            Ok(res) => res,
            Err(e) => {
                eprintln!("Failed to open profile SQLite database: {e}");
                CrashRecoveryGuard::mark_clean_shutdown(&profile.crash_marker_path);
                profile.cleanup_private_dir();
                return;
            }
        };

    let cleanup_profile = profile.clone();
    if let Err(e) = ui::window::run_browser(
        profile,
        storage,
        settings,
        session,
        startup_metrics,
        initial_urls,
        bench,
        unclean_previous,
    ) {
        eprintln!("Browser window error: {e:?}");
    }
    cleanup_profile.cleanup_private_dir();

    unsafe {
        windows::Win32::System::Com::CoUninitialize();
    }
}
