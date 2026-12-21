use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowRect, LoadCursorW, PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_SHOWWINDOW, SW_HIDE, WM_CHAR,
    WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WM_SIZE, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::core::commands::{build_palette_items, PaletteItem, PaletteMode};
use crate::core::tab::TabRecord;
use crate::core::theme::ThemePalette;
use crate::core::workspace::Workspace;
use crate::ui::chrome::scale_px;
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

pub const WM_APP_PALETTE_ACTION: u32 = 0x8092;

pub struct PaletteWindow {
    hwnd: HWND,
}

struct PaletteState {
    browser_hwnd: HWND,
    mode: PaletteMode,
    query: String,
    tabs: Vec<TabRecord>,
    workspaces: Vec<Workspace>,
    items: Vec<PaletteItem>,
    selected: usize,
    hover: Option<usize>,
    palette: ThemePalette,
    dpi: u32,
    d2d: Option<D2dRenderer>,
}

impl PaletteWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        mode: PaletteMode,
        tabs: Vec<TabRecord>,
        workspaces: Vec<Workspace>,
        palette: ThemePalette,
        dpi: u32,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceCommandPalette");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(palette_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let mut wr = RECT::default();
        let _ = GetWindowRect(browser_hwnd, &mut wr);
        let w = scale_px(620, dpi);
        let h = scale_px(460, dpi);
        let x = wr.left + ((wr.right - wr.left) - w) / 2;
        let y = wr.top + scale_px(84, dpi);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name,
            w!("Veloce Palette"),
            WS_POPUP,
            x,
            y,
            w,
            h,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let items = build_palette_items(mode, "", &tabs, &workspaces);
        let d2d = D2dRenderer::new().ok();
        let st = Box::new(PaletteState {
            browser_hwnd,
            mode,
            query: String::new(),
            tabs,
            workspaces,
            items,
            selected: 0,
            hover: None,
            palette,
            dpi,
            d2d,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW);
        let _ = SetFocus(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
        Ok(Self { hwnd })
    }

    pub unsafe fn close(&self) {
        let _ = ShowWindow(self.hwnd, SW_HIDE);
        let _ = DestroyWindow(self.hwnd);
    }
}

