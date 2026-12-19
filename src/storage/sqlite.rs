use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use rusqlite::{params, Connection, OptionalExtension};

use crate::core::bookmarks::{BookmarkFolder, BookmarkItem};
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

        let settings = load_json::<BrowserSettings>(&conn, "settings")?
            .unwrap_or_default()
            .migrate();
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

    pub fn query_bookmarks(
        &self,
        query: &str,
        folder_id: Option<i64>,
        limit: usize,
        offset: usize,
    ) -> Vec<BookmarkItem> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return Vec::new();
        };
        let like = format!("%{}%", query.trim());
        let sql = if folder_id.is_some() {
            "SELECT id, folder_id, url, title, created_at FROM bookmarks WHERE folder_id = ?1 AND (title LIKE ?2 OR url LIKE ?2) ORDER BY created_at DESC LIMIT ?3 OFFSET ?4"
        } else {
            "SELECT id, folder_id, url, title, created_at FROM bookmarks WHERE (title LIKE ?1 OR url LIKE ?1) ORDER BY created_at DESC LIMIT ?2 OFFSET ?3"
        };
        let Ok(mut stmt) = conn.prepare(sql) else {
            return Vec::new();
        };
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
            stmt.query_map(params![fid, like, limit as i64, offset as i64], map_row)
        } else {
            stmt.query_map(params![like, limit as i64, offset as i64], map_row)
        };
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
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

    pub fn query_history(&self, query: &str, limit: usize, offset: usize) -> Vec<HistoryEntry> {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return Vec::new();
        };
        let like = format!("%{}%", query.trim());
        let Ok(mut stmt) = conn.prepare(
            "SELECT id, url, title, visited_at FROM history
             WHERE title LIKE ?1 OR url LIKE ?1
             ORDER BY visited_at DESC LIMIT ?2 OFFSET ?3",
        ) else {
            return Vec::new();
        };
        let rows = stmt.query_map(params![like, limit as i64, offset as i64], |r| {
            Ok(HistoryEntry {
                id: r.get(0)?,
                url: r.get(1)?,
                title: r.get(2)?,
                visited_at_epoch_s: r.get(3)?,
            })
        });
        match rows {
            Ok(iter) => iter.filter_map(Result::ok).collect(),
            Err(_) => Vec::new(),
        }
    }

    pub fn delete_history_entry(&self, id: i64) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute("DELETE FROM history WHERE id = ?1", params![id])
            .is_ok()
    }

    pub fn clear_history_since(&self, min_epoch_s: i64) -> bool {
        let Ok(conn) = Connection::open(&self.db_path) else {
            return false;
        };
        conn.execute(
            "DELETE FROM history WHERE visited_at >= ?1",
            params![min_epoch_s],
        )
        .is_ok()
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
    if ver >= 2 {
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
        );",
    )?;
    // Safe migration for v1 DBs that lacked `folder_id` on `bookmarks`.
    let _ = conn.execute("ALTER TABLE bookmarks ADD COLUMN folder_id INTEGER", []);
    let _ = conn.execute_batch("PRAGMA user_version = 2;");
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
}
