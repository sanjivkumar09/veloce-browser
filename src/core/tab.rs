use serde::{Deserialize, Serialize};

use crate::core::workspace::{TabGroup, TabGroupId, Workspace, WorkspaceId};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum SplitOrientation {
    #[default]
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct SplitViewState {
    pub primary_id: TabId,
    pub secondary_id: TabId,
    pub orientation: SplitOrientation,
    pub ratio: f32,
    pub active_is_secondary: bool,
}

pub type RectTuple = (i32, i32, i32, i32);

pub fn split_rect_pair(
    area: RectTuple,
    orientation: SplitOrientation,
    ratio: f32,
    gap: i32,
) -> (RectTuple, RectTuple) {
    let (l, t, r, b) = area;
    let ratio = ratio.clamp(0.2, 0.8);
    match orientation {
        SplitOrientation::Vertical => {
            let w = (r - l - gap).max(2);
            let left_w = ((w as f32) * ratio).round() as i32;
            ((l, t, l + left_w, b), (l + left_w + gap, t, r, b))
        }
        SplitOrientation::Horizontal => {
            let h = (b - t - gap).max(2);
            let top_h = ((h as f32) * ratio).round() as i32;
            ((l, t, r, t + top_h), (l, t + top_h + gap, r, b))
        }
    }
}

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
    pub workspace_id: WorkspaceId,
}

