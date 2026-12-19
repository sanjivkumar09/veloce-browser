use serde::{Deserialize, Serialize};

use crate::core::navigation::is_safe_navigation_uri;

#[allow(dead_code)]
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkFolder {
    pub id: i64,
    pub parent_id: Option<i64>,
    pub name: String,
    pub sort_order: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BookmarkItem {
    pub id: i64,
    pub folder_id: Option<i64>,
    pub url: String,
    pub title: String,
    pub created_at_epoch_s: i64,
}

/// Exports bookmarks as a standard Netscape Bookmark HTML file.
pub fn export_netscape_html(bookmarks: &[BookmarkItem]) -> String {
    let mut out = String::from(
        "<!DOCTYPE NETSCAPE-Bookmark-file-1>\n\
         <META HTTP-EQUIV=\"Content-Type\" CONTENT=\"text/html; charset=UTF-8\">\n\
         <TITLE>Veloce Bookmarks</TITLE>\n\
         <H1>Bookmarks</H1>\n\
         <DL><p>\n",
    );
    for bm in bookmarks {
        if !is_safe_navigation_uri(&bm.url) {
            continue;
        }
        let esc_url = html_escape(&bm.url);
        let esc_title = html_escape(if bm.title.is_empty() {
            &bm.url
        } else {
            &bm.title
        });
        out.push_str(&format!(
            "    <DT><A HREF=\"{esc_url}\" ADD_DATE=\"{}\">{esc_title}</A>\n",
            bm.created_at_epoch_s
        ));
    }
    out.push_str("</DL><p>\n");
    out
}

/// Parses a standard Netscape Bookmark HTML file, rejecting unsafe URI schemes.
pub fn parse_netscape_html(html: &str) -> (Vec<(String, String)>, usize) {
    let mut imported = Vec::new();
    let mut skipped_unsafe = 0usize;

    for line in html.lines() {
        let lower = line.to_ascii_lowercase();
        let Some(href_pos) = lower.find("href=\"") else {
            continue;
        };
        let rest = &line[href_pos + 6..];
        let Some(end_quote) = rest.find('"') else {
            continue;
        };
        let url = rest[..end_quote].trim().to_string();
        if !is_safe_navigation_uri(&url) {
            skipped_unsafe += 1;
            continue;
        }
        let title = if let Some(gt) = rest[end_quote..].find('>') {
            let after_gt = &rest[end_quote + gt + 1..];
            if let Some(lt) = after_gt.find('<') {
                after_gt[..lt].trim().to_string()
            } else {
                url.clone()
            }
        } else {
            url.clone()
        };
        imported.push((url, title));
    }

    (imported, skipped_unsafe)
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_netscape_html_and_blocks_unsafe_uris() {
        let items = vec![BookmarkItem {
            id: 1,
            folder_id: None,
            url: "https://rust-lang.org".into(),
            title: "Rust".into(),
            created_at_epoch_s: 1700000000,
        }];
        let html = export_netscape_html(&items);
        let injected = format!("{html}<DT><A HREF=\"javascript:alert(1)\">XSS</A>\n");
        let (parsed, skipped) = parse_netscape_html(&injected);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].0, "https://rust-lang.org");
        assert_eq!(parsed[0].1, "Rust");
        assert_eq!(skipped, 1);
    }
}
