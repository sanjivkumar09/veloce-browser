use windows::Win32::Foundation::RECT;

use crate::core::settings::{
    BrowserSettings, NtpLayoutPreset, OmniboxStylePreset, ShortcutShape, TabLayoutMode, TabShape,
    WallpaperFit,
};
use crate::core::theme::{
    rgb_to_colorref, MotionIntensity, ThemeMode, ThemePalette, VeloceThemePreset, ACCENT_PRESETS,
};
use crate::ui::chrome::scale_px;
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StudioSection {
    #[default]
    Themes,
    Backgrounds,
    Colors,
    HomepageLayout,
    SearchBar,
    Shortcuts,
    ClockAndDate,
    Tabs,
    Toolbar,
    MotionEffects,
    SavedDesigns,
}

impl StudioSection {
    pub const ALL: [Self; 11] = [
        Self::Themes,
        Self::Backgrounds,
        Self::Colors,
        Self::HomepageLayout,
        Self::SearchBar,
        Self::Shortcuts,
        Self::ClockAndDate,
        Self::Tabs,
        Self::Toolbar,
        Self::MotionEffects,
        Self::SavedDesigns,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Themes => "Themes",
            Self::Backgrounds => "Backgrounds",
            Self::Colors => "Colors",
            Self::HomepageLayout => "Homepage",
            Self::SearchBar => "Search Bar",
            Self::Shortcuts => "Shortcuts",
            Self::ClockAndDate => "Clock & Date",
            Self::Tabs => "Tabs",
            Self::Toolbar => "Toolbar",
            Self::MotionEffects => "Motion",
            Self::SavedDesigns => "Saved",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum StudioAction {
    SelectSection(StudioSection),
    Undo,
    Redo,
    Reset,
    Cancel,
    Done,
    SetThemeMode(ThemeMode),
    SelectPreset(VeloceThemePreset),
    SelectAccent(u32),
    SetNtpLayout(NtpLayoutPreset),
    SetOmniboxStyle(OmniboxStylePreset),
    SetShortcutShape(ShortcutShape),
    ToggleClock,
    ToggleClock24h,
    ToggleShortcuts,
    ToggleRecent,
    ToggleGreeting,
    SetTabShape(TabShape),
    SetTabLayout(TabLayoutMode),
    ToggleHomeBtn,
    ToggleBookmarksBar,
    SetMotion(MotionIntensity),
    AdjustDim(i32),
    AdjustBlur(i32),
    AdjustBrightness(i8),
    SetWallpaperFit(WallpaperFit),
    ChooseWallpaper,
    SaveCustomTheme,
}

#[derive(Default)]
pub struct CustomizationSession {
    pub active: bool,
    pub section: StudioSection,
    pub original: Option<BrowserSettings>,
    pub undo_stack: Vec<BrowserSettings>,
    pub redo_stack: Vec<BrowserSettings>,
    pub scroll: i32,
}

impl CustomizationSession {
    pub fn open(&mut self, current: &BrowserSettings) {
        self.active = true;
        self.original = Some(current.clone());
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.scroll = 0;
    }

    pub fn apply_draft<F>(&mut self, current: &mut BrowserSettings, mutate: F)
    where
        F: FnOnce(&mut BrowserSettings),
    {
        self.undo_stack.push(current.clone());
        if self.undo_stack.len() > 32 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        mutate(current);
    }

    pub fn undo(&mut self, current: &mut BrowserSettings) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(current.clone());
        *current = prev;
        true
    }

    pub fn redo(&mut self, current: &mut BrowserSettings) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(current.clone());
        *current = next;
        true
    }

    pub fn reset_appearance(&mut self, current: &mut BrowserSettings) {
        self.apply_draft(current, |s| {
            let def = BrowserSettings::default();
            s.theme_mode = def.theme_mode;
            s.theme_preset = def.theme_preset;
            s.custom_theme_id = None;
            s.accent_rgb = def.accent_rgb;
            s.tab_shape = def.tab_shape;
            s.omnibox_style = def.omnibox_style;
            s.ntp_layout = def.ntp_layout;
            s.shortcut_shape = def.shortcut_shape;
            s.wallpaper_brightness = 0;
            s.wallpaper_contrast = 0;
            s.wallpaper_saturation = 0;
            s.new_tab.wallpaper_blur = def.new_tab.wallpaper_blur;
            s.new_tab.wallpaper_dim = def.new_tab.wallpaper_dim;
            s.new_tab.show_clock = true;
            s.new_tab.show_shortcuts = true;
            s.new_tab.show_recent = true;
        });
    }

