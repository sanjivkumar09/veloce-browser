use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::{Arc, RwLock};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, ClientToScreen, CreateFontW, DeleteObject, EndPaint, GetMonitorInfoW,
    InvalidateRect, MonitorFromWindow, ScreenToClient, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_NORMAL, HFONT, MONITORINFO,
    MONITOR_DEFAULTTONEAREST, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT,
    VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu, GetClientRect,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, IsZoomed, KillTimer, LoadCursorW,
    MessageBoxW, PostMessageW, PostQuitMessage, RegisterClassW, SetCursor, SetForegroundWindow,
    SetTimer, SetWindowLongPtrW, SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindow,
    TrackPopupMenu, CW_USEDEFAULT, GWLP_USERDATA, GWL_STYLE, HTBOTTOM, HTBOTTOMLEFT, HTBOTTOMRIGHT,
    HTCAPTION, HTCLIENT, HTLEFT, HTRIGHT, HTTOP, HTTOPLEFT, HTTOPRIGHT, HWND_TOP, IDC_ARROW,
    IDC_SIZEALL, IDYES, MB_ICONINFORMATION, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_YESNO,
    MF_SEPARATOR, MF_STRING, NCCALCSIZE_PARAMS, SIZE_MINIMIZED, SWP_FRAMECHANGED, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SW_MAXIMIZE, SW_MINIMIZE, SW_RESTORE, SW_SHOW, TPM_LEFTALIGN,
    TPM_RETURNCMD, TPM_TOPALIGN, WINDOWPLACEMENT, WM_CANCELMODE, WM_CAPTURECHANGED, WM_CLOSE,
    WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND, WM_KEYDOWN,
    WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_NCCALCSIZE, WM_NCDESTROY,
    WM_NCHITTEST, WM_PAINT, WM_RBUTTONUP, WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER,
    WNDCLASSW, WS_CLIPCHILDREN, WS_OVERLAPPEDWINDOW, WS_POPUP,
};

const WM_MOUSELEAVE: u32 = 0x02A3;

use crate::core::bookmarks::{export_netscape_html, parse_netscape_html};
use crate::core::branding::BRANDING;
use crate::core::commands::{find_safe_duplicate_tab_indices, PaletteAction, PaletteMode};
use crate::core::diagnostics::CrashRecoveryGuard;
use crate::core::downloads::{
    default_downloads_dir, DownloadManager, DownloadRecord, DownloadStatus,
};
use crate::core::favicon_cache::FaviconCache;
use crate::core::history::BookmarkEntry;
use crate::core::importer::{parse_chromium_bookmarks_json, read_chromium_history};
use crate::core::migration::{
    discover_all_browsers, run_migration, MigrationProfilePlan, MigrationRequest,
};
use crate::core::navigation::{
    clean_url_for_copy, internal_page_suggestions, resolve_omnibox_input,
    should_fetch_online_suggestions, NavigationTarget,
};
use crate::core::performance::{CpuSampler, StartupMetrics};
use crate::core::permissions::{
    normalize_origin, PermissionDecision, PermissionKind, PermissionScope, PermissionsManager,
};
use crate::core::profile::{ProfilePaths, ProfileRegistry};
use crate::core::resource_manager::{query_system_memory, ResourceManager, TabResourceAction};
use crate::core::session::SessionSnapshot;
use crate::core::settings::{
    BrowserSettings, DebouncedSettings, SidebarMode, StartupBehavior, TabLayoutMode,
};
use crate::core::shield::{
    extract_host_str, fetch_default_filter_lists, load_cached_filter_rules, ShieldEngine,
    ShieldMode,
};
use crate::core::shortcuts::BrowserCommand;
use crate::core::tab::{
    split_rect_pair, SplitOrientation, SplitViewState, TabId, TabLifecycleState, TabManager,
};
use crate::core::theme::{BackdropStyle, ThemeManager, ThemePalette, ACCENT_PRESETS};
use crate::core::workspace::{TabGroupId, WORKSPACE_ICONS};
use crate::engine::webview2::{BrowserEvent, DownloadOpEntry, WebView2Host, WM_APP_BROWSER_EVENT};
use crate::storage::sqlite::StorageHandle;
use crate::ui::browser_menu::{
    BrowserMenuWindow, TooltipWindow, WM_APP_MENU_CLOSED, WM_APP_MENU_CMD,
};
use crate::ui::chrome::{
    paint_chrome_d2d, pt_in_rect, scale_px, ChromeHit, ChromeLayout, DownloadToolbarVisual,
};
use crate::ui::customization_studio::{
    paint_customization_studio, CustomizationSession, StudioAction,
};
use crate::ui::d2d::D2dRenderer;
use crate::ui::download_popup::{
    DownloadPopupWindow, PopupAction, WM_APP_DOWNLOAD_CMD, WM_APP_DOWNLOAD_SHOW_ALL,
};
use crate::ui::file_dialog::{choose, Picker};
use crate::ui::find_bar::{
    FindBar, FindHit, WM_APP_FIND_CHANGED, WM_APP_FIND_CLOSE, WM_APP_FIND_NEXT, WM_APP_FIND_PREV,
};
use crate::ui::internal_pages::{
    hit_test_internal_page, paint_internal_page_d2d, prompt_text_dialog, InternalHitAction,
    InternalPageKind, InternalPageState, ProfileAction, PROFILE_ICONS,
};
use crate::ui::manager_window::{
    ManagerAction, ManagerSnapshot, ManagerTab, ManagerWindow, WM_APP_MGR_CLOSED, WM_APP_MGR_CMD,
    WM_APP_MGR_REFRESH,
};
use crate::ui::migration_ui::{MigrationAction, OnboardingStep};
use crate::ui::motion::MotionState;
use crate::ui::new_tab::{
    paint_new_tab_d2d, NewTabHit, NewTabLayout, NtpCustomCmd, NtpSearchInput, WallpaperCache,
    WM_APP_NTP_ESCAPE, WM_APP_NTP_FOCUS, WM_APP_NTP_SUBMIT,
};
use crate::ui::omnibox::{
    Omnibox, WM_APP_FORWARD_SHORTCUT, WM_APP_OMNIBOX_ESCAPE, WM_APP_OMNIBOX_SUBMIT,
};
use crate::ui::omnibox_popup::{
    OmniboxPopup, OmniboxSuggestion, SuggestionKind, WM_APP_OMNIBOX_PICK,
};
use crate::ui::palette_window::{PaletteWindow, WM_APP_PALETTE_ACTION};
use crate::ui::profile_popup::{ProfilePopupAction, ProfilePopupWindow, WM_APP_PROFILE_ACTION};
use crate::ui::settings_window::{
    SettingsCategory, SettingsCmd, SettingsWindow, WM_APP_SETTINGS_CLOSED, WM_APP_SETTINGS_CMD,
};
use crate::ui::shield_panel::{
    ShieldCmd, ShieldPanelSnapshot, ShieldPanelWindow, WM_APP_SHIELD_CLOSED, WM_APP_SHIELD_CMD,
};
use crate::ui::task_manager::{
    TaskManagerRow, TaskManagerSnapshot, TaskManagerWindow, TmAction, WM_APP_TM_CLOSED,
    WM_APP_TM_COMMAND, WM_APP_TM_REFRESH,
};
use crate::ui::window_helpers::{
    is_drag_tear_off_point, reader_mode_script, restore_window_bounds_from_session,
};

const TIMER_LIFECYCLE: usize = 1;
const WM_APP_MIGRATION_TICK: u32 = 0x8090;
const WM_APP_OMNIBOX_SUGGESTIONS: u32 = 0x8091;
const TIMER_ANIMATION: usize = 2;
const TIMER_TOOLTIP: usize = 3;
const TIMER_DL_ANIM: usize = 4;
const WM_APP_POST_INIT: u32 = 0x8040;
const WM_APP_FILTER_RULES: u32 = 0x8041;
pub const VELOCE_NEWTAB_URL: &str = "veloce://newtab";

#[derive(Debug, Clone, Default)]
pub struct BenchConfig {
    pub output_path: Option<PathBuf>,
    pub target_tabs: Option<usize>,
    pub switch_tabs: bool,
    pub suspend_wait_ms: Option<u64>,
    pub close_cycles: usize,
    pub exit_after_load: bool,
    pub shield_mode: Option<crate::core::shield::ShieldMode>,
}

pub struct BrowserApp {
    hwnd: HWND,
    last_font_dp: i32,
    profile: ProfilePaths,
    profile_registry: ProfileRegistry,
    storage: StorageHandle,
    settings: DebouncedSettings,
    palette: ThemePalette,
    tabs: TabManager,
    resource_mgr: ResourceManager,
    favicons: FaviconCache,
    wallpaper: WallpaperCache,
    bookmarks_cache: Vec<BookmarkEntry>,
    frequent_cache: Vec<(String, String)>,
    downloads: DownloadManager,
    download_popup: Option<DownloadPopupWindow>,
    dl_anim_timer_active: bool,
    dl_start_anim_at: Option<Instant>,
    dl_complete_anim_at: Option<Instant>,
    dl_indeterminate_phase: f32,
    muted_tabs: std::collections::HashSet<TabId>,
    webview: WebView2Host,
    shield: Arc<ShieldEngine>,
    permissions: Arc<RwLock<PermissionsManager>>,
    omnibox: Omnibox,
    omnibox_popup: Option<OmniboxPopup>,
    palette_win: Option<PaletteWindow>,
    profile_popup: Option<ProfilePopupWindow>,
    split_view: Option<SplitViewState>,
    omnibox_suggest_gen: u64,
    omnibox_online_cache: (String, Vec<String>),
    ntp_search: NtpSearchInput,
    find_bar: FindBar,
    chrome_layout: ChromeLayout,
    new_tab_layout: Option<NewTabLayout>,
    internal_state: InternalPageState,
    internal_search_focused: bool,
    d2d: Option<D2dRenderer>,
    motion: MotionState,
    anim_timer_active: bool,
    is_maximized: bool,
    settings_win: Option<SettingsWindow>,
    shield_win: Option<ShieldPanelWindow>,
    menu_win: Option<BrowserMenuWindow>,
    tooltip_win: Option<TooltipWindow>,
    task_manager: Option<TaskManagerWindow>,
    manager_win: Option<ManagerWindow>,
    manager_tab: ManagerTab,
    manager_query: String,
    manager_status: String,
    cpu_sampler: CpuSampler,
    hover: ChromeHit,
    pressed_hit: Option<ChromeHit>,
    mouse_tracking: bool,
    focused_hit: Option<ChromeHit>,
    selection_generation: u64,
    pending_suspend: HashSet<TabId>,
    bench: BenchConfig,
    completed_nav_tabs: HashSet<TabId>,
    bench_finished: bool,
    tab_scroll_offset: usize,
    dragging_tab: Option<usize>,
    drag_tear_off_active: bool,
    ntp_hover_shortcut: Option<usize>,
    ntp_hover_frequent: Option<usize>,
    ntp_search_focused: bool,
    studio: CustomizationSession,
    studio_hits: Vec<(RECT, StudioAction)>,
    ntp_recent_open: bool,
    ntp_customize_open: bool,
    ntp_scroll: i32,
    ntp_drag_shortcut: Option<usize>,
    ntp_drag_moved: bool,
    ntp_last_removed: Option<(usize, crate::core::settings::NewTabShortcut)>,
    resizing_sidebar: bool,
    fullscreen: bool,
    browser_fullscreen: bool,
    web_fullscreen: bool,
    saved_placement: WINDOWPLACEMENT,
    saved_style: isize,
    dpi: u32,
    font: HFONT,
    startup_metrics: StartupMetrics,
}

impl BrowserApp {
    unsafe fn create_font(dpi: u32, dp: i32) -> HFONT {
        let height = -scale_px(dp, dpi);
        CreateFontW(
            height,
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
        )
    }

    unsafe fn notice(&self, title: &str, message: &str) {
        MessageBoxW(
            self.hwnd,
            &windows::core::HSTRING::from(message),
            &windows::core::HSTRING::from(title),
            MB_OK | MB_ICONINFORMATION,
        );
    }

    unsafe fn apply_dwm_theme(&self) {
        let dark: i32 = if self.palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let backdrop: i32 = match self.settings.current.backdrop_style {
            BackdropStyle::Solid => 1,
            BackdropStyle::Mica => 2,
        };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
        let margins = MARGINS {
            cxLeftWidth: 0,
            cxRightWidth: 0,
            cyTopHeight: 1,
            cyBottomHeight: 0,
        };
        let _ = DwmExtendFrameIntoClientArea(self.hwnd, &margins);
    }

    unsafe fn ensure_anim_timer(&mut self) {
        if !self.anim_timer_active && self.motion.has_active(Instant::now()) {
            let _ = SetTimer(self.hwnd, TIMER_ANIMATION, 16, None);
            self.anim_timer_active = true;
        }
    }

    unsafe fn stop_anim_timer(&mut self) {
        if self.anim_timer_active {
            let _ = KillTimer(self.hwnd, TIMER_ANIMATION);
            self.anim_timer_active = false;
        }
    }

    fn tooltip_text_for_hit(&self, hit: ChromeHit) -> Option<String> {
        let is_loading = self
            .tabs
            .active_tab()
            .map(|t| t.is_loading)
            .unwrap_or(false);
        match hit {
            ChromeHit::Back => Some("Back (Alt+Left)".into()),
            ChromeHit::Forward => Some("Forward (Alt+Right)".into()),
            ChromeHit::ReloadOrStop => Some(
                if is_loading {
                    "Stop loading (Esc)"
                } else {
                    "Reload this page (Ctrl+R)"
                }
                .into(),
            ),
            ChromeHit::Home => Some("Open Home page".into()),
            ChromeHit::SiteInfo => Some("View site information".into()),
            ChromeHit::Shield => Some("Veloce Shield".into()),
            ChromeHit::Bookmark => Some("Bookmark this tab (Ctrl+D)".into()),
            ChromeHit::Downloads => Some(self.downloads.active_tooltip_text()),
            ChromeHit::DevTools => Some("Developer Tools (F12)".into()),
            ChromeHit::TaskManager => Some("Task Manager (Shift+Esc)".into()),
            ChromeHit::Profile => Some(
                if self.profile.is_private {
                    "Private Browsing"
                } else {
                    "Profiles"
                }
                .into(),
            ),
            ChromeHit::Menu => Some("Customize and control Veloce".into()),
            ChromeHit::NewTab => Some("New Tab (Ctrl+T)".into()),
            ChromeHit::TabClose(_) => Some("Close Tab (Ctrl+W)".into()),
            ChromeHit::SidebarToggleMode => Some("Toggle Sidebar (Ctrl+B)".into()),
            ChromeHit::CaptionMinimize => Some("Minimize".into()),
            ChromeHit::CaptionMaximize => Some(
                if self.is_maximized {
                    "Restore Down"
                } else {
                    "Maximize"
                }
                .into(),
            ),
            ChromeHit::CaptionClose => Some("Close".into()),
            _ => None,
        }
    }

    unsafe fn schedule_or_hide_tooltip(&mut self, hit: ChromeHit) {
        let Some(text) = self.tooltip_text_for_hit(hit) else {
            self.hide_tooltip();
            return;
        };
        let already_visible = self
            .tooltip_win
            .as_ref()
            .map(|t| t.is_visible())
            .unwrap_or(false);
        if already_visible {
            let _ = KillTimer(self.hwnd, TIMER_TOOLTIP);
            if let Some(mut r) = self.chrome_layout.rect_for_hit(hit) {
                let mut p1 = POINT {
                    x: r.left,
                    y: r.top,
                };
                let mut p2 = POINT {
                    x: r.right,
                    y: r.bottom,
                };
                let _ = ClientToScreen(self.hwnd, &mut p1);
                let _ = ClientToScreen(self.hwnd, &mut p2);
                r = RECT {
                    left: p1.x,
                    top: p1.y,
                    right: p2.x,
                    bottom: p2.y,
                };
                if let Some(ref mut tip) = self.tooltip_win {
                    tip.show_at(r, &text, self.palette, self.chrome_layout.dpi);
                }
            }
        } else {
            let _ = SetTimer(self.hwnd, TIMER_TOOLTIP, 320, None);
        }
    }

    unsafe fn show_tooltip_now(&mut self) {
        let hit = self.hover;
        let Some(text) = self.tooltip_text_for_hit(hit) else {
            return;
        };
        if let Some(mut r) = self.chrome_layout.rect_for_hit(hit) {
            let mut p1 = POINT {
                x: r.left,
                y: r.top,
            };
            let mut p2 = POINT {
                x: r.right,
                y: r.bottom,
            };
            let _ = ClientToScreen(self.hwnd, &mut p1);
            let _ = ClientToScreen(self.hwnd, &mut p2);
            r = RECT {
                left: p1.x,
                top: p1.y,
                right: p2.x,
                bottom: p2.y,
            };
            if let Some(ref mut tip) = self.tooltip_win {
                tip.show_at(r, &text, self.palette, self.chrome_layout.dpi);
            }
        }
    }

    unsafe fn hide_tooltip(&mut self) {
        let _ = KillTimer(self.hwnd, TIMER_TOOLTIP);
        if let Some(ref mut tip) = self.tooltip_win {
            tip.hide();
        }
    }

    unsafe fn open_palette(&mut self, mode: PaletteMode) {
        if let Some(pw) = self.palette_win.take() {
            pw.close();
        }
        let tabs = self.tabs.tabs().to_vec();
        let workspaces = self.tabs.workspaces().to_vec();
        if let Ok(pw) =
            PaletteWindow::open(self.hwnd, mode, tabs, workspaces, self.palette, self.dpi)
        {
            self.palette_win = Some(pw);
        }
    }

    unsafe fn close_duplicate_tabs(&mut self) {
        let indices = find_safe_duplicate_tab_indices(self.tabs.tabs(), self.tabs.active_index());
        for idx in indices {
            self.close_tab_at(idx);
        }
    }

