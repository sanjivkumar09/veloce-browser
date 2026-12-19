use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Interrupted,
    Canceled,
}

impl DownloadStatus {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::InProgress => "Downloading",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Interrupted => "Interrupted",
            Self::Canceled => "Canceled",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DownloadRecord {
    pub id: u64,
    pub filename: String,
    pub source_url: String,
    pub target_path: PathBuf,
    pub bytes_received: u64,
    pub total_bytes: Option<u64>,
    pub speed_bps: u64,
    pub status: DownloadStatus,
    pub started_ms: u64,
    pub is_executable_warning: bool,
}

impl DownloadRecord {
    #[allow(dead_code)]
    pub fn progress_percent(&self) -> Option<u32> {
        let total = self.total_bytes?;
        if total == 0 {
            return None;
        }
        Some(((self.bytes_received.saturating_mul(100)) / total).min(100) as u32)
    }

    #[allow(dead_code)]
    pub fn eta_seconds(&self) -> Option<u64> {
        let total = self.total_bytes?;
        if self.speed_bps == 0 || self.bytes_received >= total {
            return None;
        }
        Some((total - self.bytes_received) / self.speed_bps)
    }
}

const RESERVED_WINDOWS_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
    "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

const EXECUTABLE_EXTENSIONS: &[&str] = &[
    "exe", "msi", "bat", "cmd", "ps1", "vbs", "js", "scr", "com", "dll", "hta",
];

pub fn is_potentially_dangerous_filename(filename: &str) -> bool {
    let ext = filename
        .rsplit('.')
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    EXECUTABLE_EXTENSIONS.contains(&ext.as_str())
}

/// Sanitizes an untrusted download filename for safe storage on Windows.
pub fn sanitize_filename(raw: &str) -> String {
    let base = raw.rsplit(['/', '\\']).next().unwrap_or("download").trim();
    let mut cleaned: String = base
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' | '\0'..='\x1F' => '_',
            _ => c,
        })
        .collect();
    while cleaned.ends_with('.') || cleaned.ends_with(' ') {
        cleaned.pop();
    }
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." {
        cleaned = "download.bin".to_string();
    }
    let stem = cleaned.split('.').next().unwrap_or(&cleaned);
    if RESERVED_WINDOWS_NAMES
        .iter()
        .any(|r| r.eq_ignore_ascii_case(stem))
    {
        cleaned = format!("_{cleaned}");
    }
    cleaned
}

/// Resolves a collision-free target path (`name (1).ext`, `name (2).ext`, ...) without overwriting.
pub fn unique_download_path(dir: &Path, filename: &str) -> PathBuf {
    let safe = sanitize_filename(filename);
    let candidate = dir.join(&safe);
    if !candidate.exists() {
        return candidate;
    }
    let path = Path::new(&safe);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("download");
    let ext = path.extension().and_then(|s| s.to_str());

    for n in 1..10_000u32 {
        let numbered = match ext {
            Some(e) => format!("{stem} ({n}).{e}"),
            None => format!("{stem} ({n})"),
        };
        let p = dir.join(numbered);
        if !p.exists() {
            return p;
        }
    }
    dir.join(format!("{stem}_{}.bin", std::process::id()))
}

pub fn default_downloads_dir() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(|u| PathBuf::from(u).join("Downloads"))
        .unwrap_or_else(|| PathBuf::from("."))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_traversal_and_reserved_names() {
        assert_eq!(sanitize_filename("../../evil/payload.exe"), "payload.exe");
        assert_eq!(sanitize_filename("CON.txt"), "_CON.txt");
        assert_eq!(sanitize_filename("   "), "download.bin");
        assert!(is_potentially_dangerous_filename("installer.exe"));
        assert!(!is_potentially_dangerous_filename("report.pdf"));
    }

    #[test]
    fn collision_handling_never_overwrites() {
        let dir = std::env::temp_dir().join("veloce_dl_collision_test");
        let _ = std::fs::create_dir_all(&dir);
        let first = dir.join("sample.txt");
        let _ = std::fs::write(&first, b"existing");
        let next = unique_download_path(&dir, "sample.txt");
        assert_ne!(next, first);
        assert!(next.to_string_lossy().contains("sample (1).txt"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
