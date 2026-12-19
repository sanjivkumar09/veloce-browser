use serde::{Deserialize, Serialize};

use crate::core::tab::TabManager;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionTab {
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct SessionSnapshot {
    pub active_index: usize,
    pub tabs: Vec<SessionTab>,
}

impl SessionSnapshot {
    pub fn from_tab_manager(mgr: &TabManager) -> Self {
        let tabs = mgr
            .tabs()
            .iter()
            .map(|t| SessionTab {
                title: t.title.clone(),
                url: t.url.clone(),
            })
            .collect();
        Self {
            active_index: mgr.active_index().unwrap_or(0),
            tabs,
        }
    }
}
