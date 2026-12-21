use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, CreateSolidBrush, DeleteObject, EndPaint, InvalidateRect, SetBkColor, SetTextColor,
    HBRUSH, HDC, HFONT, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetWindowLongPtrW,
    GetWindowTextLengthW, GetWindowTextW, LoadCursorW, PostMessageW, RegisterClassW, SendMessageW,
    SetForegroundWindow, SetTimer, SetWindowLongPtrW, SetWindowPos, ShowWindow, CW_USEDEFAULT,
    EN_CHANGE, ES_AUTOHSCROLL, GWLP_USERDATA, HWND_TOP, IDC_ARROW, SWP_NOACTIVATE, SWP_NOZORDER,
    SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_NCDESTROY, WM_PAINT, WM_SETFONT, WM_SIZE, WM_TIMER, WNDCLASSW, WS_CHILD,
    WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::core::bookmarks::BookmarkItem;
use crate::core::downloads::{format_bytes, format_eta, DownloadRecord};
use crate::core::history::HistoryEntry;
use crate::core::importer::ExternalBrowser;
use crate::core::profile::ProfileInfo;
use crate::core::theme::ThemePalette;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

pub const WM_APP_MGR_CMD: u32 = 0x8030;
pub const WM_APP_MGR_REFRESH: u32 = 0x8031;
pub const WM_APP_MGR_CLOSED: u32 = 0x8032;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ManagerTab {
    #[default]
    Bookmarks,
    History,
    Downloads,
    ProfilesAndImport,
}

impl ManagerTab {
    pub const ALL: [Self; 4] = [
        Self::Bookmarks,
        Self::History,
        Self::Downloads,
        Self::ProfilesAndImport,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bookmarks => "Bookmarks",
            Self::History => "History",
            Self::Downloads => "Downloads",
            Self::ProfilesAndImport => "Profiles & Import",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ManagerAction {
    SwitchTab(ManagerTab),
    SearchChanged(String),
    OpenUrl(String),
    OpenAllBookmarks,
    BookmarkCurrentPage,
    CreateBookmarkFolder,
    DeleteBookmark(i64),
    ExportBookmarksHtml,
    ImportBookmarksHtml,
    DeleteHistory(i64),
    ClearHistoryHour,
    ClearHistoryAll,
    PauseDownload(u64),
    ResumeDownload(u64),
    CancelDownload(u64),
    RetryDownload(u64),
    OpenDownloadFile(u64),
    ShowDownloadInFolder(u64),
    CopyDownloadLink(u64),
    RemoveDownload(u64),
    OpenDownloadsFolder,
    ClearCompletedDownloads,
    CreateProfile,
    LaunchProfile(String),
    DeleteProfile(String),
    ImportFromBrowser(ExternalBrowser),
}

#[derive(Debug, Clone, Default)]
#[allow(dead_code)]
pub struct ManagerSnapshot {
    pub is_private: bool,
    pub active_profile: String,
    pub bookmarks: Vec<BookmarkItem>,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadRecord>,
    pub profiles: Vec<ProfileInfo>,
    pub status_message: String,
}

#[allow(dead_code)]
struct ManagerWinState {
    browser_hwnd: HWND,
    search_hwnd: HWND,
    edit_brush: Option<HBRUSH>,
    active_tab: ManagerTab,
    search_query: String,
    snapshot: ManagerSnapshot,
    palette: ThemePalette,
    #[allow(dead_code)]
    font: HFONT,
    dpi: u32,
    selected_idx: Option<usize>,
    tab_rects: Vec<(ManagerTab, RECT)>,
    row_rects: Vec<(usize, RECT)>,
    btn_rects: Vec<(ManagerAction, String, RECT)>,
    d2d: Option<D2dRenderer>,
}

#[allow(dead_code)]
pub struct ManagerWindow {
    hwnd: HWND,
}

#[allow(dead_code)]
impl ManagerWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        initial_tab: ManagerTab,
        snapshot: ManagerSnapshot,
        palette: ThemePalette,
        #[allow(dead_code)] font: HFONT,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceManagerWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(mgr_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Library & Profiles"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            900,
            580,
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

        let search_hwnd = CreateWindowExW(
            Default::default(),
            w!("EDIT"),
            w!(""),
            WS_CHILD
                | WS_VISIBLE
                | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
            scale_px(14, dpi),
            scale_px(54, dpi),
            scale_px(300, dpi),
            scale_px(24, dpi),
            hwnd,
            None,
            hinstance,
            None,
        )?;
        SendMessageW(search_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
        let edit_brush = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(
            palette.omnibox_bg,
        )));

