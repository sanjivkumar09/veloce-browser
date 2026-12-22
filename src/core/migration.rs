use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::core::navigation::{is_safe_navigation_uri, SearchEngine};
use crate::core::profile::{sanitize_profile_id, ProfileInfo, ProfilePaths, ProfileRegistry};
use crate::core::session::SessionTab;
use crate::core::settings::{BookmarksBarMode, NewTabShortcut};
use crate::core::theme::{ThemeMode, ACCENT_PRESETS};
use crate::storage::sqlite::StorageHandle;

const CHROME_EPOCH_OFFSET_SECS: i64 = 11_644_473_600;
const HISTORY_BATCH_SIZE: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BrowserKind {
    Chrome,
    Edge,
    Brave,
    Chromium,
    Firefox,
    Opera,
}

impl BrowserKind {
    pub const DISCOVERABLE_WINDOWS: [Self; 4] =
        [Self::Chrome, Self::Edge, Self::Brave, Self::Chromium];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave Browser",
            Self::Chromium => "Chromium",
            Self::Firefox => "Mozilla Firefox",
            Self::Opera => "Opera",
        }
    }

    pub fn short_tag(self) -> &'static str {
        match self {
            Self::Chrome => "Chrome",
            Self::Edge => "Edge",
            Self::Brave => "Brave",
            Self::Chromium => "Chromium",
            Self::Firefox => "Firefox",
            Self::Opera => "Opera",
        }
    }

    pub fn process_exe_name(self) -> &'static str {
        match self {
            Self::Chrome => "chrome.exe",
            Self::Edge => "msedge.exe",
            Self::Brave => "brave.exe",
            Self::Chromium => "chrome.exe",
            Self::Firefox => "firefox.exe",
            Self::Opera => "opera.exe",
        }
    }

    pub fn local_user_data_root(self) -> Option<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        let rel = match self {
            Self::Chrome => r"Google\Chrome\User Data",
            Self::Edge => r"Microsoft\Edge\User Data",
            Self::Brave => r"BraveSoftware\Brave-Browser\User Data",
            Self::Chromium => r"Chromium\User Data",
            Self::Firefox | Self::Opera => return None,
        };
        let p = local.join(rel);
        if p.exists() {
            Some(p)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MigrationCategory {
    Bookmarks,
    History,
    Shortcuts,
    Appearance,
    Downloads,
    OpenTabs,
    Passwords,
}

impl MigrationCategory {
    pub const ALL: [Self; 7] = [
        Self::Bookmarks,
        Self::History,
        Self::Shortcuts,
        Self::Appearance,
        Self::Downloads,
        Self::OpenTabs,
        Self::Passwords,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bookmarks => "Bookmarks & Folders",
            Self::History => "Browsing History",
            Self::Shortcuts => "Frequent Sites & Shortcuts",
            Self::Appearance => "Appearance & Profile Style",
            Self::Downloads => "Download History Metadata",
            Self::OpenTabs => "Open / Startup Tab URLs",
            Self::Passwords => "Saved Passwords (Unsupported)",
        }
    }

    pub fn is_supported(self) -> bool {
        !matches!(self, Self::Passwords)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileConflictResolution {
    CreateNew,
    MergeIntoExisting(String),
    Skip,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DiscoveredProfile {
    pub browser: BrowserKind,
    pub dir_name: String,
    pub profile_dir: PathBuf,
    pub display_name: String,
    pub avatar_icon: String,
    pub color_rgb: u32,
    pub bookmark_count: usize,
    pub history_count: usize,
    pub estimated_bytes: u64,
    pub is_locked: bool,
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct DiscoveredBrowser {
    pub browser: BrowserKind,
    pub user_data_root: PathBuf,
    pub profiles: Vec<DiscoveredProfile>,
    pub is_running: bool,
    pub managed_restricted: bool,
}

#[derive(Debug, Clone)]
pub struct ImportedBookmarkNode {
    pub id: usize,
    pub parent_id: Option<usize>,
    pub title: String,
    pub url: Option<String>,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Default)]
pub struct ImportedPreferences {
    pub theme_mode: Option<ThemeMode>,
    pub show_bookmarks_bar: Option<bool>,
    pub startup_urls: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct ImportedDownloadItem {
    pub url: String,
    pub filename: String,
    pub target_path: String,
    pub total_bytes: Option<i64>,
    pub received_bytes: i64,
    pub status: &'static str,
    pub started_at: i64,
}

/// Extensible adapter trait for browser discovery and read-only data extraction.
/// New browsers (Firefox, Opera) implement this trait without changing the migration runner.
#[allow(dead_code)]
pub trait BrowserSourceAdapter {
    fn kind(&self) -> BrowserKind;
    fn discover_profiles(&self, user_data_root: &Path) -> Vec<DiscoveredProfile>;
}

pub struct ChromiumAdapter {
    pub kind: BrowserKind,
}

impl BrowserSourceAdapter for ChromiumAdapter {
    fn kind(&self) -> BrowserKind {
        self.kind
    }

    fn discover_profiles(&self, user_data_root: &Path) -> Vec<DiscoveredProfile> {
        discover_chromium_profiles(self.kind, user_data_root)
    }
}

/// Discovers all supported browsers and regular profiles under the current Windows user's
/// `%LOCALAPPDATA%` directory. Never accesses other Windows user accounts.
pub fn discover_all_browsers() -> Vec<DiscoveredBrowser> {
    let mut roots = Vec::new();
    for kind in BrowserKind::DISCOVERABLE_WINDOWS {
        if let Some(root) = kind.local_user_data_root() {
            roots.push((kind, root));
        }
    }
    discover_in_roots(&roots)
}

/// Discovers browsers and profiles from explicit `(BrowserKind, PathBuf)` roots.
/// Used by both production discovery and isolated test fixtures.
pub fn discover_in_roots(roots: &[(BrowserKind, PathBuf)]) -> Vec<DiscoveredBrowser> {
    let mut out = Vec::new();
    for (kind, root) in roots {
        if !root.exists() {
            continue;
        }
        let profiles = match kind {
            BrowserKind::Chrome
            | BrowserKind::Edge
            | BrowserKind::Brave
            | BrowserKind::Chromium => ChromiumAdapter { kind: *kind }.discover_profiles(root),
            BrowserKind::Firefox | BrowserKind::Opera => Vec::new(),
        };
        if !profiles.is_empty() {
            out.push(DiscoveredBrowser {
                browser: *kind,
                user_data_root: root.clone(),
                profiles,
                is_running: is_process_running(kind.process_exe_name()),
                managed_restricted: check_managed_restriction(*kind),
            });
        }
    }
    out
}

fn is_excluded_profile_dir(name: &str) -> bool {
    let low = name.to_ascii_lowercase();
    low == "guest profile"
        || low == "system profile"
        || low.contains("ephemeral")
        || low.contains("private")
        || low.contains("temp")
        || low == "snapshots"
}

fn discover_chromium_profiles(browser: BrowserKind, root: &Path) -> Vec<DiscoveredProfile> {
    let mut info_cache: HashMap<String, (String, Option<u32>)> = HashMap::new();
    if let Ok(raw) = std::fs::read_to_string(root.join("Local State")) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            if let Some(cache) = val
                .get("profile")
                .and_then(|p| p.get("info_cache"))
                .and_then(|c| c.as_object())
            {
                for (dir_name, meta) in cache {
                    if meta
                        .get("is_ephemeral")
                        .and_then(|v| v.as_bool())
                        .unwrap_or(false)
                    {
                        continue;
                    }
                    let name = meta
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(dir_name)
                        .to_string();
                    let color = meta
                        .get("profile_highlight_color")
                        .and_then(|v| v.as_i64())
                        .map(|c| (c as u32) & 0x00FF_FFFF);
                    info_cache.insert(dir_name.clone(), (name, color));
                }
            }
        }
    }

    let mut dirs = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for entry in rd.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if is_excluded_profile_dir(name) {
                continue;
            }
            let is_profile_dir = name == "Default" || name.starts_with("Profile ");
            if !is_profile_dir {
                continue;
            }
            if path.join("Bookmarks").exists()
                || path.join("History").exists()
                || path.join("Preferences").exists()
            {
                dirs.push((name.to_string(), path));
            }
        }
    }
    dirs.sort_by(|a, b| a.0.cmp(&b.0));

    let icons = ["◉", "✦", "◈", "▲", "◆", "●", "★", "❖"];
    let mut profiles = Vec::new();
    for (idx, (dir_name, profile_dir)) in dirs.into_iter().enumerate() {
        let cached = info_cache.get(&dir_name).cloned();
        let cached_color = cached.as_ref().and_then(|(_, c)| *c);
        let display_name = if let Some((cached_name, _)) = cached {
            if cached_name == "Default" || cached_name.trim().is_empty() {
                read_pref_profile_name(&profile_dir).unwrap_or_else(|| "Personal".to_string())
            } else {
                cached_name
            }
        } else {
            read_pref_profile_name(&profile_dir).unwrap_or_else(|| {
                if dir_name == "Default" {
                    "Personal".to_string()
                } else {
                    dir_name.clone()
                }
            })
        };
        let color_rgb = cached_color
            .filter(|&c| c != 0)
            .unwrap_or_else(|| ACCENT_PRESETS[idx % ACCENT_PRESETS.len()].rgb);
        let avatar_icon = icons[idx % icons.len()].to_string();

        let bookmark_count = std::fs::read_to_string(profile_dir.join("Bookmarks"))
            .ok()
            .map(|raw| parse_chromium_bookmarks_tree(&raw).1.len())
            .unwrap_or(0);

        let (history_count, is_locked) = count_history_rows(&profile_dir.join("History"));

        let mut estimated_bytes = 0u64;
        for f in [
            "Bookmarks",
            "History",
            "Preferences",
            "Top Sites",
            "Favicons",
        ] {
            if let Ok(m) = std::fs::metadata(profile_dir.join(f)) {
                estimated_bytes = estimated_bytes.saturating_add(m.len());
            }
        }

        profiles.push(DiscoveredProfile {
            browser,
            dir_name,
            profile_dir,
            display_name,
            avatar_icon,
            color_rgb,
            bookmark_count,
            history_count,
            estimated_bytes,
            is_locked,
        });
    }
    profiles
}

