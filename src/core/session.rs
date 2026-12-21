use serde::{Deserialize, Serialize};

use crate::core::tab::TabManager;
use crate::core::workspace::{TabGroup, TabGroupId, Workspace, WorkspaceId};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTab {
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub pinned: bool,
    #[serde(default = "default_ws")]
    pub workspace_id: WorkspaceId,
    #[serde(default)]
    pub group_id: Option<TabGroupId>,
}

fn default_ws() -> WorkspaceId {
    WorkspaceId(1)
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct SessionSnapshot {
    pub active_index: usize,
    pub active_workspace_id: Option<WorkspaceId>,
    pub workspaces: Vec<Workspace>,
    pub groups: Vec<TabGroup>,
    pub tabs: Vec<SessionTab>,
    #[serde(default)]
    pub window_bounds: Option<[i32; 4]>,
}

impl SessionSnapshot {
    pub fn from_tab_manager(mgr: &TabManager) -> Self {
        let tabs = mgr
            .tabs()
            .iter()
            .map(|t| SessionTab {
                title: t.title.clone(),
                url: t.url.clone(),
                pinned: t.pinned,
                workspace_id: t.workspace_id,
                group_id: t.group_id,
            })
            .collect();
        Self {
            active_index: mgr.active_index().unwrap_or(0),
            active_workspace_id: Some(mgr.active_workspace_id()),
            workspaces: mgr.workspaces().to_vec(),
            groups: mgr.groups().to_vec(),
            tabs,
            window_bounds: None,
        }
    }
}
