use serde::{Deserialize, Serialize};

use crate::core::navigation::SearchEngine;
use crate::core::resource_manager::PerformanceProfile;
use crate::core::theme::{ThemeMode, ACCENT_PRESETS};

pub const SETTINGS_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum StartupBehavior {
    #[default]
    NewTab,
    Homepage,
    RestoreSession,
}

impl StartupBehavior {
    pub const ALL: [StartupBehavior; 3] = [
        StartupBehavior::NewTab,
        StartupBehavior::Homepage,
        StartupBehavior::RestoreSession,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NewTab => "Open New Tab",
            Self::Homepage => "Open Homepage",
            Self::RestoreSession => "Restore Previous Session",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub schema_version: u32,
    pub theme_mode: ThemeMode,
    pub accent_rgb: u32,
    pub search_engine: SearchEngine,
    pub startup_behavior: StartupBehavior,
    pub homepage: String,
    pub performance_profile: PerformanceProfile,
    pub suspend_background_tabs: bool,
    pub suspend_after_seconds: u64,
    pub site_exclusions: Vec<String>,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme_mode: ThemeMode::System,
            accent_rgb: ACCENT_PRESETS[0].rgb,
            search_engine: SearchEngine::DuckDuckGo,
            startup_behavior: StartupBehavior::NewTab,
            homepage: "https://duckduckgo.com".to_string(),
            performance_profile: PerformanceProfile::Balanced,
            suspend_background_tabs: true,
            suspend_after_seconds: PerformanceProfile::Balanced.default_sleep_seconds(),
            site_exclusions: Vec::new(),
        }
    }
}

impl BrowserSettings {
    pub fn migrate(mut self) -> Self {
        if self.schema_version == 0 {
            self.schema_version = SETTINGS_SCHEMA_VERSION;
        }
        if self.suspend_after_seconds < 30 {
            self.suspend_after_seconds = 30;
        }
        self
    }
}

/// Coalesces rapid settings edits before persisting to SQLite.
pub struct DebouncedSettings {
    pub current: BrowserSettings,
    dirty_since_ms: Option<u64>,
    debounce_ms: u64,
}

impl DebouncedSettings {
    pub fn new(initial: BrowserSettings, debounce_ms: u64) -> Self {
        Self {
            current: initial.migrate(),
            dirty_since_ms: None,
            debounce_ms,
        }
    }

    pub fn mark_dirty(&mut self, now_ms: u64) {
        self.dirty_since_ms = Some(now_ms);
    }

    #[cfg(test)]
    pub fn is_dirty(&self) -> bool {
        self.dirty_since_ms.is_some()
    }

    pub fn take_if_ready(&mut self, now_ms: u64, force: bool) -> Option<BrowserSettings> {
        let dirty_at = self.dirty_since_ms?;
        if force || now_ms.saturating_sub(dirty_at) >= self.debounce_ms {
            self.dirty_since_ms = None;
            Some(self.current.clone())
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debounces_and_flushes_settings() {
        let mut ds = DebouncedSettings::new(BrowserSettings::default(), 400);
        assert!(!ds.is_dirty());
        ds.mark_dirty(1000);
        assert!(ds.take_if_ready(1200, false).is_none());
        assert!(ds.take_if_ready(1450, false).is_some());
        assert!(!ds.is_dirty());
    }
}
