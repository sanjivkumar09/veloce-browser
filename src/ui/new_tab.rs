use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::OnceLock;

static NTP_BG_COLOR: AtomicU32 = AtomicU32::new(0x002B_2B2E);
static NTP_TEXT_COLOR: AtomicU32 = AtomicU32::new(0x00F2_F6F8);
static NTP_MUTED_COLOR: AtomicU32 = AtomicU32::new(0x009D_A1A6);
use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint, FillRect,
    InvalidateRect, SelectObject, SetBkColor, SetBkMode, SetTextColor, CLEARTYPE_QUALITY,
    CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_LEFT, DT_NOPREFIX, DT_SINGLELINE,
    DT_VCENTER, FF_SWISS, FW_NORMAL, HBITMAP, HBRUSH, HDC, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetFocus, SetFocus, VK_ESCAPE, VK_RETURN};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetClientRect, GetWindowTextLengthW, GetWindowTextW, PostMessageW,
    SendMessageW, SetWindowPos, SetWindowTextW, ShowWindow, ES_AUTOHSCROLL, HWND_TOP,
    SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_CHAR, WM_ERASEBKGND, WM_GETFONT, WM_KEYDOWN,
    WM_KILLFOCUS, WM_PAINT, WM_SETFOCUS, WM_SETFONT, WS_CHILD, WS_VISIBLE,
};

use crate::core::favicon_cache::FaviconCache;
use crate::core::settings::{
    BrowserSettings, NewTabConfig, NtpLayoutPreset, OmniboxStylePreset, ShortcutShape, WallpaperFit,
};
use crate::core::theme::{rgb_to_colorref, ThemePalette};
use crate::core::workspace::{Workspace, WorkspaceId};
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};
use crate::ui::motion::MotionState;

pub const WM_APP_NTP_SUBMIT: u32 = 0x8008;
pub const WM_APP_NTP_ESCAPE: u32 = 0x8009;
pub const WM_APP_NTP_FOCUS: u32 = 0x800A;

const EM_SETCUEBANNER: u32 = 0x1501;

/// Exact geometry & intro motion from `Veloce-New-Tab/native/new_tab_layout.rs`.
pub mod layout {
    use super::NtpLayoutPreset;

    #[derive(Clone, Copy, Debug)]
    pub struct Rect {
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
    }

    impl Rect {
        #[allow(dead_code)]
        pub fn contains(self, x: f32, y: f32) -> bool {
            x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Shortcut {
        pub hit: Rect,
        pub icon: Rect,
        pub edit: Rect,
        pub delay_ms: u32,
    }

    #[derive(Clone, Copy, Debug)]
    pub struct Layout {
        pub wordmark: Rect,
        pub search: Rect,
        pub go: Rect,
        pub header_origin: (f32, f32),
        pub footer_baseline: f32,
        pub footer_inset: f32,
        pub scroll_height: f32,
        pub scale: f32,
        pub columns: usize,
        pub count: usize,
        pub diameter: f32,
        first_row: f32,
        row_height: f32,
    }

    impl Layout {
        #[cfg(test)]
        pub fn calculate(w: f32, h: f32, count: usize, clock: bool) -> Option<Self> {
            Self::calculate_with_options(w, h, count, clock, NtpLayoutPreset::Signature, 54)
        }

        pub fn calculate_with_options(
            w: f32,
            h: f32,
            count: usize,
            clock: bool,
            ntp_layout: NtpLayoutPreset,
            shortcut_size_dp: i32,
        ) -> Option<Self> {
            if !w.is_finite() || !h.is_finite() || w < 128.0 || h <= 0.0 {
                return None;
            }
            let tight = w < 760.0;
            let low = h < 610.0;
            let edge = (w * 0.042).clamp(22.0, 88.0).round();
            let width_ratio = match ntp_layout {
                NtpLayoutPreset::Focus => 0.58,
                NtpLayoutPreset::Compact => 0.46,
                _ => 0.51,
            };
            let preferred = (w * width_ratio).clamp(580.0, 940.0);
            let width = (w - 2.0 * edge).min(preferred).round();
            let x = (w - width) * 0.5;
            let min_slot = if tight { 73.0 } else { 78.0 };
            let capacity = ((width / min_slot).floor() as usize).clamp(1, 7);
            let rows = count.div_ceil(capacity);
            let columns = count.div_ceil(rows.max(1)).max(1);
            let scale = (w / 1470.0).min(h / 715.0).clamp(0.85, 1.14);
            let logo_mult = match ntp_layout {
                NtpLayoutPreset::Signature => 1.0,
                NtpLayoutPreset::Minimal => 0.72,
                NtpLayoutPreset::Classic => 0.68,
                NtpLayoutPreset::Focus => 0.74,
                NtpLayoutPreset::Compact => 0.76,
            };
            let logo = ((width * 0.80).min(if low { 315.0 * scale } else { 380.0 * scale })
                * logo_mult)
                .round();
            let logo_height = logo * 163.0 / 836.0;
            let gap_mult = match ntp_layout {
                NtpLayoutPreset::Compact => 0.76,
                NtpLayoutPreset::Minimal => 0.80,
                _ => 1.0,
            };
            let gap1 = ((if low { 26.0 } else { 40.0 }) * scale * gap_mult).round();
            let gap2 = ((if low { 25.0 } else { 41.0 }) * scale * gap_mult).round();
            let bar_mult = if ntp_layout == NtpLayoutPreset::Compact {
                0.86
            } else {
                1.0
            };
            let bar = ((if tight { 60.0 } else { 66.0 }) * scale * bar_mult).round();
            let base_diam = (shortcut_size_dp.clamp(36, 76) as f32).max(36.0);
            let diameter = (base_diam * scale).round();
            let row_height =
                diameter + ((if low { 42.0 } else { 56.0 }) * scale * gap_mult).round();
            let list_height = if count == 0 {
                0.0
            } else {
                rows as f32 * row_height - (22.0 * scale).round()
            };
            let total =
                logo_height + gap1 + bar + if count == 0 { 0.0 } else { gap2 + list_height };
            let top = (h * 0.063).clamp(20.0, 68.0).round();
            let head = if clock {
                top + (40.0 * scale).round() + 26.0
            } else {
                top + 15.0
            };
            let ty = match ntp_layout {
                NtpLayoutPreset::Classic => (head + 18.0).round(),
                NtpLayoutPreset::Minimal | NtpLayoutPreset::Focus => {
                    (h * 0.42 - total * 0.5).max(head).round()
                }
                _ => (h * 0.47 - total * 0.5).max(head).round(),
            };
            let sy = (ty + logo_height + gap1).round();
            let scroll_height = h.max(ty + total + top + 73.0).ceil();
            let inset = 9.0 * scale;
            let go_size = bar - 2.0 * inset;
            Some(Self {
                wordmark: Rect {
                    x: (w - logo) * 0.5,
                    y: ty,
                    w: logo,
                    h: logo_height,
                },
                search: Rect {
                    x,
                    y: sy,
                    w: width,
                    h: bar,
                },
                go: Rect {
                    x: x + width - bar + inset,
                    y: sy + inset,
                    w: go_size,
                    h: go_size,
                },
                header_origin: (edge, top),
                footer_baseline: scroll_height - top - 10.0 + 5.0 * scale,
                footer_inset: edge,
                scroll_height,
                scale,
                columns,
                count,
                diameter,
                first_row: sy + bar + gap2,
                row_height,
            })
        }

        pub fn shortcut(&self, i: usize) -> Option<Shortcut> {
            if i >= self.count {
                return None;
            }
            let slot = (self.search.w / self.columns as f32).min(103.0 * self.scale);
            let row_start = i - i % self.columns;
            let len = self.columns.min(self.count - row_start);
            let offset = (i % self.columns) as f32 - (len - 1) as f32 * 0.5;
            let mid = self.search.x + self.search.w * 0.5 + offset * slot;
            let y = self.first_row + (i / self.columns) as f32 * self.row_height;
            let d = self.diameter;
            let width = (slot - 3.0).min(130.0);
            let hit = Rect {
                x: mid - width * 0.5,
                y,
                w: width,
                h: d + 29.0 * self.scale,
            };
            Some(Shortcut {
                delay_ms: 100
                    + (i / self.columns).min(10) as u32 * 50
                    + (offset.abs() * 37.0).round() as u32,
                hit,
                icon: Rect {
                    x: mid - d * 0.5,
                    y,
                    w: d,
                    h: d,
                },
                edit: Rect {
                    x: mid + width * 0.5 - 26.0,
                    y: y - 9.0,
                    w: 26.0,
                    h: 26.0,
                },
            })
        }
    }

    #[derive(Clone, Copy, Debug)]
    pub enum Part {
        Wordmark,
        Search,
        Shortcut { delay_ms: u32 },
    }

    pub fn intro(part: Part, elapsed_ms: u32, animate: bool) -> (f32, f32) {
        if !animate {
            return (1.0, 0.0);
        }
        let (delay, duration) = match part {
            Part::Wordmark => (0, 330.0),
            Part::Search => (55, 335.0),
            Part::Shortcut { delay_ms } => (delay_ms, 300.0),
        };
        let t = (elapsed_ms.saturating_sub(delay) as f32 / duration).min(1.0);
        let remaining = (1.0 - t).powi(3);
        (1.0 - remaining, 11.0 * remaining)
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn desktop_reference() {
            let l = Layout::calculate(1600.0, 800.0, 7, true).unwrap();
            assert_eq!(
                (l.wordmark.x, l.wordmark.y, l.wordmark.w),
                (593.0, 207.0, 414.0)
            );
            assert_eq!((l.search.w, l.search.y, l.search.h), (816.0, 332.0, 72.0));
            assert_eq!(l.columns, 7);
            assert_eq!(l.scroll_height, 800.0);
            assert!(l.shortcut(0).unwrap().hit.contains(463.7, 478.5));
            assert!(l.shortcut(7).is_none());
        }

        #[test]
        fn controls_stay_in_content_area() {
            for (w, h) in [
                (390.0, 720.0),
                (768.0, 480.0),
                (1366.0, 628.0),
                (1920.0, 890.0),
            ] {
                for n in 0..=13 {
                    let l = Layout::calculate(w, h, n, true).unwrap();
                    assert_eq!(l.wordmark.x + l.wordmark.w * 0.5, w * 0.5);
                    assert_eq!(l.search.x + l.search.w * 0.5, w * 0.5);
                    for start in (0..n).step_by(l.columns) {
                        let last = (start + l.columns).min(n) - 1;
                        let a = l.shortcut(start).unwrap();
                        let b = l.shortcut(last).unwrap();
                        assert!((a.icon.x + b.icon.x + b.icon.w - w).abs() < 0.01);
                        assert_eq!(a.delay_ms, b.delay_ms);
                    }
                    assert!(l.wordmark.y + l.wordmark.h < l.search.y);
                    assert!(l.go.x + l.go.w <= l.search.x + l.search.w);
                    for i in 0..n {
                        let a = l.shortcut(i).unwrap();
                        assert!(a.hit.x >= 0.0 && a.hit.x + a.hit.w <= w);
                        assert!(a.edit.y > l.search.y + l.search.h);
                        assert!(a.hit.y + a.hit.h < l.footer_baseline);
                    }
                }
            }
            assert!(Layout::calculate(0.0, 0.0, 7, false).is_none());
        }

        #[test]
        fn motion_finishes() {
            assert_eq!(intro(Part::Search, 0, false), (1.0, 0.0));
            assert_eq!(intro(Part::Wordmark, 330, true), (1.0, 0.0));
            assert_eq!(
                intro(Part::Shortcut { delay_ms: 211 }, 90, true),
                (0.0, 11.0)
            );
            assert_eq!(
                intro(Part::Shortcut { delay_ms: 211 }, 511, true),
                (1.0, 0.0)
            );
        }
    }
}

/// Native Win32 EDIT control embedded inside the New-Tab capsule search bar.
pub struct NtpSearchInput {
    hwnd: HWND,
    font: Option<HFONT>,
    bg_brush: Option<HBRUSH>,
    last_rect: Option<RECT>,
    last_visible: Option<bool>,
}

impl NtpSearchInput {
    unsafe fn make_font(dpi: u32) -> HFONT {
        CreateFontW(
            -scale_px(16, dpi),
            0,
            0,
            0,
            FW_NORMAL.0 as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.0 as u32,
            OUT_DEFAULT_PRECIS.0 as u32,
            CLIP_DEFAULT_PRECIS.0 as u32,
            CLEARTYPE_QUALITY.0 as u32,
            (DEFAULT_PITCH.0 | FF_SWISS.0) as u32,
            w!("Segoe UI"),
        )
    }

