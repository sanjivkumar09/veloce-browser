use windows::core::w;
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateFontW, CreatePen, CreateSolidBrush, DeleteObject, DrawTextW, EndPaint,
    FillRect, GetDC, InvalidateRect, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor,
    CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS, DEFAULT_CHARSET, DEFAULT_PITCH, DT_CALCRECT, DT_LEFT,
    DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, FF_SWISS, FW_NORMAL, HFONT, OUT_DEFAULT_PRECIS,
    PAINTSTRUCT, PS_SOLID, TRANSPARENT,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_DOWN, VK_ESCAPE, VK_RETURN, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    GWLP_USERDATA, HWND_TOPMOST, IDC_ARROW, SWP_NOACTIVATE, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW,
    SW_SHOWNOACTIVATE, WA_INACTIVE, WM_ACTIVATE, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WNDCLASSW,
    WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::core::theme::ThemePalette;
use crate::core::workspace::{Workspace, WorkspaceId};
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};

pub const WM_APP_MENU_CMD: u32 = 0x8070;
pub const WM_APP_MENU_CLOSED: u32 = 0x8071;

#[derive(Debug, Clone)]
pub enum MenuEntry {
    Item {
        id: usize,
        label: String,
        shortcut: &'static str,
        icon: Option<VectorIcon>,
        has_submenu: bool,
    },
    Separator,
}

struct BrowserMenuState {
    browser_hwnd: HWND,
    palette: ThemePalette,
    dpi: u32,
    anchor_right: i32,
    anchor_bottom: i32,
    entries: Vec<MenuEntry>,
    item_rects: Vec<(usize, RECT)>,
    hover_idx: Option<usize>,
    workspaces_expanded: bool,
    workspaces: Vec<Workspace>,
    active_workspace_id: WorkspaceId,
    is_private: bool,
    d2d: Option<D2dRenderer>,
}

impl BrowserMenuState {
    #[allow(clippy::vec_init_then_push)]
    fn rebuild_entries(&mut self) {
        let mut e = Vec::new();
        e.push(MenuEntry::Item {
            id: 101,
            label: "New Tab".into(),
            shortcut: "Ctrl+T",
            icon: Some(VectorIcon::Plus),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 102,
            label: "New Window".into(),
            shortcut: "Ctrl+N",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 103,
            label: "New Private Window".into(),
            shortcut: "Ctrl+Shift+N",
            icon: Some(VectorIcon::Shield),
            has_submenu: false,
        });
        e.push(MenuEntry::Separator);
        e.push(MenuEntry::Item {
            id: 104,
            label: "History".into(),
            shortcut: "Ctrl+H",
            icon: Some(VectorIcon::History),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 105,
            label: "Downloads".into(),
            shortcut: "Ctrl+J",
            icon: Some(VectorIcon::Downloads),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 106,
            label: "Bookmarks".into(),
            shortcut: "Ctrl+Shift+O",
            icon: Some(VectorIcon::Star),
            has_submenu: false,
        });
        if !self.is_private {
            e.push(MenuEntry::Item {
                id: 107,
                label: "Profiles...".into(),
                shortcut: "",
                icon: Some(VectorIcon::Profile),
                has_submenu: false,
            });
            e.push(MenuEntry::Item {
                id: 6999,
                label: "Workspaces".into(),
                shortcut: "",
                icon: Some(VectorIcon::Sidebar),
                has_submenu: true,
            });
            if self.workspaces_expanded {
                for (i, ws) in self.workspaces.iter().enumerate() {
                    let prefix = if ws.id == self.active_workspace_id {
                        "✓ "
                    } else {
                        "   "
                    };
                    e.push(MenuEntry::Item {
                        id: 6100 + i,
                        label: format!("  {prefix}{} {}", ws.icon, ws.name),
                        shortcut: "",
                        icon: None,
                        has_submenu: false,
                    });
                }
                e.push(MenuEntry::Item {
                    id: 6001,
                    label: "    + Create Workspace...".into(),
                    shortcut: "",
                    icon: None,
                    has_submenu: false,
                });
                e.push(MenuEntry::Item {
                    id: 6002,
                    label: "    Rename Current Workspace...".into(),
                    shortcut: "",
                    icon: None,
                    has_submenu: false,
                });
                e.push(MenuEntry::Item {
                    id: 6003,
                    label: "    Cycle Workspace Color".into(),
                    shortcut: "",
                    icon: None,
                    has_submenu: false,
                });
                if self.workspaces.len() > 1 {
                    e.push(MenuEntry::Item {
                        id: 6004,
                        label: "    Delete Current Workspace...".into(),
                        shortcut: "",
                        icon: None,
                        has_submenu: false,
                    });
                }
            }
        }
        e.push(MenuEntry::Separator);
        e.push(MenuEntry::Item {
            id: 108,
            label: "Zoom In".into(),
            shortcut: "Ctrl++",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 109,
            label: "Zoom Out".into(),
            shortcut: "Ctrl+-",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 110,
            label: "Reset Zoom".into(),
            shortcut: "Ctrl+0",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 111,
            label: "Find in Page".into(),
            shortcut: "Ctrl+F",
            icon: Some(VectorIcon::Search),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 112,
            label: "Print...".into(),
            shortcut: "Ctrl+P",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 117,
            label: "Reader Mode".into(),
            shortcut: "F9",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 118,
            label: "Mute All Audible Tabs".into(),
            shortcut: "",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 119,
            label: "Add Userscript...".into(),
            shortcut: "",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 120,
            label: "Export Session...".into(),
            shortcut: "",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 121,
            label: "Import Session...".into(),
            shortcut: "",
            icon: None,
            has_submenu: false,
        });
        e.push(MenuEntry::Separator);
        e.push(MenuEntry::Item {
            id: 113,
            label: "Task Manager".into(),
            shortcut: "Shift+Esc",
            icon: Some(VectorIcon::TaskManager),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 114,
            label: "Developer Tools".into(),
            shortcut: "F12",
            icon: Some(VectorIcon::DevTools),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 115,
            label: "Settings".into(),
            shortcut: "Ctrl+,",
            icon: Some(VectorIcon::Settings),
            has_submenu: false,
        });
        e.push(MenuEntry::Item {
            id: 116,
            label: "Exit".into(),
            shortcut: "",
            icon: Some(VectorIcon::Close),
            has_submenu: false,
        });
        self.entries = e;
    }