    unsafe fn handle_palette_action(&mut self, act: PaletteAction) {
        match act {
            PaletteAction::ActivateTab(idx) => self.activate_tab(idx),
            PaletteAction::CloseTab(idx) => self.close_tab_at(idx),
            PaletteAction::SwitchWorkspace(ws_id) => {
                self.tabs
                    .switch_workspace(crate::core::workspace::WorkspaceId(ws_id), now_ms());
                if let Some(idx) = self.tabs.active_index() {
                    self.activate_tab(idx);
                }
                self.relayout();
            }
            PaletteAction::NavigateUrl(u) => self.navigate_active_tab(u),
            PaletteAction::RunCommand(cmd) => match cmd {
                "new_tab" => self.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true),
                "new_window" => self.spawn_browser_process(&["--profile", &self.profile.name]),
                "new_private" => self.spawn_browser_process(&["--private"]),
                "close_duplicates" => self.close_duplicate_tabs(),
                "open_settings" => self.open_or_focus_settings(),
                "open_downloads" => self.open_internal_page("downloads"),
                "open_history" => self.open_internal_page("history"),
                "open_bookmarks" => self.open_internal_page("bookmarks"),
                "open_task_manager" => self.open_or_focus_task_manager(),
                "open_performance" => self.open_internal_page("performance"),
                "open_split" => self.toggle_split_screen(),
                "toggle_reader" => self.toggle_reader_mode(),
                "toggle_sidebar" => {
                    self.settings.current.tab_layout = match self.settings.current.tab_layout {
                        TabLayoutMode::Horizontal => TabLayoutMode::Vertical,
                        TabLayoutMode::Vertical => TabLayoutMode::Horizontal,
                    };
                    self.relayout();
                    self.apply_settings_change();
                }
                "toggle_fullscreen" => self.toggle_fullscreen(),
                "mute_audible" => self.mute_all_audible_tabs(),
                "create_workspace" => self.handle_settings_cmd(SettingsCmd::CreateWorkspace),
                "cycle_theme" => {
                    let all = crate::core::theme::VeloceThemePreset::ALL;
                    let next = match self.settings.current.theme_preset {
                        None => all[0],
                        Some(cur) => {
                            let idx = all.iter().position(|&p| p == cur).unwrap_or(0);
                            all[(idx + 1) % all.len()]
                        }
                    };
                    self.settings.current.theme_preset = Some(next);
                    self.palette = crate::core::theme::ThemePalette::from_preset(next);
                    self.apply_settings_change();
                    let _ = InvalidateRect(self.hwnd, None, false);
                }
                "import_data" => self.start_import_wizard(),
                "battery_saver" => {
                    self.settings.current.performance_profile =
                        crate::core::resource_manager::PerformanceProfile::UltraSaver;
                    self.apply_settings_change();
                }
                _ => {}
            },
        }
    }

    unsafe fn update_omnibox_suggestions(&mut self, trigger_online: bool) {
        let Some(ref popup) = self.omnibox_popup else {
            return;
        };
        let q = self.omnibox.get_text();
        let trimmed = q.trim();
        if trimmed.is_empty() || self.fullscreen {
            popup.hide();
            return;
        }
        let mut items = Vec::new();
        let engine = self.settings.current.search_engine;
        match resolve_omnibox_input(trimmed, engine) {
            NavigationTarget::Url(url) => items.push(OmniboxSuggestion {
                title: format!("Go to {url}"),
                url,
                kind: SuggestionKind::Navigation,
            }),
            NavigationTarget::Search { url, .. } => items.push(OmniboxSuggestion {
                title: format!("Search {} for \"{trimmed}\"", engine.label()),
                url,
                kind: SuggestionKind::Search,
            }),
            NavigationTarget::Blocked { .. } => {}
        }

        let q_low = trimmed.to_ascii_lowercase();
        let active_idx = self.tabs.active_index();
        let mut open_matches = 0usize;
        for (i, t) in self.tabs.tabs().iter().enumerate() {
            if Some(i) == active_idx || open_matches >= 2 {
                continue;
            }
            if t.title.to_ascii_lowercase().contains(&q_low)
                || t.url.to_ascii_lowercase().contains(&q_low)
            {
                let label = if t.title.is_empty() {
                    t.url.as_str()
                } else {
                    t.title.as_str()
                };
                items.push(OmniboxSuggestion {
                    title: format!("Switch to tab: {label}"),
                    url: t.url.clone(),
                    kind: SuggestionKind::OpenTab(i),
                });
                open_matches += 1;
            }
        }

        for b in self.storage.query_bookmarks(trimmed, None, 3, 0) {
            if items.len() >= 8 {
                break;
            }
            items.push(OmniboxSuggestion {
                title: if b.title.is_empty() {
                    b.url.clone()
                } else {
                    b.title
                },
                url: b.url,
                kind: SuggestionKind::Bookmark,
            });
        }
        if !self.profile.is_private {
            for h in self.storage.query_history(trimmed, 4, 0) {
                if items.len() >= 8 {
                    break;
                }
                if !items.iter().any(|x| x.url == h.url) {
                    items.push(OmniboxSuggestion {
                        title: if h.title.is_empty() {
                            h.url.clone()
                        } else {
                            h.title
                        },
                        url: h.url,
                        kind: SuggestionKind::History,
                    });
                }
            }
        }

        for (title, url) in internal_page_suggestions(trimmed) {
            if items.len() >= 8 {
                break;
            }
            items.push(OmniboxSuggestion {
                title: title.to_string(),
                url: url.to_string(),
                kind: SuggestionKind::InternalPage,
            });
        }

        if self.omnibox_online_cache.0.eq_ignore_ascii_case(trimmed) {
            for sug in &self.omnibox_online_cache.1 {
                if items.len() >= 8 {
                    break;
                }
                if let NavigationTarget::Search { url, .. } = resolve_omnibox_input(sug, engine) {
                    if !items.iter().any(|x| x.url == url) {
                        items.push(OmniboxSuggestion {
                            title: sug.clone(),
                            url,
                            kind: SuggestionKind::Search,
                        });
                    }
                }
            }
        } else if trigger_online
            && should_fetch_online_suggestions(
                trimmed,
                self.profile.is_private,
                self.settings.current.online_search_suggestions,
            )
        {
            self.omnibox_suggest_gen = self.omnibox_suggest_gen.wrapping_add(1);
            let gen = self.omnibox_suggest_gen;
            let q_owned = trimmed.to_string();
            let hwnd_raw = self.hwnd.0 as isize;
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(180));
                let encoded: String = q_owned
                    .bytes()
                    .map(|b| match b {
                        b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' => {
                            (b as char).to_string()
                        }
                        b' ' => "+".to_string(),
                        _ => format!("%{b:02X}"),
                    })
                    .collect();
                let url = format!(
                    "https://suggestqueries.google.com/complete/search?client=firefox&q={encoded}"
                );
                let out = std::process::Command::new("curl.exe")
                    .args([
                        "--proto",
                        "=https",
                        "--tlsv1.2",
                        "--connect-timeout",
                        "2",
                        "--max-time",
                        "3",
                        "-sS",
                        &url,
                    ])
                    .output();
                if let Ok(o) = out {
                    if o.status.success() {
                        if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
                            if let Some(arr) = v.get(1).and_then(|a| a.as_array()) {
                                let list: Vec<String> = arr
                                    .iter()
                                    .filter_map(|x| x.as_str().map(str::to_string))
                                    .take(4)
                                    .collect();
                                if !list.is_empty() {
                                    let boxed = Box::into_raw(Box::new((q_owned, list)));
                                    unsafe {
                                        let _ = PostMessageW(
                                            HWND(hwnd_raw as *mut std::ffi::c_void),
                                            WM_APP_OMNIBOX_SUGGESTIONS,
                                            WPARAM(gen as usize),
                                            LPARAM(boxed as isize),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            });
        }

        let mut pt = POINT {
            x: self.chrome_layout.omnibox_outer_rect.left,
            y: self.chrome_layout.omnibox_outer_rect.bottom + scale_px(4, self.dpi),
        };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let w = self.chrome_layout.omnibox_outer_rect.right
            - self.chrome_layout.omnibox_outer_rect.left;
        popup.show_or_update(pt.x, pt.y, w, self.dpi, items, self.palette);
    }

    /// Privileged native new-tab page (`veloce://newtab`) is distinct from `about:blank`.
    fn is_showing_native_new_tab(&self) -> bool {
        self.tabs
            .active_tab()
            .map(|t| t.url == VELOCE_NEWTAB_URL)
            .unwrap_or(true)
    }

    fn active_internal_page(&self) -> Option<InternalPageKind> {
        self.tabs
            .active_tab()
            .and_then(|t| InternalPageKind::from_url(&t.url))
    }

    fn is_showing_native_surface(&self) -> bool {
        self.is_showing_native_new_tab() || self.active_internal_page().is_some()
    }

    fn refresh_internal_data(&mut self) {
        self.internal_state.error_message = None;
        self.internal_state.profiles = self.profile_registry.profiles.clone();
        self.internal_state.active_profile_id = self.profile.name.clone();

        match self.storage.list_bookmark_folders_checked() {
            Ok(f) => self.internal_state.folders = f,
            Err(e) => {
                self.internal_state.error_message =
                    Some(format!("Failed to load bookmark folders: {e}"));
                return;
            }
        }
        match self.storage.query_bookmarks_checked(
            &self.internal_state.library_search,
            self.internal_state.bookmark_folder_filter,
            self.internal_state.bookmark_sort_az,
            200,
            0,
        ) {
            Ok(b) => self.internal_state.bookmarks = b,
            Err(e) => {
                self.internal_state.error_message = Some(format!("Failed to load bookmarks: {e}"));
                return;
            }
        }
        match self
            .storage
            .query_history_checked(&self.internal_state.library_search, 200, 0)
        {
            Ok(h) => self.internal_state.history = h,
            Err(e) => {
                self.internal_state.error_message = Some(format!("Failed to load history: {e}"));
                return;
            }
        }
        let q = self
            .internal_state
            .library_search
            .trim()
            .to_ascii_lowercase();
        if q.is_empty() {
            self.internal_state.downloads = self.downloads.records().to_vec();
        } else {
            self.internal_state.downloads = self
                .downloads
                .records()
                .iter()
                .filter(|d| {
                    d.filename.to_ascii_lowercase().contains(&q)
                        || d.source_url.to_ascii_lowercase().contains(&q)
                })
                .cloned()
                .collect();
        }
        if let Some(key) = self.internal_state.library_selected {
            if !self.internal_state.contains_row(key) {
                self.internal_state.library_selected = None;
            }
        }
    }

    unsafe fn open_internal_page(&mut self, host: &str) {
        let url = BRANDING.internal_url(host);
        if let Some(InternalPageKind::Library(tab)) = InternalPageKind::from_url(&url) {
            self.internal_state.library_tab = tab;
            self.internal_state.library_selected = None;
            self.internal_state.library_scroll = 0;
        }
        self.refresh_internal_data();
        if let Some(idx) = self
            .tabs
            .tabs()
            .iter()
            .position(|t| t.url.eq_ignore_ascii_case(&url))
        {
            self.activate_tab(idx);
            return;
        }
        self.open_new_tab(url, false);
    }

    fn active_ui_settings(&self) -> &crate::core::settings::BrowserSettings {
        if self.studio.active {
            &self.studio.draft
        } else {
            &self.settings.current
        }
    }

    unsafe fn relayout(&mut self) {
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);
        let ui_settings = self.active_ui_settings().clone();

        self.chrome_layout = ChromeLayout::compute(
            w,
            h,
            self.dpi,
            &self.tabs,
            &ui_settings,
            &self.bookmarks_cache,
            self.tab_scroll_offset,
            self.fullscreen,
            self.profile.is_private,
        );
        self.omnibox
            .set_bounds(self.chrome_layout.omnibox_edit_rect, !self.fullscreen);
        self.find_bar
            .relayout(w, self.chrome_layout.top_chrome_height, self.dpi);

        let web_bounds = RECT {
            left: self.chrome_layout.sidebar_width,
            top: self.chrome_layout.top_chrome_height,
            right: w.max(self.chrome_layout.sidebar_width + 1),
            bottom: h.max(self.chrome_layout.top_chrome_height + 1),
        };

        let show_native_ntp = self.is_showing_native_new_tab();
        if show_native_ntp {
            let l = NewTabLayout::compute_with_settings(
                web_bounds,
                self.dpi,
                &ui_settings.new_tab,
                &ui_settings,
                self.tabs.workspaces(),
                &self.frequent_cache,
                self.profile.is_private,
                self.ntp_recent_open,
                self.ntp_customize_open,
                self.ntp_scroll,
            );
            let show_edit = !self.fullscreen
                && !self.ntp_recent_open
                && !self.ntp_customize_open
                && !self.studio.active
                && l.search_edit_rect.right > l.search_edit_rect.left;
            self.ntp_search.set_bounds(l.search_edit_rect, show_edit);
            self.new_tab_layout = Some(l);
        } else {
            self.ntp_recent_open = false;
            self.ntp_customize_open = false;
            self.ntp_scroll = 0;
            self.ntp_search.set_bounds(RECT::default(), false);
            self.new_tab_layout = None;
        }

        let active_id = self.tabs.active_tab().map(|t| t.id);
        let hide_all = self.is_showing_native_surface();
        if !hide_all {
            if let Some(sv) = self.split_view {
                if active_id == Some(sv.primary_id) || active_id == Some(sv.secondary_id) {
                    let (r1, r2) = split_rect_pair(
                        (
                            web_bounds.left,
                            web_bounds.top,
                            web_bounds.right,
                            web_bounds.bottom,
                        ),
                        sv.orientation,
                        sv.ratio,
                        scale_px(4, self.dpi),
                    );
                    let b1 = RECT {
                        left: r1.0,
                        top: r1.1,
                        right: r1.2,
                        bottom: r1.3,
                    };
                    let b2 = RECT {
                        left: r2.0,
                        top: r2.1,
                        right: r2.2,
                        bottom: r2.3,
                    };
                    self.webview.ensure_tab_controller(
                        sv.primary_id,
                        self.tabs
                            .get(sv.primary_id)
                            .map(|t| t.url.clone())
                            .unwrap_or_default(),
                    );
                    self.webview.ensure_tab_controller(
                        sv.secondary_id,
                        self.tabs
                            .get(sv.secondary_id)
                            .map(|t| t.url.clone())
                            .unwrap_or_default(),
                    );
                    self.webview
                        .set_split_tabs((sv.primary_id, b1), (sv.secondary_id, b2));
                    let _ = InvalidateRect(self.hwnd, None, false);
                    return;
                }
            }
        }
        self.webview.set_active_tab(active_id, web_bounds, hide_all);
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn web_bounds(&self) -> RECT {
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        RECT {
            left: self.chrome_layout.sidebar_width,
            top: self.chrome_layout.top_chrome_height,
            right: rc.right.max(self.chrome_layout.sidebar_width + 1),
            bottom: rc.bottom.max(self.chrome_layout.top_chrome_height + 1),
        }
    }

    unsafe fn sync_omnibox_and_title(&self) {
        if let Some(tab) = self.tabs.active_tab() {
            let is_ntp = tab.url == VELOCE_NEWTAB_URL;
            if is_ntp || !self.omnibox.is_focused() {
                let display_url = if is_ntp { "" } else { &tab.url };
                self.omnibox.set_text(display_url);
            }
            let win_title = BRANDING.window_title(&tab.title, self.profile.is_private);
            let wide: Vec<u16> = win_title.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(wide.as_ptr()));
        }
    }

    unsafe fn invalidate_chrome_only(&self) {
        if self.chrome_layout.top_chrome_height > 0 {
            let r = RECT {
                left: 0,
                top: 0,
                right: self.chrome_layout.width.max(1),
                bottom: self.chrome_layout.top_chrome_height,
            };
            let _ = InvalidateRect(self.hwnd, Some(&r), false);
        }
        if self.chrome_layout.sidebar_width > 0 {
            let r = RECT {
                left: 0,
                top: self.chrome_layout.top_chrome_height,
                right: self.chrome_layout.sidebar_width,
                bottom: self.chrome_layout.height.max(1),
            };
            let _ = InvalidateRect(self.hwnd, Some(&r), false);
        }
    }

    unsafe fn activate_tab(&mut self, index: usize) {
        self.selection_generation = self.selection_generation.wrapping_add(1);
        let now = now_ms();
        let Some(tab_id) = self.tabs.switch_to(index, now) else {
            return;
        };
        let was_pending_suspend = self.pending_suspend.remove(&tab_id);
        let mut should_focus_web = false;
        if let Some(tab) = self.tabs.get_mut(tab_id) {
            if tab.state == TabLifecycleState::Restoring
                || tab.state == TabLifecycleState::Suspended
                || was_pending_suspend
            {
                if self.webview.has_controller(tab_id) {
                    self.webview.resume(tab_id);
                }
                tab.state = TabLifecycleState::Active;
            }
            let url = tab.url.clone();
            let is_internal = InternalPageKind::from_url(&url).is_some();
            if url != VELOCE_NEWTAB_URL && !is_internal {
                if self.webview.has_controller(tab_id) {
                    should_focus_web = true;
                } else if self.webview.has_environment() {
                    tab.state = TabLifecycleState::Loading;
                    self.webview.ensure_tab_controller(tab_id, url);
                }
            }
        }
        if let Some(InternalPageKind::Library(tab)) = self.active_internal_page() {
            self.internal_state.library_tab = tab;
        }
        if self.active_internal_page().is_some() {
            self.refresh_internal_data();
        }
        let now_inst = Instant::now();
        if let Some((_, tr, _)) = self
            .chrome_layout
            .tab_entries
            .iter()
            .find(|&&(idx, _, _)| idx == index)
        {
            self.motion.trigger_active_tab_rect(
                tr.left as f32,
                (tr.right - tr.left) as f32,
                self.settings.current.motion_intensity,
                now_inst,
            );
            self.ensure_anim_timer();
        }
        if let Some(t) = self.tabs.active_tab() {
            if t.url == VELOCE_NEWTAB_URL {
                self.motion
                    .trigger_ntp_entrance(self.settings.current.motion_intensity, now_inst);
                self.ensure_anim_timer();
            }
        }
        if self.web_fullscreen {
            self.web_fullscreen = false;
            self.sync_fullscreen_state();
        }
        self.relayout();
        if should_focus_web && !self.find_bar.visible {
            self.webview.focus_webview(tab_id);
        } else if !should_focus_web && !self.omnibox.is_focused() && !self.find_bar.visible {
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(self.hwnd);
        }
        self.sync_omnibox_and_title();
    }

    unsafe fn open_new_tab(&mut self, url: String, focus_omnibox: bool) {
        let now = now_ms();
        let tab_id = self.tabs.open_tab(url.clone(), true, now);
        self.motion.trigger_tab_open(
            tab_id,
            self.settings.current.motion_intensity,
            Instant::now(),
        );
        if url == VELOCE_NEWTAB_URL {
            self.motion
                .trigger_ntp_entrance(self.settings.current.motion_intensity, Instant::now());
            if let Some(t) = self.tabs.get_mut(tab_id) {
                t.title = if self.profile.is_private {
                    "Private Tab".to_string()
                } else {
                    "New Tab".to_string()
                };
            }
        } else if let Some(kind) = InternalPageKind::from_url(&url) {
            if let Some(t) = self.tabs.get_mut(tab_id) {
                t.title = kind.title().to_string();
                t.state = TabLifecycleState::Active;
            }
            if let InternalPageKind::Library(ltab) = kind {
                self.internal_state.library_tab = ltab;
            }
            self.refresh_internal_data();
        } else if self.webview.has_environment() {
            self.webview.ensure_tab_controller(tab_id, url.clone());
        }
        self.ensure_anim_timer();
        if url == VELOCE_NEWTAB_URL {
            self.omnibox.set_text("");
            self.ntp_search.clear();
        }
        self.relayout();
        self.sync_omnibox_and_title();
        if focus_omnibox && !self.fullscreen {
            self.omnibox.focus_and_select_all();
        }
    }

    unsafe fn navigate_active_tab(&mut self, target_url: String) {
        let is_internal = InternalPageKind::from_url(&target_url);
        if let Some(tab) = self.tabs.active_tab_mut() {
            let id = tab.id;
            tab.url = target_url.clone();
            tab.is_loading = target_url != VELOCE_NEWTAB_URL && is_internal.is_none();
            tab.is_crashed = false;
            if let Some(kind) = is_internal {
                tab.title = kind.title().to_string();
                tab.state = TabLifecycleState::Active;
            } else if target_url != VELOCE_NEWTAB_URL {
                if self.webview.has_controller(id) {
                    self.webview.navigate(id, &target_url);
                } else if self.webview.has_environment() {
                    self.webview.ensure_tab_controller(id, target_url);
                }
            }
        }
        if let Some(InternalPageKind::Library(ltab)) = is_internal {
            self.internal_state.library_tab = ltab;
        }
        if is_internal.is_some() {
            self.refresh_internal_data();
        }
        self.relayout();
        self.sync_omnibox_and_title();
    }

    unsafe fn close_tab_at(&mut self, index: usize) {
        let now = now_ms();
        let Some(closed) = self.tabs.close_tab(index, now) else {
            return;
        };
        self.webview.close_tab(closed.id);
        self.resource_mgr.remove_tab(closed.id);
        self.favicons.remove_tab(closed.id);
        self.muted_tabs.remove(&closed.id);
        if self.tabs.tabs().is_empty() {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                self.hwnd,
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
            return;
        }
        if let Some(active_idx) = self.tabs.active_index() {
            self.activate_tab(active_idx);
        }
    }

    unsafe fn reopen_closed_tab(&mut self) {
        if self.profile.is_private {
            return;
        }
        let now = now_ms();
        let Some(tab_id) = self.tabs.reopen_closed_tab(now) else {
            return;
        };
        if let Some(tab) = self.tabs.get(tab_id) {
            let url = tab.url.clone();
            if url != VELOCE_NEWTAB_URL && self.webview.has_environment() {
                self.webview.ensure_tab_controller(tab_id, url);
            }
        }
        self.relayout();
        self.sync_omnibox_and_title();
    }

    unsafe fn discard_tab_by_id(&mut self, tab_id: TabId, confirm_with_user: bool) {
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        if self
            .resource_mgr
            .protection_reason(tab, &self.settings.current.site_exclusions)
            .is_some()
        {
            return;
        }
        if confirm_with_user {
            let res = MessageBoxW(
                self.hwnd,
                w!("Discard this tab? Its WebView2 renderer will be unloaded and unsaved page state or scroll position will be lost."),
                w!("Confirm Tab Discard"),
                MB_YESNO | MB_ICONWARNING,
            );
            if res != IDYES {
                return;
            }
        }
        self.webview.close_tab(tab_id);
        if let Some(t) = self.tabs.get_mut(tab_id) {
            t.state = TabLifecycleState::Discarded;
            t.is_loading = false;
        }
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn suspend_tab_by_id(&mut self, tab_id: TabId) {
        let Some(tab) = self.tabs.get(tab_id) else {
            return;
        };
        if self
            .resource_mgr
            .protection_reason(tab, &self.settings.current.site_exclusions)
            .is_some()
        {
            return;
        }
        if self.webview.try_suspend(tab_id) {
            self.pending_suspend.insert(tab_id);
            if let Some(t) = self.tabs.get_mut(tab_id) {
                t.state = TabLifecycleState::Suspended;
            }
            self.invalidate_chrome_only();
        }
    }

    unsafe fn submit_omnibox(&mut self) {
        let raw = self.omnibox.get_text();
        if raw.trim().eq_ignore_ascii_case(VELOCE_NEWTAB_URL)
            || InternalPageKind::from_url(&raw).is_some()
        {
            self.navigate_active_tab(raw.trim().to_ascii_lowercase());
            return;
        }
        let engine = self.settings.current.search_engine;
        let target_url = match resolve_omnibox_input(&raw, engine) {
            NavigationTarget::Url(u) => u,
            NavigationTarget::Search { url, .. } => url,
            NavigationTarget::Blocked { reason } => {
                if let Some(tab) = self.tabs.active_tab_mut() {
                    tab.title = reason;
                }
                let _ = InvalidateRect(self.hwnd, None, false);
                return;
            }
        };
        self.navigate_active_tab(target_url);
    }

    unsafe fn mark_taskbar_fullscreen(hwnd: HWND, fs: bool) {
        use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};
        use windows::Win32::UI::Shell::{ITaskbarList2, TaskbarList};
        if let Ok(tb) =
            CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER)
        {
            let _ = tb.HrInit();
            let _ = tb.MarkFullscreenWindow(hwnd, fs);
        }
    }

    unsafe fn enter_native_fullscreen(&mut self) {
        if self.fullscreen {
            return;
        }
        let _ = GetWindowPlacement(self.hwnd, &mut self.saved_placement);
        self.saved_style = GetWindowLongPtrW(self.hwnd, GWL_STYLE);
        let mut mi = windows::Win32::Graphics::Gdi::MONITORINFO {
            cbSize: std::mem::size_of::<windows::Win32::Graphics::Gdi::MONITORINFO>() as u32,
            ..Default::default()
        };
        let monitor = windows::Win32::Graphics::Gdi::MonitorFromWindow(
            self.hwnd,
            windows::Win32::Graphics::Gdi::MONITOR_DEFAULTTONEAREST,
        );
        let _ = windows::Win32::Graphics::Gdi::GetMonitorInfoW(monitor, &mut mi);
        self.fullscreen = true;
        SetWindowLongPtrW(
            self.hwnd,
            GWL_STYLE,
            (self.saved_style & !((WS_OVERLAPPEDWINDOW.0 as isize) | 0x0100_0000))
                | (WS_POPUP.0 as isize),
        );
        let r = mi.rcMonitor;
        let _ = SetWindowPos(
            self.hwnd,
            HWND_TOP,
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top,
            SWP_FRAMECHANGED | windows::Win32::UI::WindowsAndMessaging::SWP_NOOWNERZORDER,
        );
        Self::mark_taskbar_fullscreen(self.hwnd, true);
    }

    unsafe fn exit_native_fullscreen(&mut self) {
        if !self.fullscreen {
            return;
        }
        self.fullscreen = false;
        Self::mark_taskbar_fullscreen(self.hwnd, false);
        SetWindowLongPtrW(self.hwnd, GWL_STYLE, self.saved_style);
        let _ = SetWindowPlacement(self.hwnd, &self.saved_placement);
        let _ = SetWindowPos(
            self.hwnd,
            HWND_TOP,
            0,
            0,
            0,
            0,
            windows::Win32::UI::WindowsAndMessaging::SWP_NOMOVE
                | windows::Win32::UI::WindowsAndMessaging::SWP_NOSIZE
                | SWP_NOZORDER
                | SWP_FRAMECHANGED,
        );
    }

    unsafe fn sync_fullscreen_state(&mut self) {
        let want = self.browser_fullscreen || self.web_fullscreen;
        if want && !self.fullscreen {
            self.enter_native_fullscreen();
        } else if !want && self.fullscreen {
            self.exit_native_fullscreen();
        }
        self.relayout();
    }

    unsafe fn toggle_fullscreen(&mut self) {
        if self.browser_fullscreen {
            self.browser_fullscreen = false;
            if self.web_fullscreen {
                self.web_fullscreen = false;
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.exit_fullscreen(t.id);
                }
            }
        } else {
            self.browser_fullscreen = true;
        }
        self.sync_fullscreen_state();
    }

    fn spawn_browser_process(&self, extra_args: &[&str]) {
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(extra_args).spawn();
        }
    }

    unsafe fn add_ntp_shortcut(&mut self) {
        if let Some((title, url)) = crate::ui::internal_pages::prompt_shortcut_dialog(
            self.hwnd,
            "Add Shortcut",
            "",
            "",
            self.palette,
            self.font,
        ) {
            let next_id = self
                .settings
                .current
                .new_tab
                .shortcuts
                .iter()
                .map(|s| s.id)
                .max()
                .unwrap_or(0)
                + 1;
            self.settings
                .current
                .new_tab
                .shortcuts
                .push(crate::core::settings::NewTabShortcut {
                    id: next_id,
                    title,
                    url,
                });
            if !self.profile.is_private {
                self.apply_settings_change();
            } else {
                self.relayout();
            }
        }
    }

    unsafe fn edit_ntp_shortcut(&mut self, idx: usize) {
        let Some(existing) = self.settings.current.new_tab.shortcuts.get(idx).cloned() else {
            return;
        };
        if let Some((title, url)) = crate::ui::internal_pages::prompt_shortcut_dialog(
            self.hwnd,
            "Edit Shortcut",
            &existing.title,
            &existing.url,
            self.palette,
            self.font,
        ) {
            if let Some(sc) = self.settings.current.new_tab.shortcuts.get_mut(idx) {
                sc.title = title;
                sc.url = url;
            }
            if !self.profile.is_private {
                self.apply_settings_change();
            } else {
                self.relayout();
            }
        }
    }

    unsafe fn remove_ntp_shortcut(&mut self, idx: usize) {
        if idx < self.settings.current.new_tab.shortcuts.len() {
            let removed = self.settings.current.new_tab.shortcuts.remove(idx);
            self.ntp_last_removed = Some((idx, removed));
            self.ntp_hover_shortcut = None;
            if !self.profile.is_private {
                self.apply_settings_change();
            } else {
                self.relayout();
            }
        }
    }

    unsafe fn undo_remove_ntp_shortcut(&mut self) {
        if let Some((idx, sc)) = self.ntp_last_removed.take() {
            let pos = idx.min(self.settings.current.new_tab.shortcuts.len());
            self.settings.current.new_tab.shortcuts.insert(pos, sc);
            if !self.profile.is_private {
                self.apply_settings_change();
            } else {
                self.relayout();
            }
        }
    }

    unsafe fn hide_frequent_site(&mut self, url: &str) {
        if !self
            .settings
            .current
            .new_tab
            .hidden_frequent
            .iter()
            .any(|u| u == url)
        {
            self.settings
                .current
                .new_tab
                .hidden_frequent
                .push(url.to_string());
        }
        self.frequent_cache.retain(|(u, _)| u != url);
        self.ntp_hover_frequent = None;
        if !self.profile.is_private {
            self.apply_settings_change();
        } else {
            self.relayout();
        }
    }

    unsafe fn show_ntp_shortcut_menu(&mut self, idx: usize, x: i32, y: i32) {
        let Some(sc) = self.settings.current.new_tab.shortcuts.get(idx).cloned() else {
            return;
        };
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 401, w!("Edit shortcut..."));
        let _ = AppendMenuW(hmenu, MF_STRING, 402, w!("Remove shortcut"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 403, w!("Open in new tab"));
        let _ = AppendMenuW(hmenu, MF_STRING, 404, w!("Open in new window"));
        let _ = AppendMenuW(hmenu, MF_STRING, 405, w!("Open in private window"));
        let mut pt = POINT { x, y };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_RETURNCMD | windows::Win32::UI::WindowsAndMessaging::TPM_RIGHTBUTTON,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);
        match cmd.0 as u32 {
            401 => self.edit_ntp_shortcut(idx),
            402 => self.remove_ntp_shortcut(idx),
            403 => self.open_new_tab(sc.url, true),
            404 => self.spawn_browser_process(&[&sc.url]),
            405 => self.spawn_browser_process(&["--private", &sc.url]),
            _ => {}
        }
    }

    fn build_task_manager_snapshot(&mut self) -> TaskManagerSnapshot {
        let wv_pids = self.webview.webview2_process_pids();
        let metrics = self.cpu_sampler.sample(&wv_pids);
        let sys_mem = query_system_memory();
        let now = now_ms();

        let rows = self
            .tabs
            .tabs()
            .iter()
            .map(|t| {
                let reason = self
                    .resource_mgr
                    .protection_reason(t, &self.settings.current.site_exclusions);
                let idle_s = now.saturating_sub(t.last_active_ms) / 1000;
                let last_active_str = if t.state == TabLifecycleState::Active {
                    "now".to_string()
                } else if idle_s < 60 {
                    format!("{idle_s}s")
                } else {
                    format!("{}m", idle_s / 60)
                };
                TaskManagerRow {
                    id: t.id,
                    title: t.title.clone(),
                    domain: t.domain(),
                    state: t.state_label().to_string(),
                    last_active_str,
                    protection_str: reason
                        .map(|r| r.label().to_string())
                        .unwrap_or_else(|| "Eligible".to_string()),
                }
            })
            .collect();

        TaskManagerSnapshot {
            metrics,
            sys_mem,
            rows,
        }
    }

    fn build_manager_snapshot(&self) -> ManagerSnapshot {
        ManagerSnapshot {
            is_private: self.profile.is_private,
            active_profile: self.profile.name.clone(),
            bookmarks: self
                .storage
                .query_bookmarks(&self.manager_query, None, 100, 0),
            history: self.storage.query_history(&self.manager_query, 100, 0),
            downloads: self.downloads.records().to_vec(),
            profiles: self.profile_registry.profiles.clone(),
            status_message: self.manager_status.clone(),
        }
    }

    unsafe fn open_or_switch_manager(&mut self, tab: ManagerTab) {
        self.manager_tab = tab;
        match tab {
            ManagerTab::Bookmarks => self.open_internal_page("bookmarks"),
            ManagerTab::History => self.open_internal_page("history"),
            ManagerTab::Downloads => self.open_internal_page("downloads"),
            ManagerTab::ProfilesAndImport => self.open_internal_page("profiles"),
        }
    }

    unsafe fn refresh_manager_if_open(&self) {
        if let Some(ref mw) = self.manager_win {
            let snap = self.build_manager_snapshot();
            mw.set_tab_and_snapshot(None, snap, self.palette);
        }
    }

    unsafe fn open_or_focus_task_manager(&mut self) {
        if let Some(ref tm) = self.task_manager {
            let _ = SetForegroundWindow(tm.hwnd());
            return;
        }
        let snap = self.build_task_manager_snapshot();
        if let Ok(tm) = TaskManagerWindow::open(self.hwnd, snap, self.palette, self.font) {
            self.task_manager = Some(tm);
        }
    }

    unsafe fn open_or_focus_settings(&mut self) {
        self.open_internal_page("settings");
    }

    unsafe fn show_profile_menu(&mut self) {
        if self.profile.is_private {
            return;
        }
        if let Some(pp) = self.profile_popup.take() {
            pp.close();
        }
        let mut pt = POINT {
            x: self.chrome_layout.profile_rect.right,
            y: self.chrome_layout.profile_rect.bottom + scale_px(4, self.dpi),
        };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        if let Ok(pp) = ProfilePopupWindow::open(
            self.hwnd,
            pt.x,
            pt.y,
            self.profile_registry.profiles.clone(),
            self.profile.name.clone(),
            self.palette,
            self.dpi,
        ) {
            self.profile_popup = Some(pp);
        }
    }

    unsafe fn handle_profile_popup_action(&mut self, act: ProfilePopupAction) {
        match act {
            ProfilePopupAction::SwitchProfile(id) => {
                if id != self.profile.name {
                    self.spawn_browser_process(&["--profile", &id]);
                }
            }
            ProfilePopupAction::EditCurrentProfile => self.open_internal_page("profiles"),
            ProfilePopupAction::ImportBrowserData => self.start_import_wizard(),
            ProfilePopupAction::OpenPrivateWindow => self.spawn_browser_process(&["--private"]),
            ProfilePopupAction::OpenGuestWindow => self.spawn_browser_process(&["--guest"]),
            ProfilePopupAction::CreateProfile => {
                let profiles_len = self.profile_registry.profiles.len();
                if let Some(name) = prompt_text_dialog(
                    self.hwnd,
                    "Add Profile",
                    "Profile name:",
                    &format!("Profile {}", profiles_len + 1),
                    self.palette,
                    self.font,
                ) {
                    let trimmed = name.trim();
                    if !trimmed.is_empty() {
                        let info = self.profile_registry.create(
                            trimmed.to_string(),
                            PROFILE_ICONS[profiles_len % PROFILE_ICONS.len()].to_string(),
                            ACCENT_PRESETS[profiles_len % ACCENT_PRESETS.len()].rgb,
                        );
                        self.profile_registry.save(&self.profile.profiles_root);
                        self.spawn_browser_process(&["--profile", &info.id]);
                    }
                }
            }
            ProfilePopupAction::ManageAllProfiles => self.open_internal_page("profiles"),
        }
    }

    unsafe fn export_session_json(&mut self) {
        let default_path = default_downloads_dir().join("veloce-session.json");
        if let Ok(Some(path)) = choose(self.hwnd, Picker::SaveSession, &default_path) {
            let snapshot = SessionSnapshot::from_tab_manager(&self.tabs);
            match serde_json::to_string_pretty(&snapshot) {
                Ok(json) => {
                    if let Err(e) = std::fs::write(&path, json) {
                        self.notice("Export Session", &format!("Failed to write file: {e}"));
                    } else {
                        self.notice(
                            "Export Session",
                            &format!(
                                "Exported {} tabs to {}",
                                snapshot.tabs.len(),
                                path.display()
                            ),
                        );
                    }
                }
                Err(e) => self.notice("Export Session", &format!("Serialization failed: {e}")),
            }
        }
    }

    unsafe fn import_session_json(&mut self) {
        let default_dir = default_downloads_dir();
        if let Ok(Some(path)) = choose(self.hwnd, Picker::OpenSession, &default_dir) {
            match std::fs::read_to_string(&path)
                .map_err(|e| e.to_string())
                .and_then(|s| {
                    serde_json::from_str::<SessionSnapshot>(&s).map_err(|e| e.to_string())
                }) {
                Ok(snapshot) if !snapshot.tabs.is_empty() => {
                    let count = snapshot.tabs.len();
                    let now = now_ms();
                    if !snapshot.workspaces.is_empty() {
                        self.tabs.restore_workspaces_and_groups(
                            snapshot.workspaces,
                            snapshot.groups,
                            snapshot.active_workspace_id,
                        );
                    }
                    for (i, st) in snapshot.tabs.into_iter().enumerate() {
                        let id = self.tabs.open_tab(st.url, i == 0, now);
                        if let Some(t) = self.tabs.get_mut(id) {
                            t.pinned = st.pinned;
                            t.workspace_id = st.workspace_id;
                            t.group_id = st.group_id;
                            if !st.title.is_empty() {
                                t.title = st.title;
                            }
                        }
                    }
                    if let Some(idx) = self.tabs.active_index() {
                        self.activate_tab(idx);
                    }
                    self.relayout();
                    self.notice("Import Session", &format!("Imported {count} tabs."));
                }
                Ok(_) => self.notice("Import Session", "Session file contained no tabs."),
                Err(e) => self.notice("Import Session", &format!("Failed to import: {e}")),
            }
        }
    }

    unsafe fn check_for_updates_async(&mut self) {
        let current = env!("CARGO_PKG_VERSION").to_string();
        std::thread::spawn(move || {
            let out = std::process::Command::new("curl.exe")
                .args([
                    "--proto",
                    "=https",
                    "--tlsv1.2",
                    "--connect-timeout",
                    "3",
                    "--max-time",
                    "5",
                    "-sS",
                    "-H",
                    "User-Agent: Veloce-Browser",
                    "https://api.github.com/repos/veloce-browser/veloce/releases/latest",
                ])
                .output();
            let msg = match out {
                Ok(o) if o.status.success() => {
                    if let Ok(v) = serde_json::from_slice::<serde_json::Value>(&o.stdout) {
                        if let Some(tag) = v.get("tag_name").and_then(|t| t.as_str()) {
                            let clean = tag.trim_start_matches('v');
                            if clean == current {
                                format!("You are up to date (Veloce Browser v{current}).")
                            } else {
                                format!("Current version: v{current}\nLatest release: {tag}")
                            }
                        } else {
                            format!("Running Veloce Browser v{current}. No published release tag found.")
                        }
                    } else {
                        format!("Running Veloce Browser v{current}.")
                    }
                }
                _ => {
                    format!("Running Veloce Browser v{current}.\n\nCould not reach update server.")
                }
            };
            let wide: Vec<u16> = msg.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe {
                MessageBoxW(
                    None,
                    windows::core::PCWSTR(wide.as_ptr()),
                    w!("Veloce Browser — Updates"),
                    MB_OK | MB_ICONINFORMATION,
                );
            }
        });
    }

    unsafe fn toggle_split_screen(&mut self) {
        if self.split_view.is_some() {
            self.split_view = None;
            self.relayout();
            return;
        }
        let Some(primary_id) = self.tabs.active_tab().map(|t| t.id) else {
            return;
        };
        let secondary_id = if let Some(other) = self
            .tabs
            .tabs()
            .iter()
            .find(|t| t.id != primary_id && !t.url.starts_with("veloce://"))
            .map(|t| t.id)
        {
            other
        } else {
            let new_id = self
                .tabs
                .open_tab("https://www.google.com".to_string(), false, now_ms());
            self.webview
                .ensure_tab_controller(new_id, "https://www.google.com".to_string());
            new_id
        };
        self.split_view = Some(SplitViewState {
            primary_id,
            secondary_id,
            orientation: SplitOrientation::Vertical,
            ratio: 0.5,
            active_is_secondary: false,
        });
        self.relayout();
    }

    unsafe fn toggle_reader_mode(&mut self) {
        if let Some(tab) = self.tabs.active_tab() {
            if tab.url.starts_with("http://") || tab.url.starts_with("https://") {
                let js = reader_mode_script(self.palette.is_dark);
                self.webview.execute_script(tab.id, &js);
            }
        }
    }

    unsafe fn mute_all_audible_tabs(&mut self) {
        let ids: Vec<_> = self
            .tabs
            .tabs()
            .iter()
            .filter(|t| t.is_audible)
            .map(|t| t.id)
            .collect();
        for id in ids {
            self.webview.set_muted(id, true);
        }
        self.invalidate_chrome_only();
    }

    unsafe fn prompt_add_userscript(&mut self) {
        let Some(name) = prompt_text_dialog(
            self.hwnd,
            "Add Userscript",
            "Script name:",
            "Custom Script",
            self.palette,
            self.font,
        ) else {
            return;
        };
        if name.trim().is_empty() {
            return;
        }
        let default_pat = self
            .tabs
            .active_tab()
            .and_then(|t| url::Url::parse(&t.url).ok())
            .and_then(|u| u.host_str().map(|h| format!("*.{h}")))
            .unwrap_or_else(|| "*".to_string());
        let Some(pattern) = prompt_text_dialog(
            self.hwnd,
            "Add Userscript",
            "Match pattern (*, *.domain.com, or substring):",
            &default_pat,
            self.palette,
            self.font,
        ) else {
            return;
        };
        let Some(code) = prompt_text_dialog(
            self.hwnd,
            "Add Userscript",
            "JavaScript code:",
            "document.body.style.outline = '2px solid gold';",
            self.palette,
            self.font,
        ) else {
            return;
        };
        if code.trim().is_empty() {
            return;
        }
        let script = crate::core::settings::UserScript {
            name: name.trim().to_string(),
            match_pattern: pattern.trim().to_string(),
            code,
            enabled: true,
        };
        if let Some(tab) = self.tabs.active_tab() {
            if script.matches_url(&tab.url) {
                self.webview.execute_script(tab.id, &script.code);
            }
        }
        self.settings.current.userscripts.push(script);
        if !self.profile.is_private {
            self.apply_settings_change();
        }
    }

    unsafe fn show_site_info_menu(&mut self) {
        let Some(tab) = self.tabs.active_tab() else {
            return;
        };
        let url = tab.url.clone();
        let is_https = url.starts_with("https://");
        let is_http = url.starts_with("http://");
        let is_web = is_https || is_http;
        let origin = normalize_origin(&url);

        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let append_line = |label: &str, id: usize, disabled: bool| {
            let wide: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
            let flags = if disabled {
                MF_STRING | windows::Win32::UI::WindowsAndMessaging::MF_DISABLED
            } else {
                MF_STRING
            };
            let _ = AppendMenuW(hmenu, flags, id, windows::core::PCWSTR(wide.as_ptr()));
        };

        let status_line = if is_https {
            "🔒 Connection is secure (HTTPS)"
        } else if is_http {
            "⚠ Not secure (HTTP)"
        } else {
            "ℹ Internal / Local page"
        };
        append_line(status_line, 0, true);
        if is_web {
            append_line(&format!("Origin: {origin}"), 0, true);
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);

        const KINDS: [PermissionKind; 5] = [
            PermissionKind::Camera,
            PermissionKind::Microphone,
            PermissionKind::Geolocation,
            PermissionKind::Notifications,
            PermissionKind::ClipboardRead,
        ];
        if is_web {
            if let Ok(perms) = self.permissions.read() {
                for (i, kind) in KINDS.iter().enumerate() {
                    let dec = perms.evaluate_for_origin(&origin, *kind, true);
                    append_line(
                        &format!("{}: {}", kind.label(), dec.label()),
                        6100 + i,
                        false,
                    );
                }
            }
            let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
            append_line("Reset Permissions for This Site", 6201, false);
        }
        append_line("Copy Clean URL", 6203, false);
        append_line("Privacy & Security Settings...", 6202, false);

        let mut pt = POINT {
            x: self.chrome_layout.site_info_rect.left,
            y: self.chrome_layout.site_info_rect.bottom + 2,
        };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let _ = SetForegroundWindow(self.hwnd);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        if cmd.0 >= 6100 && cmd.0 < 6100 + KINDS.len() as i32 {
            let kind = KINDS[(cmd.0 - 6100) as usize];
            if let Ok(mut perms) = self.permissions.write() {
                let cur = perms.evaluate_for_origin(&origin, kind, true);
                let next = match cur {
                    PermissionDecision::DefaultPrompt => PermissionDecision::Allow,
                    PermissionDecision::Allow => PermissionDecision::Deny,
                    PermissionDecision::Deny => PermissionDecision::DefaultPrompt,
                };
                perms.set_rule(
                    origin,
                    kind,
                    next,
                    PermissionScope::Persistent,
                    self.profile.is_private,
                );
                if !self.profile.is_private {
                    self.settings.current.site_permissions = perms.to_persistent_rules();
                }
            }
            if !self.profile.is_private {
                self.apply_settings_change();
            }
        } else if cmd.0 == 6201 {
            if let Ok(mut perms) = self.permissions.write() {
                perms.revoke_origin(&origin);
                if !self.profile.is_private {
                    self.settings.current.site_permissions = perms.to_persistent_rules();
                }
            }
            if !self.profile.is_private {
                self.apply_settings_change();
            }
        } else if cmd.0 == 6202 {
            self.open_or_focus_settings();
        } else if cmd.0 == 6203 {
            let clean = clean_url_for_copy(&url);
            self.copy_to_clipboard(&clean);
        }
    }

    unsafe fn handle_internal_action(&mut self, act: InternalHitAction) {
        match act {
            InternalHitAction::FocusSearch => {
                self.internal_search_focused = true;
            }
            InternalHitAction::SelectSettingsCat(cat) => {
                self.internal_state.settings_cat = cat;
                self.internal_state.settings_scroll = 0;
            }
            InternalHitAction::ToggleShowWorkspaceSwitcher => {
                self.settings.current.show_workspace_switcher =
                    !self.settings.current.show_workspace_switcher;
                self.apply_settings_change();
            }
            InternalHitAction::SetLightVariant(v) => {
                self.settings.current.light_variant = v;
                self.apply_settings_change();
            }
            InternalHitAction::ChooseWallpaper => {
                let initial = self
                    .settings
                    .current
                    .new_tab
                    .wallpaper_path
                    .as_deref()
                    .filter(|p| !p.starts_with("builtin:"))
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        std::env::var_os("USERPROFILE")
                            .map(|h| PathBuf::from(h).join("Pictures"))
                            .unwrap_or_default()
                    });
                if let Ok(Some(chosen)) = crate::ui::file_dialog::choose(
                    self.hwnd,
                    crate::ui::file_dialog::Picker::OpenImage,
                    &initial,
                ) {
                    self.settings.current.new_tab.wallpaper_path =
                        Some(chosen.to_string_lossy().to_string());
                    self.apply_settings_change();
                }
            }
            InternalHitAction::SetGalleryFilter(f) => {
                self.internal_state.gallery_filter = f;
                let _ = InvalidateRect(self.hwnd, None, false);
            }
            InternalHitAction::ToggleFavoriteTheme(preset) => {
                if let Some(pos) = self
                    .settings
                    .current
                    .favorite_themes
                    .iter()
                    .position(|p| *p == preset)
                {
                    self.settings.current.favorite_themes.remove(pos);
                } else {
                    self.settings.current.favorite_themes.push(preset);
                }
                self.settings.mark_dirty(now_ms());
                let _ = InvalidateRect(self.hwnd, None, false);
            }
            InternalHitAction::ApplyCustomTheme(id) => {
                self.settings.current.custom_theme_id = Some(id);
                self.settings.current.theme_preset = None;
                self.settings.mark_dirty(now_ms());
                self.apply_settings_change();
            }
            InternalHitAction::DeleteCustomTheme(id) => {
                self.settings.current.custom_themes.retain(|t| t.id != id);
                if self.settings.current.custom_theme_id.as_deref() == Some(id.as_str()) {
                    self.settings.current.custom_theme_id = None;
                }
                self.settings.mark_dirty(now_ms());
                self.apply_settings_change();
            }
            InternalHitAction::ClearWallpaper => {
                self.settings.current.new_tab.wallpaper_path = None;
                self.apply_settings_change();
            }
            InternalHitAction::ToggleClearData(kind) => {
                let checked = self.internal_state.clear_selection.value_mut(kind);
                *checked = !*checked;
            }
            InternalHitAction::ChooseDownloadFolder => {
                let current = self
                    .settings
                    .current
                    .download_dir
                    .as_ref()
                    .map(PathBuf::from)
                    .unwrap_or_else(default_downloads_dir);
                match choose(self.hwnd, Picker::Folder, &current) {
                    Ok(Some(path)) => {
                        self.settings.current.download_dir =
                            Some(path.to_string_lossy().into_owned());
                        self.apply_settings_change();
                    }
                    Ok(None) => {}
                    Err(err) => self.notice("Download folder", &err.to_string()),
                }
            }
            InternalHitAction::ToggleAskWhereToSave => {
                self.settings.current.ask_where_to_save = !self.settings.current.ask_where_to_save;
                self.apply_settings_change();
            }
            InternalHitAction::Settings(cmd) => {
                self.handle_settings_cmd(cmd);
            }
            InternalHitAction::SelectLibraryTab(tab) => {
                let host = match tab {
                    ManagerTab::Bookmarks => "bookmarks",
                    ManagerTab::History => "history",
                    ManagerTab::Downloads => "downloads",
                    ManagerTab::ProfilesAndImport => "profiles",
                };
                self.internal_state.library_search.clear();
                self.internal_search_focused = false;
                self.navigate_active_tab(BRANDING.internal_url(host));
                self.internal_state.library_selected = None;
                self.internal_state.library_scroll = 0;
                self.refresh_internal_data();
            }
            InternalHitAction::SelectBookmarkFolder(fid) => {
                self.internal_state.bookmark_folder_filter = fid;
                self.internal_state.library_selected = None;
                self.refresh_internal_data();
            }
            InternalHitAction::ToggleBookmarkSort => {
                self.internal_state.bookmark_sort_az = !self.internal_state.bookmark_sort_az;
                self.refresh_internal_data();
            }
            InternalHitAction::SelectLibraryRow(idx) => {
                let key = self.internal_state.row_key(idx);
                if key.is_some() && self.internal_state.library_selected == key {
                    match self.internal_state.library_tab {
                        ManagerTab::Bookmarks => {
                            if let Some(b) = self.internal_state.bookmarks.get(idx).cloned() {
                                self.open_new_tab(b.url, false);
                            }
                        }
                        ManagerTab::History => {
                            if let Some(h) = self.internal_state.history.get(idx).cloned() {
                                self.open_new_tab(h.url, false);
                            }
                        }
                        ManagerTab::Downloads => {
                            if let Some(d) = self.internal_state.downloads.get(idx).cloned() {
                                self.handle_manager_action(ManagerAction::OpenDownloadFile(d.id));
                            }
                        }
                        ManagerTab::ProfilesAndImport => {}
                    }
                } else {
                    self.internal_state.library_selected = key;
                }
            }
            InternalHitAction::RenameBookmark(id) => {
                if let Some(bm) = self
                    .internal_state
                    .bookmarks
                    .iter()
                    .find(|b| b.id == id)
                    .cloned()
                {
                    if let Some(new_title) = prompt_text_dialog(
                        self.hwnd,
                        "Rename Bookmark",
                        "Bookmark title:",
                        &bm.title,
                        self.palette,
                        self.font,
                    ) {
                        if !new_title.trim().is_empty() {
                            self.storage.update_bookmark(
                                bm.id,
                                new_title.trim(),
                                &bm.url,
                                bm.folder_id,
                            );
                            self.internal_state.status_message = "Bookmark updated.".to_string();
                        }
                    }
                }
                self.refresh_internal_data();
            }
            InternalHitAction::Library(act) => {
                self.handle_manager_action(act);
                self.internal_state.status_message = self.manager_status.clone();
                self.refresh_internal_data();
            }
            InternalHitAction::Profile(pa) => {
                match pa {
                    ProfileAction::CreateProfile => {
                        let next_n = self.profile_registry.profiles.len() + 1;
                        if let Some(name) = prompt_text_dialog(
                            self.hwnd,
                            "Create Profile",
                            "Profile name:",
                            &format!("Profile {next_n}"),
                            self.palette,
                            self.font,
                        ) {
                            let trimmed = name.trim();
                            if !trimmed.is_empty() {
                                let info = self.profile_registry.create(
                                    trimmed.to_string(),
                                    PROFILE_ICONS[next_n % PROFILE_ICONS.len()].to_string(),
                                    ACCENT_PRESETS[next_n % ACCENT_PRESETS.len()].rgb,
                                );
                                self.profile_registry.save(&self.profile.profiles_root);
                                self.internal_state.status_message =
                                    format!("Created profile '{}'.", info.name);
                            }
                        }
                    }
                    ProfileAction::RenameProfile(id) => {
                        let cur = self
                            .profile_registry
                            .profiles
                            .iter()
                            .find(|p| p.id == id)
                            .map(|p| p.name.clone())
                            .unwrap_or_else(|| id.clone());
                        if let Some(new_name) = prompt_text_dialog(
                            self.hwnd,
                            "Rename Profile",
                            "New profile name:",
                            &cur,
                            self.palette,
                            self.font,
                        ) {
                            if !new_name.trim().is_empty()
                                && self
                                    .profile_registry
                                    .rename(&id, new_name.trim().to_string())
                            {
                                self.profile_registry.save(&self.profile.profiles_root);
                                self.internal_state.status_message =
                                    format!("Renamed profile to '{}'.", new_name.trim());
                            }
                        }
                    }
                    ProfileAction::CycleProfileIcon(id) => {
                        if let Some(p) = self.profile_registry.profiles.iter().find(|p| p.id == id)
                        {
                            let cur_idx = PROFILE_ICONS
                                .iter()
                                .position(|&ic| ic == p.icon)
                                .unwrap_or(0);
                            let next_icon =
                                PROFILE_ICONS[(cur_idx + 1) % PROFILE_ICONS.len()].to_string();
                            let next_color =
                                ACCENT_PRESETS[(cur_idx + 1) % ACCENT_PRESETS.len()].rgb;
                            let name = p.name.clone();
                            self.profile_registry
                                .update_profile(&id, name, next_icon, next_color);
                            self.profile_registry.save(&self.profile.profiles_root);
                        }
                    }
                    ProfileAction::SetProfileColor(id, col) => {
                        if let Some(p) = self.profile_registry.profiles.iter().find(|p| p.id == id)
                        {
                            let name = p.name.clone();
                            let icon = p.icon.clone();
                            self.profile_registry.update_profile(&id, name, icon, col);
                            self.profile_registry.save(&self.profile.profiles_root);
                        }
                    }
                    ProfileAction::LaunchProfile(id) => {
                        self.spawn_browser_process(&["--profile", &id]);
                        self.internal_state.status_message =
                            format!("Opened window for profile '{id}'.");
                    }
                    ProfileAction::DeleteProfile(id) => {
                        let res = MessageBoxW(
                            self.hwnd,
                            w!("Delete this profile from the registry? Its data folder will remain until manually removed."),
                            w!("Confirm Delete Profile"),
                            MB_YESNO | MB_ICONWARNING,
                        );
                        if res == IDYES {
                            if self.profile_registry.delete(&id) {
                                self.profile_registry.save(&self.profile.profiles_root);
                                self.internal_state.status_message =
                                    format!("Deleted profile '{id}'.");
                            } else {
                                self.internal_state.status_message =
                                    "Cannot delete default profile.".to_string();
                            }
                        }
                    }
                    ProfileAction::OpenGuestWindow => {
                        self.spawn_browser_process(&["--guest"]);
                    }
                    ProfileAction::ImportFromBrowser(b) => {
                        self.handle_manager_action(ManagerAction::ImportFromBrowser(b));
                        self.internal_state.status_message = self.manager_status.clone();
                    }
                }
                self.refresh_internal_data();
            }
            InternalHitAction::Migration(act) => {
                self.handle_migration_action(act);
            }
            InternalHitAction::PerfSuspendEligible => {
                let active_id = self.tabs.active_tab().map(|a| a.id);
                let ids: Vec<_> = self
                    .tabs
                    .tabs()
                    .iter()
                    .filter(|t| Some(t.id) != active_id)
                    .filter(|t| {
                        t.state == TabLifecycleState::Background
                            && !t.is_audible
                            && t.active_downloads == 0
                            && !t.has_unsaved_input
                            && !t.has_active_call_or_capture
                            && !t.user_protected
                    })
                    .map(|t| t.id)
                    .collect();
                for id in ids {
                    self.webview.try_suspend(id);
                }
                self.internal_state.perf_snapshot = Some(self.build_task_manager_snapshot());
            }
        }
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn start_import_wizard(&mut self) {
        let found = discover_all_browsers();
        let existing = self.profile_registry.profiles.clone();
        self.internal_state
            .migration
            .set_discovered(found, &existing);
        self.internal_state.migration.step = OnboardingStep::SelectBrowser;
        self.open_internal_page("welcome");
    }

    unsafe fn handle_migration_action(&mut self, act: MigrationAction) {
        match act {
            MigrationAction::StartImportFlow => {
                self.start_import_wizard();
            }
            MigrationAction::StartFresh | MigrationAction::SkipForNow => {
                self.settings.current.onboarding_completed = true;
                self.apply_settings_change();
                self.navigate_active_tab(VELOCE_NEWTAB_URL.to_string());
            }
            MigrationAction::RefreshDiscovery => {
                let found = discover_all_browsers();
                let existing = self.profile_registry.profiles.clone();
                self.internal_state
                    .migration
                    .set_discovered(found, &existing);
            }
            MigrationAction::ToggleBrowser(b) => {
                let wiz = &mut self.internal_state.migration;
                if !wiz.selected_browsers.remove(&b) {
                    wiz.selected_browsers.insert(b);
                }
            }
            MigrationAction::ToggleProfile(bi, pi) => {
                let wiz = &mut self.internal_state.migration;
                if !wiz.selected_profiles.remove(&(bi, pi)) {
                    wiz.selected_profiles.insert((bi, pi));
                }
            }
            MigrationAction::CycleConflict(bi, pi) => {
                let existing = self.profile_registry.profiles.clone();
                self.internal_state
                    .migration
                    .cycle_conflict(bi, pi, &existing);
            }
            MigrationAction::SelectAllProfiles(all) => {
                let wiz = &mut self.internal_state.migration;
                wiz.selected_profiles.clear();
                if all {
                    for (bi, b) in wiz.discovered.iter().enumerate() {
                        if wiz.selected_browsers.contains(&b.browser) {
                            for pi in 0..b.profiles.len() {
                                wiz.selected_profiles.insert((bi, pi));
                            }
                        }
                    }
                }
            }
            MigrationAction::ToggleCategory(cat) => {
                let wiz = &mut self.internal_state.migration;
                if !wiz.categories.remove(&cat) {
                    wiz.categories.insert(cat);
                }
            }
            MigrationAction::GoToStep(step) => {
                self.internal_state.migration.step = step;
            }
            MigrationAction::BeginMigration => {
                let wiz = &mut self.internal_state.migration;
                if wiz.running {
                    return;
                }
                let mut plans = Vec::new();
                for &(bi, pi) in &wiz.selected_profiles {
                    if let Some(b) = wiz.discovered.get(bi) {
                        if !wiz.selected_browsers.contains(&b.browser) {
                            continue;
                        }
                        if let Some(src) = b.profiles.get(pi) {
                            plans.push(MigrationProfilePlan {
                                source: src.clone(),
                                conflict: wiz.conflict_for(bi, pi),
                            });
                        }
                    }
                }
                if plans.is_empty() {
                    return;
                }
                wiz.cancel_flag
                    .store(false, std::sync::atomic::Ordering::Relaxed);
                if let Ok(mut r) = wiz.report.lock() {
                    *r = None;
                }
                wiz.running = true;
                wiz.step = OnboardingStep::Progress;

                let req = MigrationRequest {
                    plans,
                    categories: wiz.categories.clone(),
                    profiles_root: self.profile.profiles_root.clone(),
                    preserve_google_search: true,
                };
                let cancel = wiz.cancel_flag.clone();
                let prog_arc = wiz.progress.clone();
                let rep_arc = wiz.report.clone();
                let hwnd_raw = self.hwnd.0 as isize;
                std::thread::spawn(move || {
                    let report = run_migration(&req, &cancel, |p| {
                        if let Ok(mut g) = prog_arc.lock() {
                            *g = p;
                        }
                        unsafe {
                            let _ = PostMessageW(
                                HWND(hwnd_raw as *mut std::ffi::c_void),
                                WM_APP_MIGRATION_TICK,
                                WPARAM(0),
                                LPARAM(0),
                            );
                        }
                    });
                    if let Ok(mut r) = rep_arc.lock() {
                        *r = Some(report);
                    }
                    unsafe {
                        let _ = PostMessageW(
                            HWND(hwnd_raw as *mut std::ffi::c_void),
                            WM_APP_MIGRATION_TICK,
                            WPARAM(1),
                            LPARAM(0),
                        );
                    }
                });
            }
            MigrationAction::CancelMigration => {
                self.internal_state
                    .migration
                    .cancel_flag
                    .store(true, std::sync::atomic::Ordering::Relaxed);
            }
            MigrationAction::OpenImportedProfile(id) => {
                self.spawn_browser_process(&["--profile", &id]);
            }
            MigrationAction::SignInAgain => {
                self.open_new_tab("https://accounts.google.com".to_string(), true);
            }
            MigrationAction::Finish => {
                self.settings.current.onboarding_completed = true;
                self.apply_settings_change();
                self.navigate_active_tab(VELOCE_NEWTAB_URL.to_string());
            }
        }
    }

    unsafe fn show_browser_menu(&mut self) {
        if let Some(mw) = self.menu_win.take() {
            mw.close();
            return;
        }
        let mut pt = POINT {
            x: self.chrome_layout.menu_rect.right,
            y: self.chrome_layout.menu_rect.bottom,
        };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let workspaces = self.tabs.workspaces().to_vec();
        let active_ws = self.tabs.active_workspace_id();
        if let Ok(win) = BrowserMenuWindow::open(
            self.hwnd,
            pt.x,
            pt.y,
            self.palette,
            workspaces,
            active_ws,
            self.profile.is_private,
        ) {
            self.menu_win = Some(win);
        }
    }

    unsafe fn handle_browser_menu_cmd(&mut self, cmd_id: isize) {
        let workspaces = self.tabs.workspaces().to_vec();
        match cmd_id {
            101 => self.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true),
            102 => self.spawn_browser_process(&["--profile", &self.profile.name]),
            103 => self.spawn_browser_process(&["--private"]),
            104 => self.open_or_switch_manager(ManagerTab::History),
            105 => self.open_or_switch_manager(ManagerTab::Downloads),
            106 => self.open_or_switch_manager(ManagerTab::Bookmarks),
            107 => self.open_internal_page("profiles"),
            108 => {
                if let Some(t) = self.tabs.active_tab() {
                    let z = self.webview.get_zoom(t.id) + 0.1;
                    self.webview.set_zoom(t.id, z);
                }
            }
            109 => {
                if let Some(t) = self.tabs.active_tab() {
                    let z = self.webview.get_zoom(t.id) - 0.1;
                    self.webview.set_zoom(t.id, z);
                }
            }
            110 => {
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.set_zoom(t.id, 1.0);
                }
            }
            111 => {
                let mut rc = RECT::default();
                let _ = GetClientRect(self.hwnd, &mut rc);
                self.find_bar.show(
                    (rc.right - rc.left).max(200),
                    self.chrome_layout.top_chrome_height,
                    self.dpi,
                );
                let _ = InvalidateRect(self.hwnd, None, false);
            }
            112 => {
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.print_page(t.id);
                }
            }
            113 => self.open_or_focus_task_manager(),
            114 => {
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.open_devtools(t.id);
                }
            }
            115 => self.open_or_focus_settings(),
            116 => {
                let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                    self.hwnd,
                    WM_CLOSE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
            117 => self.toggle_reader_mode(),
            118 => self.mute_all_audible_tabs(),
            119 => self.prompt_add_userscript(),
            120 => self.export_session_json(),
            121 => self.import_session_json(),
            6001 => {
                let idx = self.tabs.workspaces().len();
                if let Some(name) = prompt_text_dialog(
                    self.hwnd,
                    "Create Workspace",
                    "Workspace name:",
                    &format!("Workspace {}", idx + 1),
                    self.palette,
                    self.font,
                ) {
                    if !name.trim().is_empty() {
                        let ws_id = self.tabs.create_workspace(
                            name.trim().to_string(),
                            WORKSPACE_ICONS[idx % WORKSPACE_ICONS.len()].to_string(),
                            ACCENT_PRESETS[idx % ACCENT_PRESETS.len()].rgb,
                        );
                        self.tabs.switch_workspace(ws_id, now_ms());
                        self.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true);
                    }
                }
            }
            6002 => {
                let cur_id = self.tabs.active_workspace_id();
                let cur_name = workspaces
                    .iter()
                    .find(|w| w.id == cur_id)
                    .map(|w| w.name.clone())
                    .unwrap_or_default();
                if let Some(new_name) = prompt_text_dialog(
                    self.hwnd,
                    "Rename Workspace",
                    "Workspace name:",
                    &cur_name,
                    self.palette,
                    self.font,
                ) {
                    if self.tabs.rename_workspace(cur_id, new_name) {
                        self.relayout();
                    }
                }
            }
            6003 => {
                let cur_id = self.tabs.active_workspace_id();
                let cur_col = workspaces
                    .iter()
                    .find(|w| w.id == cur_id)
                    .map(|w| w.color_rgb)
                    .unwrap_or(ACCENT_PRESETS[0].rgb);
                let idx = ACCENT_PRESETS
                    .iter()
                    .position(|a| a.rgb == cur_col)
                    .unwrap_or(0);
                let next_col = ACCENT_PRESETS[(idx + 1) % ACCENT_PRESETS.len()].rgb;
                self.tabs.set_workspace_color(cur_id, next_col);
                self.relayout();
            }
            6004 => {
                let cur_id = self.tabs.active_workspace_id();
                let res = MessageBoxW(
                    self.hwnd,
                    w!("Delete the current workspace? Its tabs will move to the primary workspace."),
                    w!("Delete Workspace"),
                    MB_YESNO | MB_ICONWARNING,
                );
                if res == IDYES {
                    self.tabs.delete_workspace(cur_id);
                    if let Some(idx) = self.tabs.active_index() {
                        self.activate_tab(idx);
                    } else {
                        self.relayout();
                    }
                }
            }
            id if (6100..6200).contains(&id) => {
                if let Some(ws) = workspaces.get((id - 6100) as usize) {
                    if self.tabs.switch_workspace(ws.id, now_ms()).is_some() {
                        if let Some(idx) = self.tabs.active_index() {
                            self.activate_tab(idx);
                        }
                    } else {
                        self.relayout();
                    }
                }
            }
            id if id >= 6200 => {
                if let Some(ws) = workspaces.get((id - 6200) as usize) {
                    if let Some(tab) = self.tabs.active_tab() {
                        let tid = tab.id;
                        self.tabs.move_tab_to_workspace(tid, ws.id);
                        self.relayout();
                    }
                }
            }
            _ => {}
        }
    }

    unsafe fn show_tab_context_menu(&mut self, tab_idx: usize, x: i32, y: i32) {
        let Some(tab) = self.tabs.tabs().get(tab_idx).cloned() else {
            return;
        };
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let pin_lbl = if tab.pinned {
            w!("Unpin Tab")
        } else {
            w!("Pin Tab")
        };
        let mute_lbl = if self.muted_tabs.contains(&tab.id) {
            w!("Unmute Tab")
        } else {
            w!("Mute Tab")
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 201, w!("Duplicate Tab"));
        let _ = AppendMenuW(hmenu, MF_STRING, 202, pin_lbl);
        let _ = AppendMenuW(hmenu, MF_STRING, 203, mute_lbl);
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);

        // Tab group actions
        let _ = AppendMenuW(hmenu, MF_STRING, 210, w!("Add Tab to New Group..."));
        let groups: Vec<_> = self
            .tabs
            .groups()
            .iter()
            .filter(|g| g.workspace_id == tab.workspace_id)
            .cloned()
            .collect();
        let mut add_grp_sub = None;
        if !groups.is_empty() {
            if let Ok(sub) = CreatePopupMenu() {
                for (i, g) in groups.iter().enumerate() {
                    let wide: Vec<u16> = g.label.encode_utf16().chain(std::iter::once(0)).collect();
                    let _ = AppendMenuW(
                        sub,
                        MF_STRING,
                        2300 + i,
                        windows::core::PCWSTR(wide.as_ptr()),
                    );
                }
                let _ = AppendMenuW(
                    hmenu,
                    windows::Win32::UI::WindowsAndMessaging::MF_POPUP,
                    sub.0 as usize,
                    w!("Add Tab to Existing Group"),
                );
                add_grp_sub = Some(sub);
            }
        }
        if tab.group_id.is_some() {
            let _ = AppendMenuW(hmenu, MF_STRING, 211, w!("Remove from Group"));
        }

        if self.tabs.tabs().len() > 1 {
            let _ = AppendMenuW(hmenu, MF_STRING, 207, w!("Move Tab to New Window"));
        }
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 204, w!("Close Other Tabs"));
        let _ = AppendMenuW(hmenu, MF_STRING, 205, w!("Close Tabs to the Right"));
        let _ = AppendMenuW(hmenu, MF_STRING, 206, w!("Close Tab"));

        let mut pt = POINT { x, y };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            None,
        );
        if let Some(sub) = add_grp_sub {
            let _ = DestroyMenu(sub);
        }
        let _ = DestroyMenu(hmenu);

        match cmd.0 {
            201 => self.open_new_tab(tab.url, false),
            202 => {
                self.tabs.toggle_pin_tab(tab.id);
                self.relayout();
            }
            203 => {
                let next_muted = !self.muted_tabs.contains(&tab.id);
                if next_muted {
                    self.muted_tabs.insert(tab.id);
                } else {
                    self.muted_tabs.remove(&tab.id);
                }
                self.webview.set_muted(tab.id, next_muted);
            }
            210 => {
                let idx = self.tabs.groups().len();
                let default_lbl = format!("Group {}", idx + 1);
                if let Some(name) = prompt_text_dialog(
                    self.hwnd,
                    "New Tab Group",
                    "Group name:",
                    &default_lbl,
                    self.palette,
                    self.font,
                ) {
                    if !name.trim().is_empty() {
                        let gid = self.tabs.create_group(
                            name.trim().to_string(),
                            ACCENT_PRESETS[idx % ACCENT_PRESETS.len()].rgb,
                        );
                        self.tabs.move_tab_to_group(tab.id, Some(gid));
                        self.relayout();
                    }
                }
            }
            211 => {
                self.tabs.move_tab_to_group(tab.id, None);
                self.relayout();
            }
            id if id >= 2300 => {
                if let Some(g) = groups.get((id - 2300) as usize) {
                    self.tabs.move_tab_to_group(tab.id, Some(g.id));
                    self.relayout();
                }
            }
            204 => {
                let ids: Vec<TabId> = self
                    .tabs
                    .tabs()
                    .iter()
                    .filter(|t| t.id != tab.id)
                    .map(|t| t.id)
                    .collect();
                for id in ids {
                    if let Some(idx) = self.tabs.index_of(id) {
                        self.close_tab_at(idx);
                    }
                }
            }
            205 => {
                let ids: Vec<TabId> = self
                    .tabs
                    .tabs()
                    .iter()
                    .skip(tab_idx + 1)
                    .map(|t| t.id)
                    .collect();
                for id in ids {
                    if let Some(idx) = self.tabs.index_of(id) {
                        self.close_tab_at(idx);
                    }
                }
            }
            206 => self.close_tab_at(tab_idx),
            207 if self.tabs.tabs().len() > 1 => {
                if self.profile.is_private {
                    self.spawn_browser_process(&["--private", "--url", &tab.url]);
                } else {
                    self.spawn_browser_process(&[
                        "--profile",
                        &self.profile.name,
                        "--url",
                        &tab.url,
                    ]);
                }
                self.close_tab_at(tab_idx);
            }
            _ => {}
        }
    }

    unsafe fn show_group_context_menu(&mut self, gid: TabGroupId, x: i32, y: i32) {
        let Some(group) = self.tabs.group(gid).cloned() else {
            return;
        };
        let Ok(hmenu) = CreatePopupMenu() else {
            return;
        };
        let collapse_lbl = if group.collapsed {
            w!("Expand Group")
        } else {
            w!("Collapse Group")
        };
        let _ = AppendMenuW(hmenu, MF_STRING, 301, collapse_lbl);
        let _ = AppendMenuW(hmenu, MF_STRING, 302, w!("Rename Group..."));
        let _ = AppendMenuW(hmenu, MF_STRING, 303, w!("Cycle Group Color"));
        let _ = AppendMenuW(hmenu, MF_STRING, 304, w!("Move Group Left"));
        let _ = AppendMenuW(hmenu, MF_STRING, 305, w!("Move Group Right"));
        let _ = AppendMenuW(hmenu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(hmenu, MF_STRING, 306, w!("Ungroup Tabs"));
        let _ = AppendMenuW(hmenu, MF_STRING, 307, w!("Close Group"));

        let mut pt = POINT { x, y };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let cmd = TrackPopupMenu(
            hmenu,
            TPM_LEFTALIGN | TPM_TOPALIGN | TPM_RETURNCMD,
            pt.x,
            pt.y,
            0,
            self.hwnd,
            None,
        );
        let _ = DestroyMenu(hmenu);

        match cmd.0 {
            301 => {
                self.tabs.toggle_group_collapsed(gid);
                self.relayout();
            }
            302 => {
                if let Some(new_name) = prompt_text_dialog(
                    self.hwnd,
                    "Rename Tab Group",
                    "Group name:",
                    &group.label,
                    self.palette,
                    self.font,
                ) {
                    if self.tabs.rename_group(gid, new_name) {
                        self.relayout();
                    }
                }
            }
            303 => {
                let idx = ACCENT_PRESETS
                    .iter()
                    .position(|a| a.rgb == group.color_rgb)
                    .unwrap_or(0);
                let next_col = ACCENT_PRESETS[(idx + 1) % ACCENT_PRESETS.len()].rgb;
                self.tabs.set_group_color(gid, next_col);
                self.relayout();
            }
            304 => {
                self.tabs.move_group_step(gid, false);
                self.relayout();
            }
            305 => {
                self.tabs.move_group_step(gid, true);
                self.relayout();
            }
            306 => {
                self.tabs.ungroup(gid);
                self.relayout();
            }
            307 => {
                let ids = self.tabs.group_tab_ids(gid);
                for id in ids {
                    if let Some(idx) = self.tabs.index_of(id) {
                        self.close_tab_at(idx);
                    }
                }
            }
            _ => {}
        }
    }

    unsafe fn handle_shortcut(&mut self, vk: u16) -> bool {
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
        let alt = GetKeyState(VK_MENU.0 as i32) < 0;
        let pure_ctrl = ctrl && !alt;

        if pure_ctrl && !shift && vk == 0x20 {
            // Ctrl+Space -> Veloce Command Palette
            self.open_palette(PaletteMode::CommandPalette);
            return true;
        }
        if pure_ctrl && shift && vk == b'A' as u16 {
            // Ctrl+Shift+A -> Dedicated Tab Search
            self.open_palette(PaletteMode::TabSearch);
            return true;
        }
        if vk == 0x75 && !ctrl && !shift && !alt {
            // F6: Cycle keyboard focus between Omnibox and Chrome controls
            const CYCLE: [ChromeHit; 7] = [
                ChromeHit::Back,
                ChromeHit::Forward,
                ChromeHit::ReloadOrStop,
                ChromeHit::Home,
                ChromeHit::Bookmark,
                ChromeHit::TaskManager,
                ChromeHit::Settings,
            ];
            self.focused_hit = match self.focused_hit {
                None => Some(CYCLE[0]),
                Some(cur) => {
                    let pos = CYCLE.iter().position(|&h| h == cur).unwrap_or(0);
                    if pos + 1 >= CYCLE.len() {
                        self.omnibox.focus_and_select_all();
                        None
                    } else {
                        Some(CYCLE[pos + 1])
                    }
                }
            };
            let _ = InvalidateRect(self.hwnd, None, false);
            return true;
        }
        if vk == 0x1B && !ctrl && !shift && !alt {
            if self.find_bar.visible {
                self.find_bar.hide();
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.focus_webview(t.id);
                }
                let _ = InvalidateRect(self.hwnd, None, false);
                return true;
            }
            if self.studio.active {
                self.studio.cancel();
                self.refresh_live_preview();
                return true;
            }
            if let Some(ref mut popup) = self.omnibox_popup {
                if popup.is_visible() {
                    popup.hide();
                    return true;
                }
            }
            if let Some(ref dp) = self.download_popup {
                if dp.is_visible() {
                    dp.hide();
                    return true;
                }
            }
            if self.web_fullscreen {
                self.web_fullscreen = false;
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.exit_fullscreen(t.id);
                }
                self.sync_fullscreen_state();
                return true;
            }
            if self.browser_fullscreen {
                self.toggle_fullscreen();
                return true;
            }
            if let Some(tab) = self.tabs.active_tab() {
                if tab.is_loading {
                    self.webview.stop(tab.id);
                    return true;
                }
            }
            return false;
        }
        if alt && !ctrl && !shift && vk == b'D' as u16 {
            if !self.fullscreen {
                self.omnibox.focus_and_select_all();
            }
            return true;
        }
        if vk == 0x74 && !alt {
            // F5 / Ctrl+F5 -> Reload
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.reload(tab.id);
            }
            return true;
        }
        if pure_ctrl && shift && !alt && vk == b'R' as u16 {
            // Ctrl+Shift+R -> Hard Reload
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.reload(tab.id);
            }
            return true;
        }
        if pure_ctrl && !shift && (b'1' as u16..=b'9' as u16).contains(&vk) {
            let active_ws = self.tabs.active_workspace_id();
            let ws_tabs: Vec<usize> = self
                .tabs
                .tabs()
                .iter()
                .enumerate()
                .filter(|(_, t)| t.workspace_id == active_ws)
                .map(|(i, _)| i)
                .collect();
            if !ws_tabs.is_empty() {
                let target_ws_pos = if vk == b'9' as u16 {
                    ws_tabs.len() - 1
                } else {
                    (vk - b'1' as u16) as usize
                };
                if let Some(&abs_idx) = ws_tabs.get(target_ws_pos) {
                    self.activate_tab(abs_idx);
                }
            }
            return true;
        }
        if pure_ctrl && shift && vk == 0x2E {
            // Ctrl+Shift+Delete -> Privacy & Security (Clear Browsing Data)
            self.open_or_focus_settings();
            self.internal_state.settings_cat = SettingsCategory::PrivacySecurity;
            self.internal_state.settings_search.clear();
            self.internal_state.settings_scroll = 0;
            self.relayout();
            return true;
        }
        if pure_ctrl && !shift && matches!(vk, 0x6B | 0x6D | 0x60) {
            if let Some(t) = self.tabs.active_tab() {
                let cur = self.webview.get_zoom(t.id);
                let next = match vk {
                    0x6B => cur + 0.1,
                    0x6D => cur - 0.1,
                    _ => 1.0,
                };
                self.webview.set_zoom(t.id, next);
            }
            return true;
        }

        if !pure_ctrl && !shift && !alt && vk == 0x78 {
            self.toggle_reader_mode();
            return true;
        }

        let Some(cmd) = self
            .settings
            .current
            .shortcuts
            .match_key(pure_ctrl, shift, alt, vk)
        else {
            return false;
        };

        match cmd {
            BrowserCommand::NewTab => self.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true),
            BrowserCommand::NewWindow => {
                self.spawn_browser_process(&["--profile", &self.profile.name]);
            }
            BrowserCommand::NewPrivateWindow => {
                self.spawn_browser_process(&["--private"]);
            }
            BrowserCommand::CloseTab => {
                if let Some(idx) = self.tabs.active_index() {
                    self.close_tab_at(idx);
                }
            }
            BrowserCommand::ReopenClosedTab => self.reopen_closed_tab(),
            BrowserCommand::FocusOmnibox => {
                if !self.fullscreen {
                    self.omnibox.focus_and_select_all();
                }
            }
            BrowserCommand::Reload => {
                if let Some(tab) = self.tabs.active_tab() {
                    self.webview.reload(tab.id);
                }
            }
            BrowserCommand::NextTab => {
                if self.tabs.next_tab(now_ms()).is_some() {
                    if let Some(idx) = self.tabs.active_index() {
                        self.activate_tab(idx);
                    }
                }
            }
            BrowserCommand::PrevTab => {
                if self.tabs.prev_tab(now_ms()).is_some() {
                    if let Some(idx) = self.tabs.active_index() {
                        self.activate_tab(idx);
                    }
                }
            }
            BrowserCommand::ToggleFullscreen => self.toggle_fullscreen(),
            BrowserCommand::OpenDevTools => {
                if let Some(tab) = self.tabs.active_tab() {
                    self.webview.open_devtools(tab.id);
                }
            }
            BrowserCommand::OpenTaskManager => self.open_or_focus_task_manager(),
            BrowserCommand::ToggleSidebar => {
                self.settings.current.tab_layout = match self.settings.current.tab_layout {
                    TabLayoutMode::Horizontal => TabLayoutMode::Vertical,
                    TabLayoutMode::Vertical => TabLayoutMode::Horizontal,
                };
                self.apply_settings_change();
            }
            BrowserCommand::OpenSettings => self.open_or_focus_settings(),
            BrowserCommand::Back => {
                if let Some(tab) = self.tabs.active_tab() {
                    self.webview.go_back(tab.id);
                }
            }
            BrowserCommand::Forward => {
                if let Some(tab) = self.tabs.active_tab() {
                    self.webview.go_forward(tab.id);
                }
            }
            BrowserCommand::OpenHistory => self.open_or_switch_manager(ManagerTab::History),
            BrowserCommand::OpenDownloads => self.open_or_switch_manager(ManagerTab::Downloads),
            BrowserCommand::OpenBookmarks => self.open_or_switch_manager(ManagerTab::Bookmarks),
            BrowserCommand::BookmarkPage => {
                if let Some(t) = self.tabs.active_tab() {
                    self.storage.toggle_bookmark_async(
                        t.url.clone(),
                        t.title.clone(),
                        now_epoch_s(),
                    );
                }
            }
            BrowserCommand::FindInPage => {
                let mut rc = RECT::default();
                let _ = GetClientRect(self.hwnd, &mut rc);
                self.find_bar.show(
                    (rc.right - rc.left).max(200),
                    self.chrome_layout.top_chrome_height,
                    self.dpi,
                );
                let _ = InvalidateRect(self.hwnd, None, false);
            }
            BrowserCommand::PrintPage => {
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.print_page(t.id);
                }
            }
            BrowserCommand::ZoomIn => {
                if let Some(t) = self.tabs.active_tab() {
                    let z = self.webview.get_zoom(t.id) + 0.1;
                    self.webview.set_zoom(t.id, z);
                }
            }
            BrowserCommand::ZoomOut => {
                if let Some(t) = self.tabs.active_tab() {
                    let z = self.webview.get_zoom(t.id) - 0.1;
                    self.webview.set_zoom(t.id, z);
                }
            }
            BrowserCommand::ZoomReset => {
                if let Some(t) = self.tabs.active_tab() {
                    self.webview.set_zoom(t.id, 1.0);
                }
            }
        }
        true
    }

    unsafe fn downloads_anchor_rect_screen(&self) -> RECT {
        let mut r = self.chrome_layout.downloads_rect;
        if r.right <= r.left {
            let mut cr = RECT::default();
            let _ = GetClientRect(self.hwnd, &mut cr);
            r = RECT {
                left: cr.right - scale_px(64, self.dpi),
                top: 0,
                right: cr.right - scale_px(32, self.dpi),
                bottom: self
                    .chrome_layout
                    .top_chrome_height
                    .max(scale_px(40, self.dpi)),
            };
        }
        let mut p1 = POINT {
            x: r.left,
            y: r.top,
        };
        let mut p2 = POINT {
            x: r.right,
            y: r.bottom,
        };
        let _ = ClientToScreen(self.hwnd, &mut p1);
        let _ = ClientToScreen(self.hwnd, &mut p2);
        RECT {
            left: p1.x,
            top: p1.y,
            right: p2.x,
            bottom: p2.y,
        }
    }

    unsafe fn toggle_download_popup(&mut self) {
        self.downloads.has_unseen_error = false;
        self.invalidate_chrome_only();
        let is_vis = self.download_popup.as_ref().is_some_and(|p| p.is_visible());
        if is_vis {
            if let Some(ref dp) = self.download_popup {
                dp.hide();
            }
        } else {
            let anchor = self.downloads_anchor_rect_screen();
            let items: Vec<DownloadRecord> = self
                .downloads
                .latest_for_popup(5)
                .into_iter()
                .cloned()
                .collect();
            if let Some(ref dp) = self.download_popup {
                dp.show_or_update(anchor, self.dpi, items, self.palette, false, true);
            }
        }
    }

    unsafe fn show_download_popup_auto(&mut self) {
        let anchor = self.downloads_anchor_rect_screen();
        let items: Vec<DownloadRecord> = self
            .downloads
            .latest_for_popup(5)
            .into_iter()
            .cloned()
            .collect();
        if let Some(ref dp) = self.download_popup {
            dp.show_or_update(anchor, self.dpi, items, self.palette, true, true);
        }
    }

    unsafe fn update_download_popup_if_visible(&mut self) {
        let is_vis = self.download_popup.as_ref().is_some_and(|p| p.is_visible());
        if is_vis {
            let anchor = self.downloads_anchor_rect_screen();
            let items: Vec<DownloadRecord> = self
                .downloads
                .latest_for_popup(5)
                .into_iter()
                .cloned()
                .collect();
            if let Some(ref dp) = self.download_popup {
                dp.update_if_visible(anchor, self.dpi, items, self.palette);
            }
        }
    }

    fn compute_download_toolbar_visual(&mut self, now: Instant) -> DownloadToolbarVisual {
        let agg = self.downloads.aggregate_progress();
        let start_pulse_t = match self.dl_start_anim_at {
            Some(t0) => {
                let el = now.duration_since(t0).as_secs_f32();
                if el < 0.45 {
                    1.0 - (el / 0.45)
                } else {
                    self.dl_start_anim_at = None;
                    0.0
                }
            }
            None => 0.0,
        };
        let completion_t = match self.dl_complete_anim_at {
            Some(t0) => {
                let el = now.duration_since(t0).as_secs_f32();
                if el < 1.5 {
                    1.0 - (el / 1.5)
                } else {
                    self.dl_complete_anim_at = None;
                    0.0
                }
            }
            None => 0.0,
        };
        DownloadToolbarVisual {
            active_count: agg.active_count,
            paused_count: agg.paused_count,
            progress: agg.fraction(),
            has_error: agg.has_error,
            completion_t,
            start_pulse_t,
            indeterminate_phase: self.dl_indeterminate_phase,
        }
    }

    fn sync_dl_anim_timer(&mut self) {
        let agg = self.downloads.aggregate_progress();
        let needs_anim = (agg.active_count > 0 && agg.fraction().is_none())
            || self.dl_start_anim_at.is_some()
            || self.dl_complete_anim_at.is_some();
        unsafe {
            if needs_anim && !self.dl_anim_timer_active {
                let _ = SetTimer(self.hwnd, TIMER_DL_ANIM, 33, None);
                self.dl_anim_timer_active = true;
            } else if !needs_anim && self.dl_anim_timer_active {
                let _ = KillTimer(self.hwnd, TIMER_DL_ANIM);
                self.dl_anim_timer_active = false;
            }
        }
    }

    unsafe fn copy_to_clipboard(&self, text: &str) {
        use windows::Win32::System::DataExchange::{
            CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
        };
        use windows::Win32::System::Memory::{
            GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE,
        };
        if OpenClipboard(self.hwnd).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let byte_len = wide.len() * 2;
        if let Ok(hmem) = GlobalAlloc(GMEM_MOVEABLE, byte_len) {
            let ptr = GlobalLock(hmem);
            if !ptr.is_null() {
                std::ptr::copy_nonoverlapping(wide.as_ptr(), ptr as *mut u16, wide.len());
                let _ = GlobalUnlock(hmem);
                let _ = SetClipboardData(13, windows::Win32::Foundation::HANDLE(hmem.0));
            }
        }
        let _ = CloseClipboard();
    }

    unsafe fn confirm_close_with_active_downloads(&self) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{
            IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO,
        };
        let res = MessageBoxW(
            self.hwnd,
            w!("Downloads are still in progress.\nClosing Veloce may cancel your downloads.\n\nChoose Yes to cancel downloads and exit, or No to continue downloading."),
            w!("Veloce Browser — Active Downloads"),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        );
        res == IDYES
    }

    unsafe fn process_browser_events(&mut self) {
        let events = self.webview.drain_events();
        let mut needs_paint = false;
        let mut needs_omnibox = false;
        let mut needs_mgr = false;

        for ev in events {
            match ev {
                BrowserEvent::EnvironmentReady(Ok(env)) => {
                    self.startup_metrics.webview_env_ready_ms =
                        Some(self.startup_metrics.elapsed_ms());
                    self.webview.set_environment(env);
                    let to_init: Vec<(TabId, String)> = self
                        .tabs
                        .tabs()
                        .iter()
                        .filter(|t| {
                            t.url != VELOCE_NEWTAB_URL
                                && InternalPageKind::from_url(&t.url).is_none()
                        })
                        .map(|t| (t.id, t.url.clone()))
                        .collect();
                    for (id, url) in to_init {
                        self.webview.ensure_tab_controller(id, url);
                    }
                }
                BrowserEvent::EnvironmentReady(Err(err)) => {
                    if let Some(tab) = self.tabs.active_tab_mut() {
                        tab.title = format!("WebView2 error: {err}");
                        tab.is_crashed = true;
                    }
                    needs_paint = true;
                }
                BrowserEvent::ControllerReady { tab_id, controller } => {
                    let bounds = self.web_bounds();
                    let visible = self.tabs.active_tab().map(|t| t.id) == Some(tab_id)
                        && !self.is_showing_native_surface();
                    if self
                        .webview
                        .attach_controller(tab_id, controller, bounds, visible)
                        .is_some()
                    {
                        self.webview.apply_privacy_settings(
                            self.settings.current.password_autosave_enabled,
                            self.settings.current.general_autofill_enabled,
                        );
                        if let Some(tab) = self.tabs.get_mut(tab_id) {
                            tab.state = if visible {
                                TabLifecycleState::Active
                            } else {
                                TabLifecycleState::Background
                            };
                        }
                        needs_paint = true;
                    }
                }
                BrowserEvent::NavigationStarting {
                    tab_id,
                    nav_id,
                    uri,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.url = uri;
                        tab.current_nav_id = nav_id;
                        tab.is_loading = true;
                        tab.is_crashed = false;
                    }
                    if self.tabs.active_tab().map(|t| t.id) == Some(tab_id) {
                        needs_omnibox = true;
                    }
                    needs_paint = true;
                }
                BrowserEvent::SourceChanged { tab_id, uri } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.url = uri;
                    }
                    if self.tabs.active_tab().map(|t| t.id) == Some(tab_id) {
                        needs_omnibox = true;
                    }
                }
                BrowserEvent::HistoryChanged {
                    tab_id,
                    can_go_back,
                    can_go_forward,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.can_go_back = can_go_back;
                        tab.can_go_forward = can_go_forward;
                    }
                    needs_paint = true;
                }
                BrowserEvent::NavigationCompleted {
                    tab_id,
                    nav_id,
                    is_success,
                } => {
                    let is_stale = self
                        .tabs
                        .get(tab_id)
                        .map(|t| nav_id != 0 && t.current_nav_id != 0 && nav_id < t.current_nav_id)
                        .unwrap_or(false);
                    if !is_stale {
                        if self.startup_metrics.first_navigation_complete_ms.is_none() {
                            self.startup_metrics.first_navigation_complete_ms =
                                Some(self.startup_metrics.elapsed_ms());
                        }
                        if is_success && self.startup_metrics.first_usable_page_ms.is_none() {
                            self.startup_metrics.first_usable_page_ms =
                                Some(self.startup_metrics.elapsed_ms());
                        }
                        if is_success {
                            self.completed_nav_tabs.insert(tab_id);
                        }
                        if let Some(tab) = self.tabs.get_mut(tab_id) {
                            tab.is_loading = false;
                            if is_success {
                                self.storage.record_visit_async(
                                    tab.url.clone(),
                                    tab.title.clone(),
                                    now_epoch_s(),
                                );
                                let tab_url = tab.url.clone();
                                if tab_url.starts_with("http://") || tab_url.starts_with("https://")
                                {
                                    for script in &self.settings.current.userscripts {
                                        if script.matches_url(&tab_url) {
                                            self.webview.execute_script(tab_id, &script.code);
                                        }
                                    }
                                }
                            }
                        }
                        needs_paint = true;
                    }
                }
                BrowserEvent::FindResult { found } => {
                    self.find_bar.set_last_found(Some(found));
                }
                BrowserEvent::FullScreenChanged {
                    tab_id,
                    is_fullscreen,
                } => {
                    if self.tabs.active_tab().map(|t| t.id) == Some(tab_id) {
                        self.web_fullscreen = is_fullscreen;
                        self.sync_fullscreen_state();
                        if is_fullscreen {
                            self.webview.focus_webview(tab_id);
                        }
                    }
                }
                BrowserEvent::DocumentTitleChanged { tab_id, title } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.title = if title.is_empty() {
                            tab.url.clone()
                        } else {
                            title
                        };
                    }
                    if self.tabs.active_tab().map(|t| t.id) == Some(tab_id) {
                        needs_omnibox = true;
                    }
                    needs_paint = true;
                }
                BrowserEvent::FaviconBytes {
                    tab_id,
                    uri,
                    png_bytes,
                } => {
                    if !self.favicons.has_uri(&uri) {
                        self.favicons.insert_png_bytes(uri.clone(), &png_bytes);
                    }
                    self.favicons.set_tab_favicon_uri(tab_id, uri);
                    needs_paint = true;
                }
                BrowserEvent::NewWindowRequested { uri } => {
                    self.open_new_tab(uri, false);
                }
                BrowserEvent::ProcessFailed { tab_id } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_crashed = true;
                        tab.is_loading = false;
                    }
                    if self.tabs.active_tab().map(|t| t.id) == Some(tab_id) && self.web_fullscreen {
                        self.web_fullscreen = false;
                        self.sync_fullscreen_state();
                    }
                    needs_paint = true;
                }
                BrowserEvent::AcceleratorKey { key } => {
                    if key == 0x1B {
                        if let Some(ref dp) = self.download_popup {
                            if dp.is_visible() {
                                dp.hide();
                            }
                        }
                    }
                    self.handle_shortcut(key as u16);
                }
                BrowserEvent::AudibleChanged { tab_id, is_audible } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_audible = is_audible;
                    }
                }
                BrowserEvent::DataCleared {
                    cutoff,
                    history,
                    success,
                } => {
                    self.internal_state.clearing = false;
                    let message = if !success {
                        "WebView2 could not clear the selected data. Please try again."
                    } else if history
                        && !self.profile.is_private
                        && !self.storage.clear_history_since(cutoff)
                    {
                        "Website data was cleared, but local history could not be cleared."
                    } else {
                        "The selected browsing data has been cleared."
                    };
                    if history && success {
                        let hidden = &self.settings.current.new_tab.hidden_frequent;
                        self.frequent_cache = self
                            .storage
                            .frequent_sites(8)
                            .into_iter()
                            .filter(|(u, _)| !hidden.contains(u))
                            .take(4)
                            .collect();
                        self.refresh_internal_data();
                        self.relayout();
                    }
                    self.notice("Clear browsing data", message);
                }
                BrowserEvent::DownloadRequested {
                    tab_id,
                    args,
                    deferral,
                } => {
                    let result = self.webview.start_download(tab_id, &args);
                    if result.is_err() {
                        let _ = args.SetCancel(true);
                    }
                    let _ = deferral.Complete();
                    if let Err(err) = result {
                        self.notice("Download failed", &err.to_string());
                    }
                }
                BrowserEvent::DownloadStarted {
                    tab_id,
                    download_id,
                    filename,
                    source_url,
                    target_path,
                    total_bytes,
                    is_executable_warning,
                    operation,
                    bytes_token,
                    eta_token,
                    state_token,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.active_downloads = tab.active_downloads.saturating_add(1);
                    }
                    self.webview.register_download(
                        download_id,
                        DownloadOpEntry {
                            tab_id,
                            operation,
                            bytes_token,
                            eta_token,
                            state_token,
                        },
                    );
                    let now_ep = now_epoch_s();
                    let rec = DownloadRecord {
                        id: download_id,
                        filename,
                        source_url,
                        target_path,
                        bytes_received: 0,
                        total_bytes,
                        speed_bps: 0,
                        avg_speed_bps: 0,
                        eta_seconds: None,
                        status: DownloadStatus::InProgress,
                        interrupt_reason: None,
                        can_resume: true,
                        started_epoch_s: now_ep,
                        completed_epoch_s: None,
                        started_ms: now_ms(),
                        is_executable_warning,
                        profile_id: self.profile.name.clone(),
                        originating_tab_id: Some(tab_id.0),
                    };
                    self.storage.upsert_download_async(&rec, now_ep);
                    self.downloads.start_download(rec, Instant::now());
                    self.dl_start_anim_at = Some(Instant::now());
                    self.sync_dl_anim_timer();
                    self.show_download_popup_auto();
                    needs_paint = true;
                    needs_mgr = true;
                }
                BrowserEvent::DownloadProgress {
                    download_id,
                    bytes_received,
                    total_bytes,
                } => {
                    let should_refresh = self.downloads.update_progress(
                        download_id,
                        bytes_received,
                        total_bytes,
                        None,
                        Instant::now(),
                    );
                    if should_refresh {
                        self.update_download_popup_if_visible();
                        needs_paint = true;
                        needs_mgr = true;
                    }
                }
                BrowserEvent::DownloadStateChanged {
                    tab_id,
                    download_id,
                    status,
                    can_resume,
                    interrupt_reason,
                } => {
                    let bytes_info = self.webview.download_bytes(download_id);
                    let (received, total) = match bytes_info {
                        Some((r, t)) => (Some(r), t),
                        None => (None, None),
                    };
                    self.downloads.update_state(
                        download_id,
                        status,
                        received,
                        total,
                        can_resume,
                        interrupt_reason,
                        Instant::now(),
                        now_epoch_s(),
                    );
                    if let Some(dl) = self.downloads.get(download_id) {
                        self.storage.upsert_download_async(dl, now_epoch_s());
                    }
                    if matches!(status, DownloadStatus::Completed | DownloadStatus::Canceled)
                        || (status == DownloadStatus::Interrupted && !can_resume)
                    {
                        self.webview.unregister_download(download_id);
                    }
                    if matches!(
                        status,
                        DownloadStatus::Completed
                            | DownloadStatus::Canceled
                            | DownloadStatus::Interrupted
                    ) {
                        if let Some(tab) = self.tabs.get_mut(tab_id) {
                            tab.active_downloads = tab.active_downloads.saturating_sub(1);
                        }
                    }
                    if status == DownloadStatus::Completed {
                        self.dl_complete_anim_at = Some(Instant::now());
                        self.show_download_popup_auto();
                    } else if status == DownloadStatus::Interrupted {
                        self.show_download_popup_auto();
                    } else {
                        self.update_download_popup_if_visible();
                    }
                    self.sync_dl_anim_timer();
                    needs_paint = true;
                    needs_mgr = true;
                }
                BrowserEvent::SuspendResult { tab_id, succeeded } => {
                    self.pending_suspend.remove(&tab_id);
                    self.resource_mgr.record_suspend_attempt(tab_id, succeeded);
                    if succeeded {
                        let is_active = self.tabs.active_tab().map(|t| t.id) == Some(tab_id);
                        if is_active {
                            self.webview.resume(tab_id);
                        } else if let Some(tab) = self.tabs.get_mut(tab_id) {
                            if tab.state == TabLifecycleState::Background {
                                tab.state = TabLifecycleState::Suspended;
                            }
                        }
                        needs_paint = true;
                    }
                }
            }
        }

        if needs_omnibox {
            self.sync_omnibox_and_title();
        }
        if needs_paint {
            if self.is_showing_native_surface() {
                let _ = InvalidateRect(self.hwnd, None, false);
            } else {
                self.invalidate_chrome_only();
            }
        }
        if needs_mgr {
            self.refresh_manager_if_open();
            if matches!(
                self.active_internal_page(),
                Some(InternalPageKind::Library(_))
            ) {
                self.refresh_internal_data();
                let _ = InvalidateRect(self.hwnd, None, false);
            }
        }
    }

    unsafe fn refresh_live_preview(&mut self) {
        let ui = self.active_ui_settings().clone();
        self.palette = ThemeManager::resolve_for_settings(
            ui.theme_mode,
            ui.light_variant,
            ui.theme_preset,
            ui.custom_theme_id.as_deref(),
            &ui.custom_themes,
            ui.accent_rgb,
            self.profile.is_private,
        );
        let target_dp = ui.density.font_size_dp();
        if target_dp != self.last_font_dp {
            let old_font = self.font;
            self.font = BrowserApp::create_font(self.dpi, target_dp);
            self.omnibox.set_font(self.font);
            self.find_bar.set_font(self.font);
            let _ = DeleteObject(old_font);
            self.last_font_dp = target_dp;
        }
        self.apply_dwm_theme();
        self.omnibox.update_theme(&self.palette);
        self.ntp_search.sync_palette(&self.palette);
        self.find_bar.update_theme(&self.palette);
        self.relayout();
    }

    unsafe fn handle_studio_action(&mut self, act: StudioAction) {
        match act {
            StudioAction::EnterSection(sec) => {
                self.studio.section = sec;
                self.studio.in_home = false;
                self.studio.scroll = 0;
            }
            StudioAction::BackHome => {
                self.studio.in_home = true;
                self.studio.scroll = 0;
            }
            StudioAction::Undo => {
                if self.studio.undo() {
                    self.refresh_live_preview();
                }
            }
            StudioAction::Redo => {
                if self.studio.redo() {
                    self.refresh_live_preview();
                }
            }
            StudioAction::Reset => {
                self.studio.reset_appearance();
                self.refresh_live_preview();
            }
            StudioAction::Cancel => {
                self.studio.cancel();
                self.refresh_live_preview();
            }
            StudioAction::Done => {
                let committed = self.studio.commit();
                self.settings.current = committed;
                self.settings.mark_dirty(now_ms());
                self.apply_settings_change();
            }
            StudioAction::SetThemeMode(m) => {
                self.studio.apply_draft(|s| {
                    s.theme_mode = m;
                    s.theme_preset = None;
                    s.custom_theme_id = None;
                });
                self.refresh_live_preview();
            }
            StudioAction::SelectPreset(p) => {
                self.studio.apply_draft(|s| {
                    s.theme_preset = Some(p);
                    s.custom_theme_id = None;
                    s.accent_rgb = p.default_accent_rgb();
                });
                self.refresh_live_preview();
            }
            StudioAction::SelectAccent(rgb) => {
                self.studio.apply_draft(|s| {
                    s.accent_rgb = rgb;
                    if !s.recent_accents.contains(&rgb) {
                        s.recent_accents.insert(0, rgb);
                        s.recent_accents.truncate(6);
                    }
                });
                self.refresh_live_preview();
            }
            StudioAction::SetNtpLayout(l) => {
                self.studio.apply_draft(|s| {
                    s.ntp_layout = l;
                    if l == crate::core::settings::NtpLayoutPreset::Minimal {
                        s.new_tab.show_recent = false;
                    }
                });
                self.refresh_live_preview();
            }
            StudioAction::SetOmniboxStyle(st) => {
                self.studio.apply_draft(|s| s.omnibox_style = st);
                self.refresh_live_preview();
            }
            StudioAction::SetShortcutShape(sh) => {
                self.studio.apply_draft(|s| s.shortcut_shape = sh);
                self.refresh_live_preview();
            }
            StudioAction::ToggleClock => {
                self.studio.apply_draft(|s| {
                    s.new_tab.show_clock = !s.new_tab.show_clock;
                });
                self.refresh_live_preview();
            }
            StudioAction::ToggleClock24h => {
                self.studio.apply_draft(|s| {
                    s.clock_24h = !s.clock_24h;
                    s.new_tab.clock_24h = s.clock_24h;
                });
                self.refresh_live_preview();
            }
            StudioAction::ToggleShortcuts => {
                self.studio.apply_draft(|s| {
                    s.new_tab.show_shortcuts = !s.new_tab.show_shortcuts;
                });
                self.refresh_live_preview();
            }
            StudioAction::ToggleRecent => {
                self.studio.apply_draft(|s| {
                    s.new_tab.show_recent = !s.new_tab.show_recent;
                });
                self.refresh_live_preview();
            }
            StudioAction::ToggleGreeting => {
                self.studio.apply_draft(|s| {
                    s.show_greeting = !s.show_greeting;
                });
                self.refresh_live_preview();
            }
            StudioAction::SetTabShape(sh) => {
                self.studio.apply_draft(|s| s.tab_shape = sh);
                self.refresh_live_preview();
            }
            StudioAction::SetTabLayout(lay) => {
                self.studio.apply_draft(|s| s.tab_layout = lay);
                self.refresh_live_preview();
            }
            StudioAction::ToggleHomeBtn => {
                self.studio.apply_draft(|s| {
                    s.show_home_btn = !s.show_home_btn;
                });
                self.refresh_live_preview();
            }
            StudioAction::ToggleBookmarksBar => {
                self.studio.apply_draft(|s| {
                    s.show_bookmarks_bar = !s.show_bookmarks_bar;
                });
                self.refresh_live_preview();
            }
            StudioAction::SetMotion(m) => {
                self.studio.apply_draft(|s| s.motion_intensity = m);
                self.refresh_live_preview();
            }
            StudioAction::AdjustDim(d) => {
                self.studio.apply_draft(|s| {
                    let cur = (s.new_tab.wallpaper_dim * 100.0).round() as i32;
                    s.new_tab.wallpaper_dim = ((cur + d).clamp(0, 85) as f32) / 100.0;
                });
                self.refresh_live_preview();
            }
            StudioAction::AdjustBlur(d) => {
                self.studio.apply_draft(|s| {
                    let cur = (s.new_tab.wallpaper_blur * 100.0).round() as i32;
                    s.new_tab.wallpaper_blur = ((cur + d).clamp(0, 100) as f32) / 100.0;
                });
                self.refresh_live_preview();
            }
            StudioAction::AdjustBrightness(d) => {
                self.studio.apply_draft(|s| {
                    s.wallpaper_brightness =
                        s.wallpaper_brightness.saturating_add(d).clamp(-30, 30);
                });
                self.refresh_live_preview();
            }
            StudioAction::AdjustContrast(d) => {
                self.studio.apply_draft(|s| {
                    s.wallpaper_contrast = s.wallpaper_contrast.saturating_add(d).clamp(-30, 30);
                });
                self.refresh_live_preview();
            }
            StudioAction::AdjustSaturation(d) => {
                self.studio.apply_draft(|s| {
                    s.wallpaper_saturation =
                        s.wallpaper_saturation.saturating_add(d).clamp(-30, 30);
                });
                self.refresh_live_preview();
            }
            StudioAction::SetWallpaperFit(fit) => {
                self.studio.apply_draft(|s| s.wallpaper_fit = fit);
                self.refresh_live_preview();
            }
            StudioAction::ChooseWallpaper => {
                let initial = self
                    .studio
                    .draft
                    .new_tab
                    .wallpaper_path
                    .as_deref()
                    .filter(|p| !p.starts_with("builtin:"))
                    .map(PathBuf::from)
                    .unwrap_or_else(|| {
                        std::env::var_os("USERPROFILE")
                            .map(|h| PathBuf::from(h).join("Pictures"))
                            .unwrap_or_default()
                    });
                if let Ok(Some(chosen)) = crate::ui::file_dialog::choose(
                    self.hwnd,
                    crate::ui::file_dialog::Picker::OpenImage,
                    &initial,
                ) {
                    let path_str = chosen.to_string_lossy().to_string();
                    self.studio.apply_draft(|s| {
                        s.new_tab.wallpaper_path = Some(path_str);
                    });
                    self.refresh_live_preview();
                }
            }
            StudioAction::SaveCustomTheme => {
                let id = format!(
                    "custom-{}",
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_secs())
                        .unwrap_or(0)
                );
                let idx = self.studio.draft.custom_themes.len() + 1;
                let base_name = self
                    .studio
                    .draft
                    .theme_preset
                    .map(|p| format!("{} Custom", p.label()))
                    .unwrap_or_else(|| format!("Custom Design {idx}"));
                let theme = crate::core::theme::CustomTheme {
                    id: id.clone(),
                    name: base_name,
                    is_dark: self.palette.is_dark,
                    accent_rgb: self.studio.draft.accent_rgb,
                    window_bg_rgb: self.palette.window_bg,
                    toolbar_bg_rgb: self.palette.toolbar_bg,
                };
                self.settings.current.custom_themes.push(theme.clone());
                self.studio.draft.custom_themes.push(theme);
                self.studio.apply_draft(|s| {
                    s.custom_theme_id = Some(id);
                    s.theme_preset = None;
                });
                self.settings.mark_dirty(now_ms());
                self.refresh_live_preview();
            }
            StudioAction::ApplyCustomTheme(id) => {
                self.studio.apply_draft(|s| {
                    s.custom_theme_id = Some(id);
                    s.theme_preset = None;
                });
                self.refresh_live_preview();
            }
            StudioAction::DeleteCustomTheme(id) => {
                self.settings.current.custom_themes.retain(|t| t.id != id);
                self.studio.draft.custom_themes.retain(|t| t.id != id);
                if self.studio.draft.custom_theme_id.as_deref() == Some(id.as_str()) {
                    self.studio.apply_draft(|s| s.custom_theme_id = None);
                }
                if self.settings.current.custom_theme_id.as_deref() == Some(id.as_str()) {
                    self.settings.current.custom_theme_id = None;
                }
                self.settings.mark_dirty(now_ms());
                self.refresh_live_preview();
            }
        }
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn apply_settings_change(&mut self) {
        self.palette = ThemeManager::resolve_for_settings(
            self.settings.current.theme_mode,
            self.settings.current.light_variant,
            self.settings.current.theme_preset,
            self.settings.current.custom_theme_id.as_deref(),
            &self.settings.current.custom_themes,
            self.settings.current.accent_rgb,
            self.profile.is_private,
        );
        let target_dp = self.settings.current.density.font_size_dp();
        if target_dp != self.last_font_dp {
            let old_font = self.font;
            self.font = BrowserApp::create_font(self.dpi, target_dp);
            self.omnibox.set_font(self.font);
            self.find_bar.set_font(self.font);
            let _ = DeleteObject(old_font);
            self.last_font_dp = target_dp;
        }

        self.apply_dwm_theme();
        self.omnibox.update_theme(&self.palette);
        self.ntp_search.sync_palette(&self.palette);
        self.omnibox.set_placeholder(&format!(
            "Search {} or enter address...",
            self.settings.current.search_engine.label()
        ));
        self.find_bar.update_theme(&self.palette);
        self.webview
            .set_preferred_color_scheme(self.settings.current.theme_mode);
        self.webview
            .set_search_engine(self.settings.current.search_engine);
        self.webview.apply_privacy_settings(
            self.settings.current.password_autosave_enabled,
            self.settings.current.general_autofill_enabled,
        );
        if let Some(ref sw) = self.settings_win {
            sw.sync(
                self.settings.current.clone(),
                self.tabs.workspaces().to_vec(),
                self.palette,
            );
        }
        if self.task_manager.is_some() {
            let snap = self.build_task_manager_snapshot();
            if let Some(ref tm) = self.task_manager {
                tm.update_snapshot(snap, self.palette);
            }
        }
        if self.shield_win.is_some() {
            let snap = self.build_shield_snapshot();
            if let Some(ref shw) = self.shield_win {
                shw.update(snap, self.palette);
            }
        }
        self.refresh_manager_if_open();
        self.webview.set_download_options(
            self.settings.current.download_dir.as_deref(),
            self.settings.current.ask_where_to_save,
        );
        self.settings.mark_dirty(now_ms());
        self.relayout();

        if let Some(ref sw) = self.settings_win {
            sw.sync(
                self.settings.current.clone(),
                self.tabs.workspaces().to_vec(),
                self.palette,
            );
        }
    }

    unsafe fn handle_settings_cmd(&mut self, cmd: SettingsCmd) {
        match cmd {
            SettingsCmd::SetTheme(m) => {
                self.settings.current.theme_mode = m;
                self.settings.current.theme_preset = None;
                self.settings.current.custom_theme_id = None;
            }
            SettingsCmd::SelectThemePreset(p) => {
                self.settings.current.theme_preset = Some(p);
                self.settings.current.custom_theme_id = None;
                self.settings.current.accent_rgb = p.default_accent_rgb();
            }
            SettingsCmd::SaveCustomTheme => {
                if let Some(name) = prompt_text_dialog(
                    self.hwnd,
                    "Save Custom Theme",
                    "Theme name:",
                    "My Veloce Theme",
                    self.palette,
                    self.font,
                ) {
                    let clean: String = name.trim().chars().take(40).collect();
                    if !clean.is_empty() {
                        let id = format!("custom_{}", now_epoch_s());
                        let ct = crate::core::theme::CustomTheme {
                            id: id.clone(),
                            name: clean,
                            is_dark: self.palette.is_dark,
                            window_bg_rgb: crate::core::theme::colorref_to_rgb(
                                self.palette.window_bg,
                            ),
                            toolbar_bg_rgb: crate::core::theme::colorref_to_rgb(
                                self.palette.toolbar_bg,
                            ),
                            accent_rgb: self.settings.current.accent_rgb,
                        };
                        self.settings.current.custom_themes.push(ct);
                        self.settings.current.custom_theme_id = Some(id);
                    }
                }
            }
            SettingsCmd::SetAccent(rgb) => self.settings.current.accent_rgb = rgb,
            SettingsCmd::SetDensity(d) => self.settings.current.density = d,
            SettingsCmd::SetTabLayout(tl) => self.settings.current.tab_layout = tl,
            SettingsCmd::SetTabShape(ts) => self.settings.current.tab_shape = ts,
            SettingsCmd::SetSidebarMode(sm) => self.settings.current.sidebar_mode = sm,
            SettingsCmd::ToggleBookmarksBar => {
                self.settings.current.show_bookmarks_bar =
                    !self.settings.current.show_bookmarks_bar;
                self.settings.current.bookmarks_bar_mode =
                    if self.settings.current.show_bookmarks_bar {
                        crate::core::settings::BookmarksBarMode::Always
                    } else {
                        crate::core::settings::BookmarksBarMode::Never
                    };
                if self.settings.current.show_bookmarks_bar {
                    self.bookmarks_cache = self.storage.list_bookmarks(10);
                }
            }
            SettingsCmd::SetBookmarksBarMode(mode) => {
                self.settings.current.bookmarks_bar_mode = mode;
                self.settings.current.show_bookmarks_bar =
                    mode == crate::core::settings::BookmarksBarMode::Always;
                if mode != crate::core::settings::BookmarksBarMode::Never {
                    self.bookmarks_cache = self.storage.list_bookmarks(10);
                }
            }
            SettingsCmd::ToggleBookmarkBtn => {
                self.settings.current.show_bookmark_btn = !self.settings.current.show_bookmark_btn;
            }
            SettingsCmd::ToggleDownloadsBtn => {
                self.settings.current.show_downloads_btn =
                    !self.settings.current.show_downloads_btn;
            }
            SettingsCmd::ToggleDevToolsBtn => {
                self.settings.current.show_devtools_btn = !self.settings.current.show_devtools_btn;
            }
            SettingsCmd::ToggleTaskMgrBtn => {
                self.settings.current.show_task_manager_btn =
                    !self.settings.current.show_task_manager_btn;
            }
            SettingsCmd::ToggleProfileBtn => {
                self.settings.current.show_profile_btn = !self.settings.current.show_profile_btn;
            }
            SettingsCmd::ResetToolbar => self.settings.current.reset_toolbar_defaults(),
            SettingsCmd::SetSearchEngine(e) => self.settings.current.search_engine = e,
            SettingsCmd::SetStartup(s) => self.settings.current.startup_behavior = s,
            SettingsCmd::SetPerfProfile(p) => {
                self.settings.current.performance_profile = p;
                self.settings.current.suspend_after_seconds = p.default_sleep_seconds();
            }
            SettingsCmd::ToggleSleepTabs => {
                self.settings.current.suspend_background_tabs =
                    !self.settings.current.suspend_background_tabs;
            }
            SettingsCmd::ToggleAutoDiscard => {
                self.settings.current.auto_discard_suspended_tabs =
                    !self.settings.current.auto_discard_suspended_tabs;
            }
            SettingsCmd::ToggleNewTabClock => {
                self.settings.current.new_tab.show_clock =
                    !self.settings.current.new_tab.show_clock;
            }
            SettingsCmd::ToggleNewTabBrand => {
                self.settings.current.new_tab.show_brand =
                    !self.settings.current.new_tab.show_brand;
            }
            SettingsCmd::ToggleNewTabShortcuts => {
                self.settings.current.new_tab.show_shortcuts =
                    !self.settings.current.new_tab.show_shortcuts;
            }
            SettingsCmd::ToggleNewTabFrequent => {
                self.settings.current.new_tab.show_frequent =
                    !self.settings.current.new_tab.show_frequent;
            }
            SettingsCmd::SetMotionIntensity(mi) => {
                self.settings.current.motion_intensity = mi;
            }
            SettingsCmd::SetBackdropStyle(bs) => {
                self.settings.current.backdrop_style = bs;
                self.apply_dwm_theme();
            }
            SettingsCmd::SetNewTabStyle(nts) => {
                self.settings.current.new_tab.style = nts;
            }
            SettingsCmd::SetBuiltinWallpaper(id) => {
                self.settings.current.new_tab.wallpaper_path = id.map(str::to_string);
            }
            SettingsCmd::SetWallpaperDim(d) => {
                self.settings.current.new_tab.wallpaper_dim = d as f32 / 100.0;
            }
            SettingsCmd::SetWallpaperBlur(b) => {
                self.settings.current.new_tab.wallpaper_blur = b as f32 / 100.0;
            }
            SettingsCmd::ResetAppearance => {
                self.settings
                    .current
                    .reset_appearance_preserving_user_data();
                self.apply_dwm_theme();
            }
            SettingsCmd::CreateWorkspace => {
                let idx = self.tabs.workspaces().len();
                let icon = WORKSPACE_ICONS[idx % WORKSPACE_ICONS.len()].to_string();
                let color = ACCENT_PRESETS[idx % ACCENT_PRESETS.len()].rgb;
                let ws_id = self
                    .tabs
                    .create_workspace(format!("Space {}", idx + 1), icon, color);
                self.tabs.switch_workspace(ws_id, now_ms());
                if let Some(a) = self.tabs.active_index() {
                    self.activate_tab(a);
                }
            }
            SettingsCmd::CreateTabGroup => {
                let gid = self.tabs.create_group(
                    format!("Group {}", self.tabs.groups().len() + 1),
                    self.settings.current.accent_rgb,
                );
                if let Some(t) = self.tabs.active_tab() {
                    let tid = t.id;
                    self.tabs.move_tab_to_group(tid, Some(gid));
                }
            }
            SettingsCmd::TogglePinActiveTab => {
                if let Some(t) = self.tabs.active_tab() {
                    let tid = t.id;
                    self.tabs.toggle_pin_tab(tid);
                }
            }
            SettingsCmd::ResetShortcuts => self.settings.current.shortcuts.reset_defaults(),
            SettingsCmd::OpenTaskManager => {
                self.open_or_focus_task_manager();
                return;
            }
            SettingsCmd::SetShieldMode(m) => {
                self.settings.current.shield.mode = m;
                self.shield
                    .update_config(self.settings.current.shield.clone());
                self.refresh_shield_panel_if_open();
            }
            SettingsCmd::UpdateFilterLists => {
                let hwnd_raw = self.hwnd.0 as isize;
                std::thread::spawn(move || {
                    if let Ok(rules) = fetch_default_filter_lists() {
                        let ptr = Box::into_raw(Box::new(rules)) as usize;
                        unsafe {
                            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                                HWND(hwnd_raw as *mut core::ffi::c_void),
                                WM_APP_FILTER_RULES,
                                WPARAM(ptr),
                                LPARAM(0),
                            );
                        }
                    }
                });
                return;
            }
            SettingsCmd::RevokeAllPermissions => {
                if let Ok(mut perms) = self.permissions.write() {
                    perms.clear_all();
                }
                self.settings.current.site_permissions.clear();
            }
            SettingsCmd::TogglePasswordAutosave => {
                self.settings.current.password_autosave_enabled =
                    !self.settings.current.password_autosave_enabled;
                self.webview.apply_privacy_settings(
                    self.settings.current.password_autosave_enabled,
                    self.settings.current.general_autofill_enabled,
                );
            }
            SettingsCmd::ToggleGeneralAutofill => {
                self.settings.current.general_autofill_enabled =
                    !self.settings.current.general_autofill_enabled;
                self.webview.apply_privacy_settings(
                    self.settings.current.password_autosave_enabled,
                    self.settings.current.general_autofill_enabled,
                );
            }
            SettingsCmd::CheckForUpdates => {
                self.check_for_updates_async();
                return;
            }
            SettingsCmd::AddUserScript => {
                self.prompt_add_userscript();
                return;
            }
            SettingsCmd::ToggleUserScript(idx) => {
                if let Some(s) = self.settings.current.userscripts.get_mut(idx) {
                    s.enabled = !s.enabled;
                }
            }
            SettingsCmd::DeleteUserScript(idx) => {
                if idx < self.settings.current.userscripts.len() {
                    self.settings.current.userscripts.remove(idx);
                }
            }
            SettingsCmd::OpenImportWizard => {
                self.start_import_wizard();
                return;
            }
            SettingsCmd::OpenProfilesPage => {
                self.open_internal_page("profiles");
                return;
            }
            SettingsCmd::ToggleOnlineSuggestions => {
                self.settings.current.online_search_suggestions =
                    !self.settings.current.online_search_suggestions;
            }
            SettingsCmd::ClearBrowsingData(range) => {
                if self.internal_state.clearing {
                    return;
                }
                let selection = self.internal_state.clear_selection;
                if !(selection.history
                    || selection.cookies
                    || selection.cache
                    || selection.site_storage)
                {
                    self.notice("Clear browsing data", "Select at least one data type.");
                    return;
                }
                let cutoff = range.cutoff_epoch_s(now_epoch_s());
                self.internal_state.clearing = self.webview.clear_browsing_data(selection, cutoff);
                if !self.internal_state.clearing {
                    self.notice(
                        "Clear browsing data",
                        "The browser engine is unavailable. Please try again.",
                    );
                }
                return;
            }
        }
        self.apply_settings_change();
    }

    fn build_shield_snapshot(&self) -> ShieldPanelSnapshot {
        let (host, tab_id) = match self.tabs.active_tab() {
            Some(t) => (
                extract_host_str(&t.url).unwrap_or_else(|| t.url.clone()),
                Some(t.id),
            ),
            None => (String::from("New Tab"), None),
        };
        let site_disabled = self.settings.current.shield.is_site_disabled(&host);
        let counts = tab_id
            .map(|id| self.shield.tab_counts(id))
            .unwrap_or_default();
        ShieldPanelSnapshot {
            host,
            mode: self.settings.current.shield.mode,
            site_disabled,
            counts,
            diagnostics: self.shield.diagnostics(),
        }
    }

    unsafe fn open_or_toggle_shield_panel(&mut self) {
        if let Some(sw) = self.shield_win.take() {
            sw.close();
            return;
        }
        let mut pt = POINT {
            x: self.chrome_layout.shield_rect.left,
            y: self.chrome_layout.shield_rect.bottom + 4,
        };
        let _ = ClientToScreen(self.hwnd, &mut pt);
        let font = CreateFontW(
            -scale_px(13, self.chrome_layout.dpi),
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
        let snap = self.build_shield_snapshot();
        if let Ok(win) = ShieldPanelWindow::open(self.hwnd, pt.x, pt.y, snap, self.palette, font) {
            self.shield_win = Some(win);
        }
    }

    unsafe fn refresh_shield_panel_if_open(&self) {
        if let Some(ref win) = self.shield_win {
            win.update(self.build_shield_snapshot(), self.palette);
        }
    }

    unsafe fn handle_shield_cmd(&mut self, cmd: ShieldCmd) {
        match cmd {
            ShieldCmd::ToggleSite(_enabled) => {
                let host = self
                    .tabs
                    .active_tab()
                    .and_then(|t| extract_host_str(&t.url))
                    .unwrap_or_default();
                if !host.is_empty() {
                    self.settings.current.shield.toggle_site(&host);
                    self.shield
                        .update_config(self.settings.current.shield.clone());
                    self.apply_settings_change();
                    if let Some(t) = self.tabs.active_tab() {
                        self.webview.reload(t.id);
                    }
                }
            }
            ShieldCmd::SetMode(m) => {
                self.settings.current.shield.mode = m;
                self.shield
                    .update_config(self.settings.current.shield.clone());
                self.apply_settings_change();
            }
            ShieldCmd::OpenPrivacySettings => {
                if let Some(sw) = self.shield_win.take() {
                    sw.close();
                }
                self.open_or_focus_settings();
                if let Some(ref sw) = self.settings_win {
                    sw.set_category(SettingsCategory::PrivacySecurity);
                }
                return;
            }
        }
        self.refresh_shield_panel_if_open();
    }

    unsafe fn handle_manager_action(&mut self, action: ManagerAction) {
        match action {
            ManagerAction::SwitchTab(t) => self.manager_tab = t,
            ManagerAction::SearchChanged(q) => self.manager_query = q,
            ManagerAction::OpenUrl(url) => {
                self.open_new_tab(url, false);
                let _ = SetForegroundWindow(self.hwnd);
                return;
            }
            ManagerAction::BookmarkCurrentPage => {
                if let Some((title, url)) = crate::ui::internal_pages::prompt_shortcut_dialog(
                    self.hwnd,
                    "Add bookmark",
                    "",
                    "",
                    self.palette,
                    self.font,
                ) {
                    let saved = self.storage.upsert_bookmark(
                        &url,
                        &title,
                        self.internal_state.bookmark_folder_filter,
                        now_epoch_s(),
                    );
                    self.manager_status = if saved {
                        format!("Saved {title}.")
                    } else {
                        "Could not save bookmark.".into()
                    };
                    if saved && self.settings.current.show_bookmarks_bar {
                        self.bookmarks_cache = self.storage.list_bookmarks(10);
                        self.relayout();
                    }
                }
            }
            ManagerAction::CreateBookmarkFolder => {
                let count = self.storage.list_bookmark_folders().len() + 1;
                let name = format!("Folder {count}");
                if self.storage.create_bookmark_folder(&name, None) {
                    self.manager_status = format!("Created folder '{name}'.");
                }
            }
            ManagerAction::OpenAllBookmarks => {
                let all = self
                    .storage
                    .query_bookmarks(&self.manager_query, None, 20, 0);
                let count = all.len();
                for bm in all {
                    self.open_new_tab(bm.url, false);
                }
                self.manager_status = format!("Opened {count} bookmarks in new tabs.");
            }
            ManagerAction::DeleteBookmark(id) => {
                self.storage.delete_bookmark_by_id(id);
                self.manager_status = "Bookmark deleted.".into();
            }
            ManagerAction::ExportBookmarksHtml => {
                let proposed = default_downloads_dir().join("veloce_bookmarks.html");
                let out = match choose(self.hwnd, Picker::SaveBookmarks, &proposed) {
                    Ok(Some(path)) => path,
                    Ok(None) => return,
                    Err(e) => {
                        self.notice("Export bookmarks", &e.to_string());
                        return;
                    }
                };
                self.manager_status = match self.storage.query_bookmarks_checked(
                    "",
                    None,
                    false,
                    i64::MAX as usize,
                    0,
                ) {
                    Err(e) => format!("Export failed: {e}"),
                    Ok(mut all) => {
                        all.retain(|b| crate::core::navigation::is_safe_navigation_uri(&b.url));
                        match std::fs::write(&out, export_netscape_html(&all)) {
                            Ok(()) => {
                                format!("Exported {} bookmarks to {}", all.len(), out.display())
                            }
                            Err(e) => format!("Export failed: {e}"),
                        }
                    }
                };
            }
            ManagerAction::ImportBookmarksHtml => {
                let src = match choose(self.hwnd, Picker::OpenBookmarks, &default_downloads_dir()) {
                    Ok(Some(path)) => path,
                    Ok(None) => return,
                    Err(e) => {
                        self.notice("Import bookmarks", &e.to_string());
                        return;
                    }
                };
                match std::fs::read_to_string(&src) {
                    Ok(raw) => {
                        let (items, skipped) = parse_netscape_html(&raw);
                        let mut count = 0usize;
                        for (url, title) in items {
                            if self
                                .storage
                                .upsert_bookmark(&url, &title, None, now_epoch_s())
                            {
                                count += 1;
                            }
                        }
                        self.manager_status =
                            format!("Imported {count} bookmarks (skipped {skipped} unsafe).");
                    }
                    Err(e) => self.manager_status = format!("Import failed: {e}"),
                }
            }
            ManagerAction::DeleteHistory(id) => {
                self.storage.delete_history_entry(id);
            }
            ManagerAction::ClearHistoryHour => {
                let cutoff = now_epoch_s().saturating_sub(3600);
                self.storage.clear_history_since(cutoff);
                self.manager_status = "Cleared last hour of history.".into();
            }
            ManagerAction::ClearHistoryAll => {
                self.storage.clear_history_since(0);
                self.manager_status = "Cleared all browsing history.".into();
            }
            ManagerAction::PauseDownload(id) => {
                if !self.webview.pause_download(id) {
                    return;
                }
                self.downloads.update_state(
                    id,
                    DownloadStatus::Paused,
                    None,
                    None,
                    true,
                    None,
                    Instant::now(),
                    now_epoch_s(),
                );
                if let Some(dl) = self.downloads.get(id) {
                    self.storage.upsert_download_async(dl, now_epoch_s());
                }
                self.sync_dl_anim_timer();
                self.invalidate_chrome_only();
                unsafe {
                    self.update_download_popup_if_visible();
                }
            }
            ManagerAction::ResumeDownload(id) => {
                if self.webview.resume_download(id) {
                    self.downloads.update_state(
                        id,
                        DownloadStatus::InProgress,
                        None,
                        None,
                        true,
                        None,
                        Instant::now(),
                        now_epoch_s(),
                    );
                    if let Some(dl) = self.downloads.get(id) {
                        self.storage.upsert_download_async(dl, now_epoch_s());
                    }
                    self.sync_dl_anim_timer();
                    self.invalidate_chrome_only();
                    unsafe {
                        self.update_download_popup_if_visible();
                    }
                }
            }
            ManagerAction::CancelDownload(id) => {
                let _ = self.webview.cancel_download(id);
                self.webview.unregister_download(id);
                self.downloads.update_state(
                    id,
                    DownloadStatus::Canceled,
                    None,
                    None,
                    false,
                    None,
                    Instant::now(),
                    now_epoch_s(),
                );
                if let Some(dl) = self.downloads.get(id) {
                    self.storage.upsert_download_async(dl, now_epoch_s());
                }
                self.sync_dl_anim_timer();
                self.invalidate_chrome_only();
                unsafe {
                    self.update_download_popup_if_visible();
                }
            }
            ManagerAction::RetryDownload(id) => {
                let (can_resume, url) = self
                    .downloads
                    .get(id)
                    .map(|d| (d.can_resume, d.source_url.clone()))
                    .unwrap_or((false, String::new()));
                if can_resume && self.webview.resume_download(id) {
                    self.downloads.update_state(
                        id,
                        DownloadStatus::InProgress,
                        None,
                        None,
                        true,
                        None,
                        Instant::now(),
                        now_epoch_s(),
                    );
                    self.sync_dl_anim_timer();
                    self.invalidate_chrome_only();
                    unsafe {
                        self.update_download_popup_if_visible();
                    }
                } else if url.starts_with("http://") || url.starts_with("https://") {
                    if let Some(tab) = self.tabs.active_tab() {
                        self.webview.navigate(tab.id, &url);
                    } else {
                        self.open_new_tab(url, true);
                    }
                }
            }
            ManagerAction::OpenDownloadFile(id) => {
                if let Some(dl) = self
                    .downloads
                    .get(id)
                    .filter(|d| d.status == DownloadStatus::Completed)
                {
                    let wide: Vec<u16> = dl
                        .target_path
                        .as_os_str()
                        .to_string_lossy()
                        .encode_utf16()
                        .chain(std::iter::once(0))
                        .collect();
                    let _ = ShellExecuteW(
                        self.hwnd,
                        w!("open"),
                        windows::core::PCWSTR(wide.as_ptr()),
                        None,
                        None,
                        SW_SHOW,
                    );
                }
            }
            ManagerAction::ShowDownloadInFolder(id) => {
                if let Some(dl) = self.downloads.get(id) {
                    let arg = format!("/select,\"{}\"", dl.target_path.display());
                    let _ = std::process::Command::new("explorer.exe").arg(arg).spawn();
                }
            }
            ManagerAction::CopyDownloadLink(id) => {
                if let Some(dl) = self.downloads.get(id) {
                    let url = dl.source_url.clone();
                    self.copy_to_clipboard(&url);
                    self.manager_status = "Copied download link.".into();
                }
            }
            ManagerAction::RemoveDownload(id) => {
                self.downloads.remove(id);
                self.storage.delete_download_by_id(id);
                unsafe {
                    self.update_download_popup_if_visible();
                }
            }
            ManagerAction::OpenDownloadsFolder => {
                let dir = self
                    .settings
                    .current
                    .download_dir
                    .as_deref()
                    .map(PathBuf::from)
                    .unwrap_or_else(default_downloads_dir);
                let _ = std::fs::create_dir_all(&dir);
                let wide: Vec<u16> = dir
                    .as_os_str()
                    .to_string_lossy()
                    .encode_utf16()
                    .chain(std::iter::once(0))
                    .collect();
                let _ = ShellExecuteW(
                    self.hwnd,
                    w!("open"),
                    windows::core::PCWSTR(wide.as_ptr()),
                    None,
                    None,
                    SW_SHOW,
                );
            }
            ManagerAction::ClearCompletedDownloads => {
                self.downloads.clear_completed();
                self.downloads.has_unseen_error = false;
                self.storage.clear_completed_downloads();
                self.invalidate_chrome_only();
                unsafe {
                    self.update_download_popup_if_visible();
                }
                self.manager_status = "Cleared download history.".into();
            }
            ManagerAction::CreateProfile => {
                let n = self.profile_registry.profiles.len() + 1;
                let info = self.profile_registry.create(
                    format!("Profile {n}"),
                    "◈".to_string(),
                    ACCENT_PRESETS[n % ACCENT_PRESETS.len()].rgb,
                );
                self.profile_registry.save(&self.profile.profiles_root);
                self.manager_status = format!("Created profile '{}'.", info.name);
            }
            ManagerAction::LaunchProfile(id) => {
                self.spawn_browser_process(&["--profile", &id]);
                self.manager_status = format!("Launched window for profile '{id}'.");
            }
            ManagerAction::DeleteProfile(id) => {
                if self.profile_registry.delete(&id) {
                    self.profile_registry.save(&self.profile.profiles_root);
                    self.manager_status = format!("Deleted profile '{id}'.");
                } else {
                    self.manager_status = "Cannot delete default profile.".into();
                }
            }
            ManagerAction::ImportFromBrowser(browser) => {
                if let Some(dir) = browser.user_data_default_dir() {
                    let mut bm_ok = 0usize;
                    let mut bm_skip = 0usize;
                    if let Ok(raw) = std::fs::read_to_string(dir.join("Bookmarks")) {
                        let (items, skipped) = parse_chromium_bookmarks_json(&raw);
                        bm_skip = skipped;
                        for (url, title) in items {
                            if self
                                .storage
                                .upsert_bookmark(&url, &title, None, now_epoch_s())
                            {
                                bm_ok += 1;
                            }
                        }
                    }
                    let hist_msg = match read_chromium_history(&dir.join("History"), 200) {
                        Ok((entries, h_skip)) => {
                            let h_cnt = entries.len();
                            for (url, title, ts) in entries {
                                self.storage.record_visit_async(url, title, ts);
                            }
                            format!("{h_cnt} history (skipped {h_skip})")
                        }
                        Err(e) => format!("history skipped: {e}"),
                    };
                    self.manager_status = format!(
                        "{}: imported {bm_ok} bookmarks (skipped {bm_skip}), {hist_msg}.",
                        browser.label()
                    );
                } else {
                    self.manager_status =
                        format!("{} profile not found on this machine.", browser.label());
                }
            }
        }
        self.refresh_manager_if_open();
    }

    unsafe fn handle_lifecycle_tick(&mut self) {
        let now = now_ms();
        if let Some(updated) = self.settings.take_if_ready(now, false) {
            self.storage.save_settings_async(updated);
        }

        if self.settings.current.suspend_background_tabs {
            let sys_mem = query_system_memory();
            if self.resource_mgr.should_evaluate(now, sys_mem.pressure) {
                let mut actions: Vec<(TabId, TabResourceAction)> = Vec::new();
                for tab in self.tabs.tabs() {
                    let act = self.resource_mgr.evaluate_tab(
                        tab,
                        now,
                        self.settings.current.performance_profile,
                        Some(self.settings.current.suspend_after_seconds),
                        self.settings.current.auto_discard_suspended_tabs,
                        sys_mem.pressure,
                        &self.settings.current.site_exclusions,
                    );
                    if matches!(act, TabResourceAction::Suspend | TabResourceAction::Discard) {
                        actions.push((tab.id, act));
                    }
                }
                for (id, act) in actions {
                    match act {
                        TabResourceAction::Suspend => self.suspend_tab_by_id(id),
                        TabResourceAction::Discard => self.discard_tab_by_id(id, false),
                        TabResourceAction::KeepRunning(_) => {}
                    }
                }
            }
        }
        if !self.bench_finished && self.bench.output_path.is_some() {
            let expected_loaded = self
                .tabs
                .tabs()
                .iter()
                .filter(|t| t.url != VELOCE_NEWTAB_URL)
                .count();
            let all_loaded = self.completed_nav_tabs.len() >= expected_loaded;
            let timed_out = self.startup_metrics.elapsed_ms() > 30_000.0;
            if all_loaded || timed_out {
                self.run_bench_orchestration();
            }
        }
    }

    unsafe fn run_bench_orchestration(&mut self) {
        self.bench_finished = true;
        let Some(out_path) = self.bench.output_path.clone() else {
            return;
        };

        // 1. Tab switching benchmark
        let mut switch_latencies_ms = Vec::new();
        if self.bench.switch_tabs && self.tabs.tabs().len() > 1 {
            for i in 0..self.tabs.tabs().len() {
                let t0 = Instant::now();
                self.activate_tab(i);
                switch_latencies_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
            }
        }

        // 2. Sample loaded process tree before suspension/closure
        let wv_pids = self.webview.webview2_process_pids();
        let loaded_metrics = self.cpu_sampler.sample(&wv_pids);

        // 3. Optional background suspension test
        let mut suspended_count = 0usize;
        if let Some(_wait_ms) = self.bench.suspend_wait_ms {
            let bg_ids: Vec<TabId> = self
                .tabs
                .tabs()
                .iter()
                .filter(|t| t.state == TabLifecycleState::Background)
                .map(|t| t.id)
                .collect();
            for id in bg_ids {
                if self.webview.try_suspend(id) {
                    if let Some(t) = self.tabs.get_mut(id) {
                        t.state = TabLifecycleState::Suspended;
                    }
                    suspended_count += 1;
                }
            }
        }

        // 4. Optional sequential tab open/close cycle test
        let mut close_cycle_ms = 0.0f64;
        if self.bench.close_cycles > 0 {
            let t0 = Instant::now();
            for _ in 0..self.bench.close_cycles {
                self.open_new_tab(VELOCE_NEWTAB_URL.to_string(), false);
                if let Some(idx) = self.tabs.active_index() {
                    self.close_tab_at(idx);
                }
            }
            close_cycle_ms = t0.elapsed().as_secs_f64() * 1000.0;
            std::thread::sleep(std::time::Duration::from_millis(1500));
        }

        let after_metrics = self
            .cpu_sampler
            .sample(&self.webview.webview2_process_pids());
        let shield_m = self.shield.metrics();
        let median_switch = if switch_latencies_ms.is_empty() {
            0.0
        } else {
            switch_latencies_ms.sort_by(|a, b| a.total_cmp(b));
            switch_latencies_ms[switch_latencies_ms.len() / 2]
        };

        let report = serde_json::json!({
            "total_tabs": self.tabs.tabs().len(),
            "tabs_completed_nav": self.completed_nav_tabs.len(),
            "first_visible_window_ms": self.startup_metrics.first_visible_window_ms,
            "first_responsive_ui_ms": self.startup_metrics.first_responsive_ui_ms,
            "webview_env_ready_ms": self.startup_metrics.webview_env_ready_ms,
            "first_navigation_complete_ms": self.startup_metrics.first_navigation_complete_ms,
            "first_usable_page_ms": self.startup_metrics.first_usable_page_ms,
            "loaded_process_count": loaded_metrics.process_count,
            "loaded_working_set_mb": (loaded_metrics.total_working_set_bytes as f64) / (1024.0 * 1024.0),
            "loaded_private_mb": (loaded_metrics.total_private_bytes as f64) / (1024.0 * 1024.0),
            "loaded_cpu_percent": loaded_metrics.cpu_percent,
            "tab_switch_median_ms": median_switch,
            "suspended_tabs": suspended_count,
            "close_cycles": self.bench.close_cycles,
            "close_cycle_total_ms": close_cycle_ms,
            "after_working_set_mb": (after_metrics.total_working_set_bytes as f64) / (1024.0 * 1024.0),
            "after_private_mb": (after_metrics.total_private_bytes as f64) / (1024.0 * 1024.0),
            "shield_mode": self.settings.current.shield.mode.label(),
            "shield_checked": shield_m.total_checked,
            "shield_blocked_ads": shield_m.total_blocked_ads,
            "shield_blocked_trackers": shield_m.total_blocked_trackers,
            "shield_avg_match_us": shield_m.avg_match_us(),
        });
        if let Some(parent) = out_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let _ = std::fs::write(
            &out_path,
            serde_json::to_string_pretty(&report).unwrap_or_default(),
        );

        if self.bench.exit_after_load {
            let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                self.hwnd,
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn run_browser(
    profile: ProfilePaths,
    storage: StorageHandle,
    initial_settings: BrowserSettings,
    initial_session: SessionSnapshot,
    startup_metrics: StartupMetrics,
    initial_urls: Vec<String>,
    bench: BenchConfig,
    unclean_previous: bool,
) -> windows::core::Result<()> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceBrowserMainWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hIcon: crate::core::branding::load_brand_icon(32),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let restore_after_crash = unclean_previous
            && !profile.is_private
            && !initial_session.tabs.is_empty()
            && initial_urls.is_empty()
            && bench.output_path.is_none()
            && initial_settings.startup_behavior != StartupBehavior::RestoreSession
            && MessageBoxW(
                None,
                w!("Veloce Browser did not shut down cleanly.\n\nRestore your previous session?"),
                w!("Veloce Browser — Crash Recovery"),
                MB_YESNO | MB_ICONQUESTION,
            ) == IDYES;

        let should_restore_session = !profile.is_private
            && !initial_session.tabs.is_empty()
            && (restore_after_crash
                || initial_settings.startup_behavior == StartupBehavior::RestoreSession);

        let (win_x, win_y, win_w, win_h) = if should_restore_session {
            restore_window_bounds_from_session(&initial_session)
        } else {
            (CW_USEDEFAULT, CW_USEDEFAULT, 1280, 820)
        };

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Browser"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            win_x,
            win_y,
            win_w,
            win_h,
            None,
            None,
            hinstance,
            None,
        )?;
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
        );

        let dpi = GetDpiForWindow(hwnd).max(96);
        crate::core::branding::apply_window_icons(hwnd, dpi);
        let font_dp = initial_settings.density.font_size_dp();
        let font = BrowserApp::create_font(dpi, font_dp);
        let palette = ThemeManager::resolve_for_settings(
            initial_settings.theme_mode,
            initial_settings.light_variant,
            initial_settings.theme_preset,
            initial_settings.custom_theme_id.as_deref(),
            &initial_settings.custom_themes,
            initial_settings.accent_rgb,
            profile.is_private,
        );

        let mut omnibox = Omnibox::create(hwnd, font)?;
        omnibox.update_theme(&palette);
        omnibox.set_placeholder(&format!(
            "Search {} or enter address...",
            initial_settings.search_engine.label()
        ));
        let omnibox_popup = OmniboxPopup::create(hwnd, palette, dpi).ok();
        let d2d = D2dRenderer::new().ok();
        let motion = MotionState::new(initial_settings.sidebar_width as f32);

        let mut find_bar = FindBar::create(hwnd, font)?;
        find_bar.update_theme(&palette);
        let mut ntp_search = NtpSearchInput::create(hwnd, dpi)?;
        ntp_search.sync_palette(&palette);

        let mut tabs = TabManager::new();
        let now = now_ms();

        if !initial_urls.is_empty() {
            for (i, u) in initial_urls.iter().enumerate() {
                let activate = i == 0;
                tabs.open_tab(u.clone(), activate, now);
            }
        } else if should_restore_session {
            tabs.restore_workspaces_and_groups(
                initial_session.workspaces.clone(),
                initial_session.groups.clone(),
                initial_session.active_workspace_id,
            );
            for (i, st) in initial_session.tabs.iter().enumerate() {
                let activate = i == initial_session.active_index;
                let id = tabs.open_tab(st.url.clone(), activate, now);
                if let Some(t) = tabs.get_mut(id) {
                    t.pinned = st.pinned;
                    t.workspace_id = st.workspace_id;
                    t.group_id = st.group_id;
                    if !st.title.is_empty() {
                        t.title = st.title.clone();
                    }
                }
            }
        } else if !profile.is_private {
            if !initial_settings.onboarding_completed && bench.output_path.is_none() {
                let id = tabs.open_tab("veloce://welcome".to_string(), true, now);
                if let Some(t) = tabs.get_mut(id) {
                    t.title = "Welcome to Veloce".to_string();
                }
            } else {
                match initial_settings.startup_behavior {
                    StartupBehavior::Homepage => {
                        tabs.open_tab(initial_settings.homepage.clone(), true, now);
                    }
                    _ => {
                        let id = tabs.open_tab(VELOCE_NEWTAB_URL.to_string(), true, now);
                        if let Some(t) = tabs.get_mut(id) {
                            t.title = "New Tab".to_string();
                        }
                    }
                }
            }
        } else {
            let id = tabs.open_tab(VELOCE_NEWTAB_URL.to_string(), true, now);
            if let Some(t) = tabs.get_mut(id) {
                t.title = "Private Tab".to_string();
            }
        }

        let bookmarks_cache = Vec::new();
        let frequent_cache = Vec::new();

        let dl_dir = initial_settings.download_dir.as_ref().map(PathBuf::from);
        let mut initial_settings = initial_settings;
        if let Some(m) = bench.shield_mode {
            initial_settings.shield.mode = m;
        }
        let shield = ShieldEngine::new_arc(initial_settings.shield.clone());
        {
            let hwnd_raw = hwnd.0 as isize;
            let auto_upd = initial_settings.shield.auto_update_lists;
            std::thread::spawn(move || {
                let rules = {
                    let cached = load_cached_filter_rules();
                    if !cached.is_empty() {
                        Some(cached)
                    } else if auto_upd {
                        fetch_default_filter_lists().ok()
                    } else {
                        None
                    }
                };
                if let Some(rules) = rules {
                    let ptr = Box::into_raw(Box::new(rules)) as usize;
                    let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
                        HWND(hwnd_raw as *mut core::ffi::c_void),
                        WM_APP_FILTER_RULES,
                        WPARAM(ptr),
                        LPARAM(0),
                    );
                }
            });
        }
        let permissions = Arc::new(RwLock::new(PermissionsManager::from_rules(
            &initial_settings.site_permissions,
        )));
        crate::engine::webview2::seed_next_download_id(storage.max_download_id().saturating_add(1));
        let webview = WebView2Host::new(
            hwnd,
            profile.is_private,
            dl_dir,
            profile.database_path.clone(),
            Arc::clone(&shield),
            Arc::clone(&permissions),
        );
        let mut webview = webview;
        webview.set_preferred_color_scheme(initial_settings.theme_mode);
        webview.set_search_engine(initial_settings.search_engine);
        webview.set_download_options(
            initial_settings.download_dir.as_deref(),
            initial_settings.ask_where_to_save,
        );
        let _ = webview.init_environment(&profile.webview_user_data_dir);

        let profile_registry = ProfileRegistry::default();

        let chrome_layout = ChromeLayout::compute(
            1280,
            820,
            dpi,
            &tabs,
            &initial_settings,
            &bookmarks_cache,
            0,
            false,
            profile.is_private,
        );

        let app = Box::new(BrowserApp {
            hwnd,
            last_font_dp: font_dp,
            profile,
            profile_registry,
            storage,
            settings: DebouncedSettings::new(initial_settings, 400),
            palette,
            tabs,
            resource_mgr: ResourceManager::new(),
            favicons: FaviconCache::new(),
            wallpaper: WallpaperCache::default(),
            bookmarks_cache,
            frequent_cache,
            downloads: DownloadManager::new(),
            download_popup: DownloadPopupWindow::create(hwnd, palette, dpi).ok(),
            dl_anim_timer_active: false,
            dl_start_anim_at: None,
            dl_complete_anim_at: None,
            dl_indeterminate_phase: 0.0,
            muted_tabs: std::collections::HashSet::new(),
            webview,
            shield,
            permissions,
            omnibox,
            omnibox_popup,
            palette_win: None,
            profile_popup: None,
            split_view: None,
            omnibox_suggest_gen: 0,
            omnibox_online_cache: (String::new(), Vec::new()),
            ntp_search,
            find_bar,
            chrome_layout,
            new_tab_layout: None,
            internal_state: InternalPageState::default(),
            internal_search_focused: false,
            d2d,
            motion,
            anim_timer_active: false,
            is_maximized: false,
            settings_win: None,
            shield_win: None,
            menu_win: None,
            tooltip_win: TooltipWindow::new(hwnd, palette, dpi).ok(),
            task_manager: None,
            manager_win: None,
            manager_tab: ManagerTab::Bookmarks,
            manager_query: String::new(),
            manager_status: String::new(),
            cpu_sampler: CpuSampler::new(),
            hover: ChromeHit::None,
            pressed_hit: None,
            mouse_tracking: false,
            focused_hit: None,
            selection_generation: 0,
            pending_suspend: HashSet::new(),
            bench,
            completed_nav_tabs: HashSet::new(),
            bench_finished: false,
            tab_scroll_offset: 0,
            dragging_tab: None,
            drag_tear_off_active: false,
            ntp_hover_shortcut: None,
            ntp_hover_frequent: None,
            ntp_search_focused: false,
            studio: CustomizationSession::default(),
            studio_hits: Vec::new(),
            ntp_recent_open: false,
            ntp_customize_open: false,
            ntp_scroll: 0,
            ntp_drag_shortcut: None,
            ntp_drag_moved: false,
            ntp_last_removed: None,
            resizing_sidebar: false,
            fullscreen: false,
            browser_fullscreen: false,
            web_fullscreen: false,
            saved_placement: WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            },
            saved_style: 0,
            dpi,
            font,
            startup_metrics,
        });

        app.apply_dwm_theme();
        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize);

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BrowserApp;
        if !ptr.is_null() {
            (*ptr).relayout();
            (*ptr).sync_omnibox_and_title();
        }

        let _ = SetTimer(hwnd, TIMER_LIFECYCLE, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);
        let _ = windows::Win32::UI::WindowsAndMessaging::PostMessageW(
            hwnd,
            WM_APP_POST_INIT,
            WPARAM(0),
            LPARAM(0),
        );

        if !ptr.is_null() {
            (*ptr).startup_metrics.first_visible_window_ms =
                Some((*ptr).startup_metrics.elapsed_ms());
        }

        let mut msg = Default::default();
        while windows::Win32::UI::WindowsAndMessaging::GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = windows::Win32::UI::WindowsAndMessaging::TranslateMessage(&msg);
            windows::Win32::UI::WindowsAndMessaging::DispatchMessageW(&msg);
        }
        Ok(())
    }
}

