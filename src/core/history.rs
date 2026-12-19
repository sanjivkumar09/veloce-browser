use serde::{Deserialize, Serialize};
use url::Url;

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub visited_at_epoch_s: i64,
}

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkEntry {
    pub id: i64,
    pub url: String,
    pub title: String,
    pub created_at_epoch_s: i64,
}

/// Strips query parameters and fragments before writing any URL to diagnostic logs.
#[allow(dead_code)]
pub fn redact_url_for_diagnostics(raw: &str) -> String {
    if let Ok(mut parsed) = Url::parse(raw) {
        parsed.set_query(None);
        parsed.set_fragment(None);
        let _ = parsed.set_username("");
        let _ = parsed.set_password(None);
        parsed.to_string()
    } else {
        "<invalid-url>".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_sensitive_url_parts() {
        let clean =
            redact_url_for_diagnostics("https://user:secret@example.com/auth?token=abc#frag");
        assert_eq!(clean, "https://example.com/auth");
    }
}
