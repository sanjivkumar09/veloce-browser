use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, SetBkColor, SetTextColor, HDC, HFONT,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetFocus, SetFocus, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, GetWindowTextLengthW, GetWindowTextW, PostMessageW, SendMessageW,
    SetWindowPos, SetWindowTextW, ShowWindow, ES_AUTOHSCROLL, HWND_TOP, SWP_NOACTIVATE,
    SWP_NOZORDER, SW_HIDE, SW_SHOW, WM_CHAR, WM_ERASEBKGND, WM_KEYDOWN, WM_KEYUP, WM_KILLFOCUS,
    WM_SETFOCUS, WM_SETFONT, WS_CHILD, WS_VISIBLE,
};

const EM_SETSEL: u32 = 0x00B1;
const EM_SETCUEBANNER: u32 = 0x1501;

use crate::core::theme::ThemePalette;

pub const WM_APP_OMNIBOX_SUBMIT: u32 = 0x8002;
pub const WM_APP_OMNIBOX_ESCAPE: u32 = 0x8003;
pub const WM_APP_OMNIBOX_CHANGED: u32 = 0x8004;
pub const WM_APP_OMNIBOX_FOCUS: u32 = 0x8005;
pub const WM_APP_OMNIBOX_ARROW: u32 = 0x8006;
pub const WM_APP_FORWARD_SHORTCUT: u32 = 0x8007;

const EM_GETSEL: u32 = 0x00B0;
const EM_REPLACESEL: u32 = 0x00C2;

/// Shared Win32 EDIT control helper: implements `Ctrl+A` (Select All) and
/// `Ctrl+Backspace` (delete previous word) while preserving AltGr and IME input.
pub unsafe fn handle_edit_ctrl_shortcuts(hwnd: HWND, msg: u32, wparam: WPARAM) -> Option<LRESULT> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};
    if msg == WM_CHAR {
        if wparam.0 == 0x01 || wparam.0 == 0x7F {
            return Some(LRESULT(0));
        }
        return None;
    }
    if msg != WM_KEYDOWN {
        return None;
    }
    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
    let alt = GetKeyState(VK_MENU.0 as i32) < 0;
    let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
    if !ctrl || alt || shift {
        return None;
    }
    let vk = wparam.0 as u16;
    if vk == b'A' as u16 {
        SendMessageW(hwnd, EM_SETSEL, WPARAM(0), LPARAM(-1));
        return Some(LRESULT(0));
    }
    if vk == 0x08 {
        // Ctrl+Backspace: delete previous word cleanly
        let mut start = 0u32;
        let mut end = 0u32;
        SendMessageW(
            hwnd,
            EM_GETSEL,
            WPARAM(&mut start as *mut u32 as usize),
            LPARAM(&mut end as *mut u32 as isize),
        );
        if start == end && start > 0 {
            let len = GetWindowTextLengthW(hwnd);
            if len > 0 {
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = GetWindowTextW(hwnd, &mut buf) as usize;
                let pos = (start as usize).min(copied);
                let mut i = pos;
                while i > 0 && buf[i - 1] == b' ' as u16 {
                    i -= 1;
                }
                while i > 0 && buf[i - 1] != b' ' as u16 {
                    i -= 1;
                }
                SendMessageW(hwnd, EM_SETSEL, WPARAM(i), LPARAM(pos as isize));
                let empty: [u16; 1] = [0];
                SendMessageW(
                    hwnd,
                    EM_REPLACESEL,
                    WPARAM(1),
                    LPARAM(empty.as_ptr() as isize),
                );
                return Some(LRESULT(0));
            }
        }
    }
    None
}

pub unsafe fn is_global_browser_shortcut_from_edit(vk: u16) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_D, VK_F11, VK_F12, VK_F5, VK_F6, VK_LEFT, VK_MENU, VK_RIGHT,
        VK_TAB,
    };
    let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
    let alt = GetKeyState(VK_MENU.0 as i32) < 0;
    if vk == VK_F5.0 || vk == VK_F6.0 || vk == VK_F11.0 || vk == VK_F12.0 {
        return true;
    }
    if alt && !ctrl && (vk == VK_D.0 || vk == VK_LEFT.0 || vk == VK_RIGHT.0) {
        return true;
    }
    if ctrl && !alt {
        return matches!(
            vk,
            x if x == b'T' as u16
                || x == b'W' as u16
                || x == b'L' as u16
                || x == b'R' as u16
                || x == b'N' as u16
                || x == b'H' as u16
                || x == b'J' as u16
                || x == b'D' as u16
                || x == b'F' as u16
                || x == b'P' as u16
                || x == b'O' as u16
                || x == VK_TAB.0
                || (b'0' as u16..=b'9' as u16).contains(&x)
                || x == 0xBB
                || x == 0xBC
                || x == 0xBD
                || x == 0x60
                || x == 0x6B
                || x == 0x6D
        );
    }
    false
}

