use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect,
    SetBkColor, SetTextColor, HBRUSH, HDC, HFONT, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW,
    SetWindowLongPtrW, SetWindowPos, ShowWindow, EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA,
    HWND_TOP, IDC_ARROW, SWP_NOACTIVATE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, WM_CHAR,
    WM_COMMAND, WM_CTLCOLOREDIT, WM_ERASEBKGND, WM_KEYDOWN, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT,
    WM_SETFONT, WM_SIZE, WNDCLASSW, WS_CHILD, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
    WS_VISIBLE,
};

use crate::core::theme::ThemePalette;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};

pub const WM_APP_FIND_NEXT: u32 = 0x8050;
pub const WM_APP_FIND_PREV: u32 = 0x8051;
pub const WM_APP_FIND_CLOSE: u32 = 0x8052;
pub const WM_APP_FIND_CHANGED: u32 = 0x8053;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
pub enum FindHit {
    None,
    Prev,
    Next,
    Close,
}

#[derive(Debug, Clone, Default)]
pub struct FindBarLayout {
    pub bar_rect: RECT,
    pub edit_rect: RECT,
    pub status_rect: RECT,
    pub prev_rect: RECT,
    pub next_rect: RECT,
    pub close_rect: RECT,
}

struct FindPopupState {
    browser_hwnd: HWND,
    edit_hwnd: HWND,
    bg_brush: Option<HBRUSH>,
    palette: ThemePalette,
    dpi: u32,
    last_found: Option<bool>,
    layout: FindBarLayout,
    d2d: Option<D2dRenderer>,
}

pub struct FindBar {
    browser_hwnd: HWND,
    bar_hwnd: HWND,
    edit_hwnd: HWND,
    pub visible: bool,
    pub last_found: Option<bool>,
}

