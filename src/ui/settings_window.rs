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
    SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow, CW_USEDEFAULT, EN_CHANGE,
    ES_AUTOHSCROLL, GWLP_USERDATA, HWND_TOP, IDC_ARROW, SWP_NOACTIVATE, SWP_NOZORDER, SW_SHOW,
    WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT, WM_DESTROY, WM_ERASEBKGND, WM_LBUTTONDOWN, WM_NCDESTROY,
    WM_PAINT, WM_SETFONT, WM_SIZE, WNDCLASSW, WS_CHILD, WS_OVERLAPPEDWINDOW, WS_VISIBLE,
};

use crate::core::navigation::SearchEngine;
use crate::core::resource_manager::PerformanceProfile;
use crate::core::settings::{BrowserSettings, SidebarMode, StartupBehavior, TabLayoutMode};
use crate::core::shortcuts::BrowserCommand;
use crate::core::theme::{
    BackdropStyle, MotionIntensity, NewTabStyle, ThemeMode, ThemePalette, UiDensity, ACCENT_PRESETS,
};
use crate::core::workspace::Workspace;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

pub const WM_APP_SETTINGS_CMD: u32 = 0x8020;
pub const WM_APP_SETTINGS_CLOSED: u32 = 0x8021;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsCategory {
    General,
    #[default]
    Appearance,
    TabsAndWorkspaces,
    Performance,
    Search,
    PrivacySecurity,
    Profiles,
    Downloads,
    Shortcuts,
    About,
}

