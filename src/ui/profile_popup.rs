use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, EndPaint, GetMonitorInfoW, InvalidateRect, MonitorFromWindow, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW, LoadCursorW,
    PostMessageW, RegisterClassW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWLP_USERDATA,
    HWND_TOPMOST, IDC_ARROW, SWP_SHOWWINDOW, SW_HIDE, WM_ERASEBKGND, WM_KEYDOWN, WM_KILLFOCUS,
    WM_LBUTTONDOWN, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_NCDESTROY, WM_PAINT, WM_SIZE, WNDCLASSW,
    WS_EX_TOOLWINDOW, WS_POPUP,
};

use crate::core::profile::ProfileInfo;
use crate::core::theme::{rgb_to_colorref, ThemePalette};
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

pub const WM_APP_PROFILE_ACTION: u32 = 0x8094;

#[derive(Debug, Clone)]
pub enum ProfilePopupAction {
    SwitchProfile(String),
    EditCurrentProfile,
    ImportBrowserData,
    OpenPrivateWindow,
    OpenGuestWindow,
    CreateProfile,
    ManageAllProfiles,
}

pub struct ProfilePopupWindow {
    hwnd: HWND,
}

struct ProfilePopupState {
    browser_hwnd: HWND,
    profiles: Vec<ProfileInfo>,
    active_profile_id: String,
    palette: ThemePalette,
    dpi: u32,
    scroll: i32,
    max_scroll: i32,
    hover_idx: Option<usize>,
    hits: Vec<(RECT, ProfilePopupAction)>,
    d2d: Option<D2dRenderer>,
}

fn profile_initials(name: &str) -> String {
    let mut chars = name
        .split_whitespace()
        .filter_map(|w| w.chars().next())
        .take(2)
        .collect::<String>();
    if chars.is_empty() {
        chars.push('V');
    }
    chars.to_uppercase()
}