fn read_pref_profile_name(profile_dir: &Path) -> Option<String> {
    let raw = std::fs::read_to_string(profile_dir.join("Preferences")).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    let name = val.get("profile")?.get("name")?.as_str()?.trim();
    if name.is_empty() {
        None
    } else {
        Some(name.to_string())
    }
}

struct TempSnapshotFile {
    path: PathBuf,
}

impl TempSnapshotFile {
    fn copy_from(src: &Path, tag: &str) -> Result<Self, String> {
        if !src.exists() {
            return Err("Source file does not exist".to_string());
        }
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!(
            "veloce_mig_{}_{}_{}.db",
            std::process::id(),
            tag,
            stamp
        ));
        std::fs::copy(src, &tmp).map_err(|e| {
            format!(
                "Database is locked or unreadable ({e}). Close {} and retry.",
                tag
            )
        })?;
        Ok(Self { path: tmp })
    }
}

impl Drop for TempSnapshotFile {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

fn count_history_rows(history_db: &Path) -> (usize, bool) {
    if !history_db.exists() {
        return (0, false);
    }
    let Ok(snap) = TempSnapshotFile::copy_from(history_db, "hist_count") else {
        return (0, true);
    };
    let Ok(conn) = Connection::open_with_flags(&snap.path, OpenFlags::SQLITE_OPEN_READ_ONLY) else {
        return (0, true);
    };
    let cnt: i64 = conn
        .query_row("SELECT COUNT(*) FROM urls", [], |r| r.get(0))
        .unwrap_or(0);
    (cnt.max(0) as usize, false)
}

/// Parses Chromium `Bookmarks` JSON into a flat ordered list of folders and URLs
/// preserving `parent_id`, `sort_order`, and `Bookmark Bar` / `Other Bookmarks` hierarchy.
pub fn parse_chromium_bookmarks_tree(
    raw: &str,
) -> (Vec<ImportedBookmarkNode>, Vec<ImportedBookmarkNode>, usize) {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return (Vec::new(), Vec::new(), 0);
    };
    let mut folders = Vec::new();
    let mut items = Vec::new();
    let mut skipped = 0usize;
    let mut next_id = 1usize;

    if let Some(roots) = val.get("roots").and_then(|r| r.as_object()) {
        for (root_key, node) in roots {
            let root_title = match root_key.as_str() {
                "bookmark_bar" => "Bookmarks Bar",
                "other" => "Other Bookmarks",
                "synced" => "Mobile Bookmarks",
                _ => continue,
            };
            let has_children = node
                .get("children")
                .and_then(|c| c.as_array())
                .map(|a| !a.is_empty())
                .unwrap_or(false);
            if !has_children {
                continue;
            }
            let root_folder_id = next_id;
            next_id += 1;
            folders.push(ImportedBookmarkNode {
                id: root_folder_id,
                parent_id: None,
                title: root_title.to_string(),
                url: None,
                sort_order: folders.len() as i64,
            });
            if let Some(children) = node.get("children").and_then(|c| c.as_array()) {
                for (idx, child) in children.iter().enumerate() {
                    collect_bookmark_tree(
                        child,
                        Some(root_folder_id),
                        idx as i64,
                        &mut next_id,
                        &mut folders,
                        &mut items,
                        &mut skipped,
                    );
                }
            }
        }
    }
    (folders, items, skipped)
}

