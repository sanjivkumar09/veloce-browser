use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabLifecycleState {
    Unloaded,
    Loading,
    Active,
    Background,
    Suspended,
    Discarded,
    Restoring,
    Closed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ClosedTabSnapshot {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone)]
pub struct TabRecord {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub state: TabLifecycleState,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub is_crashed: bool,
    pub is_audible: bool,
    pub active_downloads: u32,
    pub has_unsaved_input: bool,
    pub has_active_call_or_capture: bool,
    pub user_protected: bool,
    pub last_active_ms: u64,
}

impl TabRecord {
    pub fn new(id: TabId, url: String, now_ms: u64) -> Self {
        Self {
            id,
            title: if url == "about:blank" {
                "New Tab".to_string()
            } else {
                url.clone()
            },
            url,
            state: TabLifecycleState::Unloaded,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            is_crashed: false,
            is_audible: false,
            active_downloads: 0,
            has_unsaved_input: false,
            has_active_call_or_capture: false,
            user_protected: false,
            last_active_ms: now_ms,
        }
    }

    pub fn domain(&self) -> String {
        url::Url::parse(&self.url)
            .ok()
            .and_then(|u| u.host_str().map(str::to_string))
            .unwrap_or_else(|| {
                if self.url == "about:blank" {
                    "about:blank".to_string()
                } else {
                    "-".to_string()
                }
            })
    }

    pub fn state_label(&self) -> &'static str {
        match self.state {
            TabLifecycleState::Unloaded => "Unloaded",
            TabLifecycleState::Loading => "Loading",
            TabLifecycleState::Active => "Active",
            TabLifecycleState::Background => "Background",
            TabLifecycleState::Suspended => "Suspended",
            TabLifecycleState::Discarded => "Discarded",
            TabLifecycleState::Restoring => "Restoring",
            TabLifecycleState::Closed => "Closed",
        }
    }

    /// Returns true only when it is provably safe to suspend this background tab.
    #[cfg(test)]
    pub fn is_eligible_for_suspension(&self, now_ms: u64, idle_threshold_ms: u64) -> bool {
        if self.state != TabLifecycleState::Background {
            return false;
        }
        if self.is_loading
            || self.is_crashed
            || self.is_audible
            || self.active_downloads > 0
            || self.has_unsaved_input
            || self.has_active_call_or_capture
        {
            return false;
        }
        now_ms.saturating_sub(self.last_active_ms) >= idle_threshold_ms
    }
}

const MAX_CLOSED_TABS: usize = 25;

pub struct TabManager {
    next_id: u64,
    tabs: Vec<TabRecord>,
    active_index: Option<usize>,
    closed_stack: Vec<ClosedTabSnapshot>,
}