#[derive(Debug, Clone)]
pub struct TabRecord {
    pub id: TabId,
    pub title: String,
    pub url: String,
    pub state: TabLifecycleState,
    pub pinned: bool,
    pub workspace_id: WorkspaceId,
    pub group_id: Option<TabGroupId>,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    pub is_loading: bool,
    pub is_crashed: bool,
    pub is_audible: bool,
    pub active_downloads: u32,
    pub has_unsaved_input: bool,
    pub has_active_call_or_capture: bool,
    pub user_protected: bool,
    pub current_nav_id: u64,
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
            pinned: false,
            workspace_id: WorkspaceId(1),
            group_id: None,
            can_go_back: false,
            can_go_forward: false,
            is_loading: false,
            is_crashed: false,
            is_audible: false,
            active_downloads: 0,
            has_unsaved_input: false,
            has_active_call_or_capture: false,
            user_protected: false,
            current_nav_id: 0,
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
    next_ws_id: u64,
    next_group_id: u64,
    tabs: Vec<TabRecord>,
    active_index: Option<usize>,
    closed_stack: Vec<ClosedTabSnapshot>,
    workspaces: Vec<Workspace>,
    active_workspace_id: WorkspaceId,
    groups: Vec<TabGroup>,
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
            next_ws_id: 2,
            next_group_id: 1,
            tabs: Vec::new(),
            active_index: None,
            closed_stack: Vec::new(),
            workspaces: vec![Workspace::default()],
            active_workspace_id: WorkspaceId(1),
            groups: Vec::new(),
        }
    }

    pub fn tabs(&self) -> &[TabRecord] {
        &self.tabs
    }

    pub fn workspaces(&self) -> &[Workspace] {
        &self.workspaces
    }

    pub fn active_workspace_id(&self) -> WorkspaceId {
        self.active_workspace_id
    }

    pub fn groups(&self) -> &[TabGroup] {
        &self.groups
    }

    pub fn group(&self, id: TabGroupId) -> Option<&TabGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    /// Indices into `self.tabs` belonging to the active workspace (pinned tabs first).
    pub fn workspace_tab_indices(&self) -> Vec<usize> {
        let mut pinned = Vec::new();
        let mut regular = Vec::new();
        for (i, t) in self.tabs.iter().enumerate() {
            if t.workspace_id == self.active_workspace_id {
                if t.pinned {
                    pinned.push(i);
                } else {
                    regular.push(i);
                }
            }
        }
        pinned.extend(regular);
        pinned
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
        record.workspace_id = self.active_workspace_id;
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
        self.active_workspace_id = tab.workspace_id;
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
        let vis = self.workspace_tab_indices();
        if vis.is_empty() {
            return None;
        }
        let pos = self
            .active_index
            .and_then(|a| vis.iter().position(|&i| i == a))
            .map(|p| (p + 1) % vis.len())
            .unwrap_or(0);
        self.switch_to(vis[pos], now_ms)
    }

    pub fn prev_tab(&mut self, now_ms: u64) -> Option<TabId> {
        let vis = self.workspace_tab_indices();
        if vis.is_empty() {
            return None;
        }
        let pos = self
            .active_index
            .and_then(|a| vis.iter().position(|&i| i == a))
            .map(|p| if p == 0 { vis.len() - 1 } else { p - 1 })
            .unwrap_or(0);
        self.switch_to(vis[pos], now_ms)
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
                workspace_id: removed.workspace_id,
            });
        }

        if self.tabs.is_empty() {
            self.active_index = None;
        } else if let Some(active) = self.active_index {
            let new_active = if active == index {
                let ws_tabs = self.workspace_tab_indices();
                ws_tabs
                    .first()
                    .copied()
                    .unwrap_or_else(|| index.min(self.tabs.len() - 1))
            } else if active > index {
                active - 1
            } else {
                active
            };
            self.active_index = Some(new_active);
            self.tabs[new_active].state = TabLifecycleState::Active;
            self.tabs[new_active].last_active_ms = now_ms;
        }

        self.cleanup_empty_groups();
        Some(removed)
    }

    pub fn reopen_closed_tab(&mut self, now_ms: u64) -> Option<TabId> {
        let snapshot = self.closed_stack.pop()?;
        self.active_workspace_id = snapshot.workspace_id;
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

    pub fn toggle_pin_tab(&mut self, id: TabId) -> bool {
        if let Some(t) = self.get_mut(id) {
            t.pinned = !t.pinned;
            return t.pinned;
        }
        false
    }

    pub fn create_workspace(&mut self, name: String, icon: String, color_rgb: u32) -> WorkspaceId {
        let id = WorkspaceId(self.next_ws_id);
        self.next_ws_id += 1;
        self.workspaces.push(Workspace {
            id,
            name,
            icon,
            color_rgb,
        });
        id
    }

    #[allow(dead_code)]
    pub fn rename_workspace(&mut self, id: WorkspaceId, new_name: String) -> bool {
        if let Some(ws) = self.workspaces.iter_mut().find(|w| w.id == id) {
            ws.name = new_name;
            return true;
        }
        false
    }

    #[allow(dead_code)]
    pub fn delete_workspace(&mut self, id: WorkspaceId) -> bool {
        if self.workspaces.len() <= 1 || id == WorkspaceId(1) {
            return false;
        }
        for t in &mut self.tabs {
            if t.workspace_id == id {
                t.workspace_id = WorkspaceId(1);
                t.group_id = None;
            }
        }
        self.groups.retain(|g| g.workspace_id != id);
        self.workspaces.retain(|w| w.id != id);
        if self.active_workspace_id == id {
            self.active_workspace_id = WorkspaceId(1);
        }
        true
    }

    pub fn switch_workspace(&mut self, id: WorkspaceId, now_ms: u64) -> Option<TabId> {
        if !self.workspaces.iter().any(|w| w.id == id) {
            return None;
        }
        self.active_workspace_id = id;
        let vis = self.workspace_tab_indices();
        if let Some(&first_idx) = vis.first() {
            self.switch_to(first_idx, now_ms)
        } else {
            Some(self.open_tab("about:blank".to_string(), true, now_ms))
        }
    }

    #[allow(dead_code)]
    pub fn move_tab_to_workspace(&mut self, tab_id: TabId, ws_id: WorkspaceId) -> bool {
        if !self.workspaces.iter().any(|w| w.id == ws_id) {
            return false;
        }
        if let Some(t) = self.get_mut(tab_id) {
            t.workspace_id = ws_id;
            t.group_id = None;
            return true;
        }
        false
    }

    pub fn create_group(&mut self, label: String, color_rgb: u32) -> TabGroupId {
        let id = TabGroupId(self.next_group_id);
        self.next_group_id += 1;
        self.groups.push(TabGroup {
            id,
            workspace_id: self.active_workspace_id,
            label,
            color_rgb,
            collapsed: false,
        });
        id
    }

    pub fn toggle_group_collapsed(&mut self, id: TabGroupId) -> bool {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.collapsed = !g.collapsed;
            return g.collapsed;
        }
        false
    }

    pub fn move_tab_to_group(&mut self, tab_id: TabId, group_id: Option<TabGroupId>) -> bool {
        let ok = if let Some(t) = self.get_mut(tab_id) {
            t.group_id = group_id;
            true
        } else {
            false
        };
        if ok {
            self.cleanup_empty_groups();
        }
        ok
    }

    pub fn cleanup_empty_groups(&mut self) {
        self.groups
            .retain(|g| self.tabs.iter().any(|t| t.group_id == Some(g.id)));
    }

    pub fn rename_group(&mut self, id: TabGroupId, label: String) -> bool {
        let trimmed = label.trim();
        if trimmed.is_empty() {
            return false;
        }
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.label = trimmed.to_string();
            return true;
        }
        false
    }

    pub fn set_group_color(&mut self, id: TabGroupId, color_rgb: u32) -> bool {
        if let Some(g) = self.groups.iter_mut().find(|g| g.id == id) {
            g.color_rgb = color_rgb;
            return true;
        }
        false
    }

    pub fn ungroup(&mut self, id: TabGroupId) {
        for t in &mut self.tabs {
            if t.group_id == Some(id) {
                t.group_id = None;
            }
        }
        self.groups.retain(|g| g.id != id);
    }

    pub fn group_tab_ids(&self, id: TabGroupId) -> Vec<TabId> {
        self.tabs
            .iter()
            .filter(|t| t.group_id == Some(id))
            .map(|t| t.id)
            .collect()
    }

    pub fn move_group_step(&mut self, id: TabGroupId, forward: bool) -> bool {
        let active_id = self
            .active_index
            .and_then(|i| self.tabs.get(i).map(|t| t.id));
        let indices: Vec<usize> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| t.group_id == Some(id))
            .map(|(i, _)| i)
            .collect();
        if indices.is_empty() {
            return false;
        }
        if forward {
            let last = *indices.last().unwrap();
            if last + 1 >= self.tabs.len() {
                return false;
            }
            let next_tab = self.tabs.remove(last + 1);
            self.tabs.insert(indices[0], next_tab);
        } else {
            let first = indices[0];
            if first == 0 {
                return false;
            }
            let prev_tab = self.tabs.remove(first - 1);
            let insert_at = indices.last().unwrap();
            self.tabs.insert(*insert_at, prev_tab);
        }
        if let Some(aid) = active_id {
            self.active_index = self.index_of(aid);
        }
        true
    }

    pub fn set_workspace_color(&mut self, id: WorkspaceId, color_rgb: u32) -> bool {
        if let Some(w) = self.workspaces.iter_mut().find(|w| w.id == id) {
            w.color_rgb = color_rgb;
            return true;
        }
        false
    }

    pub fn restore_workspaces_and_groups(
        &mut self,
        workspaces: Vec<Workspace>,
        groups: Vec<TabGroup>,
        active_ws: Option<WorkspaceId>,
    ) {
        if !workspaces.is_empty() {
            let max_ws = workspaces.iter().map(|w| w.id.0).max().unwrap_or(1);
            self.next_ws_id = max_ws + 1;
            self.workspaces = workspaces;
        }
        if !groups.is_empty() {
            let max_g = groups.iter().map(|g| g.id.0).max().unwrap_or(0);
            self.next_group_id = max_g + 1;
            self.groups = groups;
        }
        if let Some(ws) = active_ws {
            if self.workspaces.iter().any(|w| w.id == ws) {
                self.active_workspace_id = ws;
            }
        }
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
    fn workspaces_groups_and_pinned_tabs() {
        let mut mgr = TabManager::new();
        let t1 = mgr.open_tab("https://a.example".into(), true, 10);
        let t2 = mgr.open_tab("https://b.example".into(), true, 20);
        assert!(mgr.toggle_pin_tab(t2));
        let vis = mgr.workspace_tab_indices();
        assert_eq!(mgr.tabs()[vis[0]].id, t2);

        let g1 = mgr.create_group("Docs".into(), 0x0D9488);
        assert!(mgr.move_tab_to_group(t1, Some(g1)));
        assert!(mgr.toggle_group_collapsed(g1));

        let ws2 = mgr.create_workspace("Work".into(), "⚡".into(), 0xD97706);
        assert!(mgr.move_tab_to_workspace(t1, ws2));
        mgr.switch_workspace(ws2, 30);
        assert_eq!(mgr.active_workspace_id(), ws2);
        assert_eq!(mgr.workspace_tab_indices().len(), 1);
        assert!(mgr.delete_workspace(ws2));
        assert_eq!(mgr.active_workspace_id(), WorkspaceId(1));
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
