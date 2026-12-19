use std::time::{SystemTime, UNIX_EPOCH};

use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW, DeleteDC,
    DeleteObject, EndPaint, InvalidateRect, SelectObject, CLEARTYPE_QUALITY, CLIP_DEFAULT_PRECIS,
    DEFAULT_CHARSET, DEFAULT_PITCH, FF_SWISS, FW_NORMAL, HFONT, OUT_DEFAULT_PRECIS, PAINTSTRUCT,
    SRCCOPY,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, VK_CONTROL, VK_D, VK_ESCAPE, VK_F11, VK_F12, VK_F5, VK_I, VK_L, VK_LEFT, VK_MENU,
    VK_R, VK_RIGHT, VK_SHIFT, VK_T, VK_TAB, VK_W,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, GetClientRect, GetWindowLongPtrW, GetWindowPlacement,
    LoadCursorW, PostQuitMessage, RegisterClassW, SetForegroundWindow, SetTimer, SetWindowLongPtrW,
    SetWindowPlacement, SetWindowPos, SetWindowTextW, ShowWindow, CW_USEDEFAULT, GWLP_USERDATA,
    GWL_STYLE, HWND_TOP, IDC_ARROW, SWP_FRAMECHANGED, SWP_NOZORDER, SW_SHOW, WINDOWPLACEMENT,
    WM_APP, WM_CLOSE, WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DPICHANGED, WM_ERASEBKGND,
    WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONUP, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WM_SETTINGCHANGE, WM_SIZE, WM_SYSKEYDOWN, WM_TIMER, WNDCLASSW, WS_OVERLAPPEDWINDOW, WS_POPUP,
};

use crate::core::diagnostics::CrashRecoveryGuard;
use crate::core::favicon_cache::FaviconCache;
use crate::core::navigation::{resolve_omnibox_input, NavigationTarget};
use crate::core::performance::{CpuSampler, ProcessTreeMetrics, StartupMetrics};
use crate::core::profile::ProfilePaths;
use crate::core::resource_manager::{query_system_memory, ResourceManager, TabResourceAction};
use crate::core::session::SessionSnapshot;
use crate::core::settings::{BrowserSettings, DebouncedSettings, StartupBehavior};
use crate::core::tab::{TabId, TabLifecycleState, TabManager};
use crate::core::theme::ThemePalette;
use crate::engine::webview2::{BrowserEvent, WebView2Host, WM_APP_BROWSER_EVENT};
use crate::storage::sqlite::StorageHandle;
use crate::ui::chrome::{paint_chrome, scale_px, ChromeHit, ChromeLayout};
use crate::ui::omnibox::{Omnibox, WM_APP_OMNIBOX_ESCAPE, WM_APP_OMNIBOX_SUBMIT};
use crate::ui::settings_panel::{paint_settings_panel, SettingsAction, SettingsPanelLayout};
use crate::ui::task_manager::{
    TaskManagerRow, TaskManagerSnapshot, TaskManagerWindow, TmAction, WM_APP_TM_CLOSED,
    WM_APP_TM_COMMAND, WM_APP_TM_REFRESH,
};

const TIMER_LIFECYCLE: usize = 1;
const WM_APP_INIT_COMPLETE: u32 = WM_APP + 10;

pub struct BrowserApp {
    hwnd: HWND,
    profile: ProfilePaths,
    storage: StorageHandle,
    settings: DebouncedSettings,
    palette: ThemePalette,
    tabs: TabManager,
    resource_mgr: ResourceManager,
    favicons: FaviconCache,
    webview: WebView2Host,
    omnibox: Omnibox,
    chrome_layout: ChromeLayout,
    settings_open: bool,
    settings_layout: Option<SettingsPanelLayout>,
    task_manager: Option<TaskManagerWindow>,
    cpu_sampler: CpuSampler,
    hover: ChromeHit,
    dragging_tab: Option<usize>,
    fullscreen: bool,
    saved_placement: WINDOWPLACEMENT,
    saved_style: isize,
    dpi: u32,
    font: HFONT,
    startup_metrics: StartupMetrics,
    cached_process_metrics: ProcessTreeMetrics,
}