impl Default for TabManager {
    fn default() -> Self {
        Self::new()
    }
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            tabs: Vec::new(),
            active_index: None,
            closed_stack: Vec::new(),
        }
    }

    pub fn tabs(&self) -> &[TabRecord] {
        &self.tabs
    }

    pub fn active_index(&self) -> Option<usize> {
        self.active_index
    }

    pub fn active_tab(&self) -> Option<&TabRecord> {
        self.active_index.and_then(|i| self.tabs.get(i))
    }

    pub fn active_tab_mut(&mut self) -> Option<&mut TabRecord> {
        self.active_index.and_then(|i| self.tabs.get_mut(i))
    }

    pub fn get_mut(&mut self, id: TabId) -> Option<&mut TabRecord> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn get(&self, id: TabId) -> Option<&TabRecord> {
        self.tabs.iter().find(|t| t.id == id)
    }

    pub fn index_of(&self, id: TabId) -> Option<usize> {
        self.tabs.iter().position(|t| t.id == id)
    }

    pub fn open_tab(&mut self, url: String, activate: bool, now_ms: u64) -> TabId {
        let id = TabId(self.next_id);
        self.next_id += 1;
        let mut record = TabRecord::new(id, url, now_ms);
        if activate {
            if let Some(prev_idx) = self.active_index {
                if let Some(prev) = self.tabs.get_mut(prev_idx) {
                    if prev.state == TabLifecycleState::Active {
                        prev.state = TabLifecycleState::Background;
                        prev.last_active_ms = now_ms;
                    }
                }
            }
            record.state = TabLifecycleState::Active;
            self.tabs.push(record);
            self.active_index = Some(self.tabs.len() - 1);
        } else {
            self.tabs.push(record);
        }
        id
    }

    pub fn switch_to(&mut self, index: usize, now_ms: u64) -> Option<TabId> {
        if index >= self.tabs.len() {
            return None;
        }
        if let Some(prev_idx) = self.active_index {
            if prev_idx != index {
                if let Some(prev) = self.tabs.get_mut(prev_idx) {
                    if prev.state == TabLifecycleState::Active {
                        prev.state = TabLifecycleState::Background;
                        prev.last_active_ms = now_ms;
                    }
                }
            }
        }
        self.active_index = Some(index);
        let tab = &mut self.tabs[index];
        tab.state = match tab.state {
            TabLifecycleState::Suspended | TabLifecycleState::Discarded => {
                TabLifecycleState::Restoring
            }
            _ => TabLifecycleState::Active,
        };
        tab.last_active_ms = now_ms;
        Some(tab.id)
    }

    pub fn next_tab(&mut self, now_ms: u64) -> Option<TabId> {
        if self.tabs.is_empty() {
            return None;
        }
        let next = match self.active_index {
            Some(i) => (i + 1) % self.tabs.len(),
            None => 0,
        };
        self.switch_to(next, now_ms)
    }

    pub fn prev_tab(&mut self, now_ms: u64) -> Option<TabId> {
        if self.tabs.is_empty() {
            return None;
        }
        let prev = match self.active_index {
            Some(0) | None => self.tabs.len() - 1,
            Some(i) => i - 1,
        };
        self.switch_to(prev, now_ms)
    }

    pub fn close_tab(&mut self, index: usize, now_ms: u64) -> Option<TabRecord> {
        if index >= self.tabs.len() {
            return None;
        }
        let mut removed = self.tabs.remove(index);
        removed.state = TabLifecycleState::Closed;

        if !removed.url.is_empty() && removed.url != "about:blank" {
            if self.closed_stack.len() >= MAX_CLOSED_TABS {
                self.closed_stack.remove(0);
            }
            self.closed_stack.push(ClosedTabSnapshot {
                title: removed.title.clone(),
                url: removed.url.clone(),
            });
        }

        if self.tabs.is_empty() {
            self.active_index = None;
        } else if let Some(active) = self.active_index {
            let new_active = if active == index {
                index.min(self.tabs.len() - 1)
            } else if active > index {
                active - 1
            } else {
                active
            };
            self.active_index = Some(new_active);
            self.tabs[new_active].state = TabLifecycleState::Active;
            self.tabs[new_active].last_active_ms = now_ms;
        }

        Some(removed)
    }

    pub fn reopen_closed_tab(&mut self, now_ms: u64) -> Option<TabId> {
        let snapshot = self.closed_stack.pop()?;
        let id = self.open_tab(snapshot.url, true, now_ms);
        if let Some(tab) = self.get_mut(id) {
            tab.title = snapshot.title;
        }
        Some(id)
    }

    pub fn reorder_tab(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let active_id = self.active_tab().map(|t| t.id);
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if let Some(id) = active_id {
            self.active_index = self.index_of(id);
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn open_switch_reorder_and_reopen_tabs() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://example.com".into(), true, 100);
        let t2 = mgr.open_tab("https://rust-lang.org".into(), true, 200);
        assert_eq!(mgr.active_tab().unwrap().id, t2);
        assert_eq!(mgr.get(t1).unwrap().state, TabLifecycleState::Background);

        assert!(mgr.reorder_tab(1, 0));
        assert_eq!(mgr.active_index(), Some(0));
        assert_eq!(mgr.tabs()[0].id, t2);

        let closed = mgr.close_tab(0, 300).unwrap();
        assert_eq!(closed.state, TabLifecycleState::Closed);
        assert_eq!(mgr.active_tab().unwrap().id, t1);

        let reopened = mgr.reopen_closed_tab(400).unwrap();
        assert_eq!(mgr.get(reopened).unwrap().url, "https://rust-lang.org");
    }

    #[test]
    fn suspension_blocks_unsafe_tabs() {
        let mut tab = TabRecord::new(TabId(1), "https://meet.example.com".into(), 1_000);
        tab.state = TabLifecycleState::Background;
        assert!(tab.is_eligible_for_suspension(301_000, 300_000));

        tab.is_audible = true;
        assert!(!tab.is_eligible_for_suspension(301_000, 300_000));
        tab.is_audible = false;

        tab.active_downloads = 1;
        assert!(!tab.is_eligible_for_suspension(301_000, 300_000));
        tab.active_downloads = 0;

        tab.has_unsaved_input = true;
        assert!(!tab.is_eligible_for_suspension(301_000, 300_000));
    }
}
