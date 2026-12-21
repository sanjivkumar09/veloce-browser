use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SearchEngine {
    #[default]
    Google,
    DuckDuckGo,
    Bing,
    Brave,
    Startpage,
}

impl SearchEngine {
    pub const ALL: [SearchEngine; 5] = [
        SearchEngine::Google,
        SearchEngine::DuckDuckGo,
        SearchEngine::Bing,
        SearchEngine::Brave,
        SearchEngine::Startpage,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::DuckDuckGo => "DuckDuckGo",
            Self::Google => "Google",
            Self::Bing => "Bing",
            Self::Brave => "Brave Search",
            Self::Startpage => "Startpage",
        }
    }

    pub fn search_url(self, query: &str) -> String {
        let encoded = percent_encode_query(query);
        match self {
            Self::DuckDuckGo => format!("https://duckduckgo.com/?q={encoded}"),
            Self::Google => format!("https://www.google.com/search?q={encoded}"),
            Self::Bing => format!("https://www.bing.com/search?q={encoded}"),
            Self::Brave => format!("https://search.brave.com/search?q={encoded}"),
            Self::Startpage => format!("https://www.startpage.com/do/search?q={encoded}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NavigationTarget {
    Url(String),
    Search { query: String, url: String },
    Blocked { reason: String },
}

const BLOCKED_SCHEMES: &[&str] = &[
    "javascript",
    "vbscript",
    "data",
    "file",
    "ms-msdt",
    "search-ms",
    "shell",
    "ftp",
];

/// Validates whether a URI is safe to navigate to inside WebView2.
pub fn is_safe_navigation_uri(raw: &str) -> bool {
    let trimmed = raw.trim();
    if trimmed.eq_ignore_ascii_case("about:blank") {
        return true;
    }
    let Ok(parsed) = Url::parse(trimmed) else {
        return false;
    };
    matches!(parsed.scheme(), "https" | "http" | "blob")
}

/// Resolves user omnibox input into a validated URL, a search query, or a blocked notice.
pub fn resolve_omnibox_input(raw: &str, engine: SearchEngine) -> NavigationTarget {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return NavigationTarget::Blocked {
            reason: "Empty input".to_string(),
        };
    }

    if trimmed.eq_ignore_ascii_case("about:blank") {
        return NavigationTarget::Url("about:blank".to_string());
    }

    // Check explicit scheme first.
    if let Some((scheme, _)) = trimmed.split_once(':') {
        let lower_scheme = scheme.to_ascii_lowercase();
        if !trimmed.contains(' ')
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '+' || c == '-' || c == '.')
        {
            if BLOCKED_SCHEMES.contains(&lower_scheme.as_str()) {
                return NavigationTarget::Blocked {
                    reason: format!("Blocked unsafe URI scheme: {lower_scheme}:"),
                };
            }
            if lower_scheme == "http" || lower_scheme == "https" {
                return match Url::parse(trimmed) {
                    Ok(u) if u.has_host() => NavigationTarget::Url(u.to_string()),
                    _ => NavigationTarget::Blocked {
                        reason: "Invalid URL".to_string(),
                    },
                };
            }
            // Allow localhost:PORT without http:// prefix (e.g. "localhost:8080")
            if lower_scheme.eq_ignore_ascii_case("localhost") {
                let candidate = format!("http://{trimmed}");
                if let Ok(u) = Url::parse(&candidate) {
                    if u.has_host() {
                        return NavigationTarget::Url(u.to_string());
                    }
                }
            }
        }
    }

    // Heuristic: single token with a dot or localhost -> treat as URL.
    if !trimmed.contains(char::is_whitespace) && looks_like_host(trimmed) {
        let scheme = if trimmed.starts_with("localhost")
            || trimmed.starts_with("127.0.0.1")
            || trimmed.starts_with("[::1]")
        {
            "http"
        } else {
            "https"
        };
        let candidate = format!("{scheme}://{trimmed}");
        if let Ok(u) = Url::parse(&candidate) {
            if u.has_host() {
                return NavigationTarget::Url(u.to_string());
            }
        }
    }

    NavigationTarget::Search {
        query: trimmed.to_string(),
        url: engine.search_url(trimmed),
    }
}

fn looks_like_host(s: &str) -> bool {
    let host_part = s.split('/').next().unwrap_or(s);
    let host_no_port = host_part.split(':').next().unwrap_or(host_part);
    if host_no_port.eq_ignore_ascii_case("localhost") {
        return true;
    }
    if let Some((left, right)) = host_no_port.rsplit_once('.') {
        return !left.is_empty()
            && right.len() >= 2
            && right.chars().all(|c| c.is_ascii_alphanumeric());
    }
    false
}

fn percent_encode_query(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for byte in input.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(*byte as char);
            }
            b' ' => out.push('+'),
            _ => {
                out.push('%');
                out.push_str(&format!("{:02X}", byte));
            }
        }
    }
    out
}

