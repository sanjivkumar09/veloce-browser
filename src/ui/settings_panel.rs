use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    SelectObject, SetBkMode, DT_CENTER, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HDC, HFONT, TRANSPARENT,
};

use crate::core::navigation::SearchEngine;
use crate::core::performance::ProcessTreeMetrics;
use crate::core::settings::{BrowserSettings, StartupBehavior};
use crate::core::theme::{ThemeMode, ThemePalette, ACCENT_PRESETS};
use crate::ui::chrome::{draw_round_box, draw_text_aligned, fill_solid, pt_in_rect, scale_px};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsAction {
    None,
    Close,
    SetTheme(ThemeMode),
    SetAccent(u32),
    SetSearchEngine(SearchEngine),
    SetStartup(StartupBehavior),
    ToggleSuspendBackground,
}

#[derive(Debug, Clone)]
pub struct SettingsPanelLayout {
    pub panel_rect: RECT,
    pub close_rect: RECT,
    pub theme_rects: [(ThemeMode, RECT); 3],
    pub accent_rects: [(u32, RECT); 5],
    pub search_rects: [(SearchEngine, RECT); 5],
    pub startup_rects: [(StartupBehavior, RECT); 3],
    pub suspend_toggle_rect: RECT,
}

impl SettingsPanelLayout {
    pub fn compute(client_w: i32, client_h: i32, top_y: i32, dpi: u32) -> Self {
        let panel_w = scale_px(330, dpi).min(client_w);
        let left = client_w - panel_w;
        let panel_rect = RECT {
            left,
            top: top_y,
            right: client_w,
            bottom: client_h,
        };

        let pad = scale_px(16, dpi);
        let inner_w = panel_w - pad * 2;
        let btn_h = scale_px(28, dpi);

        let close_sz = scale_px(24, dpi);
        let close_rect = RECT {
            left: client_w - pad - close_sz,
            top: top_y + pad,
            right: client_w - pad,
            bottom: top_y + pad + close_sz,
        };

        let mut y = top_y + pad + scale_px(44, dpi);

        // Theme 3-up segmented row
        let seg_w = (inner_w - scale_px(8, dpi)) / 3;
        let theme_rects = [
            (
                ThemeMode::ALL[0],
                RECT {
                    left: left + pad,
                    top: y,
                    right: left + pad + seg_w,
                    bottom: y + btn_h,
                },
            ),
            (
                ThemeMode::ALL[1],
                RECT {
                    left: left + pad + seg_w + scale_px(4, dpi),
                    top: y,
                    right: left + pad + seg_w * 2 + scale_px(4, dpi),
                    bottom: y + btn_h,
                },
            ),
            (
                ThemeMode::ALL[2],
                RECT {
                    left: left + pad + seg_w * 2 + scale_px(8, dpi),
                    top: y,
                    right: left + pad + inner_w,
                    bottom: y + btn_h,
                },
            ),
        ];

        y += btn_h + scale_px(36, dpi);

        // Accent swatches (5)
        let swatch_sz = scale_px(28, dpi);
        let swatch_gap = scale_px(10, dpi);
        let accent_rects = [0, 1, 2, 3, 4].map(|i| {
            let sx = left + pad + i as i32 * (swatch_sz + swatch_gap);
            (
                ACCENT_PRESETS[i].rgb,
                RECT {
                    left: sx,
                    top: y,
                    right: sx + swatch_sz,
                    bottom: y + swatch_sz,
                },
            )
        });

        y += swatch_sz + scale_px(36, dpi);

        // Search engine list (5)
        let search_rects = [0, 1, 2, 3, 4].map(|i| {
            let sy = y + i as i32 * (btn_h + scale_px(4, dpi));
            (
                SearchEngine::ALL[i],
                RECT {
                    left: left + pad,
                    top: sy,
                    right: left + pad + inner_w,
                    bottom: sy + btn_h,
                },
            )
        });

        y += 5 * (btn_h + scale_px(4, dpi)) + scale_px(30, dpi);

        // Startup behavior (3)
        let startup_rects = [0, 1, 2].map(|i| {
            let sy = y + i as i32 * (btn_h + scale_px(4, dpi));
            (
                StartupBehavior::ALL[i],
                RECT {
                    left: left + pad,
                    top: sy,
                    right: left + pad + inner_w,
                    bottom: sy + btn_h,
                },
            )
        });

        y += 3 * (btn_h + scale_px(4, dpi)) + scale_px(24, dpi);

        let suspend_toggle_rect = RECT {
            left: left + pad,
            top: y,
            right: left + pad + inner_w,
            bottom: y + btn_h,
        };

        Self {
            panel_rect,
            close_rect,
            theme_rects,
            accent_rects,
            search_rects,
            startup_rects,
            suspend_toggle_rect,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> SettingsAction {
        if !pt_in_rect(self.panel_rect, x, y) {
            return SettingsAction::None;
        }
        if pt_in_rect(self.close_rect, x, y) {
            return SettingsAction::Close;
        }
        for (mode, r) in self.theme_rects {
            if pt_in_rect(r, x, y) {
                return SettingsAction::SetTheme(mode);
            }
        }
        for (rgb, r) in self.accent_rects {
            if pt_in_rect(r, x, y) {
                return SettingsAction::SetAccent(rgb);
            }
        }
        for (eng, r) in self.search_rects {
            if pt_in_rect(r, x, y) {
                return SettingsAction::SetSearchEngine(eng);
            }
        }
        for (sb, r) in self.startup_rects {
            if pt_in_rect(r, x, y) {
                return SettingsAction::SetStartup(sb);
            }
        }
        if pt_in_rect(self.suspend_toggle_rect, x, y) {
            return SettingsAction::ToggleSuspendBackground;
        }
        SettingsAction::None
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_settings_panel(
    hdc: HDC,
    layout: &SettingsPanelLayout,
    settings: &BrowserSettings,
    metrics: ProcessTreeMetrics,
    startup_ms: Option<f64>,
    palette: &ThemePalette,
    font: HFONT,
    dpi: u32,
) {
    let prev = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);
    fill_solid(hdc, layout.panel_rect, palette.toolbar_bg);

    // Left border
    let border = RECT {
        left: layout.panel_rect.left,
        top: layout.panel_rect.top,
        right: layout.panel_rect.left + 1,
        bottom: layout.panel_rect.bottom,
    };
    fill_solid(hdc, border, palette.separator);

    let pad = scale_px(16, dpi);
    let title_rect = RECT {
        left: layout.panel_rect.left + pad,
        top: layout.panel_rect.top + pad,
        right: layout.close_rect.left,
        bottom: layout.close_rect.bottom,
    };
    draw_text_aligned(
        hdc,
        "Settings",
        title_rect,
        palette.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_aligned(
        hdc,
        "×",
        layout.close_rect,
        palette.text_muted,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    // Section labels
    draw_section_label(
        hdc,
        layout.theme_rects[0].1.left,
        layout.theme_rects[0].1.top - scale_px(20, dpi),
        "Appearance",
        palette,
    );
    for (mode, r) in layout.theme_rects {
        let selected = settings.theme_mode == mode;
        draw_option_button(hdc, r, mode.label(), selected, palette, dpi);
    }

    draw_section_label(
        hdc,
        layout.accent_rects[0].1.left,
        layout.accent_rects[0].1.top - scale_px(20, dpi),
        "Accent Color",
        palette,
    );
    for (rgb, r) in layout.accent_rects {
        let colorref = crate::core::theme::rgb_to_colorref(rgb);
        let selected = settings.accent_rgb == rgb;
        let border_col = if selected {
            palette.text_primary
        } else {
            palette.omnibox_border
        };
        draw_round_box(hdc, r, scale_px(6, dpi), colorref, border_col);
    }

    draw_section_label(
        hdc,
        layout.search_rects[0].1.left,
        layout.search_rects[0].1.top - scale_px(20, dpi),
        "Search Engine",
        palette,
    );
    for (eng, r) in layout.search_rects {
        let selected = settings.search_engine == eng;
        draw_option_button(hdc, r, eng.label(), selected, palette, dpi);
    }

    draw_section_label(
        hdc,
        layout.startup_rects[0].1.left,
        layout.startup_rects[0].1.top - scale_px(20, dpi),
        "On Startup",
        palette,
    );
    for (sb, r) in layout.startup_rects {
        let selected = settings.startup_behavior == sb;
        draw_option_button(hdc, r, sb.label(), selected, palette, dpi);
    }

    let suspend_label = if settings.suspend_background_tabs {
        "Suspend Idle Tabs: On"
    } else {
        "Suspend Idle Tabs: Off"
    };
    draw_option_button(
        hdc,
        layout.suspend_toggle_rect,
        suspend_label,
        settings.suspend_background_tabs,
        palette,
        dpi,
    );

    // Live diagnostics footer
    let ws_mb = metrics.total_working_set_bytes as f64 / (1024.0 * 1024.0);
    let priv_mb = metrics.total_private_bytes as f64 / (1024.0 * 1024.0);
    let start_str = startup_ms
        .map(|ms| format!("{ms:.0} ms"))
        .unwrap_or_else(|| "measuring".to_string());
    let stats_text = format!(
        "Tree: {} procs | WS: {:.1} MB | Priv: {:.1} MB | Start: {}",
        metrics.process_count, ws_mb, priv_mb, start_str
    );
    let stats_rect = RECT {
        left: layout.panel_rect.left + pad,
        top: layout.suspend_toggle_rect.bottom + scale_px(14, dpi),
        right: layout.panel_rect.right - pad,
        bottom: layout.suspend_toggle_rect.bottom + scale_px(36, dpi),
    };
    draw_text_aligned(
        hdc,
        &stats_text,
        stats_rect,
        palette.text_muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    SelectObject(hdc, prev);
}

unsafe fn draw_section_label(hdc: HDC, x: i32, y: i32, label: &str, palette: &ThemePalette) {
    let r = RECT {
        left: x,
        top: y,
        right: x + 280,
        bottom: y + 18,
    };
    draw_text_aligned(
        hdc,
        label,
        r,
        palette.text_muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
}

unsafe fn draw_option_button(
    hdc: HDC,
    r: RECT,
    label: &str,
    selected: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    let bg = if selected {
        palette.accent
    } else {
        palette.omnibox_bg
    };
    let border = if selected {
        palette.accent
    } else {
        palette.omnibox_border
    };
    let fg = if selected {
        0x00FFFFFF
    } else {
        palette.text_primary
    };
    draw_round_box(hdc, r, scale_px(6, dpi), bg, border);
    draw_text_aligned(hdc, label, r, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
}
