use windows::Win32::Foundation::{COLORREF, RECT};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW,
    FillRect, LineTo, MoveToEx, RoundRect, SelectObject, SetBkMode, SetTextColor, AC_SRC_ALPHA,
    AC_SRC_OVER, BLENDFUNCTION, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER,
    HDC, HFONT, PS_SOLID, TRANSPARENT,
};

use crate::core::favicon_cache::FaviconCache;
use crate::core::tab::{TabLifecycleState, TabRecord};
use crate::core::theme::ThemePalette;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeHit {
    None,
    Tab(usize),
    TabClose(usize),
    NewTab,
    Back,
    Forward,
    ReloadOrStop,
    Bookmark,
    DevTools,
    TaskManager,
    Fullscreen,
    Settings,
}

#[derive(Debug, Clone)]
pub struct ChromeLayout {
    pub dpi: u32,
    pub width: i32,
    pub tab_strip_height: i32,
    pub total_height: i32,
    pub tab_rects: Vec<RECT>,
    pub tab_close_rects: Vec<RECT>,
    pub new_tab_rect: RECT,
    pub back_rect: RECT,
    pub forward_rect: RECT,
    pub reload_rect: RECT,
    pub omnibox_outer_rect: RECT,
    pub omnibox_edit_rect: RECT,
    pub bookmark_rect: RECT,
    pub devtools_rect: RECT,
    pub task_manager_rect: RECT,
    pub fullscreen_rect: RECT,
    pub settings_rect: RECT,
}

pub fn scale_px(px: i32, dpi: u32) -> i32 {
    (px * dpi as i32 + 48) / 96
}

