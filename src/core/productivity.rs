#![allow(dead_code)]
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct SidebarToolEntry {
    pub id: String,
    pub label: String,
    pub url: String,
    pub pinned: bool,
}

#[allow(dead_code)]
pub fn default_sidebar_tools() -> Vec<SidebarToolEntry> {
    vec![
        SidebarToolEntry {
            id: "whatsapp".into(),
            label: "WhatsApp".into(),
            url: "https://web.whatsapp.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "gmail".into(),
            label: "Gmail".into(),
            url: "https://mail.google.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "calendar".into(),
            label: "Google Calendar".into(),
            url: "https://calendar.google.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "chatgpt".into(),
            label: "ChatGPT".into(),
            url: "https://chatgpt.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "gemini".into(),
            label: "Gemini".into(),
            url: "https://gemini.google.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "copilot".into(),
            label: "Copilot".into(),
            url: "https://copilot.microsoft.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "youtube".into(),
            label: "YouTube".into(),
            url: "https://www.youtube.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "drive".into(),
            label: "Google Drive".into(),
            url: "https://drive.google.com".into(),
            pinned: false,
        },
        SidebarToolEntry {
            id: "bookmarks".into(),
            label: "Bookmarks".into(),
            url: "veloce://bookmarks".into(),
            pinned: true,
        },
        SidebarToolEntry {
            id: "downloads".into(),
            label: "Downloads".into(),
            url: "veloce://downloads".into(),
            pinned: true,
        },
        SidebarToolEntry {
            id: "history".into(),
            label: "History".into(),
            url: "veloce://history".into(),
            pinned: true,
        },
    ]
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[allow(dead_code)]
pub struct LocalNote {
    pub id: u64,
    pub title: String,
    pub body: String,
    pub source_url: Option<String>,
    pub pinned: bool,
    pub updated_at_epoch_s: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct FocusSessionState {
    pub active: bool,
    pub paused: bool,
    pub duration_secs: u64,
    pub remaining_secs: u64,
    pub allowlist: Vec<String>,
    pub blocklist: Vec<String>,
    pub completed_sessions: u32,
}

impl FocusSessionState {
    pub fn start(&mut self, duration_mins: u64) {
        self.active = true;
        self.paused = false;
        self.duration_secs = duration_mins.saturating_mul(60).max(60);
        self.remaining_secs = self.duration_secs;
    }

    pub fn is_url_blocked(&self, url: &str) -> bool {
        if !self.active {
            return false;
        }
        let low = url.to_ascii_lowercase();
        if self
            .allowlist
            .iter()
            .any(|a| !a.is_empty() && low.contains(&a.to_ascii_lowercase()))
        {
            return false;
        }
        self.blocklist
            .iter()
            .any(|b| !b.is_empty() && low.contains(&b.to_ascii_lowercase()))
    }
}

/// Evaluates simple arithmetic expressions (`+`, `-`, `*`, `/`, `%`) for the built-in calculator.
pub fn eval_calculator_expr(expr: &str) -> Option<f64> {
    let clean: String = expr.chars().filter(|c| !c.is_whitespace()).collect();
    if clean.is_empty() {
        return None;
    }
    if let Some((op, pos)) = find_last_op(&clean, &['+', '-']) {
        let l = eval_calculator_expr(&clean[..pos])?;
        let r = eval_calculator_expr(&clean[pos + 1..])?;
        return Some(if op == '+' { l + r } else { l - r });
    }
    if let Some((op, pos)) = find_last_op(&clean, &['*', '/', '%']) {
        let l = eval_calculator_expr(&clean[..pos])?;
        let r = eval_calculator_expr(&clean[pos + 1..])?;
        return match op {
            '*' => Some(l * r),
            '/' if r.abs() > f64::EPSILON => Some(l / r),
            '%' if r.abs() > f64::EPSILON => Some(l % r),
            _ => None,
        };
    }
    clean.parse::<f64>().ok()
}

fn find_last_op(s: &str, ops: &[char]) -> Option<(char, usize)> {
    for (i, ch) in s.char_indices().rev() {
        if i > 0 && ops.contains(&ch) {
            return Some((ch, i));
        }
    }
    None
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[allow(dead_code)]
pub struct OllamaConfig {
    pub enabled: bool,
    pub endpoint: String,
    pub model: String,
}

impl Default for OllamaConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            endpoint: "http://127.0.0.1:11434".to_string(),
            model: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SignedUpdateManifest {
    pub version: String,
    pub sha256: String,
    pub download_url: String,
    pub release_notes: String,
}

/// Validates semver upgrade (blocks downgrades) and HTTPS URL before any update download.
pub fn validate_update_manifest(
    current_version: &str,
    manifest: &SignedUpdateManifest,
) -> Result<bool, String> {
    if !manifest.download_url.starts_with("https://") {
        return Err("Update URL must use HTTPS".to_string());
    }
    if manifest.sha256.len() != 64 || !manifest.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err("Invalid SHA-256 digest in update manifest".to_string());
    }
    let parse_ver = |v: &str| -> Option<(u32, u32, u32)> {
        let mut parts = v.trim_start_matches('v').split('.');
        Some((
            parts.next()?.parse().ok()?,
            parts.next().unwrap_or("0").parse().ok()?,
            parts.next().unwrap_or("0").parse().ok()?,
        ))
    };
    let cur = parse_ver(current_version).ok_or_else(|| "Invalid current version".to_string())?;
    let next =
        parse_ver(&manifest.version).ok_or_else(|| "Invalid manifest version".to_string())?;
    if next < cur {
        return Err("Downgrade blocked by update policy".to_string());
    }
    Ok(next > cur)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_mode_and_calculator() {
        let mut focus = FocusSessionState::default();
        focus.blocklist.push("youtube.com".into());
        focus.allowlist.push("docs.youtube.com".into());
        focus.start(25);
        assert!(focus.is_url_blocked("https://www.youtube.com/watch?v=1"));
        assert!(!focus.is_url_blocked("https://docs.youtube.com/api"));

        assert_eq!(eval_calculator_expr("12 + 8 * 2"), Some(28.0));
        assert_eq!(eval_calculator_expr("100 / 4"), Some(25.0));
        assert_eq!(eval_calculator_expr("10 / 0"), None);
    }

    #[test]
    fn update_manifest_prevents_downgrade_and_http() {
        let good = SignedUpdateManifest {
            version: "0.7.0".into(),
            sha256: "a".repeat(64),
            download_url: "https://example.com/Veloce-Setup-x64.exe".into(),
            release_notes: "Notes".into(),
        };
        assert_eq!(validate_update_manifest("0.6.0", &good), Ok(true));

        let downgrade = SignedUpdateManifest {
            version: "0.5.0".into(),
            ..good.clone()
        };
        assert!(validate_update_manifest("0.6.0", &downgrade).is_err());

        let insecure = SignedUpdateManifest {
            download_url: "http://example.com/setup.exe".into(),
            ..good
        };
        assert!(validate_update_manifest("0.6.0", &insecure).is_err());
    }
}
