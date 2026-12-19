use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject,
    EndPaint, InvalidateRect, SelectObject, SetBkMode, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT,
    DT_SINGLELINE, DT_VCENTER, HFONT, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, KillTimer,
    LoadCursorW, PostMessageW, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    ShowWindow, CW_USEDEFAULT, GWLP_USERDATA, IDC_ARROW, SW_SHOW, WM_CLOSE, WM_DESTROY,
    WM_ERASEBKGND, WM_LBUTTONDOWN, WM_NCDESTROY, WM_PAINT, WM_SIZE, WM_TIMER, WNDCLASSW,
    WS_OVERLAPPEDWINDOW,
};

use crate::core::performance::ProcessTreeMetrics;
use crate::core::resource_manager::SystemMemoryStatus;
use crate::core::tab::TabId;
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{draw_round_box, draw_text_aligned, fill_solid, pt_in_rect, scale_px};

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
    font: HFONT,
    dpi: u32,
    selected_row: Option<usize>,
    row_rects: Vec<RECT>,
    btn_rects: [(TmAction, &'static str, RECT); 5],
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
            row_rects: Vec::new(),
            btn_rects: [
                (TmAction::Activate, "Activate", RECT::default()),
                (TmAction::Suspend, "Suspend", RECT::default()),
                (TmAction::Discard, "Discard", RECT::default()),
                (TmAction::ToggleKeepAwake, "Keep Awake", RECT::default()),
                (TmAction::CloseTab, "Close Tab", RECT::default()),
            ],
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
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = PostMessageW(st.browser_hwnd, WM_APP_TM_REFRESH, WPARAM(0), LPARAM(0));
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
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem_dc, bmp);

            paint_task_manager(mem_dc, w, h, st);

            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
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

unsafe fn paint_task_manager(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    w: i32,
    h: i32,
    st: &mut TaskManagerState,
) {
    let dpi = st.dpi;
    let p = &st.palette;
    let prev = SelectObject(hdc, st.font);
    SetBkMode(hdc, TRANSPARENT);

    fill_solid(
        hdc,
        RECT {
            left: 0,
            top: 0,
            right: w,
            bottom: h,
        },
        p.toolbar_bg,
    );

    let pad = scale_px(14, dpi);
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
    draw_text_aligned(
        hdc,
        &summary,
        RECT {
            left: pad,
            top: pad,
            right: w - pad,
            bottom: pad + scale_px(22, dpi),
        },
        p.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let note = "Attribution: WebView2 shares renderer/GPU/utility processes across tabs; per-tab RAM/CPU is not fabricated.";
    draw_text_aligned(
        hdc,
        note,
        RECT {
            left: pad,
            top: pad + scale_px(22, dpi),
            right: w - pad,
            bottom: pad + scale_px(40, dpi),
        },
        p.text_muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let mut y = pad + scale_px(48, dpi);
    let row_h = scale_px(26, dpi);
    let header_rect = RECT {
        left: pad,
        top: y,
        right: w - pad,
        bottom: y + row_h,
    };
    fill_solid(hdc, header_rect, p.tab_strip_bg);
    draw_row_columns(
        hdc,
        header_rect,
        "Tab Title",
        "Domain",
        "State",
        "Idle",
        "Eligibility / Protection",
        p.text_muted,
        dpi,
    );
    y += row_h + scale_px(2, dpi);

    let footer_h = scale_px(46, dpi);
    let max_y = h - footer_h - pad;
    st.row_rects.clear();

    for (i, row) in st.snapshot.rows.iter().enumerate() {
        if y + row_h > max_y {
            break;
        }
        let rr = RECT {
            left: pad,
            top: y,
            right: w - pad,
            bottom: y + row_h,
        };
        let selected = st.selected_row == Some(i);
        if selected {
            draw_round_box(hdc, rr, scale_px(4, dpi), p.accent, p.accent);
        } else if i % 2 == 1 {
            fill_solid(hdc, rr, p.omnibox_bg);
        }
        let fg = if selected { 0x00FFFFFF } else { p.text_primary };
        draw_row_columns(
            hdc,
            rr,
            &row.title,
            &row.domain,
            &row.state,
            &row.last_active_str,
            &row.protection_str,
            fg,
            dpi,
        );
        st.row_rects.push(rr);
        y += row_h + scale_px(2, dpi);
    }

    // Bottom action bar
    let btn_y = h - pad - scale_px(30, dpi);
    let btn_w = scale_px(108, dpi);
    let btn_h = scale_px(28, dpi);
    let gap = scale_px(8, dpi);
    let mut bx = pad;
    for slot in &mut st.btn_rects {
        let br = RECT {
            left: bx,
            top: btn_y,
            right: bx + btn_w,
            bottom: btn_y + btn_h,
        };
        slot.2 = br;
        let bg = if slot.0 == TmAction::CloseTab {
            p.danger
        } else {
            p.omnibox_bg
        };
        let fg = if slot.0 == TmAction::CloseTab {
            0x00FFFFFF
        } else {
            p.text_primary
        };
        draw_round_box(hdc, br, scale_px(6, dpi), bg, p.omnibox_border);
        draw_text_aligned(hdc, slot.1, br, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        bx += btn_w + gap;
    }

    SelectObject(hdc, prev);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_row_columns(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    rr: RECT,
    c1: &str,
    c2: &str,
    c3: &str,
    c4: &str,
    c5: &str,
    fg: u32,
    dpi: u32,
) {
    let w = rr.right - rr.left;
    let p1 = rr.left + scale_px(6, dpi);
    let p2 = rr.left + (w * 30 / 100);
    let p3 = rr.left + (w * 52 / 100);
    let p4 = rr.left + (w * 65 / 100);
    let p5 = rr.left + (w * 76 / 100);
    let flags = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS;

    draw_text_aligned(
        hdc,
        c1,
        RECT {
            left: p1,
            top: rr.top,
            right: p2 - 4,
            bottom: rr.bottom,
        },
        fg,
        flags,
    );
    draw_text_aligned(
        hdc,
        c2,
        RECT {
            left: p2,
            top: rr.top,
            right: p3 - 4,
            bottom: rr.bottom,
        },
        fg,
        flags,
    );
    draw_text_aligned(
        hdc,
        c3,
        RECT {
            left: p3,
            top: rr.top,
            right: p4 - 4,
            bottom: rr.bottom,
        },
        fg,
        flags,
    );
    draw_text_aligned(
        hdc,
        c4,
        RECT {
            left: p4,
            top: rr.top,
            right: p5 - 4,
            bottom: rr.bottom,
        },
        fg,
        flags,
    );
    draw_text_aligned(
        hdc,
        c5,
        RECT {
            left: p5,
            top: rr.top,
            right: rr.right - 4,
            bottom: rr.bottom,
        },
        fg,
        flags,
    );
}