pub struct Omnibox {
    hwnd: HWND,
    bg_brush: Option<windows::Win32::Graphics::Gdi::HBRUSH>,
    last_rect: Option<RECT>,
    last_visible: Option<bool>,
}

impl Omnibox {
    pub unsafe fn create(parent: HWND, font: HFONT) -> windows::core::Result<Self> {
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
            20,
            parent,
            None,
            None,
            None,
        )?;

        SendMessageW(hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        let _ = SetWindowSubclass(hwnd, Some(omnibox_subclass_proc), 1, parent.0 as usize);

        Ok(Self {
            hwnd,
            bg_brush: None,
            last_rect: None,
            last_visible: None,
        })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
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

    pub unsafe fn set_placeholder(&self, text: &str) {
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        // wParam = 1 shows cue banner even when focused until user types
        SendMessageW(
            self.hwnd,
            EM_SETCUEBANNER,
            WPARAM(1),
            LPARAM(wide.as_ptr() as isize),
        );
    }

    pub unsafe fn set_text(&self, text: &str) {
        if self.get_text() == text {
            return;
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(wide.as_ptr()));
    }

    pub fn is_focused(&self) -> bool {
        unsafe { GetFocus() == self.hwnd }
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

    pub unsafe fn focus_and_select_all(&self) {
        let _ = SetFocus(self.hwnd);
        SendMessageW(self.hwnd, EM_SETSEL, WPARAM(0), LPARAM(-1));
    }

    pub unsafe fn set_font(&self, font: HFONT) {
        SendMessageW(self.hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    }

    pub unsafe fn update_theme(&mut self, palette: &ThemePalette) {
        if let Some(old) = self.bg_brush.take() {
            let _ = DeleteObject(old);
        }
        self.bg_brush = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(
            palette.omnibox_bg,
        )));
        let _ = windows::Win32::Graphics::Gdi::InvalidateRect(self.hwnd, None, true);
    }

    pub unsafe fn handle_ctlcolor(&self, hdc: HDC, palette: &ThemePalette) -> LRESULT {
        SetTextColor(
            hdc,
            windows::Win32::Foundation::COLORREF(palette.text_primary),
        );
        SetBkColor(
            hdc,
            windows::Win32::Foundation::COLORREF(palette.omnibox_bg),
        );
        if let Some(brush) = self.bg_brush {
            LRESULT(brush.0 as isize)
        } else {
            LRESULT(0)
        }
    }
}

impl Drop for Omnibox {
    fn drop(&mut self) {
        if let Some(b) = self.bg_brush.take() {
            unsafe {
                let _ = DeleteObject(b);
            }
        }
    }
}

unsafe extern "system" fn omnibox_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    ref_data: usize,
) -> LRESULT {
    if let Some(res) = handle_edit_ctrl_shortcuts(hwnd, msg, wparam) {
        return res;
    }
    let parent = HWND(ref_data as *mut core::ffi::c_void);
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_SETFOCUS => {
            let _ = PostMessageW(parent, WM_APP_OMNIBOX_FOCUS, WPARAM(1), LPARAM(0));
        }
        WM_KILLFOCUS => {
            let _ = PostMessageW(parent, WM_APP_OMNIBOX_FOCUS, WPARAM(0), LPARAM(0));
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if is_global_browser_shortcut_from_edit(vk) {
                let _ = PostMessageW(
                    parent,
                    WM_APP_FORWARD_SHORTCUT,
                    WPARAM(vk as usize),
                    LPARAM(0),
                );
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                let _ = PostMessageW(parent, WM_APP_OMNIBOX_SUBMIT, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if vk == VK_ESCAPE.0 {
                let _ = PostMessageW(parent, WM_APP_OMNIBOX_ESCAPE, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if vk == VK_UP.0 {
                let _ = PostMessageW(parent, WM_APP_OMNIBOX_ARROW, WPARAM(0), LPARAM(-1));
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 {
                let _ = PostMessageW(parent, WM_APP_OMNIBOX_ARROW, WPARAM(0), LPARAM(1));
                return LRESULT(0);
            }
        }
        WM_KEYUP => {
            let vk = wparam.0 as u16;
            if vk != VK_RETURN.0 && vk != VK_ESCAPE.0 && vk != VK_UP.0 && vk != VK_DOWN.0 {
                let _ = PostMessageW(parent, WM_APP_OMNIBOX_CHANGED, WPARAM(0), LPARAM(0));
            }
        }
        WM_CHAR => {
            // Suppress beep on Enter/Escape
            if wparam.0 == '\r' as usize || wparam.0 == 0x1B {
                return LRESULT(0);
            }
        }
        _ => {}
    }
    DefSubclassProc(hwnd, msg, wparam, lparam)
}