        let mut st = Box::new(ManagerWinState {
            browser_hwnd,
            search_hwnd,
            edit_brush,
            active_tab: initial_tab,
            search_query: String::new(),
            snapshot,
            palette,
            font,
            dpi,
            selected_idx: Some(0),
            tab_rects: Vec::new(),
            row_rects: Vec::new(),
            btn_rects: Vec::new(),
            d2d: D2dRenderer::new().ok(),
        });
        st.rebuild_layout(900, 580);

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(st) as isize);
        let _ = SetTimer(hwnd, 1, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        Ok(Self { hwnd })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub unsafe fn set_tab_and_snapshot(
        &self,
        tab: Option<ManagerTab>,
        snapshot: ManagerSnapshot,
        palette: ThemePalette,
    ) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut ManagerWinState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        if let Some(t) = tab {
            st.active_tab = t;
        }
        st.snapshot = snapshot;
        st.palette = palette;
        let dark: i32 = if palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        if let Some(old) = st.edit_brush.take() {
            let _ = DeleteObject(old);
        }
        st.edit_brush = Some(CreateSolidBrush(windows::Win32::Foundation::COLORREF(
            palette.omnibox_bg,
        )));
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        st.rebuild_layout((rc.right - rc.left).max(400), (rc.bottom - rc.top).max(300));
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn close(&self) {
        let _ = DestroyWindow(self.hwnd);
    }
}