unsafe extern "system" fn wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_CREATE {
        return LRESULT(0);
    }

    if msg == WM_NCCALCSIZE && wparam.0 != 0 {
        let params = &mut *(lparam.0 as *mut NCCALCSIZE_PARAMS);
        let ptr_fs = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const BrowserApp;
        let in_fs = !ptr_fs.is_null() && (*ptr_fs).fullscreen;
        if !in_fs && IsZoomed(hwnd).as_bool() {
            let hmon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
            let mut mi = MONITORINFO {
                cbSize: std::mem::size_of::<MONITORINFO>() as u32,
                ..Default::default()
            };
            if GetMonitorInfoW(hmon, &mut mi).as_bool() {
                params.rgrc[0] = mi.rcWork;
            }
        }
        return LRESULT(0);
    }

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BrowserApp;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_NCHITTEST => {
            if app.fullscreen {
                return LRESULT(HTCLIENT as isize);
            }
            let sx = (lparam.0 & 0xFFFF) as i16 as i32;
            let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            let mut wr = RECT::default();
            let _ = GetWindowRect(hwnd, &mut wr);
            let border = scale_px(6, app.dpi);
            if !IsZoomed(hwnd).as_bool() {
                let left = sx < wr.left + border;
                let right = sx >= wr.right - border;
                let top = sy < wr.top + border;
                let bottom = sy >= wr.bottom - border;
                if top && left {
                    return LRESULT(HTTOPLEFT as isize);
                }
                if top && right {
                    return LRESULT(HTTOPRIGHT as isize);
                }
                if bottom && left {
                    return LRESULT(HTBOTTOMLEFT as isize);
                }
                if bottom && right {
                    return LRESULT(HTBOTTOMRIGHT as isize);
                }
                if left {
                    return LRESULT(HTLEFT as isize);
                }
                if right {
                    return LRESULT(HTRIGHT as isize);
                }
                if top {
                    return LRESULT(HTTOP as isize);
                }
                if bottom {
                    return LRESULT(HTBOTTOM as isize);
                }
            }
            let mut pt = POINT { x: sx, y: sy };
            let _ = ScreenToClient(hwnd, &mut pt);
            if app.chrome_layout.is_caption_drag(pt.x, pt.y) {
                return LRESULT(HTCAPTION as isize);
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_SIZE => {
            app.is_maximized = IsZoomed(hwnd).as_bool();
            if wparam.0 == SIZE_MINIMIZED as usize {
                app.stop_anim_timer();
                return LRESULT(0);
            }
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;
            if let Some(ref mut d2d) = app.d2d {
                d2d.resize(w, h);
            }
            app.relayout();
            LRESULT(0)
        }
        WM_PAINT => {
            if app.startup_metrics.first_responsive_ui_ms.is_none() {
                app.startup_metrics.first_responsive_ui_ms = Some(app.startup_metrics.elapsed_ms());
            }
            let mut ps = PAINTSTRUCT::default();
            let _ = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1) as u32;
            let h = (rc.bottom - rc.top).max(1) as u32;
            let now = Instant::now();
            app.motion.record_frame_and_prune(now);

            let shield_active = app.settings.current.shield.mode != ShieldMode::Off
                && app
                    .tabs
                    .active_tab()
                    .and_then(|t| extract_host_str(&t.url))
                    .map(|host| !app.settings.current.shield.is_site_disabled(&host))
                    .unwrap_or(true);
            let st_time = windows::Win32::System::SystemInformation::GetLocalTime();
            let _clock_str = format!("{:02}:{:02}", st_time.wHour, st_time.wMinute);

            let dl_visual = app.compute_download_toolbar_visual(now);
            let active_internal = app.active_internal_page();
            if let Some(ref mut d2d) = app.d2d {
                if d2d.begin_draw(hwnd, w, h) {
                    paint_chrome_d2d(
                        d2d,
                        &app.chrome_layout,
                        &app.tabs,
                        &app.settings.current,
                        &app.bookmarks_cache,
                        &app.favicons,
                        app.hover,
                        app.pressed_hit,
                        app.focused_hit,
                        &app.palette,
                        app.profile.is_private,
                        &app.profile.name,
                        shield_active,
                        app.is_maximized,
                        &app.motion,
                        dl_visual,
                        now,
                    );
                    if let Some(ref ntp) = app.new_tab_layout {
                        let undo_msg = app
                            .ntp_last_removed
                            .as_ref()
                            .map(|(_, s)| format!("Removed \"{}\"  |  Undo", s.title));
                        let ntp_settings = if app.studio.active {
                            &app.studio.draft.new_tab
                        } else {
                            &app.settings.current.new_tab
                        };
                        paint_new_tab_d2d(
                            d2d,
                            ntp,
                            app.dpi,
                            ntp_settings,
                            app.tabs.workspaces(),
                            app.tabs.active_workspace_id(),
                            &app.palette,
                            &mut app.wallpaper,
                            &app.favicons,
                            app.profile.is_private,
                            &app.motion,
                            now,
                            app.ntp_hover_shortcut,
                            app.ntp_search_focused,
                            app.ntp_recent_open,
                            app.ntp_customize_open,
                            undo_msg.as_deref(),
                        );
                        app.studio_hits.clear();
                        if app.studio.active {
                            paint_customization_studio(
                                d2d,
                                ntp.area,
                                app.dpi,
                                &app.palette,
                                &mut app.studio,
                                &mut app.studio_hits,
                            );
                        }
                    } else if let Some(kind) = active_internal {
                        let area = RECT {
                            left: app.chrome_layout.sidebar_width,
                            top: app.chrome_layout.top_chrome_height,
                            right: w as i32,
                            bottom: h as i32,
                        };
                        let settings_snap = app.settings.current.clone();
                        let workspaces_snap = app.tabs.workspaces().to_vec();
                        paint_internal_page_d2d(
                            d2d,
                            kind,
                            area,
                            app.dpi,
                            &app.palette,
                            &settings_snap,
                            &workspaces_snap,
                            app.profile.is_private,
                            &mut app.internal_state,
                        );
                    }
                    d2d.end_draw();
                }
            }
            let _ = EndPaint(hwnd, &ps);
            if !app.motion.has_active(now) {
                app.stop_anim_timer();
            }
            LRESULT(0)
        }
        WM_CTLCOLOREDIT => {
            let edit_hwnd = HWND(lparam.0 as *mut core::ffi::c_void);
            if edit_hwnd == app.omnibox.hwnd() {
                return app.omnibox.handle_ctlcolor(
                    windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut core::ffi::c_void),
                    &app.palette,
                );
            }
            if edit_hwnd == app.find_bar.hwnd() {
                return app.find_bar.handle_ctlcolor(
                    windows::Win32::Graphics::Gdi::HDC(wparam.0 as *mut core::ffi::c_void),
                    &app.palette,
                );
            }
            if edit_hwnd == app.ntp_search.hwnd() {
                return app
                    .ntp_search
                    .handle_ctlcolor(windows::Win32::Graphics::Gdi::HDC(
                        wparam.0 as *mut core::ffi::c_void,
                    ));
            }
            if let Some(ref ntp) = app.new_tab_layout {
                if ntp.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    app.ntp_scroll = (app.ntp_scroll - delta / 3).clamp(0, ntp.max_scroll);
                    app.relayout();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_COMMAND => {
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            let ctrl = HWND(lparam.0 as *mut core::ffi::c_void);
            if ctrl == app.find_bar.hwnd()
                && code == windows::Win32::UI::WindowsAndMessaging::EN_CHANGE
            {
                let q = app.find_bar.get_query();
                if q.is_empty() {
                    app.find_bar.last_found = None;
                    let _ = InvalidateRect(hwnd, None, false);
                } else if let Some(t) = app.tabs.active_tab() {
                    app.webview.find_in_page(t.id, &q, false);
                }
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            if !app.mouse_tracking {
                let mut tme = TRACKMOUSEEVENT {
                    cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                if TrackMouseEvent(&mut tme).is_ok() {
                    app.mouse_tracking = true;
                }
            }

            match app.find_bar.hit_test(x, y) {
                FindHit::Prev => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, true);
                    }
                    return LRESULT(0);
                }
                FindHit::Next => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, false);
                    }
                    return LRESULT(0);
                }
                FindHit::Close => {
                    app.find_bar.hide();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.focus_webview(t.id);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                FindHit::None => {}
            }

            if app.resizing_sidebar {
                app.settings.current.sidebar_width = (x * 96 / app.dpi as i32).clamp(160, 400);
                app.relayout();
                return LRESULT(0);
            }

            if let Some(from_idx) = app.dragging_tab {
                let tear_off =
                    is_drag_tear_off_point(&app.chrome_layout, x, y) && app.tabs.tabs().len() > 1;
                if tear_off != app.drag_tear_off_active {
                    app.drag_tear_off_active = tear_off;
                    if let Ok(cur) =
                        LoadCursorW(None, if tear_off { IDC_SIZEALL } else { IDC_ARROW })
                    {
                        let _ = SetCursor(cur);
                    }
                }
                if !tear_off {
                    // Dragging onto a group header assigns the tab to that group.
                    let mut handled = false;
                    for &(gid, gr) in &app.chrome_layout.group_headers {
                        if pt_in_rect(gr, x, y) {
                            if let Some(from_id) = app.tabs.tabs().get(from_idx).map(|t| t.id) {
                                if app.tabs.tabs().get(from_idx).and_then(|t| t.group_id)
                                    != Some(gid)
                                {
                                    app.tabs.move_tab_to_group(from_id, Some(gid));
                                    app.relayout();
                                }
                            }
                            handled = true;
                            break;
                        }
                    }
                    if !handled {
                        for &(tab_idx, tr, _) in &app.chrome_layout.tab_entries {
                            if pt_in_rect(tr, x, y) && tab_idx != from_idx {
                                let target_group =
                                    app.tabs.tabs().get(tab_idx).and_then(|t| t.group_id);
                                let from_id = app.tabs.tabs().get(from_idx).map(|t| t.id);
                                if app.tabs.reorder_tab(from_idx, tab_idx) {
                                    if let Some(fid) = from_id {
                                        app.tabs.move_tab_to_group(fid, target_group);
                                    }
                                    app.dragging_tab = Some(tab_idx);
                                    app.relayout();
                                }
                                break;
                            }
                        }
                    }
                }
            } else if let Some(from_idx) = app.ntp_drag_shortcut {
                if let Some(to_idx) = app
                    .new_tab_layout
                    .as_ref()
                    .and_then(|ntp| ntp.shortcut_index_at(x, y))
                {
                    if to_idx != from_idx
                        && to_idx < app.settings.current.new_tab.shortcuts.len()
                        && from_idx < app.settings.current.new_tab.shortcuts.len()
                    {
                        let item = app.settings.current.new_tab.shortcuts.remove(from_idx);
                        app.settings.current.new_tab.shortcuts.insert(to_idx, item);
                        app.ntp_drag_shortcut = Some(to_idx);
                        app.ntp_drag_moved = true;
                        app.relayout();
                    }
                }
            } else {
                let new_sc_hov = app
                    .new_tab_layout
                    .as_ref()
                    .and_then(|ntp| ntp.shortcut_index_at(x, y));
                if new_sc_hov != app.ntp_hover_shortcut {
                    app.ntp_hover_shortcut = new_sc_hov;
                    app.motion.trigger_ntp_hover(
                        new_sc_hov.is_some(),
                        app.settings.current.motion_intensity,
                        Instant::now(),
                    );
                    app.ensure_anim_timer();
                    let _ = InvalidateRect(hwnd, None, false);
                }
                let hit = app.chrome_layout.hit_test(x, y);
                if hit != app.hover {
                    let was_tab = matches!(app.hover, ChromeHit::Tab(_) | ChromeHit::TabClose(_));
                    let is_tab = matches!(hit, ChromeHit::Tab(_) | ChromeHit::TabClose(_));
                    app.hover = hit;
                    let now_inst = Instant::now();
                    if is_tab || was_tab {
                        app.motion.trigger_tab_hover(
                            is_tab,
                            app.settings.current.motion_intensity,
                            now_inst,
                        );
                    }
                    app.motion.trigger_hover(
                        hit != ChromeHit::None && !is_tab,
                        app.settings.current.motion_intensity,
                        now_inst,
                    );
                    app.ensure_anim_timer();
                    app.invalidate_chrome_only();
                    app.schedule_or_hide_tooltip(hit);
                }
            }
            LRESULT(0)
        }
        WM_MOUSELEAVE => {
            app.hide_tooltip();
            app.mouse_tracking = false;
            if app.ntp_hover_shortcut.is_some() || app.ntp_hover_frequent.is_some() {
                app.ntp_hover_shortcut = None;
                app.ntp_hover_frequent = None;
                app.motion.trigger_ntp_hover(
                    false,
                    app.settings.current.motion_intensity,
                    Instant::now(),
                );
                app.ensure_anim_timer();
                let _ = InvalidateRect(hwnd, None, false);
            }
            if app.hover != ChromeHit::None || app.pressed_hit.is_some() {
                app.hover = ChromeHit::None;
                app.pressed_hit = None;
                let now_inst = Instant::now();
                app.motion
                    .trigger_hover(false, app.settings.current.motion_intensity, now_inst);
                app.motion.trigger_tab_hover(
                    false,
                    app.settings.current.motion_intensity,
                    now_inst,
                );
                app.motion
                    .trigger_press(false, app.settings.current.motion_intensity, now_inst);
                app.ensure_anim_timer();
                app.invalidate_chrome_only();
            }
            LRESULT(0)
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => {
            app.dragging_tab = None;
            app.drag_tear_off_active = false;
            app.ntp_drag_shortcut = None;
            app.ntp_drag_moved = false;
            app.resizing_sidebar = false;
            if app.pressed_hit.is_some() {
                app.pressed_hit = None;
                app.motion.trigger_press(
                    false,
                    app.settings.current.motion_intensity,
                    Instant::now(),
                );
                app.invalidate_chrome_only();
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            app.hide_tooltip();
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            match app.find_bar.hit_test(x, y) {
                FindHit::Prev => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, true);
                    }
                    return LRESULT(0);
                }
                FindHit::Next => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, false);
                    }
                    return LRESULT(0);
                }
                FindHit::Close => {
                    app.find_bar.hide();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.focus_webview(t.id);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                FindHit::None => {}
            }

            if app.chrome_layout.hit_test(x, y) != ChromeHit::Downloads {
                if let Some(ref dp) = app.download_popup {
                    if dp.is_visible() {
                        dp.hide();
                    }
                }
            }
            if app.active_internal_page().is_some() {
                if let Some(act) = hit_test_internal_page(&app.internal_state, x, y) {
                    app.handle_internal_action(act);
                    return LRESULT(0);
                }
                app.internal_search_focused = false;
            }

            if app.studio.active && pt_in_rect(app.studio.panel_rect, x, y) {
                for (r, act) in app.studio_hits.clone().into_iter().rev() {
                    if pt_in_rect(r, x, y) {
                        app.handle_studio_action(act);
                        return LRESULT(0);
                    }
                }
                // Eat clicks inside the panel so underlying NTP controls are never triggered.
                return LRESULT(0);
            }
            if let Some(ref ntp) = app.new_tab_layout {
                match ntp.hit_test(x, y) {
                    NewTabHit::FocusSearch => {
                        app.ntp_recent_open = false;
                        app.ntp_customize_open = false;
                        app.ntp_search.focus();
                        return LRESULT(0);
                    }
                    NewTabHit::SubmitSearch => {
                        let q = app.ntp_search.get_text();
                        if !q.trim().is_empty() {
                            let target =
                                resolve_omnibox_input(q.trim(), app.settings.current.search_engine);
                            if let NavigationTarget::Url(u)
                            | NavigationTarget::Search { url: u, .. } = target
                            {
                                app.ntp_search.clear();
                                app.navigate_active_tab(u);
                            }
                        }
                        return LRESULT(0);
                    }
                    NewTabHit::ShortcutMenu(idx) => {
                        app.show_ntp_shortcut_menu(idx, x, y);
                        return LRESULT(0);
                    }
                    NewTabHit::UndoRemove => {
                        if app.ntp_last_removed.is_some() {
                            app.undo_remove_ntp_shortcut();
                            return LRESULT(0);
                        }
                    }
                    NewTabHit::HideRecent(url) => {
                        app.hide_frequent_site(&url);
                        return LRESULT(0);
                    }
                    NewTabHit::OpenFullHistory => {
                        app.ntp_recent_open = false;
                        app.open_or_switch_manager(ManagerTab::History);
                        return LRESULT(0);
                    }
                    NewTabHit::OpenUrl(url) => {
                        if ntp.shortcut_index_at(x, y).is_some() {
                            let sc_idx = ntp.shortcut_index_at(x, y).unwrap();
                            app.ntp_drag_shortcut = Some(sc_idx);
                            app.ntp_drag_moved = false;
                            SetCapture(hwnd);
                            return LRESULT(0);
                        }
                        app.ntp_recent_open = false;
                        app.navigate_active_tab(url);
                        return LRESULT(0);
                    }
                    NewTabHit::SwitchWorkspace(ws_id) => {
                        if app.tabs.switch_workspace(ws_id, now_ms()).is_some() {
                            if let Some(idx) = app.tabs.active_index() {
                                app.activate_tab(idx);
                            }
                        }
                        return LRESULT(0);
                    }
                    NewTabHit::ToggleRecent => {
                        app.ntp_recent_open = !app.ntp_recent_open;
                        app.ntp_customize_open = false;
                        app.relayout();
                        return LRESULT(0);
                    }
                    NewTabHit::ToggleCustomize => {
                        app.ntp_customize_open = false;
                        app.ntp_recent_open = false;
                        if app.studio.active {
                            app.studio.cancel();
                            app.refresh_live_preview();
                        } else {
                            app.studio.open(&app.settings.current);
                        }
                        app.relayout();
                        return LRESULT(0);
                    }
                    NewTabHit::Custom(cmd) => {
                        match cmd {
                            NtpCustomCmd::BgChampagne => {
                                app.settings.current.new_tab.wallpaper_path =
                                    Some("builtin:champagne".to_string());
                                app.settings.current.new_tab.wallpaper_dim = 0.0;
                            }
                            NtpCustomCmd::BgDimmed => {
                                app.settings.current.new_tab.wallpaper_path =
                                    Some("builtin:champagne".to_string());
                                app.settings.current.new_tab.wallpaper_dim = 0.45;
                            }
                            NtpCustomCmd::BgSolid => {
                                app.settings.current.new_tab.wallpaper_path = None;
                                app.settings.current.new_tab.wallpaper_dim = 0.0;
                            }
                            NtpCustomCmd::BgCustom => {
                                app.handle_internal_action(InternalHitAction::ChooseWallpaper);
                                return LRESULT(0);
                            }
                            NtpCustomCmd::BgReset => {
                                app.settings.current.new_tab.wallpaper_path =
                                    Some("builtin:champagne".to_string());
                                app.settings.current.new_tab.wallpaper_dim = 0.0;
                                app.settings.current.new_tab.show_clock = true;
                                app.settings.current.new_tab.show_date = true;
                                app.settings.current.new_tab.show_shortcuts = true;
                                app.settings.current.new_tab.show_recent = true;
                            }
                            NtpCustomCmd::ToggleClock => {
                                app.settings.current.new_tab.show_clock =
                                    !app.settings.current.new_tab.show_clock;
                            }
                            NtpCustomCmd::ToggleDate => {
                                app.settings.current.new_tab.show_date =
                                    !app.settings.current.new_tab.show_date;
                            }
                            NtpCustomCmd::ToggleClock24h => {
                                app.settings.current.new_tab.clock_24h =
                                    !app.settings.current.new_tab.clock_24h;
                            }
                            NtpCustomCmd::ToggleShortcuts => {
                                app.settings.current.new_tab.show_shortcuts =
                                    !app.settings.current.new_tab.show_shortcuts;
                            }
                            NtpCustomCmd::ToggleRecent => {
                                app.settings.current.new_tab.show_recent =
                                    !app.settings.current.new_tab.show_recent;
                            }
                            NtpCustomCmd::CycleMotion => {
                                app.settings.current.motion_intensity =
                                    match app.settings.current.motion_intensity {
                                        crate::core::theme::MotionIntensity::Full => {
                                            crate::core::theme::MotionIntensity::Reduced
                                        }
                                        crate::core::theme::MotionIntensity::Reduced => {
                                            crate::core::theme::MotionIntensity::Off
                                        }
                                        crate::core::theme::MotionIntensity::Off => {
                                            crate::core::theme::MotionIntensity::Full
                                        }
                                    };
                            }
                            NtpCustomCmd::ClosePanel => {
                                app.ntp_customize_open = false;
                            }
                        }
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    NewTabHit::AddShortcut => {
                        app.add_ntp_shortcut();
                        return LRESULT(0);
                    }
                    NewTabHit::None => {
                        if app.ntp_recent_open || app.ntp_customize_open {
                            app.ntp_recent_open = false;
                            app.ntp_customize_open = false;
                            app.relayout();
                            return LRESULT(0);
                        }
                    }
                }
            }

            let chrome_hit = app.chrome_layout.hit_test(x, y);
            if chrome_hit != ChromeHit::None {
                app.pressed_hit = Some(chrome_hit);
                app.motion.trigger_press(
                    true,
                    app.settings.current.motion_intensity,
                    Instant::now(),
                );
                app.ensure_anim_timer();
                app.invalidate_chrome_only();
            }
            match chrome_hit {
                ChromeHit::SidebarResizeEdge => {
                    app.resizing_sidebar = true;
                    SetCapture(hwnd);
                }
                ChromeHit::SidebarToggleMode => {
                    app.settings.current.sidebar_mode = match app.settings.current.sidebar_mode {
                        SidebarMode::Expanded => SidebarMode::CompactIcons,
                        SidebarMode::CompactIcons => SidebarMode::Expanded,
                    };
                    app.apply_settings_change();
                }
                ChromeHit::WorkspacePill(ws_id) => {
                    if app.tabs.switch_workspace(ws_id, now_ms()).is_some() {
                        if let Some(idx) = app.tabs.active_index() {
                            app.activate_tab(idx);
                        }
                    }
                }
                ChromeHit::GroupHeader(gid) => {
                    app.tabs.toggle_group_collapsed(gid);
                    app.relayout();
                }
                ChromeHit::Tab(i) => {
                    app.dragging_tab = Some(i);
                    SetCapture(hwnd);
                    app.activate_tab(i);
                }
                ChromeHit::TabClose(i) => app.close_tab_at(i),
                ChromeHit::TabScrollPrev => {
                    app.tab_scroll_offset = app.tab_scroll_offset.saturating_sub(1);
                    app.relayout();
                }
                ChromeHit::TabScrollNext => {
                    app.tab_scroll_offset = app.tab_scroll_offset.saturating_add(1);
                    app.relayout();
                }
                ChromeHit::NewTab => app.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true),
                ChromeHit::Back => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.go_back(t.id);
                    }
                }
                ChromeHit::Forward => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.go_forward(t.id);
                    }
                }
                ChromeHit::ReloadOrStop => {
                    if let Some(t) = app.tabs.active_tab() {
                        if t.is_loading {
                            app.webview.stop(t.id);
                        } else {
                            app.webview.reload(t.id);
                        }
                    }
                }
                ChromeHit::Home => {
                    if app.tabs.active_tab().is_some() {
                        app.navigate_active_tab(VELOCE_NEWTAB_URL.to_string());
                    } else {
                        app.open_new_tab(VELOCE_NEWTAB_URL.to_string(), true);
                    }
                }
                ChromeHit::SiteInfo => app.show_site_info_menu(),
                ChromeHit::Shield => app.open_or_toggle_shield_panel(),
                ChromeHit::Bookmark => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.storage.toggle_bookmark_async(
                            t.url.clone(),
                            t.title.clone(),
                            now_epoch_s(),
                        );
                        if app.settings.current.show_bookmarks_bar {
                            app.bookmarks_cache = app.storage.list_bookmarks(10);
                            app.relayout();
                        }
                    }
                }
                ChromeHit::Downloads => app.toggle_download_popup(),
                ChromeHit::DevTools => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.open_devtools(t.id);
                    }
                }
                ChromeHit::TaskManager => app.open_or_focus_task_manager(),
                ChromeHit::Profile => {
                    if !app.profile.is_private {
                        app.show_profile_menu();
                    }
                }
                ChromeHit::Fullscreen => app.toggle_fullscreen(),
                ChromeHit::Settings => app.open_or_focus_settings(),
                ChromeHit::Menu => app.show_browser_menu(),
                ChromeHit::CaptionMinimize => {
                    let _ = ShowWindow(hwnd, SW_MINIMIZE);
                }
                ChromeHit::CaptionMaximize => {
                    let _ = ShowWindow(
                        hwnd,
                        if IsZoomed(hwnd).as_bool() {
                            SW_RESTORE
                        } else {
                            SW_MAXIMIZE
                        },
                    );
                }
                ChromeHit::CaptionClose => {
                    let _ = PostMessageW(hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                ChromeHit::BookmarkBarItem(idx) => {
                    if let Some(bm) = app.bookmarks_cache.get(idx) {
                        let url = bm.url.clone();
                        app.navigate_active_tab(url);
                    }
                }
                ChromeHit::None => {}
            }
            LRESULT(0)
        }
        WM_RBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            match app.find_bar.hit_test(x, y) {
                FindHit::Prev => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, true);
                    }
                    return LRESULT(0);
                }
                FindHit::Next => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, false);
                    }
                    return LRESULT(0);
                }
                FindHit::Close => {
                    app.find_bar.hide();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.focus_webview(t.id);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                FindHit::None => {}
            }
            if let Some(sc_idx) = app
                .new_tab_layout
                .as_ref()
                .and_then(|ntp| ntp.shortcut_index_at(x, y))
            {
                app.show_ntp_shortcut_menu(sc_idx, x, y);
                return LRESULT(0);
            }
            match app.chrome_layout.hit_test(x, y) {
                ChromeHit::Tab(i) | ChromeHit::TabClose(i) => {
                    app.show_tab_context_menu(i, x, y);
                }
                ChromeHit::GroupHeader(gid) => {
                    app.show_group_context_menu(gid, x, y);
                }
                _ => {}
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            if let Some(sc_idx) = app.ntp_drag_shortcut.take() {
                let _ = ReleaseCapture();
                let moved = app.ntp_drag_moved;
                app.ntp_drag_moved = false;
                if moved {
                    if !app.profile.is_private {
                        app.apply_settings_change();
                    }
                } else if let Some(sc) = app.settings.current.new_tab.shortcuts.get(sc_idx).cloned()
                {
                    app.navigate_active_tab(sc.url);
                }
                return LRESULT(0);
            }
            if app.dragging_tab.is_some() || app.resizing_sidebar {
                let _ = ReleaseCapture();
            }
            if let Some(drag_idx) = app.dragging_tab.take() {
                let tear_off = app.drag_tear_off_active;
                app.drag_tear_off_active = false;
                if let Ok(cur) = LoadCursorW(None, IDC_ARROW) {
                    let _ = SetCursor(cur);
                }
                if tear_off && app.tabs.tabs().len() > 1 {
                    if let Some(url) = app.tabs.tabs().get(drag_idx).map(|t| t.url.clone()) {
                        if app.profile.is_private {
                            app.spawn_browser_process(&["--private", "--url", &url]);
                        } else {
                            app.spawn_browser_process(&[
                                "--profile",
                                &app.profile.name,
                                "--url",
                                &url,
                            ]);
                        }
                        app.close_tab_at(drag_idx);
                    }
                }
            }
            if app.resizing_sidebar {
                app.resizing_sidebar = false;
                app.settings.mark_dirty(now_ms());
            }
            if app.pressed_hit.is_some() {
                app.pressed_hit = None;
                app.motion.trigger_press(
                    false,
                    app.settings.current.motion_intensity,
                    Instant::now(),
                );
                app.ensure_anim_timer();
                app.invalidate_chrome_only();
            }
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            match app.find_bar.hit_test(x, y) {
                FindHit::Prev => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, true);
                    }
                    return LRESULT(0);
                }
                FindHit::Next => {
                    let q = app.find_bar.get_query();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.find_in_page(t.id, &q, false);
                    }
                    return LRESULT(0);
                }
                FindHit::Close => {
                    app.find_bar.hide();
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.focus_webview(t.id);
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
                FindHit::None => {}
            }
            if let ChromeHit::Tab(i) | ChromeHit::TabClose(i) = app.chrome_layout.hit_test(x, y) {
                app.close_tab_at(i);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if app.studio.active {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                if pt_in_rect(app.studio.panel_rect, pt.x, pt.y) {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    let step = -delta / 3;
                    let max_s = app.studio.max_scroll.max(0);
                    app.studio.scroll = (app.studio.scroll + step).clamp(0, max_s);
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            if let Some(kind) = app.active_internal_page() {
                let step = match wparam.0 as u16 {
                    0x26 => Some(-48),  // VK_UP
                    0x28 => Some(48),   // VK_DOWN
                    0x21 => Some(-240), // VK_PRIOR (PageUp)
                    0x22 => Some(240),  // VK_NEXT (PageDown)
                    _ => None,
                };
                if let Some(delta) = step {
                    match kind {
                        InternalPageKind::Settings => {
                            app.internal_state.settings_scroll =
                                (app.internal_state.settings_scroll + delta).max(0);
                        }
                        InternalPageKind::Library(_) => {
                            app.internal_state.library_scroll =
                                (app.internal_state.library_scroll + delta).max(0);
                        }
                        InternalPageKind::Profiles | InternalPageKind::Welcome => {}
                        InternalPageKind::Performance => {
                            app.internal_state.perf_snapshot =
                                Some(app.build_task_manager_snapshot());
                        }
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            if app.handle_shortcut(wparam.0 as u16) {
                return LRESULT(0);
            }
            if let Some(ref ntp) = app.new_tab_layout {
                if ntp.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    app.ntp_scroll = (app.ntp_scroll - delta / 3).clamp(0, ntp.max_scroll);
                    app.relayout();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_CHAR => {
            if app.internal_search_focused {
                if app.studio.active {
                    let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                    let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                    let mut pt = POINT { x: sx, y: sy };
                    let _ = ScreenToClient(hwnd, &mut pt);
                    if pt_in_rect(app.studio.panel_rect, pt.x, pt.y) {
                        let delta = ((wparam.0 >> 16) as i16) as i32;
                        let step = -delta / 3;
                        let max_s = app.studio.max_scroll.max(0);
                        app.studio.scroll = (app.studio.scroll + step).clamp(0, max_s);
                        let _ = InvalidateRect(hwnd, None, false);
                        return LRESULT(0);
                    }
                }
                if let Some(kind) = app.active_internal_page() {
                    let ch = char::from_u32(wparam.0 as u32);
                    let target = match kind {
                        InternalPageKind::Settings => &mut app.internal_state.settings_search,
                        InternalPageKind::Library(_) => &mut app.internal_state.library_search,
                        InternalPageKind::Profiles
                        | InternalPageKind::Welcome
                        | InternalPageKind::Performance => &mut app.internal_state.library_search,
                    };
                    match wparam.0 as u32 {
                        0x08 => {
                            target.pop();
                        }
                        0x7F => {
                            // Ctrl+Backspace clears search
                            target.clear();
                        }
                        0x16 => {
                            // Ctrl+V paste from clipboard text
                            if let Ok(text) = read_clipboard_text(hwnd) {
                                target.push_str(&text);
                            }
                        }
                        0x1B => {
                            target.clear();
                            app.internal_search_focused = false;
                        }
                        _ => {
                            if let Some(c) = ch {
                                if !c.is_control() {
                                    target.push(c);
                                }
                            }
                        }
                    }
                    if matches!(kind, InternalPageKind::Library(_)) {
                        app.internal_state.library_scroll = 0;
                        app.refresh_internal_data();
                    }
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            if let Some(ref ntp) = app.new_tab_layout {
                if ntp.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    app.ntp_scroll = (app.ntp_scroll - delta / 3).clamp(0, ntp.max_scroll);
                    app.relayout();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        windows::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL => {
            if GetKeyState(VK_CONTROL.0 as i32) < 0 {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                if let Some(t) = app.tabs.active_tab() {
                    let z = app.webview.get_zoom(t.id) + if delta > 0 { 0.1 } else { -0.1 };
                    app.webview.set_zoom(t.id, z);
                }
                return LRESULT(0);
            }
            if app.chrome_layout.sidebar_width > 0 {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                if pt.x >= 0 && pt.x < app.chrome_layout.sidebar_width {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    let max_off = app.tabs.tabs().len().saturating_sub(1);
                    if delta < 0 && app.chrome_layout.overflow_active {
                        app.tab_scroll_offset = (app.tab_scroll_offset + 1).min(max_off);
                    } else if delta > 0 {
                        app.tab_scroll_offset = app.tab_scroll_offset.saturating_sub(1);
                    }
                    app.relayout();
                    return LRESULT(0);
                }
            }
            if app.studio.active {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                if pt_in_rect(app.studio.panel_rect, pt.x, pt.y) {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    let step = -delta / 3;
                    let max_s = app.studio.max_scroll.max(0);
                    app.studio.scroll = (app.studio.scroll + step).clamp(0, max_s);
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            if let Some(kind) = app.active_internal_page() {
                let delta = ((wparam.0 >> 16) as i16) as i32;
                let step = -delta / 3;
                match kind {
                    InternalPageKind::Settings => {
                        let max_s = app.internal_state.settings_max_scroll.max(0);
                        app.internal_state.settings_scroll =
                            (app.internal_state.settings_scroll + step).clamp(0, max_s);
                    }
                    InternalPageKind::Library(_) => {
                        let max_s = app.internal_state.library_max_scroll.max(0);
                        app.internal_state.library_scroll =
                            (app.internal_state.library_scroll + step).clamp(0, max_s);
                    }
                    InternalPageKind::Profiles
                    | InternalPageKind::Welcome
                    | InternalPageKind::Performance => {}
                }
                let _ = InvalidateRect(hwnd, None, false);
                return LRESULT(0);
            }
            if let Some(ref ntp) = app.new_tab_layout {
                if ntp.max_scroll > 0 {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    app.ntp_scroll = (app.ntp_scroll - delta / 3).clamp(0, ntp.max_scroll);
                    app.relayout();
                    return LRESULT(0);
                }
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            app.dpi = new_dpi.max(96);
            crate::core::branding::apply_window_icons(hwnd, app.dpi);
            let old_font = app.font;
            app.font =
                BrowserApp::create_font(app.dpi, app.settings.current.density.font_size_dp());
            app.omnibox.set_font(app.font);
            app.ntp_search.update_dpi(app.dpi);
            app.find_bar.set_font(app.font);
            let _ = DeleteObject(old_font);
            if let Some(ref mut d2d) = app.d2d {
                d2d.invalidate_target();
            }

            let suggested = &*(lparam.0 as *const RECT);
            let _ = SetWindowPos(
                hwnd,
                HWND_TOP,
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER,
            );
            app.relayout();
            LRESULT(0)
        }
        WM_SETTINGCHANGE => {
            app.palette = ThemeManager::resolve_for_settings(
                app.settings.current.theme_mode,
                app.settings.current.light_variant,
                app.settings.current.theme_preset,
                app.settings.current.custom_theme_id.as_deref(),
                &app.settings.current.custom_themes,
                app.settings.current.accent_rgb,
                app.profile.is_private,
            );
            app.apply_dwm_theme();
            app.omnibox.update_theme(&app.palette);
            app.ntp_search.sync_palette(&app.palette);
            app.find_bar.update_theme(&app.palette);
            app.webview
                .set_preferred_color_scheme(app.settings.current.theme_mode);
            if let Some(ref sw) = app.settings_win {
                sw.sync(
                    app.settings.current.clone(),
                    app.tabs.workspaces().to_vec(),
                    app.palette,
                );
            }
            if app.task_manager.is_some() {
                let snap = app.build_task_manager_snapshot();
                if let Some(ref tm) = app.task_manager {
                    tm.update_snapshot(snap, app.palette);
                }
            }
            if app.shield_win.is_some() {
                let snap = app.build_shield_snapshot();
                if let Some(ref shw) = app.shield_win {
                    shw.update(snap, app.palette);
                }
            }
            app.refresh_manager_if_open();
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_LIFECYCLE {
                app.handle_lifecycle_tick();
            } else if wparam.0 == TIMER_ANIMATION {
                let now_inst = Instant::now();
                if app.motion.ntp_entrance_t.is_active(now_inst)
                    || app.motion.ntp_hover_t.is_active(now_inst)
                    || app.motion.theme_t.is_active(now_inst)
                {
                    let _ = InvalidateRect(hwnd, None, false);
                } else {
                    app.invalidate_chrome_only();
                }
            } else if wparam.0 == TIMER_TOOLTIP {
                let _ = KillTimer(hwnd, TIMER_TOOLTIP);
                app.show_tooltip_now();
            } else if wparam.0 == TIMER_DL_ANIM {
                app.dl_indeterminate_phase = (app.dl_indeterminate_phase + 0.035) % 1.0;
                app.sync_dl_anim_timer();
                app.invalidate_chrome_only();
            }
            LRESULT(0)
        }
        0x020C => {
            // WM_XBUTTONUP: Mouse Back (XBUTTON1 = 1) and Forward (XBUTTON2 = 2)
            let xbtn = ((wparam.0 >> 16) & 0xFFFF) as u16;
            if let Some(tab) = app.tabs.active_tab() {
                if xbtn == 1 {
                    app.webview.go_back(tab.id);
                } else if xbtn == 2 {
                    app.webview.go_forward(tab.id);
                }
            }
            LRESULT(1)
        }
        WM_APP_FORWARD_SHORTCUT => {
            app.handle_shortcut(wparam.0 as u16);
            LRESULT(0)
        }
        WM_APP_BROWSER_EVENT => {
            app.process_browser_events();
            app.refresh_shield_panel_if_open();
            LRESULT(0)
        }
        WM_APP_NTP_SUBMIT => {
            let q = app.ntp_search.get_text();
            if !q.trim().is_empty() {
                let target = resolve_omnibox_input(q.trim(), app.settings.current.search_engine);
                if let NavigationTarget::Url(u) | NavigationTarget::Search { url: u, .. } = target {
                    app.ntp_search.clear();
                    app.navigate_active_tab(u);
                }
            }
            LRESULT(0)
        }
        WM_APP_NTP_ESCAPE => {
            app.ntp_search_focused = false;
            let _ = windows::Win32::UI::Input::KeyboardAndMouse::SetFocus(hwnd);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_APP_NTP_FOCUS => {
            app.ntp_search_focused = wparam.0 != 0;
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_APP_OMNIBOX_SUBMIT => {
            if let Some(ref popup) = app.omnibox_popup {
                if popup.is_visible() {
                    if let Some(item) = popup.selected_item() {
                        popup.hide();
                        match item.kind {
                            SuggestionKind::OpenTab(idx) => app.activate_tab(idx),
                            _ => app.navigate_active_tab(item.url),
                        }
                        return LRESULT(0);
                    }
                }
                popup.hide();
            }
            app.submit_omnibox();
            LRESULT(0)
        }
        WM_APP_OMNIBOX_ESCAPE => {
            if let Some(ref popup) = app.omnibox_popup {
                popup.hide();
            }
            app.sync_omnibox_and_title();
            LRESULT(0)
        }
        WM_APP_MIGRATION_TICK => {
            if wparam.0 == 1 {
                app.internal_state.migration.running = false;
                app.internal_state.migration.step = OnboardingStep::Report;
                app.profile_registry = ProfileRegistry::load_or_default(&app.profile.profiles_root);
                app.refresh_internal_data();
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        crate::ui::omnibox::WM_APP_OMNIBOX_CHANGED => {
            app.update_omnibox_suggestions(true);
            LRESULT(0)
        }
        WM_APP_OMNIBOX_SUGGESTIONS => {
            let payload = Box::from_raw(lparam.0 as *mut (String, Vec<String>));
            if wparam.0 == app.omnibox_suggest_gen as usize {
                app.omnibox_online_cache = *payload;
                app.update_omnibox_suggestions(false);
            }
            LRESULT(0)
        }
        WM_APP_PALETTE_ACTION => {
            let act = Box::from_raw(wparam.0 as *mut PaletteAction);
            app.handle_palette_action(*act);
            LRESULT(0)
        }
        WM_APP_PROFILE_ACTION => {
            let act = Box::from_raw(wparam.0 as *mut ProfilePopupAction);
            app.handle_profile_popup_action(*act);
            LRESULT(0)
        }
        crate::ui::omnibox::WM_APP_OMNIBOX_FOCUS => {
            let focused = wparam.0 != 0;
            app.motion.trigger_omnibox_focus(
                focused,
                app.settings.current.motion_intensity,
                Instant::now(),
            );
            app.ensure_anim_timer();
            if !focused {
                if let Some(ref popup) = app.omnibox_popup {
                    popup.hide();
                }
            }
            app.invalidate_chrome_only();
            LRESULT(0)
        }
        crate::ui::omnibox::WM_APP_OMNIBOX_ARROW => {
            if let Some(ref popup) = app.omnibox_popup {
                if popup.is_visible() {
                    popup.move_selection(lparam.0);
                }
            }
            LRESULT(0)
        }
        WM_APP_OMNIBOX_PICK => {
            let url = Box::from_raw(wparam.0 as *mut String);
            if let Some(ref popup) = app.omnibox_popup {
                popup.hide();
            }
            if lparam.0 > 0 {
                app.activate_tab((lparam.0 - 1) as usize);
            } else {
                app.navigate_active_tab(*url);
            }
            LRESULT(0)
        }
        WM_APP_FIND_CHANGED => {
            let q = app.find_bar.get_query();
            if q.is_empty() {
                app.find_bar.set_last_found(None);
            } else if let Some(t) = app.tabs.active_tab() {
                app.webview.find_in_page(t.id, &q, false);
            }
            LRESULT(0)
        }
        WM_APP_FIND_NEXT => {
            let q = app.find_bar.get_query();
            if let Some(t) = app.tabs.active_tab() {
                app.webview.find_in_page(t.id, &q, false);
            }
            LRESULT(0)
        }
        WM_APP_FIND_PREV => {
            let q = app.find_bar.get_query();
            if let Some(t) = app.tabs.active_tab() {
                app.webview.find_in_page(t.id, &q, true);
            }
            LRESULT(0)
        }
        WM_APP_FIND_CLOSE => {
            app.find_bar.hide();
            if let Some(t) = app.tabs.active_tab() {
                app.webview.focus_webview(t.id);
            }
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_APP_SETTINGS_CMD => {
            let cmd_box = Box::from_raw(wparam.0 as *mut SettingsCmd);
            app.handle_settings_cmd(*cmd_box);
            LRESULT(0)
        }
        WM_APP_SETTINGS_CLOSED => {
            app.settings_win = None;
            LRESULT(0)
        }
        WM_APP_SHIELD_CMD => {
            let cmd_box = Box::from_raw(wparam.0 as *mut ShieldCmd);
            app.handle_shield_cmd(*cmd_box);
            LRESULT(0)
        }
        WM_APP_SHIELD_CLOSED => {
            app.shield_win = None;
            LRESULT(0)
        }
        WM_APP_MENU_CMD => {
            app.handle_browser_menu_cmd(wparam.0 as isize);
            LRESULT(0)
        }
        WM_APP_MENU_CLOSED => {
            app.menu_win = None;
            LRESULT(0)
        }
        WM_APP_FILTER_RULES => {
            let rules = Box::from_raw(wparam.0 as *mut Vec<String>);
            app.shield.apply_downloaded_rules(*rules);
            app.settings.current.shield.last_updated_epoch_s = Some(now_epoch_s());
            app.apply_settings_change();
            LRESULT(0)
        }
        WM_APP_MGR_CMD => {
            let act_box = Box::from_raw(wparam.0 as *mut ManagerAction);
            app.handle_manager_action(*act_box);
            LRESULT(0)
        }
        WM_APP_MGR_REFRESH => {
            app.refresh_manager_if_open();
            LRESULT(0)
        }
        WM_APP_MGR_CLOSED => {
            app.manager_win = None;
            LRESULT(0)
        }
        WM_APP_TM_REFRESH => {
            let snap = app.build_task_manager_snapshot();
            let pal = app.palette;
            if let Some(ref tm) = app.task_manager {
                tm.update_snapshot(snap, pal);
            }
            LRESULT(0)
        }
        WM_APP_TM_COMMAND => {
            let tab_id = TabId(lparam.0 as u64);
            match wparam.0 {
                x if x == TmAction::Activate as usize => {
                    if let Some(idx) = app.tabs.index_of(tab_id) {
                        app.activate_tab(idx);
                        let _ = SetForegroundWindow(app.hwnd);
                    }
                }
                x if x == TmAction::Suspend as usize => app.suspend_tab_by_id(tab_id),
                x if x == TmAction::Discard as usize => app.discard_tab_by_id(tab_id, true),
                x if x == TmAction::ToggleKeepAwake as usize => {
                    let kept = app.resource_mgr.toggle_keep_awake(tab_id);
                    if let Some(t) = app.tabs.get_mut(tab_id) {
                        t.user_protected = kept;
                    }
                }
                x if x == TmAction::CloseTab as usize => {
                    if let Some(idx) = app.tabs.index_of(tab_id) {
                        app.close_tab_at(idx);
                    }
                }
                _ => {}
            }
            let snap = app.build_task_manager_snapshot();
            let pal = app.palette;
            if let Some(ref tm) = app.task_manager {
                tm.update_snapshot(snap, pal);
            }
            LRESULT(0)
        }
        WM_APP_TM_CLOSED => {
            app.task_manager = None;
            LRESULT(0)
        }
        WM_APP_DOWNLOAD_CMD => {
            if let Some(act) = PopupAction::decode(wparam, lparam) {
                let mgr_act = match act {
                    PopupAction::Pause(id) => ManagerAction::PauseDownload(id),
                    PopupAction::Resume(id) => ManagerAction::ResumeDownload(id),
                    PopupAction::Cancel(id) => ManagerAction::CancelDownload(id),
                    PopupAction::Retry(id) => ManagerAction::RetryDownload(id),
                    PopupAction::OpenFile(id) => ManagerAction::OpenDownloadFile(id),
                    PopupAction::ShowInFolder(id) => ManagerAction::ShowDownloadInFolder(id),
                };
                app.handle_manager_action(mgr_act);
                app.refresh_manager_if_open();
                if matches!(
                    app.active_internal_page(),
                    Some(InternalPageKind::Library(_))
                ) {
                    app.refresh_internal_data();
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_APP_DOWNLOAD_SHOW_ALL => {
            app.open_or_switch_manager(ManagerTab::Downloads);
            LRESULT(0)
        }
        WM_APP_POST_INIT => {
            app.profile_registry = ProfileRegistry::load_or_default(&app.profile.profiles_root);
            if !app.profile.is_private {
                if let Ok(saved_dls) = app.storage.query_downloads_checked("", 200, 0) {
                    app.downloads.set_records(saved_dls);
                }
            }
            if app.settings.current.show_bookmarks_bar {
                app.bookmarks_cache = app.storage.list_bookmarks(10);
            }
            if !app.profile.is_private && app.settings.current.new_tab.show_frequent {
                let hidden = &app.settings.current.new_tab.hidden_frequent;
                app.frequent_cache = app
                    .storage
                    .frequent_sites(8)
                    .into_iter()
                    .filter(|(u, _)| !hidden.iter().any(|h| h == u))
                    .take(4)
                    .collect();
            }
            if app.studio.active {
                let sx = (lparam.0 & 0xFFFF) as i16 as i32;
                let sy = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
                let mut pt = POINT { x: sx, y: sy };
                let _ = ScreenToClient(hwnd, &mut pt);
                if pt_in_rect(app.studio.panel_rect, pt.x, pt.y) {
                    let delta = ((wparam.0 >> 16) as i16) as i32;
                    let step = -delta / 3;
                    let max_s = app.studio.max_scroll.max(0);
                    app.studio.scroll = (app.studio.scroll + step).clamp(0, max_s);
                    let _ = InvalidateRect(hwnd, None, false);
                    return LRESULT(0);
                }
            }
            if let Some(kind) = app.active_internal_page() {
                if let InternalPageKind::Library(ltab) = kind {
                    app.internal_state.library_tab = ltab;
                }
                app.refresh_internal_data();
            }
            app.relayout();
            app.sync_omnibox_and_title();
            LRESULT(0)
        }
        WM_CLOSE => {
            if app.downloads.has_active_downloads() && !app.confirm_close_with_active_downloads() {
                return LRESULT(0);
            }
            app.webview.cancel_all_downloads();
            app.stop_anim_timer();
            if app.dl_anim_timer_active {
                let _ = KillTimer(hwnd, TIMER_DL_ANIM);
                app.dl_anim_timer_active = false;
            }
            if let Some(dp) = app.download_popup.take() {
                dp.destroy();
            }
            app.find_bar.destroy();
            if let Some(pop) = app.omnibox_popup.take() {
                pop.destroy();
            }
            if let Some(shw) = app.shield_win.take() {
                shw.close();
            }
            if let Some(mw) = app.manager_win.take() {
                mw.close();
            }
            if let Some(sw) = app.settings_win.take() {
                sw.close();
            }
            if let Some(tm) = app.task_manager.take() {
                tm.close();
            }
            if !app.profile.is_private {
                let mut snapshot = SessionSnapshot::from_tab_manager(&app.tabs);
                if !IsZoomed(hwnd).as_bool() {
                    let mut wr = RECT::default();
                    if GetWindowRect(hwnd, &mut wr).is_ok()
                        && (wr.right - wr.left) >= 400
                        && (wr.bottom - wr.top) >= 300
                    {
                        snapshot.window_bounds = Some([wr.left, wr.top, wr.right, wr.bottom]);
                    }
                }
                app.storage.save_session_async(snapshot);
                if let Some(updated) = app.settings.take_if_ready(now_ms(), true) {
                    app.storage.save_settings_async(updated);
                }
            }
            app.webview.close_all();
            app.storage.shutdown();
            // Give WebView2's NetworkService a brief window to flush persistent cookies/storage on clean exit.
            if !app.profile.is_private {
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            CrashRecoveryGuard::mark_clean_shutdown(&app.profile.crash_marker_path);
            let _ = windows::Win32::UI::WindowsAndMessaging::DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let boxed = Box::from_raw(ptr);
            let _ = DeleteObject(boxed.font);
            drop(boxed);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn now_epoch_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

unsafe fn read_clipboard_text(hwnd: HWND) -> Result<String, ()> {
    use windows::Win32::Foundation::HGLOBAL;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    if OpenClipboard(hwnd).is_err() {
        return Err(());
    }
    let res = (|| {
        let handle = GetClipboardData(CF_UNICODETEXT).map_err(|_| ())?;
        let ptr = GlobalLock(HGLOBAL(handle.0)) as *const u16;
        if ptr.is_null() {
            return Err(());
        }
        let mut len = 0usize;
        while len < 512 && *ptr.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
        let _ = GlobalUnlock(HGLOBAL(handle.0));
        Ok(s)
    })();
    let _ = CloseClipboard();
    res
}
