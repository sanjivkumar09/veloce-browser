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
            Self::Backgrounds => "Background",
            Self::Colors => "Colors",
            Self::HomepageLayout => "Homepage",
            Self::SearchBar => "Search bar",
            Self::Shortcuts => "Shortcuts",
            Self::ClockAndDate => "Clock and date",
            Self::Tabs => "Tabs",
            Self::Toolbar => "Toolbar",
            Self::MotionEffects => "Motion",
            Self::SavedDesigns => "Saved designs",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum StudioAction {
    EnterSection(StudioSection),
    BackHome,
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
    AdjustContrast(i8),
    AdjustSaturation(i8),
    SetWallpaperFit(WallpaperFit),
    ChooseWallpaper,
    SaveCustomTheme,
    ApplyCustomTheme(String),
    DeleteCustomTheme(String),
}

#[derive(Default)]
pub struct CustomizationSession {
    pub active: bool,
    pub in_home: bool,
    pub section: StudioSection,
    pub draft: BrowserSettings,
    pub undo_stack: Vec<BrowserSettings>,
    pub redo_stack: Vec<BrowserSettings>,
    pub scroll: i32,
    pub max_scroll: i32,
    pub panel_rect: RECT,
}

impl CustomizationSession {
    pub fn open(&mut self, committed: &BrowserSettings) {
        self.active = true;
        self.in_home = true;
        self.draft = committed.clone();
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.scroll = 0;
        self.max_scroll = 0;
    }

    pub fn apply_draft<F>(&mut self, mutate: F)
    where
        F: FnOnce(&mut BrowserSettings),
    {
        self.undo_stack.push(self.draft.clone());
        if self.undo_stack.len() > 32 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
        mutate(&mut self.draft);
    }

    pub fn undo(&mut self) -> bool {
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.draft.clone());
        self.draft = prev;
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.draft.clone());
        self.draft = next;
        true
    }

    pub fn reset_appearance(&mut self) {
        self.apply_draft(|s| s.reset_appearance_preserving_user_data());
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
    }

    pub fn commit(&mut self) -> BrowserSettings {
        self.active = false;
        self.undo_stack.clear();
        self.redo_stack.clear();
        self.draft.clone()
    }
}