/// Returns `true` only when sending a search query to an online suggestion provider
/// is safe: non-private mode, user-enabled, >= 2 chars, and not a URL/IP/sensitive string.
pub fn should_fetch_online_suggestions(query: &str, is_private: bool, enabled: bool) -> bool {
    if is_private || !enabled {
        return false;
    }
    let t = query.trim();
    if t.len() < 2 || t.len() > 120 {
        return false;
    }
    let low = t.to_ascii_lowercase();
    !(low.starts_with("http://")
        || low.starts_with("https://")
        || low.starts_with("veloce://")
        || low.starts_with("about:")
        || low.starts_with("localhost")
        || low.contains('@')
        || (!t.contains(' ') && t.contains('.')))
}

/// Strips common tracking query parameters (`utm_*`, `fbclid`, `gclid`) when copying a clean URL.
pub fn clean_url_for_copy(raw: &str) -> String {
    let Ok(mut u) = url::Url::parse(raw) else {
        return raw.to_string();
    };
    if u.query().is_none() {
        return raw.to_string();
    }
    let kept: Vec<(String, String)> = u
        .query_pairs()
        .filter(|(k, _)| {
            let kl = k.to_ascii_lowercase();
            !kl.starts_with("utm_") && kl != "fbclid" && kl != "gclid"
        })
        .map(|(k, v)| (k.into_owned(), v.into_owned()))
        .collect();
    if kept.is_empty() {
        u.set_query(None);
    } else {
        u.query_pairs_mut().clear().extend_pairs(kept);
    }
    u.to_string()
}

/// Matches built-in `veloce://` pages for omnibox suggestions.
pub fn internal_page_suggestions(query: &str) -> Vec<(&'static str, &'static str)> {
    const PAGES: [(&str, &str); 8] = [
        ("Veloce Settings", "veloce://settings"),
        ("Performance Dashboard", "veloce://performance"),
        ("Downloads Library", "veloce://downloads"),
        ("Browsing History", "veloce://history"),
        ("Bookmarks Manager", "veloce://bookmarks"),
        ("Profiles & Sync", "veloce://profiles"),
        ("Welcome & Browser Import", "veloce://welcome"),
        ("New Tab", "veloce://newtab"),
    ];
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    PAGES
        .iter()
        .filter(|&&(title, url)| {
            title.to_ascii_lowercase().contains(&q) || url.to_ascii_lowercase().contains(&q)
        })
        .copied()
        .take(3)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_valid_https_url() {
        assert_eq!(
            resolve_omnibox_input("https://example.com/path?a=1", SearchEngine::DuckDuckGo),
            NavigationTarget::Url("https://example.com/path?a=1".to_string())
        );
    }

    #[test]
    fn resolves_bare_domain_to_https() {
        assert_eq!(
            resolve_omnibox_input("rust-lang.org", SearchEngine::DuckDuckGo),
            NavigationTarget::Url("https://rust-lang.org/".to_string())
        );
    }

    #[test]
    fn resolves_localhost_with_port_to_http() {
        assert_eq!(
            resolve_omnibox_input("localhost:3000", SearchEngine::DuckDuckGo),
            NavigationTarget::Url("http://localhost:3000/".to_string())
        );
    }

    #[test]
    fn resolves_search_query() {
        assert_eq!(
            resolve_omnibox_input("rust win32 webview2", SearchEngine::DuckDuckGo),
            NavigationTarget::Search {
                query: "rust win32 webview2".to_string(),
                url: "https://duckduckgo.com/?q=rust+win32+webview2".to_string(),
            }
        );
    }

    #[test]
    fn default_search_engine_is_google() {
        assert_eq!(SearchEngine::default(), SearchEngine::Google);
        assert_eq!(
            resolve_omnibox_input("rust win32 webview2", SearchEngine::default()),
            NavigationTarget::Search {
                query: "rust win32 webview2".to_string(),
                url: "https://www.google.com/search?q=rust+win32+webview2".to_string(),
            }
        );
    }

    #[test]
    fn blocks_unsafe_schemes() {
        assert!(matches!(
            resolve_omnibox_input("javascript:alert(1)", SearchEngine::Google),
            NavigationTarget::Blocked { .. }
        ));
        assert!(matches!(
            resolve_omnibox_input("file:///C:/Windows/System32", SearchEngine::Google),
            NavigationTarget::Blocked { .. }
        ));
        assert!(!is_safe_navigation_uri("javascript:alert(1)"));
        assert!(is_safe_navigation_uri("https://example.com"));
        assert!(is_safe_navigation_uri("about:blank"));
    }

    #[test]
    fn online_suggestions_guard_and_clean_url() {
        assert!(!should_fetch_online_suggestions("a", false, true));
        assert!(!should_fetch_online_suggestions("rust lang", true, true));
        assert!(!should_fetch_online_suggestions("rust lang", false, false));
        assert!(!should_fetch_online_suggestions(
            "https://example.com",
            false,
            true
        ));
        assert!(!should_fetch_online_suggestions(
            "user@example.com",
            false,
            true
        ));
        assert!(should_fetch_online_suggestions("rust lang", false, true));

        assert_eq!(
            clean_url_for_copy("https://example.com/post?id=42&utm_source=x&fbclid=y"),
            "https://example.com/post?id=42"
        );
        assert_eq!(
            clean_url_for_copy("https://example.com/post?utm_medium=social"),
            "https://example.com/post"
        );
        assert!(!internal_page_suggestions("set").is_empty());
    }
}
