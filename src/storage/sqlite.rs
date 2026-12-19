use std::path::Path;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use rusqlite::{params, Connection, OptionalExtension};

use crate::core::history::BookmarkEntry;
use crate::core::session::SessionSnapshot;
use crate::core::settings::BrowserSettings;

enum StorageCmd {
    SaveSettings(BrowserSettings),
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
}

impl StorageHandle {
    /// Opens SQLite, initializes schema, loads startup state, and spawns the background writer thread.
    pub fn open(db_path: &Path) -> rusqlite::Result<(Self, BrowserSettings, SessionSnapshot)> {
        let conn = open_configured_connection(db_path)?;
        init_schema(&conn)?;

        let settings = load_json::<BrowserSettings>(&conn, "settings")?
            .unwrap_or_default()
            .migrate();
        let session = load_json::<SessionSnapshot>(&conn, "session")?.unwrap_or_default();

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
            },
            settings,
            session,
        ))
    }

    pub fn save_settings_async(&self, settings: BrowserSettings) {
        let _ = self.tx.send(StorageCmd::SaveSettings(settings));
    }

    pub fn save_session_async(&self, session: SessionSnapshot) {
        let _ = self.tx.send(StorageCmd::SaveSession(session));
    }

    pub fn record_visit_async(&self, url: String, title: String, visited_at: i64) {
        if url.is_empty() || url == "about:blank" {
            return;
        }
        let _ = self.tx.send(StorageCmd::RecordVisit {
            url,
            title,
            visited_at,
        });
    }

    pub fn toggle_bookmark_async(&self, url: String, title: String, created_at: i64) {
        if url.is_empty() || url == "about:blank" {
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
        CREATE TABLE IF NOT EXISTS bookmarks (
            id INTEGER PRIMARY KEY AUTOINCREMENT,
            url TEXT NOT NULL UNIQUE,
            title TEXT NOT NULL,
            created_at INTEGER NOT NULL
        );",
    )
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
    fn persists_settings_and_session_nonblocking() {
        let dir = std::env::temp_dir().join("veloce_sqlite_test");
        let _ = std::fs::create_dir_all(&dir);
        let db = dir.join("test_veloce.db");
        let _ = std::fs::remove_file(&db);

        {
            let (mut store, settings, _session) = StorageHandle::open(&db).unwrap();
            let mut updated = settings;
            updated.homepage = "https://example.org".to_string();
            store.save_settings_async(updated);
            store.record_visit_async("https://example.org".into(), "Example".into(), 12345);
            store.shutdown();
        }

        let (_store, loaded, _) = StorageHandle::open(&db).unwrap();
        assert_eq!(loaded.homepage, "https://example.org");
    }
}