/// Renders an authentic miniature browser preview (tab strip, toolbar, omnibox,
/// homepage surface, and accent pill) for Theme Gallery cards and Settings > Appearance.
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
    session: &mut CustomizationSession,
    hits: &mut Vec<(RECT, StudioAction)>,
) {
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let panel_w = scale_px(384, dpi).min((area.right - area.left - scale_px(24, dpi)).max(280));
    let panel = RECT {
        left: area.right - panel_w,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };
    session.panel_rect = panel;

    d2d.push_clip(panel);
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
    let mut hy = panel.top + pad;

    let draw_btn = |d2d: &mut D2dRenderer,
                    hits: &mut Vec<(RECT, StudioAction)>,
                    lbl: &str,
                    primary: bool,
                    bx: i32,
                    bw: i32,
                    by: i32,
                    bh: i32,
                    act: StudioAction| {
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

    let bh = scale_px(28, dpi);
    if session.in_home {
        d2d.draw_text_scaled(
            "Customize Veloce",
            RECT {
                left: ix,
                top: hy,
                right: ix + iw - scale_px(64, dpi),
                bottom: hy + scale_px(28, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
    } else {
        draw_btn(
            d2d,
            hits,
            "← Back",
            false,
            ix,
            scale_px(68, dpi),
            hy,
            bh,
            StudioAction::BackHome,
        );
        d2d.draw_text_scaled(
            session.section.label(),
            RECT {
                left: ix + scale_px(76, dpi),
                top: hy,
                right: ix + iw - scale_px(64, dpi),
                bottom: hy + scale_px(28, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
    }
    draw_btn(
        d2d,
        hits,
        "Done",
        true,
        ix + iw - scale_px(56, dpi),
        scale_px(56, dpi),
        hy,
        bh,
        StudioAction::Done,
    );
    hy += scale_px(36, dpi);

    // Sticky Footer (Undo / Redo / Reset / Cancel)
    let footer_h = scale_px(46, dpi);
    let fy = panel.bottom - footer_h + scale_px(8, dpi);
    let uw = (iw - scale_px(18, dpi)) / 4;
    draw_btn(d2d, hits, "Undo", false, ix, uw, fy, bh, StudioAction::Undo);
    draw_btn(
        d2d,
        hits,
        "Redo",
        false,
        ix + uw + scale_px(6, dpi),
        uw,
        fy,
        bh,
        StudioAction::Redo,
    );
    draw_btn(
        d2d,
        hits,
        "Reset",
        false,
        ix + (uw + scale_px(6, dpi)) * 2,
        uw,
        fy,
        bh,
        StudioAction::Reset,
    );
    draw_btn(
        d2d,
        hits,
        "Cancel",
        false,
        ix + (uw + scale_px(6, dpi)) * 3,
        uw,
        fy,
        bh,
        StudioAction::Cancel,
    );

    // Scrollable Body Viewport
    let body_rc = RECT {
        left: panel.left,
        top: hy,
        right: panel.right,
        bottom: (panel.bottom - footer_h).max(hy + scale_px(40, dpi)),
    };
    d2d.push_clip(body_rc);
    let settings = &session.draft;
    let mut y = body_rc.top - session.scroll.max(0);
    let mut body_hits: Vec<(RECT, StudioAction)> = Vec::new();

    if session.in_home {
        for sec in StudioSection::ALL {
            let rr = RECT {
                left: ix,
                top: y,
                right: ix + iw,
                bottom: y + scale_px(38, dpi),
            };
            if rr.bottom > body_rc.top && rr.top < body_rc.bottom {
                d2d.fill_rounded_rect(rr, 8.0 * dpi_s, palette.hover_bg, 0.75);
                d2d.draw_text_scaled(
                    sec.label(),
                    RECT {
                        left: rr.left + scale_px(12, dpi),
                        top: rr.top,
                        right: rr.right - scale_px(28, dpi),
                        bottom: rr.bottom,
                    },
                    palette.text_primary,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                d2d.draw_text_scaled(
                    "›",
                    RECT {
                        left: rr.right - scale_px(26, dpi),
                        top: rr.top,
                        right: rr.right - scale_px(8, dpi),
                        bottom: rr.bottom,
                    },
                    palette.text_muted,
                    1.0,
                    TextStyle::BodySemiBold,
                    TextAlign::Center,
                    dpi_s,
                );
                body_hits.push((rr, StudioAction::EnterSection(sec)));
            }
            y += scale_px(44, dpi);
        }
    } else {
        match session.section {
            StudioSection::Themes => {
                let cols = 2;
                let gap = scale_px(10, dpi);
                let card_w = (iw - gap) / cols;
                let card_h = scale_px(78, dpi);
                let rows = (VeloceThemePreset::ALL.len() as i32 + cols - 1) / cols;
                for (i, preset) in VeloceThemePreset::ALL.iter().enumerate() {
                    let col = (i as i32) % cols;
                    let row = (i as i32) / cols;
                    let cr = RECT {
                        left: ix + col * (card_w + gap),
                        top: y + row * (card_h + gap),
                        right: ix + col * (card_w + gap) + card_w,
                        bottom: y + row * (card_h + gap) + card_h,
                    };
                    if cr.bottom > body_rc.top && cr.top < body_rc.bottom {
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
                            &mut body_hits,
                            StudioAction::SelectPreset(*preset),
                        );
                    }
                }
                y += rows * (card_h + gap);
            }
            StudioSection::Colors => {
                let third = (iw - scale_px(12, dpi)) / 3;
                for (i, m) in ThemeMode::ALL.iter().enumerate() {
                    draw_btn(
                        d2d,
                        &mut body_hits,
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
                        d2d.stroke_rounded_rect(
                            sw,
                            sz as f32 * 0.5,
                            palette.text_primary,
                            1.0,
                            2.0,
                        );
                    }
                    body_hits.push((sw, StudioAction::SelectAccent(preset.rgb)));
                }
                y += scale_px(90, dpi);
            }
            StudioSection::Backgrounds => {
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Choose Wallpaper...",
                    true,
                    ix,
                    iw,
                    y,
                    scale_px(32, dpi),
                    StudioAction::ChooseWallpaper,
                );
                y += scale_px(42, dpi);
                let half = (iw - scale_px(8, dpi)) / 2;
                draw_btn(
                    d2d,
                    &mut body_hits,
                    &format!(
                        "Dim: {}% (-10)",
                        (settings.new_tab.wallpaper_dim * 100.0).round() as i32
                    ),
                    false,
                    ix,
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustDim(-10),
                );
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Dim +10%",
                    false,
                    ix + half + scale_px(8, dpi),
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustDim(10),
                );
                y += scale_px(36, dpi);
                draw_btn(
                    d2d,
                    &mut body_hits,
                    &format!(
                        "Blur: {}% (-10)",
                        (settings.new_tab.wallpaper_blur * 100.0).round() as i32
                    ),
                    false,
                    ix,
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustBlur(-10),
                );
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Blur +10%",
                    false,
                    ix + half + scale_px(8, dpi),
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustBlur(10),
                );
                y += scale_px(36, dpi);
                draw_btn(
                    d2d,
                    &mut body_hits,
                    &format!("Bright: {} (-5)", settings.wallpaper_brightness),
                    false,
                    ix,
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustBrightness(-5),
                );
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Bright +5",
                    false,
                    ix + half + scale_px(8, dpi),
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustBrightness(5),
                );
                y += scale_px(36, dpi);
                draw_btn(
                    d2d,
                    &mut body_hits,
                    &format!("Contrast: {} (-5)", settings.wallpaper_contrast),
                    false,
                    ix,
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustContrast(-5),
                );
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Contrast +5",
                    false,
                    ix + half + scale_px(8, dpi),
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustContrast(5),
                );
                y += scale_px(36, dpi);
                draw_btn(
                    d2d,
                    &mut body_hits,
                    &format!("Sat: {} (-10)", settings.wallpaper_saturation),
                    false,
                    ix,
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustSaturation(-10),
                );
                draw_btn(
                    d2d,
                    &mut body_hits,
                    "Sat +10",
                    false,
                    ix + half + scale_px(8, dpi),
                    half,
                    y,
                    scale_px(28, dpi),
                    StudioAction::AdjustSaturation(10),
                );
                y += scale_px(40, dpi);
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
                        d2d,
                        &mut body_hits,
                        lbl,
                        settings.wallpaper_fit == *fit,
                        ix + col * (half + scale_px(8, dpi)),
                        half,
                        y + row * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetWallpaperFit(*fit),
                    );
                }
                y += scale_px(76, dpi);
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
                        d2d,
                        &mut body_hits,
                        lay.1,
                        settings.ntp_layout == lay.0,
                        ix,
                        iw,
                        y + i as i32 * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetNtpLayout(lay.0),
                    );
                }
                y += scale_px(176, dpi);
                draw_btn(
                    d2d,
                    &mut body_hits,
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
                y += scale_px(36, dpi);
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
                        d2d,
                        &mut body_hits,
                        lbl,
                        settings.omnibox_style == *st,
                        ix,
                        iw,
                        y + i as i32 * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetOmniboxStyle(*st),
                    );
                }
                y += scale_px(140, dpi);
            }
            StudioSection::Shortcuts => {
                draw_btn(
                    d2d,
                    &mut body_hits,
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
                    d2d,
                    &mut body_hits,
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
                        d2d,
                        &mut body_hits,
                        lbl,
                        settings.shortcut_shape == *sh,
                        ix,
                        iw,
                        y + i as i32 * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetShortcutShape(*sh),
                    );
                }
                y += scale_px(110, dpi);
            }
            StudioSection::ClockAndDate => {
                draw_btn(
                    d2d,
                    &mut body_hits,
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
                    d2d,
                    &mut body_hits,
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
                y += scale_px(40, dpi);
            }
            StudioSection::Tabs => {
                for (i, lay) in TabLayoutMode::ALL.iter().enumerate() {
                    draw_btn(
                        d2d,
                        &mut body_hits,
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
                        d2d,
                        &mut body_hits,
                        sh.label(),
                        settings.tab_shape == *sh,
                        ix,
                        iw,
                        y + i as i32 * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetTabShape(*sh),
                    );
                }
                y += scale_px(140, dpi);
            }
            StudioSection::Toolbar => {
                draw_btn(
                    d2d,
                    &mut body_hits,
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
                    d2d,
                    &mut body_hits,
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
                y += scale_px(40, dpi);
            }
            StudioSection::MotionEffects => {
                for (i, m) in MotionIntensity::ALL.iter().enumerate() {
                    draw_btn(
                        d2d,
                        &mut body_hits,
                        m.label(),
                        settings.motion_intensity == *m,
                        ix,
                        iw,
                        y + i as i32 * scale_px(34, dpi),
                        scale_px(28, dpi),
                        StudioAction::SetMotion(*m),
                    );
                }
                y += scale_px(140, dpi);
            }
            StudioSection::SavedDesigns => {
                draw_btn(
                    d2d,
                    &mut body_hits,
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
                    let active = settings.custom_theme_id.as_deref() == Some(ct.id.as_str());
                    let del_w = scale_px(64, dpi);
                    draw_btn(
                        d2d,
                        &mut body_hits,
                        &ct.name,
                        active,
                        ix,
                        iw - del_w - scale_px(6, dpi),
                        y,
                        scale_px(30, dpi),
                        StudioAction::ApplyCustomTheme(ct.id.clone()),
                    );
                    draw_btn(
                        d2d,
                        &mut body_hits,
                        "Delete",
                        false,
                        ix + iw - del_w,
                        del_w,
                        y,
                        scale_px(30, dpi),
                        StudioAction::DeleteCustomTheme(ct.id.clone()),
                    );
                    y += scale_px(36, dpi);
                }
            }
        }
    }

    let content_end = y + session.scroll.max(0);
    let view_h = (body_rc.bottom - body_rc.top).max(1);
    let total_h = (content_end - body_rc.top + scale_px(16, dpi)).max(view_h);
    session.max_scroll = (total_h - view_h).max(0);
    session.scroll = session.scroll.clamp(0, session.max_scroll);

    for (mut r, act) in body_hits {
        r.top = r.top.max(body_rc.top);
        r.bottom = r.bottom.min(body_rc.bottom);
        if r.bottom > r.top && r.right > r.left {
            hits.push((r, act));
        }
    }

    if session.max_scroll > 0 {
        let track_h = view_h;
        let thumb_h = ((view_h as f32 / total_h as f32) * track_h as f32)
            .round()
            .max(scale_px(24, dpi) as f32) as i32;
        let frac = session.scroll as f32 / session.max_scroll as f32;
        let thumb_y = body_rc.top + ((track_h - thumb_h) as f32 * frac).round() as i32;
        d2d.fill_rounded_rect(
            RECT {
                left: panel.right - scale_px(6, dpi),
                top: thumb_y,
                right: panel.right - scale_px(2, dpi),
                bottom: thumb_y + thumb_h,
            },
            2.0 * dpi_s,
            palette.text_muted,
            0.45,
        );
    }

    d2d.pop_clip();
    d2d.pop_clip();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn customization_studio_undo_redo_and_cancel() {
        let committed = BrowserSettings::default();
        let orig_accent = committed.accent_rgb;
        let mut session = CustomizationSession::default();
        session.open(&committed);

        session.apply_draft(|s| s.accent_rgb = 0x112233);
        session.apply_draft(|s| s.accent_rgb = 0x445566);
        assert_eq!(session.draft.accent_rgb, 0x445566);
        // Committed settings untouched during draft
        assert_eq!(committed.accent_rgb, orig_accent);

        assert!(session.undo());
        assert_eq!(session.draft.accent_rgb, 0x112233);
        assert!(session.redo());
        assert_eq!(session.draft.accent_rgb, 0x445566);

        session.cancel();
        assert!(!session.active);
        assert_eq!(committed.accent_rgb, orig_accent);
    }
}
