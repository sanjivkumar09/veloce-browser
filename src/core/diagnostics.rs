use std::path::Path;

/// Tracks unclean shutdowns so the browser can offer safe session recovery.
pub struct CrashRecoveryGuard;

impl CrashRecoveryGuard {
    /// Returns `true` if a previous instance did not shut down cleanly.
    pub fn check_and_mark_running(marker_path: &Path) -> bool {
        let unclean_previous = marker_path.exists();
        let _ = std::fs::write(marker_path, b"running");
        unclean_previous
    }

    pub fn mark_clean_shutdown(marker_path: &Path) {
        let _ = std::fs::remove_file(marker_path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crash_marker_detects_unclean_exit() {
        let dir = std::env::temp_dir().join("veloce_crash_test");
        let _ = std::fs::create_dir_all(&dir);
        let marker = dir.join(".running.lock");
        let _ = std::fs::remove_file(&marker);

        assert!(!CrashRecoveryGuard::check_and_mark_running(&marker));
        assert!(CrashRecoveryGuard::check_and_mark_running(&marker));
        CrashRecoveryGuard::mark_clean_shutdown(&marker);
        assert!(!marker.exists());
    }
}
