use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use rusqlite::{params, Connection, OptionalExtension};

use crate::core::bookmarks::{BookmarkFolder, BookmarkItem};
use crate::core::downloads::{DownloadRecord, DownloadStatus};
use crate::core::history::{BookmarkEntry, HistoryEntry};
use crate::core::session::SessionSnapshot;
use crate::core::settings::BrowserSettings;

enum StorageCmd {
    SaveSettings(Box<BrowserSettings>),
    SaveSession(SessionSnapshot),
    RecordVisit {
        url: String,
        title: String,
        visited_at: i64,
    },
    ToggleBookmark {
        url: String,
        title: String,
        created_at: i64,
    },
    UpsertDownload {
        id: i64,
        url: String,
        filename: String,
        target_path: String,
        total_bytes: Option<i64>,
        received_bytes: i64,
        status: String,
        started_at: i64,
        completed_at: Option<i64>,
        interrupt_reason: Option<String>,
        profile_id: String,
    },
    ClearHistory(i64, mpsc::SyncSender<bool>),
    Shutdown,
}

pub struct StorageHandle {
    tx: Sender<StorageCmd>,
    worker: Option<JoinHandle<()>>,
    db_path: std::path::PathBuf,
    is_private: bool,
}

impl StorageHandle {
    /// Opens SQLite, initializes schema, loads startup state, and spawns the background writer thread.
    pub fn open(
        db_path: &Path,
        is_private: bool,
    ) -> rusqlite::Result<(Self, BrowserSettings, SessionSnapshot)> {
        let conn = open_configured_connection(db_path)?;
        init_schema(&conn)?;

        let settings = load_settings_resilient(&conn)?;
        let session = if is_private {
            SessionSnapshot::default()
        } else {
            load_json::<SessionSnapshot>(&conn, "session")?.unwrap_or_default()
        };

        let (tx, rx) = mpsc::channel::<StorageCmd>();
        let worker = thread::Builder::new()
            .name("veloce-sqlite".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    match cmd {
                        StorageCmd::SaveSettings(s) => {
                            let _ = save_json(&conn, "settings", &s);
                        }
                        StorageCmd::SaveSession(sess) => {
                            let _ = save_json(&conn, "session", &sess);
                        }
                        StorageCmd::RecordVisit {
                            url,
                            title,
                            visited_at,
                        } => {
                            let _ = conn.execute(
                                "INSERT INTO history (url, title, visited_at) VALUES (?1, ?2, ?3)",
                                params![url, title, visited_at],
                            );
                        }
                        StorageCmd::ToggleBookmark {
                            url,
                            title,
                            created_at,
                        } => {
                            let exists: bool = conn
                                .query_row(
                                    "SELECT 1 FROM bookmarks WHERE url = ?1",
                                    params![url],
                                    |_| Ok(true),
                                )
                                .optional()
                                .unwrap_or(None)
                                .unwrap_or(false);
                            if exists {
                                let _ = conn.execute(
                                    "DELETE FROM bookmarks WHERE url = ?1",
                                    params![url],
                                );
                            } else {
                                let _ = conn.execute(
                                    "INSERT INTO bookmarks (url, title, created_at) VALUES (?1, ?2, ?3)",
                                    params![url, title, created_at],
                                );
                            }
                        }
                        StorageCmd::UpsertDownload {
                            id,
                            url,
                            filename,
                            target_path,
                            total_bytes,
                            received_bytes,
                            status,
                            started_at,
                            completed_at,
                            interrupt_reason,
                            profile_id,
                        } => {
                            let _ = conn.execute(
                                "INSERT INTO downloads (id, url, filename, target_path, total_bytes, received_bytes, status, started_at, completed_at, interrupt_reason, profile_id)
                                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                                 ON CONFLICT(id) DO UPDATE SET
                                    total_bytes = excluded.total_bytes,
                                    received_bytes = excluded.received_bytes,
                                    status = excluded.status,
                                    completed_at = COALESCE(excluded.completed_at, downloads.completed_at),
                                    interrupt_reason = excluded.interrupt_reason",
                                params![
                                    id,
                                    url,
                                    filename,
                                    target_path,
                                    total_bytes,
                                    received_bytes,
                                    status,
                                    started_at,
                                    completed_at,
                                    interrupt_reason,
                                    profile_id,
                                ],
                            );
                        }
                        StorageCmd::ClearHistory(since, reply) => {
                            let ok = conn.execute("DELETE FROM history WHERE visited_at >= ?1", [since]).is_ok();
                            let _ = reply.send(ok);
                        }
                        StorageCmd::Shutdown => break,
                    }
                }
            })
            .expect("failed to spawn sqlite worker");

        Ok((
            Self {
                tx,
                worker: Some(worker),
                db_path: db_path.to_path_buf(),
                is_private,
            },
            settings,
            session,
        ))
    }

    pub fn save_settings_async(&self, settings: BrowserSettings) {
        if self.is_private {
            return;
        }
        let _ = self.tx.send(StorageCmd::SaveSettings(Box::new(settings)));
    }

    pub fn save_session_async(&self, session: SessionSnapshot) {
        if self.is_private {
            return;
        }
        let _ = self.tx.send(StorageCmd::SaveSession(session));
    }

    pub fn record_visit_async(&self, url: String, title: String, visited_at: i64) {
        if self.is_private || url.is_empty() || url == "about:blank" || url == "veloce://newtab" {
            return;
        }
        let _ = self.tx.send(StorageCmd::RecordVisit {
            url,
            title,
            visited_at,
        });
    }

    pub fn toggle_bookmark_async(&self, url: String, title: String, created_at: i64) {
        if url.is_empty() || url == "about:blank" || url == "veloce://newtab" {
            return;
        }
        let _ = self.tx.send(StorageCmd::ToggleBookmark {
            url,
            title,
            created_at,
        });
    }

    pub fn upsert_download_async(&self, rec: &DownloadRecord, started_at: i64) {
        if self.is_private {
            return;
        }
        let status_str = match rec.status {
            DownloadStatus::InProgress => "in_progress",
            DownloadStatus::Paused => "paused",
            DownloadStatus::Completed => "completed",
            DownloadStatus::Interrupted => "interrupted",
            DownloadStatus::Canceled => "canceled",
        }
        .to_string();
        let _ = self.tx.send(StorageCmd::UpsertDownload {
            id: rec.id as i64,
            url: rec.source_url.clone(),
            filename: rec.filename.clone(),
            target_path: rec.target_path.to_string_lossy().to_string(),
            total_bytes: rec.total_bytes.map(|b| b as i64),
            received_bytes: rec.bytes_received as i64,
            status: status_str,
            started_at: if rec.started_epoch_s > 0 {
                rec.started_epoch_s
            } else {
                started_at
            },
            completed_at: rec.completed_epoch_s,
            interrupt_reason: rec.interrupt_reason.clone(),
            profile_id: rec.profile_id.clone(),
        });
    }

    pub fn insert_download(
        db: &Path,
        url: &str,
        filename: &str,
        path: &Path,
        total: Option<u64>,
        started_at: i64,
    ) -> rusqlite::Result<u64> {
        let conn = open_configured_connection(db)?;
        conn.execute("INSERT INTO downloads (url, filename, target_path, total_bytes, received_bytes, status, started_at) VALUES (?1, ?2, ?3, ?4, 0, 'downloading', ?5)",
            params![url, filename, path.to_string_lossy(), total, started_at])?;
        Ok(conn.last_insert_rowid() as u64)
    }

    pub fn max_download_id(&self) -> u64 {
        if self.is_private {
            return 0;
        }
        let Ok(conn) = Connection::open(&self.db_path) else {
            return 0;
        };
        conn.query_row("SELECT COALESCE(MAX(id), 0) FROM downloads", [], |r| {
            r.get::<_, i64>(0)
        })
        .unwrap_or(0)
        .max(0) as u64
    }

    pub fn query_downloads_checked(
        &self,
        query: &str,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<Vec<DownloadRecord>> {
        let conn = Connection::open(&self.db_path)?;
        let like = format!("%{}%", query.trim());
        let mut stmt = conn.prepare(
            "SELECT id, url, filename, target_path, total_bytes, received_bytes, status, started_at, completed_at, interrupt_reason, profile_id
             FROM downloads
             WHERE filename LIKE ?1 OR url LIKE ?1
             ORDER BY started_at DESC, id DESC LIMIT ?2 OFFSET ?3",
        )?;
        let rows = stmt.query_map(params![like, limit as i64, offset as i64], |r| {
            let id: i64 = r.get(0)?;
            let status_s: String = r.get(6)?;
            let status = match status_s.as_str() {
                "completed" => DownloadStatus::Completed,
                "paused" => DownloadStatus::Interrupted,
                "interrupted" => DownloadStatus::Interrupted,
                "canceled" => DownloadStatus::Canceled,
                _ => DownloadStatus::Interrupted,
            };
            let total_opt: Option<i64> = r.get(4)?;
            let received: i64 = r.get(5)?;
            let started_at: i64 = r.get(7)?;
            let completed_at: Option<i64> = r.get(8)?;
            let interrupt_reason: Option<String> = r.get(9)?;
            let profile_id: Option<String> = r.get(10)?;
            let filename: String = r.get(2)?;
            let is_exec = crate::core::downloads::is_potentially_dangerous_filename(&filename);
            Ok(DownloadRecord {
                id: id.max(0) as u64,
                source_url: r.get(1)?,
                filename,
                target_path: std::path::PathBuf::from(r.get::<_, String>(3)?),
                total_bytes: total_opt.map(|v| v.max(0) as u64),
                bytes_received: received.max(0) as u64,
                speed_bps: 0,
                avg_speed_bps: 0,
                eta_seconds: None,
                status,
                interrupt_reason: if status == DownloadStatus::Interrupted
                    && interrupt_reason.is_none()
                {
                    Some("Interrupted".to_string())
                } else {
                    interrupt_reason
                },
                can_resume: false,
                started_epoch_s: started_at,
                completed_epoch_s: completed_at,
                started_ms: (started_at.max(0) as u64).saturating_mul(1000),
                is_executable_warning: is_exec,
                profile_id: profile_id.unwrap_or_else(|| "default".to_string()),
                originating_tab_id: None,
            })
        })?;
        rows.collect()
    }

    pub fn delete_download_by_id(&self, id: u64) -> bool {
        if self.is_private {
            return true;
        }
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute("DELETE FROM downloads WHERE id = ?1", params![id as i64])
            .is_ok()
    }

    pub fn clear_completed_downloads(&self) -> bool {
        if self.is_private {
            return true;
        }
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute(
            "DELETE FROM downloads WHERE status NOT IN ('in_progress', 'paused', 'downloading')",
            [],
        )
        .is_ok()
    }

    pub fn list_bookmarks(&self, limit: usize) -> Vec<BookmarkEntry> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, url, title, created_at FROM bookmarks ORDER BY created_at DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok(BookmarkEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                created_at_epoch_s: r.get(3)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn query_bookmarks_checked(
        &self,
        query: &str,
        folder_id: Option<i64>,
        sort_by_title: bool,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<Vec<BookmarkItem>> {
        let conn = Connection::open(&self.db_path)?;
        let like = format!("%{}%", query.trim());
        let order = if sort_by_title {
            "title COLLATE NOCASE ASC, id DESC"
        } else {
            "created_at DESC, id DESC"
        };
        let sql = if folder_id.is_some() {
            format!("SELECT id, folder_id, url, title, created_at FROM bookmarks WHERE folder_id = ?1 AND (title LIKE ?2 OR url LIKE ?2) ORDER BY {order} LIMIT ?3 OFFSET ?4")
        } else {
            format!("SELECT id, folder_id, url, title, created_at FROM bookmarks WHERE (title LIKE ?1 OR url LIKE ?1) ORDER BY {order} LIMIT ?2 OFFSET ?3")
        };
        let mut stmt = conn.prepare(&sql)?;
        let map_row = |r: &rusqlite::Row<'_>| -> rusqlite::Result<BookmarkItem> {
            Ok(BookmarkItem {
                id: r.get(0)?,
                folder_id: r.get(1)?,
                url: r.get(2)?,
                title: r.get(3)?,
                created_at_epoch_s: r.get(4)?,
            })
        };
        let rows = if let Some(fid) = folder_id {
            stmt.query_map(params![fid, like, limit as i64, offset as i64], map_row)?
        } else {
            stmt.query_map(params![like, limit as i64, offset as i64], map_row)?
        };
        rows.collect()
    }

    pub fn query_bookmarks(
        &self,
        query: &str,
        folder_id: Option<i64>,
        limit: usize,
        offset: usize,
    ) -> Vec<BookmarkItem> {
        self.query_bookmarks_checked(query, folder_id, false, limit, offset)
            .unwrap_or_default()
    }

    pub fn list_bookmark_folders_checked(&self) -> rusqlite::Result<Vec<BookmarkFolder>> {
        let conn = Connection::open(&self.db_path)?;
        let mut stmt = conn.prepare(
            "SELECT id, parent_id, name, sort_order FROM bookmark_folders ORDER BY sort_order ASC, id ASC",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(BookmarkFolder {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                sort_order: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn update_bookmark(&self, id: i64, title: &str, url: &str, folder_id: Option<i64>) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute(
            "UPDATE bookmarks SET title = ?1, url = ?2, folder_id = ?3 WHERE id = ?4",
            params![title, url, folder_id, id],
        )
        .is_ok()
    }

    #[allow(dead_code)]
    pub fn list_bookmark_folders(&self) -> Vec<BookmarkFolder> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, parent_id, name, sort_order FROM bookmark_folders ORDER BY sort_order ASC, id ASC",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map([], |r| {
            Ok(BookmarkFolder {
                id: r.get(0)?,
                parent_id: r.get(1)?,
                name: r.get(2)?,
                sort_order: r.get(3)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    #[allow(dead_code)]
    pub fn create_bookmark_folder(&self, name: &str, parent_id: Option<i64>) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute(
            "INSERT INTO bookmark_folders (parent_id, name, sort_order) VALUES (?1, ?2, 0)",
            params![parent_id, name],
        )
        .is_ok()
    }

    pub fn upsert_bookmark(
        &self,
        url: &str,
        title: &str,
        folder_id: Option<i64>,
        created_at: i64,
    ) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute(
            "INSERT INTO bookmarks (folder_id, url, title, created_at) VALUES (?1, ?2, ?3, ?4)
             ON CONFLICT(url) DO UPDATE SET title = excluded.title, folder_id = excluded.folder_id",
            params![folder_id, url, title, created_at],
        )
        .is_ok()
    }

    pub fn delete_bookmark_by_id(&self, id: i64) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute("DELETE FROM bookmarks WHERE id = ?1", params![id])
            .is_ok()
    }

    /// Opens a destination profile SQLite connection with schema initialized for
    /// transactional batch migration.
    pub fn open_for_migration(db_path: &Path) -> rusqlite::Result<Connection> {
        let conn = open_configured_connection(db_path)?;
        init_schema(&conn)?;
        Ok(conn)
    }

    pub fn load_settings_from_conn(conn: &Connection) -> BrowserSettings {
        load_settings_resilient(conn).unwrap_or_default()
    }

    pub fn load_session_from_conn(conn: &Connection) -> SessionSnapshot {
        load_json::<SessionSnapshot>(conn, "session")
            .ok()
            .flatten()
            .unwrap_or_default()
    }

    pub fn save_json_in_conn<T: serde::Serialize>(
        conn: &Connection,
        key: &str,
        value: &T,
    ) -> rusqlite::Result<()> {
        save_json(conn, key, value)
    }

    pub fn query_history_checked(
        &self,
        query: &str,
        limit: usize,
        offset: usize,
    ) -> rusqlite::Result<Vec<HistoryEntry>> {
        let conn = Connection::open(&self.db_path)?;
        let like = format!("%{}%", query.trim());
        let mut stmt = conn.prepare(
            "SELECT id, url, title, visited_at FROM history
             WHERE title LIKE ?1 OR url LIKE ?1
             ORDER BY visited_at DESC LIMIT ?2 OFFSET ?3",
        )?;
        let rows = stmt.query_map(params![like, limit as i64, offset as i64], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                visited_at_epoch_s: r.get(3)?,
            })
        })?;
        rows.collect()
    }

    pub fn query_history(&self, query: &str, limit: usize, offset: usize) -> Vec<HistoryEntry> {
        self.query_history_checked(query, limit, offset)
            .unwrap_or_default()
    }

    pub fn delete_history_entry(&self, id: i64) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute("DELETE FROM history WHERE id = ?1", params![id])
            .is_ok()
    }

    pub fn clear_history_since(&self, min_epoch_s: i64) -> bool {
        let (reply, result) = mpsc::sync_channel(1);
        self.tx
            .send(StorageCmd::ClearHistory(min_epoch_s, reply))
            .is_ok()
            && result.recv().unwrap_or(false)
    }

    pub fn frequent_sites(&self, limit: usize) -> Vec<(String, String)> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return Vec::new();
        };
        let Ok(mut stmt) = conn.prepare(
            "SELECT url, MAX(title) as t, COUNT(*) as c FROM history GROUP BY url ORDER BY c DESC LIMIT ?1",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![limit as i64], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(StorageCmd::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for StorageHandle {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn open_configured_connection(db_path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open(db_path)?;
    conn.execute_batch(
        "PRAGMA journal_mode = WAL;
         PRAGMA synchronous = NORMAL;
         PRAGMA temp_store = MEMORY;
         PRAGMA foreign_keys = ON;",
    )?;
    Ok(conn)
}

fn init_schema(conn: &Connection) -> rusqlite::Result<()> {
    let ver: i64 = conn
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .unwrap_or(0);
    if ver >= 3 {
        return Ok(());
    }
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS kv_store (
            key TEXT PRIMARY KEY,
            value TEXT NOT NULL
        );
        CREATE TABLE IF NOT EXISTS history (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT NOT NULL,
            title TEXT NOT NULL,
            visited_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_history_visited_at ON history(visited_at DESC);
        CREATE TABLE IF NOT EXISTS bookmark_folders (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            parent_id INTEGER,
            name TEXT NOT NULL,
            sort_order INTEGER NOT NULL DEFAULT 0
        );
        CREATE TABLE IF NOT EXISTS bookmarks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            folder_id INTEGER,
            url TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );
        CREATE TABLE IF NOT EXISTS downloads (
            id INTEGER PRIMARY KEY,
            url TEXT NOT NULL,
            filename TEXT NOT NULL,
            target_path TEXT NOT NULL,
            total_bytes INTEGER,
            received_bytes INTEGER NOT NULL DEFAULT 0,
            status TEXT NOT NULL,
            started_at INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS idx_downloads_started_at ON downloads(started_at DESC);",
    )?;
    // Safe migration for v1 DBs that lacked `folder_id` on `bookmarks`.
    let _ = conn.execute("ALTER TABLE bookmarks ADD COLUMN folder_id INTEGER", []);
    // Safe migrations for v4 downloads metadata.
    let _ = conn.execute("ALTER TABLE downloads ADD COLUMN completed_at INTEGER", []);
    let _ = conn.execute("ALTER TABLE downloads ADD COLUMN interrupt_reason TEXT", []);
    let _ = conn.execute("ALTER TABLE downloads ADD COLUMN profile_id TEXT", []);
    let _ = conn.execute_batch("PRAGMA user_version = 4;");
    Ok(())
}

fn load_json<T: serde::de::DeserializeOwned>(
    conn: &Connection,
    key: &str,
) -> rusqlite::Result<Option<T>> {
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM kv_store WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?;
    Ok(raw.and_then(|s| serde_json::from_str(&s).ok()))
}

fn load_settings_resilient(conn: &Connection) -> rusqlite::Result<BrowserSettings> {
    if let Some(s) = load_json::<BrowserSettings>(conn, "settings")? {
        return Ok(s.migrate());
    }
    let raw: Option<String> = conn
        .query_row(
            "SELECT value FROM kv_store WHERE key = 'settings'",
            [],
            |row| row.get(0),
        )
        .optional()?;
    let mut fallback = BrowserSettings::default();
    if let Some(json_str) = raw {
        if let Ok(val) = serde_json::from_str::<serde_json::Value>(&json_str) {
            if let Some(nt) = val.get("new_tab") {
                if let Some(sc_val) = nt.get("shortcuts") {
                    if let Ok(scs) = serde_json::from_value(sc_val.clone()) {
                        fallback.new_tab.shortcuts = scs;
                    }
                }
                if let Some(hf_val) = nt.get("hidden_frequent") {
                    if let Ok(hf) = serde_json::from_value(hf_val.clone()) {
                        fallback.new_tab.hidden_frequent = hf;
                    }
                }
            }
        }
    }
    Ok(fallback.migrate())
}

fn save_json<T: serde::Serialize>(conn: &Connection, key: &str, val: &T) -> rusqlite::Result<()> {
    let json = serde_json::to_string(val).unwrap_or_default();
    conn.execute(
        "INSERT INTO kv_store (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        params![key, json],
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn persists_settings_history_and_bookmarks_nonblocking() {
        let dir = std::env::temp_dir().join("veloce_sqlite_test_v4");
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("test_veloce.db");
        let _ = std::fs::remove_file(&db);

        {
            let (mut store, settings, _session) = StorageHandle::open(&db, false).unwrap();
            let mut updated = settings;
            updated.homepage = "https://example.org".to_string();
            store.save_settings_async(updated);
            store.record_visit_async("https://example.org".into(), "Example".into(), 12345);
            assert!(store.create_bookmark_folder("Work", None));
            assert!(store.upsert_bookmark("https://rust-lang.org", "Rust", None, 12345));
            store.shutdown();
        }

        let (store, loaded, _) = StorageHandle::open(&db, false).unwrap();
        assert_eq!(loaded.homepage, "https://example.org");
        assert_eq!(store.query_history("", 10, 0).len(), 1);
        assert_eq!(store.query_bookmarks("", None, 10, 0).len(), 1);
        assert_eq!(store.list_bookmark_folders().len(), 1);
    }

    #[test]
    fn private_mode_never_persists_history_or_session() {
        let dir = std::env::temp_dir().join("veloce_private_sqlite_test");
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("private_veloce.db");
        let _ = std::fs::remove_file(&db);

        let (mut store, _, _) = StorageHandle::open(&db, true).unwrap();
        store.record_visit_async("https://secret.example".into(), "Secret".into(), 999);
        store.shutdown();

        let (store2, _, _) = StorageHandle::open(&db, true).unwrap();
        assert!(store2.query_history("", 10, 0).is_empty());
    }

    #[test]
    fn preserves_download_history_across_restarts_without_id_collision() {
        let dir = std::env::temp_dir().join("veloce_dl_restart_test");
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("dl_veloce.db");
        let _ = std::fs::remove_file(&db);

        {
            let (mut store, _, _) = StorageHandle::open(&db, false).unwrap();
            let id1 = store.max_download_id().saturating_add(1);
            let rec1 = DownloadRecord {
                id: id1,
                filename: "first.txt".to_string(),
                source_url: "http://127.0.0.1/first.txt".to_string(),
                target_path: dir.join("first.txt"),
                bytes_received: 5,
                total_bytes: Some(5),
                speed_bps: 0,
                avg_speed_bps: 0,
                eta_seconds: Some(0),
                status: DownloadStatus::Completed,
                interrupt_reason: None,
                can_resume: false,
                started_epoch_s: 1000,
                completed_epoch_s: Some(1001),
                started_ms: 100,
                is_executable_warning: false,
                profile_id: "default".to_string(),
                originating_tab_id: None,
            };
            store.upsert_download_async(&rec1, 1000);
            store.shutdown();
        }

        {
            let (mut store, _, _) = StorageHandle::open(&db, false).unwrap();
            let id2 = store.max_download_id().saturating_add(1);
            assert!(id2 > 1);
            let rec2 = DownloadRecord {
                id: id2,
                filename: "second.txt".to_string(),
                source_url: "http://127.0.0.1/second.txt".to_string(),
                target_path: dir.join("second.txt"),
                bytes_received: 6,
                total_bytes: Some(6),
                speed_bps: 0,
                avg_speed_bps: 0,
                eta_seconds: Some(0),
                status: DownloadStatus::Completed,
                interrupt_reason: None,
                can_resume: false,
                started_epoch_s: 2000,
                completed_epoch_s: Some(2001),
                started_ms: 200,
                is_executable_warning: false,
                profile_id: "default".to_string(),
                originating_tab_id: None,
            };
            store.upsert_download_async(&rec2, 2000);
            store.shutdown();
        }

        let (store3, _, _) = StorageHandle::open(&db, false).unwrap();
        let rows = store3.query_downloads_checked("", 10, 0).unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].filename, "second.txt");
        assert_eq!(rows[1].filename, "first.txt");
    }
}
