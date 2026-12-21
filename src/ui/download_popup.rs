use std::time::Instant;

use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromPoint, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_ESCAPE,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassW, SetLayeredWindowAttributes, SetTimer,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, LWA_ALPHA,
    SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SETFOCUS, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::core::downloads::{
    format_bytes, format_eta, format_speed, DownloadRecord, DownloadStatus, FileCategory,
};
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};

pub const WM_APP_DOWNLOAD_CMD: u32 = 0x8080;
pub const WM_APP_DOWNLOAD_SHOW_ALL: u32 = 0x8081;

const WM_MOUSELEAVE_MSG: u32 = 0x02A3;
const TIMER_ANIM: usize = 1;
const TIMER_AUTO_DISMISS: usize = 2;
const TIMER_INDETERMINATE: usize = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PopupAction {
    Pause(u64),
    Resume(u64),
    Cancel(u64),
    Retry(u64),
    OpenFile(u64),
    ShowInFolder(u64),
}

impl PopupAction {
    pub fn encode(self) -> (WPARAM, LPARAM) {
        let (kind, id) = match self {
            Self::Pause(id) => (1usize, id),
            Self::Resume(id) => (2usize, id),
            Self::Cancel(id) => (3usize, id),
            Self::Retry(id) => (4usize, id),
            Self::OpenFile(id) => (5usize, id),
            Self::ShowInFolder(id) => (6usize, id),
        };
        (WPARAM(kind), LPARAM(id as isize))
    }