    pub unsafe fn create(parent: HWND, dpi: u32) -> windows::core::Result<Self> {
        let hwnd = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            100,
            24,
            parent,
            None,
            None,
            None,
        )?;
        let font = Self::make_font(dpi);
        SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        let _ = SetWindowSubclass(hwnd, Some(ntp_edit_subclass_proc), 3, parent.0 as usize);
        let mut s = Self {
            hwnd,
            font: Some(font),
            bg_brush: None,
            last_rect: None,
            last_visible: None,
        };
        s.update_theme(NTP_BG_COLOR.load(Ordering::Relaxed));
        s.set_placeholder("Search the web or enter address...");
        Ok(s)
    }

    pub unsafe fn sync_palette(&mut self, palette: &ThemePalette) {
        NTP_BG_COLOR.store(palette.input_bg, Ordering::Relaxed);
        NTP_TEXT_COLOR.store(palette.text_primary, Ordering::Relaxed);
        NTP_MUTED_COLOR.store(palette.text_muted, Ordering::Relaxed);
        self.update_theme(palette.input_bg);
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(self.hwnd, None, true);
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    #[allow(dead_code)]
    pub fn is_focused(&self) -> bool {
        unsafe { GetFocus() == self.hwnd }
    }

    pub unsafe fn focus(&self) {
        let _ = SetFocus(self.hwnd);
    }

    pub unsafe fn update_dpi(&mut self, dpi: u32) {
        let new_font = Self::make_font(dpi);
        SendMessageW(
            self.hwnd,
            WM_SETFONT,
            WPARAM(new_font.0 as usize),
            LPARAM(1),
        );
        if let Some(old) = self.font.replace(new_font) {
            let _ = DeleteObject(old);
        }
    }

    pub unsafe fn set_placeholder(&self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        SendMessageW(
            self.hwnd,
            EM_SETCUEBANNER,
            WPARAM(1),
            LPARAM(wide.as_ptr() as isize),
        );
    }

    pub unsafe fn clear(&self) {
        let empty: [u16; 1] = [0];
        let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(empty.as_ptr()));
    }

