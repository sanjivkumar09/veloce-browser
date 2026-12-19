use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct WorkspaceId(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TabGroupId(pub u64);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: WorkspaceId,
    pub name: String,
    pub icon: String,
    pub color_rgb: u32,
}

impl Default for Workspace {
    fn default() -> Self {
        Self {
            id: WorkspaceId(1),
            name: "Personal".to_string(),
            icon: "◈".to_string(),
            color_rgb: 0x2563EB,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TabGroup {
    pub id: TabGroupId,
    pub workspace_id: WorkspaceId,
    pub label: String,
    pub color_rgb: u32,
    pub collapsed: bool,
}

pub const WORKSPACE_ICONS: [&str; 5] = ["◈", "⚡", "⌘", "★", "◉"];
