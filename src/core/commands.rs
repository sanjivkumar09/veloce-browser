use crate::core::tab::{TabLifecycleState, TabRecord};
use crate::core::workspace::Workspace;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteMode {
    CommandPalette,
    TabSearch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(dead_code)]
pub enum PaletteAction {
    RunCommand(&'static str),
    ActivateTab(usize),
    CloseTab(usize),
    SwitchWorkspace(u64),
    NavigateUrl(String),
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub struct PaletteItem {
    pub title: String,
    pub subtitle: String,
    pub shortcut: &'static str,
    pub category: &'static str,
    pub score: i32,
    pub action: PaletteAction,
    pub close_action: Option<PaletteAction>,
}

/// Case-insensitive fuzzy scorer: exact/substring matches score highest,
/// followed by ordered character subsequence matches.
pub fn fuzzy_score(query: &str, candidate: &str) -> Option<i32> {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return Some(100);
    }
    let c = candidate.to_ascii_lowercase();
    if c == q {
        return Some(1000);
    }
    if c.starts_with(&q) {
        return Some(800 - c.len() as i32);
    }
    if let Some(pos) = c.find(&q) {
        return Some(600 - pos as i32);
    }
    let mut qi = q.chars().peekable();
    let mut score = 200i32;
    let mut consecutive = 0i32;
    for ch in c.chars() {
        if qi.peek() == Some(&ch) {
            qi.next();
            consecutive += 1;
            score += 10 + consecutive * 5;
        } else {
            consecutive = 0;
        }
    }
    if qi.peek().is_none() {
        Some(score)
    } else {
        None
    }
}

pub fn build_palette_items(
    mode: PaletteMode,
    query: &str,
    tabs: &[TabRecord],
    workspaces: &[Workspace],
) -> Vec<PaletteItem> {
    let mut items = Vec::new();

    // Open Tabs
    for (i, t) in tabs.iter().enumerate() {
        let mut flags = Vec::new();
        if t.pinned {
            flags.push("Pinned");
        }
        if t.is_audible {
            flags.push("Audio");
        }
        if matches!(
            t.state,
            TabLifecycleState::Suspended | TabLifecycleState::Discarded
        ) {
            flags.push("Sleeping");
        }
        let domain = t.domain();
        let subtitle = if flags.is_empty() {
            domain
        } else {
            format!("{domain} • {}", flags.join(" · "))
        };
        let hay = format!("{} {} {}", t.title, t.url, subtitle);
        if let Some(sc) = fuzzy_score(query, &hay) {
            items.push(PaletteItem {
                title: if t.title.is_empty() {
                    t.url.clone()
                } else {
                    t.title.clone()
                },
                subtitle,
                shortcut: "",
                category: "Open Tab",
                score: if mode == PaletteMode::TabSearch {
                    sc + 200
                } else {
                    sc
                },
                action: PaletteAction::ActivateTab(i),
                close_action: Some(PaletteAction::CloseTab(i)),
            });
        }
    }

    if mode == PaletteMode::CommandPalette {
        const COMMANDS: [(&str, &str, &str, &str); 18] = [
            ("new_tab", "New Tab", "Ctrl+T", "Tabs"),
            ("new_window", "New Window", "Ctrl+N", "Window"),
            (
                "new_private",
                "New Private Window",
                "Ctrl+Shift+N",
                "Window",
            ),
            ("close_duplicates", "Close Duplicate Tabs", "", "Tabs"),
            ("open_settings", "Open Settings", "Ctrl+,", "Browser"),
            ("open_downloads", "Open Downloads", "Ctrl+J", "Library"),
            ("open_history", "Open History", "Ctrl+H", "Library"),
            (
                "open_bookmarks",
                "Open Bookmarks",
                "Ctrl+Shift+O",
                "Library",
            ),
            (
                "open_task_manager",
                "Open Task Manager",
                "Shift+Esc",
                "Tools",
            ),
            (
                "open_performance",
                "Open Performance Dashboard",
                "",
                "Tools",
            ),
            ("toggle_reader", "Toggle Reader Mode", "F9", "Tools"),
            ("toggle_sidebar", "Toggle Sidebar", "Ctrl+Shift+B", "View"),
            ("toggle_fullscreen", "Toggle Fullscreen", "F11", "View"),
            ("mute_audible", "Mute All Audible Tabs", "", "Audio"),
            ("create_workspace", "Create Workspace", "", "Workspaces"),
            ("cycle_theme", "Cycle Theme", "", "Appearance"),
            ("import_data", "Import Browser Data...", "", "Profiles"),
            (
                "battery_saver",
                "Enable Ultra Saver Mode",
                "",
                "Performance",
            ),
        ];
        for (id, title, shortcut, cat) in COMMANDS {
            if let Some(sc) = fuzzy_score(query, &format!("{title} {cat}")) {
                items.push(PaletteItem {
                    title: title.to_string(),
                    subtitle: cat.to_string(),
                    shortcut,
                    category: "Command",
                    score: sc + 50,
                    action: PaletteAction::RunCommand(id),
                    close_action: None,
                });
            }
        }
        for ws in workspaces {
            let lbl = format!("Switch Workspace: {} {}", ws.icon, ws.name);
            if let Some(sc) = fuzzy_score(query, &lbl) {
                items.push(PaletteItem {
                    title: lbl,
                    subtitle: "Workspace".to_string(),
                    shortcut: "",
                    category: "Workspace",
                    score: sc,
                    action: PaletteAction::SwitchWorkspace(ws.id.0),
                    close_action: None,
                });
            }
        }
    }

    items.sort_by_key(|a| std::cmp::Reverse(a.score));
    items.truncate(12);
    items
}

/// Returns indices (descending order) of duplicate tabs safe to close (preserving the
/// first occurrence and never closing active, pinned, or protected tabs).
pub fn find_safe_duplicate_tab_indices(
    tabs: &[TabRecord],
    active_idx: Option<usize>,
) -> Vec<usize> {
    let mut seen = std::collections::HashSet::new();
    let mut to_close = Vec::new();
    for (i, t) in tabs.iter().enumerate() {
        if t.url.is_empty() {
            continue;
        }
        if !seen.insert(t.url.clone()) {
            let protected = Some(i) == active_idx
                || t.pinned
                || t.has_unsaved_input
                || t.active_downloads > 0
                || t.has_active_call_or_capture
                || t.user_protected;
            if !protected {
                to_close.push(i);
            }
        }
    }
    to_close.sort_unstable_by(|a, b| b.cmp(a));
    to_close
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tab::TabId;

    #[test]
    fn fuzzy_scoring_and_command_palette_search() {
        assert!(fuzzy_score("set", "Open Settings").unwrap() > 0);
        assert!(fuzzy_score("otm", "Open Task Manager").is_some());
        assert!(fuzzy_score("zzzz", "Open Settings").is_none());

        let tabs = vec![TabRecord::new(TabId(1), "https://github.com".into(), 0)];
        let items = build_palette_items(PaletteMode::CommandPalette, "git", &tabs, &[]);
        assert!(items
            .iter()
            .any(|i| matches!(i.action, PaletteAction::ActivateTab(0))));
    }

    #[test]
    fn duplicate_tab_detector_preserves_protected_tabs() {
        let mut t1 = TabRecord::new(TabId(1), "https://example.com".into(), 0);
        let t2 = TabRecord::new(TabId(2), "https://example.com".into(), 0);
        let mut t3 = TabRecord::new(TabId(3), "https://example.com".into(), 0);
        t3.has_unsaved_input = true;
        t1.pinned = true;
        let close = find_safe_duplicate_tab_indices(&[t1, t2, t3], Some(0));
        assert_eq!(close, vec![1]);
    }
}