impl BrowserApp {
    unsafe fn create_font(dpi: u32) -> HFONT {
        let height = -scale_px(13, dpi);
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

    unsafe fn apply_dwm_theme(&self) {
        let dark: i32 = if self.palette.is_dark { 1 } else { 0 };
        let _ = DwmSetWindowAttribute(
            self.hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &dark as *const i32 as *const core::ffi::c_void,
            std::mem::size_of::<i32>() as u32,
        );
    }

    unsafe fn relayout(&mut self) {
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        let w = (rc.right - rc.left).max(1);
        let h = (rc.bottom - rc.top).max(1);

        self.chrome_layout =
            ChromeLayout::compute(w, self.dpi, self.tabs.tabs().len(), self.fullscreen);
        self.omnibox
            .set_bounds(self.chrome_layout.omnibox_edit_rect, !self.fullscreen);

        let web_right = if self.settings_open && !self.fullscreen {
            let panel =
                SettingsPanelLayout::compute(w, h, self.chrome_layout.total_height, self.dpi);
            let left = panel.panel_rect.left;
            self.settings_layout = Some(panel);
            left
        } else {
            self.settings_layout = None;
            w
        };

        let web_bounds = RECT {
            left: 0,
            top: self.chrome_layout.total_height,
            right: web_right.max(1),
            bottom: h.max(self.chrome_layout.total_height + 1),
        };
        let active_id = self.tabs.active_tab().map(|t| t.id);
        self.webview.set_active_tab(active_id, web_bounds, false);
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn web_bounds(&self) -> RECT {
        let mut rc = RECT::default();
        let _ = GetClientRect(self.hwnd, &mut rc);
        let right = self
            .settings_layout
            .as_ref()
            .map(|p| p.panel_rect.left)
            .unwrap_or(rc.right);
        RECT {
            left: 0,
            top: self.chrome_layout.total_height,
            right: right.max(1),
            bottom: rc.bottom.max(self.chrome_layout.total_height + 1),
        }
    }

    unsafe fn sync_omnibox_and_title(&self) {
        if let Some(tab) = self.tabs.active_tab() {
            let display_url = if tab.url == "about:blank" {
                ""
            } else {
                &tab.url
            };
            self.omnibox.set_text(display_url);
            let win_title = if tab.title.is_empty() {
                "Veloce Browser".to_string()
            } else {
                format!("{} - Veloce", tab.title)
            };
            let wide: Vec<u16> = win_title.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = SetWindowTextW(self.hwnd, windows::core::PCWSTR(wide.as_ptr()));
        }
    }

    unsafe fn activate_tab(&mut self, index: usize) {
        let now = now_ms();
        let Some(tab_id) = self.tabs.switch_to(index, now) else {
            return;
        };
        if let Some(tab) = self.tabs.get_mut(tab_id) {
            if tab.state == TabLifecycleState::Restoring {
                if self.webview.has_controller(tab_id) {
                    self.webview.resume(tab_id);
                }
                tab.state = TabLifecycleState::Active;
            }
            let url = tab.url.clone();
            if self.webview.has_environment() && !self.webview.has_controller(tab_id) {
                tab.state = TabLifecycleState::Loading;
                self.webview.ensure_tab_controller(tab_id, url);
            }
        }
        self.relayout();
        self.sync_omnibox_and_title();
    }

    unsafe fn open_new_tab(&mut self, url: String, focus_omnibox: bool) {
        let now = now_ms();
        let tab_id = self.tabs.open_tab(url.clone(), true, now);
        if self.webview.has_environment() {
            self.webview.ensure_tab_controller(tab_id, url);
        }
        self.relayout();
        self.sync_omnibox_and_title();
        if focus_omnibox && !self.fullscreen {
            self.omnibox.focus_and_select_all();
        }
    }

    unsafe fn close_tab_at(&mut self, index: usize) {
        let now = now_ms();
        let Some(closed) = self.tabs.close_tab(index, now) else {
            return;
        };
        self.webview.close_tab(closed.id);
        self.resource_mgr.remove_tab(closed.id);
        self.favicons.remove_tab(closed.id);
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
        let now = now_ms();
        let Some(tab_id) = self.tabs.reopen_closed_tab(now) else {
            return;
        };
        if let Some(tab) = self.tabs.get(tab_id) {
            let url = tab.url.clone();
            if self.webview.has_environment() {
                self.webview.ensure_tab_controller(tab_id, url);
            }
        }
        self.relayout();
        self.sync_omnibox_and_title();
    }

    unsafe fn discard_tab_by_id(&mut self, tab_id: TabId) {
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
            if let Some(t) = self.tabs.get_mut(tab_id) {
                t.state = TabLifecycleState::Suspended;
            }
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    unsafe fn submit_omnibox(&mut self) {
        let raw = self.omnibox.get_text();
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

        if let Some(tab) = self.tabs.active_tab_mut() {
            let id = tab.id;
            tab.url = target_url.clone();
            tab.is_loading = true;
            tab.is_crashed = false;
            if self.webview.has_controller(id) {
                self.webview.navigate(id, &target_url);
            } else if self.webview.has_environment() {
                self.webview.ensure_tab_controller(id, target_url);
            }
        }
        let _ = InvalidateRect(self.hwnd, None, false);
    }

    unsafe fn toggle_fullscreen(&mut self) {
        if !self.fullscreen {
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
            SetWindowLongPtrW(
                self.hwnd,
                GWL_STYLE,
                (self.saved_style & !(WS_OVERLAPPEDWINDOW.0 as isize)) | (WS_POPUP.0 as isize),
            );
            let r = mi.rcMonitor;
            let _ = SetWindowPos(
                self.hwnd,
                HWND_TOP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                SWP_NOZORDER | SWP_FRAMECHANGED,
            );
            self.fullscreen = true;
        } else {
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
            self.fullscreen = false;
        }
        self.relayout();
    }

    fn build_task_manager_snapshot(&mut self) -> TaskManagerSnapshot {
        let metrics = self.cpu_sampler.sample();
        self.cached_process_metrics = metrics;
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

    unsafe fn handle_shortcut(&mut self, vk: u16) -> bool {
        let ctrl = GetKeyState(VK_CONTROL.0 as i32) < 0;
        let shift = GetKeyState(VK_SHIFT.0 as i32) < 0;
        let alt = GetKeyState(VK_MENU.0 as i32) < 0;

        if shift && vk == VK_ESCAPE.0 {
            self.open_or_focus_task_manager();
            return true;
        }
        if vk == VK_F11.0 {
            self.toggle_fullscreen();
            return true;
        }
        if vk == VK_F12.0 || (ctrl && shift && vk == VK_I.0) {
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.open_devtools(tab.id);
            }
            return true;
        }
        if vk == VK_F5.0 || (ctrl && vk == VK_R.0) {
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.reload(tab.id);
            }
            return true;
        }
        if vk == VK_ESCAPE.0 {
            if self.fullscreen {
                self.toggle_fullscreen();
            } else if let Some(tab) = self.tabs.active_tab() {
                self.webview.stop(tab.id);
            }
            return true;
        }
        if ctrl && shift && vk == VK_T.0 {
            self.reopen_closed_tab();
            return true;
        }
        if ctrl && vk == VK_T.0 {
            self.open_new_tab("about:blank".to_string(), true);
            return true;
        }
        if ctrl && vk == VK_W.0 {
            if let Some(idx) = self.tabs.active_index() {
                self.close_tab_at(idx);
            }
            return true;
        }
        if (ctrl && vk == VK_L.0) || (alt && vk == VK_D.0) {
            if !self.fullscreen {
                self.omnibox.focus_and_select_all();
            }
            return true;
        }
        if ctrl && vk == VK_TAB.0 {
            let now = now_ms();
            let switched = if shift {
                self.tabs.prev_tab(now)
            } else {
                self.tabs.next_tab(now)
            };
            if switched.is_some() {
                if let Some(idx) = self.tabs.active_index() {
                    self.activate_tab(idx);
                }
            }
            return true;
        }
        if alt && vk == VK_LEFT.0 {
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.go_back(tab.id);
            }
            return true;
        }
        if alt && vk == VK_RIGHT.0 {
            if let Some(tab) = self.tabs.active_tab() {
                self.webview.go_forward(tab.id);
            }
            return true;
        }
        false
    }

    unsafe fn process_browser_events(&mut self) {
        let events = self.webview.drain_events();
        let mut needs_paint = false;
        let mut needs_omnibox = false;

        for ev in events {
            match ev {
                BrowserEvent::EnvironmentReady(Ok(env)) => {
                    self.startup_metrics.webview_env_ready_ms =
                        Some(self.startup_metrics.elapsed_ms());
                    self.webview.set_environment(env);
                    if let Some(tab) = self.tabs.active_tab() {
                        let id = tab.id;
                        let url = tab.url.clone();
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
                    let visible = self.tabs.active_tab().map(|t| t.id) == Some(tab_id);
                    if self
                        .webview
                        .attach_controller(tab_id, controller, bounds, visible)
                        .is_some()
                    {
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
                BrowserEvent::NavigationStarting { tab_id, uri } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.url = uri;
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
                BrowserEvent::NavigationCompleted { tab_id, is_success } => {
                    if self.startup_metrics.first_navigation_complete_ms.is_none() {
                        self.startup_metrics.first_navigation_complete_ms =
                            Some(self.startup_metrics.elapsed_ms());
                    }
                    if is_success && self.startup_metrics.first_usable_page_ms.is_none() {
                        self.startup_metrics.first_usable_page_ms =
                            Some(self.startup_metrics.elapsed_ms());
                    }
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_loading = false;
                        if is_success {
                            self.storage.record_visit_async(
                                tab.url.clone(),
                                tab.title.clone(),
                                now_epoch_s(),
                            );
                        }
                    }
                    needs_paint = true;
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
                    needs_paint = true;
                }
                BrowserEvent::AcceleratorKey { key } => {
                    self.handle_shortcut(key as u16);
                }
                BrowserEvent::AudibleChanged { tab_id, is_audible } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.is_audible = is_audible;
                    }
                }
                BrowserEvent::DownloadStarted {
                    tab_id,
                    _filename: _,
                } => {
                    if let Some(tab) = self.tabs.get_mut(tab_id) {
                        tab.active_downloads = tab.active_downloads.saturating_add(1);
                    }
                }
                BrowserEvent::SuspendResult { tab_id, succeeded } => {
                    self.resource_mgr.record_suspend_attempt(tab_id, succeeded);
                    if succeeded {
                        if let Some(tab) = self.tabs.get_mut(tab_id) {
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
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }

    unsafe fn apply_settings_change(&mut self) {
        self.palette = ThemePalette::resolve(
            self.settings.current.theme_mode,
            self.settings.current.accent_rgb,
        );
        self.apply_dwm_theme();
        self.omnibox.update_theme(&self.palette);
        self.settings.mark_dirty(now_ms());
        let _ = InvalidateRect(self.hwnd, None, false);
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
                        TabResourceAction::Discard => self.discard_tab_by_id(id),
                        TabResourceAction::KeepRunning(_) => {}
                    }
                }
            }
        }

        if self.settings_open {
            self.cached_process_metrics = self.cpu_sampler.sample();
            let _ = InvalidateRect(self.hwnd, None, false);
        }
    }
}

pub fn run_browser(
    profile: ProfilePaths,
    storage: StorageHandle,
    initial_settings: BrowserSettings,
    initial_session: SessionSnapshot,
    startup_metrics: StartupMetrics,
) -> windows::core::Result<()> {
    unsafe {
        let hinstance = GetModuleHandleW(None)?;
        let class_name = w!("VeloceBrowserMainWindow");
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: hinstance.into(),
            lpszClassName: class_name,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(
            Default::default(),
            class_name,
            w!("Veloce Browser"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            820,
            None,
            None,
            hinstance,
            None,
        )?;

        let dpi = GetDpiForWindow(hwnd).max(96);
        let font = BrowserApp::create_font(dpi);
        let palette =
            ThemePalette::resolve(initial_settings.theme_mode, initial_settings.accent_rgb);

        let mut omnibox = Omnibox::create(hwnd, font)?;
        omnibox.update_theme(&palette);

        let mut tabs = TabManager::new();
        let now = now_ms();

        match initial_settings.startup_behavior {
            StartupBehavior::RestoreSession if !initial_session.tabs.is_empty() => {
                for (i, st) in initial_session.tabs.iter().enumerate() {
                    let activate = i == initial_session.active_index;
                    let id = tabs.open_tab(st.url.clone(), activate, now);
                    if let Some(t) = tabs.get_mut(id) {
                        if !st.title.is_empty() {
                            t.title = st.title.clone();
                        }
                    }
                }
            }
            StartupBehavior::Homepage => {
                tabs.open_tab(initial_settings.homepage.clone(), true, now);
            }
            _ => {
                tabs.open_tab("about:blank".to_string(), true, now);
            }
        }

        let webview = WebView2Host::new(hwnd);
        let _ = webview.init_environment(&profile.webview_user_data_dir);

        let mut app = Box::new(BrowserApp {
            hwnd,
            profile,
            storage,
            settings: DebouncedSettings::new(initial_settings, 400),
            palette,
            tabs,
            resource_mgr: ResourceManager::new(),
            favicons: FaviconCache::new(),
            webview,
            omnibox,
            chrome_layout: ChromeLayout::compute(1280, dpi, 1, false),
            settings_open: false,
            settings_layout: None,
            task_manager: None,
            cpu_sampler: CpuSampler::new(),
            hover: ChromeHit::None,
            dragging_tab: None,
            fullscreen: false,
            saved_placement: WINDOWPLACEMENT {
                length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
                ..Default::default()
            },
            saved_style: 0,
            dpi,
            font,
            startup_metrics,
            cached_process_metrics: ProcessTreeMetrics::default(),
        });

        app.apply_dwm_theme();
        app.relayout();
        app.sync_omnibox_and_title();

        SetWindowLongPtrW(hwnd, GWLP_USERDATA, Box::into_raw(app) as isize);
        let _ = SetTimer(hwnd, TIMER_LIFECYCLE, 1000, None);
        let _ = ShowWindow(hwnd, SW_SHOW);

        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BrowserApp;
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

    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut BrowserApp;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let app = &mut *ptr;

    match msg {
        WM_ERASEBKGND => LRESULT(1),
        WM_SIZE => {
            app.relayout();
            LRESULT(0)
        }
        WM_PAINT => {
            if app.startup_metrics.first_responsive_ui_ms.is_none() {
                app.startup_metrics.first_responsive_ui_ms = Some(app.startup_metrics.elapsed_ms());
            }
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = RECT::default();
            let _ = GetClientRect(hwnd, &mut rc);
            let w = (rc.right - rc.left).max(1);
            let h = (rc.bottom - rc.top).max(1);

            let mem_dc = CreateCompatibleDC(hdc);
            let bmp = CreateCompatibleBitmap(hdc, w, h);
            let old_bmp = SelectObject(mem_dc, bmp);

            paint_chrome(
                mem_dc,
                &app.chrome_layout,
                app.tabs.tabs(),
                app.tabs.active_index(),
                &app.favicons,
                app.hover,
                app.settings_open,
                &app.palette,
                app.font,
            );

            if let Some(ref s_layout) = app.settings_layout {
                paint_settings_panel(
                    mem_dc,
                    s_layout,
                    &app.settings.current,
                    app.cached_process_metrics,
                    app.startup_metrics.first_visible_window_ms,
                    &app.palette,
                    app.font,
                    app.dpi,
                );
            }

            let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
            SelectObject(mem_dc, old_bmp);
            let _ = DeleteObject(bmp);
            let _ = DeleteDC(mem_dc);
            let _ = EndPaint(hwnd, &ps);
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
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_MOUSEMOVE => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            if let Some(from_idx) = app.dragging_tab {
                for (i, tr) in app.chrome_layout.tab_rects.iter().enumerate() {
                    if x >= tr.left && x < tr.right && i != from_idx {
                        if app.tabs.reorder_tab(from_idx, i) {
                            app.dragging_tab = Some(i);
                            app.relayout();
                        }
                        break;
                    }
                }
            } else {
                let hit = app.chrome_layout.hit_test(x, y);
                if hit != app.hover {
                    app.hover = hit;
                    let _ = InvalidateRect(hwnd, None, false);
                }
            }
            LRESULT(0)
        }
        WM_LBUTTONDOWN => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;

            if let Some(ref s_layout) = app.settings_layout {
                match s_layout.hit_test(x, y) {
                    SettingsAction::Close => {
                        app.settings_open = false;
                        app.relayout();
                        return LRESULT(0);
                    }
                    SettingsAction::SetTheme(mode) => {
                        app.settings.current.theme_mode = mode;
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::SetAccent(rgb) => {
                        app.settings.current.accent_rgb = rgb;
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::SetPerformanceProfile(prof) => {
                        app.settings.current.performance_profile = prof;
                        app.settings.current.suspend_after_seconds = prof.default_sleep_seconds();
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::SetSearchEngine(eng) => {
                        app.settings.current.search_engine = eng;
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::SetStartup(sb) => {
                        app.settings.current.startup_behavior = sb;
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::ToggleSuspendBackground => {
                        app.settings.current.suspend_background_tabs =
                            !app.settings.current.suspend_background_tabs;
                        app.apply_settings_change();
                        return LRESULT(0);
                    }
                    SettingsAction::OpenTaskManager => {
                        app.open_or_focus_task_manager();
                        return LRESULT(0);
                    }
                    SettingsAction::None => {}
                }
            }

            match app.chrome_layout.hit_test(x, y) {
                ChromeHit::Tab(i) => {
                    app.dragging_tab = Some(i);
                    app.activate_tab(i);
                }
                ChromeHit::TabClose(i) => app.close_tab_at(i),
                ChromeHit::NewTab => app.open_new_tab("about:blank".to_string(), true),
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
                ChromeHit::Bookmark => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.storage.toggle_bookmark_async(
                            t.url.clone(),
                            t.title.clone(),
                            now_epoch_s(),
                        );
                    }
                }
                ChromeHit::DevTools => {
                    if let Some(t) = app.tabs.active_tab() {
                        app.webview.open_devtools(t.id);
                    }
                }
                ChromeHit::TaskManager => app.open_or_focus_task_manager(),
                ChromeHit::Fullscreen => app.toggle_fullscreen(),
                ChromeHit::Settings => {
                    app.settings_open = !app.settings_open;
                    if app.settings_open {
                        app.cached_process_metrics = app.cpu_sampler.sample();
                    }
                    app.relayout();
                }
                ChromeHit::None => {}
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            app.dragging_tab = None;
            LRESULT(0)
        }
        WM_MBUTTONUP => {
            let x = (lparam.0 & 0xFFFF) as i16 as i32;
            let y = ((lparam.0 >> 16) & 0xFFFF) as i16 as i32;
            if let ChromeHit::Tab(i) | ChromeHit::TabClose(i) = app.chrome_layout.hit_test(x, y) {
                app.close_tab_at(i);
            }
            LRESULT(0)
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            if app.handle_shortcut(wparam.0 as u16) {
                return LRESULT(0);
            }
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_DPICHANGED => {
            let new_dpi = (wparam.0 & 0xFFFF) as u32;
            app.dpi = new_dpi.max(96);
            let old_font = app.font;
            app.font = BrowserApp::create_font(app.dpi);
            app.omnibox.set_font(app.font);
            let _ = DeleteObject(old_font);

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
            app.palette = ThemePalette::resolve(
                app.settings.current.theme_mode,
                app.settings.current.accent_rgb,
            );
            app.apply_dwm_theme();
            app.omnibox.update_theme(&app.palette);
            let _ = InvalidateRect(hwnd, None, false);
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_LIFECYCLE {
                app.handle_lifecycle_tick();
            }
            LRESULT(0)
        }
        WM_APP_BROWSER_EVENT => {
            app.process_browser_events();
            LRESULT(0)
        }
        WM_APP_OMNIBOX_SUBMIT => {
            app.submit_omnibox();
            LRESULT(0)
        }
        WM_APP_OMNIBOX_ESCAPE => {
            app.sync_omnibox_and_title();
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
                x if x == TmAction::Discard as usize => app.discard_tab_by_id(tab_id),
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
        WM_APP_INIT_COMPLETE => LRESULT(0),
        WM_CLOSE => {
            if let Some(tm) = app.task_manager.take() {
                tm.close();
            }
            let snapshot = SessionSnapshot::from_tab_manager(&app.tabs);
            app.storage.save_session_async(snapshot);
            if let Some(updated) = app.settings.take_if_ready(now_ms(), true) {
                app.storage.save_settings_async(updated);
            }
            app.webview.close_all();
            app.storage.shutdown();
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