fn collect_bookmark_tree(
    node: &Value,
    parent_id: Option<usize>,
    sort_order: i64,
    next_id: &mut usize,
    folders: &mut Vec<ImportedBookmarkNode>,
    items: &mut Vec<ImportedBookmarkNode>,
    skipped: &mut usize,
) {
    let kind = node.get("type").and_then(|v| v.as_str()).unwrap_or("");
    if kind == "url" {
        if let Some(url) = node.get("url").and_then(|v| v.as_str()) {
            if is_safe_navigation_uri(url) {
                let id = *next_id;
                *next_id += 1;
                let title = node
                    .get("name")
                    .and_then(|v| v.as_str())
                    .unwrap_or(url)
                    .to_string();
                items.push(ImportedBookmarkNode {
                    id,
                    parent_id,
                    title,
                    url: Some(url.to_string()),
                    sort_order,
                });
            } else {
                *skipped += 1;
            }
        }
        return;
    }
    if kind == "folder" || node.get("children").is_some() {
        let folder_id = *next_id;
        *next_id += 1;
        let title = node
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("Folder")
            .to_string();
        folders.push(ImportedBookmarkNode {
            id: folder_id,
            parent_id,
            title,
            url: None,
            sort_order,
        });
        if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
            for (idx, child) in children.iter().enumerate() {
                collect_bookmark_tree(
                    child,
                    Some(folder_id),
                    idx as i64,
                    next_id,
                    folders,
                    items,
                    skipped,
                );
            }
        }
    }
}

pub fn read_chromium_history_batched<F>(
    history_db: &Path,
    cancel: &AtomicBool,
    mut on_batch: F,
) -> Result<(usize, usize), String>
where
    F: FnMut(Vec<(String, String, i64)>) -> Result<(), String>,
{
    if !history_db.exists() {
        return Ok((0, 0));
    }
    let snap = TempSnapshotFile::copy_from(history_db, "history")?;
    let conn = Connection::open_with_flags(&snap.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Corrupted or unreadable History database: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT url, title, last_visit_time FROM urls ORDER BY last_visit_time DESC LIMIT ?1 OFFSET ?2")
        .map_err(|e| format!("History query failed: {e}"))?;

    let mut offset = 0usize;
    let mut total_read = 0usize;
    let mut skipped = 0usize;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("Migration cancelled".to_string());
        }
        let rows = stmt
            .query_map(params![HISTORY_BATCH_SIZE as i64, offset as i64], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1).unwrap_or_default(),
                    r.get::<_, i64>(2).unwrap_or(0),
                ))
            })
            .map_err(|e| format!("History read error: {e}"))?;

        let mut batch = Vec::new();
        let mut raw_count = 0usize;
        for row in rows.flatten() {
            raw_count += 1;
            if is_safe_navigation_uri(&row.0) {
                let unix_s = (row.2 / 1_000_000)
                    .saturating_sub(CHROME_EPOCH_OFFSET_SECS)
                    .max(0);
                batch.push((row.0, row.1, unix_s));
            } else {
                skipped += 1;
            }
        }
        if raw_count == 0 {
            break;
        }
        total_read += batch.len();
        if !batch.is_empty() {
            on_batch(batch)?;
        }
        if raw_count < HISTORY_BATCH_SIZE {
            break;
        }
        offset += HISTORY_BATCH_SIZE;
    }
    Ok((total_read, skipped))
}

pub fn read_chromium_downloads_snapshot(
    history_db: &Path,
) -> Result<(Vec<ImportedDownloadItem>, usize), String> {
    if !history_db.exists() {
        return Ok((Vec::new(), 0));
    }
    let snap = TempSnapshotFile::copy_from(history_db, "downloads")?;
    let conn = Connection::open_with_flags(&snap.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("Downloads read failed: {e}"))?;

    let mut stmt = match conn.prepare(
        "SELECT d.id, d.target_path, d.start_time, d.received_bytes, d.total_bytes, d.state,
                COALESCE((SELECT u.url FROM downloads_url_chains u WHERE u.id = d.id ORDER BY u.chain_index DESC LIMIT 1), '')
         FROM downloads d ORDER BY d.start_time DESC LIMIT 500",
    ) {
        Ok(s) => s,
        Err(_) => return Ok((Vec::new(), 0)),
    };

    let mut out = Vec::new();
    let mut skipped = 0usize;
    let rows = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, i64>(2).unwrap_or(0),
                r.get::<_, i64>(3).unwrap_or(0),
                r.get::<_, i64>(4).unwrap_or(0),
                r.get::<_, i64>(5).unwrap_or(1),
                r.get::<_, String>(6).unwrap_or_default(),
            ))
        })
        .map_err(|e| format!("Downloads map failed: {e}"))?;

    for (target_path, start_time, received, total, state, url) in rows.flatten() {
        if !is_safe_navigation_uri(&url) {
            skipped += 1;
            continue;
        }
        let filename = Path::new(&target_path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("download")
            .to_string();
        let started_at = (start_time / 1_000_000)
            .saturating_sub(CHROME_EPOCH_OFFSET_SECS)
            .max(0);
        let status = match state {
            1 => "Completed",
            2 => "Cancelled",
            3 => "Failed",
            _ => "Completed",
        };
        out.push(ImportedDownloadItem {
            url,
            filename,
            target_path,
            total_bytes: if total > 0 { Some(total) } else { None },
            received_bytes: received.max(0),
            status,
            started_at,
        });
    }
    Ok((out, skipped))
}

