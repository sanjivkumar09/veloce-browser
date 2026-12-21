use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA,
    HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SIZE, WNDCLASSW, WS_EX_NOACTIVATE,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::core::theme::ThemePalette;
use crate::ui::chrome::scale_px;
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};

pub const WM_APP_OMNIBOX_PICK: u32 = 0x8065;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    Search,
    Navigation,
    Bookmark,
    History,
    InternalPage,
    OpenTab(usize),
}

#[derive(Debug, Clone)]
pub struct OmniboxSuggestion {
    pub title: String,
    pub url: String,
    pub kind: SuggestionKind,
}

pub struct OmniboxPopup {
    hwnd: HWND,
}

struct PopupState {
    browser_hwnd: HWND,
    items: Vec<OmniboxSuggestion>,
    selected: usize,
    hover: Option<usize>,
    palette: ThemePalette,
    dpi: u32,
    d2d: Option<D2dRenderer>,
}

impl OmniboxPopup {
    pub unsafe fn create(
        browser_hwnd: HWND,
        palette: ThemePalette,
        dpi: u32,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceOmniboxPopup");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(popup_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            400,
            100,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let d2d = D2dRenderer::new().ok();
        let st = Box::new(PopupState {
            browser_hwnd,
            items: Vec::new(),
            selected: 0,
            hover: None,
            palette,
            dpi,
            d2d,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        Ok(Self { hwnd })
    }

    pub unsafe fn show_or_update(
        &self,
        x: i32,
        y: i32,
        width: i32,
        dpi: u32,
        items: Vec<OmniboxSuggestion>,
        palette: ThemePalette,
    ) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PopupState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.palette = palette;
        st.dpi = dpi;
        st.items = items;
        st.selected = 0;
        st.hover = None;

        if st.items.is_empty() {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            return;
        }

        let row_h = scale_px(38, dpi);
        let pad = scale_px(6, dpi);
        let h = st.items.len() as i32 * row_h + pad * 2;
        let _ = SetWindowPos(
            self.hwnd,
            HWND_TOPMOST,
            x,
            y,
            width.max(240),
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn hide(&self) {
        let _ = ShowWindow(self.hwnd, SW_HIDE);
    }

    pub unsafe fn is_visible(&self) -> bool {
        windows::Win32::UI::WindowsAndMessaging::IsWindowVisible(self.hwnd).as_bool()
    }

    pub unsafe fn move_selection(&self, delta: isize) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PopupState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        if st.items.is_empty() {
            return;
        }
        let len = st.items.len() as isize;
        let next = (st.selected as isize + delta).rem_euclid(len) as usize;
        st.selected = next;
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn selected_item(&self) -> Option<OmniboxSuggestion> {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut PopupState;
        if ptr.is_null() {
            return None;
        }
        let st = &*ptr;
        st.items.get(st.selected).cloned()
    }

    pub unsafe fn destroy(&self) {
        let _ = DestroyWindow(self.hwnd);
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PopupState;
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
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let pad = scale_px(6, st.dpi);
            let row_h = scale_px(38, st.dpi);
            let idx = if y >= pad {
                let i = ((y - pad) / row_h) as usize;
                if i < st.items.len() {
                    Some(i)
                } else {
                    None
                }
            } else {
                None
            };
            if idx != st.hover {
                st.hover = idx;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let pad = scale_px(6, st.dpi);
            let row_h = scale_px(38, st.dpi);
            if y >= pad {
                let idx = ((y - pad) / row_h) as usize;
                if let Some(item) = st.items.get(idx) {
                    let boxed = Box::into_raw(Box::new(item.url.clone()));
                    let lp = match item.kind {
                        SuggestionKind::OpenTab(t_idx) => (t_idx + 1) as isize,
                        _ => 0,
                    };
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_OMNIBOX_PICK,
                        WPARAM(boxed as usize),
                        LPARAM(lp),
                    );
                }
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
            paint_popup(hwnd, w, h, st);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let _ = Box::from_raw(ptr);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_popup(hwnd: HWND, w: u32, h: u32, st: &mut PopupState) {
    let Some(ref mut d2d) = st.d2d else {
        return;
    };
    if !d2d.begin_draw(hwnd, w, h) {
        return;
    }
    let p = &st.palette;
    let dpi_s = (st.dpi as f32 / 96.0).max(1.0);
    let full = RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    d2d.fill_rounded_rect(full, 10.0 * dpi_s, p.surface_elevated, 1.0);
    d2d.stroke_rounded_rect(full, 10.0 * dpi_s, p.omnibox_border, 1.0, 1.0);

    let pad = scale_px(6, st.dpi);
    let row_h = scale_px(38, st.dpi);
    for (i, item) in st.items.iter().enumerate() {
        let top = pad + i as i32 * row_h;
        let row = RECT {
            left: pad,
            top,
            right: w as i32 - pad,
            bottom: top + row_h - scale_px(2, st.dpi),
        };
        let is_sel = i == st.selected;
        let is_hov = st.hover == Some(i);
        if is_sel {
            d2d.fill_rounded_rect(row, 7.0 * dpi_s, p.accent, 0.18);
            d2d.stroke_rounded_rect(row, 7.0 * dpi_s, p.accent, 0.65, 1.0);
        } else if is_hov {
            d2d.fill_rounded_rect(row, 7.0 * dpi_s, p.tab_hover_bg, 1.0);
        }

        let icon = match item.kind {
            SuggestionKind::Search => VectorIcon::Search,
            SuggestionKind::Bookmark => VectorIcon::StarFilled,
            SuggestionKind::OpenTab(_) => VectorIcon::ArrowRight,
            SuggestionKind::InternalPage => VectorIcon::Settings,
            SuggestionKind::History | SuggestionKind::Navigation => VectorIcon::Globe,
        };
        let icon_r = RECT {
            left: row.left + scale_px(8, st.dpi),
            top: row.top,
            right: row.left + scale_px(30, st.dpi),
            bottom: row.bottom,
        };
        let icon_col = if is_sel
            || matches!(
                item.kind,
                SuggestionKind::Bookmark
                    | SuggestionKind::OpenTab(_)
                    | SuggestionKind::InternalPage
            ) {
            p.accent
        } else {
            p.text_muted
        };
        d2d.draw_icon(icon, icon_r, icon_col, 1.0, dpi_s);

        let mid = row.left + ((row.right - row.left) as f32 * 0.48) as i32;
        let title_r = RECT {
            left: icon_r.right + scale_px(6, st.dpi),
            top: row.top,
            right: mid,
            bottom: row.bottom,
        };
        d2d.draw_text_scaled(
            &item.title,
            title_r,
            p.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );

        let url_r = RECT {
            left: mid + scale_px(8, st.dpi),
            top: row.top,
            right: row.right - scale_px(10, st.dpi),
            bottom: row.bottom,
        };
        d2d.draw_text_scaled(
            &item.url,
            url_r,
            p.text_muted,
            0.9,
            TextStyle::Caption,
            TextAlign::Right,
            dpi_s,
        );
    }

    d2d.end_draw();
}
