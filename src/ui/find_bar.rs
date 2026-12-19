use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, SelectObject, SetBkColor, SetBkMode, SetTextColor, DT_CENTER,
    DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBRUSH, HDC, HFONT, TRANSPARENT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, SetFocus, VK_ESCAPE, VK_RETURN, VK_SHIFT,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW,
    SetWindowPos, ShowWindow, ES_AUTOHSCROLL, HWND_TOP, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE,
    SW_SHOW, WM_CHAR, WM_KEYDOWN, WM_SETFONT, WS_CHILD,
};

use crate::core::theme::ThemePalette;
use crate::ui::chrome::{draw_round_box, draw_text_aligned, pt_in_rect, scale_px};

pub const WM_APP_FIND_NEXT: u32 = 0x8050;
pub const WM_APP_FIND_PREV: u32 = 0x8051;
pub const WM_APP_FIND_CLOSE: u32 = 0x8052;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FindHit {
    None,
    Prev,
    Next,
    Close,
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct FindBarLayout {
    pub bar_rect: RECT,
    pub edit_rect: RECT,
    pub status_rect: RECT,
    pub prev_rect: RECT,
    pub next_rect: RECT,
    pub close_rect: RECT,
}

pub struct FindBar {
    hwnd: HWND,
    bg_brush: Option<HBRUSH>,
    pub visible: bool,
    pub last_found: Option<bool>,
    pub layout: FindBarLayout,
}

impl FindBar {
    pub unsafe fn create(parent: HWND, font: HFONT) -> windows::core::Result<Self> {
        let hwnd = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            0,
            0,
            100,
            20,
            parent,
            None,
            None,
            None,
        )?;
        SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        let _ = SetWindowSubclass(hwnd, Some(find_subclass_proc), 2, parent.0 as usize);

        Ok(Self {
            hwnd,
            bg_brush: None,
            visible: false,
            last_found: None,
            layout: FindBarLayout::default(),
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub unsafe fn show(&mut self, parent_w: i32, top_y: i32, dpi: u32) {
        self.visible = true;
        self.last_found = None;
        self.relayout(parent_w, top_y, dpi);
        let _ = SetFocus(self.hwnd);
    }

    pub unsafe fn hide(&mut self) {
        self.visible = false;
        let _ = ShowWindow(self.hwnd, SW_HIDE);
    }

    pub unsafe fn relayout(&mut self, parent_w: i32, top_y: i32, dpi: u32) {
        if !self.visible {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            return;
        }
        let bar_w = scale_px(360, dpi).min(parent_w - scale_px(24, dpi));
        let bar_h = scale_px(34, dpi);
        let right = parent_w - scale_px(12, dpi);
        let left = (right - bar_w).max(scale_px(12, dpi));
        let top = top_y + scale_px(6, dpi);
        let bar_rect = RECT {
            left,
            top,
            right,
            bottom: top + bar_h,
        };

        let btn_w = scale_px(24, dpi);
        let btn_h = scale_px(24, dpi);
        let by = top + (bar_h - btn_h) / 2;
        let close_rect = RECT {
            left: right - scale_px(6, dpi) - btn_w,
            top: by,
            right: right - scale_px(6, dpi),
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
            left: prev_rect.left - status_w - scale_px(4, dpi),
            top: by,
            right: prev_rect.left - scale_px(4, dpi),
            bottom: by + btn_h,
        };
        let edit_rect = RECT {
            left: left + scale_px(10, dpi),
            top: top + scale_px(7, dpi),
            right: (status_rect.left - scale_px(6, dpi)).max(left + 40),
            bottom: top + bar_h - scale_px(7, dpi),
        };

        let _ = ShowWindow(self.hwnd, SW_SHOW);
        let _ = SetWindowPos(
            self.hwnd,
            HWND_TOP,
            edit_rect.left,
            edit_rect.top,
            (edit_rect.right - edit_rect.left).max(20),
            (edit_rect.bottom - edit_rect.top).max(16),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        self.layout = FindBarLayout {
            bar_rect,
            edit_rect,
            status_rect,
            prev_rect,
            next_rect,
            close_rect,
        };
    }

    pub unsafe fn get_query(&self) -> String {
        let len = GetWindowTextLengthW(self.hwnd);
        if len <= 0 {
            return String::new();
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let copied = GetWindowTextW(self.hwnd, &mut buf);
        String::from_utf16_lossy(&buf[..copied as usize])
    }

    pub unsafe fn set_font(&self, font: HFONT) {
        SendMessageW(self.hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    }

    pub unsafe fn update_theme(&mut self, palette: &ThemePalette) {
        if let Some(old) = self.bg_brush.take() {
            let _ = DeleteObject(old);
        }
        self.bg_brush = Some(CreateSolidBrush(COLORREF(palette.omnibox_bg)));
    }

    pub unsafe fn handle_ctlcolor(&self, hdc: HDC, palette: &ThemePalette) -> LRESULT {
        SetTextColor(hdc, COLORREF(palette.text_primary));
        SetBkColor(hdc, COLORREF(palette.omnibox_bg));
        if let Some(b) = self.bg_brush {
            LRESULT(b.0 as isize)
        } else {
            LRESULT(0)
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> FindHit {
        if !self.visible || !pt_in_rect(self.layout.bar_rect, x, y) {
            return FindHit::None;
        }
        if pt_in_rect(self.layout.prev_rect, x, y) {
            return FindHit::Prev;
        }
        if pt_in_rect(self.layout.next_rect, x, y) {
            return FindHit::Next;
        }
        if pt_in_rect(self.layout.close_rect, x, y) {
            return FindHit::Close;
        }
        FindHit::None
    }

    #[allow(dead_code)]
    pub unsafe fn paint(&self, hdc: HDC, palette: &ThemePalette, font: HFONT, dpi: u32) {
        if !self.visible {
            return;
        }
        let prev = SelectObject(hdc, font);
        SetBkMode(hdc, TRANSPARENT);
        draw_round_box(
            hdc,
            self.layout.bar_rect,
            scale_px(8, dpi),
            palette.toolbar_bg,
            palette.omnibox_border,
        );
        draw_round_box(
            hdc,
            RECT {
                left: self.layout.edit_rect.left - scale_px(4, dpi),
                top: self.layout.edit_rect.top - scale_px(2, dpi),
                right: self.layout.edit_rect.right + scale_px(4, dpi),
                bottom: self.layout.edit_rect.bottom + scale_px(2, dpi),
            },
            scale_px(5, dpi),
            palette.omnibox_bg,
            palette.omnibox_border,
        );

        let status_txt = match self.last_found {
            Some(false) => "No matches",
            Some(true) => "Match",
            None => "",
        };
        if !status_txt.is_empty() {
            let col = if self.last_found == Some(false) {
                palette.danger
            } else {
                palette.text_muted
            };
            draw_text_aligned(
                hdc,
                status_txt,
                self.layout.status_rect,
                col,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE,
            );
        }

        draw_text_aligned(
            hdc,
            "▲",
            self.layout.prev_rect,
            palette.text_primary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        draw_text_aligned(
            hdc,
            "▼",
            self.layout.next_rect,
            palette.text_primary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
        draw_text_aligned(
            hdc,
            "×",
            self.layout.close_rect,
            palette.text_muted,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );

        SelectObject(hdc, prev);
    }
}

impl Drop for FindBar {
    fn drop(&mut self) {
        if let Some(b) = self.bg_brush.take() {
            unsafe {
                let _ = DeleteObject(b);
            }
        }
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
    let parent = HWND(ref_data as *mut core::ffi::c_void);
    match msg {
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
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