pub fn read_chromium_shortcuts_snapshot(profile_dir: &Path) -> Vec<NewTabShortcut> {
    let mut out = Vec::new();
    let top_sites = profile_dir.join("Top Sites");
    if top_sites.exists() {
        if let Ok(snap) = TempSnapshotFile::copy_from(&top_sites, "top_sites") {
            if let Ok(conn) =
                Connection::open_with_flags(&snap.path, OpenFlags::SQLITE_OPEN_READ_ONLY)
            {
                if let Ok(mut stmt) =
                    conn.prepare("SELECT url, title FROM top_sites ORDER BY url_rank ASC LIMIT 8")
                {
                    if let Ok(rows) = stmt.query_map([], |r| {
                        Ok((
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(1).unwrap_or_default(),
                        ))
                    }) {
                        for (url, title) in rows.flatten() {
                            if is_safe_navigation_uri(&url) {
                                let next_id = out.len() as u64 + 1;
                                out.push(NewTabShortcut {
                                    id: next_id,
                                    title: if title.trim().is_empty() {
                                        url.clone()
                                    } else {
                                        title
                                    },
                                    url,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

pub fn read_chromium_preferences(profile_dir: &Path) -> ImportedPreferences {
    let mut prefs = ImportedPreferences::default();
    let Ok(raw) = std::fs::read_to_string(profile_dir.join("Preferences")) else {
        return prefs;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return prefs;
    };
    if let Some(show_bar) = val
        .get("bookmark_bar")
        .and_then(|b| b.get("show_on_all_tabs"))
        .and_then(|v| v.as_bool())
    {
        prefs.show_bookmarks_bar = Some(show_bar);
    }
    if let Some(dark) = val
        .get("browser")
        .and_then(|b| b.get("theme"))
        .and_then(|t| t.get("color_scheme2"))
        .and_then(|v| v.as_i64())
    {
        prefs.theme_mode = match dark {
            1 => Some(ThemeMode::Light),
            2 => Some(ThemeMode::Dark),
            _ => Some(ThemeMode::System),
        };
    }
    if let Some(urls) = val
        .get("session")
        .and_then(|s| s.get("startup_urls"))
        .and_then(|u| u.as_array())
    {
        for u in urls {
            if let Some(s) = u.as_str() {
                if is_safe_navigation_uri(s) {
                    prefs.startup_urls.push(s.to_string());
                }
            }
        }
    }
    prefs
}

#[derive(Debug, Clone)]
pub struct MigrationProfilePlan {
    pub source: DiscoveredProfile,
    pub conflict: ProfileConflictResolution,
}

#[derive(Debug, Clone)]
pub struct MigrationRequest {
    pub plans: Vec<MigrationProfilePlan>,
    pub categories: HashSet<MigrationCategory>,
    pub profiles_root: PathBuf,
    pub preserve_google_search: bool,
}

#[derive(Debug, Clone, Default)]
pub struct MigrationProgress {
    pub current_browser: String,
    pub current_profile: String,
    pub current_category: String,
    pub records_imported: usize,
    pub percent: Option<f32>,
    pub eta_seconds: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct ImportedProfileSummary {
    pub profile_id: String,
    pub display_name: String,
    pub source_browser: BrowserKind,
    pub bookmarks: usize,
    pub history: usize,
    pub shortcuts: usize,
    pub downloads: usize,
    pub open_tabs: usize,
}

#[derive(Debug, Clone, Default)]
pub struct MigrationReport {
    pub profiles_imported: usize,
    pub bookmarks_imported: usize,
    pub history_imported: usize,
    pub shortcuts_imported: usize,
    pub downloads_imported: usize,
    pub open_tabs_imported: usize,
    pub duplicates_skipped: usize,
    pub failed_records: usize,
    pub unsupported_categories: Vec<String>,
    pub errors: Vec<String>,
    pub cancelled: bool,
    pub imported_profiles: Vec<ImportedProfileSummary>,
}

pub fn check_disk_space_ok(dir: &Path, required_bytes: u64) -> bool {
    let _ = std::fs::create_dir_all(dir);
    let mut wide: Vec<u16> = dir
        .to_string_lossy()
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    if wide.is_empty() {
        wide.push(0);
    }
    let mut free_avail = 0u64;
    let ok = unsafe {
        windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
            windows::core::PCWSTR(wide.as_ptr()),
            Some(&mut free_avail),
            None,
            None,
        )
        .is_ok()
    };
    if !ok {
        return true;
    }
    free_avail >= required_bytes.saturating_add(16 * 1024 * 1024)
}

pub fn run_migration<F>(
    req: &MigrationRequest,
    cancel: &AtomicBool,
    mut on_progress: F,
) -> MigrationReport
where
    F: FnMut(MigrationProgress),
{
    let mut report = MigrationReport::default();
    if req.categories.contains(&MigrationCategory::Passwords) {
        report.unsupported_categories.push(
            "Saved Passwords (Direct decryption disabled for security; use Sign In Again)".into(),
        );
    }

    let total_est_bytes: u64 = req
        .plans
        .iter()
        .filter(|p| p.conflict != ProfileConflictResolution::Skip)
        .map(|p| p.source.estimated_bytes)
        .sum();
    if !check_disk_space_ok(&req.profiles_root, total_est_bytes.saturating_mul(2)) {
        report
            .errors
            .push("Insufficient disk space in destination profile directory.".into());
        return report;
    }

    let active_plans: Vec<&MigrationProfilePlan> = req
        .plans
        .iter()
        .filter(|p| p.conflict != ProfileConflictResolution::Skip)
        .collect();
    let total_profiles = active_plans.len().max(1);
    let started = Instant::now();
    let mut registry = ProfileRegistry::load_or_default(&req.profiles_root);

    for (p_idx, plan) in active_plans.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            report.cancelled = true;
            break;
        }
        let src = &plan.source;
        let base_pct = (p_idx as f32 / total_profiles as f32) * 100.0;
        let mut emit = |cat: &str, step_frac: f32, recs: usize| {
            let pct = (base_pct + (step_frac / total_profiles as f32) * 100.0).min(99.0);
            let elapsed = started.elapsed().as_secs_f32();
            let eta = if pct > 5.0 {
                Some(((elapsed * (100.0 - pct)) / pct) as u64)
            } else {
                None
            };
            on_progress(MigrationProgress {
                current_browser: src.browser.label().to_string(),
                current_profile: src.display_name.clone(),
                current_category: cat.to_string(),
                records_imported: recs,
                percent: Some(pct),
                eta_seconds: eta,
            });
        };

        let (dest_id, dest_name, is_new_dir) = resolve_destination_profile(plan, &mut registry);
        let dest_paths = ProfilePaths::for_name(&dest_id, req.profiles_root.clone());
        if let Err(e) = dest_paths.ensure_dirs() {
            report
                .errors
                .push(format!("{}: failed to create profile dir: {e}", dest_name));
            continue;
        }

        let mut conn = match StorageHandle::open_for_migration(&dest_paths.database_path) {
            Ok(c) => c,
            Err(e) => {
                report
                    .errors
                    .push(format!("{}: failed to open SQLite: {e}", dest_name));
                if is_new_dir {
                    let _ = std::fs::remove_dir_all(&dest_paths.root_dir);
                }
                continue;
            }
        };

        let mut dest_settings = StorageHandle::load_settings_from_conn(&conn);
        let mut dest_session = StorageHandle::load_session_from_conn(&conn);
        let mut prof_summary = ImportedProfileSummary {
            profile_id: dest_id.clone(),
            display_name: dest_name.clone(),
            source_browser: src.browser,
            bookmarks: 0,
            history: 0,
            shortcuts: 0,
            downloads: 0,
            open_tabs: 0,
        };

        let tx_result: Result<(), String> = (|| {
            let tx = conn
                .transaction()
                .map_err(|e| format!("Transaction begin failed: {e}"))?;

            // 1. Bookmarks & Nested Folders
            if req.categories.contains(&MigrationCategory::Bookmarks) {
                emit("Bookmarks & Folders", 0.15, report.bookmarks_imported);
                if let Ok(raw) = std::fs::read_to_string(src.profile_dir.join("Bookmarks")) {
                    let (folders, items, skipped) = parse_chromium_bookmarks_tree(&raw);
                    report.failed_records += skipped;
                    let mut folder_id_map: HashMap<usize, i64> = HashMap::new();
                    for f in folders {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("Migration cancelled".into());
                        }
                        let db_parent =
                            f.parent_id.and_then(|pid| folder_id_map.get(&pid).copied());
                        let existing: Option<i64> = tx
                            .query_row(
                                "SELECT id FROM bookmark_folders WHERE parent_id IS ?1 AND name = ?2 LIMIT 1",
                                params![db_parent, f.title],
                                |r| r.get(0),
                            )
                            .ok();
                        let db_id = if let Some(eid) = existing {
                            eid
                        } else {
                            tx.execute(
                                "INSERT INTO bookmark_folders (parent_id, name, sort_order) VALUES (?1, ?2, ?3)",
                                params![db_parent, f.title, f.sort_order],
                            )
                            .map_err(|e| format!("Bookmark folder insert failed: {e}"))?;
                            tx.last_insert_rowid()
                        };
                        folder_id_map.insert(f.id, db_id);
                    }
                    let now_ep = now_epoch_secs();
                    for item in items {
                        if cancel.load(Ordering::Relaxed) {
                            return Err("Migration cancelled".into());
                        }
                        let Some(ref url) = item.url else { continue };
                        let db_folder = item
                            .parent_id
                            .and_then(|pid| folder_id_map.get(&pid).copied());
                        let changed = tx
                            .execute(
                                "INSERT OR IGNORE INTO bookmarks (folder_id, url, title, created_at) VALUES (?1, ?2, ?3, ?4)",
                                params![db_folder, url, item.title, now_ep],
                            )
                            .map_err(|e| format!("Bookmark insert failed: {e}"))?;
                        if changed > 0 {
                            prof_summary.bookmarks += 1;
                            report.bookmarks_imported += 1;
                        } else {
                            report.duplicates_skipped += 1;
                        }
                    }
                }
            }

            // 2. Browsing History (batched)
            if req.categories.contains(&MigrationCategory::History) {
                emit("Browsing History", 0.45, report.history_imported);
                let hist_db = src.profile_dir.join("History");
                match read_chromium_history_batched(&hist_db, cancel, |batch| {
                    let mut check_stmt = tx
                        .prepare_cached(
                            "SELECT 1 FROM history WHERE url = ?1 AND visited_at = ?2 LIMIT 1",
                        )
                        .map_err(|e| format!("History check prepare failed: {e}"))?;
                    let mut ins_stmt = tx
                        .prepare_cached(
                            "INSERT INTO history (url, title, visited_at) VALUES (?1, ?2, ?3)",
                        )
                        .map_err(|e| format!("History insert prepare failed: {e}"))?;
                    for (url, title, ts) in batch {
                        let exists = check_stmt.exists(params![url, ts]).unwrap_or(false);
                        if exists {
                            report.duplicates_skipped += 1;
                        } else {
                            ins_stmt
                                .execute(params![url, title, ts])
                                .map_err(|e| format!("History insert failed: {e}"))?;
                            prof_summary.history += 1;
                            report.history_imported += 1;
                        }
                    }
                    emit("Browsing History", 0.60, report.history_imported);
                    Ok(())
                }) {
                    Ok((_, h_skip)) => report.failed_records += h_skip,
                    Err(e) if cancel.load(Ordering::Relaxed) => return Err(e),
                    Err(e) => report.errors.push(format!("{}: {e}", src.display_name)),
                }
            }

            // 3. Frequent Sites & Shortcuts
            if req.categories.contains(&MigrationCategory::Shortcuts) {
                emit("Shortcuts", 0.72, report.shortcuts_imported);
                let shortcuts = read_chromium_shortcuts_snapshot(&src.profile_dir);
                for sc in shortcuts {
                    if dest_settings
                        .new_tab
                        .shortcuts
                        .iter()
                        .any(|x| x.url == sc.url)
                    {
                        report.duplicates_skipped += 1;
                    } else if dest_settings.new_tab.shortcuts.len() < 12 {
                        dest_settings.new_tab.shortcuts.push(sc);
                        prof_summary.shortcuts += 1;
                        report.shortcuts_imported += 1;
                    }
                }
            }

            // 4. Downloads Metadata
            if req.categories.contains(&MigrationCategory::Downloads) {
                emit("Download History", 0.82, report.downloads_imported);
                if let Ok((dls, dl_skip)) =
                    read_chromium_downloads_snapshot(&src.profile_dir.join("History"))
                {
                    report.failed_records += dl_skip;
                    let mut next_dl_id: i64 = tx
                        .query_row("SELECT COALESCE(MAX(id), 0) FROM downloads", [], |r| {
                            r.get(0)
                        })
                        .unwrap_or(0)
                        + 1;
                    for dl in dls {
                        let exists: bool = tx
                            .query_row(
                                "SELECT 1 FROM downloads WHERE url = ?1 AND started_at = ?2 AND filename = ?3 LIMIT 1",
                                params![dl.url, dl.started_at, dl.filename],
                                |_| Ok(true),
                            )
                            .unwrap_or(false);
                        if exists {
                            report.duplicates_skipped += 1;
                            continue;
                        }
                        tx.execute(
                            "INSERT INTO downloads (id, url, filename, target_path, total_bytes, received_bytes, status, started_at, profile_id)
                             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                            params![
                                next_dl_id,
                                dl.url,
                                dl.filename,
                                dl.target_path,
                                dl.total_bytes,
                                dl.received_bytes,
                                dl.status,
                                dl.started_at,
                                dest_id
                            ],
                        )
                        .map_err(|e| format!("Download insert failed: {e}"))?;
                        next_dl_id += 1;
                        prof_summary.downloads += 1;
                        report.downloads_imported += 1;
                    }
                }
            }

            // 5. Compatible Appearance & Open Tab URLs
            let prefs = read_chromium_preferences(&src.profile_dir);
            if req.categories.contains(&MigrationCategory::Appearance) {
                emit("Appearance & Settings", 0.90, report.bookmarks_imported);
                if let Some(mode) = prefs.theme_mode {
                    dest_settings.theme_mode = mode;
                }
                if let Some(show_bar) = prefs.show_bookmarks_bar {
                    dest_settings.show_bookmarks_bar = show_bar;
                    dest_settings.bookmarks_bar_mode = if show_bar {
                        BookmarksBarMode::Always
                    } else {
                        BookmarksBarMode::NewTabOnly
                    };
                }
            }
            if req.categories.contains(&MigrationCategory::OpenTabs) {
                for url in prefs.startup_urls {
                    if dest_session.tabs.iter().any(|t| t.url == url) {
                        report.duplicates_skipped += 1;
                    } else {
                        dest_session.tabs.push(SessionTab {
                            title: url.clone(),
                            url,
                            pinned: false,
                            workspace_id: crate::core::workspace::WorkspaceId(1),
                            group_id: None,
                        });
                        prof_summary.open_tabs += 1;
                        report.open_tabs_imported += 1;
                    }
                }
                StorageHandle::save_json_in_conn(&tx, "session", &dest_session)
                    .map_err(|e| format!("Session save failed: {e}"))?;
            }

            if req.preserve_google_search {
                dest_settings.search_engine = SearchEngine::Google;
            }
            dest_settings.onboarding_completed = true;
            StorageHandle::save_json_in_conn(&tx, "settings", &dest_settings)
                .map_err(|e| format!("Settings save failed: {e}"))?;

            tx.commit()
                .map_err(|e| format!("Transaction commit failed: {e}"))?;
            Ok(())
        })();

        match tx_result {
            Ok(()) => {
                if is_new_dir && !registry.profiles.iter().any(|p| p.id == dest_id) {
                    registry.profiles.push(ProfileInfo {
                        id: dest_id.clone(),
                        name: dest_name.clone(),
                        icon: src.avatar_icon.clone(),
                        color_rgb: src.color_rgb,
                        source_key: Some(format!("{}:{}", src.browser.short_tag(), src.dir_name)),
                    });
                }
                registry.save(&req.profiles_root);
                report.profiles_imported += 1;
                report.imported_profiles.push(prof_summary);
            }
            Err(e) => {
                if cancel.load(Ordering::Relaxed) {
                    report.cancelled = true;
                } else {
                    report.errors.push(format!("{}: {e}", src.display_name));
                }
                drop(conn);
                if is_new_dir {
                    let _ = std::fs::remove_dir_all(&dest_paths.root_dir);
                }
                if report.cancelled {
                    break;
                }
            }
        }
    }

    on_progress(MigrationProgress {
        current_browser: String::new(),
        current_profile: String::new(),
        current_category: if report.cancelled {
            "Cancelled".into()
        } else {
            "Completed".into()
        },
        records_imported: report.bookmarks_imported + report.history_imported,
        percent: Some(100.0),
        eta_seconds: Some(0),
    });

    report
}

fn resolve_destination_profile(
    plan: &MigrationProfilePlan,
    registry: &mut ProfileRegistry,
) -> (String, String, bool) {
    match &plan.conflict {
        ProfileConflictResolution::MergeIntoExisting(existing_id) => {
            let name = registry
                .profiles
                .iter()
                .find(|p| p.id == *existing_id)
                .map(|p| p.name.clone())
                .unwrap_or_else(|| existing_id.clone());
            (existing_id.clone(), name, false)
        }
        ProfileConflictResolution::CreateNew | ProfileConflictResolution::Skip => {
            let base_name = plan.source.display_name.trim();
            let base_name = if base_name.is_empty() {
                "Imported"
            } else {
                base_name
            };
            let mut candidate_name = base_name.to_string();
            let mut candidate_id = sanitize_profile_id(&candidate_name);
            if registry.profiles.iter().any(|p| p.id == candidate_id) {
                candidate_name = format!("{} ({})", base_name, plan.source.browser.short_tag());
                candidate_id = sanitize_profile_id(&candidate_name);
                let mut n = 2usize;
                while registry.profiles.iter().any(|p| p.id == candidate_id) {
                    candidate_name =
                        format!("{} ({} {})", base_name, plan.source.browser.short_tag(), n);
                    candidate_id = sanitize_profile_id(&candidate_name);
                    n += 1;
                }
            }
            (candidate_id, candidate_name, true)
        }
    }
}

fn now_epoch_secs() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn is_process_running(exe_name: &str) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::{
        CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W,
        TH32CS_SNAPPROCESS,
    };
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else {
            return false;
        };
        let mut entry = PROCESSENTRY32W {
            dwSize: std::mem::size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = false;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|&c| c == 0)
                    .unwrap_or(entry.szExeFile.len());
                let name = String::from_utf16_lossy(&entry.szExeFile[..len]);
                if name.eq_ignore_ascii_case(exe_name) {
                    found = true;
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn check_managed_restriction(browser: BrowserKind) -> bool {
    use windows::Win32::System::Registry::{
        RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE,
        KEY_READ,
    };
    let subkey = match browser {
        BrowserKind::Chrome => windows::core::w!(r"SOFTWARE\Policies\Google\Chrome"),
        BrowserKind::Edge => windows::core::w!(r"SOFTWARE\Policies\Microsoft\Edge"),
        BrowserKind::Brave => windows::core::w!(r"SOFTWARE\Policies\BraveSoftware\Brave"),
        BrowserKind::Chromium => windows::core::w!(r"SOFTWARE\Policies\Chromium"),
        _ => return false,
    };
    unsafe {
        for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut hkey).is_ok() {
                let mut val: u32 = 1;
                let mut sz = std::mem::size_of::<u32>() as u32;
                let ok = RegQueryValueExW(
                    hkey,
                    windows::core::w!("ImportBookmarks"),
                    None,
                    None,
                    Some((&mut val as *mut u32).cast()),
                    Some(&mut sz),
                )
                .is_ok();
                let _ = RegCloseKey(hkey);
                if ok && val == 0 {
                    return true;
                }
            }
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::OpenOptions;
    #[cfg(windows)]
    use std::os::windows::fs::OpenOptionsExt;

    struct TestFixtureDir(PathBuf);
    impl TestFixtureDir {
        fn new(name: &str) -> Self {
            let stamp = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0);
            let p = std::env::temp_dir().join(format!(
                "veloce_mig_test_{name}_{}_{}",
                std::process::id(),
                stamp
            ));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for TestFixtureDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn create_chromium_profile_fixture(
        root: &Path,
        dir_name: &str,
        display_name: &str,
        bookmarks_json: &str,
        history_count: usize,
        url_prefix: &str,
    ) -> PathBuf {
        let pdir = root.join(dir_name);
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(pdir.join("Bookmarks"), bookmarks_json).unwrap();
        std::fs::write(
            pdir.join("Preferences"),
            format!(
                r#"{{"profile":{{"name":"{display_name}"}},"bookmark_bar":{{"show_on_all_tabs":true}},"session":{{"startup_urls":["https://example.com/{dir_name}"]}}}}"#
            ),
        )
        .unwrap();

        // Create History SQLite DB
        let hconn = Connection::open(pdir.join("History")).unwrap();
        hconn
            .execute_batch(
                "CREATE TABLE urls (id INTEGER PRIMARY KEY, url TEXT, title TEXT, visit_count INTEGER, typed_count INTEGER, last_visit_time INTEGER, hidden INTEGER);
                 CREATE TABLE downloads (id INTEGER PRIMARY KEY, target_path TEXT, start_time INTEGER, received_bytes INTEGER, total_bytes INTEGER, state INTEGER);
                 CREATE TABLE downloads_url_chains (id INTEGER, chain_index INTEGER, url TEXT);",
            )
            .unwrap();
        let tx = hconn.unchecked_transaction().unwrap();
        for i in 0..history_count {
            let chrome_ts = (1_700_000_000i64 + i as i64 + CHROME_EPOCH_OFFSET_SECS) * 1_000_000;
            tx.execute(
                "INSERT INTO urls (id, url, title, visit_count, typed_count, last_visit_time, hidden) VALUES (?1, ?2, ?3, 1, 0, ?4, 0)",
                params![
                    i as i64 + 1,
                    format!("{url_prefix}/page/{i}"),
                    format!("Page {i}"),
                    chrome_ts
                ],
            )
            .unwrap();
        }
        if history_count > 0 {
            let dl_ts = (1_700_000_500i64 + CHROME_EPOCH_OFFSET_SECS) * 1_000_000;
            tx.execute(
                "INSERT INTO downloads (id, target_path, start_time, received_bytes, total_bytes, state) VALUES (1, 'C:\\\\Downloads\\\\file.zip', ?1, 1024, 1024, 1)",
                params![dl_ts],
            )
            .unwrap();
            tx.execute(
                "INSERT INTO downloads_url_chains (id, chain_index, url) VALUES (1, 0, ?1)",
                params![format!("{url_prefix}/file.zip")],
            )
            .unwrap();
        }
        tx.commit().unwrap();

        // Create Top Sites SQLite DB
        let tconn = Connection::open(pdir.join("Top Sites")).unwrap();
        tconn
            .execute_batch("CREATE TABLE top_sites (url TEXT, url_rank INTEGER, title TEXT);")
            .unwrap();
        tconn
            .execute(
                "INSERT INTO top_sites (url, url_rank, title) VALUES (?1, 0, ?2)",
                params![format!("{url_prefix}/home"), format!("{display_name} Home")],
            )
            .unwrap();

        // Sensitive files that MUST NEVER be read or copied
        std::fs::write(pdir.join("Cookies"), b"SECRET_SESSION_COOKIE=abc123").unwrap();
        std::fs::write(pdir.join("Login Data"), b"SECRET_PASSWORD_BLOB").unwrap();
        std::fs::write(pdir.join("Web Data"), b"SECRET_CREDIT_CARD").unwrap();

        pdir
    }

    fn nested_bookmarks_json(tag: &str) -> String {
        format!(
            r#"{{
              "roots": {{
                "bookmark_bar": {{
                  "type": "folder",
                  "children": [
                    {{ "type": "url", "name": "Top {tag}", "url": "https://{tag}.example.com/" }},
                    {{ "type": "url", "name": "BadJS", "url": "javascript:alert(1)" }},
                    {{
                      "type": "folder",
                      "name": "Engineering",
                      "children": [
                        {{
                          "type": "folder",
                          "name": "Rust",
                          "children": [
                            {{ "type": "url", "name": "Rust Book", "url": "https://doc.rust-lang.org/{tag}" }}
                          ]
                        }}
                      ]
                    }}
                  ]
                }}
              }}
            }}"#
        )
    }

    #[test]
    fn discovery_excludes_guest_system_ephemeral_and_counts_regular_profiles() {
        let fix = TestFixtureDir::new("disc");
        let chrome_root = fix.0.join("ChromeUserData");
        create_chromium_profile_fixture(
            &chrome_root,
            "Default",
            "Personal",
            &nested_bookmarks_json("personal"),
            5,
            "https://personal.test",
        );
        create_chromium_profile_fixture(
            &chrome_root,
            "Profile 1",
            "Work",
            &nested_bookmarks_json("work"),
            3,
            "https://work.test",
        );
        create_chromium_profile_fixture(
            &chrome_root,
            "Guest Profile",
            "Guest",
            &nested_bookmarks_json("guest"),
            2,
            "https://guest.test",
        );
        create_chromium_profile_fixture(
            &chrome_root,
            "System Profile",
            "System",
            &nested_bookmarks_json("sys"),
            2,
            "https://sys.test",
        );

        let found = discover_in_roots(&[(BrowserKind::Chrome, chrome_root)]);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].profiles.len(), 2);
        assert_eq!(found[0].profiles[0].display_name, "Personal");
        assert_eq!(found[0].profiles[0].bookmark_count, 2);
        assert_eq!(found[0].profiles[0].history_count, 5);
        assert_eq!(found[0].profiles[1].display_name, "Work");
    }

    #[test]
    fn single_five_and_ten_profile_migration_with_isolation_and_restart_persistence() {
        for count in [1usize, 5usize, 10usize] {
            let fix = TestFixtureDir::new(&format!("multi_{count}"));
            let src_root = fix.0.join("SourceChrome");
            let dest_root = fix.0.join("VeloceProfiles");
            for i in 0..count {
                let dir = if i == 0 {
                    "Default".to_string()
                } else {
                    format!("Profile {i}")
                };
                create_chromium_profile_fixture(
                    &src_root,
                    &dir,
                    &format!("User {i}"),
                    &nested_bookmarks_json(&format!("u{i}")),
                    4,
                    &format!("https://u{i}.test"),
                );
            }
            let found = discover_in_roots(&[(BrowserKind::Chrome, src_root)]);
            let plans: Vec<_> = found[0]
                .profiles
                .iter()
                .map(|p| MigrationProfilePlan {
                    source: p.clone(),
                    conflict: ProfileConflictResolution::CreateNew,
                })
                .collect();
            let req = MigrationRequest {
                plans,
                categories: MigrationCategory::ALL.into_iter().collect(),
                profiles_root: dest_root.clone(),
                preserve_google_search: true,
            };
            let cancel = AtomicBool::new(false);
            let rep = run_migration(&req, &cancel, |_| {});
            assert!(!rep.cancelled);
            assert_eq!(rep.profiles_imported, count);
            assert_eq!(rep.bookmarks_imported, count * 2);
            assert_eq!(rep.history_imported, count * 4);
            assert_eq!(rep.shortcuts_imported, count);
            assert_eq!(rep.downloads_imported, count);
            assert_eq!(rep.open_tabs_imported, count);
            assert!(!rep.unsupported_categories.is_empty());

            // Verify strict profile isolation & restart persistence
            let reg = ProfileRegistry::load_or_default(&dest_root);
            assert_eq!(reg.profiles.len(), count + 1); // Default + count imported
            for (i, imp) in rep.imported_profiles.iter().enumerate() {
                let paths = ProfilePaths::for_name(&imp.profile_id, dest_root.clone());
                assert!(!paths.webview_user_data_dir.join("Cookies").exists());
                assert!(!paths.root_dir.join("Login Data").exists());
                let (mut store, settings, sess) =
                    StorageHandle::open(&paths.database_path, false).unwrap();
                assert!(settings.onboarding_completed);
                assert_eq!(settings.search_engine, SearchEngine::Google);
                assert_eq!(sess.tabs.len(), 1);
                let bms = store.list_bookmarks(20);
                assert_eq!(bms.len(), 2);
                assert!(bms.iter().any(|b| b.url.contains(&format!("u{i}"))));
                let folders = store.list_bookmark_folders();
                assert!(folders.iter().any(|f| f.name == "Bookmarks Bar"));
                assert!(folders.iter().any(|f| f.name == "Engineering"));
                assert!(folders.iter().any(|f| f.name == "Rust"));
                store.shutdown();
            }
        }
    }

    #[test]
    fn large_history_batching_repeated_import_dedup_and_duplicate_names() {
        let fix = TestFixtureDir::new("large_dedup");
        let src_root = fix.0.join("SourceEdge");
        let dest_root = fix.0.join("VeloceProfiles");
        create_chromium_profile_fixture(
            &src_root,
            "Default",
            "Default",
            &nested_bookmarks_json("edge"),
            1250,
            "https://edge.test",
        );

        let found = discover_in_roots(&[(BrowserKind::Edge, src_root)]);
        let plan = MigrationProfilePlan {
            source: found[0].profiles[0].clone(),
            conflict: ProfileConflictResolution::CreateNew,
        };
        let req = MigrationRequest {
            plans: vec![plan],
            categories: MigrationCategory::ALL.into_iter().collect(),
            profiles_root: dest_root.clone(),
            preserve_google_search: true,
        };
        let cancel = AtomicBool::new(false);
        let rep1 = run_migration(&req, &cancel, |_| {});
        assert_eq!(rep1.history_imported, 1250);
        // "Default" already existed in ProfileRegistry::default(), so it should auto-rename
        let first_id = rep1.imported_profiles[0].profile_id.clone();
        assert_ne!(first_id, "default");

        // Repeated import into the SAME existing profile must deduplicate everything
        let req2 = MigrationRequest {
            plans: vec![MigrationProfilePlan {
                source: found[0].profiles[0].clone(),
                conflict: ProfileConflictResolution::MergeIntoExisting(first_id),
            }],
            categories: MigrationCategory::ALL.into_iter().collect(),
            profiles_root: dest_root,
            preserve_google_search: true,
        };
        let rep2 = run_migration(&req2, &cancel, |_| {});
        assert_eq!(rep2.bookmarks_imported, 0);
        assert_eq!(rep2.history_imported, 0);
        assert_eq!(rep2.shortcuts_imported, 0);
        assert_eq!(rep2.downloads_imported, 0);
        assert!(rep2.duplicates_skipped >= 1254);
    }

    #[test]
    fn cancelled_migration_rolls_back_cleanly() {
        let fix = TestFixtureDir::new("cancel");
        let src_root = fix.0.join("SourceBrave");
        let dest_root = fix.0.join("VeloceProfiles");
        create_chromium_profile_fixture(
            &src_root,
            "Default",
            "BraveMain",
            &nested_bookmarks_json("brave"),
            600,
            "https://brave.test",
        );
        let found = discover_in_roots(&[(BrowserKind::Brave, src_root)]);
        let req = MigrationRequest {
            plans: vec![MigrationProfilePlan {
                source: found[0].profiles[0].clone(),
                conflict: ProfileConflictResolution::CreateNew,
            }],
            categories: MigrationCategory::ALL.into_iter().collect(),
            profiles_root: dest_root.clone(),
            preserve_google_search: true,
        };
        let cancel = AtomicBool::new(true);
        let rep = run_migration(&req, &cancel, |_| {});
        assert!(rep.cancelled);
        assert_eq!(rep.profiles_imported, 0);
        assert!(!dest_root.join("bravemain").exists());
    }

    #[test]
    fn handles_corrupted_and_locked_source_gracefully() {
        let fix = TestFixtureDir::new("corrupt_lock");
        let src_root = fix.0.join("SourceCorrupt");
        let dest_root = fix.0.join("VeloceProfiles");
        let pdir = src_root.join("Default");
        std::fs::create_dir_all(&pdir).unwrap();
        std::fs::write(pdir.join("Bookmarks"), b"{not valid json!!!").unwrap();
        std::fs::write(pdir.join("History"), b"NOT_A_SQLITE_DB").unwrap();
        std::fs::write(pdir.join("Preferences"), b"{bad").unwrap();

        let found = discover_in_roots(&[(BrowserKind::Chromium, src_root.clone())]);
        assert_eq!(found.len(), 1);
        let req = MigrationRequest {
            plans: vec![MigrationProfilePlan {
                source: found[0].profiles[0].clone(),
                conflict: ProfileConflictResolution::CreateNew,
            }],
            categories: MigrationCategory::ALL.into_iter().collect(),
            profiles_root: dest_root,
            preserve_google_search: true,
        };
        let cancel = AtomicBool::new(false);
        let rep = run_migration(&req, &cancel, |_| {});
        assert!(!rep.errors.is_empty());

        // Locked History DB test on Windows (exclusive share_mode(0))
        #[cfg(windows)]
        {
            let lock_db = fix.0.join("LockedHistory");
            std::fs::write(&lock_db, b"dummy").unwrap();
            let _guard = OpenOptions::new()
                .read(true)
                .write(true)
                .share_mode(0)
                .open(&lock_db)
                .unwrap();
            let res = read_chromium_history_batched(&lock_db, &cancel, |_| Ok(()));
            assert!(res.is_err());
        }
    }
}