unsafe extern "system" fn palette_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PaletteState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_KILLFOCUS => {
            let _ = ShowWindow(hwnd, SW_HIDE);
            LRESULT(0)
        }
        WM_SIZE => {
            let w = (lparam.0 & 0xFFFF) as u32;
            let h = ((lparam.0 >> 16) & 0xFFFF) as u32;
            if let Some(ref mut d2d) = st.d2d {
                d2d.resize(w.max(1), h.max(1));
            }
            LRESULT(0)
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            match vk {
                0x1B => {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                0x26 => {
                    if !st.items.is_empty() {
                        st.selected = if st.selected == 0 {
                            st.items.len() - 1
                        } else {
                            st.selected - 1
                        };
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                0x28 => {
                    if !st.items.is_empty() {
                        st.selected = (st.selected + 1) % st.items.len();
                        let _ = InvalidateRect(hwnd, None, false);
                    }
                }
                0x0D => {
                    if let Some(item) = st.items.get(st.selected).cloned() {
                        let boxed = Box::into_raw(Box::new(item.action));
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        let _ = PostMessageW(
                            st.browser_hwnd,
                            WM_APP_PALETTE_ACTION,
                            WPARAM(boxed as usize),
                            LPARAM(0),
                        );
                    }
                }
                0x08 => {
                    st.query.pop();
                    st.items = build_palette_items(st.mode, &st.query, &st.tabs, &st.workspaces);
                    st.selected = 0;
                    let _ = InvalidateRect(hwnd, None, false);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_CHAR => {
            if let Some(ch) = char::from_u32(wparam.0 as u32) {
                if !ch.is_control() {
                    st.query.push(ch);
                    st.items = build_palette_items(st.mode, &st.query, &st.tabs, &st.workspaces);
                    st.selected = 0;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let top = scale_px(62, st.dpi);
            let row_h = scale_px(38, st.dpi);
            let idx = if y >= top {
                let i = ((y - top) / row_h) as usize;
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
            let top = scale_px(62, st.dpi);
            let row_h = scale_px(38, st.dpi);
            if y >= top {
                let idx = ((y - top) / row_h) as usize;
                if let Some(item) = st.items.get(idx).cloned() {
                    let boxed = Box::into_raw(Box::new(item.action));
                    let _ = ShowWindow(hwnd, SW_HIDE);
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_PALETTE_ACTION,
                        WPARAM(boxed as usize),
                        LPARAM(0),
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
            paint_palette(
                hwnd,
                (rc.right - rc.left).max(1) as u32,
                (rc.bottom - rc.top).max(1) as u32,
                st,
            );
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

unsafe fn paint_palette(hwnd: HWND, w: u32, h: u32, st: &mut PaletteState) {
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
    d2d.fill_rounded_rect(full, 12.0 * dpi_s, p.surface_elevated, 1.0);
    d2d.stroke_rounded_rect(full, 12.0 * dpi_s, p.omnibox_border, 1.0, 1.0);

    let pad = scale_px(12, st.dpi);
    let input_rc = RECT {
        left: pad,
        top: pad,
        right: w as i32 - pad,
        bottom: pad + scale_px(40, st.dpi),
    };
    d2d.fill_rounded_rect(input_rc, 8.0 * dpi_s, p.input_bg, 1.0);
    d2d.stroke_rounded_rect(input_rc, 8.0 * dpi_s, p.accent, 0.7, 1.0);

    let placeholder = match st.mode {
        PaletteMode::CommandPalette => "Type a command, tab, or workspace...",
        PaletteMode::TabSearch => "Search open tabs by title or domain...",
    };
    let (txt, col) = if st.query.is_empty() {
        (placeholder, p.text_muted)
    } else {
        (st.query.as_str(), p.text_primary)
    };
    d2d.draw_text_scaled(
        txt,
        RECT {
            left: input_rc.left + scale_px(12, st.dpi),
            top: input_rc.top,
            right: input_rc.right - scale_px(12, st.dpi),
            bottom: input_rc.bottom,
        },
        col,
        1.0,
        TextStyle::Body,
        TextAlign::Left,
        dpi_s,
    );

    let list_top = scale_px(62, st.dpi);
    let row_h = scale_px(38, st.dpi);
    for (i, item) in st.items.iter().enumerate() {
        let top = list_top + i as i32 * row_h;
        if top + row_h > h as i32 - pad {
            break;
        }
        let row = RECT {
            left: pad,
            top,
            right: w as i32 - pad,
            bottom: top + row_h - scale_px(3, st.dpi),
        };
        if i == st.selected {
            d2d.fill_rounded_rect(row, 7.0 * dpi_s, p.accent, 0.16);
            d2d.stroke_rounded_rect(row, 7.0 * dpi_s, p.accent, 0.65, 1.0);
        } else if st.hover == Some(i) {
            d2d.fill_rounded_rect(row, 7.0 * dpi_s, p.tab_hover_bg, 1.0);
        }

        let mid = row.left + ((row.right - row.left) as f32 * 0.56) as i32;
        d2d.draw_text_scaled(
            &item.title,
            RECT {
                left: row.left + scale_px(10, st.dpi),
                top: row.top,
                right: mid,
                bottom: row.bottom,
            },
            p.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        let right_txt = if item.shortcut.is_empty() {
            item.subtitle.clone()
        } else {
            format!("{}  {}", item.subtitle, item.shortcut)
        };
        d2d.draw_text_scaled(
            &right_txt,
            RECT {
                left: mid + scale_px(6, st.dpi),
                top: row.top,
                right: row.right - scale_px(10, st.dpi),
                bottom: row.bottom,
            },
            p.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Right,
            dpi_s,
        );
    }

    d2d.end_draw();
}
