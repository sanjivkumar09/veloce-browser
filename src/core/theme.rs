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

#[derive(Debug, Clone, Copy)]
pub struct ThemePalette {
    pub is_dark: bool,
    pub tab_strip_bg: u32,
    pub tab_active_bg: u32,
    pub tab_hover_bg: u32,
    pub toolbar_bg: u32,
    pub omnibox_bg: u32,
    pub omnibox_border: u32,
    pub text_primary: u32,
    pub text_muted: u32,
    pub separator: u32,
    pub accent: u32,
    pub danger: u32,
}

impl ThemePalette {
    pub fn resolve(mode: ThemeMode, accent_rgb: u32) -> Self {
        let is_dark = match mode {
            ThemeMode::Light => false,
            ThemeMode::Dark => true,
            ThemeMode::System => detect_windows_dark_mode(),
        };
        Self::from_dark_flag(is_dark, accent_rgb)
    }

    pub fn from_dark_flag(is_dark: bool, accent_rgb: u32) -> Self {
        let accent = rgb_to_colorref(accent_rgb);
        if is_dark {
            Self {
                is_dark: true,
                tab_strip_bg: rgb_to_colorref(0x13161B),
                tab_active_bg: rgb_to_colorref(0x1F242D),
                tab_hover_bg: rgb_to_colorref(0x1A1E26),
                toolbar_bg: rgb_to_colorref(0x1F242D),
                omnibox_bg: rgb_to_colorref(0x14171D),
                omnibox_border: rgb_to_colorref(0x303744),
                text_primary: rgb_to_colorref(0xF1F5F9),
                text_muted: rgb_to_colorref(0x94A3B8),
                separator: rgb_to_colorref(0x2A303C),
                accent,
                danger: rgb_to_colorref(0xEF4444),
            }
        } else {
            Self {
                is_dark: false,
                tab_strip_bg: rgb_to_colorref(0xE8ECF2),
                tab_active_bg: rgb_to_colorref(0xFFFFFF),
                tab_hover_bg: rgb_to_colorref(0xF1F4F9),
                toolbar_bg: rgb_to_colorref(0xFFFFFF),
                omnibox_bg: rgb_to_colorref(0xF3F5F8),
                omnibox_border: rgb_to_colorref(0xD0D7E2),
                text_primary: rgb_to_colorref(0x0F172A),
                text_muted: rgb_to_colorref(0x64748B),
                separator: rgb_to_colorref(0xE2E8F0),
                accent,
                danger: rgb_to_colorref(0xDC2626),
            }
        }
    }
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