    pub unsafe fn get_text(&self) -> String {
        let len = GetWindowTextLengthW(self.hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(self.hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    pub unsafe fn update_theme(&mut self, bg_colorref: u32) {
        if let Some(old) = self.bg_brush.take() {
            let _ = DeleteObject(old);
        }
        self.bg_brush = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(
            bg_colorref,
        )));
    }

    pub unsafe fn handle_ctlcolor(&self, hdc: HDC) -> LRESULT {
        SetTextColor(
            hdc,
            windows::Win32::Foundation::COLORREF(NTP_TEXT_COLOR.load(Ordering::Relaxed)),
        );
        SetBkColor(
            hdc,
            windows::Win32::Foundation::COLORREF(NTP_BG_COLOR.load(Ordering::Relaxed)),
        );
        if let Some(b) = self.bg_brush {
            LRESULT(b.0 as isize)
        } else {
            LRESULT(0)
        }
    }

    pub unsafe fn set_bounds(&mut self, rect: RECT, visible: bool) {
        let vis_changed = self.last_visible != Some(visible);
        let rect_changed = self.last_rect.map(|r| {
            r.left != rect.left
                || r.top != rect.top
                || r.right != rect.right
                || r.bottom != rect.bottom
        }) != Some(false);
        if !vis_changed && !rect_changed {
            return;
        }
        self.last_visible = Some(visible);
        if visible {
            if vis_changed {
                let _ = ShowWindow(self.hwnd, SW_SHOW);
            }
            if rect_changed || vis_changed {
                self.last_rect = Some(rect);
                let _ = SetWindowPos(
                    self.hwnd,
                    HWND_TOP,
                    rect.left,
                    rect.top,
                    (rect.right - rect.left).max(10),
                    (rect.bottom - rect.top).max(10),
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        } else if vis_changed {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
        }
    }
}

impl Drop for NtpSearchInput {
    fn drop(&mut self) {
        unsafe {
            if let Some(f) = self.font.take() {
                let _ = DeleteObject(f);
            }
            if let Some(b) = self.bg_brush.take() {
                let _ = DeleteObject(b);
            }
        }
    }
}

unsafe extern "system" fn ntp_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    ref_data: usize,
) -> LRESULT {
    if let Some(res) = crate::ui::omnibox::handle_edit_ctrl_shortcuts(hwnd, msg, wparam) {
        return res;
    }
    let parent = HWND(ref_data as *mut core::ffi::c_void);
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETFOCUS => {
            let _ = InvalidateRect(hwnd, None, false);
            let _ = PostMessageW(parent, WM_APP_NTP_FOCUS, WPARAM(1), LPARAM(0));
        }
        WM_KILLFOCUS => {
            let _ = InvalidateRect(hwnd, None, false);
            let _ = PostMessageW(parent, WM_APP_NTP_FOCUS, WPARAM(0), LPARAM(0));
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if crate::ui::omnibox::is_global_browser_shortcut_from_edit(vk) {
                let _ = PostMessageW(
                    parent,
                    crate::ui::omnibox::WM_APP_FORWARD_SHORTCUT,
                    WPARAM(vk as usize),
                    LPARAM(0),
                );
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                let _ = PostMessageW(parent, WM_APP_NTP_SUBMIT, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                let _ = PostMessageW(parent, WM_APP_NTP_ESCAPE, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
        }
        WM_CHAR if wparam.0 == '\r' as usize || wparam.0 == 0x1B => {
            return LRESULT(0);
        }
        WM_PAINT => {
            if GetWindowTextLengthW(hwnd) == 0 && GetFocus() != hwnd {
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                if !hdc.is_invalid() {
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    let fill = CreateSolidBrush(windows::Win32::Foundation::COLORREF(
                        NTP_BG_COLOR.load(Ordering::Relaxed),
                    ));
                    let _ = FillRect(hdc, &rc, fill);
                    let _ = DeleteObject(fill);
                    let font = SendMessageW(hwnd, WM_GETFONT, WPARAM(0), LPARAM(0)).0;
                    let old_font = if font != 0 {
                        Some(SelectObject(
                            hdc,
                            windows::Win32::Graphics::Gdi::HGDIOBJ(font as *mut _),
                        ))
                    } else {
                        None
                    };
                    rc.left += 2;
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(
                        hdc,
                        windows::Win32::Foundation::COLORREF(
                            NTP_MUTED_COLOR.load(Ordering::Relaxed),
                        ),
                    );
                    let mut text: Vec<u16> = "Search the web or enter address..."
                        .encode_utf16()
                        .collect();
                    let _ = DrawTextW(
                        hdc,
                        &mut text,
                        &mut rc,
                        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
                    );
                    if let Some(prev) = old_font {
                        let _ = SelectObject(hdc, prev);
                    }
                    let _ = EndPaint(hwnd, &ps);
                    return LRESULT(0);
                }
            }
            return DefSubclassProc(hwnd, msg, wparam, lparam);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NtpCustomCmd {
    BgChampagne,
    BgDimmed,
    BgSolid,
    BgCustom,
    BgReset,
    ToggleClock,
    ToggleDate,
    ToggleClock24h,
    ToggleShortcuts,
    ToggleRecent,
    CycleMotion,
    ClosePanel,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewTabHit {
    None,
    FocusSearch,
    SubmitSearch,
    OpenUrl(String),
    SwitchWorkspace(WorkspaceId),
    ToggleCustomize,
    ToggleRecent,
    AddShortcut,
    ShortcutMenu(usize),
    UndoRemove,
    HideRecent(String),
    OpenFullHistory,
    Custom(NtpCustomCmd),
}

#[derive(Default)]
pub struct WallpaperCache {
    loaded_path: Option<String>,
    loaded_blur_pct: u8,
    loaded_adj: (i8, i8, i8),
    bitmap: Option<(HBITMAP, i32, i32)>,
    raw_bgra: Option<(Vec<u8>, u32, u32)>,
    bgra: Option<(Vec<u8>, u32, u32)>,
    cache_key: u64,
}

impl Drop for WallpaperCache {
    fn drop(&mut self) {
        if let Some((bmp, _, _)) = self.bitmap.take() {
            if !bmp.is_invalid() {
                unsafe {
                    let _ = DeleteObject(bmp);
                }
            }
        }
    }
}

fn champagne_wallpaper_pixels() -> Option<&'static (Vec<u8>, u32, u32)> {
    static CHAMPAGNE: OnceLock<Option<(Vec<u8>, u32, u32)>> = OnceLock::new();
    CHAMPAGNE
        .get_or_init(|| {
            decode_image_bytes_bgra(include_bytes!("../../assets/branding/Champagne-Center.jpg"))
        })
        .as_ref()
}

impl WallpaperCache {
    pub fn get_or_load_bgra_adjusted(
        &mut self,
        path: Option<&str>,
        blur: f32,
        brightness: i8,
        contrast: i8,
        saturation: i8,
    ) -> Option<(u64, &[u8], u32, u32)> {
        let p = path.filter(|s| !s.trim().is_empty())?;
        let blur_pct = (blur.clamp(0.0, 1.0) * 100.0).round() as u8;
        let adj = (
            brightness.clamp(-30, 30),
            contrast.clamp(-30, 30),
            saturation.clamp(-30, 30),
        );
        if p == "builtin:champagne" && blur_pct <= 2 && adj == (0, 0, 0) {
            let (buf, w, h) = champagne_wallpaper_pixels()?;
            return Some((0x4348_414D_5041_474E, buf.as_slice(), *w, *h));
        }
        if self.loaded_path.as_deref() != Some(p) {
            if let Some((old, _, _)) = self.bitmap.take() {
                if !old.is_invalid() {
                    unsafe {
                        let _ = DeleteObject(old);
                    }
                }
            }
            self.loaded_path = Some(p.to_string());
            self.loaded_blur_pct = 255;
            if p == "builtin:champagne" {
                if let Some((buf, w, h)) = champagne_wallpaper_pixels() {
                    self.raw_bgra = Some((buf.clone(), *w, *h));
                }
                self.bitmap = None;
            } else if let Some(builtin_id) = p.strip_prefix("builtin:") {
                let (buf, w, h) = generate_builtin_wallpaper(builtin_id);
                self.raw_bgra = Some((buf, w, h));
                self.bitmap = None;
            } else if let Some((hbmp, w, h, bgra)) = load_wallpaper_hbitmap(p) {
                self.bitmap = Some((hbmp, w, h));
                self.raw_bgra = Some((bgra, w as u32, h as u32));
            } else {
                self.bitmap = None;
                self.raw_bgra = None;
                self.bgra = None;
            }
        }
        let (raw, w, h) = self.raw_bgra.as_ref()?;
        if self.loaded_blur_pct != blur_pct || self.loaded_adj != adj || self.bgra.is_none() {
            self.loaded_blur_pct = blur_pct;
            self.loaded_adj = adj;
            let mut out = raw.clone();
            if blur_pct > 2 {
                let radius = ((blur_pct as u32) / 14).clamp(1, 7) as usize;
                box_blur_bgra(&mut out, *w as usize, *h as usize, radius);
            }
            if adj != (0, 0, 0) {
                adjust_bgra_pixels(&mut out, adj.0, adj.1, adj.2);
            }
            let mut hash: u64 = 0x7777_0000_0000_0001
                ^ (blur_pct as u64)
                ^ ((adj.0 as u8 as u64) << 8)
                ^ ((adj.1 as u8 as u64) << 16)
                ^ ((adj.2 as u8 as u64) << 24);
            for b in p.bytes() {
                hash = hash.wrapping_mul(1099511628211).wrapping_add(b as u64);
            }
            self.cache_key = hash;
            self.bgra = Some((out, *w, *h));
        }
        self.bgra
            .as_ref()
            .map(|(v, bw, bh)| (self.cache_key, v.as_slice(), *bw, *bh))
    }
}

fn adjust_bgra_pixels(buf: &mut [u8], brightness: i8, contrast: i8, saturation: i8) {
    let b_off = brightness as f32 * 2.5;
    let c_fac = 1.0 + (contrast as f32 / 35.0);
    let s_fac = 1.0 + (saturation as f32 / 30.0);
    for px in buf.as_chunks_mut::<4>().0 {
        let mut b = px[0] as f32;
        let mut g = px[1] as f32;
        let mut r = px[2] as f32;
        if saturation != 0 {
            let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
            r = luma + (r - luma) * s_fac;
            g = luma + (g - luma) * s_fac;
            b = luma + (b - luma) * s_fac;
        }
        if contrast != 0 {
            r = (r - 128.0) * c_fac + 128.0;
            g = (g - 128.0) * c_fac + 128.0;
            b = (b - 128.0) * c_fac + 128.0;
        }
        if brightness != 0 {
            r += b_off;
            g += b_off;
            b += b_off;
        }
        px[0] = b.clamp(0.0, 255.0) as u8;
        px[1] = g.clamp(0.0, 255.0) as u8;
        px[2] = r.clamp(0.0, 255.0) as u8;
    }
}

fn decode_image_bytes_bgra(bytes: &[u8]) -> Option<(Vec<u8>, u32, u32)> {
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 {
            return None;
        }
        let conv = factory.CreateFormatConverter().ok()?;
        conv.Initialize(
            &frame,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeMedianCut,
        )
        .ok()?;
        let mut buf = vec![0u8; (w * h * 4) as usize];
        conv.CopyPixels(std::ptr::null(), w * 4, &mut buf).ok()?;
        Some((buf, w, h))
    }
}

fn generate_builtin_wallpaper(id: &str) -> (Vec<u8>, u32, u32) {
    let (w, h) = (480u32, 270u32);
    let (c0, c1, accent): ([f32; 3], [f32; 3], [f32; 3]) = match id {
        "ocean" => (
            [24.0, 56.0, 82.0],
            [16.0, 32.0, 50.0],
            [120.0, 185.0, 210.0],
        ),
        "forest" => (
            [26.0, 48.0, 36.0],
            [15.0, 26.0, 21.0],
            [126.0, 168.0, 134.0],
        ),
        "silk" => (
            [234.0, 224.0, 208.0],
            [198.0, 180.0, 155.0],
            [248.0, 244.0, 236.0],
        ),
        "dusk" => (
            [28.0, 26.0, 34.0],
            [16.0, 16.0, 20.0],
            [182.0, 155.0, 120.0],
        ),
        _ => (
            [235.0, 231.0, 222.0],
            [208.0, 202.0, 190.0],
            [182.0, 155.0, 120.0],
        ),
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let ty = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let tx = x as f32 / (w - 1) as f32;
            let wave = ((tx * 4.5 + ty * 2.2).sin() * 0.5 + 0.5) * 0.22;
            let diag = (tx * 0.45 + ty * 0.55).clamp(0.0, 1.0);
            let idx = ((y * w + x) * 4) as usize;
            for ch in 0..3 {
                let base = c0[ch] * (1.0 - diag) + c1[ch] * diag;
                let v = (base * (1.0 - wave) + accent[ch] * wave).clamp(0.0, 255.0) as u8;
                buf[idx + (2 - ch)] = v;
            }
            buf[idx + 3] = 255;
        }
    }
    (buf, w, h)
}

fn box_blur_bgra(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if w < 2 || h < 2 || radius == 0 {
        return;
    }
    let mut tmp = buf.to_vec();
    let div = (radius * 2 + 1) as u32;
    for y in 0..h {
        for x in 0..w {
            let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
            for dx in -(radius as isize)..=(radius as isize) {
                let sx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                let i = (y * w + sx) * 4;
                sb += buf[i] as u32;
                sg += buf[i + 1] as u32;
                sr += buf[i + 2] as u32;
            }
            let o = (y * w + x) * 4;
            tmp[o] = (sb / div) as u8;
            tmp[o + 1] = (sg / div) as u8;
            tmp[o + 2] = (sr / div) as u8;
        }
    }
    for y in 0..h {
        for x in 0..w {
            let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
            for dy in -(radius as isize)..=(radius as isize) {
                let sy = (y as isize + dy).clamp(0, (h - 1) as isize) as usize;
                let i = (sy * w + x) * 4;
                sb += tmp[i] as u32;
                sg += tmp[i + 1] as u32;
                sr += tmp[i + 2] as u32;
            }
            let o = (y * w + x) * 4;
            buf[o] = (sb / div) as u8;
            buf[o + 1] = (sg / div) as u8;
            buf[o + 2] = (sr / div) as u8;
        }
    }
}

#[cfg(windows)]
fn load_wallpaper_hbitmap(path: &str) -> Option<(HBITMAP, i32, i32, Vec<u8>)> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Gdi::{
        CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let hpath = HSTRING::from(path);
        let decoder = factory
            .CreateDecoderFromFilename(&hpath, None, GENERIC_READ, WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hbmp);
            return None;
        }
        let stride = w * 4;
        let slice = std::slice::from_raw_parts_mut(bits as *mut u8, (stride * h) as usize);
        if converter
            .CopyPixels(std::ptr::null(), stride, slice)
            .is_err()
        {
            let _ = DeleteObject(hbmp);
            return None;
        }
        Some((hbmp, w as i32, h as i32, slice.to_vec()))
    }
}

#[derive(Default)]
pub struct NewTabLayout {
    pub area: RECT,
    pub spec_scale: f32,
    pub shortcut_shape: ShortcutShape,
    pub omnibox_style: OmniboxStylePreset,
    pub show_greeting: bool,
    pub wallpaper_brightness: i8,
    pub wallpaper_contrast: i8,
    pub wallpaper_saturation: i8,
    pub wallpaper_fit: WallpaperFit,
    pub clock_rect: RECT,
    pub wordmark_rect: RECT,
    pub search_box: RECT,
    pub search_edit_rect: RECT,
    pub go_rect: RECT,
    pub ws_pills: Vec<(WorkspaceId, RECT)>,
    pub shortcut_cards: Vec<(String, String, RECT, RECT, u32)>,
    pub shortcut_menu_rects: Vec<(usize, RECT)>,
    pub add_shortcut_rect: (RECT, RECT, u32),
    pub recent_btn_rect: RECT,
    pub customize_rect: RECT,
    pub undo_rect: RECT,
    pub recent_panel_rect: RECT,
    pub recent_item_rects: Vec<(String, String, RECT)>,
    pub recent_hide_rects: Vec<(String, RECT)>,
    pub recent_full_history_rect: RECT,
    pub customize_panel_rect: RECT,
    pub customize_btn_rects: Vec<(NtpCustomCmd, String, bool, RECT)>,
    pub max_scroll: i32,
}

impl NewTabLayout {
    #[allow(clippy::too_many_arguments)]
    pub fn compute_with_settings(
        area: RECT,
        dpi: u32,
        cfg: &NewTabConfig,
        ui: &BrowserSettings,
        workspaces: &[Workspace],
        recent: &[(String, String)],
        is_private: bool,
        recent_open: bool,
        customize_open: bool,
        scroll_y: i32,
    ) -> Self {
        let dpi_s = (dpi as f32 / 96.0).max(1.0);
        let to_px = |dp: f32| (dp * dpi_s).round() as i32;
        let w_dp = ((area.right - area.left) as f32 / dpi_s).max(128.0);
        let h_dp = ((area.bottom - area.top) as f32 / dpi_s).max(200.0);

        let visible_sc = if cfg.show_shortcuts {
            cfg.shortcuts.len() + 1
        } else {
            0
        };
        let Some(l) = layout::Layout::calculate_with_options(
            w_dp,
            h_dp,
            visible_sc,
            cfg.show_clock,
            ui.ntp_layout,
            ui.shortcut_size_dp.max(cfg.shortcut_size_dp as i32),
        ) else {
            return Self::default();
        };

        let max_scroll = ((l.scroll_height - h_dp).max(0.0) * dpi_s).round() as i32;
        let scroll = scroll_y.clamp(0, max_scroll);
        let ox = area.left;
        let oy = area.top - scroll;
        let dp_rect = |r: layout::Rect| RECT {
            left: ox + to_px(r.x),
            top: oy + to_px(r.y),
            right: ox + to_px(r.x + r.w),
            bottom: oy + to_px(r.y + r.h),
        };

        let clock_rect = RECT {
            left: ox + to_px(l.header_origin.0),
            top: oy + to_px(l.header_origin.1),
            right: ox + to_px(l.header_origin.0 + 460.0),
            bottom: oy + to_px(l.header_origin.1 + 42.0 * l.scale),
        };
        let wordmark_rect = dp_rect(l.wordmark);
        let search_box = dp_rect(l.search);
        let go_rect = dp_rect(l.go);
        let g_pad = to_px(18.0 * l.scale);
        let g_sz = to_px(22.0 * l.scale);
        let edit_h = to_px(21.0);
        let search_edit_rect = RECT {
            left: search_box.left + g_pad + g_sz + to_px(14.0 * l.scale),
            top: search_box.top + ((search_box.bottom - search_box.top) - edit_h) / 2,
            right: (go_rect.left - to_px(12.0 * l.scale)).max(search_box.left + 80),
            bottom: search_box.top + ((search_box.bottom - search_box.top) + edit_h) / 2,
        };

        let mut shortcut_cards = Vec::new();
        let mut shortcut_menu_rects = Vec::new();
        let mut add_shortcut_rect = (RECT::default(), RECT::default(), 100);
        if cfg.show_shortcuts {
            for (idx, sc) in cfg.shortcuts.iter().enumerate() {
                if let Some(s) = l.shortcut(idx) {
                    shortcut_cards.push((
                        sc.title.clone(),
                        sc.url.clone(),
                        dp_rect(s.hit),
                        dp_rect(s.icon),
                        s.delay_ms,
                    ));
                    shortcut_menu_rects.push((idx, dp_rect(s.edit)));
                }
            }
            if let Some(add_s) = l.shortcut(cfg.shortcuts.len()) {
                add_shortcut_rect = (dp_rect(add_s.hit), dp_rect(add_s.icon), add_s.delay_ms);
            }
        }

        let mut ws_pills = Vec::new();
        if !is_private && workspaces.len() > 1 {
            let mut wx = wordmark_rect.left;
            let wy = clock_rect.bottom + to_px(10.0);
            let pw = to_px(96.0);
            let ph = to_px(26.0);
            for ws in workspaces {
                ws_pills.push((
                    ws.id,
                    RECT {
                        left: wx,
                        top: wy,
                        right: wx + pw,
                        bottom: wy + ph,
                    },
                ));
                wx += pw + to_px(8.0);
            }
        }

        let fy_top = oy + to_px(l.footer_baseline - 24.0);
        let fy_bot = oy + to_px(l.footer_baseline + 8.0);
        let recent_btn_rect = if !is_private && cfg.show_recent {
            RECT {
                left: ox + to_px(l.footer_inset),
                top: fy_top,
                right: ox + to_px(l.footer_inset + 114.0),
                bottom: fy_bot,
            }
        } else {
            RECT::default()
        };
        let customize_rect = RECT {
            left: area.right - to_px(l.footer_inset + 116.0),
            top: fy_top,
            right: area.right - to_px(l.footer_inset),
            bottom: fy_bot,
        };
        let cx = (area.left + area.right) / 2;
        let undo_rect = RECT {
            left: cx - to_px(130.0),
            top: fy_top,
            right: cx + to_px(130.0),
            bottom: fy_bot,
        };

        let mut recent_panel_rect = RECT::default();
        let mut recent_item_rects = Vec::new();
        let mut recent_hide_rects = Vec::new();
        let mut recent_full_history_rect = RECT::default();
        if recent_open && !is_private && cfg.show_recent {
            let pw = to_px(330.0).min((area.right - area.left) - to_px(32.0));
            let rows = recent.len().min(6);
            let ph = to_px(84.0 + (rows.max(1) as f32) * 38.0);
            let pl = recent_btn_rect.left;
            let pb = recent_btn_rect.top - to_px(10.0);
            recent_panel_rect = RECT {
                left: pl,
                top: (pb - ph).max(area.top + to_px(16.0)),
                right: pl + pw,
                bottom: pb,
            };
            let mut ry = recent_panel_rect.top + to_px(40.0);
            let rm_sz = to_px(22.0);
            for (url, title) in recent.iter().take(6) {
                let lbl = if title.is_empty() { url } else { title };
                let row_r = RECT {
                    left: recent_panel_rect.left + to_px(10.0),
                    top: ry,
                    right: recent_panel_rect.right - to_px(36.0),
                    bottom: ry + to_px(32.0),
                };
                let rm_r = RECT {
                    left: row_r.right + to_px(4.0),
                    top: ry + to_px(5.0),
                    right: row_r.right + to_px(4.0) + rm_sz,
                    bottom: ry + to_px(5.0) + rm_sz,
                };
                recent_item_rects.push((lbl.clone(), url.clone(), row_r));
                recent_hide_rects.push((url.clone(), rm_r));
                ry += to_px(36.0);
            }
            recent_full_history_rect = RECT {
                left: recent_panel_rect.left + to_px(14.0),
                top: recent_panel_rect.bottom - to_px(34.0),
                right: recent_panel_rect.right - to_px(14.0),
                bottom: recent_panel_rect.bottom - to_px(10.0),
            };
        }

        let mut customize_panel_rect = RECT::default();
        let mut customize_btn_rects = Vec::new();
        if customize_open {
            let pw = to_px(340.0).min((area.right - area.left) - to_px(32.0));
            let ph = to_px(266.0);
            let pr = customize_rect.right;
            let pb = customize_rect.top - to_px(10.0);
            customize_panel_rect = RECT {
                left: (pr - pw).max(area.left + to_px(16.0)),
                top: (pb - ph).max(area.top + to_px(16.0)),
                right: pr,
                bottom: pb,
            };
            let px0 = customize_panel_rect.left + to_px(16.0);
            let pw_in = (customize_panel_rect.right - customize_panel_rect.left) - to_px(32.0);
            let mut cy = customize_panel_rect.top + to_px(44.0);
            let bh = to_px(28.0);
            let gap = to_px(6.0);

            let add_row = |rects: &mut Vec<(NtpCustomCmd, String, bool, RECT)>,
                           y: &mut i32,
                           items: Vec<(NtpCustomCmd, &str, bool)>| {
                let n = items.len() as i32;
                let bw = (pw_in - gap * (n - 1)) / n;
                let mut bx = px0;
                for (cmd, lbl, active) in items {
                    rects.push((
                        cmd,
                        lbl.to_string(),
                        active,
                        RECT {
                            left: bx,
                            top: *y,
                            right: bx + bw,
                            bottom: *y + bh,
                        },
                    ));
                    bx += bw + gap;
                }
                *y += bh + to_px(10.0);
            };

            let is_champagne = cfg.wallpaper_path.as_deref() == Some("builtin:champagne")
                && cfg.wallpaper_dim < 0.05;
            let is_dimmed = cfg.wallpaper_path.as_deref() == Some("builtin:champagne")
                && cfg.wallpaper_dim >= 0.05;
            let is_solid = cfg.wallpaper_path.is_none();
            let is_custom = cfg
                .wallpaper_path
                .as_deref()
                .is_some_and(|p| p != "builtin:champagne");

            add_row(
                &mut customize_btn_rects,
                &mut cy,
                vec![
                    (NtpCustomCmd::BgChampagne, "Champagne", is_champagne),
                    (NtpCustomCmd::BgDimmed, "Dimmed", is_dimmed),
                    (NtpCustomCmd::BgSolid, "Solid", is_solid),
                ],
            );
            add_row(
                &mut customize_btn_rects,
                &mut cy,
                vec![
                    (NtpCustomCmd::BgCustom, "Upload Custom...", is_custom),
                    (NtpCustomCmd::BgReset, "Reset Default", false),
                ],
            );
            cy += to_px(6.0);
            add_row(
                &mut customize_btn_rects,
                &mut cy,
                vec![
                    (NtpCustomCmd::ToggleClock, "Clock", cfg.show_clock),
                    (NtpCustomCmd::ToggleDate, "Date", cfg.show_date),
                    (NtpCustomCmd::ToggleClock24h, "24-Hour", cfg.clock_24h),
                ],
            );
            add_row(
                &mut customize_btn_rects,
                &mut cy,
                vec![
                    (
                        NtpCustomCmd::ToggleShortcuts,
                        "Shortcuts",
                        cfg.show_shortcuts,
                    ),
                    (NtpCustomCmd::ToggleRecent, "Recent", cfg.show_recent),
                ],
            );
            add_row(
                &mut customize_btn_rects,
                &mut cy,
                vec![
                    (NtpCustomCmd::CycleMotion, "Toggle Motion", true),
                    (NtpCustomCmd::ClosePanel, "Done", false),
                ],
            );
        }

        Self {
            area,
            spec_scale: l.scale,
            shortcut_shape: ui.shortcut_shape,
            omnibox_style: ui.omnibox_style,
            show_greeting: ui.show_greeting,
            wallpaper_brightness: ui.wallpaper_brightness,
            wallpaper_contrast: ui.wallpaper_contrast,
            wallpaper_saturation: ui.wallpaper_saturation,
            wallpaper_fit: ui.wallpaper_fit,
            clock_rect,
            wordmark_rect,
            search_box,
            search_edit_rect,
            go_rect,
            ws_pills,
            shortcut_cards,
            shortcut_menu_rects,
            add_shortcut_rect,
            recent_btn_rect,
            customize_rect,
            undo_rect,
            recent_panel_rect,
            recent_item_rects,
            recent_hide_rects,
            recent_full_history_rect,
            customize_panel_rect,
            customize_btn_rects,
            max_scroll,
        }
    }

    pub fn shortcut_index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.shortcut_cards
            .iter()
            .position(|(_, _, hr, _, _)| pt_in_rect(*hr, x, y))
    }

    pub fn hit_test(&self, x: i32, y: i32) -> NewTabHit {
        if !pt_in_rect(self.area, x, y) {
            return NewTabHit::None;
        }
        if self.customize_panel_rect.right > self.customize_panel_rect.left
            && pt_in_rect(self.customize_panel_rect, x, y)
        {
            for (cmd, _, _, r) in &self.customize_btn_rects {
                if pt_in_rect(*r, x, y) {
                    return NewTabHit::Custom(cmd.clone());
                }
            }
            return NewTabHit::None;
        }
        if self.recent_panel_rect.right > self.recent_panel_rect.left
            && pt_in_rect(self.recent_panel_rect, x, y)
        {
            if pt_in_rect(self.recent_full_history_rect, x, y) {
                return NewTabHit::OpenFullHistory;
            }
            for (url, hr) in &self.recent_hide_rects {
                if pt_in_rect(*hr, x, y) {
                    return NewTabHit::HideRecent(url.clone());
                }
            }
            for (_, url, r) in &self.recent_item_rects {
                if pt_in_rect(*r, x, y) {
                    return NewTabHit::OpenUrl(url.clone());
                }
            }
            return NewTabHit::None;
        }
        if pt_in_rect(self.customize_rect, x, y) {
            return NewTabHit::ToggleCustomize;
        }
        if self.recent_btn_rect.right > self.recent_btn_rect.left
            && pt_in_rect(self.recent_btn_rect, x, y)
        {
            return NewTabHit::ToggleRecent;
        }
        if pt_in_rect(self.undo_rect, x, y) {
            return NewTabHit::UndoRemove;
        }
        if pt_in_rect(self.go_rect, x, y) {
            return NewTabHit::SubmitSearch;
        }
        if pt_in_rect(self.search_box, x, y) {
            return NewTabHit::FocusSearch;
        }
        if self.add_shortcut_rect.0.right > self.add_shortcut_rect.0.left
            && pt_in_rect(self.add_shortcut_rect.0, x, y)
        {
            return NewTabHit::AddShortcut;
        }
        for (id, r) in &self.ws_pills {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::SwitchWorkspace(*id);
            }
        }
        for (idx, mr) in &self.shortcut_menu_rects {
            if pt_in_rect(*mr, x, y) {
                return NewTabHit::ShortcutMenu(*idx);
            }
        }
        for (_, url, hr, _, _) in &self.shortcut_cards {
            if pt_in_rect(*hr, x, y) {
                return NewTabHit::OpenUrl(url.clone());
            }
        }
        NewTabHit::None
    }
}

pub fn format_ntp_clock_and_date(use_24h: bool) -> (String, String) {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st: SYSTEMTIME = unsafe { GetLocalTime() };
    let time_str = if use_24h {
        format!("{:02}:{:02}", st.wHour, st.wMinute)
    } else {
        let h12 = match st.wHour % 12 {
            0 => 12,
            h => h,
        };
        let ampm = if st.wHour < 12 { "AM" } else { "PM" };
        format!("{h12}:{:02} {ampm}", st.wMinute)
    };
    let dow = match st.wDayOfWeek {
        0 => "Sunday",
        1 => "Monday",
        2 => "Tuesday",
        3 => "Wednesday",
        4 => "Thursday",
        5 => "Friday",
        _ => "Saturday",
    };
    let mon = match st.wMonth {
        1 => "January",
        2 => "February",
        3 => "March",
        4 => "April",
        5 => "May",
        6 => "June",
        7 => "July",
        8 => "August",
        9 => "September",
        10 => "October",
        11 => "November",
        _ => "December",
    };
    let date_str = format!("{dow}, {} {mon}", st.wDay);
    (time_str, date_str)
}

unsafe fn draw_wallpaper_fitted(
    d2d: &mut D2dRenderer,
    key: u64,
    bgra: &[u8],
    bw: u32,
    bh: u32,
    area: RECT,
    fit: WallpaperFit,
) {
    let dw = (area.right - area.left).max(1) as f32;
    let dh = (area.bottom - area.top).max(1) as f32;
    let sw = bw.max(1) as f32;
    let sh = bh.max(1) as f32;
    match fit {
        WallpaperFit::Stretch => {
            let src = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: sw,
                bottom: sh,
            };
            let dest = D2D_RECT_F {
                left: area.left as f32,
                top: area.top as f32,
                right: area.right as f32,
                bottom: area.bottom as f32,
            };
            d2d.draw_bgra_bitmap_cropped(key, bw, bh, bgra, src, dest, 1.0);
        }
        WallpaperFit::Fit => {
            let scale = (dw / sw).min(dh / sh);
            let rw = sw * scale;
            let rh = sh * scale;
            let dx = area.left as f32 + (dw - rw) * 0.5;
            let dy = area.top as f32 + (dh - rh) * 0.5;
            let src = D2D_RECT_F {
                left: 0.0,
                top: 0.0,
                right: sw,
                bottom: sh,
            };
            let dest = D2D_RECT_F {
                left: dx,
                top: dy,
                right: dx + rw,
                bottom: dy + rh,
            };
            d2d.draw_bgra_bitmap_cropped(key, bw, bh, bgra, src, dest, 1.0);
        }
        WallpaperFit::Center => {
            let vis_w = dw.min(sw);
            let vis_h = dh.min(sh);
            let sx = ((sw - vis_w) * 0.5).max(0.0);
            let sy = ((sh - vis_h) * 0.5).max(0.0);
            let dx = area.left as f32 + ((dw - vis_w) * 0.5).max(0.0);
            let dy = area.top as f32 + ((dh - vis_h) * 0.5).max(0.0);
            let src = D2D_RECT_F {
                left: sx,
                top: sy,
                right: (sx + vis_w).min(sw),
                bottom: (sy + vis_h).min(sh),
            };
            let dest = D2D_RECT_F {
                left: dx,
                top: dy,
                right: dx + vis_w,
                bottom: dy + vis_h,
            };
            d2d.draw_bgra_bitmap_cropped(key, bw, bh, bgra, src, dest, 1.0);
        }
        WallpaperFit::Fill => {
            let scale = (dw / sw).max(dh / sh);
            let vis_w = dw / scale;
            let vis_h = dh / scale;
            let sx = ((sw - vis_w).max(0.0)) * 0.50;
            let sy = ((sh - vis_h).max(0.0)) * 0.45;
            let src = D2D_RECT_F {
                left: sx,
                top: sy,
                right: (sx + vis_w).min(sw),
                bottom: (sy + vis_h).min(sh),
            };
            let dest = D2D_RECT_F {
                left: area.left as f32,
                top: area.top as f32,
                right: area.right as f32,
                bottom: area.bottom as f32,
            };
            d2d.draw_bgra_bitmap_cropped(key, bw, bh, bgra, src, dest, 1.0);
        }
    }
}

fn contextual_greeting() -> &'static str {
    use windows::Win32::System::SystemInformation::GetLocalTime;
    let st = unsafe { GetLocalTime() };
    if st.wHour < 12 {
        "Good morning"
    } else if st.wHour < 17 {
        "Good afternoon"
    } else {
        "Good evening"
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_new_tab_d2d(
    d2d: &mut D2dRenderer,
    layout: &NewTabLayout,
    dpi: u32,
    cfg: &NewTabConfig,
    workspaces: &[Workspace],
    active_ws: WorkspaceId,
    palette: &ThemePalette,
    wallpapers: &mut WallpaperCache,
    favicons: &FaviconCache,
    is_private: bool,
    motion: &MotionState,
    now: std::time::Instant,
    hovered_shortcut: Option<usize>,
    search_focused: bool,
    recent_open: bool,
    customize_open: bool,
    undo_banner: Option<&str>,
) {
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let w_dp = (layout.area.right - layout.area.left) as f32 / dpi_s;
    let tight = w_dp < 760.0;
    let animate = motion.ntp_entrance_t.is_active(now);
    let elapsed_ms = if animate {
        (motion.ntp_entrance_t.value_at(now) * 511.0).round() as u32
    } else {
        600
    };
    let hover_t = motion.ntp_hover_t.value_at(now);

    // 1. Background (Solid, NewTabStyle gradient, or full-bleed Champagne / custom wallpaper)
    if cfg.background_rgb.is_some() {
        d2d.fill_rect(
            layout.area,
            cfg.background_rgb
                .filter(|_| !is_private)
                .map(rgb_to_colorref)
                .unwrap_or(palette.window_bg),
            1.0,
        );
    } else if !is_private && cfg.style != crate::core::theme::NewTabStyle::Default {
        let (top_c, bot_c) = palette.ntp_gradient(cfg.style);
        d2d.fill_linear_gradient_rect(layout.area, top_c, bot_c);
    } else {
        d2d.fill_rect(layout.area, palette.window_bg, 1.0);
    }

    let mut has_wallpaper = false;
    if !is_private {
        if let Some((key, bgra, bw, bh)) = wallpapers.get_or_load_bgra_adjusted(
            cfg.wallpaper_path.as_deref(),
            cfg.wallpaper_blur,
            layout.wallpaper_brightness,
            layout.wallpaper_contrast,
            layout.wallpaper_saturation,
        ) {
            has_wallpaper = true;
            draw_wallpaper_fitted(d2d, key, bgra, bw, bh, layout.area, layout.wallpaper_fit);
            if tight {
                d2d.fill_rect(layout.area, rgb_to_colorref(0x0D0D0F), 0.48);
            }
            if cfg.wallpaper_dim > 0.01 {
                d2d.fill_rect(
                    layout.area,
                    rgb_to_colorref(0x000000),
                    cfg.wallpaper_dim.clamp(0.0, 0.85),
                );
            }
        }
    } else {
        let (top_c, bot_c) = palette.ntp_gradient(crate::core::theme::NewTabStyle::Default);
        d2d.fill_linear_gradient_rect(layout.area, top_c, bot_c);
    }

    let scrim_h = ((layout.area.bottom - layout.area.top) as f32 * 0.30).round() as i32;
    d2d.fill_linear_gradient_rect_alpha(
        RECT {
            left: layout.area.left,
            top: layout.area.bottom - scrim_h,
            right: layout.area.right,
            bottom: layout.area.bottom,
        },
        rgb_to_colorref(0x0D0D0F),
        0.0,
        rgb_to_colorref(0x0D0D0F),
        0.61,
        0.0,
    );

    let ivory = if has_wallpaper {
        rgb_to_colorref(0xF8F6F2)
    } else {
        palette.text_primary
    };
    let muted = if has_wallpaper {
        rgb_to_colorref(0xB8B5AE)
    } else {
        palette.text_muted
    };
    let champagne = palette.accent;

    // 2. Upper-left Clock & Date
    let (wm_alpha, wm_dy) = layout::intro(layout::Part::Wordmark, elapsed_ms, animate);
    if cfg.show_clock {
        let (time_str, date_str) = format_ntp_clock_and_date(cfg.clock_24h);
        let clk_r = RECT {
            left: layout.clock_rect.left,
            top: layout.clock_rect.top,
            right: layout.clock_rect.left + scale_px(108, dpi),
            bottom: layout.clock_rect.bottom,
        };
        d2d.draw_text_sized(
            &time_str,
            clk_r,
            ivory,
            wm_alpha,
            34.0 * layout.spec_scale * dpi_s,
            true,
            TextAlign::Left,
        );
        if cfg.show_date {
            let sep_x = (clk_r.right + scale_px(8, dpi)) as f32;
            d2d.draw_line(
                sep_x,
                (clk_r.top + scale_px(10, dpi)) as f32,
                sep_x,
                (clk_r.bottom - scale_px(10, dpi)) as f32,
                ivory,
                0.28 * wm_alpha,
                1.0,
            );
            let dt_r = RECT {
                left: clk_r.right + scale_px(22, dpi),
                top: clk_r.top,
                right: layout.clock_rect.right + scale_px(80, dpi),
                bottom: clk_r.bottom,
            };
            d2d.draw_text_sized(
                &date_str,
                dt_r,
                muted,
                wm_alpha,
                15.0 * layout.spec_scale * dpi_s,
                false,
                TextAlign::Left,
            );
        }
    }

    // 3. Large Veloce Wordmark + optional contextual greeting
    if cfg.show_brand || is_private {
        let dy = (wm_dy * dpi_s).round();
        let dest = D2D_RECT_F {
            left: layout.wordmark_rect.left as f32,
            top: layout.wordmark_rect.top as f32 + dy,
            right: layout.wordmark_rect.right as f32,
            bottom: layout.wordmark_rect.bottom as f32 + dy,
        };
        d2d.draw_brand_wordmark_cropped(dest, wm_alpha);
    }
    if layout.show_greeting && !is_private {
        let greet_r = RECT {
            left: layout.search_box.left,
            top: layout.search_box.top - scale_px(26, dpi),
            right: layout.search_box.right,
            bottom: layout.search_box.top - scale_px(4, dpi),
        };
        d2d.draw_text_sized(
            contextual_greeting(),
            greet_r,
            muted,
            wm_alpha,
            14.0 * layout.spec_scale * dpi_s,
            false,
            TextAlign::Center,
        );
    }

    // 4. Capsule Google Search Bar
    let (sb_alpha, sb_dy) = layout::intro(layout::Part::Search, elapsed_ms, animate);
    let s_dy = (sb_dy * dpi_s).round() as i32;
    let sb = RECT {
        left: layout.search_box.left,
        top: layout.search_box.top + s_dy,
        right: layout.search_box.right,
        bottom: layout.search_box.bottom + s_dy,
    };
    let sb_rad = match layout.omnibox_style {
        OmniboxStylePreset::Capsule => (sb.bottom - sb.top) as f32 * 0.5,
        OmniboxStylePreset::Rounded => 14.0 * dpi_s,
        OmniboxStylePreset::Classic => 8.0 * dpi_s,
        OmniboxStylePreset::Compact => 10.0 * dpi_s,
    };
    d2d.fill_rounded_rect(sb, sb_rad, palette.input_bg, sb_alpha);
    d2d.stroke_rounded_rect(
        sb,
        sb_rad,
        if search_focused {
            champagne
        } else {
            palette.input_border
        },
        if search_focused { 0.85 } else { 0.55 } * sb_alpha,
        if search_focused { 1.5 } else { 1.0 },
    );
    let g_sz = scale_px((22.0 * layout.spec_scale) as i32, dpi);
    let g_r = RECT {
        left: sb.left + scale_px((18.0 * layout.spec_scale) as i32, dpi),
        top: sb.top + ((sb.bottom - sb.top) - g_sz) / 2,
        right: sb.left + scale_px((18.0 * layout.spec_scale) as i32, dpi) + g_sz,
        bottom: sb.top + ((sb.bottom - sb.top) + g_sz) / 2,
    };
    d2d.draw_icon(
        VectorIcon::Search,
        g_r,
        champagne,
        0.92 * sb_alpha,
        dpi_s * layout.spec_scale,
    );

    let go = RECT {
        left: layout.go_rect.left,
        top: layout.go_rect.top + s_dy,
        right: layout.go_rect.right,
        bottom: layout.go_rect.bottom + s_dy,
    };
    let go_rad = (go.right - go.left) as f32 * 0.5;
    d2d.fill_rounded_rect(go, go_rad, champagne, 0.96 * sb_alpha);
    d2d.draw_icon(
        VectorIcon::ArrowRight,
        go,
        palette.accent_text,
        sb_alpha,
        dpi_s * layout.spec_scale,
    );

    // 5. Circular Shortcuts + Dashed Add button
    for (idx, (title, url, hr, ir, delay_ms)) in layout.shortcut_cards.iter().enumerate() {
        let (sc_alpha, sc_dy) = layout::intro(
            layout::Part::Shortcut {
                delay_ms: *delay_ms,
            },
            elapsed_ms,
            animate,
        );
        let is_hov = hovered_shortcut == Some(idx);
        let lift = if is_hov {
            (hover_t * 4.0 * dpi_s).round() as i32
        } else {
            0
        };
        let dy = (sc_dy * dpi_s).round() as i32;
        let icon_r = RECT {
            left: ir.left,
            top: ir.top + dy - lift,
            right: ir.right,
            bottom: ir.bottom + dy - lift,
        };
        let c_rad = match layout.shortcut_shape {
            ShortcutShape::Circle => (icon_r.right - icon_r.left) as f32 * 0.5,
            ShortcutShape::RoundedSquare => 14.0 * dpi_s * layout.spec_scale,
            ShortcutShape::Minimal => 10.0 * dpi_s * layout.spec_scale,
        };
        if layout.shortcut_shape != ShortcutShape::Minimal || is_hov {
            d2d.fill_rounded_rect(
                icon_r,
                c_rad,
                rgb_to_colorref(0xFFFFFF),
                (if is_hov { 0.14 } else { 0.09 }) * sc_alpha,
            );
            d2d.stroke_rounded_rect(
                icon_r,
                c_rad,
                if is_hov {
                    champagne
                } else {
                    rgb_to_colorref(0xFFFFFF)
                },
                (if is_hov { 0.65 } else { 0.12 }) * sc_alpha,
                1.0,
            );
        }

        let fav_sz = scale_px((27.0 * layout.spec_scale) as i32, dpi);
        let fav_r = RECT {
            left: icon_r.left + ((icon_r.right - icon_r.left) - fav_sz) / 2,
            top: icon_r.top + ((icon_r.bottom - icon_r.top) - fav_sz) / 2,
            right: icon_r.left + ((icon_r.right - icon_r.left) + fav_sz) / 2,
            bottom: icon_r.top + ((icon_r.bottom - icon_r.top) + fav_sz) / 2,
        };
        if let Some(fav) = favicons.get_for_domain(url) {
            let mut key: u64 = 0xFA00_0000_0000_0000;
            for b in url.bytes() {
                key = key.wrapping_mul(131).wrapping_add(b as u64);
            }
            d2d.draw_bgra_bitmap(
                key,
                fav.width as u32,
                fav.height as u32,
                &fav.bgra,
                fav_r,
                sc_alpha,
            );
        } else {
            let mono = title
                .chars()
                .next()
                .unwrap_or('V')
                .to_ascii_uppercase()
                .to_string();
            d2d.draw_text_sized(
                &mono,
                fav_r,
                ivory,
                sc_alpha,
                16.0 * layout.spec_scale * dpi_s,
                false,
                TextAlign::Center,
            );
        }

        if is_hov {
            if let Some((_, mr)) = layout.shortcut_menu_rects.get(idx) {
                let mrr = RECT {
                    left: mr.left,
                    top: mr.top + dy - lift,
                    right: mr.right,
                    bottom: mr.bottom + dy - lift,
                };
                d2d.fill_rounded_rect(
                    mrr,
                    (mrr.right - mrr.left) as f32 * 0.5,
                    rgb_to_colorref(0x282A30),
                    0.92 * sc_alpha,
                );
                d2d.draw_text_scaled(
                    "...",
                    mrr,
                    ivory,
                    sc_alpha,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            }
        }

        let lbl_r = RECT {
            left: hr.left,
            top: ir.bottom + scale_px(6, dpi) + dy,
            right: hr.right,
            bottom: hr.bottom + dy + scale_px(4, dpi),
        };
        d2d.draw_text_sized(
            title,
            lbl_r,
            ivory,
            0.92 * sc_alpha,
            14.0 * layout.spec_scale * dpi_s,
            false,
            TextAlign::Center,
        );
    }

    if layout.add_shortcut_rect.0.right > layout.add_shortcut_rect.0.left {
        let (hr, ir, delay_ms) = layout.add_shortcut_rect;
        let (ad_alpha, ad_dy) =
            layout::intro(layout::Part::Shortcut { delay_ms }, elapsed_ms, animate);
        let dy = (ad_dy * dpi_s).round() as i32;
        let icon_r = RECT {
            left: ir.left,
            top: ir.top + dy,
            right: ir.right,
            bottom: ir.bottom + dy,
        };
        let c_rad = (icon_r.right - icon_r.left) as f32 * 0.5;
        d2d.fill_rounded_rect(icon_r, c_rad, rgb_to_colorref(0xFFFFFF), 0.05 * ad_alpha);
        d2d.stroke_dashed_circle(
            icon_r,
            rgb_to_colorref(0xFFFFFF),
            0.35 * ad_alpha,
            1.2,
            dpi_s,
        );
        d2d.draw_icon(
            VectorIcon::Plus,
            icon_r,
            ivory,
            0.85 * ad_alpha,
            dpi_s * layout.spec_scale,
        );
        let lbl_r = RECT {
            left: hr.left,
            top: ir.bottom + scale_px(6, dpi) + dy,
            right: hr.right,
            bottom: hr.bottom + dy + scale_px(4, dpi),
        };
        d2d.draw_text_sized(
            "Add",
            lbl_r,
            muted,
            ad_alpha,
            14.0 * layout.spec_scale * dpi_s,
            false,
            TextAlign::Center,
        );
    }

    if !is_private {
        for (ws_id, r) in &layout.ws_pills {
            if let Some(ws) = workspaces.iter().find(|w| w.id == *ws_id) {
                let active = *ws_id == active_ws;
                d2d.fill_rounded_rect(
                    *r,
                    13.0 * dpi_s,
                    if active {
                        rgb_to_colorref(ws.color_rgb)
                    } else {
                        rgb_to_colorref(0x23252A)
                    },
                    0.9,
                );
                d2d.draw_text_scaled(
                    &format!("{} {}", ws.icon, ws.name),
                    *r,
                    ivory,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            }
        }
    }

    // 6. Footer controls: Recent (bottom-left) & Customize (bottom-right)
    if layout.recent_btn_rect.right > layout.recent_btn_rect.left {
        let rr = layout.recent_btn_rect;
        let ic_sz = scale_px(18, dpi);
        d2d.draw_icon(
            VectorIcon::History,
            RECT {
                left: rr.left,
                top: rr.top + ((rr.bottom - rr.top) - ic_sz) / 2,
                right: rr.left + ic_sz,
                bottom: rr.top + ((rr.bottom - rr.top) + ic_sz) / 2,
            },
            muted,
            0.95,
            dpi_s,
        );
        d2d.draw_text_sized(
            "Recent",
            RECT {
                left: rr.left + ic_sz + scale_px(8, dpi),
                top: rr.top,
                right: rr.right - scale_px(18, dpi),
                bottom: rr.bottom,
            },
            ivory,
            0.95,
            14.0 * layout.spec_scale * dpi_s,
            false,
            TextAlign::Left,
        );
        d2d.draw_icon(
            if recent_open {
                VectorIcon::ChevronDown
            } else {
                VectorIcon::ChevronUp
            },
            RECT {
                left: rr.right - scale_px(16, dpi),
                top: rr.top,
                right: rr.right,
                bottom: rr.bottom,
            },
            muted,
            0.9,
            dpi_s * 0.85,
        );
    }

    let cr = layout.customize_rect;
    let c_ic = scale_px(18, dpi);
    d2d.draw_icon(
        VectorIcon::Sliders,
        RECT {
            left: cr.left,
            top: cr.top + ((cr.bottom - cr.top) - c_ic) / 2,
            right: cr.left + c_ic,
            bottom: cr.top + ((cr.bottom - cr.top) + c_ic) / 2,
        },
        muted,
        0.95,
        dpi_s,
    );
    d2d.draw_text_sized(
        "Customize",
        RECT {
            left: cr.left + c_ic + scale_px(8, dpi),
            top: cr.top,
            right: cr.right,
            bottom: cr.bottom,
        },
        ivory,
        0.95,
        14.0 * layout.spec_scale * dpi_s,
        false,
        TextAlign::Left,
    );

    if let Some(msg) = undo_banner {
        d2d.fill_rounded_rect(
            layout.undo_rect,
            16.0 * dpi_s,
            rgb_to_colorref(0x23252A),
            0.96,
        );
        d2d.stroke_rounded_rect(layout.undo_rect, 16.0 * dpi_s, champagne, 0.75, 1.0);
        d2d.draw_text_scaled(
            msg,
            layout.undo_rect,
            ivory,
            1.0,
            TextStyle::Caption,
            TextAlign::Center,
            dpi_s,
        );
    }

    // 7. In-page Recent popover panel
    if recent_open && layout.recent_panel_rect.right > layout.recent_panel_rect.left {
        let rp = layout.recent_panel_rect;
        d2d.fill_rounded_rect(rp, 14.0 * dpi_s, rgb_to_colorref(0x1D1F24), 0.96);
        d2d.stroke_rounded_rect(rp, 14.0 * dpi_s, rgb_to_colorref(0xFFFFFF), 0.16, 1.0);
        d2d.draw_text_scaled(
            "Recent Websites",
            RECT {
                left: rp.left + scale_px(14, dpi),
                top: rp.top + scale_px(10, dpi),
                right: rp.right - scale_px(14, dpi),
                bottom: rp.top + scale_px(32, dpi),
            },
            ivory,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        if layout.recent_item_rects.is_empty() {
            d2d.draw_text_scaled(
                "No recent browsing history yet.",
                RECT {
                    left: rp.left + scale_px(14, dpi),
                    top: rp.top + scale_px(44, dpi),
                    right: rp.right - scale_px(14, dpi),
                    bottom: rp.top + scale_px(68, dpi),
                },
                muted,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
        } else {
            for (idx, (lbl, _, r)) in layout.recent_item_rects.iter().enumerate() {
                d2d.fill_rounded_rect(*r, 7.0 * dpi_s, rgb_to_colorref(0x282A30), 0.75);
                d2d.draw_text_scaled(
                    lbl,
                    RECT {
                        left: r.left + scale_px(10, dpi),
                        top: r.top,
                        right: r.right - scale_px(8, dpi),
                        bottom: r.bottom,
                    },
                    ivory,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Left,
                    dpi_s,
                );
                if let Some((_, rm_r)) = layout.recent_hide_rects.get(idx) {
                    d2d.draw_text_scaled(
                        "x",
                        *rm_r,
                        muted,
                        0.9,
                        TextStyle::Caption,
                        TextAlign::Center,
                        dpi_s,
                    );
                }
            }
        }
        d2d.draw_text_scaled(
            "Open Full History ->",
            layout.recent_full_history_rect,
            champagne,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    }

    // 8. In-page Customize popover panel
    if customize_open && layout.customize_panel_rect.right > layout.customize_panel_rect.left {
        let cp = layout.customize_panel_rect;
        d2d.fill_rounded_rect(cp, 14.0 * dpi_s, rgb_to_colorref(0x1D1F24), 0.96);
        d2d.stroke_rounded_rect(cp, 14.0 * dpi_s, rgb_to_colorref(0xFFFFFF), 0.16, 1.0);
        d2d.draw_text_scaled(
            "Customize Homepage",
            RECT {
                left: cp.left + scale_px(16, dpi),
                top: cp.top + scale_px(12, dpi),
                right: cp.right - scale_px(16, dpi),
                bottom: cp.top + scale_px(36, dpi),
            },
            ivory,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        for (_, lbl, active, r) in &layout.customize_btn_rects {
            d2d.fill_rounded_rect(
                *r,
                8.0 * dpi_s,
                if *active {
                    champagne
                } else {
                    rgb_to_colorref(0x282A30)
                },
                if *active { 0.92 } else { 0.90 },
            );
            d2d.stroke_rounded_rect(*r, 8.0 * dpi_s, rgb_to_colorref(0xFFFFFF), 0.14, 1.0);
            d2d.draw_text_scaled(
                lbl,
                *r,
                if *active {
                    rgb_to_colorref(0x19191B)
                } else {
                    ivory
                },
                1.0,
                TextStyle::Caption,
                TextAlign::Center,
                dpi_s,
            );
        }
    }
}
