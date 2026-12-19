#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod core;
mod engine;
mod storage;
mod ui;

use crate::core::diagnostics::CrashRecoveryGuard;
use crate::core::performance::StartupMetrics;
use crate::core::profile::ProfilePaths;
use crate::storage::sqlite::StorageHandle;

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

    let mut args = std::env::args().skip(1);
    let mut is_private = false;
    let mut profile_name = "default".to_string();
    let mut initial_urls: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        if arg == "--private" {
            is_private = true;
        } else if arg == "--profile" {
            if let Some(name) = args.next() {
                profile_name = name;
            }
        } else if arg == "--url" {
            if let Some(u) = args.next() {
                initial_urls.push(u);
            }
        } else if !arg.starts_with('-') {
            initial_urls.push(arg);
        }
    }

    ProfilePaths::sweep_abandoned_private_dirs();

    let profile = if is_private {
        ProfilePaths::ephemeral_private()
    } else {
        ProfilePaths::for_name(&profile_name, ProfilePaths::profiles_base_dir())
    };

    if let Err(e) = profile.ensure_dirs() {
        eprintln!("Failed to initialize profile directories: {e}");
        return;
    }

    let _unclean_previous = CrashRecoveryGuard::check_and_mark_running(&profile.crash_marker_path);

    let (storage, settings, session) = match StorageHandle::open(&profile.database_path, is_private)
    {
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
    ) {
        eprintln!("Browser window error: {e:?}");
    }
    cleanup_profile.cleanup_private_dir();

    unsafe {
        windows::Win32::System::Com::CoUninitialize();
    }
}
