use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum UiDensity {
    Compact,
    #[default]
    Comfortable,
}

impl UiDensity {
    pub const ALL: [UiDensity; 2] = [Self::Compact, Self::Comfortable];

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
    Light,
    Dark,
}

impl ThemeMode {
    pub const ALL: [ThemeMode; 3] = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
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
        name: "Cobalt",
        rgb: 0x2563EB,
    },
    AccentColor {
        name: "Teal",
        rgb: 0x0D9488,
    },
    AccentColor {
        name: "Amber",
        rgb: 0xD97706,
    },
    AccentColor {
        name: "Rose",
        rgb: 0xE11D48,
    },
    AccentColor {
        name: "Violet",
        rgb: 0x7C3AED,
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
    Aurora,
    Dusk,
    Slate,
}

impl NewTabStyle {
    pub const ALL: [NewTabStyle; 4] = [Self::Default, Self::Aurora, Self::Dusk, Self::Slate];

    pub fn label(self) -> &'static str {
        match self {
            Self::Default => "Obsidian / Porcelain",
            Self::Aurora => "Aurora",
            Self::Dusk => "Dusk",
            Self::Slate => "Slate",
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
pub struct ThemeManager;

impl ThemeManager {
    pub fn resolve(mode: ThemeMode, accent_rgb: u32, is_private: bool) -> ThemePalette {
        ThemePalette::resolve_with_private(mode, accent_rgb, is_private)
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
    pub fn resolve(mode: ThemeMode, accent_rgb: u32) -> Self {
        Self::resolve_with_private(mode, accent_rgb, false)
    }

    pub fn resolve_with_private(mode: ThemeMode, accent_rgb: u32, is_private: bool) -> Self {
        if is_private {
            // Refined private-mode palette with subtle violet-indigo distinguishing accent
            let private_accent = rgb_to_colorref(0x8B5CF6);
            return Self {
                is_dark: true,
                is_private: true,
                window_bg: rgb_to_colorref(0x110E1A),
                titlebar_bg: rgb_to_colorref(0x141020),
                tab_strip_bg: rgb_to_colorref(0x141020),
                tab_active_bg: rgb_to_colorref(0x1E192D),
                tab_inactive_bg: rgb_to_colorref(0x141020),
                tab_hover_bg: rgb_to_colorref(0x251F38),
                toolbar_bg: rgb_to_colorref(0x1E192D),
                omnibox_bg: rgb_to_colorref(0x151122),
                omnibox_border: rgb_to_colorref(0x342B4F),
                input_bg: rgb_to_colorref(0x151122),
                input_border: rgb_to_colorref(0x342B4F),
                menu_bg: rgb_to_colorref(0x221C33),
                menu_border: rgb_to_colorref(0x3A3056),
                menu_hover_bg: rgb_to_colorref(0x2E2645),
                page_bg: rgb_to_colorref(0x141020),
                card_bg: rgb_to_colorref(0x1E192D),
                dialog_bg: rgb_to_colorref(0x221C33),
                text_primary: rgb_to_colorref(0xF5F3FF),
                text_muted: rgb_to_colorref(0xA69EC2),
                text_disabled: rgb_to_colorref(0x6D658A),
                icon_primary: rgb_to_colorref(0xEDE9FE),
                icon_muted: rgb_to_colorref(0xA69EC2),
                hover_bg: rgb_to_colorref(0x2A2340),
                pressed_bg: rgb_to_colorref(0x332B4D),
                selection_bg: private_accent,
                selection_text: rgb_to_colorref(0xFFFFFF),
                border: rgb_to_colorref(0x342B4F),
                border_subtle: rgb_to_colorref(0x28213D),
                separator: rgb_to_colorref(0x2B2442),
                accent: private_accent,
                accent_hover: rgb_to_colorref(0x9D75FA),
                accent_text: rgb_to_colorref(0xFFFFFF),
                danger: rgb_to_colorref(0xF43F5E),
                success: rgb_to_colorref(0x10B981),
                warning: rgb_to_colorref(0xF59E0B),
                surface_elevated: rgb_to_colorref(0x241E36),
                surface_subtle: rgb_to_colorref(0x181326),
                focus_ring: private_accent,
                ntp_bg_top: rgb_to_colorref(0x120E1D),
                ntp_bg_bottom: rgb_to_colorref(0x1B152B),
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
        let accent = rgb_to_colorref(accent_rgb);
        let accent_hover = lerp_colorref(accent, rgb_to_colorref(0xFFFFFF), 0.16);
        if is_dark {
            // Obsidian default dark theme
            Self {
                is_dark: true,
                is_private: false,
                window_bg: rgb_to_colorref(0x0E1015),
                titlebar_bg: rgb_to_colorref(0x0E1015),
                tab_strip_bg: rgb_to_colorref(0x0E1015),
                tab_active_bg: rgb_to_colorref(0x181C24),
                tab_inactive_bg: rgb_to_colorref(0x0E1015),
                tab_hover_bg: rgb_to_colorref(0x151922),
                toolbar_bg: rgb_to_colorref(0x181C24),
                omnibox_bg: rgb_to_colorref(0x11141B),
                omnibox_border: rgb_to_colorref(0x282E3B),
                input_bg: rgb_to_colorref(0x11141B),
                input_border: rgb_to_colorref(0x282E3B),
                menu_bg: rgb_to_colorref(0x1E232D),
                menu_border: rgb_to_colorref(0x2E3545),
                menu_hover_bg: rgb_to_colorref(0x272E3B),
                page_bg: rgb_to_colorref(0x12151C),
                card_bg: rgb_to_colorref(0x181C24),
                dialog_bg: rgb_to_colorref(0x1E232D),
                text_primary: rgb_to_colorref(0xF3F6FA),
                text_muted: rgb_to_colorref(0x8D99AE),
                text_disabled: rgb_to_colorref(0x566074),
                icon_primary: rgb_to_colorref(0xE2E8F0),
                icon_muted: rgb_to_colorref(0x8D99AE),
                hover_bg: rgb_to_colorref(0x222834),
                pressed_bg: rgb_to_colorref(0x2A3140),
                selection_bg: accent,
                selection_text: rgb_to_colorref(0xFFFFFF),
                border: rgb_to_colorref(0x282E3B),
                border_subtle: rgb_to_colorref(0x1F242F),
                separator: rgb_to_colorref(0x232834),
                accent,
                accent_hover,
                accent_text: rgb_to_colorref(0xFFFFFF),
                danger: rgb_to_colorref(0xF43F5E),
                success: rgb_to_colorref(0x10B981),
                warning: rgb_to_colorref(0xF59E0B),
                surface_elevated: rgb_to_colorref(0x1E232D),
                surface_subtle: rgb_to_colorref(0x13161E),
                focus_ring: accent,
                ntp_bg_top: rgb_to_colorref(0x0F1218),
                ntp_bg_bottom: rgb_to_colorref(0x161B26),
            }
        } else {
            // Porcelain default light theme
            Self {
                is_dark: false,
                is_private: false,
                window_bg: rgb_to_colorref(0xEAECEF),
                titlebar_bg: rgb_to_colorref(0xEAECEF),
                tab_strip_bg: rgb_to_colorref(0xEAECEF),
                tab_active_bg: rgb_to_colorref(0xFFFFFF),
                tab_inactive_bg: rgb_to_colorref(0xEAECEF),
                tab_hover_bg: rgb_to_colorref(0xF2F4F8),
                toolbar_bg: rgb_to_colorref(0xFFFFFF),
                omnibox_bg: rgb_to_colorref(0xF3F5F9),
                omnibox_border: rgb_to_colorref(0xD3DAE6),
                input_bg: rgb_to_colorref(0xF3F5F9),
                input_border: rgb_to_colorref(0xD3DAE6),
                menu_bg: rgb_to_colorref(0xFFFFFF),
                menu_border: rgb_to_colorref(0xD3DAE6),
                menu_hover_bg: rgb_to_colorref(0xEFF2F7),
                page_bg: rgb_to_colorref(0xF5F7FA),
                card_bg: rgb_to_colorref(0xFFFFFF),
                dialog_bg: rgb_to_colorref(0xFFFFFF),
                text_primary: rgb_to_colorref(0x0F172A),
                text_muted: rgb_to_colorref(0x5B687D),
                text_disabled: rgb_to_colorref(0x94A3B8),
                icon_primary: rgb_to_colorref(0x1E293B),
                icon_muted: rgb_to_colorref(0x64748B),
                hover_bg: rgb_to_colorref(0xE8ECF3),
                pressed_bg: rgb_to_colorref(0xDCE2EC),
                selection_bg: accent,
                selection_text: rgb_to_colorref(0xFFFFFF),
                border: rgb_to_colorref(0xD3DAE6),
                border_subtle: rgb_to_colorref(0xE4E8F0),
                separator: rgb_to_colorref(0xE1E6EF),
                accent,
                accent_hover,
                accent_text: rgb_to_colorref(0xFFFFFF),
                danger: rgb_to_colorref(0xE11D48),
                success: rgb_to_colorref(0x059669),
                warning: rgb_to_colorref(0xD97706),
                surface_elevated: rgb_to_colorref(0xF8FAFC),
                surface_subtle: rgb_to_colorref(0xEFF2F7),
                focus_ring: accent,
                ntp_bg_top: rgb_to_colorref(0xF6F8FB),
                ntp_bg_bottom: rgb_to_colorref(0xEAEFF6),
            }
        }
    }

    pub fn ntp_gradient(self, style: NewTabStyle) -> (u32, u32) {
        match (style, self.is_dark) {
            (NewTabStyle::Default, _) => (self.ntp_bg_top, self.ntp_bg_bottom),
            (NewTabStyle::Aurora, true) => (rgb_to_colorref(0x0B1622), rgb_to_colorref(0x12262A)),
            (NewTabStyle::Aurora, false) => (rgb_to_colorref(0xECFDF5), rgb_to_colorref(0xE0F2FE)),
            (NewTabStyle::Dusk, true) => (rgb_to_colorref(0x161122), rgb_to_colorref(0x27192D)),
            (NewTabStyle::Dusk, false) => (rgb_to_colorref(0xFDF2F8), rgb_to_colorref(0xEDE9FE)),
            (NewTabStyle::Slate, true) => (rgb_to_colorref(0x111827), rgb_to_colorref(0x1E293B)),
            (NewTabStyle::Slate, false) => (rgb_to_colorref(0xF1F5F9), rgb_to_colorref(0xE2E8F0)),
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
}
