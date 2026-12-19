use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, HFONT, PAINTSTRUCT};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetForegroundWindow, SetWindowLongPtrW, ShowWindow,
    GWLP_USERDATA, IDC_ARROW, SW_SHOW, WM_CLOSE, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT, WNDCLASSW, WS_CAPTION, WS_POPUPWINDOW,
};

use crate::core::shield::{ShieldDiagnostics, ShieldMode, TabShieldCounts};
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};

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
    pub diagnostics: ShieldDiagnostics,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ShieldHover {
    None,
    ToggleSite,
    Mode(ShieldMode),
    PrivacySettings,
}

struct ShieldPanelState {
    browser_hwnd: HWND,
    snap: ShieldPanelSnapshot,
    palette: ThemePalette,
    #[allow(dead_code)]
    font: HFONT,
    dpi: u32,
    hover: ShieldHover,
    toggle_site_rect: RECT,
    mode_rects: [(ShieldMode, RECT); 3],
    privacy_settings_rect: RECT,
    d2d: Option<D2dRenderer>,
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
            hIcon: crate::core::branding::load_brand_icon(32),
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
            scale_px(350, dpi),
            scale_px(396, dpi),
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
            hover: ShieldHover::None,
            toggle_site_rect: RECT::default(),
            mode_rects: [
                (ShieldMode::Off, RECT::default()),
                (ShieldMode::Balanced, RECT::default()),
                (ShieldMode::Strict, RECT::default()),
            ],
            privacy_settings_rect: RECT::default(),
            d2d: D2dRenderer::new().ok(),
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
        let dark: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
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
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let next = if pt_in_rect(st.toggle_site_rect, x, y) {
                ShieldHover::ToggleSite
            } else if pt_in_rect(st.privacy_settings_rect, x, y) {
                ShieldHover::PrivacySettings
            } else {
                st.mode_rects
                    .iter()
                    .find(|(_, r)| pt_in_rect(*r, x, y))
                    .map(|(m, _)| ShieldHover::Mode(*m))
                    .unwrap_or(ShieldHover::None)
            };
            if next != st.hover {
                st.hover = next;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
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
            let _ = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);
            paint_shield_d2d(hwnd, w, h, st);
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

unsafe fn paint_shield_d2d(hwnd: HWND, w: i32, h: i32, st: &mut ShieldPanelState) {
    let p = st.palette;
    let dpi = st.dpi;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let pad = scale_px(16, dpi);
    let inner_w = w - pad * 2;
    let btn_h = scale_px(30, dpi);

    let mut y = pad + scale_px(184, dpi);
    st.toggle_site_rect = RECT {
        left: pad,
        top: y,
        right: w - pad,
        bottom: y + btn_h,
    };
    y += btn_h + scale_px(12, dpi);
    let seg_w = (inner_w - scale_px(8, dpi)) / 3;
    for (i, m) in ShieldMode::ALL.iter().enumerate() {
        st.mode_rects[i] = (
            *m,
            RECT {
                left: pad + i as i32 * (seg_w + scale_px(4, dpi)),
                top: y,
                right: if i == 2 {
                    w - pad
                } else {
                    pad + i as i32 * (seg_w + scale_px(4, dpi)) + seg_w
                },
                bottom: y + btn_h,
            },
        );
    }
    y += btn_h + scale_px(12, dpi);
    st.privacy_settings_rect = RECT {
        left: pad,
        top: y,
        right: w - pad,
        bottom: y + btn_h,
    };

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

    let icon_r = RECT {
        left: pad,
        top: pad,
        right: pad + scale_px(24, dpi),
        bottom: pad + scale_px(24, dpi),
    };
    let active = st.snap.mode != ShieldMode::Off && !st.snap.site_disabled;
    d2d.draw_icon(
        VectorIcon::Shield,
        icon_r,
        if active { p.accent } else { p.text_muted },
        1.0,
        dpi_s,
    );

    let host_lbl = if st.snap.host.is_empty() {
        "Internal / Local Page"
    } else {
        &st.snap.host
    };
    d2d.draw_text_scaled(
        host_lbl,
        RECT {
            left: icon_r.right + scale_px(8, dpi),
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

    let status = if st.snap.mode == ShieldMode::Off {
        "Status: Shield Off"
    } else if st.snap.site_disabled {
        "Status: Disabled for this website"
    } else {
        "Status: Active Filtering"
    };
    d2d.draw_text_scaled(
        status,
        RECT {
            left: pad,
            top: pad + scale_px(26, dpi),
            right: w - pad,
            bottom: pad + scale_px(46, dpi),
        },
        if active { p.accent } else { p.text_muted },
        1.0,
        TextStyle::Caption,
        TextAlign::Left,
        dpi_s,
    );

    let mut cy = pad + scale_px(54, dpi);
    let d = &st.snap.diagnostics;
    let upd = match d.last_updated_epoch_s {
        Some(ts) => format!("Updated epoch: {ts}"),
        None => "Updated: Built-in baseline".to_string(),
    };
    let lines = [
        format!(
            "Page Blocked: {} ads, {} trackers, {} cosmetic",
            st.snap.counts.blocked_ads,
            st.snap.counts.blocked_trackers,
            st.snap.counts.cosmetic_applied
        ),
        format!(
            "Session: {} eval / {} blocked ({} cosmetic)",
            d.requests_evaluated, d.requests_blocked, d.cosmetic_filters_applied
        ),
        format!(
            "Active Rules: {}  |  Exceptions: {}",
            d.active_rules, d.disabled_site_count
        ),
        format!("Engine: {}", d.list_status),
        upd,
    ];
    for line in lines {
        d2d.draw_text_scaled(
            &line,
            RECT {
                left: pad,
                top: cy,
                right: w - pad,
                bottom: cy + scale_px(20, dpi),
            },
            p.text_primary,
            0.9,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        cy += scale_px(22, dpi);
    }

    let toggle_lbl = if st.snap.site_disabled {
        "Enable Shield for This Site"
    } else {
        "Disable Shield for This Site"
    };
    let toggle_bg = if st.hover == ShieldHover::ToggleSite {
        p.hover_bg
    } else {
        p.omnibox_bg
    };
    d2d.fill_rounded_rect(st.toggle_site_rect, 7.0 * dpi_s, toggle_bg, 1.0);
    d2d.stroke_rounded_rect(st.toggle_site_rect, 7.0 * dpi_s, p.omnibox_border, 1.0, 1.0);
    d2d.draw_text_scaled(
        toggle_lbl,
        st.toggle_site_rect,
        p.text_primary,
        1.0,
        TextStyle::Body,
        TextAlign::Center,
        dpi_s,
    );

    for (m, r) in st.mode_rects {
        let sel = st.snap.mode == m;
        let hov = st.hover == ShieldHover::Mode(m);
        let (bg, fg) = if sel {
            (p.accent, 0x00FFFFFF)
        } else if hov {
            (p.hover_bg, p.text_primary)
        } else {
            (p.omnibox_bg, p.text_primary)
        };
        d2d.fill_rounded_rect(r, 7.0 * dpi_s, bg, 1.0);
        d2d.stroke_rounded_rect(
            r,
            7.0 * dpi_s,
            if sel { p.accent } else { p.omnibox_border },
            1.0,
            1.0,
        );
        d2d.draw_text_scaled(
            m.label(),
            r,
            fg,
            1.0,
            if sel {
                TextStyle::BodySemiBold
            } else {
                TextStyle::Body
            },
            TextAlign::Center,
            dpi_s,
        );
    }

    let priv_bg = if st.hover == ShieldHover::PrivacySettings {
        p.hover_bg
    } else {
        p.omnibox_bg
    };
    d2d.fill_rounded_rect(st.privacy_settings_rect, 7.0 * dpi_s, priv_bg, 1.0);
    d2d.stroke_rounded_rect(
        st.privacy_settings_rect,
        7.0 * dpi_s,
        p.omnibox_border,
        1.0,
        1.0,
    );
    d2d.draw_text_scaled(
        "Privacy & Security Settings...",
        st.privacy_settings_rect,
        p.text_primary,
        1.0,
        TextStyle::Body,
        TextAlign::Center,
        dpi_s,
    );

    d2d.end_draw();
}
