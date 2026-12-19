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
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    GWLP_USERDATA, IDC_ARROW, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_CAPTION, WS_POPUPWINDOW,
};

use crate::core::shield::{ShieldMode, TabShieldCounts};
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{draw_round_box, draw_text_aligned, fill_solid, pt_in_rect, scale_px};

pub const WM_APP_SHIELD_CMD: u32 = 0x8060;
pub const WM_APP_SHIELD_CLOSED: u32 = 0x8061;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShieldCmd {
    ToggleSite(bool), // unused payload; toggles current host
    SetMode(ShieldMode),
    OpenPrivacySettings,
}

#[derive(Debug, Clone)]
pub struct ShieldPanelSnapshot {
    pub host: String,
    pub mode: ShieldMode,
    pub site_disabled: bool,
    pub counts: TabShieldCounts,
}

struct ShieldPanelState {
    browser_hwnd: HWND,
    snap: ShieldPanelSnapshot,
    palette: ThemePalette,
    font: HFONT,
    dpi: u32,
    toggle_site_rect: RECT,
    mode_rects: [(ShieldMode, RECT); 3],
    privacy_settings_rect: RECT,
}

pub struct ShieldPanelWindow {
    hwnd: HWND,
}

impl ShieldPanelWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        x: i32,
        y: i32,
        snap: ShieldPanelSnapshot,
        palette: ThemePalette,
        font: HFONT,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceShieldPanel");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(shield_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Shield"),
            WS_POPUPWINDOW | WS_CAPTION,
            x,
            y,
            340,
            290,
            browser_hwnd,
            None,
            hinstance,
            None,
        )?;

        let dpi = GetDpiForWindow(hwnd).max(96);
        let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowPos(
            hwnd,
            HWND::default(),
            x,
            y,
            scale_px(330, dpi),
            scale_px(310, dpi),
            windows::Win32::UI::WindowsAndMessaging::SWP_NOZORDER
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE,
        );
        let dark: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );

        let st = Box::new(ShieldPanelState {
            browser_hwnd,
            snap,
            palette,
            font,
            dpi,
            toggle_site_rect: RECT::default(),
            mode_rects: [
                (ShieldMode::Off, RECT::default()),
                (ShieldMode::Balanced, RECT::default()),
                (ShieldMode::Strict, RECT::default()),
            ],
            privacy_settings_rect: RECT::default(),
        });
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        Ok(Self { hwnd })
    }

    #[allow(dead_code)]
    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub unsafe fn update(&self, snap: ShieldPanelSnapshot, palette: ThemePalette) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut ShieldPanelState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.snap = snap;
        st.palette = palette;
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn close(&self) {
        let _ = DestroyWindow(self.hwnd);
    }
}

