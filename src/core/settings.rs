use serde::{Deserialize, Serialize};

use crate::core::navigation::SearchEngine;
use crate::core::permissions::OriginPermissionRule;
use crate::core::resource_manager::PerformanceProfile;
use crate::core::shield::ShieldConfig;
use crate::core::shortcuts::ShortcutMap;
use crate::core::theme::{
    BackdropStyle, CustomTheme, LightThemeVariant, MotionIntensity, NewTabStyle, ThemeMode,
    UiDensity, VeloceThemePreset, ACCENT_PRESETS,
};

pub const SETTINGS_SCHEMA_VERSION: u32 = 3;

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

pub const BUILTIN_WALLPAPERS: [(&str, &str); 6] = [
    ("builtin:champagne", "Champagne"),
    ("builtin:stone", "Stone"),
    ("builtin:ocean", "Ocean"),
    ("builtin:forest", "Forest"),
    ("builtin:silk", "Silk"),
    ("builtin:dusk", "Dusk"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum WallpaperFit {
    #[default]
    Fill,
    Fit,
    Stretch,
    Center,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NtpLayoutPreset {
    #[default]
    Signature,
    Minimal,
    Classic,
    Focus,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum OmniboxStylePreset {
    #[default]
    Capsule,
    Rounded,
    Classic,
    Compact,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ShortcutShape {
    #[default]
    Circle,
    RoundedSquare,
    Minimal,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct NewTabConfig {
    pub show_brand: bool,
    pub show_clock: bool,
    pub show_date: bool,
    pub clock_24h: bool,
    pub show_shortcuts: bool,
    pub show_frequent: bool,
    pub show_recent: bool,
    pub shortcut_size_dp: u16,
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
            show_date: true,
            clock_24h: true,
            show_shortcuts: true,
            show_frequent: true,
            show_recent: true,
            shortcut_size_dp: 54,
            style: NewTabStyle::Default,
            background_rgb: None,
            wallpaper_path: Some("builtin:champagne".to_string()),
            wallpaper_dim: 0.0,
            wallpaper_blur: 0.0,
            shortcuts: Vec::new(),
            hidden_frequent: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct BrowserSettings {
    pub schema_version: u32,
    pub theme_mode: ThemeMode,
    #[serde(default)]
    pub theme_preset: Option<VeloceThemePreset>,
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
    #[serde(default)]
    pub userscripts: Vec<UserScript>,
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default = "default_true")]
    pub online_search_suggestions: bool,
    #[serde(default)]
    pub custom_theme_id: Option<String>,
    #[serde(default)]
    pub custom_themes: Vec<CustomTheme>,
    #[serde(default)]
    pub favorite_themes: Vec<VeloceThemePreset>,
    #[serde(default)]
    pub recent_accents: Vec<u32>,
    #[serde(default)]
    pub wallpaper_brightness: i8,
    #[serde(default)]
    pub wallpaper_contrast: i8,
    #[serde(default)]
    pub wallpaper_saturation: i8,
    #[serde(default)]
    pub wallpaper_fit: WallpaperFit,
    #[serde(default)]
    pub ntp_layout: NtpLayoutPreset,
    #[serde(default)]
    pub omnibox_style: OmniboxStylePreset,
    #[serde(default)]
    pub shortcut_shape: ShortcutShape,
    #[serde(default = "default_shortcut_size")]
    pub shortcut_size_dp: i32,
    #[serde(default)]
    pub clock_24h: bool,
    #[serde(default = "default_true")]
    pub show_home_btn: bool,
    #[serde(default)]
    pub show_greeting: bool,
}

fn default_shortcut_size() -> i32 {
    44
}

impl BrowserSettings {
    /// Reset all appearance preferences to defaults while preserving user-created
    /// custom themes, homepage shortcuts, and hidden-frequent entries.
    pub fn reset_appearance_preserving_user_data(&mut self) {
        let def = Self::default();
        let saved_custom_themes = std::mem::take(&mut self.custom_themes);
        let saved_shortcuts = std::mem::take(&mut self.new_tab.shortcuts);
        let saved_hidden = std::mem::take(&mut self.new_tab.hidden_frequent);

        self.theme_mode = def.theme_mode;
        self.theme_preset = def.theme_preset;
        self.custom_theme_id = None;
        self.light_variant = def.light_variant;
        self.accent_rgb = def.accent_rgb;
        self.density = def.density;
        self.motion_intensity = def.motion_intensity;
        self.backdrop_style = def.backdrop_style;
        self.tab_layout = def.tab_layout;
        self.tab_shape = def.tab_shape;
        self.omnibox_style = def.omnibox_style;
        self.ntp_layout = def.ntp_layout;
        self.shortcut_shape = def.shortcut_shape;
        self.shortcut_size_dp = def.shortcut_size_dp;
        self.wallpaper_brightness = def.wallpaper_brightness;
        self.wallpaper_contrast = def.wallpaper_contrast;
        self.wallpaper_saturation = def.wallpaper_saturation;
        self.wallpaper_fit = def.wallpaper_fit;
        self.clock_24h = def.clock_24h;
        self.show_greeting = def.show_greeting;
        self.show_home_btn = def.show_home_btn;
        self.show_bookmarks_bar = def.show_bookmarks_bar;
        self.new_tab = def.new_tab;
        self.custom_themes = saved_custom_themes;
        self.new_tab.shortcuts = saved_shortcuts;
        self.new_tab.hidden_frequent = saved_hidden;
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct UserScript {
    pub name: String,
    pub match_pattern: String,
    pub code: String,
    #[serde(default = "default_true")]
    pub enabled: bool,
}

fn default_true() -> bool {
    true
}

impl UserScript {
    pub fn matches_url(&self, url: &str) -> bool {
        if !self.enabled {
            return false;
        }
        let pat = self.match_pattern.trim();
        if pat.is_empty() {
            return false;
        }
        if pat == "*" || pat == "<all_urls>" {
            return url.starts_with("http://") || url.starts_with("https://");
        }
        let u_low = url.to_ascii_lowercase();
        let p_low = pat.to_ascii_lowercase();
        if let Some(suffix) = p_low.strip_prefix("*.") {
            if let Ok(parsed) = url::Url::parse(&u_low) {
                if let Some(host) = parsed.host_str() {
                    return host == suffix || host.ends_with(&format!(".{suffix}"));
                }
            }
            return false;
        }
        u_low.contains(&p_low)
    }
}

impl Default for BrowserSettings {
    fn default() -> Self {
        Self {
            schema_version: SETTINGS_SCHEMA_VERSION,
            theme_mode: ThemeMode::System,
            theme_preset: None,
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
            userscripts: Vec::new(),
            onboarding_completed: false,
            online_search_suggestions: true,
            custom_theme_id: None,
            custom_themes: Vec::new(),
            favorite_themes: Vec::new(),
            recent_accents: Vec::new(),
            wallpaper_brightness: 0,
            wallpaper_contrast: 0,
            wallpaper_saturation: 0,
            wallpaper_fit: WallpaperFit::Fill,
            ntp_layout: NtpLayoutPreset::Signature,
            omnibox_style: OmniboxStylePreset::Capsule,
            shortcut_shape: ShortcutShape::Circle,
            shortcut_size_dp: 44,
            clock_24h: false,
            show_home_btn: true,
            show_greeting: false,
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
        if self.schema_version < 3 && self.new_tab.wallpaper_path.is_none() {
            self.new_tab.wallpaper_path = Some("builtin:champagne".to_string());
            self.new_tab.wallpaper_dim = 0.0;
        }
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

    #[test]
    fn userscript_url_matching() {
        let all = UserScript {
            name: "All".into(),
            match_pattern: "*".into(),
            code: "1".into(),
            enabled: true,
        };
        assert!(all.matches_url("https://example.com/page"));
        assert!(!all.matches_url("veloce://newtab"));

        let sub = UserScript {
            name: "Sub".into(),
            match_pattern: "*.github.com".into(),
            code: "1".into(),
            enabled: true,
        };
        assert!(sub.matches_url("https://gist.github.com/test"));
        assert!(sub.matches_url("https://github.com/"));
        assert!(!sub.matches_url("https://example.com/github.com"));
    }

    #[test]
    fn reset_appearance_preserves_custom_themes_and_shortcuts() {
        let mut s = BrowserSettings {
            theme_preset: Some(VeloceThemePreset::Rosewood),
            custom_theme_id: Some("ct-1".to_string()),
            ntp_layout: NtpLayoutPreset::Focus,
            shortcut_shape: ShortcutShape::RoundedSquare,
            wallpaper_brightness: 15,
            show_greeting: true,
            ..Default::default()
        };
        s.custom_themes.push(CustomTheme {
            id: "ct-1".to_string(),
            name: "My Theme".to_string(),
            is_dark: true,
            accent_rgb: 0xAABBCC,
            window_bg_rgb: 0x101014,
            toolbar_bg_rgb: 0x18181E,
        });
        s.new_tab.shortcuts.push(NewTabShortcut {
            id: 1,
            title: "Example".to_string(),
            url: "https://example.com".to_string(),
        });

        s.reset_appearance_preserving_user_data();

        let def = BrowserSettings::default();
        assert_eq!(s.theme_preset, def.theme_preset);
        assert_eq!(s.custom_theme_id, None);
        assert_eq!(s.ntp_layout, def.ntp_layout);
        assert_eq!(s.shortcut_shape, def.shortcut_shape);
        assert_eq!(s.wallpaper_brightness, 0);
        assert!(!s.show_greeting);
        assert_eq!(s.custom_themes.len(), 1);
        assert_eq!(s.new_tab.shortcuts.len(), 1);
    }
}