impl SettingsCategory {
    pub const ALL: [Self; 10] = [
        Self::General,
        Self::Appearance,
        Self::TabsAndWorkspaces,
        Self::Performance,
        Self::Search,
        Self::PrivacySecurity,
        Self::Profiles,
        Self::Downloads,
        Self::Shortcuts,
        Self::About,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Appearance => "Appearance",
            Self::TabsAndWorkspaces => "Tabs & Workspaces",
            Self::Performance => "Performance",
            Self::Search => "Search",
            Self::PrivacySecurity => "Privacy & Security",
            Self::Profiles => "Profiles",
            Self::Downloads => "Downloads",
            Self::Shortcuts => "Keyboard Shortcuts",
            Self::About => "About Veloce",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingsCmd {
    SetTheme(ThemeMode),
    SetAccent(u32),
    SetDensity(UiDensity),
    SetTabLayout(TabLayoutMode),
    SetTabShape(crate::core::settings::TabShape),
    SetSidebarMode(SidebarMode),
    ToggleBookmarksBar,
    SetBookmarksBarMode(crate::core::settings::BookmarksBarMode),
    ToggleBookmarkBtn,
    ToggleDownloadsBtn,
    ToggleDevToolsBtn,
    ToggleTaskMgrBtn,
    ToggleProfileBtn,
    ResetToolbar,
    SetSearchEngine(SearchEngine),
    SetStartup(StartupBehavior),
    SetPerfProfile(PerformanceProfile),
    ToggleSleepTabs,
    ToggleAutoDiscard,
    ToggleNewTabClock,
    ToggleNewTabBrand,
    ToggleNewTabShortcuts,
    ToggleNewTabFrequent,
    SetMotionIntensity(MotionIntensity),
    SetBackdropStyle(BackdropStyle),
    SetNewTabStyle(NewTabStyle),
    SetBuiltinWallpaper(Option<&'static str>),
    SetWallpaperDim(u8),
    SetWallpaperBlur(u8),
    ResetAppearance,
    CreateWorkspace,
    CreateTabGroup,
    TogglePinActiveTab,
    ResetShortcuts,
    OpenTaskManager,
    SetShieldMode(crate::core::shield::ShieldMode),
    UpdateFilterLists,
    RevokeAllPermissions,
    TogglePasswordAutosave,
    ToggleGeneralAutofill,
    ClearBrowsingData(crate::core::browsing_data::ClearTimeRange),
    AddUserScript,
    ToggleUserScript(usize),
    DeleteUserScript(usize),
    OpenImportWizard,
    OpenProfilesPage,
    ToggleOnlineSuggestions,
    SelectThemePreset(crate::core::theme::VeloceThemePreset),
    SaveCustomTheme,
    CheckForUpdates,
}

#[allow(dead_code)]
pub struct SettingsWindow {
    hwnd: HWND,
}

#[allow(dead_code)]
struct SettingsWinState {
    browser_hwnd: HWND,
    search_hwnd: HWND,
    search_query: String,
    edit_brush: Option<HBRUSH>,
    settings: BrowserSettings,
    workspaces: Vec<Workspace>,
    palette: ThemePalette,
    #[allow(dead_code)]
    font: HFONT,
    dpi: u32,
    active_cat: SettingsCategory,
    cat_rects: Vec<(SettingsCategory, RECT)>,
    action_rects: Vec<(SettingsCmd, String, bool, RECT)>,
    info_lines: Vec<String>,
    d2d: Option<D2dRenderer>,
}

#[allow(dead_code)]
impl SettingsWindow {
    pub unsafe fn open(
        browser_hwnd: HWND,
        settings: BrowserSettings,
        workspaces: Vec<Workspace>,
        palette: ThemePalette,
        #[allow(dead_code)] font: HFONT,
    ) -> windows::core::Result<Self> {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceSettingsWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(settings_wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Settings"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            880,
            600,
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
            scale_px(14, dpi),
            scale_px(190, dpi),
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

        let mut state = Box::new(SettingsWinState {
            browser_hwnd,
            search_hwnd,
            search_query: String::new(),
            edit_brush,
            settings,
            workspaces,
            palette,
            font,
            dpi,
            active_cat: SettingsCategory::Appearance,
            cat_rects: Vec::new(),
            action_rects: Vec::new(),
            info_lines: Vec::new(),
            d2d: D2dRenderer::new().ok(),
        });
        state.rebuild_layout(880, 600);

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(state) as isize);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = SetForegroundWindow(hwnd);
        let _ = InvalidateRect(hwnd, None, false);

        Ok(Self { hwnd })
    }

    pub fn hwnd(&self) -> HWND {
        self.hwnd
    }

    pub unsafe fn set_category(&self, cat: SettingsCategory) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsWinState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.active_cat = cat;
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        st.rebuild_layout((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1));
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    pub unsafe fn sync(
        &self,
        settings: BrowserSettings,
        workspaces: Vec<Workspace>,
        palette: ThemePalette,
    ) {
        let ptr = GetWindowLongPtrW(self.hwnd, GWLP_USERDATA) as *mut SettingsWinState;
        if ptr.is_null() {
            return;
        }
        let st = &mut *ptr;
        st.settings = settings;
        st.workspaces = workspaces;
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

impl SettingsWinState {
    unsafe fn rebuild_layout(&mut self, w: i32, _h: i32) {
        let dpi = self.dpi;
        let pad = scale_px(14, dpi);
        let nav_w = scale_px(210, dpi);

        let _ = SetWindowPos(
            self.search_hwnd,
            HWND_TOP,
            pad + scale_px(6, dpi),
            pad + scale_px(4, dpi),
            nav_w - pad * 2 - scale_px(12, dpi),
            scale_px(22, dpi),
            SWP_NOZORDER | SWP_NOACTIVATE,
        );

        self.cat_rects.clear();
        let mut cy = pad + scale_px(42, dpi);
        let cat_h = scale_px(30, dpi);
        for cat in SettingsCategory::ALL {
            self.cat_rects.push((
                cat,
                RECT {
                    left: pad,
                    top: cy,
                    right: nav_w - pad,
                    bottom: cy + cat_h,
                },
            ));
            cy += cat_h + scale_px(4, dpi);
        }

        self.action_rects.clear();
        self.info_lines.clear();

        let cx = nav_w + scale_px(24, dpi);
        let cw = (w - cx - scale_px(24, dpi)).max(220);
        let mut y = pad + scale_px(38, dpi);
        let btn_h = scale_px(28, dpi);
        let gap = scale_px(6, dpi);
        let q = self.search_query.trim().to_ascii_lowercase();

        let mut add_btn =
            |cmd: SettingsCmd, label: &str, selected: bool, x: i32, bw: i32, yy: i32| {
                self.action_rects.push((
                    cmd,
                    label.to_string(),
                    selected,
                    RECT {
                        left: x,
                        top: yy,
                        right: x + bw,
                        bottom: yy + btn_h,
                    },
                ));
            };

        if !q.is_empty() {
            // Search across all settings
            let mut candidates: Vec<(SettingsCmd, String, bool)> = Vec::new();
            for m in ThemeMode::ALL {
                candidates.push((
                    SettingsCmd::SetTheme(m),
                    format!("Theme: {}", m.label()),
                    self.settings.theme_mode == m,
                ));
            }
            for d in UiDensity::ALL {
                candidates.push((
                    SettingsCmd::SetDensity(d),
                    format!("Density: {}", d.label()),
                    self.settings.density == d,
                ));
            }
            for tl in TabLayoutMode::ALL {
                candidates.push((
                    SettingsCmd::SetTabLayout(tl),
                    format!("Tab Layout: {}", tl.label()),
                    self.settings.tab_layout == tl,
                ));
            }
            for p in PerformanceProfile::ALL {
                candidates.push((
                    SettingsCmd::SetPerfProfile(p),
                    format!("Performance Profile: {}", p.label()),
                    self.settings.performance_profile == p,
                ));
            }
            for e in SearchEngine::ALL {
                candidates.push((
                    SettingsCmd::SetSearchEngine(e),
                    format!("Search Engine: {}", e.label()),
                    self.settings.search_engine == e,
                ));
            }
            candidates.push((
                SettingsCmd::ToggleBookmarksBar,
                "Show Bookmarks Bar".to_string(),
                self.settings.show_bookmarks_bar,
            ));
            candidates.push((
                SettingsCmd::ToggleSleepTabs,
                "Suspend Idle Background Tabs".to_string(),
                self.settings.suspend_background_tabs,
            ));
            candidates.push((
                SettingsCmd::ToggleAutoDiscard,
                "Opt-in Auto-Discard Suspended Tabs".to_string(),
                self.settings.auto_discard_suspended_tabs,
            ));
            candidates.push((
                SettingsCmd::ResetShortcuts,
                "Reset Keyboard Shortcuts to Default".to_string(),
                false,
            ));

            for (cmd, lbl, sel) in candidates {
                if lbl.to_ascii_lowercase().contains(&q) {
                    add_btn(cmd, &lbl, sel, cx, cw.min(360), y);
                    y += btn_h + gap;
                }
            }
            return;
        }

        match self.active_cat {
            SettingsCategory::General => {
                for sb in StartupBehavior::ALL {
                    add_btn(
                        SettingsCmd::SetStartup(sb),
                        sb.label(),
                        self.settings.startup_behavior == sb,
                        cx,
                        cw.min(320),
                        y,
                    );
                    y += btn_h + gap;
                }
                y += scale_px(10, dpi);
                add_btn(
                    SettingsCmd::ToggleNewTabClock,
                    "New Tab: Show Clock",
                    self.settings.new_tab.show_clock,
                    cx,
                    cw.min(320),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ToggleNewTabShortcuts,
                    "New Tab: Show Shortcuts",
                    self.settings.new_tab.show_shortcuts,
                    cx,
                    cw.min(320),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ToggleNewTabFrequent,
                    "New Tab: Show Frequent Sites",
                    self.settings.new_tab.show_frequent,
                    cx,
                    cw.min(320),
                    y,
                );
            }
            SettingsCategory::Appearance => {
                let third = (cw - gap * 2) / 3;
                for (i, m) in ThemeMode::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetTheme(*m),
                        m.label(),
                        self.settings.theme_mode == *m,
                        cx + i as i32 * (third + gap),
                        third,
                        y,
                    );
                }
                y += btn_h + scale_px(14, dpi);
                let fifth = (cw - gap * 4) / 5;
                for (i, a) in ACCENT_PRESETS.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetAccent(a.rgb),
                        a.name,
                        self.settings.accent_rgb == a.rgb,
                        cx + i as i32 * (fifth + gap),
                        fifth,
                        y,
                    );
                }
                y += btn_h + scale_px(14, dpi);
                let half = (cw - gap) / 2;
                for (i, d) in UiDensity::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetDensity(*d),
                        d.label(),
                        self.settings.density == *d,
                        cx + i as i32 * (half + gap),
                        half,
                        y,
                    );
                }
                y += btn_h + scale_px(14, dpi);
                for (i, tl) in TabLayoutMode::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetTabLayout(*tl),
                        tl.label(),
                        self.settings.tab_layout == *tl,
                        cx + i as i32 * (half + gap),
                        half,
                        y,
                    );
                }
                y += btn_h + scale_px(10, dpi);
                add_btn(
                    SettingsCmd::SetSidebarMode(SidebarMode::Expanded),
                    "Sidebar: Expanded",
                    self.settings.sidebar_mode == SidebarMode::Expanded,
                    cx,
                    half,
                    y,
                );
                add_btn(
                    SettingsCmd::SetSidebarMode(SidebarMode::CompactIcons),
                    "Sidebar: Compact Icons",
                    self.settings.sidebar_mode == SidebarMode::CompactIcons,
                    cx + half + gap,
                    half,
                    y,
                );
                y += btn_h + scale_px(10, dpi);
                add_btn(
                    SettingsCmd::ToggleBookmarksBar,
                    "Bookmarks Bar",
                    self.settings.show_bookmarks_bar,
                    cx,
                    half,
                    y,
                );
                add_btn(
                    SettingsCmd::ResetToolbar,
                    "Reset Toolbar Defaults",
                    false,
                    cx + half + gap,
                    half,
                    y,
                );
                y += btn_h + scale_px(10, dpi);
                let third_m = (cw - gap * 2) / 3;
                for (i, mi) in MotionIntensity::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetMotionIntensity(*mi),
                        mi.label(),
                        self.settings.motion_intensity == *mi,
                        cx + i as i32 * (third_m + gap),
                        third_m,
                        y,
                    );
                }
                y += btn_h + scale_px(10, dpi);
                for (i, bs) in BackdropStyle::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetBackdropStyle(*bs),
                        bs.label(),
                        self.settings.backdrop_style == *bs,
                        cx + i as i32 * (half + gap),
                        half,
                        y,
                    );
                }
                y += btn_h + scale_px(10, dpi);
                let fourth = (cw - gap * 3) / 4;
                for (i, nts) in NewTabStyle::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetNewTabStyle(*nts),
                        nts.label(),
                        self.settings.new_tab.style == *nts,
                        cx + i as i32 * (fourth + gap),
                        fourth,
                        y,
                    );
                }
                y += btn_h + scale_px(10, dpi);
                add_btn(
                    SettingsCmd::ToggleNewTabBrand,
                    "NTP: Brand Mark",
                    self.settings.new_tab.show_brand,
                    cx,
                    fourth,
                    y,
                );
                add_btn(
                    SettingsCmd::SetWallpaperDim(15),
                    "Dim 15%",
                    (self.settings.new_tab.wallpaper_dim - 0.15).abs() < 0.05,
                    cx + fourth + gap,
                    fourth,
                    y,
                );
                add_btn(
                    SettingsCmd::SetWallpaperDim(35),
                    "Dim 35%",
                    (self.settings.new_tab.wallpaper_dim - 0.35).abs() < 0.05,
                    cx + (fourth + gap) * 2,
                    fourth,
                    y,
                );
                add_btn(
                    SettingsCmd::ResetAppearance,
                    "Reset Appearance",
                    false,
                    cx + (fourth + gap) * 3,
                    fourth,
                    y,
                );
                y += btn_h + scale_px(10, dpi);
                add_btn(
                    SettingsCmd::ToggleBookmarkBtn,
                    "Btn: Bookmark",
                    self.settings.show_bookmark_btn,
                    cx,
                    half,
                    y,
                );
                add_btn(
                    SettingsCmd::ToggleDownloadsBtn,
                    "Btn: Downloads",
                    self.settings.show_downloads_btn,
                    cx + half + gap,
                    half,
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ToggleDevToolsBtn,
                    "Btn: DevTools",
                    self.settings.show_devtools_btn,
                    cx,
                    half,
                    y,
                );
                add_btn(
                    SettingsCmd::ToggleTaskMgrBtn,
                    "Btn: Task Mgr",
                    self.settings.show_task_manager_btn,
                    cx + half + gap,
                    half,
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ToggleProfileBtn,
                    "Btn: Profile",
                    self.settings.show_profile_btn,
                    cx,
                    half,
                    y,
                );
            }
            SettingsCategory::TabsAndWorkspaces => {
                let half = (cw - gap) / 2;
                add_btn(
                    SettingsCmd::CreateWorkspace,
                    "+ New Workspace",
                    false,
                    cx,
                    half,
                    y,
                );
                add_btn(
                    SettingsCmd::CreateTabGroup,
                    "+ New Tab Group",
                    false,
                    cx + half + gap,
                    half,
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::TogglePinActiveTab,
                    "Pin / Unpin Active Tab",
                    false,
                    cx,
                    cw.min(320),
                    y,
                );
                self.info_lines
                    .push(format!("Active Workspaces: {}", self.workspaces.len()));
                for ws in &self.workspaces {
                    self.info_lines.push(format!("  {} {}", ws.icon, ws.name));
                }
            }
            SettingsCategory::Performance => {
                let third = (cw - gap * 2) / 3;
                for (i, p) in PerformanceProfile::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetPerfProfile(*p),
                        p.label(),
                        self.settings.performance_profile == *p,
                        cx + i as i32 * (third + gap),
                        third,
                        y,
                    );
                }
                y += btn_h + scale_px(12, dpi);
                add_btn(
                    SettingsCmd::ToggleSleepTabs,
                    &format!(
                        "Suspend Idle Tabs ({}s)",
                        self.settings.suspend_after_seconds
                    ),
                    self.settings.suspend_background_tabs,
                    cx,
                    cw.min(340),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ToggleAutoDiscard,
                    "Opt-In: Auto-Discard Long-Idle Suspended Tabs",
                    self.settings.auto_discard_suspended_tabs,
                    cx,
                    cw.min(340),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::OpenTaskManager,
                    "Open Browser Task Manager (Shift+Esc)",
                    false,
                    cx,
                    cw.min(340),
                    y,
                );
            }
            SettingsCategory::Search => {
                for eng in SearchEngine::ALL {
                    add_btn(
                        SettingsCmd::SetSearchEngine(eng),
                        eng.label(),
                        self.settings.search_engine == eng,
                        cx,
                        cw.min(320),
                        y,
                    );
                    y += btn_h + gap;
                }
                add_btn(
                    SettingsCmd::ToggleOnlineSuggestions,
                    &format!(
                        "Online Search Suggestions: {}",
                        if self.settings.online_search_suggestions {
                            "On"
                        } else {
                            "Off"
                        }
                    ),
                    self.settings.online_search_suggestions,
                    cx,
                    cw.min(320),
                    y,
                );
            }
            SettingsCategory::PrivacySecurity => {
                let third = (cw - gap * 2) / 3;
                for (i, m) in crate::core::shield::ShieldMode::ALL.iter().enumerate() {
                    add_btn(
                        SettingsCmd::SetShieldMode(*m),
                        &format!("Shield: {}", m.label()),
                        self.settings.shield.mode == *m,
                        cx + i as i32 * (third + gap),
                        third,
                        y,
                    );
                }
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::UpdateFilterLists,
                    "Update Filter Lists (HTTPS)",
                    false,
                    cx,
                    cw.min(260),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::RevokeAllPermissions,
                    "Revoke All Site Permissions",
                    false,
                    cx,
                    cw.min(260),
                    y,
                );
                y += btn_h + gap;
                let half = (cw - gap) / 2;
                add_btn(
                    SettingsCmd::TogglePasswordAutosave,
                    &format!(
                        "Password Autosave: {}",
                        if self.settings.password_autosave_enabled {
                            "On"
                        } else {
                            "Off"
                        }
                    ),
                    self.settings.password_autosave_enabled,
                    cx,
                    half.min(240),
                    y,
                );
                add_btn(
                    SettingsCmd::ToggleGeneralAutofill,
                    &format!(
                        "General Autofill: {}",
                        if self.settings.general_autofill_enabled {
                            "On"
                        } else {
                            "Off"
                        }
                    ),
                    self.settings.general_autofill_enabled,
                    cx + half.min(240) + gap,
                    half.min(240),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::ClearBrowsingData(
                        crate::core::browsing_data::ClearTimeRange::LastHour,
                    ),
                    "Clear Data (Last Hour)",
                    false,
                    cx,
                    half.min(240),
                    y,
                );
                add_btn(
                    SettingsCmd::ClearBrowsingData(
                        crate::core::browsing_data::ClearTimeRange::AllTime,
                    ),
                    "Clear Data (All Time)",
                    false,
                    cx + half.min(240) + gap,
                    half.min(240),
                    y,
                );
                y += btn_h + gap;
                add_btn(
                    SettingsCmd::AddUserScript,
                    "Add Userscript...",
                    false,
                    cx,
                    cw.min(220),
                    y,
                );
                for (i, script) in self.settings.userscripts.iter().take(5).enumerate() {
                    y += btn_h + gap;
                    let toggle_w = (cw - 110 - gap).max(160);
                    add_btn(
                        SettingsCmd::ToggleUserScript(i),
                        &format!(
                            "{} ({})",
                            script.name,
                            if script.enabled { "On" } else { "Off" }
                        ),
                        script.enabled,
                        cx,
                        toggle_w,
                        y,
                    );
                    add_btn(
                        SettingsCmd::DeleteUserScript(i),
                        "Delete",
                        false,
                        cx + toggle_w + gap,
                        100,
                        y,
                    );
                }
                let updated_lbl = if let Some(ts) = self.settings.shield.last_updated_epoch_s {
                    format!("Filter Lists Last Updated (epoch): {}", ts)
                } else {
                    "Filter Lists: Built-in default ruleset active".to_string()
                };
                self.info_lines.push(updated_lbl);
                self.info_lines.push(format!(
                    "Saved Site Permission Rules: {} | Site Shield Exclusions: {}",
                    self.settings.site_permissions.len(),
                    self.settings.shield.disabled_sites.len()
                ));
                self.info_lines
                    .push("TLS Certificate Validation: Enabled (WebView2 Evergreen)".into());
                self.info_lines
                    .push("Chromium Site Isolation & Sandbox: Enforced".into());
                self.info_lines
                    .push("Host Objects / WebMessage Bridge: Disabled for untrusted pages".into());
                self.info_lines
                    .push("Unsafe URI Schemes (javascript:/file:/data:): Blocked".into());
                self.info_lines
                    .push("Profile Isolation: Dedicated UserDataFolder + SQLite WAL".into());
            }
            SettingsCategory::Profiles => {
                add_btn(
                    SettingsCmd::OpenImportWizard,
                    "Import Browser Data",
                    true,
                    cx,
                    cw.min(240),
                    y,
                );
                add_btn(
                    SettingsCmd::OpenProfilesPage,
                    "Manage Profiles...",
                    false,
                    cx + cw.min(240) + gap,
                    cw.min(200),
                    y,
                );
                self.info_lines.push(
                    "Import bookmarks, history, shortcuts, and separate profiles from Chrome, Edge, Brave, or Chromium."
                        .into(),
                );
            }
            SettingsCategory::Downloads => {
                self.info_lines.push("Download Filename Sanitization: Active (traversal & Windows reserved names stripped)".into());
                self.info_lines
                    .push("Automatic Multiple Downloads: Denied by default".into());
            }
            SettingsCategory::Shortcuts => {
                add_btn(
                    SettingsCmd::ResetShortcuts,
                    "Restore Default Shortcuts",
                    false,
                    cx,
                    cw.min(260),
                    y,
                );
                for cmd in BrowserCommand::ALL {
                    let bind = self
                        .settings
                        .shortcuts
                        .get(cmd)
                        .map(|b| b.format_label())
                        .unwrap_or_else(|| "Unbound".to_string());
                    self.info_lines
                        .push(format!("{:<26} {}", cmd.label(), bind));
                }
            }
            SettingsCategory::About => {
                add_btn(
                    SettingsCmd::CheckForUpdates,
                    "Check for Updates",
                    false,
                    cx,
                    cw.min(220),
                    y,
                );
                self.info_lines
                    .push(format!("Veloce Browser v{}", env!("CARGO_PKG_VERSION")));
                self.info_lines
                    .push("Engine: Microsoft Edge WebView2 Evergreen + Rust Win32".into());
                self.info_lines
                    .push("Storage: SQLite (WAL mode, nonblocking background worker)".into());
                self.info_lines.push("Schema Version: v2".into());
            }
        }
    }
}

