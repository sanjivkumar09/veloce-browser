use serde::{Deserialize, Serialize};

use crate::core::navigation::SearchEngine;
use crate::core::permissions::OriginPermissionRule;
use crate::core::resource_manager::PerformanceProfile;
use crate::core::shield::ShieldConfig;
use crate::core::shortcuts::ShortcutMap;
use crate::core::theme::{
    BackdropStyle, LightThemeVariant, MotionIntensity, NewTabStyle, ThemeMode, UiDensity,
    ACCENT_PRESETS,
};

pub const SETTINGS_SCHEMA_VERSION: u32 = 2;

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabLayoutMode {
    #[default]
    Horizontal,
    Vertical,
}

impl TabLayoutMode {
    pub const ALL: [TabLayoutMode; 2] = [Self::Horizontal, Self::Vertical];

    pub fn label(self) -> &'static str {
        match self {
            Self::Horizontal => "Horizontal",
            Self::Vertical => "Vertical",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum SidebarMode {
    #[default]
    Expanded,
    CompactIcons,
}

impl SidebarMode {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Expanded => "Expanded Titles",
            Self::CompactIcons => "Compact Icons",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewTabShortcut {
    #[serde(default)]
    pub id: u64,
    pub title: String,
    pub url: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum TabShape {
    #[default]
    Classic,
    Pill,
    Sharp,
}

impl TabShape {
    pub const ALL: [Self; 3] = [Self::Classic, Self::Pill, Self::Sharp];

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Pill => "Pill",
            Self::Sharp => "Sharp",
        }
    }

    pub fn radius_dp(self, vertical: bool) -> f32 {
        match (self, vertical) {
            (Self::Classic, false) => 8.0,
            (Self::Classic, true) => 7.0,
            (Self::Pill, false) => 15.0,
            (Self::Pill, true) => 14.0,
            (Self::Sharp, _) => 2.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BookmarksBarMode {
    Always,
    NewTabOnly,
    #[default]
    Never,
}

impl BookmarksBarMode {
    pub const ALL: [Self; 3] = [Self::Always, Self::NewTabOnly, Self::Never];

    pub fn label(self) -> &'static str {
        match self {
            Self::Always => "Always",
            Self::NewTabOnly => "New Tab Only",
            Self::Never => "Never",
        }
    }
}

pub const BUILTIN_WALLPAPERS: [(&str, &str); 5] = [
    ("builtin:stone", "Stone"),
    ("builtin:ocean", "Ocean"),
    ("builtin:forest", "Forest"),
    ("builtin:silk", "Silk"),
    ("builtin:dusk", "Dusk"),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NewTabConfig {
    pub show_brand: bool,
    pub show_clock: bool,
    pub show_shortcuts: bool,
    pub show_frequent: bool,
    pub style: NewTabStyle,
    pub background_rgb: Option<u32>,
    pub wallpaper_path: Option<String>,
    pub wallpaper_dim: f32,
    pub wallpaper_blur: f32,
    pub shortcuts: Vec<NewTabShortcut>,
    pub hidden_frequent: Vec<String>,
}

impl Default for NewTabConfig {
    fn default() -> Self {
        Self {
            show_brand: true,
            show_clock: true,
            show_shortcuts: true,
            show_frequent: true,
            style: NewTabStyle::Default,
            background_rgb: None,
            wallpaper_path: None,
            wallpaper_dim: 0.35,
            wallpaper_blur: 0.0,
            shortcuts: vec![
                NewTabShortcut {
                    id: 1,
                    title: "GitHub".to_string(),
                    url: "https://github.com".to_string(),
                },
                NewTabShortcut {
                    id: 2,
                    title: "Wikipedia".to_string(),
                    url: "https://www.wikipedia.org".to_string(),
                },
                NewTabShortcut {
                    id: 3,
                    title: "Google".to_string(),
                    url: "https://www.google.com".to_string(),
                },
                NewTabShortcut {
                    id: 4,
                    title: "Rust Docs".to_string(),
                    url: "https://doc.rust-lang.org".to_string(),
                },
            ],
            hidden_frequent: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub schema_version: u32,
    pub theme_mode: ThemeMode,
    pub light_variant: LightThemeVariant,
    pub accent_rgb: u32,
    pub density: UiDensity,
    pub motion_intensity: MotionIntensity,
    pub backdrop_style: BackdropStyle,
    pub tab_layout: TabLayoutMode,
    pub tab_shape: TabShape,
    pub sidebar_mode: SidebarMode,
    pub sidebar_width: i32,
    pub sidebar_visible: bool,
    pub show_bookmarks_bar: bool,
    pub bookmarks_bar_mode: BookmarksBarMode,
    pub show_bookmark_btn: bool,
    pub show_downloads_btn: bool,
    pub show_devtools_btn: bool,
    pub show_task_manager_btn: bool,
    pub show_profile_btn: bool,
    pub show_workspace_switcher: bool,
    pub search_engine: SearchEngine,
    pub startup_behavior: StartupBehavior,
    pub homepage: String,
    pub performance_profile: PerformanceProfile,
    pub suspend_background_tabs: bool,
    pub auto_discard_suspended_tabs: bool,
    pub suspend_after_seconds: u64,
    pub site_exclusions: Vec<String>,
    pub download_dir: Option<String>,
    pub ask_where_to_save: bool,
    pub history_retention_days: u32,
    pub password_autosave_enabled: bool,
    pub general_autofill_enabled: bool,
    pub shield: ShieldConfig,
    pub site_permissions: Vec<OriginPermissionRule>,
    pub new_tab: NewTabConfig,
    pub shortcuts: ShortcutMap,
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme_mode: ThemeMode::System,
            light_variant: LightThemeVariant::Ivory,
            accent_rgb: ACCENT_PRESETS[0].rgb,
            density: UiDensity::Comfortable,
            motion_intensity: MotionIntensity::Full,
            backdrop_style: BackdropStyle::Solid,
            tab_layout: TabLayoutMode::Horizontal,
            tab_shape: TabShape::Classic,
            sidebar_mode: SidebarMode::Expanded,
            sidebar_width: 236,
            sidebar_visible: true,
            show_bookmarks_bar: false,
            bookmarks_bar_mode: BookmarksBarMode::Never,
            show_bookmark_btn: true,
            show_downloads_btn: true,
            show_devtools_btn: false,
            show_task_manager_btn: false,
            show_profile_btn: true,
            show_workspace_switcher: false,
            search_engine: SearchEngine::Google,
            startup_behavior: StartupBehavior::NewTab,
            homepage: "https://www.google.com".to_string(),
            performance_profile: PerformanceProfile::Balanced,
            suspend_background_tabs: true,
            auto_discard_suspended_tabs: false,
            suspend_after_seconds: PerformanceProfile::Balanced.default_sleep_seconds(),
            site_exclusions: Vec::new(),
            download_dir: None,
            ask_where_to_save: false,
            history_retention_days: 90,
            password_autosave_enabled: false,
            general_autofill_enabled: false,
            shield: ShieldConfig::default(),
            site_permissions: Vec::new(),
            new_tab: NewTabConfig::default(),
            shortcuts: ShortcutMap::default(),
        }
    }
}

impl BrowserSettings {
    pub fn effective_bookmarks_bar_visible(&self, is_new_tab: bool) -> bool {
        match self.bookmarks_bar_mode {
            BookmarksBarMode::Always => true,
            BookmarksBarMode::NewTabOnly => is_new_tab,
            BookmarksBarMode::Never => self.show_bookmarks_bar,
        }
    }

    pub fn migrate(mut self) -> Self {
        if self.schema_version < SETTINGS_SCHEMA_VERSION {
            self.schema_version = SETTINGS_SCHEMA_VERSION;
        }
        let mut next_id = self
            .new_tab
            .shortcuts
            .iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0)
            + 1;
        for s in &mut self.new_tab.shortcuts {
            if s.id == 0 {
                s.id = next_id;
                next_id += 1;
            }
            if s.url.trim().eq_ignore_ascii_case("https://duckduckgo.com")
                || s.url.trim().eq_ignore_ascii_case("https://duckduckgo.com/")
            {
                s.title = "Google".to_string();
                s.url = "https://www.google.com".to_string();
            }
        }
        if self.suspend_after_seconds < 30 {
            self.suspend_after_seconds = 30;
        }
        self.sidebar_width = self.sidebar_width.clamp(160, 400);
        self
    }

    pub fn reset_toolbar_defaults(&mut self) {
        self.show_bookmark_btn = true;
        self.show_downloads_btn = true;
        self.show_devtools_btn = true;
        self.show_task_manager_btn = true;
        self.show_profile_btn = true;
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
