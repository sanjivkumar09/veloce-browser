use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HFONT, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    ShowWindow, CW_USEDEFAULT, GWLP_USERDATA, IDC_ARROW, SW_SHOW, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_OVERLAPPEDWINDOW,
};

use crate::core::performance::ProcessTreeMetrics;
use crate::core::resource_manager::SystemMemoryStatus;
use crate::core::tab::TabId;
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

pub const WM_APP_TM_COMMAND: u32 = 0x8010;
pub const WM_APP_TM_REFRESH: u32 = 0x8011;
pub const WM_APP_TM_CLOSED: u32 = 0x8012;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum TmAction {
    Activate = 1,
    Suspend = 2,
    Discard = 3,
    ToggleKeepAwake = 4,
    CloseTab = 5,
}

#[derive(Debug, Clone)]
pub struct TaskManagerRow {
    pub id: TabId,
    pub title: String,
    pub domain: String,
    pub state: String,
    pub last_active_str: String,
    pub protection_str: String,
}

#[derive(Debug, Clone, Default)]
pub struct TaskManagerSnapshot {
    pub metrics: ProcessTreeMetrics,
    pub sys_mem: SystemMemoryStatus,
    pub rows: Vec<TaskManagerRow>,
}

struct TaskManagerState {
    browser_hwnd: HWND,
    snapshot: TaskManagerSnapshot,
    palette: ThemePalette,
    #[allow(dead_code)]
    font: HFONT,
    dpi: u32,
    selected_row: Option<usize>,
    hover_row: Option<usize>,
    hover_btn: Option<TmAction>,
    row_rects: Vec<RECT>,
    btn_rects: [(TmAction, &'static str, RECT); 5],
    d2d: Option<D2dRenderer>,
}

pub struct TaskManagerWindow {
    hwnd: HWND,
}

impl TaskManagerWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        snapshot: TaskManagerSnapshot,
        palette: ThemePalette,
        font: HFONT,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceTaskManagerWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(tm_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hIcon: crate::core::branding::load_brand_icon(32),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Task Manager"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            780,
            480,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let dpi = GetDpiForWindow(hwnd).max(96);
        let dark: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let state = Box::new(TaskManagerState {
            browser_hwnd,
            snapshot,
            palette,
            font,
            dpi,
            selected_row: Some(0),
            hover_row: None,
            hover_btn: None,
            row_rects: Vec::new(),
            btn_rects: [
                (TmAction::Activate, "Activate", RECT::default()),
                (TmAction::Suspend, "Suspend", RECT::default()),
                (TmAction::Discard, "Discard", RECT::default()),
                (TmAction::ToggleKeepAwake, "Keep Awake", RECT::default()),
                (TmAction::CloseTab, "Close Tab", RECT::default()),
            ],
            d2d: D2dRenderer::new().ok(),
        });

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        let _ = SetTimer(hwnd, 1, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        Ok(Self { hwnd })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub unsafe fn update_snapshot(&self, snapshot: TaskManagerSnapshot, palette: ThemePalette) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut TaskManagerState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.snapshot = snapshot;
        st.palette = palette;
        let dark: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if let Some(sel) = st.selected_row {
            if sel >= st.snapshot.rows.len() {
                st.selected_row = st.snapshot.rows.len().checked_sub(1);
            }
        } else if !st.snapshot.rows.is_empty() {
            st.selected_row = Some(0);
        }
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn close(&self) {
        let _ = DestroyWindow(self.hwnd);
    }
}

unsafe extern "system" fn tm_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut TaskManagerState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;
            if let Some(ref mut d2d) = st.d2d {
                d2d.resize(w, h);
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = PostMessageW(st.browser_hwnd, WM_APP_TM_REFRESH, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let h_row = st.row_rects.iter().position(|r| pt_in_rect(*r, x, y));
            let h_btn = st
                .btn_rects
                .iter()
                .find(|(_, _, r)| pt_in_rect(*r, x, y))
                .map(|(a, _, _)| *a);
            if h_row != st.hover_row || h_btn != st.hover_btn {
                st.hover_row = h_row;
                st.hover_btn = h_btn;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            for (i, r) in st.row_rects.iter().enumerate() {
                if pt_in_rect(*r, x, y) {
                    st.selected_row = Some(i);
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            for (action, _, r) in st.btn_rects {
                if pt_in_rect(r, x, y) {
                    if let Some(sel) = st.selected_row {
                        if let Some(row) = st.snapshot.rows.get(sel) {
                            let _ = PostMessageW(
                                st.browser_hwnd,
                                WM_APP_TM_COMMAND,
                                WPARAM(action as usize),
                                LPARAM(row.id.0 as isize),
                            );
                        }
                    }
                    return LRESULT(0);
                }
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            paint_task_manager_d2d(hwnd, w, h, st);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = KillTimer(hwnd, 1);
            let _ = PostMessageW(st.browser_hwnd, WM_APP_TM_CLOSED, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            drop(Box::from_raw(ptr));
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

unsafe fn paint_task_manager_d2d(hwnd: HWND, w: i32, h: i32, st: &mut TaskManagerState) {
    let dpi = st.dpi;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let p = st.palette;
    let pad = scale_px(14, dpi);
    let row_h = scale_px(26, dpi);
    let mut y = pad + scale_px(48, dpi) + row_h + scale_px(4, dpi);
    let footer_h = scale_px(46, dpi);
    let max_y = h - footer_h - pad;

    st.row_rects.clear();
    let mut row_items = Vec::new();
    for (i, _row) in st.snapshot.rows.iter().enumerate() {
        if y + row_h > max_y {
            break;
        }
        let rr = RECT {
            left: pad,
            top: y,
            right: w - pad,
            bottom: y + row_h,
        };
        st.row_rects.push(rr);
        row_items.push((i, rr));
        y += row_h + scale_px(2, dpi);
    }

    let btn_y = h - pad - scale_px(30, dpi);
    let btn_w = scale_px(108, dpi);
    let btn_h = scale_px(28, dpi);
    let gap = scale_px(8, dpi);
    let mut bx = pad;
    for slot in &mut st.btn_rects {
        slot.2 = RECT {
            left: bx,
            top: btn_y,
            right: bx + btn_w,
            bottom: btn_y + btn_h,
        };
        bx += btn_w + gap;
    }

    let Some(ref mut d2d) = st.d2d else {
        return;
    };
    if !d2d.begin_draw(hwnd, w as u32, h as u32) {
        return;
    }

    d2d.fill_rect(
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        p.toolbar_bg,
        1.0,
    );

    let priv_mb = st.snapshot.metrics.total_private_bytes as f64 / (1024.0 * 1024.0);
    let ws_mb = st.snapshot.metrics.total_working_set_bytes as f64 / (1024.0 * 1024.0);
    let tree_note = if st.snapshot.metrics.includes_webview_processes {
        ""
    } else {
        " [Host Only]"
    };
    let summary = format!(
        "Process Tree: {} procs{}  |  Private: {:.1} MB  |  Working Set: {:.1} MB  |  CPU: {:.1}%  |  System RAM: {}%",
        st.snapshot.metrics.process_count,
        tree_note,
        priv_mb,
        ws_mb,
        st.snapshot.metrics.cpu_percent,
        st.snapshot.sys_mem.load_percent,
    );
    d2d.draw_text_scaled(
        &summary,
        RECT {
            left: pad,
            top: pad,
            right: w - pad,
            bottom: pad + scale_px(22, dpi),
        },
        p.text_primary,
        1.0,
        TextStyle::BodySemiBold,
        TextAlign::Left,
        dpi_s,
    );

    let note = "Attribution: WebView2 shares renderer/GPU/utility processes across tabs; per-tab RAM/CPU is not fabricated.";
    d2d.draw_text_scaled(
        note,
        RECT {
            left: pad,
            top: pad + scale_px(22, dpi),
            right: w - pad,
            bottom: pad + scale_px(40, dpi),
        },
        p.text_muted,
        1.0,
        TextStyle::Caption,
        TextAlign::Left,
        dpi_s,
    );

    let header_rect = RECT {
        left: pad,
        top: pad + scale_px(48, dpi),
        right: w - pad,
        bottom: pad + scale_px(48, dpi) + row_h,
    };
    d2d.fill_rounded_rect(header_rect, 6.0 * dpi_s, p.tab_strip_bg, 1.0);
    draw_row_columns_d2d(
        d2d,
        header_rect,
        "Tab Title",
        "Domain",
        "State",
        "Idle",
        "Eligibility / Protection",
        p.text_muted,
        dpi,
        dpi_s,
    );

    for (i, rr) in row_items {
        let row = &st.snapshot.rows[i];
        let selected = st.selected_row == Some(i);
        let hovered = st.hover_row == Some(i);
        if selected {
            d2d.fill_rounded_rect(rr, 6.0 * dpi_s, p.accent, 1.0);
        } else if hovered {
            d2d.fill_rounded_rect(rr, 6.0 * dpi_s, p.hover_bg, 1.0);
        } else if i % 2 == 1 {
            d2d.fill_rounded_rect(rr, 6.0 * dpi_s, p.surface_subtle, 1.0);
        }
        let fg = if selected { 0x00FFFFFF } else { p.text_primary };
        draw_row_columns_d2d(
            d2d,
            rr,
            &row.title,
            &row.domain,
            &row.state,
            &row.last_active_str,
            &row.protection_str,
            fg,
            dpi,
            dpi_s,
        );
    }

    for slot in &st.btn_rects {
        let is_close = slot.0 == TmAction::CloseTab;
        let is_hov = st.hover_btn == Some(slot.0);
        let bg = if is_close {
            p.danger
        } else if is_hov {
            p.hover_bg
        } else {
            p.omnibox_bg
        };
        let fg = if is_close { 0x00FFFFFF } else { p.text_primary };
        d2d.fill_rounded_rect(slot.2, 7.0 * dpi_s, bg, 1.0);
        d2d.stroke_rounded_rect(
            slot.2,
            7.0 * dpi_s,
            if is_close { p.danger } else { p.omnibox_border },
            1.0,
            1.0,
        );
        d2d.draw_text_scaled(
            slot.1,
            slot.2,
            fg,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
    }

    d2d.end_draw();
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_row_columns_d2d(
    d2d: &D2dRenderer,
    rr: RECT,
    c1: &str,
    c2: &str,
    c3: &str,
    c4: &str,
    c5: &str,
    fg: u32,
    dpi: u32,
    dpi_s: f32,
) {
    let w = rr.right - rr.left;
    let p1 = rr.left + scale_px(8, dpi);
    let p2 = rr.left + (w * 30 / 100);
    let p3 = rr.left + (w * 52 / 100);
    let p4 = rr.left + (w * 65 / 100);
    let p5 = rr.left + (w * 76 / 100);

    for (txt, l, r) in [
        (c1, p1, p2 - 4),
        (c2, p2, p3 - 4),
        (c3, p3, p4 - 4),
        (c4, p4, p5 - 4),
        (c5, p5, rr.right - 6),
    ] {
        d2d.draw_text_scaled(
            txt,
            RECT {
                left: l,
                top: rr.top,
                right: r,
                bottom: rr.bottom,
            },
            fg,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    }
}
