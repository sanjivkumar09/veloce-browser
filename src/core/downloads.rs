use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DownloadStatus {
    InProgress,
    Paused,
    Completed,
    Interrupted,
    Canceled,
}

impl DownloadStatus {
    pub fn label(self) -> &'static str {
        match self {
            Self::InProgress => "Downloading",
            Self::Paused => "Paused",
            Self::Completed => "Completed",
            Self::Interrupted => "Failed",
            Self::Canceled => "Canceled",
        }
    }

    pub fn is_active(self) -> bool {
        matches!(self, Self::InProgress | Self::Paused)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileCategory {
    Image,
    Document,
    Video,
    Audio,
    Archive,
    Executable,
    Code,
    Other,
}

impl FileCategory {
    pub fn from_filename(filename: &str) -> Self {
        let ext = filename
            .rsplit('.')
            .next()
            .unwrap_or("")
            .to_ascii_lowercase();
        match ext.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" | "bmp" | "ico" | "avif" => Self::Image,
            "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "xls" | "xlsx" | "csv" | "ppt"
            | "pptx" | "epub" => Self::Document,
            "mp4" | "mkv" | "webm" | "avi" | "mov" | "flv" | "wmv" | "m4v" => Self::Video,
            "mp3" | "wav" | "flac" | "ogg" | "aac" | "m4a" | "opus" => Self::Audio,
            "zip" | "rar" | "7z" | "tar" | "gz" | "xz" | "bz2" | "iso" => Self::Archive,
            "exe" | "msi" | "bat" | "cmd" | "ps1" | "vbs" | "scr" | "com" | "dll" | "hta" => {
                Self::Executable
            }
            "rs" | "js" | "ts" | "py" | "json" | "html" | "css" | "xml" | "yaml" | "yml"
            | "toml" | "c" | "cpp" | "h" => Self::Code,
            _ => Self::Other,
        }
    }

    pub fn badge_label(self) -> &'static str {
        match self {
            Self::Image => "IMG",
            Self::Document => "DOC",
            Self::Video => "VID",
            Self::Audio => "AUD",
            Self::Archive => "ZIP",
            Self::Executable => "APP",
            Self::Code => "DEV",
            Self::Other => "FILE",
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
    pub avg_speed_bps: u64,
    pub eta_seconds: Option<u64>,
    pub status: DownloadStatus,
    pub interrupt_reason: Option<String>,
    pub can_resume: bool,
    pub started_epoch_s: i64,
    pub completed_epoch_s: Option<i64>,
    pub started_ms: u64,
    pub is_executable_warning: bool,
    pub profile_id: String,
    pub originating_tab_id: Option<u64>,
}

impl DownloadRecord {
    pub fn progress_percent(&self) -> Option<u32> {
        let total = self.total_bytes?;
        if total == 0 {
            return if self.status == DownloadStatus::Completed {
                Some(100)
            } else {
                None
            };
        }
        Some(((self.bytes_received.saturating_mul(100)) / total).min(100) as u32)
    }

    pub fn progress_fraction(&self) -> Option<f32> {
        let total = self.total_bytes?;
        if total == 0 {
            return if self.status == DownloadStatus::Completed {
                Some(1.0)
            } else {
                None
            };
        }
        Some((self.bytes_received as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }

    pub fn file_category(&self) -> FileCategory {
        FileCategory::from_filename(&self.filename)
    }

    pub fn source_host(&self) -> String {
        url::Url::parse(&self.source_url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| {
                if self.source_url.starts_with("data:") {
                    "data".to_string()
                } else if self.source_url.starts_with("blob:") {
                    "blob".to_string()
                } else {
                    "local".to_string()
                }
            })
    }
}

#[derive(Debug, Clone, Default)]
pub struct AggregateDownloadProgress {
    pub active_count: usize,
    pub paused_count: usize,
    pub total_received: u64,
    pub total_expected: Option<u64>,
    pub total_speed_bps: u64,
    pub has_indeterminate: bool,
    pub has_error: bool,
}

impl AggregateDownloadProgress {
    pub fn fraction(&self) -> Option<f32> {
        if self.has_indeterminate {
            return None;
        }
        let total = self.total_expected?;
        if total == 0 {
            return None;
        }
        Some((self.total_received as f64 / total as f64).clamp(0.0, 1.0) as f32)
    }
}

#[derive(Debug, Clone)]
struct SpeedTracker {
    started_at: Instant,
    last_ui_emit: Instant,
    samples: VecDeque<(Instant, u64)>,
    last_bytes: u64,
}

impl SpeedTracker {
    fn new(now: Instant) -> Self {
        let mut samples = VecDeque::with_capacity(16);
        samples.push_back((now, 0));
        Self {
            started_at: now,
            last_ui_emit: now.checked_sub(Duration::from_millis(250)).unwrap_or(now),
            samples,
            last_bytes: 0,
        }
    }

    fn record(&mut self, bytes: u64, now: Instant) -> (u64, u64, bool) {
        self.last_bytes = bytes;
        self.samples.push_back((now, bytes));

        // Keep a ~3 second rolling window for smooth speed without wild spikes.
        while self.samples.len() > 2 {
            if let Some(&(t, _)) = self.samples.front() {
                if now.duration_since(t) > Duration::from_secs(3) {
                    self.samples.pop_front();
                } else {
                    break;
                }
            }
        }

        let rolling_bps = if let (Some(&(t0, b0)), Some(&(t1, b1))) =
            (self.samples.front(), self.samples.back())
        {
            let dt = t1.duration_since(t0).as_secs_f64();
            if dt >= 0.05 && b1 >= b0 {
                ((b1 - b0) as f64 / dt).round() as u64
            } else {
                0
            }
        } else {
            0
        };

        let total_dt = now.duration_since(self.started_at).as_secs_f64();
        let avg_bps = if total_dt >= 0.05 {
            (bytes as f64 / total_dt).round() as u64
        } else {
            0
        };

        let should_emit_ui = now.duration_since(self.last_ui_emit) >= Duration::from_millis(200);
        if should_emit_ui {
            self.last_ui_emit = now;
        }

        (rolling_bps, avg_bps, should_emit_ui)
    }
}

#[derive(Debug, Default)]
pub struct DownloadManager {
    records: Vec<DownloadRecord>,
    trackers: HashMap<u64, SpeedTracker>,
    pub has_unseen_error: bool,
}

impl DownloadManager {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_records(&mut self, records: Vec<DownloadRecord>) {
        self.records = records;
    }

    pub fn records(&self) -> &[DownloadRecord] {
        &self.records
    }

    pub fn get(&self, id: u64) -> Option<&DownloadRecord> {
        self.records.iter().find(|r| r.id == id)
    }

    pub fn start_download(&mut self, rec: DownloadRecord, now: Instant) {
        self.trackers.insert(rec.id, SpeedTracker::new(now));
        // Prevent duplicate records for the same download id.
        if let Some(existing) = self.records.iter_mut().find(|r| r.id == rec.id) {
            *existing = rec;
        } else {
            self.records.insert(0, rec);
        }
    }

    /// Updates bytes received and calculates rolling + average speed.
    /// Returns `true` if the UI should be refreshed (~200ms cadence).
    pub fn update_progress(
        &mut self,
        id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
        eta_seconds_hint: Option<u64>,
        now: Instant,
    ) -> bool {
        let tracker = self
            .trackers
            .entry(id)
            .or_insert_with(|| SpeedTracker::new(now));
        let (rolling_bps, avg_bps, should_emit) = tracker.record(bytes_received, now);

        if let Some(dl) = self.records.iter_mut().find(|r| r.id == id) {
            dl.bytes_received = bytes_received;
            if total_bytes.is_some() {
                dl.total_bytes = total_bytes;
            }
            dl.speed_bps = rolling_bps;
            dl.avg_speed_bps = avg_bps;
            dl.eta_seconds = compute_eta(
                bytes_received,
                dl.total_bytes,
                rolling_bps,
                eta_seconds_hint,
            );
        }
        should_emit
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_state(
        &mut self,
        id: u64,
        status: DownloadStatus,
        bytes_received: Option<u64>,
        total_bytes: Option<u64>,
        can_resume: bool,
        interrupt_reason: Option<String>,
        now: Instant,
        now_epoch_s: i64,
    ) -> Option<DownloadStatus> {
        if status == DownloadStatus::InProgress {
            // Resumed download: reset speed tracker window so resumed speed is accurate.
            self.trackers.insert(id, SpeedTracker::new(now));
        } else if !status.is_active() {
            self.trackers.remove(&id);
        }

        if status == DownloadStatus::Interrupted {
            self.has_unseen_error = true;
        }

        let dl = self.records.iter_mut().find(|r| r.id == id)?;
        let prev_status = dl.status;
        if let Some(b) = bytes_received {
            dl.bytes_received = b;
        }
        if total_bytes.is_some() {
            dl.total_bytes = total_bytes;
        }
        dl.status = status;
        dl.can_resume = can_resume;
        dl.interrupt_reason = interrupt_reason;

        match status {
            DownloadStatus::Completed => {
                dl.completed_epoch_s = Some(now_epoch_s);
                dl.speed_bps = 0;
                dl.eta_seconds = Some(0);
                if dl.total_bytes.is_none() {
                    dl.total_bytes = Some(dl.bytes_received);
                }
            }
            DownloadStatus::Paused => {
                dl.speed_bps = 0;
                dl.eta_seconds = None;
            }
            DownloadStatus::Interrupted | DownloadStatus::Canceled => {
                dl.speed_bps = 0;
                dl.eta_seconds = None;
            }
            DownloadStatus::InProgress => {
                dl.interrupt_reason = None;
            }
        }
        Some(prev_status)
    }

    pub fn remove(&mut self, id: u64) {
        self.records.retain(|r| r.id != id);
        self.trackers.remove(&id);
    }

    pub fn clear_completed(&mut self) -> Vec<u64> {
        let removed_ids: Vec<u64> = self
            .records
            .iter()
            .filter(|r| !r.status.is_active())
            .map(|r| r.id)
            .collect();
        self.records.retain(|r| r.status.is_active());
        removed_ids
    }

    pub fn has_active_downloads(&self) -> bool {
        self.records.iter().any(|r| r.status.is_active())
    }

    pub fn latest_for_popup(&self, limit: usize) -> Vec<&DownloadRecord> {
        self.records.iter().take(limit).collect()
    }

    pub fn aggregate_progress(&self) -> AggregateDownloadProgress {
        let mut agg = AggregateDownloadProgress {
            has_error: self.has_unseen_error,
            ..Default::default()
        };
        let mut known_total: u64 = 0;

        for dl in &self.records {
            match dl.status {
                DownloadStatus::InProgress => {
                    agg.active_count += 1;
                    agg.total_received = agg.total_received.saturating_add(dl.bytes_received);
                    agg.total_speed_bps = agg.total_speed_bps.saturating_add(dl.speed_bps);
                    match dl.total_bytes {
                        Some(t) if t > 0 => known_total = known_total.saturating_add(t),
                        _ => agg.has_indeterminate = true,
                    }
                }
                DownloadStatus::Paused => {
                    agg.paused_count += 1;
                    agg.total_received = agg.total_received.saturating_add(dl.bytes_received);
                    match dl.total_bytes {
                        Some(t) if t > 0 => known_total = known_total.saturating_add(t),
                        _ => agg.has_indeterminate = true,
                    }
                }
                _ => {}
            }
        }
        if !agg.has_indeterminate && known_total > 0 {
            agg.total_expected = Some(known_total);
        }
        agg
    }

    pub fn active_tooltip_text(&self) -> String {
        let agg = self.aggregate_progress();
        if agg.active_count == 0 && agg.paused_count == 0 {
            return "Downloads (Ctrl+J)".to_string();
        }
        let mut lines = Vec::new();
        if agg.active_count > 0 {
            let noun = if agg.active_count == 1 {
                "active download"
            } else {
                "active downloads"
            };
            lines.push(format!("{} {}", agg.active_count, noun));
        } else {
            let noun = if agg.paused_count == 1 {
                "paused download"
            } else {
                "paused downloads"
            };
            lines.push(format!("{} {}", agg.paused_count, noun));
        }

        let size_part = match agg.total_expected {
            Some(tot) if tot > 0 => {
                format!(
                    "{} of {}",
                    format_bytes(agg.total_received),
                    format_bytes(tot)
                )
            }
            _ => format_bytes(agg.total_received),
        };
        if agg.total_speed_bps > 0 {
            lines.push(format!(
                "{size_part} • {}",
                format_speed(agg.total_speed_bps)
            ));
        } else if agg.active_count == 0 {
            lines.push(format!("{size_part} • Paused"));
        } else {
            lines.push(size_part);
        }
        lines.join("\n")
    }
}

fn compute_eta(
    received: u64,
    total: Option<u64>,
    speed_bps: u64,
    hint: Option<u64>,
) -> Option<u64> {
    let total = total?;
    if total == 0 || received >= total {
        return Some(0);
    }
    if let Some(eta) = (total - received).checked_div(speed_bps) {
        return Some(eta);
    }
    hint
}

/// Formats a byte count using consistent decimal units (B, KB, MB, GB, TB).
pub fn format_bytes(bytes: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;
    const TB: f64 = 1_000_000_000_000.0;

    let b = bytes as f64;
    if bytes < 1_000 {
        format!("{bytes} B")
    } else if b < MB {
        format!("{:.2} KB", b / KB)
    } else if b < GB {
        format!("{:.2} MB", b / MB)
    } else if b < TB {
        format!("{:.2} GB", b / GB)
    } else {
        format!("{:.2} TB", b / TB)
    }
}

/// Formats a transfer speed in bytes/sec using decimal units.
pub fn format_speed(bps: u64) -> String {
    const KB: f64 = 1_000.0;
    const MB: f64 = 1_000_000.0;
    const GB: f64 = 1_000_000_000.0;

    let s = bps as f64;
    if bps < 1_000 {
        format!("{bps} B/s")
    } else if s < MB {
        if bps < 10_000 {
            format!("{:.1} KB/s", s / KB)
        } else {
            format!("{:.0} KB/s", s / KB)
        }
    } else if s < GB {
        format!("{:.1} MB/s", s / MB)
    } else {
        format!("{:.2} GB/s", s / GB)
    }
}

pub fn format_eta(eta_seconds: Option<u64>, is_paused: bool, has_speed: bool) -> String {
    if is_paused {
        return "Paused".to_string();
    }
    match eta_seconds {
        None => {
            if has_speed {
                "Calculating...".to_string()
            } else {
                "Waiting for network...".to_string()
            }
        }
        Some(0) => "Almost done...".to_string(),
        Some(s) if s < 60 => {
            if s == 1 {
                "1 second remaining".to_string()
            } else {
                format!("{s} seconds remaining")
            }
        }
        Some(s) if s < 3_600 => {
            let m = s / 60;
            if m == 1 {
                "1 minute remaining".to_string()
            } else {
                format!("{m} minutes remaining")
            }
        }
        Some(s) => {
            let h = s / 3_600;
            let m = (s % 3_600) / 60;
            let h_lbl = if h == 1 {
                "1 hour"
            } else {
                &format!("{h} hours")
            };
            if m == 0 {
                format!("{h_lbl} remaining")
            } else if m == 1 {
                format!("{h_lbl} 1 minute remaining")
            } else {
                format!("{h_lbl} {m} minutes remaining")
            }
        }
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

    #[test]
    fn formats_human_readable_sizes_and_speeds() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(18_664_625), "18.66 MB");
        assert_eq!(format_bytes(26_850_263), "26.85 MB");
        assert_eq!(format_bytes(1_500_000_000), "1.50 GB");
        assert_eq!(format_bytes(5_000_000_000), "5.00 GB");

        assert_eq!(format_speed(850_000), "850 KB/s");
        assert_eq!(format_speed(3_500_000), "3.5 MB/s");
        assert_eq!(format_speed(12_800_000), "12.8 MB/s");

        assert_eq!(format_eta(Some(8), false, true), "8 seconds remaining");
        assert_eq!(format_eta(Some(120), false, true), "2 minutes remaining");
        assert_eq!(
            format_eta(Some(4320), false, true),
            "1 hour 12 minutes remaining"
        );
        assert_eq!(format_eta(None, false, true), "Calculating...");
        assert_eq!(format_eta(None, false, false), "Waiting for network...");
        assert_eq!(format_eta(None, true, false), "Paused");
    }

    #[test]
    fn download_manager_tracks_rolling_speed_and_large_files() {
        let mut mgr = DownloadManager::new();
        let t0 = Instant::now();
        let five_gb = 5_000_000_000u64;
        mgr.start_download(
            DownloadRecord {
                id: 1,
                filename: "big.iso".into(),
                source_url: "https://example.com/big.iso".into(),
                target_path: PathBuf::from("big.iso"),
                bytes_received: 0,
                total_bytes: Some(five_gb),
                speed_bps: 0,
                avg_speed_bps: 0,
                eta_seconds: None,
                status: DownloadStatus::InProgress,
                interrupt_reason: None,
                can_resume: true,
                started_epoch_s: 1000,
                completed_epoch_s: None,
                started_ms: 0,
                is_executable_warning: false,
                profile_id: "default".into(),
                originating_tab_id: Some(1),
            },
            t0,
        );

        let t1 = t0 + Duration::from_millis(500);
        assert!(mgr.update_progress(1, 2_500_000_000, Some(five_gb), None, t1));
        let rec = mgr.get(1).unwrap();
        assert_eq!(rec.progress_percent(), Some(50));
        assert!(rec.speed_bps > 0);
        assert_eq!(rec.eta_seconds, Some(0).or(Some(0)).or(rec.eta_seconds));
    }
}