    pub fn decode(wparam: WPARAM, lparam: LPARAM) -> Option<Self> {
        let id = lparam.0 as u64;
        match wparam.0 {
            1 => Some(Self::Pause(id)),
            2 => Some(Self::Resume(id)),
            3 => Some(Self::Cancel(id)),
            4 => Some(Self::Retry(id)),
            5 => Some(Self::OpenFile(id)),
            6 => Some(Self::ShowInFolder(id)),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum HitTarget {
    None,
    ShowAll,
    RowPrimary(u64),
    RowAction(PopupAction),
}

struct HitRect {
    rect: RECT,
    target: HitTarget,
}

struct PopupState {
    browser_hwnd: HWND,
    items: Vec<DownloadRecord>,
    palette: ThemePalette,
    dpi: u32,
    d2d: Option<D2dRenderer>,
    hits: Vec<HitRect>,
    hover: HitTarget,
    hovered_window: bool,
    focused_window: bool,
    tracking_mouse: bool,
    auto_dismiss: bool,
    anchor_x: i32,
    anchor_y: i32,
    width: i32,
    height: i32,
    anim_start: Option<Instant>,
    anim_progress: f32,
    indeterminate_phase: f32,
    visible: bool,
}

pub struct DownloadPopupWindow {
    hwnd: HWND,
}

impl DownloadPopupWindow {
    pub unsafe fn create(
        browser_hwnd: HWND,
        palette: ThemePalette,
        dpi: u32,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceDownloadPopup");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(download_popup_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED,
            class_name,
            w!("Downloads"),
            WS_POPUP,
            0,
            0,
            380,
            160,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        let d2d = D2dRenderer::new().ok();

        let st = Box::new(PopupState {
            browser_hwnd,
            items: Vec::new(),
            palette,
            dpi,
            d2d,
            hits: Vec::new(),
            hover: HitTarget::None,
            hovered_window: false,
            focused_window: false,
            tracking_mouse: false,
            auto_dismiss: false,
            anchor_x: 0,
            anchor_y: 0,
            width: 380,
            height: 160,
            anim_start: None,
            anim_progress: 1.0,
            indeterminate_phase: 0.0,
            visible: false,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        Ok(Self { hwnd })
    }

    pub fn is_visible(&self) -> bool {
        let ptr = unsafe { GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *const PopupState };
        if ptr.is_null() {
            return false;
        }
        unsafe { (*ptr).visible }
    }

    pub unsafe fn show_or_update(
        &self,
        anchor_rect_screen: RECT,
        dpi: u32,
        items: Vec<DownloadRecord>,
        palette: ThemePalette,
        auto_dismiss: bool,
        animate_entrance: bool,
    ) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PopupState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        let was_visible = st.visible;
        st.dpi = dpi;
        st.palette = palette;
        st.items = items;
        st.auto_dismiss = auto_dismiss;

        let width = scale_px(388, dpi);
        let header_h = scale_px(42, dpi);
        let pad_b = scale_px(10, dpi);
        let row_h = scale_px(66, dpi);
        let empty_h = scale_px(64, dpi);
        let rows = st.items.len().min(5);
        let body_h = if rows == 0 {
            empty_h
        } else {
            rows as i32 * row_h + (rows as i32 - 1).max(0) * scale_px(4, dpi)
        };
        let height = header_h + body_h + pad_b;

        let mut x = anchor_rect_screen.right - width;
        let mut y = anchor_rect_screen.bottom + scale_px(6, dpi);

        // Clamp within monitor work area
        let mon = MonitorFromPoint(
            POINT {
                x: anchor_rect_screen.right,
                y: anchor_rect_screen.bottom,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            let wa = mi.rcWork;
            if x + width > wa.right - 8 {
                x = wa.right - width - 8;
            }
            if x < wa.left + 8 {
                x = wa.left + 8;
            }
            if y + height > wa.bottom - 8 {
                y = (anchor_rect_screen.top - height - scale_px(6, dpi)).max(wa.top + 8);
            }
        }

        st.anchor_x = x;
        st.anchor_y = y;
        st.width = width;
        st.height = height;
        st.visible = true;

        let has_indeterminate = st
            .items
            .iter()
            .any(|d| d.status == DownloadStatus::InProgress && d.total_bytes.is_none());
        if has_indeterminate {
            let _ = SetTimer(self.hwnd, TIMER_INDETERMINATE, 33, None);
        } else {
            let _ = KillTimer(self.hwnd, TIMER_INDETERMINATE);
        }

        if animate_entrance && !was_visible {
            st.anim_start = Some(Instant::now());
            st.anim_progress = 0.0;
            let slide_y = y - scale_px(10, dpi);
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 20, LWA_ALPHA);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                slide_y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
            let _ = SetTimer(self.hwnd, TIMER_ANIM, 16, None);
        } else {
            st.anim_start = None;
            st.anim_progress = 1.0;
            let _ = SetLayeredWindowAttributes(self.hwnd, COLORREF(0), 255, LWA_ALPHA);
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                width,
                height,
                SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }

        if auto_dismiss && !st.hovered_window && !st.focused_window {
            let _ = SetTimer(self.hwnd, TIMER_AUTO_DISMISS, 5000, None);
        } else if !auto_dismiss {
            let _ = KillTimer(self.hwnd, TIMER_AUTO_DISMISS);
        }

        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn update_if_visible(
        &self,
        anchor_rect_screen: RECT,
        dpi: u32,
        items: Vec<DownloadRecord>,
        palette: ThemePalette,
    ) {
        if self.is_visible() {
            let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *const PopupState;
            let auto = if ptr.is_null() {
                false
            } else {
                (*ptr).auto_dismiss
            };
            self.show_or_update(anchor_rect_screen, dpi, items, palette, auto, false);
        }
    }

    pub unsafe fn hide(&self) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PopupState;
        if !ptr.is_null() {
            let st = &mut *ptr;
            st.visible = false;
            st.hovered_window = false;
            st.focused_window = false;
            st.anim_start = None;
        }
        let _ = KillTimer(self.hwnd, TIMER_ANIM);
        let _ = KillTimer(self.hwnd, TIMER_AUTO_DISMISS);
        let _ = KillTimer(self.hwnd, TIMER_INDETERMINATE);
        let _ = ShowWindow(self.hwnd, SW_HIDE);
    }

    pub unsafe fn destroy(&self) {
        let _ = DestroyWindow(self.hwnd);
    }
}

fn category_color(cat: FileCategory, accent: u32) -> u32 {
    match cat {
        FileCategory::Video => 0x00C86B5A,
        FileCategory::Audio => 0x00B87AD9,
        FileCategory::Image => 0x005BB38A,
        FileCategory::Document => 0x00E07A5F,
        FileCategory::Archive => accent,
        FileCategory::Executable => 0x005E7CE2,
        FileCategory::Code => 0x0062B6CB,
        FileCategory::Other => 0x008A929E,
    }
}

unsafe extern "system" fn download_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> windows::Win32::Foundation::LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => windows::Win32::Foundation::LRESULT(1),
        WM_SIZE => {
            if let Some(ref mut d2d) = st.d2d {
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                d2d.resize(
                    (rc.right - rc.left).max(1) as u32,
                    (rc.bottom - rc.top).max(1) as u32,
                );
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_ANIM {
                if let Some(start) = st.anim_start {
                    let t = (start.elapsed().as_secs_f32() / 0.18).clamp(0.0, 1.0);
                    let ease = 1.0 - (1.0 - t).powi(3);
                    st.anim_progress = ease;
                    let alpha = (20.0 + 235.0 * ease).round() as u8;
                    let offset_y = ((1.0 - ease) * scale_px(10, st.dpi) as f32).round() as i32;
                    let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha, LWA_ALPHA);
                    let _ = SetWindowPos(
                        hwnd,
                        HWND_TOPMOST,
                        st.anchor_x,
                        st.anchor_y - offset_y,
                        st.width,
                        st.height,
                        SWP_NOACTIVATE,
                    );
                    if t >= 1.0 {
                        st.anim_start = None;
                        let _ = KillTimer(hwnd, TIMER_ANIM);
                    }
                } else {
                    let _ = KillTimer(hwnd, TIMER_ANIM);
                }
            } else if wparam.0 == TIMER_AUTO_DISMISS {
                if !st.hovered_window && !st.focused_window {
                    st.visible = false;
                    let _ = KillTimer(hwnd, TIMER_AUTO_DISMISS);
                    let _ = KillTimer(hwnd, TIMER_INDETERMINATE);
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
            } else if wparam.0 == TIMER_INDETERMINATE {
                st.indeterminate_phase = (st.indeterminate_phase + 0.04) % 1.0;
                let _ = InvalidateRect(hwnd, None, false);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_SETFOCUS => {
            st.focused_window = true;
            let _ = KillTimer(hwnd, TIMER_AUTO_DISMISS);
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_KILLFOCUS => {
            st.focused_window = false;
            if st.auto_dismiss && st.visible && !st.hovered_window {
                let _ = SetTimer(hwnd, TIMER_AUTO_DISMISS, 5000, None);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_KEYDOWN => {
            if wparam.0 == VK_ESCAPE.0 as usize {
                st.visible = false;
                let _ = KillTimer(hwnd, TIMER_AUTO_DISMISS);
                let _ = KillTimer(hwnd, TIMER_INDETERMINATE);
                let _ = ShowWindow(hwnd, SW_HIDE);
                return windows::Win32::Foundation::LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            if !st.tracking_mouse {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    st.tracking_mouse = true;
                }
            }
            st.hovered_window = true;
            let _ = KillTimer(hwnd, TIMER_AUTO_DISMISS);

            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut new_hover = HitTarget::None;
            for h in st.hits.iter().rev() {
                if pt_in_rect(h.rect, x, y) {
                    new_hover = h.target;
                    break;
                }
            }
            if new_hover != st.hover {
                st.hover = new_hover;
                let _ = InvalidateRect(hwnd, None, false);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_MOUSELEAVE_MSG => {
            st.tracking_mouse = false;
            st.hovered_window = false;
            if st.hover != HitTarget::None {
                st.hover = HitTarget::None;
                let _ = InvalidateRect(hwnd, None, false);
            }
            if st.auto_dismiss && st.visible && !st.focused_window {
                let _ = SetTimer(hwnd, TIMER_AUTO_DISMISS, 5000, None);
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut clicked = HitTarget::None;
            for h in st.hits.iter().rev() {
                if pt_in_rect(h.rect, x, y) {
                    clicked = h.target;
                    break;
                }
            }
            match clicked {
                HitTarget::ShowAll => {
                    st.visible = false;
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_DOWNLOAD_SHOW_ALL,
                        WPARAM(0),
                        LPARAM(0),
                    );
                }
                HitTarget::RowPrimary(id) => {
                    if let Some(dl) = st.items.iter().find(|d| d.id == id) {
                        if dl.status == DownloadStatus::Completed {
                            let (wp, lp) = PopupAction::OpenFile(id).encode();
                            let _ = PostMessageW(st.browser_hwnd, WM_APP_DOWNLOAD_CMD, wp, lp);
                            st.visible = false;
                            let _ = ShowWindow(hwnd, SW_HIDE);
                        }
                    }
                }
                HitTarget::RowAction(act) => {
                    let (wp, lp) = act.encode();
                    let _ = PostMessageW(st.browser_hwnd, WM_APP_DOWNLOAD_CMD, wp, lp);
                }
                HitTarget::None => {}
            }
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let dpi_s = (st.dpi as f32 / 96.0).max(1.0);
            st.hits.clear();

            if let Some(ref mut d2d) = st.d2d {
                if d2d.begin_draw(
                    hwnd,
                    (rc.right - rc.left).max(1) as u32,
                    (rc.bottom - rc.top).max(1) as u32,
                ) {
                    let p = &st.palette;
                    let corner = 12.0 * dpi_s;
                    d2d.fill_rect(rc, p.card_bg, 1.0);
                    d2d.fill_rounded_rect(rc, corner, p.card_bg, 1.0);
                    d2d.stroke_rounded_rect(rc, corner, p.border_subtle, 1.0, 1.0);

                    let pad = scale_px(14, st.dpi);
                    let header_h = scale_px(40, st.dpi);

                    // Header
                    let title_r = RECT {
                        left: pad,
                        top: scale_px(4, st.dpi),
                        right: rc.right / 2,
                        bottom: header_h,
                    };
                    d2d.draw_text_scaled(
                        "Downloads",
                        title_r,
                        p.text_primary,
                        1.0,
                        TextStyle::BodySemiBold,
                        TextAlign::Left,
                        dpi_s,
                    );

                    let show_all_r = RECT {
                        left: rc.right - scale_px(148, st.dpi),
                        top: scale_px(8, st.dpi),
                        right: rc.right - pad,
                        bottom: header_h - scale_px(4, st.dpi),
                    };
                    if st.hover == HitTarget::ShowAll {
                        d2d.fill_rounded_rect(show_all_r, 6.0 * dpi_s, p.hover_bg, 1.0);
                    }
                    d2d.draw_text_scaled(
                        "Show all downloads",
                        show_all_r,
                        p.accent,
                        1.0,
                        TextStyle::Caption,
                        TextAlign::Center,
                        dpi_s,
                    );
                    st.hits.push(HitRect {
                        rect: show_all_r,
                        target: HitTarget::ShowAll,
                    });

                    // Subtle divider
                    d2d.draw_line(
                        pad as f32,
                        header_h as f32,
                        (rc.right - pad) as f32,
                        header_h as f32,
                        p.border_subtle,
                        0.6,
                        1.0,
                    );

                    if st.items.is_empty() {
                        let empty_r = RECT {
                            left: pad,
                            top: header_h + scale_px(8, st.dpi),
                            right: rc.right - pad,
                            bottom: rc.bottom - scale_px(8, st.dpi),
                        };
                        d2d.draw_text_scaled(
                            "No recent downloads",
                            empty_r,
                            p.text_muted,
                            1.0,
                            TextStyle::Body,
                            TextAlign::Center,
                            dpi_s,
                        );
                    } else {
                        let mut ry = header_h + scale_px(6, st.dpi);
                        let row_h = scale_px(64, st.dpi);
                        for dl in st.items.iter().take(5) {
                            let row_r = RECT {
                                left: scale_px(8, st.dpi),
                                top: ry,
                                right: rc.right - scale_px(8, st.dpi),
                                bottom: ry + row_h,
                            };
                            let row_hovered = st.hover == HitTarget::RowPrimary(dl.id);
                            if row_hovered {
                                d2d.fill_rounded_rect(row_r, 8.0 * dpi_s, p.hover_bg, 0.75);
                            }
                            st.hits.push(HitRect {
                                rect: row_r,
                                target: HitTarget::RowPrimary(dl.id),
                            });

                            // File-type icon badge
                            let icon_sz = scale_px(32, st.dpi);
                            let icon_r = RECT {
                                left: row_r.left + scale_px(8, st.dpi),
                                top: row_r.top + (row_h - icon_sz) / 2,
                                right: row_r.left + scale_px(8, st.dpi) + icon_sz,
                                bottom: row_r.top + (row_h + icon_sz) / 2,
                            };
                            let cat = dl.file_category();
                            let cat_col = category_color(cat, p.accent);
                            d2d.fill_rounded_rect(icon_r, 7.0 * dpi_s, cat_col, 0.18);
                            d2d.draw_text_scaled(
                                cat.badge_label(),
                                icon_r,
                                cat_col,
                                1.0,
                                TextStyle::Caption,
                                TextAlign::Center,
                                dpi_s * 0.85,
                            );

                            // Action buttons on right
                            let btn_sz = scale_px(26, st.dpi);
                            let btn_y = row_r.top + (row_h - btn_sz) / 2;
                            let mut btn_x = row_r.right - scale_px(8, st.dpi);

                            let mut add_icon_btn = |act: PopupAction, ic: VectorIcon, col: u32| {
                                let br = RECT {
                                    left: btn_x - btn_sz,
                                    top: btn_y,
                                    right: btn_x,
                                    bottom: btn_y + btn_sz,
                                };
                                if st.hover == HitTarget::RowAction(act) {
                                    d2d.fill_rounded_rect(br, 6.0 * dpi_s, p.hover_bg, 1.0);
                                }
                                d2d.draw_icon(ic, br, col, 1.0, dpi_s * 0.88);
                                st.hits.push(HitRect {
                                    rect: br,
                                    target: HitTarget::RowAction(act),
                                });
                                btn_x -= btn_sz + scale_px(4, st.dpi);
                            };

                            match dl.status {
                                DownloadStatus::InProgress => {
                                    add_icon_btn(
                                        PopupAction::Cancel(dl.id),
                                        VectorIcon::Close,
                                        p.text_muted,
                                    );
                                    add_icon_btn(
                                        PopupAction::Pause(dl.id),
                                        VectorIcon::Pause,
                                        p.text_primary,
                                    );
                                }
                                DownloadStatus::Paused => {
                                    add_icon_btn(
                                        PopupAction::Cancel(dl.id),
                                        VectorIcon::Close,
                                        p.text_muted,
                                    );
                                    add_icon_btn(
                                        PopupAction::Resume(dl.id),
                                        VectorIcon::Play,
                                        p.accent,
                                    );
                                }
                                DownloadStatus::Completed => {
                                    add_icon_btn(
                                        PopupAction::ShowInFolder(dl.id),
                                        VectorIcon::Folder,
                                        p.text_muted,
                                    );
                                }
                                DownloadStatus::Interrupted | DownloadStatus::Canceled => {
                                    add_icon_btn(
                                        PopupAction::Retry(dl.id),
                                        VectorIcon::Reload,
                                        p.accent,
                                    );
                                }
                            }

                            let text_l = icon_r.right + scale_px(10, st.dpi);
                            let text_r = (btn_x - scale_px(6, st.dpi)).max(text_l + 40);

                            // Filename
                            d2d.draw_text_scaled(
                                &dl.filename,
                                RECT {
                                    left: text_l,
                                    top: row_r.top + scale_px(5, st.dpi),
                                    right: text_r,
                                    bottom: row_r.top + scale_px(23, st.dpi),
                                },
                                p.text_primary,
                                1.0,
                                TextStyle::Body,
                                TextAlign::Left,
                                dpi_s,
                            );

                            // Line 1 & 2 details
                            match dl.status {
                                DownloadStatus::InProgress | DownloadStatus::Paused => {
                                    let size_txt = match dl.total_bytes {
                                        Some(t) if t > 0 => format!(
                                            "{} of {}",
                                            format_bytes(dl.bytes_received),
                                            format_bytes(t)
                                        ),
                                        _ => format_bytes(dl.bytes_received),
                                    };
                                    let meta_txt = if dl.status == DownloadStatus::Paused {
                                        format!("{size_txt} • Paused")
                                    } else {
                                        let spd = if dl.speed_bps > 0 {
                                            format_speed(dl.speed_bps)
                                        } else {
                                            "Starting...".to_string()
                                        };
                                        let eta =
                                            format_eta(dl.eta_seconds, false, dl.speed_bps > 0);
                                        match dl.progress_percent() {
                                            Some(pct) => format!("{spd} • {eta} • {pct}%"),
                                            None => format!("{spd} • {eta}"),
                                        }
                                    };
                                    d2d.draw_text_scaled(
                                        &size_txt,
                                        RECT {
                                            left: text_l,
                                            top: row_r.top + scale_px(22, st.dpi),
                                            right: text_r,
                                            bottom: row_r.top + scale_px(37, st.dpi),
                                        },
                                        p.text_primary,
                                        0.85,
                                        TextStyle::Caption,
                                        TextAlign::Left,
                                        dpi_s * 0.92,
                                    );
                                    d2d.draw_text_scaled(
                                        &meta_txt,
                                        RECT {
                                            left: text_l,
                                            top: row_r.top + scale_px(36, st.dpi),
                                            right: text_r,
                                            bottom: row_r.top + scale_px(51, st.dpi),
                                        },
                                        p.text_muted,
                                        1.0,
                                        TextStyle::Caption,
                                        TextAlign::Left,
                                        dpi_s * 0.88,
                                    );

                                    // Progress bar
                                    let bar_r = RECT {
                                        left: text_l,
                                        top: row_r.bottom - scale_px(8, st.dpi),
                                        right: text_r,
                                        bottom: row_r.bottom - scale_px(4, st.dpi),
                                    };
                                    d2d.fill_rounded_rect(bar_r, 2.0 * dpi_s, p.border_subtle, 0.7);
                                    let bar_w = (bar_r.right - bar_r.left).max(1);
                                    if let Some(frac) = dl.progress_fraction() {
                                        let fw = ((bar_w as f32) * frac).round() as i32;
                                        if fw > 0 {
                                            let fill_col = if dl.status == DownloadStatus::Paused {
                                                p.text_muted
                                            } else {
                                                p.accent
                                            };
                                            d2d.fill_rounded_rect(
                                                RECT {
                                                    right: bar_r.left + fw.min(bar_w),
                                                    ..bar_r
                                                },
                                                2.0 * dpi_s,
                                                fill_col,
                                                1.0,
                                            );
                                        }
                                    } else {
                                        // Indeterminate sliding bar
                                        let seg_w = (bar_w / 3).max(20);
                                        let travel = bar_w - seg_w;
                                        let sx = bar_r.left
                                            + ((travel as f32) * st.indeterminate_phase).round()
                                                as i32;
                                        d2d.fill_rounded_rect(
                                            RECT {
                                                left: sx,
                                                right: (sx + seg_w).min(bar_r.right),
                                                ..bar_r
                                            },
                                            2.0 * dpi_s,
                                            p.accent,
                                            1.0,
                                        );
                                    }
                                }
                                DownloadStatus::Completed => {
                                    let final_sz = dl
                                        .total_bytes
                                        .filter(|&t| t > 0)
                                        .unwrap_or(dl.bytes_received);
                                    let info = format!("Completed • {}", format_bytes(final_sz));
                                    d2d.draw_text_scaled(
                                        &info,
                                        RECT {
                                            left: text_l,
                                            top: row_r.top + scale_px(26, st.dpi),
                                            right: text_r,
                                            bottom: row_r.top + scale_px(44, st.dpi),
                                        },
                                        p.accent,
                                        1.0,
                                        TextStyle::Caption,
                                        TextAlign::Left,
                                        dpi_s * 0.92,
                                    );
                                }
                                DownloadStatus::Interrupted => {
                                    let reason =
                                        dl.interrupt_reason.as_deref().unwrap_or("Download failed");
                                    d2d.draw_text_scaled(
                                        reason,
                                        RECT {
                                            left: text_l,
                                            top: row_r.top + scale_px(26, st.dpi),
                                            right: text_r,
                                            bottom: row_r.top + scale_px(44, st.dpi),
                                        },
                                        p.danger,
                                        1.0,
                                        TextStyle::Caption,
                                        TextAlign::Left,
                                        dpi_s * 0.92,
                                    );
                                }
                                DownloadStatus::Canceled => {
                                    d2d.draw_text_scaled(
                                        "Canceled",
                                        RECT {
                                            left: text_l,
                                            top: row_r.top + scale_px(26, st.dpi),
                                            right: text_r,
                                            bottom: row_r.top + scale_px(44, st.dpi),
                                        },
                                        p.text_muted,
                                        1.0,
                                        TextStyle::Caption,
                                        TextAlign::Left,
                                        dpi_s * 0.92,
                                    );
                                }
                            }

                            ry += row_h + scale_px(4, st.dpi);
                        }
                    }

                    d2d.end_draw();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            windows::Win32::Foundation::LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            windows::Win32::Foundation::LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