impl ChromeLayout {
    pub fn compute(width: i32, dpi: u32, tab_count: usize, fullscreen: bool) -> Self {
        if fullscreen {
            return Self {
                dpi,
                width,
                tab_strip_height: 0,
                total_height: 0,
                tab_rects: Vec::new(),
                tab_close_rects: Vec::new(),
                new_tab_rect: RECT::default(),
                back_rect: RECT::default(),
                forward_rect: RECT::default(),
                reload_rect: RECT::default(),
                omnibox_outer_rect: RECT::default(),
                omnibox_edit_rect: RECT::default(),
                bookmark_rect: RECT::default(),
                devtools_rect: RECT::default(),
                task_manager_rect: RECT::default(),
                fullscreen_rect: RECT::default(),
                settings_rect: RECT::default(),
            };
        }

        let tab_strip_height = scale_px(34, dpi);
        let toolbar_height = scale_px(40, dpi);
        let total_height = tab_strip_height + toolbar_height;

        let pad = scale_px(6, dpi);
        let new_tab_w = scale_px(28, dpi);
        let avail_tabs_w = (width - pad * 2 - new_tab_w - pad).max(60);
        let max_tab_w = scale_px(200, dpi);
        let min_tab_w = scale_px(72, dpi);
        let tab_w = if tab_count == 0 {
            max_tab_w
        } else {
            (avail_tabs_w / tab_count as i32).clamp(min_tab_w, max_tab_w)
        };

        let mut tab_rects = Vec::with_capacity(tab_count);
        let mut tab_close_rects = Vec::with_capacity(tab_count);
        let close_sz = scale_px(16, dpi);
        let tab_top = scale_px(4, dpi);
        let tab_bottom = tab_strip_height;

        let mut x = pad;
        for _ in 0..tab_count {
            let r = RECT {
                left: x,
                top: tab_top,
                right: (x + tab_w - scale_px(2, dpi)).min(width - new_tab_w - pad),
                bottom: tab_bottom,
            };
            let cx = r.right - close_sz - scale_px(6, dpi);
            let cy = tab_top + ((tab_bottom - tab_top) - close_sz) / 2;
            let cr = RECT {
                left: cx,
                top: cy,
                right: cx + close_sz,
                bottom: cy + close_sz,
            };
            tab_rects.push(r);
            tab_close_rects.push(cr);
            x += tab_w;
        }

        let new_tab_rect = RECT {
            left: (x + scale_px(2, dpi)).min(width - new_tab_w - pad),
            top: tab_top + scale_px(2, dpi),
            right: (x + scale_px(2, dpi) + new_tab_w).min(width - pad),
            bottom: tab_bottom - scale_px(2, dpi),
        };

        // Toolbar buttons
        let btn_w = scale_px(30, dpi);
        let btn_h = scale_px(28, dpi);
        let btn_top = tab_strip_height + (toolbar_height - btn_h) / 2;
        let btn_gap = scale_px(4, dpi);

        let back_rect = RECT {
            left: pad,
            top: btn_top,
            right: pad + btn_w,
            bottom: btn_top + btn_h,
        };
        let forward_rect = RECT {
            left: back_rect.right + btn_gap,
            top: btn_top,
            right: back_rect.right + btn_gap + btn_w,
            bottom: btn_top + btn_h,
        };
        let reload_rect = RECT {
            left: forward_rect.right + btn_gap,
            top: btn_top,
            right: forward_rect.right + btn_gap + btn_w,
            bottom: btn_top + btn_h,
        };

        // Right-side buttons: [Bookmark] [DevTools] [TaskManager] [Fullscreen] [Settings]
        let settings_rect = RECT {
            left: width - pad - btn_w,
            top: btn_top,
            right: width - pad,
            bottom: btn_top + btn_h,
        };
        let fullscreen_rect = RECT {
            left: settings_rect.left - btn_gap - btn_w,
            top: btn_top,
            right: settings_rect.left - btn_gap,
            bottom: btn_top + btn_h,
        };
        let task_manager_rect = RECT {
            left: fullscreen_rect.left - btn_gap - btn_w,
            top: btn_top,
            right: fullscreen_rect.left - btn_gap,
            bottom: btn_top + btn_h,
        };
        let devtools_rect = RECT {
            left: task_manager_rect.left - btn_gap - btn_w,
            top: btn_top,
            right: task_manager_rect.left - btn_gap,
            bottom: btn_top + btn_h,
        };
        let bookmark_rect = RECT {
            left: devtools_rect.left - btn_gap - btn_w,
            top: btn_top,
            right: devtools_rect.left - btn_gap,
            bottom: btn_top + btn_h,
        };

        let omni_left = reload_rect.right + scale_px(8, dpi);
        let omni_right = (bookmark_rect.left - scale_px(8, dpi)).max(omni_left + scale_px(60, dpi));
        let omnibox_outer_rect = RECT {
            left: omni_left,
            top: btn_top,
            right: omni_right,
            bottom: btn_top + btn_h,
        };
        let inset_x = scale_px(10, dpi);
        let inset_y = scale_px(5, dpi);
        let omnibox_edit_rect = RECT {
            left: omnibox_outer_rect.left + inset_x,
            top: omnibox_outer_rect.top + inset_y,
            right: (omnibox_outer_rect.right - inset_x).max(omnibox_outer_rect.left + 20),
            bottom: omnibox_outer_rect.bottom - inset_y,
        };

        Self {
            dpi,
            width,
            tab_strip_height,
            total_height,
            tab_rects,
            tab_close_rects,
            new_tab_rect,
            back_rect,
            forward_rect,
            reload_rect,
            omnibox_outer_rect,
            omnibox_edit_rect,
            bookmark_rect,
            devtools_rect,
            task_manager_rect,
            fullscreen_rect,
            settings_rect,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> ChromeHit {
        if self.total_height == 0 {
            return ChromeHit::None;
        }
        for (i, cr) in self.tab_close_rects.iter().enumerate() {
            if pt_in_rect(*cr, x, y) {
                return ChromeHit::TabClose(i);
            }
        }
        for (i, tr) in self.tab_rects.iter().enumerate() {
            if pt_in_rect(*tr, x, y) {
                return ChromeHit::Tab(i);
            }
        }
        if pt_in_rect(self.new_tab_rect, x, y) {
            return ChromeHit::NewTab;
        }
        if pt_in_rect(self.back_rect, x, y) {
            return ChromeHit::Back;
        }
        if pt_in_rect(self.forward_rect, x, y) {
            return ChromeHit::Forward;
        }
        if pt_in_rect(self.reload_rect, x, y) {
            return ChromeHit::ReloadOrStop;
        }
        if pt_in_rect(self.bookmark_rect, x, y) {
            return ChromeHit::Bookmark;
        }
        if pt_in_rect(self.devtools_rect, x, y) {
            return ChromeHit::DevTools;
        }
        if pt_in_rect(self.task_manager_rect, x, y) {
            return ChromeHit::TaskManager;
        }
        if pt_in_rect(self.fullscreen_rect, x, y) {
            return ChromeHit::Fullscreen;
        }
        if pt_in_rect(self.settings_rect, x, y) {
            return ChromeHit::Settings;
        }
        ChromeHit::None
    }
}

pub fn pt_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_chrome(
    hdc: HDC,
    layout: &ChromeLayout,
    tabs: &[TabRecord],
    active_index: Option<usize>,
    favicons: &FaviconCache,
    hover: ChromeHit,
    settings_open: bool,
    palette: &ThemePalette,
    font: HFONT,
) {
    if layout.total_height == 0 {
        return;
    }

    let prev_font = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);

    // 1. Tab strip background
    let strip_rect = RECT {
        left: 0,
        top: 0,
        right: layout.width,
        bottom: layout.tab_strip_height,
    };
    fill_solid(hdc, strip_rect, palette.tab_strip_bg);

    // 2. Toolbar background
    let toolbar_rect = RECT {
        left: 0,
        top: layout.tab_strip_height,
        right: layout.width,
        bottom: layout.total_height,
    };
    fill_solid(hdc, toolbar_rect, palette.toolbar_bg);

    // 3. Tabs
    let corner = scale_px(6, layout.dpi);
    for (i, tab) in tabs.iter().enumerate() {
        let Some(&tr) = layout.tab_rects.get(i) else {
            continue;
        };
        let is_active = active_index == Some(i);
        let is_hover = hover == ChromeHit::Tab(i) || hover == ChromeHit::TabClose(i);
        let bg = if is_active {
            palette.tab_active_bg
        } else if is_hover {
            palette.tab_hover_bg
        } else {
            palette.tab_strip_bg
        };

        if is_active || is_hover {
            draw_round_box(hdc, tr, corner, bg, bg);
        }

        if is_active {
            let accent_bar = RECT {
                left: tr.left + scale_px(8, layout.dpi),
                top: tr.top,
                right: tr.right - scale_px(8, layout.dpi),
                bottom: tr.top + scale_px(2, layout.dpi),
            };
            fill_solid(hdc, accent_bar, palette.accent);
        }

        let mut text_left = tr.left + scale_px(10, layout.dpi);
        if let Some(icon) = favicons.get_for_tab(tab.id) {
            let icon_sz = scale_px(14, layout.dpi);
            let icon_y = tr.top + ((tr.bottom - tr.top) - icon_sz) / 2;
            let icon_dc = CreateCompatibleDC(hdc);
            let old_icon = SelectObject(icon_dc, icon.hbitmap);
            let bf = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = AlphaBlend(
                hdc,
                text_left,
                icon_y,
                icon_sz,
                icon_sz,
                icon_dc,
                0,
                0,
                icon.width,
                icon.height,
                bf,
            );
            SelectObject(icon_dc, old_icon);
            let _ = DeleteDC(icon_dc);
            text_left += icon_sz + scale_px(6, layout.dpi);
        }

        let title_rect = RECT {
            left: text_left,
            top: tr.top,
            right: layout
                .tab_close_rects
                .get(i)
                .map(|c| c.left - scale_px(4, layout.dpi))
                .unwrap_or(tr.right),
            bottom: tr.bottom,
        };
        let label = if tab.is_crashed {
            format!("[Crashed] {}", tab.title)
        } else if tab.state == TabLifecycleState::Discarded {
            format!("[Discarded] {}", tab.title)
        } else if tab.state == TabLifecycleState::Suspended {
            format!("[Sleep] {}", tab.title)
        } else if tab.is_loading {
            format!("• {}", tab.title)
        } else {
            tab.title.clone()
        };
        let text_color = if tab.is_crashed {
            palette.danger
        } else if is_active {
            palette.text_primary
        } else {
            palette.text_muted
        };
        draw_text_aligned(
            hdc,
            &label,
            title_rect,
            text_color,
            DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );

        if let Some(&cr) = layout.tab_close_rects.get(i) {
            if hover == ChromeHit::TabClose(i) {
                draw_round_box(
                    hdc,
                    cr,
                    scale_px(4, layout.dpi),
                    palette.omnibox_border,
                    palette.omnibox_border,
                );
            }
            draw_text_aligned(
                hdc,
                "×",
                cr,
                if hover == ChromeHit::TabClose(i) {
                    palette.text_primary
                } else {
                    palette.text_muted
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    // New tab "+" button
    if hover == ChromeHit::NewTab {
        draw_round_box(
            hdc,
            layout.new_tab_rect,
            scale_px(5, layout.dpi),
            palette.tab_hover_bg,
            palette.tab_hover_bg,
        );
    }
    draw_text_aligned(
        hdc,
        "+",
        layout.new_tab_rect,
        palette.text_primary,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    // 4. Toolbar buttons
    let active_tab = active_index.and_then(|i| tabs.get(i));
    let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
    let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
    let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

    draw_toolbar_btn(
        hdc,
        layout.back_rect,
        "←",
        can_back,
        hover == ChromeHit::Back,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.forward_rect,
        "→",
        can_fwd,
        hover == ChromeHit::Forward,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.reload_rect,
        if is_loading { "✕" } else { "↻" },
        active_tab.is_some(),
        hover == ChromeHit::ReloadOrStop,
        false,
        palette,
        layout.dpi,
    );

    // 5. Omnibox pill
    draw_round_box(
        hdc,
        layout.omnibox_outer_rect,
        scale_px(8, layout.dpi),
        palette.omnibox_bg,
        palette.omnibox_border,
    );

    // 6. Right toolbar buttons
    draw_toolbar_btn(
        hdc,
        layout.bookmark_rect,
        "☆",
        active_tab.is_some(),
        hover == ChromeHit::Bookmark,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.devtools_rect,
        "</>",
        active_tab.is_some(),
        hover == ChromeHit::DevTools,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.task_manager_rect,
        "TM",
        true,
        hover == ChromeHit::TaskManager,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.fullscreen_rect,
        "⛶",
        true,
        hover == ChromeHit::Fullscreen,
        false,
        palette,
        layout.dpi,
    );
    draw_toolbar_btn(
        hdc,
        layout.settings_rect,
        "⚙",
        true,
        hover == ChromeHit::Settings,
        settings_open,
        palette,
        layout.dpi,
    );

    // 7. Bottom separator & active loading indicator
    let sep_pen = CreatePen(PS_SOLID, 1, COLORREF(palette.separator));
    let old_pen = SelectObject(hdc, sep_pen);
    let _ = MoveToEx(hdc, 0, layout.total_height - 1, None);
    let _ = LineTo(hdc, layout.width, layout.total_height - 1);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(sep_pen);

    if is_loading {
        let bar = RECT {
            left: 0,
            top: layout.total_height - scale_px(2, layout.dpi),
            right: layout.width / 2,
            bottom: layout.total_height,
        };
        fill_solid(hdc, bar, palette.accent);
    }

    SelectObject(hdc, prev_font);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toolbar_btn(
    hdc: HDC,
    rect: RECT,
    label: &str,
    enabled: bool,
    hovered: bool,
    active: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    if active {
        draw_round_box(hdc, rect, scale_px(6, dpi), palette.accent, palette.accent);
    } else if hovered && enabled {
        draw_round_box(
            hdc,
            rect,
            scale_px(6, dpi),
            palette.tab_hover_bg,
            palette.omnibox_border,
        );
    }
    let color = if active {
        0x00FFFFFF
    } else if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    draw_text_aligned(
        hdc,
        label,
        rect,
        color,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

pub unsafe fn fill_solid(hdc: HDC, rect: RECT, colorref: u32) {
    let brush = CreateSolidBrush(COLORREF(colorref));
    FillRect(hdc, &rect, brush);
    let _ = DeleteObject(brush);
}

pub unsafe fn draw_round_box(hdc: HDC, rect: RECT, radius: i32, fill: u32, border: u32) {
    let brush = CreateSolidBrush(COLORREF(fill));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(border));
    let old_brush = SelectObject(hdc, brush);
    let old_pen = SelectObject(hdc, pen);
    let _ = RoundRect(
        hdc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius,
        radius,
    );
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(brush);
    let _ = DeleteObject(pen);
}

pub unsafe fn draw_text_aligned(
    hdc: HDC,
    text: &str,
    mut rect: RECT,
    colorref: u32,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    SetTextColor(hdc, COLORREF(colorref));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if !wide.is_empty() {
        DrawTextW(hdc, &mut wide, &mut rect, flags);
    }
}
