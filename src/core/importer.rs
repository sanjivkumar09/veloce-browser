use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::core::navigation::is_safe_navigation_uri;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalBrowser {
    Chrome,
    Edge,
    Brave,
}

impl ExternalBrowser {
    pub const ALL: [Self; 3] = [Self::Chrome, Self::Edge, Self::Brave];

    pub fn label(self) -> &'static str {
        match self {
            Self::Chrome => "Google Chrome",
            Self::Edge => "Microsoft Edge",
            Self::Brave => "Brave",
        }
    }

    pub fn user_data_default_dir(self) -> Option<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        let rel = match self {
            Self::Chrome => r"Google\Chrome\User Data\Default",
            Self::Edge => r"Microsoft\Edge\User Data\Default",
            Self::Brave => r"BraveSoftware\Brave-Browser\User Data\Default",
        };
        let p = local.join(rel);
        if p.exists() {
            Some(p)
        } else {
            None
        }
    }
}

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct MigrationReport {
    pub bookmarks_imported: usize,
    pub bookmarks_skipped: usize,
    pub history_imported: usize,
    pub history_skipped: usize,
    pub errors: Vec<String>,
}

/// Safely reads Chromium `Bookmarks` JSON without touching cookies, tokens, or passwords.
pub fn parse_chromium_bookmarks_json(raw: &str) -> (Vec<(String, String)>, usize) {
    let Ok(val) = serde_json::from_str::<Value>(raw) else {
        return (Vec::new(), 0);
    };
    let mut out = Vec::new();
    let mut skipped = 0usize;
    if let Some(roots) = val.get("roots").and_then(|r| r.as_object()) {
        for (_k, node) in roots {
            collect_chromium_bookmark_node(node, &mut out, &mut skipped);
        }
    }
    (out, skipped)
}

fn collect_chromium_bookmark_node(
    node: &Value,
    out: &mut Vec<(String, String)>,
    skipped: &mut usize,
) {
    if let Some(kind) = node.get("type").and_then(|v| v.as_str()) {
        if kind == "url" {
            if let Some(url) = node.get("url").and_then(|v| v.as_str()) {
                if is_safe_navigation_uri(url) {
                    let title = node
                        .get("name")
                        .and_then(|v| v.as_str())
                        .unwrap_or(url)
                        .to_string();
                    out.push((url.to_string(), title));
                } else {
                    *skipped += 1;
                }
            }
            return;
        }
    }
    if let Some(children) = node.get("children").and_then(|v| v.as_array()) {
        for child in children {
            collect_chromium_bookmark_node(child, out, skipped);
        }
    }
}

pub type ImportedHistoryResult = Result<(Vec<(String, String, i64)>, usize), String>;

/// Safely imports history URLs from a Chromium `History` SQLite file via a temp read-only copy.
pub fn read_chromium_history(history_db: &Path, limit: usize) -> ImportedHistoryResult {
    if !history_db.exists() {
        return Err("History database not found".to_string());
    }
    let tmp = std::env::temp_dir().join("veloce_import_history_tmp.db");
    std::fs::copy(history_db, &tmp)
        .map_err(|e| format!("Copy failed (close browser if locked): {e}"))?;

    let conn =
        rusqlite::Connection::open_with_flags(&tmp, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("Open failed: {e}"))?;

    let mut stmt = conn
        .prepare(
            "SELECT url, title, last_visit_time FROM urls ORDER BY last_visit_time DESC LIMIT ?1",
        )
        .map_err(|e| format!("Query failed: {e}"))?;

    let mut out = Vec::new();
    let mut skipped = 0usize;
    let rows = stmt
        .query_map(rusqlite::params![limit as i64], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1).unwrap_or_default(),
                r.get::<_, i64>(2).unwrap_or(0),
            ))
        })
        .map_err(|e| format!("Map failed: {e}"))?;

    for row in rows.flatten() {
        if is_safe_navigation_uri(&row.0) {
            // Chrome epoch is microseconds since 1601-01-01; convert to Unix seconds.
            let unix_s = (row.2 / 1_000_000).saturating_sub(11_644_473_600).max(0);
            out.push((row.0, row.1, unix_s));
        } else {
            skipped += 1;
        }
    }
    drop(stmt);
    drop(conn);
    let _ = std::fs::remove_file(&tmp);
    Ok((out, skipped))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chromium_bookmarks_and_filters_unsafe_urls() {
        let json = r#"{
            "roots": {
                "bookmark_bar": {
                    "type": "folder",
                    "children": [
                        { "type": "url", "name": "GitHub", "url": "https://github.com" },
                        { "type": "url", "name": "Bad", "url": "javascript:void(0)" }
                    ]
                }
            }
        }"#;
        let (items, skipped) = parse_chromium_bookmarks_json(json);
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].0, "https://github.com");
        assert_eq!(skipped, 1);
    }
}