impl FindBar {
    pub unsafe fn create(browser_hwnd: HWND, font: HFONT) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceFindBar");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(find_bar_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let bar_hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            360,
            38,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let edit_hwnd = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            10,
            8,
            180,
            22,
            bar_hwnd,
            None,
            hinstance,
            None,
        )?;
        SendMessageW(edit_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        let _ = SetWindowSubclass(
            edit_hwnd,
            Some(find_subclass_proc),
            2,
            browser_hwnd.0 as usize,
        );

        let st = Box::new(FindPopupState {
            browser_hwnd,
            edit_hwnd,
            bg_brush: None,
            palette: ThemePalette::from_dark_flag(true, 0xB69B78),
            dpi: 96,
            last_found: None,
            layout: FindBarLayout::default(),
            d2d: D2dRenderer::new().ok(),
        });
        SetWindowLongPtrW(bar_hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);

        Ok(Self {
            browser_hwnd,
            bar_hwnd,
            edit_hwnd,
            visible: false,
            last_found: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.edit_hwnd
    }

    pub unsafe fn show(&mut self, parent_w: i32, top_y: i32, dpi: u32) {
        self.visible = true;
        self.last_found = None;
        self.set_last_found(None);
        self.relayout(parent_w, top_y, dpi);
        let _ = SetFocus(self.edit_hwnd);
    }

    pub unsafe fn hide(&mut self) {
        self.visible = false;
        let _ = ShowWindow(self.bar_hwnd, SW_HIDE);
    }

    pub unsafe fn set_last_found(&mut self, found: Option<bool>) {
        self.last_found = found;
        let ptr = GetWindowLongPtrW(self.bar_hwnd, GWLP_USERDATA) as *mut FindPopupState;
        if !ptr.is_null() {
            (*ptr).last_found = found;
            let _ = InvalidateRect(self.bar_hwnd, None, false);
        }
    }

    pub unsafe fn relayout(&mut self, parent_w: i32, top_y: i32, dpi: u32) {
        if !self.visible {
            let _ = ShowWindow(self.bar_hwnd, SW_HIDE);
            return;
        }
        let bar_w = scale_px(380, dpi).min((parent_w - scale_px(24, dpi)).max(220));
        let bar_h = scale_px(38, dpi);
        let right = parent_w - scale_px(14, dpi);
        let left = (right - bar_w).max(scale_px(12, dpi));
        let top = top_y + scale_px(8, dpi);

        let mut pt = POINT { x: left, y: top };
        let _ = ClientToScreen(self.browser_hwnd, &mut pt);

        let btn_w = scale_px(26, dpi);
        let btn_h = scale_px(26, dpi);
        let by = (bar_h - btn_h) / 2;
        let close_rect = RECT {
            left: bar_w - scale_px(8, dpi) - btn_w,
            top: by,
            right: bar_w - scale_px(8, dpi),
            bottom: by + btn_h,
        };
        let next_rect = RECT {
            left: close_rect.left - scale_px(4, dpi) - btn_w,
            top: by,
            right: close_rect.left - scale_px(4, dpi),
            bottom: by + btn_h,
        };
        let prev_rect = RECT {
            left: next_rect.left - scale_px(2, dpi) - btn_w,
            top: by,
            right: next_rect.left - scale_px(2, dpi),
            bottom: by + btn_h,
        };
        let status_w = scale_px(76, dpi);
        let status_rect = RECT {
            left: prev_rect.left - status_w - scale_px(6, dpi),
            top: by,
            right: prev_rect.left - scale_px(6, dpi),
            bottom: by + btn_h,
        };
        let edit_rect = RECT {
            left: scale_px(12, dpi),
            top: scale_px(9, dpi),
            right: (status_rect.left - scale_px(8, dpi)).max(scale_px(60, dpi)),
            bottom: bar_h - scale_px(9, dpi),
        };

        let ptr = GetWindowLongPtrW(self.bar_hwnd, GWLP_USERDATA) as *mut FindPopupState;
        if !ptr.is_null() {
            let st = &mut *ptr;
            st.dpi = dpi;
            st.layout = FindBarLayout {
                bar_rect: RECT {
                    left: 0,
                    top: 0,
                    right: bar_w,
                    bottom: bar_h,
                },
                edit_rect,
                status_rect,
                prev_rect,
                next_rect,
                close_rect,
            };
        }

        let _ = SetWindowPos(
            self.bar_hwnd,
            HWND_TOP,
            pt.x,
            pt.y,
            bar_w,
            bar_h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = SetWindowPos(
            self.edit_hwnd,
            HWND_TOP,
            edit_rect.left,
            edit_rect.top,
            (edit_rect.right - edit_rect.left).max(20),
            (edit_rect.bottom - edit_rect.top).max(16),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        let _ = InvalidateRect(self.bar_hwnd, None, false);
    }

    pub unsafe fn get_query(&self) -> String {
        let len = GetWindowTextLengthW(self.edit_hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(self.edit_hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    pub unsafe fn set_font(&self, font: HFONT) {
        SendMessageW(
            self.edit_hwnd,
            WM_SETFONT,
            WPARAM(font.0 as usize),
            LPARAM(1),
        );
    }

    pub unsafe fn update_theme(&mut self, palette: &ThemePalette) {
        let ptr = GetWindowLongPtrW(self.bar_hwnd, GWLP_USERDATA) as *mut FindPopupState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.palette = *palette;
        if let Some(old) = st.bg_brush.take() {
            let _ = DeleteObject(old);
        }
        st.bg_brush = Some(CreateSolidBrush(COLORREF(palette.omnibox_bg)));
        let _ = InvalidateRect(self.bar_hwnd, None, false);
    }

    pub unsafe fn handle_ctlcolor(&self, hdc: HDC, palette: &ThemePalette) -> LRESULT {
        SetTextColor(hdc, COLORREF(palette.text_primary));
        SetBkColor(hdc, COLORREF(palette.omnibox_bg));
        let ptr = GetWindowLongPtrW(self.bar_hwnd, GWLP_USERDATA) as *mut FindPopupState;
        if !ptr.is_null() {
            if let Some(b) = (*ptr).bg_brush {
                return LRESULT(b.0 as isize);
            }
        }
        LRESULT(0)
    }

    pub fn hit_test(&self, _x: i32, _y: i32) -> FindHit {
        FindHit::None
    }

    pub unsafe fn destroy(&self) {
        let _ = DestroyWindow(self.bar_hwnd);
    }
}

unsafe extern "system" fn find_bar_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut FindPopupState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if let Some(ref mut d2d) = st.d2d {
                d2d.resize(w.max(1), h.max(1));
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(hdc, COLORREF(st.palette.text_primary));
            SetBkColor(hdc, COLORREF(st.palette.omnibox_bg));
            if let Some(b) = st.bg_brush {
                return LRESULT(b.0 as isize);
            }
            LRESULT(0)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut core::ffi::c_void);
            if ctrl == st.edit_hwnd && code == EN_CHANGE {
                let _ = PostMessageW(st.browser_hwnd, WM_APP_FIND_CHANGED, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if pt_in_rect(st.layout.prev_rect, x, y) {
                let _ = PostMessageW(st.browser_hwnd, WM_APP_FIND_PREV, WPARAM(0), LPARAM(0));
            } else if pt_in_rect(st.layout.next_rect, x, y) {
                let _ = PostMessageW(st.browser_hwnd, WM_APP_FIND_NEXT, WPARAM(0), LPARAM(0));
            } else if pt_in_rect(st.layout.close_rect, x, y) {
                let _ = PostMessageW(st.browser_hwnd, WM_APP_FIND_CLOSE, WPARAM(0), LPARAM(0));
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;
            if let Some(ref mut d2d) = st.d2d {
                if d2d.begin_draw(hwnd, w, h) {
                    let dpi_s = (st.dpi as f32 / 96.0).max(1.0);
                    let p = &st.palette;
                    d2d.fill_rect(st.layout.bar_rect, p.surface_elevated, 1.0);
                    d2d.stroke_rounded_rect(
                        st.layout.bar_rect,
                        8.0 * dpi_s,
                        p.omnibox_border,
                        1.0,
                        1.0,
                    );
                    let edit_box = RECT {
                        left: st.layout.edit_rect.left - scale_px(5, st.dpi),
                        top: st.layout.edit_rect.top - scale_px(3, st.dpi),
                        right: st.layout.edit_rect.right + scale_px(5, st.dpi),
                        bottom: st.layout.edit_rect.bottom + scale_px(3, st.dpi),
                    };
                    d2d.fill_rounded_rect(edit_box, 6.0 * dpi_s, p.omnibox_bg, 1.0);
                    d2d.stroke_rounded_rect(edit_box, 6.0 * dpi_s, p.accent, 0.75, 1.0);

                    let status_txt = match st.last_found {
                        Some(false) => "No matches",
                        Some(true) => "Found",
                        None => "",
                    };
                    if !status_txt.is_empty() {
                        let col = if st.last_found == Some(false) {
                            p.danger
                        } else {
                            p.text_muted
                        };
                        d2d.draw_text_scaled(
                            status_txt,
                            st.layout.status_rect,
                            col,
                            1.0,
                            TextStyle::Caption,
                            TextAlign::Left,
                            dpi_s,
                        );
                    }
                    d2d.draw_icon(
                        VectorIcon::ChevronLeft,
                        st.layout.prev_rect,
                        p.text_primary,
                        1.0,
                        dpi_s * 0.9,
                    );
                    d2d.draw_icon(
                        VectorIcon::ChevronRight,
                        st.layout.next_rect,
                        p.text_primary,
                        1.0,
                        dpi_s * 0.9,
                    );
                    d2d.draw_icon(
                        VectorIcon::Close,
                        st.layout.close_rect,
                        p.text_muted,
                        1.0,
                        dpi_s * 0.85,
                    );
                    d2d.end_draw();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let mut boxed = Box::from_raw(ptr);
            if let Some(b) = boxed.bg_brush.take() {
                let _ = DeleteObject(b);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe extern "system" fn find_subclass_proc(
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
                let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
                let msg_id = if shift {
                    WM_APP_FIND_PREV
                } else {
                    WM_APP_FIND_NEXT
                };
                let _ = PostMessageW(parent, msg_id, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                let _ = PostMessageW(parent, WM_APP_FIND_CLOSE, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
        }
        WM_CHAR if wparam.0 == '\r' as usize || wparam.0 == 0x1B => {
            return LRESULT(0);
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