impl ProfilePopupWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        anchor_right: i32,
        anchor_bottom: i32,
        profiles: Vec<ProfileInfo>,
        active_profile_id: String,
        palette: ThemePalette,
        dpi: u32,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceProfilePopup");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(profile_popup_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let w = scale_px(356, dpi);
        let list_rows = profiles.len().clamp(1, 6) as i32;
        let desired_h = scale_px(310, dpi) + list_rows * scale_px(44, dpi);

        let mut mi = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let hmon = MonitorFromWindow(browser_hwnd, MONITOR_DEFAULTTONEAREST);
        let work = if GetMonitorInfoW(hmon, &mut mi).as_bool() {
            mi.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        };

        let h = desired_h.min((work.bottom - work.top - scale_px(24, dpi)).max(scale_px(340, dpi)));
        let x = (anchor_right - w).clamp(work.left + 8, (work.right - w - 8).max(work.left + 8));
        let y = anchor_bottom.clamp(work.top + 8, (work.bottom - h - 8).max(work.top + 8));

        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            class_name,
            w!("Profiles"),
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

        let d2d = D2dRenderer::new().ok();
        let st = Box::new(ProfilePopupState {
            browser_hwnd,
            profiles,
            active_profile_id,
            palette,
            dpi,
            scroll: 0,
            max_scroll: 0,
            hover_idx: None,
            hits: Vec::new(),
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

unsafe extern "system" fn profile_popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ProfilePopupState;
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
        WM_KEYDOWN => {
            if wparam.0 as u16 == 0x1B {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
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
        WM_MOUSEWHEEL => {
            let delta = ((wparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let step = scale_px(40, st.dpi);
            st.scroll = (st.scroll - (delta / 120) * step).clamp(0, st.max_scroll);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let hov = st.hits.iter().rposition(|(r, _)| pt_in_rect(*r, x, y));
            if hov != st.hover_idx {
                st.hover_idx = hov;
                let _ = InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let Some((_, act)) = st.hits.iter().rev().find(|(r, _)| pt_in_rect(*r, x, y)) {
                let boxed = Box::into_raw(Box::new(act.clone()));
                let _ = ShowWindow(hwnd, SW_HIDE);
                let _ = PostMessageW(
                    st.browser_hwnd,
                    WM_APP_PROFILE_ACTION,
                    WPARAM(boxed as usize),
                    LPARAM(0),
                );
            }
            LRESULT(0)
        }
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            paint_profile_popup(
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

unsafe fn paint_profile_popup(hwnd: HWND, w: u32, h: u32, st: &mut ProfilePopupState) {
    let Some(ref mut d2d) = st.d2d else {
        return;
    };
    if !d2d.begin_draw(hwnd, w, h) {
        return;
    }
    st.hits.clear();
    let p = &st.palette;
    let dpi = st.dpi;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let full = RECT {
        left: 0,
        top: 0,
        right: w as i32,
        bottom: h as i32,
    };
    d2d.fill_rounded_rect(full, 12.0 * dpi_s, p.menu_bg, 1.0);
    d2d.stroke_rounded_rect(full, 12.0 * dpi_s, p.menu_border, 1.0, 1.0);

    let pad = scale_px(14, dpi);
    let ix = pad;
    let iw = w as i32 - pad * 2;
    let mut y = pad;

    // Header: Active profile circular avatar + display name + Edit button
    let cur_prof = st
        .profiles
        .iter()
        .find(|pr| pr.id == st.active_profile_id)
        .cloned()
        .unwrap_or_default();
    let av_sz = scale_px(44, dpi);
    let av_r = RECT {
        left: ix,
        top: y,
        right: ix + av_sz,
        bottom: y + av_sz,
    };
    d2d.fill_rounded_rect(
        av_r,
        av_sz as f32 * 0.5,
        rgb_to_colorref(cur_prof.color_rgb),
        1.0,
    );
    d2d.draw_text_scaled(
        &profile_initials(&cur_prof.name),
        av_r,
        0xFFFFFF,
        1.0,
        TextStyle::BodySemiBold,
        TextAlign::Center,
        dpi_s,
    );
    d2d.draw_text_scaled(
        &cur_prof.name,
        RECT {
            left: av_r.right + scale_px(12, dpi),
            top: y + scale_px(2, dpi),
            right: ix + iw - scale_px(64, dpi),
            bottom: y + scale_px(24, dpi),
        },
        p.text_primary,
        1.0,
        TextStyle::BodySemiBold,
        TextAlign::Left,
        dpi_s,
    );
    d2d.draw_text_scaled(
        "Active profile",
        RECT {
            left: av_r.right + scale_px(12, dpi),
            top: y + scale_px(24, dpi),
            right: ix + iw - scale_px(64, dpi),
            bottom: y + scale_px(42, dpi),
        },
        p.text_muted,
        1.0,
        TextStyle::Caption,
        TextAlign::Left,
        dpi_s,
    );
    let edit_r = RECT {
        left: ix + iw - scale_px(56, dpi),
        top: y + scale_px(8, dpi),
        right: ix + iw,
        bottom: y + scale_px(34, dpi),
    };
    d2d.fill_rounded_rect(edit_r, 7.0 * dpi_s, p.hover_bg, 1.0);
    d2d.draw_text_scaled(
        "Edit",
        edit_r,
        p.text_primary,
        1.0,
        TextStyle::Caption,
        TextAlign::Center,
        dpi_s,
    );
    st.hits
        .push((edit_r, ProfilePopupAction::EditCurrentProfile));
    y += av_sz + scale_px(12, dpi);

    // Quick Actions
    let actions = [
        ("Import Browser Data", ProfilePopupAction::ImportBrowserData),
        ("Open Private Window", ProfilePopupAction::OpenPrivateWindow),
        ("Open Guest Window", ProfilePopupAction::OpenGuestWindow),
    ];
    for (lbl, act) in actions {
        let rr = RECT {
            left: ix,
            top: y,
            right: ix + iw,
            bottom: y + scale_px(32, dpi),
        };
        let hov = st.hover_idx == Some(st.hits.len());
        if hov {
            d2d.fill_rounded_rect(rr, 7.0 * dpi_s, p.menu_hover_bg, 1.0);
        }
        d2d.draw_text_scaled(
            lbl,
            RECT {
                left: rr.left + scale_px(10, dpi),
                top: rr.top,
                right: rr.right - scale_px(10, dpi),
                bottom: rr.bottom,
            },
            p.text_primary,
            1.0,
            TextStyle::Body,
            TextAlign::Left,
            dpi_s,
        );
        st.hits.push((rr, act));
        y += scale_px(34, dpi);
    }

    // Divider
    y += scale_px(4, dpi);
    d2d.fill_rect(
        RECT {
            left: ix,
            top: y,
            right: ix + iw,
            bottom: y + 1,
        },
        p.separator,
        1.0,
    );
    y += scale_px(8, dpi);

    // Scrollable Other Profiles list
    let footer_h = scale_px(46, dpi);
    let list_vp = RECT {
        left: ix,
        top: y,
        right: ix + iw,
        bottom: (h as i32 - footer_h).max(y + scale_px(40, dpi)),
    };
    d2d.push_clip(list_vp);
    let row_h = scale_px(42, dpi);
    let total_list_h = st.profiles.len() as i32 * row_h;
    let vp_h = (list_vp.bottom - list_vp.top).max(1);
    st.max_scroll = (total_list_h - vp_h).max(0);
    st.scroll = st.scroll.clamp(0, st.max_scroll);

    let mut ly = list_vp.top - st.scroll;
    for pr in &st.profiles {
        let rr = RECT {
            left: list_vp.left,
            top: ly,
            right: list_vp.right,
            bottom: ly + row_h - scale_px(4, dpi),
        };
        if rr.bottom > list_vp.top && rr.top < list_vp.bottom {
            let is_active = pr.id == st.active_profile_id;
            let hov = st.hover_idx == Some(st.hits.len());
            if hov || is_active {
                d2d.fill_rounded_rect(
                    rr,
                    8.0 * dpi_s,
                    if is_active { p.accent } else { p.menu_hover_bg },
                    if is_active { 0.14 } else { 1.0 },
                );
            }
            let av_sm = scale_px(26, dpi);
            let av_rc = RECT {
                left: rr.left + scale_px(8, dpi),
                top: rr.top + ((rr.bottom - rr.top) - av_sm) / 2,
                right: rr.left + scale_px(8, dpi) + av_sm,
                bottom: rr.top + ((rr.bottom - rr.top) + av_sm) / 2,
            };
            d2d.fill_rounded_rect(
                av_rc,
                av_sm as f32 * 0.5,
                rgb_to_colorref(pr.color_rgb),
                1.0,
            );
            d2d.draw_text_scaled(
                &profile_initials(&pr.name),
                av_rc,
                0xFFFFFF,
                1.0,
                TextStyle::Caption,
                TextAlign::Center,
                dpi_s,
            );
            d2d.draw_text_scaled(
                &pr.name,
                RECT {
                    left: av_rc.right + scale_px(10, dpi),
                    top: rr.top,
                    right: rr.right - scale_px(28, dpi),
                    bottom: rr.bottom,
                },
                p.text_primary,
                1.0,
                TextStyle::Body,
                TextAlign::Left,
                dpi_s,
            );
            if is_active {
                d2d.draw_text_scaled(
                    "✓",
                    RECT {
                        left: rr.right - scale_px(26, dpi),
                        top: rr.top,
                        right: rr.right - scale_px(6, dpi),
                        bottom: rr.bottom,
                    },
                    p.accent,
                    1.0,
                    TextStyle::BodySemiBold,
                    TextAlign::Center,
                    dpi_s,
                );
            }
            let clipped_hit = RECT {
                left: rr.left,
                top: rr.top.max(list_vp.top),
                right: rr.right,
                bottom: rr.bottom.min(list_vp.bottom),
            };
            if clipped_hit.bottom > clipped_hit.top {
                st.hits.push((
                    clipped_hit,
                    ProfilePopupAction::SwitchProfile(pr.id.clone()),
                ));
            }
        }
        ly += row_h;
    }
    d2d.pop_clip();

    // Footer: + Add Profile & Manage All
    let fy = h as i32 - footer_h + scale_px(6, dpi);
    let half = (iw - scale_px(8, dpi)) / 2;
    let add_r = RECT {
        left: ix,
        top: fy,
        right: ix + half,
        bottom: fy + scale_px(32, dpi),
    };
    let mgr_r = RECT {
        left: ix + half + scale_px(8, dpi),
        top: fy,
        right: ix + iw,
        bottom: fy + scale_px(32, dpi),
    };
    d2d.fill_rounded_rect(add_r, 8.0 * dpi_s, p.hover_bg, 1.0);
    d2d.draw_text_scaled(
        "+ Add Profile",
        add_r,
        p.text_primary,
        1.0,
        TextStyle::Caption,
        TextAlign::Center,
        dpi_s,
    );
    st.hits.push((add_r, ProfilePopupAction::CreateProfile));

    d2d.fill_rounded_rect(mgr_r, 8.0 * dpi_s, p.hover_bg, 1.0);
    d2d.draw_text_scaled(
        "Manage Profiles",
        mgr_r,
        p.text_primary,
        1.0,
        TextStyle::Caption,
        TextAlign::Center,
        dpi_s,
    );
    st.hits.push((mgr_r, ProfilePopupAction::ManageAllProfiles));

    d2d.end_draw();
}