    fn desired_size(&self) -> (i32, i32) {
        let dpi = self.dpi;
        let w = scale_px(276, dpi);
        let pad_y = scale_px(8, dpi);
        let row_h = scale_px(32, dpi);
        let sep_h = scale_px(9, dpi);
        let mut h = pad_y * 2;
        for entry in &self.entries {
            match entry {
                MenuEntry::Item { .. } => h += row_h,
                MenuEntry::Separator => h += sep_h,
            }
        }
        (w, h)
    }
}

pub struct BrowserMenuWindow {
    hwnd: HWND,
}

impl BrowserMenuWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        anchor_right: i32,
        anchor_bottom: i32,
        palette: ThemePalette,
        workspaces: Vec<Workspace>,
        active_workspace_id: WorkspaceId,
        is_private: bool,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceBrowserMenu");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(menu_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let dpi = GetDpiForWindow(browser_hwnd).max(96);
        let mut state = BrowserMenuState {
            browser_hwnd,
            palette,
            dpi,
            anchor_right,
            anchor_bottom,
            entries: Vec::new(),
            item_rects: Vec::new(),
            hover_idx: None,
            workspaces_expanded: false,
            workspaces,
            active_workspace_id,
            is_private,
            d2d: None,
        };
        state.rebuild_entries();
        let (w, h) = state.desired_size();
        let (px, py) = clamp_menu_pos(anchor_right, anchor_bottom, w, h);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST,
            class_name,
            w!("Veloce Menu"),
            WS_POPUP,
            px,
            py,
            w,
            h,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        // Windows 11 rounded corners (DWMWA_WINDOW_CORNER_PREFERENCE = 33, DWMWCP_ROUND = 2)
        let corner: u32 = 2;
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33),
            &corner as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );

        let d2d = D2dRenderer::new().ok();
        state.d2d = d2d;
        let boxed = Box::new(state);
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(boxed) as isize);

        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);
        Ok(Self { hwnd })
    }

    pub fn close(self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe fn clamp_menu_pos(anchor_right: i32, anchor_bottom: i32, w: i32, h: i32) -> (i32, i32) {
    let pt = POINT {
        x: anchor_right,
        y: anchor_bottom,
    };
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO {
        cbSize: std::mem::size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let work = if GetMonitorInfoW(mon, &mut mi).as_bool() {
        mi.rcWork
    } else {
        RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        }
    };
    let mut x = anchor_right - w;
    let mut y = anchor_bottom + 4;
    if x + w > work.right - 8 {
        x = work.right - w - 8;
    }
    if x < work.left + 8 {
        x = work.left + 8;
    }
    if y + h > work.bottom - 8 {
        y = (work.bottom - h - 8).max(work.top + 8);
    }
    (x, y)
}

unsafe fn paint_menu(hwnd: HWND, state: &mut BrowserMenuState) {
    let mut rc = RECT::default();
    let _ = GetClientRect(hwnd, &mut rc);
    let w = rc.right - rc.left;
    let h = rc.bottom - rc.top;
    if w <= 0 || h <= 0 {
        return;
    }
    let dpi = state.dpi;
    let dpi_s = dpi as f32 / 96.0;
    state.item_rects.clear();

    let Some(ref mut d2d) = state.d2d else {
        return;
    };
    if !d2d.begin_draw(hwnd, w as u32, h as u32) {
        return;
    }
    let p = state.palette;
    d2d.fill_rect(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        p.menu_bg,
        1.0,
    );
    d2d.stroke_rounded_rect(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        scale_px(10, dpi) as f32,
        p.menu_border,
        1.0,
        1.0,
    );

    let pad_x = scale_px(6, dpi);
    let mut y = scale_px(8, dpi);
    let row_h = scale_px(32, dpi);
    let sep_h = scale_px(9, dpi);
    let icon_sz = scale_px(16, dpi);

    for (idx, entry) in state.entries.iter().enumerate() {
        match entry {
            MenuEntry::Separator => {
                let sy = (y + sep_h / 2) as f32;
                d2d.draw_line(
                    scale_px(12, dpi) as f32,
                    sy,
                    (w - scale_px(12, dpi)) as f32,
                    sy,
                    p.separator,
                    0.8,
                    1.0,
                );
                y += sep_h;
            }
            MenuEntry::Item {
                id,
                label,
                shortcut,
                icon,
                has_submenu,
            } => {
                let row_r = RECT {
                    left: pad_x,
                    top: y,
                    right: w - pad_x,
                    bottom: y + row_h,
                };
                if state.hover_idx == Some(idx) {
                    d2d.fill_rounded_rect(row_r, scale_px(6, dpi) as f32, p.menu_hover_bg, 1.0);
                }
                let icon_r = RECT {
                    left: row_r.left + scale_px(10, dpi),
                    top: row_r.top + (row_h - icon_sz) / 2,
                    right: row_r.left + scale_px(10, dpi) + icon_sz,
                    bottom: row_r.top + (row_h + icon_sz) / 2,
                };
                if let Some(ic) = icon {
                    d2d.draw_icon(*ic, icon_r, p.icon_muted, 0.95, dpi_s);
                }
                let text_l = row_r.left + scale_px(34, dpi);
                let text_r = RECT {
                    left: text_l,
                    top: row_r.top,
                    right: row_r.right - scale_px(76, dpi),
                    bottom: row_r.bottom,
                };
                d2d.draw_text_scaled(
                    label,
                    text_r,
                    p.text_primary,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                if *has_submenu {
                    let chev_r = RECT {
                        left: row_r.right - scale_px(22, dpi),
                        top: row_r.top + (row_h - icon_sz) / 2,
                        right: row_r.right - scale_px(6, dpi),
                        bottom: row_r.top + (row_h + icon_sz) / 2,
                    };
                    d2d.draw_icon(
                        if state.workspaces_expanded {
                            VectorIcon::ChevronDown
                        } else {
                            VectorIcon::ChevronRight
                        },
                        chev_r,
                        p.text_muted,
                        1.0,
                        dpi_s,
                    );
                } else if !shortcut.is_empty() {
                    let sc_r = RECT {
                        left: row_r.right - scale_px(100, dpi),
                        top: row_r.top,
                        right: row_r.right - scale_px(12, dpi),
                        bottom: row_r.bottom,
                    };
                    d2d.draw_text_scaled(
                        shortcut,
                        sc_r,
                        p.text_muted,
                        0.95,
                        TextStyle::Caption,
                        TextAlign::Right,
                        dpi_s,
                    );
                }
                state.item_rects.push((*id, row_r));
                y += row_h;
            }
        }
    }
    d2d.end_draw();
}

unsafe extern "system" fn menu_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BrowserMenuState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            paint_menu(hwnd, state);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            if (wparam.0 & 0xFFFF) as u32 == WA_INACTIVE {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT {
                cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = TrackMouseEvent(&mut tme);
            let x = (lparam.0 as i16) as i32;
            let y = ((lparam.0 >> 16) as i16) as i32;
            let mut new_hover = None;
            let mut item_i = 0usize;
            for (idx, entry) in state.entries.iter().enumerate() {
                if matches!(entry, MenuEntry::Item { .. }) {
                    if let Some((_, r)) = state.item_rects.get(item_i) {
                        if pt_in_rect(*r, x, y) {
                            new_hover = Some(idx);
                            break;
                        }
                    }
                    item_i += 1;
                }
            }
            if new_hover != state.hover_idx {
                state.hover_idx = new_hover;
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            if state.hover_idx.is_some() {
                state.hover_idx = None;
                let _ = InvalidateRect(hwnd, None, false);
            }
            return LRESULT(0);
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP => {
            if msg == WM_LBUTTONUP {
                let x = (lparam.0 as i16) as i32;
                let y = ((lparam.0 >> 16) as i16) as i32;
                for (id, r) in &state.item_rects {
                    if pt_in_rect(*r, x, y) {
                        let cmd_id = *id;
                        if cmd_id == 6999 {
                            state.workspaces_expanded = !state.workspaces_expanded;
                            state.rebuild_entries();
                            let (nw, nh) = state.desired_size();
                            let (nx, ny) =
                                clamp_menu_pos(state.anchor_right, state.anchor_bottom, nw, nh);
                            let _ =
                                SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, nw, nh, SWP_SHOWWINDOW);
                            let _ = InvalidateRect(hwnd, None, false);
                            return LRESULT(0);
                        }
                        let _ = PostMessageW(
                            state.browser_hwnd,
                            WM_APP_MENU_CMD,
                            WPARAM(cmd_id),
                            LPARAM(0),
                        );
                        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                        return LRESULT(0);
                    }
                }
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let vk = wparam.0 as u16;
            if vk == VK_ESCAPE.0 {
                let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                return LRESULT(0);
            }
            if vk == VK_DOWN.0 || vk == VK_UP.0 {
                let valid: Vec<usize> = state
                    .entries
                    .iter()
                    .enumerate()
                    .filter_map(|(i, e)| matches!(e, MenuEntry::Item { .. }).then_some(i))
                    .collect();
                if !valid.is_empty() {
                    let next = match state
                        .hover_idx
                        .and_then(|h| valid.iter().position(|&v| v == h))
                    {
                        Some(pos) => {
                            if vk == VK_DOWN.0 {
                                valid[(pos + 1) % valid.len()]
                            } else {
                                valid[(pos + valid.len() - 1) % valid.len()]
                            }
                        }
                        None => valid[0],
                    };
                    state.hover_idx = Some(next);
                    let _ = InvalidateRect(hwnd, None, false);
                }
                return LRESULT(0);
            }
            if vk == VK_RETURN.0 {
                if let Some(h) = state.hover_idx {
                    if let Some(MenuEntry::Item { id, .. }) = state.entries.get(h) {
                        let cmd_id = *id;
                        if cmd_id == 6999 {
                            state.workspaces_expanded = !state.workspaces_expanded;
                            state.rebuild_entries();
                            let (nw, nh) = state.desired_size();
                            let (nx, ny) =
                                clamp_menu_pos(state.anchor_right, state.anchor_bottom, nw, nh);
                            let _ =
                                SetWindowPos(hwnd, HWND_TOPMOST, nx, ny, nw, nh, SWP_SHOWWINDOW);
                            let _ = InvalidateRect(hwnd, None, false);
                            return LRESULT(0);
                        }
                        let _ = PostMessageW(
                            state.browser_hwnd,
                            WM_APP_MENU_CMD,
                            WPARAM(cmd_id),
                            LPARAM(0),
                        );
                        let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                    }
                }
                return LRESULT(0);
            }
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            return LRESULT(0);
        }
        WM_DESTROY => {
            let _ = PostMessageW(state.browser_hwnd, WM_APP_MENU_CLOSED, WPARAM(0), LPARAM(0));
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}

struct TooltipState {
    text: String,
    palette: ThemePalette,
    font: HFONT,
    dpi: u32,
}

/// Non-activating, themed floating tooltip pill for toolbar and tab buttons.
pub struct TooltipWindow {
    hwnd: HWND,
    visible: bool,
}

impl TooltipWindow {
    pub unsafe fn new(
        parent: HWND,
        palette: ThemePalette,
        dpi: u32,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceTooltip");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tooltip_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOPMOST,
            class_name,
            w!(""),
            WS_POPUP,
            0,
            0,
            10,
            10,
            parent,
            None,
            hinstance,
            None,
        )?;
        let corner: u32 = 3; // DWMWCP_ROUNDSMALL
        let _ = DwmSetWindowAttribute(
            hwnd,
            windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(33),
            &corner as *const u32 as *const _,
            std::mem::size_of::<u32>() as u32,
        );
        let font = CreateFontW(
            -scale_px(12, dpi),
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
        );
        let state = Box::new(TooltipState {
            text: String::new(),
            palette,
            font,
            dpi,
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        Ok(Self {
            hwnd,
            visible: false,
        })
    }

    pub fn is_visible(&self) -> bool {
        self.visible
    }

    pub unsafe fn show_at(
        &mut self,
        anchor_screen_rect: RECT,
        text: &str,
        palette: ThemePalette,
        dpi: u32,
    ) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut TooltipState;
        if ptr.is_null() {
            return;
        }
        let state = &mut *ptr;
        state.text = text.to_string();
        state.palette = palette;
        if state.dpi != dpi {
            state.dpi = dpi;
            if !state.font.is_invalid() {
                let _ = DeleteObject(state.font);
            }
            state.font = CreateFontW(
                -scale_px(12, dpi),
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
            );
        }

        let hdc = GetDC(self.hwnd);
        let mut calc = RECT {
            left: 0,
            top: 0,
            right: 400,
            bottom: 40,
        };
        if !hdc.is_invalid() {
            let old = SelectObject(hdc, state.font);
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            let _ = DrawTextW(
                hdc,
                &mut wide,
                &mut calc,
                DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX,
            );
            let _ = SelectObject(hdc, old);
            let _ = ReleaseDC(self.hwnd, hdc);
        }
        let w = (calc.right - calc.left) + scale_px(18, dpi);
        let h = (calc.bottom - calc.top) + scale_px(10, dpi);
        let cx = (anchor_screen_rect.left + anchor_screen_rect.right) / 2;
        let mut x = cx - w / 2;
        let mut y = anchor_screen_rect.bottom + scale_px(6, dpi);

        let mon = MonitorFromPoint(
            POINT {
                x: cx,
                y: anchor_screen_rect.bottom,
            },
            MONITOR_DEFAULTTONEAREST,
        );
        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(mon, &mut mi).as_bool() {
            if x + w > mi.rcWork.right - 6 {
                x = mi.rcWork.right - w - 6;
            }
            if x < mi.rcWork.left + 6 {
                x = mi.rcWork.left + 6;
            }
            if y + h > mi.rcWork.bottom - 6 {
                y = anchor_screen_rect.top - h - scale_px(6, dpi);
            }
        }

        let _ = SetWindowPos(
            self.hwnd,
            HWND_TOPMOST,
            x,
            y,
            w,
            h,
            SWP_NOACTIVATE | SWP_SHOWWINDOW,
        );
        let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
        let _ = InvalidateRect(self.hwnd, None, false);
        self.visible = true;
    }

    pub unsafe fn hide(&mut self) {
        if self.visible {
            let _ = ShowWindow(self.hwnd, SW_HIDE);
            self.visible = false;
        }
    }
}

impl Drop for TooltipWindow {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn tooltip_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TooltipState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let state = &mut *ptr;
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let bg = CreateSolidBrush(COLORREF(state.palette.menu_bg));
            let _ = FillRect(hdc, &rc, bg);
            let _ = DeleteObject(bg);

            let pen = CreatePen(PS_SOLID, 1, COLORREF(state.palette.menu_border));
            let brush = CreateSolidBrush(COLORREF(state.palette.menu_bg));
            let old_pen = SelectObject(hdc, pen);
            let old_brush = SelectObject(hdc, brush);
            let rad = scale_px(6, state.dpi);
            let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, rad, rad);
            let _ = SelectObject(hdc, old_pen);
            let _ = SelectObject(hdc, old_brush);
            let _ = DeleteObject(pen);
            let _ = DeleteObject(brush);

            let old_font = SelectObject(hdc, state.font);
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, COLORREF(state.palette.text_primary));
            let mut text_rc = RECT {
                left: rc.left + scale_px(9, state.dpi),
                top: rc.top,
                right: rc.right - scale_px(9, state.dpi),
                bottom: rc.bottom,
            };
            let mut wide: Vec<u16> = state.text.encode_utf16().collect();
            let _ = DrawTextW(
                hdc,
                &mut wide,
                &mut text_rc,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX,
            );
            let _ = SelectObject(hdc, old_font);
            let _ = EndPaint(hwnd, &ps);
            return LRESULT(0);
        }
        WM_NCDESTROY => {
            if !state.font.is_invalid() {
                let _ = DeleteObject(state.font);
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            return LRESULT(0);
        }
        _ => {}
    }
    DefWindowProcW(hwnd, msg, wparam, lparam)
}