    pub fn cancel(&mut self, current: &mut BrowserSettings) {
        if let Some(orig) = self.original.take() {
            *current = orig;
        }
        self.active = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn commit(&mut self) {
        self.active = false;
        self.original = None;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

/// Renders an authentic miniature browser preview (tab strip, toolbar, omnibox,
/// homepage surface, and accent dot) for Theme Gallery cards and Settings > Appearance.
#[allow(clippy::too_many_arguments)]
pub unsafe fn draw_mini_browser_preview<T: Clone>(
    d2d: &mut D2dRenderer,
    rect: RECT,
    preview_pal: &ThemePalette,
    ui_pal: &ThemePalette,
    label: &str,
    selected: bool,
    dpi: u32,
    dpi_s: f32,
    hits: &mut Vec<(RECT, T)>,
    action: T,
) {
    let rad = 10.0 * dpi_s;
    d2d.fill_rounded_rect(rect, rad, preview_pal.window_bg, 1.0);

    let title_h = scale_px(18, dpi);
    let bar_h = scale_px(18, dpi);
    // Miniature tab strip
    d2d.fill_rect(
        RECT {
            left: rect.left + 2,
            top: rect.top + 2,
            right: rect.right - 2,
            bottom: rect.top + title_h,
        },
        preview_pal.tab_strip_bg,
        1.0,
    );
    let tab_w = ((rect.right - rect.left) / 3).max(scale_px(32, dpi));
    d2d.fill_rounded_rect(
        RECT {
            left: rect.left + scale_px(6, dpi),
            top: rect.top + scale_px(4, dpi),
            right: rect.left + scale_px(6, dpi) + tab_w,
            bottom: rect.top + title_h,
        },
        4.0 * dpi_s,
        preview_pal.tab_active_bg,
        1.0,
    );
    // Miniature toolbar + address bar
    let tb_top = rect.top + title_h;
    d2d.fill_rect(
        RECT {
            left: rect.left + 2,
            top: tb_top,
            right: rect.right - 2,
            bottom: tb_top + bar_h,
        },
        preview_pal.toolbar_bg,
        1.0,
    );
    d2d.fill_rounded_rect(
        RECT {
            left: rect.left + scale_px(16, dpi),
            top: tb_top + scale_px(3, dpi),
            right: rect.right - scale_px(16, dpi),
            bottom: tb_top + bar_h - scale_px(3, dpi),
        },
        5.0 * dpi_s,
        preview_pal.omnibox_bg,
        1.0,
    );
    // Miniature homepage accent pill
    let mid_x = (rect.left + rect.right) / 2;
    let mid_y = (tb_top + bar_h + rect.bottom - scale_px(22, dpi)) / 2;
    d2d.fill_rounded_rect(
        RECT {
            left: mid_x - scale_px(24, dpi),
            top: mid_y - scale_px(5, dpi),
            right: mid_x + scale_px(24, dpi),
            bottom: mid_y + scale_px(5, dpi),
        },
        5.0 * dpi_s,
        preview_pal.accent,
        0.9,
    );

    // Label strip at bottom
    let lbl_rc = RECT {
        left: rect.left + scale_px(6, dpi),
        top: rect.bottom - scale_px(22, dpi),
        right: rect.right - scale_px(6, dpi),
        bottom: rect.bottom - scale_px(4, dpi),
    };
    d2d.draw_text_scaled(
        label,
        lbl_rc,
        preview_pal.text_primary,
        1.0,
        TextStyle::Caption,
        TextAlign::Center,
        dpi_s,
    );

    d2d.stroke_rounded_rect(
        rect,
        rad,
        if selected {
            ui_pal.accent
        } else {
            ui_pal.border
        },
        1.0,
        if selected { 2.0 } else { 1.0 },
    );
    hits.push((rect, action));
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_customization_studio(
    d2d: &mut D2dRenderer,
    area: RECT,
    dpi: u32,
    palette: &ThemePalette,
    settings: &BrowserSettings,
    session: &CustomizationSession,
    hits: &mut Vec<(RECT, StudioAction)>,
) {
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let panel_w = scale_px(380, dpi).min((area.right - area.left - scale_px(24, dpi)).max(280));
    let panel = RECT {
        left: area.right - panel_w,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };

    d2d.fill_rect(panel, palette.surface_elevated, 0.98);
    d2d.fill_rect(
        RECT {
            left: panel.left,
            top: panel.top,
            right: panel.left + 1,
            bottom: panel.bottom,
        },
        palette.border,
        1.0,
    );

    let pad = scale_px(16, dpi);
    let ix = panel.left + pad;
    let iw = panel_w - pad * 2;
    let mut y = panel.top + pad;

    // Sticky Header
    d2d.draw_text_scaled(
        "Customize Veloce",
        RECT {
            left: ix,
            top: y,
            right: ix + iw - scale_px(64, dpi),
            bottom: y + scale_px(26, dpi),
        },
        palette.text_primary,
        1.0,
        TextStyle::BodySemiBold,
        TextAlign::Left,
        dpi_s,
    );

    let mut draw_btn =
        |lbl: &str, primary: bool, bx: i32, bw: i32, by: i32, bh: i32, act: StudioAction| {
            let br = RECT {
                left: bx,
                top: by,
                right: bx + bw,
                bottom: by + bh,
            };
            if primary {
                d2d.fill_rounded_rect(br, 7.0 * dpi_s, palette.accent, 1.0);
                d2d.draw_text_scaled(
                    lbl,
                    br,
                    palette.accent_text,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            } else {
                d2d.fill_rounded_rect(br, 7.0 * dpi_s, palette.hover_bg, 1.0);
                d2d.stroke_rounded_rect(br, 7.0 * dpi_s, palette.border, 1.0, 1.0);
                d2d.draw_text_scaled(
                    lbl,
                    br,
                    palette.text_primary,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            }
            hits.push((br, act));
        };

    let bh = scale_px(26, dpi);
    draw_btn(
        "Done",
        true,
        ix + iw - scale_px(56, dpi),
        scale_px(56, dpi),
        y,
        bh,
        StudioAction::Done,
    );
    y += scale_px(32, dpi);

    // Undo / Redo / Reset / Cancel bar
    let uw = (iw - scale_px(18, dpi)) / 4;
    draw_btn("Undo", false, ix, uw, y, bh, StudioAction::Undo);
    draw_btn(
        "Redo",
        false,
        ix + uw + scale_px(6, dpi),
        uw,
        y,
        bh,
        StudioAction::Redo,
    );
    draw_btn(
        "Reset",
        false,
        ix + (uw + scale_px(6, dpi)) * 2,
        uw,
        y,
        bh,
        StudioAction::Reset,
    );
    draw_btn(
        "Cancel",
        false,
        ix + (uw + scale_px(6, dpi)) * 3,
        uw,
        y,
        bh,
        StudioAction::Cancel,
    );
    y += scale_px(36, dpi);

    // Section tabs (wrapped rows)
    let mut sx = ix;
    for sec in StudioSection::ALL {
        let sw = scale_px(76, dpi);
        if sx + sw > ix + iw {
            sx = ix;
            y += scale_px(28, dpi);
        }
        let active = session.section == sec;
        draw_btn(
            sec.label(),
            active,
            sx,
            sw,
            y,
            scale_px(24, dpi),
            StudioAction::SelectSection(sec),
        );
        sx += sw + scale_px(6, dpi);
    }
    y += scale_px(38, dpi);

    // Active section content
    match session.section {
        StudioSection::Themes => {
            let cols = 2;
            let gap = scale_px(10, dpi);
            let card_w = (iw - gap) / cols;
            let card_h = scale_px(78, dpi);
            for (i, preset) in VeloceThemePreset::ALL.iter().enumerate() {
                let col = (i as i32) % cols;
                let row = (i as i32) / cols;
                let cr = RECT {
                    left: ix + col * (card_w + gap),
                    top: y + row * (card_h + gap),
                    right: ix + col * (card_w + gap) + card_w,
                    bottom: y + row * (card_h + gap) + card_h,
                };
                if cr.bottom > panel.bottom - scale_px(12, dpi) {
                    break;
                }
                let pal = ThemePalette::from_preset(*preset);
                let sel = settings.theme_preset == Some(*preset);
                draw_mini_browser_preview(
                    d2d,
                    cr,
                    &pal,
                    palette,
                    preset.label(),
                    sel,
                    dpi,
                    dpi_s,
                    hits,
                    StudioAction::SelectPreset(*preset),
                );
            }
        }
        StudioSection::Colors => {
            let third = (iw - scale_px(12, dpi)) / 3;
            for (i, m) in ThemeMode::ALL.iter().enumerate() {
                draw_btn(
                    m.label(),
                    settings.theme_mode == *m && settings.theme_preset.is_none(),
                    ix + i as i32 * (third + scale_px(6, dpi)),
                    third,
                    y,
                    scale_px(28, dpi),
                    StudioAction::SetThemeMode(*m),
                );
            }
            y += scale_px(40, dpi);
            for (i, preset) in ACCENT_PRESETS.iter().enumerate() {
                let col = (i % 5) as i32;
                let row = (i / 5) as i32;
                let sz = scale_px(32, dpi);
                let sw = RECT {
                    left: ix + col * (sz + scale_px(10, dpi)),
                    top: y + row * (sz + scale_px(10, dpi)),
                    right: ix + col * (sz + scale_px(10, dpi)) + sz,
                    bottom: y + row * (sz + scale_px(10, dpi)) + sz,
                };
                d2d.fill_rounded_rect(sw, sz as f32 * 0.5, rgb_to_colorref(preset.rgb), 1.0);
                if settings.accent_rgb == preset.rgb {
                    d2d.stroke_rounded_rect(sw, sz as f32 * 0.5, palette.text_primary, 1.0, 2.0);
                }
                hits.push((sw, StudioAction::SelectAccent(preset.rgb)));
            }
        }
        StudioSection::Backgrounds => {
            draw_btn(
                "Choose Wallpaper...",
                true,
                ix,
                iw,
                y,
                scale_px(32, dpi),
                StudioAction::ChooseWallpaper,
            );
            y += scale_px(42, dpi);
            draw_btn(
                "Dim -10%",
                false,
                ix,
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustDim(-10),
            );
            draw_btn(
                "Dim +10%",
                false,
                ix + (iw - scale_px(8, dpi)) / 2 + scale_px(8, dpi),
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustDim(10),
            );
            y += scale_px(36, dpi);
            draw_btn(
                "Blur -10%",
                false,
                ix,
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustBlur(-10),
            );
            draw_btn(
                "Blur +10%",
                false,
                ix + (iw - scale_px(8, dpi)) / 2 + scale_px(8, dpi),
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustBlur(10),
            );
            y += scale_px(36, dpi);
            draw_btn(
                "Brightness -5",
                false,
                ix,
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustBrightness(-5),
            );
            draw_btn(
                "Brightness +5",
                false,
                ix + (iw - scale_px(8, dpi)) / 2 + scale_px(8, dpi),
                (iw - scale_px(8, dpi)) / 2,
                y,
                scale_px(28, dpi),
                StudioAction::AdjustBrightness(5),
            );
            y += scale_px(40, dpi);
            let half = (iw - scale_px(8, dpi)) / 2;
            for (i, fit) in [
                WallpaperFit::Fill,
                WallpaperFit::Fit,
                WallpaperFit::Stretch,
                WallpaperFit::Center,
            ]
            .iter()
            .enumerate()
            {
                let col = (i % 2) as i32;
                let row = (i / 2) as i32;
                let lbl = match fit {
                    WallpaperFit::Fill => "Fill",
                    WallpaperFit::Fit => "Fit",
                    WallpaperFit::Stretch => "Stretch",
                    WallpaperFit::Center => "Center",
                };
                draw_btn(
                    lbl,
                    settings.wallpaper_fit == *fit,
                    ix + col * (half + scale_px(8, dpi)),
                    half,
                    y + row * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetWallpaperFit(*fit),
                );
            }
        }
        StudioSection::HomepageLayout => {
            for (i, lay) in [
                (NtpLayoutPreset::Signature, "Signature"),
                (NtpLayoutPreset::Minimal, "Minimal"),
                (NtpLayoutPreset::Classic, "Classic"),
                (NtpLayoutPreset::Focus, "Focus"),
                (NtpLayoutPreset::Compact, "Compact"),
            ]
            .iter()
            .enumerate()
            {
                draw_btn(
                    lay.1,
                    settings.ntp_layout == lay.0,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetNtpLayout(lay.0),
                );
            }
            y += scale_px(180, dpi);
            draw_btn(
                if settings.show_greeting {
                    "Greeting: On"
                } else {
                    "Greeting: Off"
                },
                settings.show_greeting,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleGreeting,
            );
        }
        StudioSection::SearchBar => {
            for (i, (st, lbl)) in [
                (OmniboxStylePreset::Capsule, "Capsule"),
                (OmniboxStylePreset::Rounded, "Rounded"),
                (OmniboxStylePreset::Classic, "Classic"),
                (OmniboxStylePreset::Compact, "Compact"),
            ]
            .iter()
            .enumerate()
            {
                draw_btn(
                    lbl,
                    settings.omnibox_style == *st,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetOmniboxStyle(*st),
                );
            }
        }
        StudioSection::Shortcuts => {
            draw_btn(
                if settings.new_tab.show_shortcuts {
                    "Shortcuts: Visible"
                } else {
                    "Shortcuts: Hidden"
                },
                settings.new_tab.show_shortcuts,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleShortcuts,
            );
            y += scale_px(36, dpi);
            draw_btn(
                if settings.new_tab.show_recent {
                    "Recent Sites: Visible"
                } else {
                    "Recent Sites: Hidden"
                },
                settings.new_tab.show_recent,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleRecent,
            );
            y += scale_px(40, dpi);
            for (i, (sh, lbl)) in [
                (ShortcutShape::Circle, "Circle Icons"),
                (ShortcutShape::RoundedSquare, "Rounded Square Icons"),
                (ShortcutShape::Minimal, "Minimal Icons"),
            ]
            .iter()
            .enumerate()
            {
                draw_btn(
                    lbl,
                    settings.shortcut_shape == *sh,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetShortcutShape(*sh),
                );
            }
        }
        StudioSection::ClockAndDate => {
            draw_btn(
                if settings.new_tab.show_clock {
                    "Clock: Visible"
                } else {
                    "Clock: Hidden"
                },
                settings.new_tab.show_clock,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleClock,
            );
            y += scale_px(36, dpi);
            draw_btn(
                if settings.clock_24h {
                    "Format: 24-Hour"
                } else {
                    "Format: 12-Hour"
                },
                settings.clock_24h,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleClock24h,
            );
        }
        StudioSection::Tabs => {
            for (i, lay) in TabLayoutMode::ALL.iter().enumerate() {
                draw_btn(
                    lay.label(),
                    settings.tab_layout == *lay,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetTabLayout(*lay),
                );
            }
            y += scale_px(76, dpi);
            for (i, sh) in TabShape::ALL.iter().enumerate() {
                draw_btn(
                    sh.label(),
                    settings.tab_shape == *sh,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetTabShape(*sh),
                );
            }
        }
        StudioSection::Toolbar => {
            draw_btn(
                if settings.show_home_btn {
                    "Home Button: Shown"
                } else {
                    "Home Button: Hidden"
                },
                settings.show_home_btn,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleHomeBtn,
            );
            y += scale_px(36, dpi);
            draw_btn(
                if settings.show_bookmarks_bar {
                    "Bookmarks Bar: Shown"
                } else {
                    "Bookmarks Bar: Hidden"
                },
                settings.show_bookmarks_bar,
                ix,
                iw,
                y,
                scale_px(28, dpi),
                StudioAction::ToggleBookmarksBar,
            );
        }
        StudioSection::MotionEffects => {
            for (i, m) in MotionIntensity::ALL.iter().enumerate() {
                draw_btn(
                    m.label(),
                    settings.motion_intensity == *m,
                    ix,
                    iw,
                    y + i as i32 * scale_px(34, dpi),
                    scale_px(28, dpi),
                    StudioAction::SetMotion(*m),
                );
            }
        }
        StudioSection::SavedDesigns => {
            draw_btn(
                "Save Current Design...",
                true,
                ix,
                iw,
                y,
                scale_px(32, dpi),
                StudioAction::SaveCustomTheme,
            );
            y += scale_px(44, dpi);
            for ct in &settings.custom_themes {
                let row = RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(28, dpi),
                };
                d2d.draw_text_scaled(
                    &ct.name,
                    row,
                    palette.text_primary,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                y += scale_px(32, dpi);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customization_studio_undo_redo_and_cancel() {
        let mut settings = BrowserSettings::default();
        let orig_accent = settings.accent_rgb;
        let mut session = CustomizationSession::default();
        session.open(&settings);

        session.apply_draft(&mut settings, |s| s.accent_rgb = 0x112233);
        session.apply_draft(&mut settings, |s| s.accent_rgb = 0x445566);
        assert_eq!(settings.accent_rgb, 0x445566);

        assert!(session.undo(&mut settings));
        assert_eq!(settings.accent_rgb, 0x112233);
        assert!(session.redo(&mut settings));
        assert_eq!(settings.accent_rgb, 0x445566);

        session.cancel(&mut settings);
        assert!(!session.active);
        assert_eq!(settings.accent_rgb, orig_accent);
    }
}