#[allow(dead_code)]
unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsWinState;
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
        WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut core::ffi::c_void);
            if ctrl == st.search_hwnd && code == EN_CHANGE {
                let len = GetWindowTextLengthW(st.search_hwnd);
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = GetWindowTextW(st.search_hwnd, &mut buf);
                st.search_query = String::from_utf16_lossy(&buf[..copied as usize]);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                st.rebuild_layout((rc.right - rc.left).max(400), (rc.bottom - rc.top).max(300));
                let _ = InvalidateRect(hwnd, None, false);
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
            for (cat, r) in &st.cat_rects {
                if pt_in_rect(*r, x, y) {
                    st.active_cat = *cat;
                    let mut rc = RECT::default();
                    let _ = GetClientRect(hwnd, &mut rc);
                    st.rebuild_layout((rc.right - rc.left).max(400), (rc.bottom - rc.top).max(300));
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            for (cmd, _, _, r) in &st.action_rects {
                if pt_in_rect(*r, x, y) {
                    let boxed = Box::into_raw(Box::new(*cmd));
                    let _ = PostMessageW(
                        st.browser_hwnd,
                        WM_APP_SETTINGS_CMD,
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
            paint_settings_win_d2d(hwnd, w, h, st);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = PostMessageW(
                st.browser_hwnd,
                WM_APP_SETTINGS_CLOSED,
                WPARAM(0),
                LPARAM(0),
            );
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
unsafe fn paint_settings_win_d2d(hwnd: HWND, w: i32, h: i32, st: &mut SettingsWinState) {
    let p = st.palette;
    let dpi = st.dpi;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let Some(ref mut d2d) = st.d2d else {
        return;
    };
    if !d2d.begin_draw(hwnd, w as u32, h as u32) {
        return;
    }

    let nav_w = scale_px(210, dpi);
    d2d.fill_rect(
        RECT {
            left: 0,
            top: 0,
            right: nav_w,
            bottom: h,
        },
        p.tab_strip_bg,
        1.0,
    );
    d2d.fill_rect(
        RECT {
            left: nav_w,
            top: 0,
            right: w,
            bottom: h,
        },
        p.toolbar_bg,
        1.0,
    );
    d2d.draw_line(
        nav_w as f32,
        0.0,
        nav_w as f32,
        h as f32,
        p.separator,
        1.0,
        1.0,
    );

    let pad = scale_px(14, dpi);
    d2d.fill_rounded_rect(
        RECT {
            left: pad,
            top: pad,
            right: nav_w - pad,
            bottom: pad + scale_px(30, dpi),
        },
        7.0 * dpi_s,
        p.omnibox_bg,
        1.0,
    );
    d2d.stroke_rounded_rect(
        RECT {
            left: pad,
            top: pad,
            right: nav_w - pad,
            bottom: pad + scale_px(30, dpi),
        },
        7.0 * dpi_s,
        p.omnibox_border,
        1.0,
        1.0,
    );

    for (cat, r) in &st.cat_rects {
        let sel = st.active_cat == *cat && st.search_query.trim().is_empty();
        if sel {
            d2d.fill_rounded_rect(*r, 7.0 * dpi_s, p.accent, 1.0);
        }
        let fg = if sel { 0x00FFFFFF } else { p.text_primary };
        d2d.draw_text_scaled(
            cat.label(),
            RECT {
                left: r.left + scale_px(12, dpi),
                ..*r
            },
            fg,
            1.0,
            if sel {
                TextStyle::BodySemiBold
            } else {
                TextStyle::Body
            },
            TextAlign::Left,
            dpi_s,
        );
    }

    let heading = if st.search_query.trim().is_empty() {
        st.active_cat.label().to_string()
    } else {
        format!("Search results for \"{}\"", st.search_query.trim())
    };
    d2d.draw_text_scaled(
        &heading,
        RECT {
            left: nav_w + scale_px(24, dpi),
            top: pad,
            right: w - pad,
            bottom: pad + scale_px(28, dpi),
        },
        p.text_primary,
        1.0,
        TextStyle::Title,
        TextAlign::Left,
        dpi_s,
    );

    for (_, label, selected, r) in &st.action_rects {
        let (bg, border, fg) = if *selected {
            (p.accent, p.accent, 0x00FFFFFF)
        } else {
            (p.omnibox_bg, p.omnibox_border, p.text_primary)
        };
        d2d.fill_rounded_rect(*r, 7.0 * dpi_s, bg, 1.0);
        d2d.stroke_rounded_rect(*r, 7.0 * dpi_s, border, 1.0, 1.0);
        d2d.draw_text_scaled(
            label,
            *r,
            fg,
            1.0,
            if *selected {
                TextStyle::BodySemiBold
            } else {
                TextStyle::Body
            },
            TextAlign::Center,
            dpi_s,
        );
    }

    let mut iy = if let Some((_, _, _, last)) = st.action_rects.last() {
        last.bottom + scale_px(14, dpi)
    } else {
        pad + scale_px(42, dpi)
    };
    for line in &st.info_lines {
        if iy + scale_px(20, dpi) > h - pad {
            break;
        }
        d2d.draw_text_scaled(
            line,
            RECT {
                left: nav_w + scale_px(24, dpi),
                top: iy,
                right: w - pad,
                bottom: iy + scale_px(20, dpi),
            },
            p.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        iy += scale_px(22, dpi);
    }

    d2d.end_draw();
}