#[allow(dead_code)]
impl ManagerWinState {
    unsafe fn rebuild_layout(&mut self, w: i32, h: i32) {
        let dpi = self.dpi;
        let pad = scale_px(14, dpi);
        let gap = scale_px(8, dpi);

        self.tab_rects.clear();
        let mut tx = pad;
        let tw = scale_px(140, dpi);
        let th = scale_px(30, dpi);
        for tab in ManagerTab::ALL {
            self.tab_rects.push((
                tab,
                RECT {
                    left: tx,
                    top: pad,
                    right: tx + tw,
                    bottom: pad + th,
                },
            ));
            tx += tw + gap;
        }

        let search_y = pad + th + scale_px(10, dpi);
        let _ = SetWindowPos(
            self.search_hwnd,
            HWND_TOP,
            pad + scale_px(6, dpi),
            search_y + scale_px(3, dpi),
            scale_px(320, dpi).min(w - pad * 2),
            scale_px(22, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        self.btn_rects.clear();
        let btn_y = h - pad - scale_px(30, dpi);
        let btn_h = scale_px(28, dpi);
        let btn_w = scale_px(124, dpi);
        let mut bx = pad;

        let mut add_btn = |act: ManagerAction, lbl: &str| {
            if bx + btn_w <= w - pad {
                self.btn_rects.push((
                    act,
                    lbl.to_string(),
                    RECT {
                        left: bx,
                        top: btn_y,
                        right: bx + btn_w,
                        bottom: btn_y + btn_h,
                    },
                ));
                bx += btn_w + gap;
            }
        };

        let sel = self.selected_idx;
        match self.active_tab {
            ManagerTab::Bookmarks => {
                if let Some(i) = sel {
                    if let Some(bm) = self.snapshot.bookmarks.get(i) {
                        add_btn(ManagerAction::OpenUrl(bm.url.clone()), "Open");
                        add_btn(ManagerAction::DeleteBookmark(bm.id), "Delete");
                    }
                }
                add_btn(ManagerAction::BookmarkCurrentPage, "+ Bookmark Page");
                add_btn(ManagerAction::CreateBookmarkFolder, "+ New Folder");
                add_btn(ManagerAction::OpenAllBookmarks, "Open All");
                add_btn(ManagerAction::ExportBookmarksHtml, "Export HTML");
                add_btn(ManagerAction::ImportBookmarksHtml, "Import HTML");
            }
            ManagerTab::History => {
                if let Some(i) = sel {
                    if let Some(he) = self.snapshot.history.get(i) {
                        add_btn(ManagerAction::OpenUrl(he.url.clone()), "Open");
                        add_btn(ManagerAction::DeleteHistory(he.id), "Delete");
                    }
                }
                add_btn(ManagerAction::ClearHistoryHour, "Clear Last Hour");
                add_btn(ManagerAction::ClearHistoryAll, "Clear All");
            }
            ManagerTab::Downloads => {
                if let Some(i) = sel {
                    if let Some(dl) = self.snapshot.downloads.get(i) {
                        add_btn(ManagerAction::PauseDownload(dl.id), "Pause");
                        add_btn(ManagerAction::ResumeDownload(dl.id), "Resume");
                        add_btn(ManagerAction::CancelDownload(dl.id), "Cancel");
                        add_btn(ManagerAction::OpenDownloadFile(dl.id), "Open File");
                        add_btn(ManagerAction::ShowDownloadInFolder(dl.id), "Show Folder");
                        add_btn(ManagerAction::RemoveDownload(dl.id), "Remove");
                    }
                }
            }
            ManagerTab::ProfilesAndImport => {
                add_btn(ManagerAction::CreateProfile, "+ New Profile");
                if let Some(i) = sel {
                    if let Some(prof) = self.snapshot.profiles.get(i) {
                        add_btn(ManagerAction::LaunchProfile(prof.id.clone()), "Open Window");
                        add_btn(
                            ManagerAction::DeleteProfile(prof.id.clone()),
                            "Delete Profile",
                        );
                    }
                }
                for b in ExternalBrowser::ALL {
                    add_btn(
                        ManagerAction::ImportFromBrowser(b),
                        &format!("Import {}", b.label()),
                    );
                }
            }
        }
    }

    fn row_count(&self) -> usize {
        match self.active_tab {
            ManagerTab::Bookmarks => self.snapshot.bookmarks.len(),
            ManagerTab::History => self.snapshot.history.len(),
            ManagerTab::Downloads => self.snapshot.downloads.len(),
            ManagerTab::ProfilesAndImport => self.snapshot.profiles.len(),
        }
    }
}

#[allow(dead_code)]
unsafe extern "system" fn mgr_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ManagerWinState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(400);
            let h = (rc.bottom - rc.top).max(300);
            if let Some(ref mut d2d) = st.d2d {
                d2d.resize(w as u32, h as u32);
            }
            st.rebuild_layout(w, h);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            let _ = PostMessageW(st.browser_hwnd, WM_APP_MGR_REFRESH, WPARAM(0), LPARAM(0));
            LRESULT(0)
        }
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut core::ffi::c_void);
            if ctrl == st.search_hwnd && code == EN_CHANGE {
                let len = GetWindowTextLengthW(st.search_hwnd);
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = GetWindowTextW(st.search_hwnd, &mut buf);
                st.search_query = String::from_utf16_lossy(&buf[..copied as usize]);
                let boxed = Box::into_raw(Box::new(ManagerAction::SearchChanged(
                    st.search_query.clone(),
                )));
                let _ = PostMessageW(
                    st.browser_hwnd,
                    WM_APP_MGR_CMD,
                    WPARAM(boxed as usize),
                    LPARAM(0),
                );
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.text_primary),
            );
            SetBkColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.omnibox_bg),
            );
            if let Some(b) = st.edit_brush {
                return LRESULT(b.0 as isize);
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            for (tab, r) in &st.tab_rects {
                if pt_in_rect(*r, x, y) {
                    let boxed = Box::into_raw(Box::new(ManagerAction::SwitchTab(*tab)));
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_MGR_CMD,
                        WPARAM(boxed as usize),
                        LPARAM(0),
                    );
                    return LRESULT(0);
                }
            }
            for (idx, r) in &st.row_rects {
                if pt_in_rect(*r, x, y) {
                    st.selected_idx = Some(*idx);
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    st.rebuild_layout((rc.right - rc.left).max(400), (rc.bottom - rc.top).max(300));
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            for (act, _, r) in &st.btn_rects {
                if pt_in_rect(*r, x, y) {
                    let boxed = Box::into_raw(Box::new(act.clone()));
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_MGR_CMD,
                        WPARAM(boxed as usize),
                        LPARAM(0),
                    );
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
            paint_manager_win_d2d(hwnd, w, h, st);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = windows::Win32::UI::WindowsAndMessaging::KillTimer(hwnd, 1);
            let _ = PostMessageW(st.browser_hwnd, WM_APP_MGR_CLOSED, WPARAM(0), LPARAM(0));
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let mut boxed = Box::from_raw(ptr);
            if let Some(b) = boxed.edit_brush.take() {
                let _ = DeleteObject(b);
            }
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[allow(dead_code)]
unsafe fn paint_manager_win_d2d(hwnd: HWND, w: i32, h: i32, st: &mut ManagerWinState) {
    let p = st.palette;
    let dpi = st.dpi;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let pad = scale_px(14, dpi);
    let search_y = pad + scale_px(40, dpi);
    let mut y = search_y + scale_px(38, dpi);
    let row_h = scale_px(28, dpi);
    let max_y = h - pad - scale_px(42, dpi);
    st.row_rects.clear();

    let count = st.row_count();
    let mut rows_to_draw = Vec::new();
    for i in 0..count {
        if y + row_h > max_y {
            break;
        }
        let rr = RECT {
            left: pad,
            top: y,
            right: w - pad,
            bottom: y + row_h,
        };
        st.row_rects.push((i, rr));
        rows_to_draw.push((i, rr));
        y += row_h + scale_px(3, dpi);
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

    for (tab, r) in &st.tab_rects {
        let sel = st.active_tab == *tab;
        let (bg, fg) = if sel {
            (p.accent, 0x00FFFFFF)
        } else {
            (p.omnibox_bg, p.text_primary)
        };
        d2d.fill_rounded_rect(*r, 7.0 * dpi_s, bg, 1.0);
        d2d.stroke_rounded_rect(
            *r,
            7.0 * dpi_s,
            if sel { p.accent } else { p.omnibox_border },
            1.0,
            1.0,
        );
        d2d.draw_text_scaled(
            tab.label(),
            *r,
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

    let search_r = RECT {
        left: pad,
        top: search_y,
        right: pad + scale_px(332, dpi).min(w - pad * 2),
        bottom: search_y + scale_px(28, dpi),
    };
    d2d.fill_rounded_rect(search_r, 7.0 * dpi_s, p.omnibox_bg, 1.0);
    d2d.stroke_rounded_rect(search_r, 7.0 * dpi_s, p.omnibox_border, 1.0, 1.0);

    let status_hdr = if !st.snapshot.status_message.is_empty() {
        st.snapshot.status_message.clone()
    } else if st.snapshot.is_private {
        "Private Window (history not persisted)".to_string()
    } else {
        String::new()
    };
    if !status_hdr.is_empty() {
        d2d.draw_text_scaled(
            &status_hdr,
            RECT {
                left: pad + scale_px(344, dpi),
                top: search_y,
                right: w - pad,
                bottom: search_y + scale_px(28, dpi),
            },
            p.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    }

    if rows_to_draw.is_empty() {
        let empty_msg = match st.active_tab {
            ManagerTab::Bookmarks => "No bookmarks saved yet.",
            ManagerTab::History => "No browsing history recorded.",
            ManagerTab::Downloads => "No downloads in this session.",
            ManagerTab::ProfilesAndImport => "No profiles found.",
        };
        d2d.draw_text_scaled(
            empty_msg,
            RECT {
                left: pad,
                top: search_y + scale_px(64, dpi),
                right: w - pad,
                bottom: search_y + scale_px(96, dpi),
            },
            p.text_muted,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
    }

    for (i, rr) in rows_to_draw {
        let selected = st.selected_idx == Some(i);
        if selected {
            d2d.fill_rounded_rect(rr, 6.0 * dpi_s, p.accent, 1.0);
        } else if i % 2 == 1 {
            d2d.fill_rounded_rect(rr, 6.0 * dpi_s, p.surface_subtle, 1.0);
        }
        let fg = if selected { 0x00FFFFFF } else { p.text_primary };
        let line = match st.active_tab {
            ManagerTab::Bookmarks => {
                let b = &st.snapshot.bookmarks[i];
                format!("{}  —  {}", b.title, b.url)
            }
            ManagerTab::History => {
                let he = &st.snapshot.history[i];
                format!("{}  —  {}", he.title, he.url)
            }
            ManagerTab::Downloads => {
                let dl = &st.snapshot.downloads[i];
                let pct = dl
                    .progress_percent()
                    .map(|pv| format!("{pv}%"))
                    .unwrap_or_else(|| "-".into());
                let eta = if dl.status == crate::core::downloads::DownloadStatus::InProgress {
                    format!(" | {}", format_eta(dl.eta_seconds, false, dl.speed_bps > 0))
                } else {
                    String::new()
                };
                let warn = if dl.is_executable_warning {
                    " [Executable]"
                } else {
                    ""
                };
                format!(
                    "{}{}  |  {} ({}){}  |  {}  |  {}",
                    dl.filename,
                    warn,
                    dl.status.label(),
                    pct,
                    eta,
                    format_bytes(dl.bytes_received),
                    dl.source_url
                )
            }
            ManagerTab::ProfilesAndImport => {
                let prof = &st.snapshot.profiles[i];
                let active = if prof.id == st.snapshot.active_profile {
                    " (Active)"
                } else {
                    ""
                };
                format!("{} {}{}", prof.icon, prof.name, active)
            }
        };
        d2d.draw_text_scaled(
            &line,
            RECT {
                left: rr.left + scale_px(10, dpi),
                right: rr.right - scale_px(10, dpi),
                ..rr
            },
            fg,
            1.0,
            TextStyle::Body,
            TextAlign::Left,
            dpi_s,
        );
    }

    for (_, lbl, r) in &st.btn_rects {
        d2d.fill_rounded_rect(*r, 7.0 * dpi_s, p.omnibox_bg, 1.0);
        d2d.stroke_rounded_rect(*r, 7.0 * dpi_s, p.omnibox_border, 1.0, 1.0);
        d2d.draw_text_scaled(
            lbl,
            *r,
            p.text_primary,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
    }

    d2d.end_draw();
}
