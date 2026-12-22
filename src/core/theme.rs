use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VeloceThemePreset {
    ChampagneNoir,
    Porcelain,
    MidnightSapphire,
    Titanium,
    Emerald,
    Rosewood,
    Arctic,
    Sandstone,
    LavenderMist,
    Carbon,
    Ocean,
    Velvet,
}

impl VeloceThemePreset {
    pub const ALL: [Self; 12] = [
        Self::ChampagneNoir,
        Self::Porcelain,
        Self::MidnightSapphire,
        Self::Titanium,
        Self::Emerald,
        Self::Rosewood,
        Self::Arctic,
        Self::Sandstone,
        Self::LavenderMist,
        Self::Carbon,
        Self::Ocean,
        Self::Velvet,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::ChampagneNoir => "Champagne Noir",
            Self::Porcelain => "Porcelain",
            Self::MidnightSapphire => "Midnight Sapphire",
            Self::Titanium => "Titanium",
            Self::Emerald => "Emerald",
            Self::Rosewood => "Rosewood",
            Self::Arctic => "Arctic",
            Self::Sandstone => "Sandstone",
            Self::LavenderMist => "Lavender Mist",
            Self::Carbon => "Carbon",
            Self::Ocean => "Ocean",
            Self::Velvet => "Velvet",
        }
    }

    #[allow(dead_code)]
    pub fn is_dark(self) -> bool {
        !matches!(
            self,
            Self::Porcelain | Self::Arctic | Self::Sandstone | Self::LavenderMist
        )
    }

    pub fn default_accent_rgb(self) -> u32 {
        match self {
            Self::ChampagneNoir => 0xB9A78F,
            Self::Porcelain => 0x7A7E87,
            Self::MidnightSapphire => 0x8BAAD9,
            Self::Titanium => 0x9CA3AF,
            Self::Emerald => 0xC8A96A,
            Self::Rosewood => 0xD69EA5,
            Self::Arctic => 0x5B84B1,
            Self::Sandstone => 0xA67C52,
            Self::LavenderMist => 0x8474A1,
            Self::Carbon => 0xA3A3A3,
            Self::Ocean => 0x4EA8B8,
            Self::Velvet => 0xD8B48A,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CustomTheme {
    pub id: String,
    pub name: String,
    pub is_dark: bool,
    pub window_bg_rgb: u32,
    pub toolbar_bg_rgb: u32,
    pub accent_rgb: u32,
}

impl CustomTheme {
    pub fn to_palette(&self) -> ThemePalette {
        let bdr = if self.is_dark { 0x3A3A40 } else { 0xD6D8DE };
        if self.is_dark {
            ThemePalette::tinted_dark(
                self.window_bg_rgb,
                self.toolbar_bg_rgb,
                bdr,
                self.accent_rgb,
            )
        } else {
            ThemePalette::tinted_light(
                self.window_bg_rgb,
                self.toolbar_bg_rgb,
                bdr,
                self.accent_rgb,
            )
        }
    }

    #[allow(dead_code)]
    pub fn validate_json(raw: &str) -> Result<Self, String> {
        let mut parsed: Self =
            serde_json::from_str(raw).map_err(|e| format!("Invalid theme JSON: {e}"))?;
        parsed.name = parsed.name.trim().chars().take(40).collect();
        if parsed.name.is_empty() {
            return Err("Custom theme name cannot be empty".into());
        }
        parsed.window_bg_rgb &= 0x00FF_FFFF;
        parsed.toolbar_bg_rgb &= 0x00FF_FFFF;
        parsed.accent_rgb &= 0x00FF_FFFF;
        Ok(parsed)
    }

    #[allow(dead_code)]
    pub fn export_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("Export failed: {e}"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    Compact,
    #[default]
    Comfortable,
}

impl UiDensity {
    pub const ALL: [UiDensity; 2] = [Self::Compact, Self::Comfortable];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Compact => "Compact",
            Self::Comfortable => "Comfortable",
        }
    }

    pub fn tab_strip_height_dp(self) -> i32 {
        match self {
            Self::Compact => 30,
            Self::Comfortable => 36,
        }
    }

    pub fn toolbar_height_dp(self) -> i32 {
        match self {
            Self::Compact => 36,
            Self::Comfortable => 42,
        }
    }

    pub fn font_size_dp(self) -> i32 {
        match self {
            Self::Compact => 12,
            Self::Comfortable => 13,
        }
    }

    pub fn corner_radius_dp(self) -> i32 {
        match self {
            Self::Compact => 5,
            Self::Comfortable => 7,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    System,
    #[serde(alias = "ivory")]
    Light,
    #[serde(alias = "graphite")]
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Ivory (Light)",
            Self::Dark => "Graphite (Dark)",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LightThemeVariant {
    #[default]
    Ivory,
    Porcelain,
}

impl LightThemeVariant {
    pub const ALL: [LightThemeVariant; 2] = [Self::Ivory, Self::Porcelain];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Ivory => "Ivory",
            Self::Porcelain => "Porcelain",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccentColor {
    pub name: &'static str,
    /// RGB hex (0x00RRGGBB)
    pub rgb: u32,
}

pub const ACCENT_PRESETS: [AccentColor; 5] = [
    AccentColor {
        name: "Champagne",
        rgb: 0xB69B78,
    },
    AccentColor {
        name: "Slate Blue",
        rgb: 0x2563EB,
    },
    AccentColor {
        name: "Sage",
        rgb: 0x4A7C6F,
    },
    AccentColor {
        name: "Burgundy",
        rgb: 0x9F3A4B,
    },
    AccentColor {
        name: "Lavender",
        rgb: 0x7C6B9E,
    },
];

/// Converts 0x00RRGGBB into Win32 COLORREF (0x00BBGGRR).
pub const fn rgb_to_colorref(rgb: u32) -> u32 {
    let r = (rgb >> 16) & 0xFF;
    let g = (rgb >> 8) & 0xFF;
    let b = rgb & 0xFF;
    (b << 16) | (g << 8) | r
}

/// Converts Win32 COLORREF (0x00BBGGRR) to `(r, g, b)` floats in `0.0..=1.0`.
pub const fn colorref_to_rgb(cr: u32) -> u32 {
    rgb_to_colorref(cr)
}

pub fn colorref_to_rgb_f32(cr: u32) -> (f32, f32, f32) {
    let r = (cr & 0xFF) as f32 / 255.0;
    let g = ((cr >> 8) & 0xFF) as f32 / 255.0;
    let b = ((cr >> 16) & 0xFF) as f32 / 255.0;
    (r, g, b)
}

/// Linearly interpolates two Win32 COLORREFs (`t` clamped to `0.0..=1.0`).
pub fn lerp_colorref(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ar = (a & 0xFF) as f32;
    let ag = ((a >> 8) & 0xFF) as f32;
    let ab = ((a >> 16) & 0xFF) as f32;
    let br = (b & 0xFF) as f32;
    let bg = ((b >> 8) & 0xFF) as f32;
    let bb = ((b >> 16) & 0xFF) as f32;
    let r = (ar + (br - ar) * t).round() as u32;
    let g = (ag + (bg - ag) * t).round() as u32;
    let bl = (ab + (bb - ab) * t).round() as u32;
    (bl << 16) | (g << 8) | r
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum MotionIntensity {
    #[default]
    Full,
    Reduced,
    Off,
}

impl MotionIntensity {
    pub const ALL: [MotionIntensity; 3] = [Self::Full, Self::Reduced, Self::Off];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Full => "Full Motion",
            Self::Reduced => "Reduced Motion",
            Self::Off => "Motion Off",
        }
    }

    /// Respects OS reduced-motion setting (`SPI_GETCLIENTAREAANIMATION`) when enabled.
    pub fn resolve_effective(self) -> Self {
        if self == Self::Off || !detect_windows_animations_enabled() {
            Self::Off
        } else {
            self
        }
    }

    pub fn duration_scale(self) -> f32 {
        match self.resolve_effective() {
            Self::Full => 1.0,
            Self::Reduced => 0.45,
            Self::Off => 0.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum BackdropStyle {
    #[default]
    Solid,
    Mica,
}

impl BackdropStyle {
    pub const ALL: [BackdropStyle; 2] = [Self::Solid, Self::Mica];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Solid => "Solid Surface",
            Self::Mica => "Mica Backdrop",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum NewTabStyle {
    #[default]
    Default,
    #[serde(alias = "aurora")]
    WarmStone,
    #[serde(alias = "dusk")]
    Silk,
    #[serde(alias = "slate")]
    MountainMist,
}

impl NewTabStyle {
    pub const ALL: [NewTabStyle; 4] = [
        Self::Default,
        Self::WarmStone,
        Self::Silk,
        Self::MountainMist,
    ];

    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Canvas",
            Self::WarmStone => "Warm Stone",
            Self::Silk => "Abstract Silk",
            Self::MountainMist => "Mountain Mist",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub is_private: bool,
    pub window_bg: u32,
    pub titlebar_bg: u32,
    pub tab_strip_bg: u32,
    pub tab_active_bg: u32,
    pub tab_inactive_bg: u32,
    pub tab_hover_bg: u32,
    pub toolbar_bg: u32,
    pub omnibox_bg: u32,
    pub omnibox_border: u32,
    pub input_bg: u32,
    pub input_border: u32,
    pub menu_bg: u32,
    pub menu_border: u32,
    pub menu_hover_bg: u32,
    pub page_bg: u32,
    pub card_bg: u32,
    pub dialog_bg: u32,
    pub text_primary: u32,
    pub text_muted: u32,
    pub text_disabled: u32,
    pub icon_primary: u32,
    pub icon_muted: u32,
    pub hover_bg: u32,
    pub pressed_bg: u32,
    pub selection_bg: u32,
    pub selection_text: u32,
    pub border: u32,
    pub border_subtle: u32,
    pub separator: u32,
    pub accent: u32,
    pub accent_hover: u32,
    pub accent_text: u32,
    pub danger: u32,
    pub success: u32,
    pub warning: u32,
    pub surface_elevated: u32,
    pub surface_subtle: u32,
    pub focus_ring: u32,
    pub ntp_bg_top: u32,
    pub ntp_bg_bottom: u32,
}

/// Authoritative ThemeManager resolving semantic design tokens for Light, Dark, System, and Private modes.
#[allow(dead_code)]
pub struct ThemeManager;

#[allow(dead_code)]
impl ThemeManager {
    pub fn resolve(mode: ThemeMode, accent_rgb: u32, is_private: bool) -> ThemePalette {
        ThemePalette::resolve_with_private(mode, accent_rgb, is_private)
    }

    /// Single authoritative theme resolver used by startup, `apply_settings_change`,
    /// `WM_SETTINGCHANGE`, and live Customization Studio previews.
    /// Precedence: Private Mode > Active Custom Theme > Theme Preset > ThemeMode + LightVariant.
    #[allow(clippy::too_many_arguments)]
    pub fn resolve_for_settings(
        mode: ThemeMode,
        light_variant: LightThemeVariant,
        preset: Option<VeloceThemePreset>,
        custom_theme_id: Option<&str>,
        custom_themes: &[CustomTheme],
        accent_rgb: u32,
        is_private: bool,
    ) -> ThemePalette {
        if is_private {
            return ThemePalette::resolve_with_private(mode, accent_rgb, true);
        }
        if let Some(cid) = custom_theme_id {
            if let Some(ct) = custom_themes.iter().find(|t| t.id == cid) {
                return ct.to_palette();
            }
        }
        if let Some(p) = preset {
            return ThemePalette::from_preset_with_accent(p, accent_rgb);
        }
        ThemePalette::resolve_with_variant(mode, light_variant, accent_rgb, false)
    }

    pub fn effective_is_dark(mode: ThemeMode, is_private: bool) -> bool {
        if is_private {
            return true;
        }
        match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => detect_windows_dark_mode(),
        }
    }
}

impl ThemePalette {
    #[allow(dead_code)]
    pub fn resolve(mode: ThemeMode, accent_rgb: u32) -> Self {
        Self::resolve_with_private(mode, accent_rgb, false)
    }

    pub fn from_preset(preset: VeloceThemePreset) -> Self {
        Self::from_preset_with_accent(preset, preset.default_accent_rgb())
    }

    pub fn from_preset_with_accent(preset: VeloceThemePreset, accent_rgb: u32) -> Self {
        let accent = if accent_rgb == 0 {
            preset.default_accent_rgb()
        } else {
            accent_rgb
        };
        match preset {
            VeloceThemePreset::ChampagneNoir => Self::from_dark_flag(true, accent),
            VeloceThemePreset::Porcelain => Self::porcelain(accent),
            VeloceThemePreset::MidnightSapphire => {
                Self::tinted_dark(0x0D1526, 0x152038, 0x263554, accent)
            }
            VeloceThemePreset::Titanium => Self::tinted_dark(0x1E2126, 0x282C33, 0x3A404A, accent),
            VeloceThemePreset::Emerald => Self::tinted_dark(0x0E1D18, 0x162B24, 0x254238, accent),
            VeloceThemePreset::Rosewood => Self::tinted_dark(0x1F1117, 0x2B1921, 0x442934, accent),
            VeloceThemePreset::Arctic => Self::tinted_light(0xEDF3F8, 0xF7FAFD, 0xD2DEE9, accent),
            VeloceThemePreset::Sandstone => {
                Self::tinted_light(0xEFE8DC, 0xF8F4EC, 0xDDD2C0, accent)
            }
            VeloceThemePreset::LavenderMist => {
                Self::tinted_light(0xEFEBF7, 0xF8F6FC, 0xD8D0E8, accent)
            }
            VeloceThemePreset::Carbon => Self::tinted_dark(0x171718, 0x222224, 0x353538, accent),
            VeloceThemePreset::Ocean => Self::tinted_dark(0x0B1B24, 0x122835, 0x214154, accent),
            VeloceThemePreset::Velvet => Self::tinted_dark(0x1B1224, 0x261A33, 0x3E2B52, accent),
        }
    }

    pub fn tinted_light(base_rgb: u32, elev_rgb: u32, border_rgb: u32, accent_rgb: u32) -> Self {
        let mut p = Self::porcelain(accent_rgb);
        let base = rgb_to_colorref(base_rgb);
        let elev = rgb_to_colorref(elev_rgb);
        let bdr = rgb_to_colorref(border_rgb);
        let hover = lerp_colorref(elev, rgb_to_colorref(0x000000), 0.05);
        let pressed = lerp_colorref(elev, rgb_to_colorref(0x000000), 0.10);
        p.window_bg = base;
        p.titlebar_bg = base;
        p.tab_strip_bg = base;
        p.tab_inactive_bg = base;
        p.tab_active_bg = elev;
        p.toolbar_bg = elev;
        p.tab_hover_bg = hover;
        p.hover_bg = hover;
        p.pressed_bg = pressed;
        p.omnibox_bg = hover;
        p.input_bg = elev;
        p.menu_bg = elev;
        p.card_bg = elev;
        p.dialog_bg = elev;
        p.surface_elevated = elev;
        p.surface_subtle = base;
        p.page_bg = base;
        p.omnibox_border = bdr;
        p.input_border = bdr;
        p.menu_border = bdr;
        p.border = bdr;
        p.border_subtle = bdr;
        p.ntp_bg_top = base;
        p.ntp_bg_bottom = elev;
        p
    }

    fn tinted_dark(base_rgb: u32, elev_rgb: u32, border_rgb: u32, accent_rgb: u32) -> Self {
        let mut p = Self::from_dark_flag(true, accent_rgb);
        let base = rgb_to_colorref(base_rgb);
        let elev = rgb_to_colorref(elev_rgb);
        let bdr = rgb_to_colorref(border_rgb);
        let hover = lerp_colorref(elev, rgb_to_colorref(0xFFFFFF), 0.08);
        let pressed = lerp_colorref(elev, rgb_to_colorref(0xFFFFFF), 0.14);
        p.window_bg = base;
        p.titlebar_bg = base;
        p.tab_strip_bg = base;
        p.tab_inactive_bg = base;
        p.tab_active_bg = elev;
        p.toolbar_bg = elev;
        p.tab_hover_bg = hover;
        p.hover_bg = hover;
        p.pressed_bg = pressed;
        p.omnibox_bg = hover;
        p.input_bg = hover;
        p.menu_bg = elev;
        p.card_bg = elev;
        p.dialog_bg = elev;
        p.surface_elevated = elev;
        p.surface_subtle = base;
        p.page_bg = base;
        p.omnibox_border = bdr;
        p.input_border = bdr;
        p.menu_border = bdr;
        p.border = bdr;
        p.border_subtle = bdr;
        p.ntp_bg_top = base;
        p.ntp_bg_bottom = elev;
        p
    }

    pub fn resolve_with_variant(
        mode: ThemeMode,
        light_variant: LightThemeVariant,
        accent_rgb: u32,
        is_private: bool,
    ) -> Self {
        if is_private {
            return Self::resolve_with_private(mode, accent_rgb, true);
        }
        let is_dark = match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => detect_windows_dark_mode(),
        };
        if !is_dark && light_variant == LightThemeVariant::Porcelain {
            return Self::porcelain(accent_rgb);
        }
        Self::from_dark_flag(is_dark, accent_rgb)
    }

    pub fn porcelain(accent_rgb: u32) -> Self {
        let accent = if accent_rgb == 0xB69B78 {
            rgb_to_colorref(0x2563EB)
        } else {
            rgb_to_colorref(accent_rgb)
        };
        let accent_hover = lerp_colorref(accent, rgb_to_colorref(0x000000), 0.12);
        Self {
            is_dark: false,
            is_private: false,
            window_bg: rgb_to_colorref(0xECEEF2),
            titlebar_bg: rgb_to_colorref(0xECEEF2),
            tab_strip_bg: rgb_to_colorref(0xECEEF2),
            tab_active_bg: rgb_to_colorref(0xFFFFFF),
            tab_inactive_bg: rgb_to_colorref(0xECEEF2),
            tab_hover_bg: rgb_to_colorref(0xE3E6EC),
            toolbar_bg: rgb_to_colorref(0xFFFFFF),
            omnibox_bg: rgb_to_colorref(0xF4F5F8),
            omnibox_border: rgb_to_colorref(0xD8DCE4),
            input_bg: rgb_to_colorref(0xF4F5F8),
            input_border: rgb_to_colorref(0xD8DCE4),
            menu_bg: rgb_to_colorref(0xFFFFFF),
            menu_border: rgb_to_colorref(0xD8DCE4),
            menu_hover_bg: rgb_to_colorref(0xF1F3F7),
            page_bg: rgb_to_colorref(0xF7F8FA),
            card_bg: rgb_to_colorref(0xFFFFFF),
            dialog_bg: rgb_to_colorref(0xFFFFFF),
            text_primary: rgb_to_colorref(0x16181D),
            text_muted: rgb_to_colorref(0x5F6673),
            text_disabled: rgb_to_colorref(0x9BA3B0),
            icon_primary: rgb_to_colorref(0x22262E),
            icon_muted: rgb_to_colorref(0x646C79),
            hover_bg: rgb_to_colorref(0xEBEEF4),
            pressed_bg: rgb_to_colorref(0xDFE3EB),
            selection_bg: accent,
            selection_text: rgb_to_colorref(0xFFFFFF),
            border: rgb_to_colorref(0xD8DCE4),
            border_subtle: rgb_to_colorref(0xE7EAEF),
            separator: rgb_to_colorref(0xE2E5EC),
            accent,
            accent_hover,
            accent_text: rgb_to_colorref(0xFFFFFF),
            danger: rgb_to_colorref(0xC83A4B),
            success: rgb_to_colorref(0x2E7D5B),
            warning: rgb_to_colorref(0xB4690E),
            surface_elevated: rgb_to_colorref(0xFFFFFF),
            surface_subtle: rgb_to_colorref(0xF1F3F6),
            focus_ring: accent,
            ntp_bg_top: rgb_to_colorref(0xF7F8FA),
            ntp_bg_bottom: rgb_to_colorref(0xF0F2F6),
        }
    }

    pub fn resolve_with_private(mode: ThemeMode, accent_rgb: u32, is_private: bool) -> Self {
        if is_private {
            // Deep graphite surfaces with muted lavender accent
            let private_accent = rgb_to_colorref(0x9B8AC4);
            return Self {
                is_dark: true,
                is_private: true,
                window_bg: rgb_to_colorref(0x151517),
                titlebar_bg: rgb_to_colorref(0x151517),
                tab_strip_bg: rgb_to_colorref(0x151517),
                tab_active_bg: rgb_to_colorref(0x1D1D20),
                tab_inactive_bg: rgb_to_colorref(0x151517),
                tab_hover_bg: rgb_to_colorref(0x242428),
                toolbar_bg: rgb_to_colorref(0x1D1D20),
                omnibox_bg: rgb_to_colorref(0x27272B),
                omnibox_border: rgb_to_colorref(0x37373D),
                input_bg: rgb_to_colorref(0x27272B),
                input_border: rgb_to_colorref(0x37373D),
                menu_bg: rgb_to_colorref(0x222226),
                menu_border: rgb_to_colorref(0x35353B),
                menu_hover_bg: rgb_to_colorref(0x2C2C32),
                page_bg: rgb_to_colorref(0x151517),
                card_bg: rgb_to_colorref(0x1D1D20),
                dialog_bg: rgb_to_colorref(0x222226),
                text_primary: rgb_to_colorref(0xF3F2EF),
                text_muted: rgb_to_colorref(0xA9A8A5),
                text_disabled: rgb_to_colorref(0x6B6A68),
                icon_primary: rgb_to_colorref(0xE8E6E1),
                icon_muted: rgb_to_colorref(0xA9A8A5),
                hover_bg: rgb_to_colorref(0x2B2B2F),
                pressed_bg: rgb_to_colorref(0x343439),
                selection_bg: private_accent,
                selection_text: rgb_to_colorref(0x151517),
                border: rgb_to_colorref(0x37373D),
                border_subtle: rgb_to_colorref(0x28282D),
                separator: rgb_to_colorref(0x2B2B30),
                accent: private_accent,
                accent_hover: rgb_to_colorref(0xAEA0D2),
                accent_text: rgb_to_colorref(0x151517),
                danger: rgb_to_colorref(0xD96B78),
                success: rgb_to_colorref(0x5DA884),
                warning: rgb_to_colorref(0xD4A15A),
                surface_elevated: rgb_to_colorref(0x26262A),
                surface_subtle: rgb_to_colorref(0x19191C),
                focus_ring: private_accent,
                ntp_bg_top: rgb_to_colorref(0x151517),
                ntp_bg_bottom: rgb_to_colorref(0x1B1B1E),
            };
        }

        let is_dark = match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => detect_windows_dark_mode(),
        };
        Self::from_dark_flag(is_dark, accent_rgb)
    }

    pub fn from_dark_flag(is_dark: bool, accent_rgb: u32) -> Self {
        let accent = if is_dark && accent_rgb == 0xB69B78 {
            rgb_to_colorref(0xB9A78F)
        } else {
            rgb_to_colorref(accent_rgb)
        };
        let accent_hover = lerp_colorref(accent, rgb_to_colorref(0xFFFFFF), 0.14);
        if is_dark {
            // Graphite signature dark theme
            Self {
                is_dark: true,
                is_private: false,
                window_bg: rgb_to_colorref(0x151516),
                titlebar_bg: rgb_to_colorref(0x151516),
                tab_strip_bg: rgb_to_colorref(0x151516),
                tab_active_bg: rgb_to_colorref(0x1D1D1F),
                tab_inactive_bg: rgb_to_colorref(0x151516),
                tab_hover_bg: rgb_to_colorref(0x232326),
                toolbar_bg: rgb_to_colorref(0x1D1D1F),
                omnibox_bg: rgb_to_colorref(0x2B2B2E),
                omnibox_border: rgb_to_colorref(0x3A3A3E),
                input_bg: rgb_to_colorref(0x2B2B2E),
                input_border: rgb_to_colorref(0x3A3A3E),
                menu_bg: rgb_to_colorref(0x222224),
                menu_border: rgb_to_colorref(0x343438),
                menu_hover_bg: rgb_to_colorref(0x2E2E32),
                page_bg: rgb_to_colorref(0x151516),
                card_bg: rgb_to_colorref(0x1D1D1F),
                dialog_bg: rgb_to_colorref(0x222224),
                text_primary: rgb_to_colorref(0xF3F2EF),
                text_muted: rgb_to_colorref(0xA9A8A5),
                text_disabled: rgb_to_colorref(0x696865),
                icon_primary: rgb_to_colorref(0xEAE9E5),
                icon_muted: rgb_to_colorref(0xA9A8A5),
                hover_bg: rgb_to_colorref(0x2B2B2E),
                pressed_bg: rgb_to_colorref(0x353538),
                selection_bg: accent,
                selection_text: rgb_to_colorref(0x151516),
                border: rgb_to_colorref(0x3A3A3E),
                border_subtle: rgb_to_colorref(0x27272A),
                separator: rgb_to_colorref(0x2C2C2F),
                accent,
                accent_hover,
                accent_text: rgb_to_colorref(0x151516),
                danger: rgb_to_colorref(0xD96B78),
                success: rgb_to_colorref(0x5DA884),
                warning: rgb_to_colorref(0xD4A15A),
                surface_elevated: rgb_to_colorref(0x262629),
                surface_subtle: rgb_to_colorref(0x19191B),
                focus_ring: accent,
                ntp_bg_top: rgb_to_colorref(0x151516),
                ntp_bg_bottom: rgb_to_colorref(0x1B1B1D),
            }
        } else {
            // Ivory signature light theme
            Self {
                is_dark: false,
                is_private: false,
                window_bg: rgb_to_colorref(0xECEBE7),
                titlebar_bg: rgb_to_colorref(0xECEBE7),
                tab_strip_bg: rgb_to_colorref(0xECEBE7),
                tab_active_bg: rgb_to_colorref(0xFFFFFF),
                tab_inactive_bg: rgb_to_colorref(0xECEBE7),
                tab_hover_bg: rgb_to_colorref(0xE3E2DD),
                toolbar_bg: rgb_to_colorref(0xFFFFFF),
                omnibox_bg: rgb_to_colorref(0xF7F6F2),
                omnibox_border: rgb_to_colorref(0xDCDAD3),
                input_bg: rgb_to_colorref(0xF7F6F2),
                input_border: rgb_to_colorref(0xDCDAD3),
                menu_bg: rgb_to_colorref(0xFFFFFF),
                menu_border: rgb_to_colorref(0xDCDAD3),
                menu_hover_bg: rgb_to_colorref(0xF2F1ED),
                page_bg: rgb_to_colorref(0xF7F6F2),
                card_bg: rgb_to_colorref(0xFFFFFF),
                dialog_bg: rgb_to_colorref(0xFFFFFF),
                text_primary: rgb_to_colorref(0x252525),
                text_muted: rgb_to_colorref(0x72716D),
                text_disabled: rgb_to_colorref(0xA6A49E),
                icon_primary: rgb_to_colorref(0x2D2D2C),
                icon_muted: rgb_to_colorref(0x72716D),
                hover_bg: rgb_to_colorref(0xE8E6E1),
                pressed_bg: rgb_to_colorref(0xDDDBD5),
                selection_bg: accent,
                selection_text: rgb_to_colorref(0xFFFFFF),
                border: rgb_to_colorref(0xDCDAD3),
                border_subtle: rgb_to_colorref(0xE6E4DE),
                separator: rgb_to_colorref(0xE4E2DC),
                accent,
                accent_hover,
                accent_text: rgb_to_colorref(0xFFFFFF),
                danger: rgb_to_colorref(0xB84A52),
                success: rgb_to_colorref(0x3D7A5E),
                warning: rgb_to_colorref(0xA67432),
                surface_elevated: rgb_to_colorref(0xFFFFFF),
                surface_subtle: rgb_to_colorref(0xEFECE7),
                focus_ring: accent,
                ntp_bg_top: rgb_to_colorref(0xF7F6F2),
                ntp_bg_bottom: rgb_to_colorref(0xEFECE6),
            }
        }
    }

    pub fn ntp_gradient(self, style: NewTabStyle) -> (u32, u32) {
        match (style, self.is_dark) {
            (NewTabStyle::Default, _) => (self.ntp_bg_top, self.ntp_bg_bottom),
            (NewTabStyle::WarmStone, true) => {
                (rgb_to_colorref(0x181715), rgb_to_colorref(0x22201C))
            }
            (NewTabStyle::WarmStone, false) => {
                (rgb_to_colorref(0xF5F3EE), rgb_to_colorref(0xEAE6DD))
            }
            (NewTabStyle::Silk, true) => (rgb_to_colorref(0x17161B), rgb_to_colorref(0x211F27)),
            (NewTabStyle::Silk, false) => (rgb_to_colorref(0xF6F4F7), rgb_to_colorref(0xEBE8EE)),
            (NewTabStyle::MountainMist, true) => {
                (rgb_to_colorref(0x14171A), rgb_to_colorref(0x1E2328))
            }
            (NewTabStyle::MountainMist, false) => {
                (rgb_to_colorref(0xF2F4F6), rgb_to_colorref(0xE5E9EE))
            }
        }
    }
}

pub fn detect_windows_animations_enabled() -> bool {
    #[cfg(windows)]
    {
        use windows::Win32::UI::WindowsAndMessaging::{
            SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
        };
        let mut enabled: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                Some(&mut enabled as *mut i32 as *mut core::ffi::c_void),
                SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
            )
            .is_ok()
        };
        if ok {
            return enabled != 0;
        }
    }
    true
}

/// Queries Windows Personalize registry key for AppsUseLightTheme.
pub fn detect_windows_dark_mode() -> bool {
    #[cfg(windows)]
    {
        use windows::core::w;
        use windows::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_DWORD};
        let mut value: u32 = 1;
        let mut size: u32 = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("AppsUseLightTheme"),
                RRF_RT_REG_DWORD,
                None,
                Some(&mut value as *mut u32 as *mut core::ffi::c_void),
                Some(&mut size),
            )
        };
        if status.is_ok() {
            return value == 0;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colorref_swaps_red_and_blue() {
        assert_eq!(rgb_to_colorref(0x112233), 0x00332211);
    }

    #[test]
    fn dark_and_light_palettes_differ() {
        let dark = ThemePalette::from_dark_flag(true, 0x2563EB);
        let light = ThemePalette::from_dark_flag(false, 0x2563EB);
        assert_ne!(dark.toolbar_bg, light.toolbar_bg);
        assert_eq!(dark.accent, light.accent);
    }

    #[test]
    fn all_twelve_presets_and_precedence_resolve_cleanly() {
        for preset in VeloceThemePreset::ALL {
            let pal = ThemePalette::from_preset(preset);
            assert_eq!(pal.is_dark, preset.is_dark());
            assert_ne!(pal.window_bg, pal.text_primary);
        }

        let ct = CustomTheme {
            id: "c1".into(),
            name: "Studio Gold".into(),
            is_dark: true,
            window_bg_rgb: 0x18181B,
            toolbar_bg_rgb: 0x242429,
            accent_rgb: 0xD4AF37,
        };
        let json = ct.export_json().unwrap();
        let parsed = CustomTheme::validate_json(&json).unwrap();
        assert_eq!(parsed, ct);

        // Precedence: Private > CustomTheme > ThemePreset > ThemeMode
        let priv_pal = ThemeManager::resolve_for_settings(
            ThemeMode::Light,
            LightThemeVariant::Porcelain,
            Some(VeloceThemePreset::Porcelain),
            Some("c1"),
            std::slice::from_ref(&ct),
            0x2563EB,
            true,
        );
        assert!(priv_pal.is_private);

        let custom_pal = ThemeManager::resolve_for_settings(
            ThemeMode::Light,
            LightThemeVariant::Porcelain,
            Some(VeloceThemePreset::Porcelain),
            Some("c1"),
            &[ct],
            0x2563EB,
            false,
        );
        assert_eq!(custom_pal.accent, rgb_to_colorref(0xD4AF37));

        let preset_pal = ThemeManager::resolve_for_settings(
            ThemeMode::Light,
            LightThemeVariant::Porcelain,
            Some(VeloceThemePreset::MidnightSapphire),
            None,
            &[],
            0,
            false,
        );
        assert!(preset_pal.is_dark);
    }
}