unsafe extern "system" fn shield_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ShieldPanelState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if pt_in_rect(st.toggle_site_rect, x, y) {
                let boxed = Box::into_raw(Box::new(ShieldCmd::ToggleSite(true)));
                let _ = PostMessageW(
                    st.browser_hwnd,
                    WM_APP_SHIELD_CMD,
                    WPARAM(boxed as usize),
                    LPARAM(0),
                );
                return LRESULT(0);
            }
            for (m, r) in st.mode_rects {
                if pt_in_rect(r, x, y) {
                    let boxed = Box::into_raw(Box::new(ShieldCmd::SetMode(m)));
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_SHIELD_CMD,
                        WPARAM(boxed as usize),
                        LPARAM(0),
                    );
                    return LRESULT(0);
                }
            }
            if pt_in_rect(st.privacy_settings_rect, x, y) {
                let boxed = Box::into_raw(Box::new(ShieldCmd::OpenPrivacySettings));
                let _ = PostMessageW(
                    st.browser_hwnd,
                    WM_APP_SHIELD_CMD,
                    WPARAM(boxed as usize),
                    LPARAM(0),
                );
                return LRESULT(0);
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
            let mem = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old = SelectObject(mem, bmp);

            paint_shield(mem, w, h, st);

            let _ = BitBlt(hdc, 0, 0, w, h, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = PostMessageW(st.browser_hwnd, WM_APP_SHIELD_CLOSED, WPARAM(0), LPARAM(0));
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

unsafe fn paint_shield(
    hdc: windows::Win32::Graphics::Gdi::HDC,
    w: i32,
    h: i32,
    st: &mut ShieldPanelState,
) {
    let p = &st.palette;
    let dpi = st.dpi;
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

    let pad = scale_px(16, dpi);
    let inner_w = w - pad * 2;
    let host_lbl = if st.snap.host.is_empty() {
        "Internal / Local Page"
    } else {
        &st.snap.host
    };
    draw_text_aligned(
        hdc,
        host_lbl,
        RECT {
            left: pad,
            top: pad,
            right: w - pad,
            bottom: pad + scale_px(22, dpi),
        },
        p.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );

    let status = if st.snap.mode == ShieldMode::Off {
        "Status: Shield Off"
    } else if st.snap.site_disabled {
        "Status: Disabled for this website"
    } else {
        "Status: Active Filtering"
    };
    draw_text_aligned(
        hdc,
        status,
        RECT {
            left: pad,
            top: pad + scale_px(24, dpi),
            right: w - pad,
            bottom: pad + scale_px(44, dpi),
        },
        if st.snap.mode != ShieldMode::Off && !st.snap.site_disabled {
            p.accent
        } else {
            p.text_muted
        },
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let ads_txt = format!(
        "Blocked Advertising Requests: {}",
        st.snap.counts.blocked_ads
    );
    let trk_txt = format!(
        "Blocked Tracking Requests: {}",
        st.snap.counts.blocked_trackers
    );
    draw_text_aligned(
        hdc,
        &ads_txt,
        RECT {
            left: pad,
            top: pad + scale_px(54, dpi),
            right: w - pad,
            bottom: pad + scale_px(74, dpi),
        },
        p.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );
    draw_text_aligned(
        hdc,
        &trk_txt,
        RECT {
            left: pad,
            top: pad + scale_px(76, dpi),
            right: w - pad,
            bottom: pad + scale_px(96, dpi),
        },
        p.text_primary,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    let btn_h = scale_px(28, dpi);
    let mut y = pad + scale_px(108, dpi);
    st.toggle_site_rect = RECT {
        left: pad,
        top: y,
        right: w - pad,
        bottom: y + btn_h,
    };
    let site_btn_lbl = if st.snap.site_disabled {
        "Enable Shield for This Site"
    } else {
        "Disable Shield for This Site"
    };
    draw_round_box(
        hdc,
        st.toggle_site_rect,
        scale_px(6, dpi),
        p.omnibox_bg,
        p.omnibox_border,
    );
    draw_text_aligned(
        hdc,
        site_btn_lbl,
        st.toggle_site_rect,
        p.text_primary,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    y += btn_h + scale_px(14, dpi);
    let seg_w = (inner_w - scale_px(8, dpi)) / 3;
    for (i, m) in ShieldMode::ALL.iter().enumerate() {
        let r = RECT {
            left: pad + i as i32 * (seg_w + scale_px(4, dpi)),
            top: y,
            right: if i == 2 {
                w - pad
            } else {
                pad + i as i32 * (seg_w + scale_px(4, dpi)) + seg_w
            },
            bottom: y + btn_h,
        };
        st.mode_rects[i] = (*m, r);
        let sel = st.snap.mode == *m;
        let (bg, fg) = if sel {
            (p.accent, 0x00FFFFFF)
        } else {
            (p.omnibox_bg, p.text_primary)
        };
        draw_round_box(hdc, r, scale_px(6, dpi), bg, p.omnibox_border);
        draw_text_aligned(
            hdc,
            m.label(),
            r,
            fg,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    y += btn_h + scale_px(14, dpi);
    st.privacy_settings_rect = RECT {
        left: pad,
        top: y,
        right: w - pad,
        bottom: y + btn_h,
    };
    draw_round_box(
        hdc,
        st.privacy_settings_rect,
        scale_px(6, dpi),
        p.omnibox_bg,
        p.omnibox_border,
    );
    draw_text_aligned(
        hdc,
        "Privacy & Security Settings...",
        st.privacy_settings_rect,
        p.text_primary,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE | windows::Win32::Graphics::Gdi::DT_NOPREFIX,
    );

    SelectObject(hdc, prev);
}
