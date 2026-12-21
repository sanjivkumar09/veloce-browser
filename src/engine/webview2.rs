use std::collections::{HashMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex, RwLock,
};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2DownloadOperation, ICoreWebView2Environment, ICoreWebView2Environment10,
    ICoreWebView2Environment8, ICoreWebView2Environment9, ICoreWebView2Profile2,
    ICoreWebView2Settings4, ICoreWebView2_11, ICoreWebView2_13, ICoreWebView2_15, ICoreWebView2_16,
    ICoreWebView2_3, ICoreWebView2_4, ICoreWebView2_8, COREWEBVIEW2_BROWSING_DATA_KINDS,
    COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE, COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES,
    COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE, COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY,
    COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL,
    COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE,
    COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND, COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_DOWNLOAD_PROCESS_CRASHED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_FAILED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_HASH_MISMATCH,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TRANSIENT_ERROR,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED,
    COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN, COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED,
    COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED, COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS,
    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG, COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN,
    COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN, COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC,
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    COREWEBVIEW2_PERMISSION_STATE_DENY, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
    COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK, COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
    COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER, COREWEBVIEW2_WEB_RESOURCE_CONTEXT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA, COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET,
    COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, BytesReceivedChangedEventHandler,
    ClearBrowsingDataCompletedHandler, ContainsFullScreenElementChangedEventHandler,
    ContextMenuRequestedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, CustomItemSelectedEventHandler,
    DocumentTitleChangedEventHandler, DownloadStartingEventHandler,
    EstimatedEndTimeChangedEventHandler, ExecuteScriptCompletedHandler, FaviconChangedEventHandler,
    GetFaviconCompletedHandler, HistoryChangedEventHandler,
    IsDocumentPlayingAudioChangedEventHandler, NavigationCompletedEventHandler,
    NavigationStartingEventHandler, NewWindowRequestedEventHandler,
    PermissionRequestedEventHandler, ProcessFailedEventHandler, SourceChangedEventHandler,
    StateChangedEventHandler, TrySuspendCompletedHandler, WebResourceRequestedEventHandler,
};
use windows::core::{w, Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::IStream;
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::core::browsing_data::BrowsingDataSelection;
use crate::core::downloads::{
    default_downloads_dir, is_potentially_dangerous_filename, sanitize_filename,
    unique_download_path, DownloadStatus,
};
use crate::core::navigation::{is_safe_navigation_uri, SearchEngine};
use crate::core::permissions::{PermissionDecision, PermissionKind, PermissionsManager};
use crate::core::shield::{ShieldDecision, ShieldEngine};
use crate::core::tab::TabId;
use crate::core::theme::ThemeMode;

pub const WM_APP_BROWSER_EVENT: u32 = 0x8001;
const MAX_COALESCIBLE_EVENTS: usize = 256;
const MAX_CRITICAL_EVENTS: usize = 4096;

#[derive(Default)]
pub struct EventQueue {
    critical: VecDeque<BrowserEvent>,
    coalesced: VecDeque<BrowserEvent>,
    pub coalesced_count: u64,
    pub overflow_count: u64,
    pub critical_overflow_count: u64,
}

impl EventQueue {
    pub fn push(&mut self, event: BrowserEvent) {
        if event.is_critical() {
            if self.critical.len() >= MAX_CRITICAL_EVENTS {
                self.critical_overflow_count += 1;
            }
            self.critical.push_back(event);
            return;
        }
        if let Some(key) = event.coalesce_key() {
            if let Some(pos) = self
                .coalesced
                .iter()
                .position(|existing| existing.coalesce_key() == Some(key))
            {
                self.coalesced[pos] = event;
                self.coalesced_count += 1;
                return;
            }
        }
        if self.coalesced.len() >= MAX_COALESCIBLE_EVENTS {
            self.coalesced.pop_front();
            self.overflow_count += 1;
        }
        self.coalesced.push_back(event);
    }

    pub fn drain_all(&mut self) -> Vec<BrowserEvent> {
        let mut out = Vec::with_capacity(self.critical.len() + self.coalesced.len());
        out.extend(self.critical.drain(..));
        out.extend(self.coalesced.drain(..));
        out
    }
}

#[derive(Debug)]
pub enum BrowserEvent {
    EnvironmentReady(Result<ICoreWebView2Environment, String>),
    ControllerReady {
        tab_id: TabId,
        controller: ICoreWebView2Controller,
    },
    NavigationStarting {
        tab_id: TabId,
        nav_id: u64,
        uri: String,
    },
    SourceChanged {
        tab_id: TabId,
        uri: String,
    },
    FullScreenChanged {
        tab_id: TabId,
        is_fullscreen: bool,
    },
    HistoryChanged {
        tab_id: TabId,
        can_go_back: bool,
        can_go_forward: bool,
    },
    NavigationCompleted {
        tab_id: TabId,
        nav_id: u64,
        is_success: bool,
    },
    FindResult {
        found: bool,
    },
    DocumentTitleChanged {
        tab_id: TabId,
        title: String,
    },
    FaviconBytes {
        tab_id: TabId,
        uri: String,
        png_bytes: Vec<u8>,
    },
    NewWindowRequested {
        uri: String,
    },
    ProcessFailed {
        tab_id: TabId,
    },
    AcceleratorKey {
        key: u32,
    },
    AudibleChanged {
        tab_id: TabId,
        is_audible: bool,
    },
    DownloadRequested {
        tab_id: TabId,
        args: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadStartingEventArgs,
        deferral: webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2Deferral,
    },
    DataCleared {
        cutoff: i64,
        history: bool,
        success: bool,
    },
    DownloadStarted {
        tab_id: TabId,
        download_id: u64,
        filename: String,
        source_url: String,
        target_path: PathBuf,
        total_bytes: Option<u64>,
        is_executable_warning: bool,
        operation: ICoreWebView2DownloadOperation,
        bytes_token: EventRegistrationToken,
        eta_token: EventRegistrationToken,
        state_token: EventRegistrationToken,
    },
    DownloadProgress {
        download_id: u64,
        bytes_received: u64,
        total_bytes: Option<u64>,
    },
    DownloadStateChanged {
        tab_id: TabId,
        download_id: u64,
        status: DownloadStatus,
        can_resume: bool,
        interrupt_reason: Option<String>,
    },
    SuspendResult {
        tab_id: TabId,
        succeeded: bool,
    },
}

impl BrowserEvent {
    fn is_critical(&self) -> bool {
        matches!(
            self,
            Self::EnvironmentReady(_)
                | Self::ControllerReady { .. }
                | Self::NavigationStarting { .. }
                | Self::NavigationCompleted { .. }
                | Self::NewWindowRequested { .. }
                | Self::ProcessFailed { .. }
                | Self::AcceleratorKey { .. }
                | Self::DownloadRequested { .. }
                | Self::DataCleared { .. }
                | Self::DownloadStarted { .. }
                | Self::DownloadStateChanged { .. }
                | Self::SuspendResult { .. }
        )
    }

    fn coalesce_key(&self) -> Option<(TabId, u8)> {
        match self {
            Self::SourceChanged { tab_id, .. } => Some((*tab_id, 1)),
            Self::HistoryChanged { tab_id, .. } => Some((*tab_id, 2)),
            Self::DocumentTitleChanged { tab_id, .. } => Some((*tab_id, 3)),
            Self::FaviconBytes { tab_id, .. } => Some((*tab_id, 4)),
            Self::AudibleChanged { tab_id, .. } => Some((*tab_id, 5)),
            Self::DownloadProgress { download_id, .. } => Some((TabId(*download_id), 6)),
            _ => None,
        }
    }
}

#[derive(Default)]
struct EventTokens {
    nav_starting: Option<EventRegistrationToken>,
    source_changed: Option<EventRegistrationToken>,
    history_changed: Option<EventRegistrationToken>,
    nav_completed: Option<EventRegistrationToken>,
    title_changed: Option<EventRegistrationToken>,
    new_window: Option<EventRegistrationToken>,
    process_failed: Option<EventRegistrationToken>,
    permission_requested: Option<EventRegistrationToken>,
    accel_key: Option<EventRegistrationToken>,
    audible_changed: Option<EventRegistrationToken>,
    favicon_changed: Option<EventRegistrationToken>,
    download_starting: Option<EventRegistrationToken>,
    web_resource_requested: Option<EventRegistrationToken>,
    context_menu: Option<EventRegistrationToken>,
    fullscreen_changed: Option<EventRegistrationToken>,
}

pub struct TabController {
    pub controller: ICoreWebView2Controller,
    pub webview: ICoreWebView2,
    tokens: EventTokens,
}

impl TabController {
    fn teardown(self) {
        unsafe {
            if let Some(t) = self.tokens.nav_starting {
                let _ = self.webview.remove_NavigationStarting(t);
            }
            if let Some(t) = self.tokens.source_changed {
                let _ = self.webview.remove_SourceChanged(t);
            }
            if let Some(t) = self.tokens.history_changed {
                let _ = self.webview.remove_HistoryChanged(t);
            }
            if let Some(t) = self.tokens.nav_completed {
                let _ = self.webview.remove_NavigationCompleted(t);
            }
            if let Some(t) = self.tokens.title_changed {
                let _ = self.webview.remove_DocumentTitleChanged(t);
            }
            if let Some(t) = self.tokens.new_window {
                let _ = self.webview.remove_NewWindowRequested(t);
            }
            if let Some(t) = self.tokens.process_failed {
                let _ = self.webview.remove_ProcessFailed(t);
            }
            if let Some(t) = self.tokens.permission_requested {
                let _ = self.webview.remove_PermissionRequested(t);
            }
            if let Some(t) = self.tokens.accel_key {
                let _ = self.controller.remove_AcceleratorKeyPressed(t);
            }
            if let Some(t) = self.tokens.audible_changed {
                if let Ok(wv8) = self.webview.cast::<ICoreWebView2_8>() {
                    let _ = wv8.remove_IsDocumentPlayingAudioChanged(t);
                }
            }
            if let Some(t) = self.tokens.favicon_changed {
                if let Ok(wv15) = self.webview.cast::<ICoreWebView2_15>() {
                    let _ = wv15.remove_FaviconChanged(t);
                }
            }
            if let Some(t) = self.tokens.download_starting {
                if let Ok(wv4) = self.webview.cast::<ICoreWebView2_4>() {
                    let _ = wv4.remove_DownloadStarting(t);
                }
            }
            if let Some(t) = self.tokens.web_resource_requested {
                let _ = self.webview.remove_WebResourceRequested(t);
            }
            if let Some(t) = self.tokens.context_menu {
                if let Ok(wv11) = self.webview.cast::<ICoreWebView2_11>() {
                    let _ = wv11.remove_ContextMenuRequested(t);
                }
            }
            if let Some(t) = self.tokens.fullscreen_changed {
                let _ = self.webview.remove_ContainsFullScreenElementChanged(t);
            }
            let _ = self.controller.Close();
        }
    }
}

static NEXT_DOWNLOAD_ID: AtomicU64 = AtomicU64::new(1);

pub fn seed_next_download_id(next_id: u64) {
    NEXT_DOWNLOAD_ID.fetch_max(next_id.max(1), Ordering::Relaxed);
}

pub struct DownloadOpEntry {
    pub tab_id: TabId,
    pub operation: ICoreWebView2DownloadOperation,
    pub bytes_token: EventRegistrationToken,
    pub eta_token: EventRegistrationToken,
    pub state_token: EventRegistrationToken,
}

impl DownloadOpEntry {
    fn detach_events(&self) {
        unsafe {
            let _ = self.operation.remove_BytesReceivedChanged(self.bytes_token);
            let _ = self
                .operation
                .remove_EstimatedEndTimeChanged(self.eta_token);
            let _ = self.operation.remove_StateChanged(self.state_token);
        }
    }
}

pub struct WebView2Host {
    hwnd: HWND,
    is_private: bool,
    download_options: std::rc::Rc<std::cell::RefCell<(PathBuf, bool)>>,
    database_path: PathBuf,
    shield: Arc<ShieldEngine>,
    permissions: Arc<RwLock<PermissionsManager>>,
    env: Option<ICoreWebView2Environment>,
    browser_pid: Option<u32>,
    controllers: HashMap<TabId, TabController>,
    detached_controllers: HashMap<TabId, TabController>,
    pending_tabs: HashMap<TabId, String>,
    downloads: HashMap<u64, DownloadOpEntry>,
    events: Arc<Mutex<EventQueue>>,
    preferred_color_scheme: ThemeMode,
    search_engine: Arc<Mutex<SearchEngine>>,
    visible_tab_id: Option<TabId>,
    last_bounds: Option<RECT>,
}

impl WebView2Host {
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new(
        hwnd: HWND,
        is_private: bool,
        download_dir: Option<PathBuf>,
        database_path: PathBuf,
        shield: Arc<ShieldEngine>,
        permissions: Arc<RwLock<PermissionsManager>>,
    ) -> Self {
        Self {
            hwnd,
            is_private,
            download_options: std::rc::Rc::new(std::cell::RefCell::new((
                download_dir.unwrap_or_else(default_downloads_dir),
                false,
            ))),
            database_path,
            shield,
            permissions,
            env: None,
            browser_pid: None,
            controllers: HashMap::new(),
            detached_controllers: HashMap::new(),
            pending_tabs: HashMap::new(),
            downloads: HashMap::new(),
            events: Arc::new(Mutex::new(EventQueue::default())),
            preferred_color_scheme: if is_private {
                ThemeMode::Dark
            } else {
                ThemeMode::System
            },
            search_engine: Arc::new(Mutex::new(SearchEngine::default())),
            visible_tab_id: None,
            last_bounds: None,
        }
    }

    pub fn set_search_engine(&self, engine: SearchEngine) {
        if let Ok(mut guard) = self.search_engine.lock() {
            *guard = engine;
        }
    }

    pub fn set_preferred_color_scheme(&mut self, mode: ThemeMode) {
        self.preferred_color_scheme = mode;
        let scheme = if self.is_private {
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
        } else {
            match mode {
                ThemeMode::System => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
                ThemeMode::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                ThemeMode::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            }
        };
        if let Some(tc) = self.controllers.values().next() {
            Self::apply_color_scheme_to_webview(&tc.webview, scheme);
        }
    }

    fn apply_color_scheme_to_webview(
        webview: &ICoreWebView2,
        scheme: webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_PREFERRED_COLOR_SCHEME,
    ) {
        unsafe {
            if let Ok(wv13) = webview.cast::<ICoreWebView2_13>() {
                if let Ok(prof) = wv13.Profile() {
                    let _ = prof.SetPreferredColorScheme(scheme);
                }
            }
        }
    }

    pub fn set_download_options(&self, dir: Option<&str>, ask: bool) {
        *self.download_options.borrow_mut() = (
            dir.map(PathBuf::from).unwrap_or_else(default_downloads_dir),
            ask,
        );
    }

    /// Returns all known WebView2 process IDs for this environment using WebView2 APIs.
    pub fn webview2_process_pids(&self) -> Vec<u32> {
        let mut pids = Vec::new();
        if let Some(pid) = self.browser_pid {
            pids.push(pid);
        }
        if let Some(ref env) = self.env {
            if let Ok(env8) = env.cast::<ICoreWebView2Environment8>() {
                if let Ok(collection) = unsafe { env8.GetProcessInfos() } {
                    let mut count = 0u32;
                    if unsafe { collection.Count(&mut count) }.is_ok() {
                        for i in 0..count {
                            if let Ok(info) = unsafe { collection.GetValueAtIndex(i) } {
                                let mut pid = 0i32;
                                if unsafe { info.ProcessId(&mut pid) }.is_ok() && pid > 0 {
                                    let p = pid as u32;
                                    if !pids.contains(&p) {
                                        pids.push(p);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        pids
    }

    pub fn has_environment(&self) -> bool {
        self.env.is_some()
    }

    pub fn has_controller(&self, tab_id: TabId) -> bool {
        self.controllers.contains_key(&tab_id)
    }

    pub fn drain_events(&self) -> Vec<BrowserEvent> {
        let mut guard = self.events.lock().unwrap();
        guard.drain_all()
    }

    pub fn init_environment(&self, user_data_dir: &Path) -> Result<(), String> {
        let dir_hstring = HSTRING::from(user_data_dir.as_os_str());
        let events = Arc::clone(&self.events);
        let hwnd = self.hwnd;

        let handler =
            CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |result, env| {
                let payload =
                    match result.and_then(|_| env.ok_or_else(windows::core::Error::from_win32)) {
                        Ok(env) => BrowserEvent::EnvironmentReady(Ok(env)),
                        Err(e) => BrowserEvent::EnvironmentReady(Err(format!("{e:?}"))),
                    };
                push_event(&events, hwnd, payload);
                Ok(())
            }));

        unsafe {
            CreateCoreWebView2EnvironmentWithOptions(None, &dir_hstring, None, &handler)
                .map_err(|e| format!("CreateCoreWebView2EnvironmentWithOptions failed: {e:?}"))
        }
    }

    pub fn set_environment(&mut self, env: ICoreWebView2Environment) {
        self.env = Some(env);
    }

    pub fn ensure_tab_controller(&mut self, tab_id: TabId, initial_url: String) {
        if self.controllers.contains_key(&tab_id) || self.pending_tabs.contains_key(&tab_id) {
            return;
        }
        self.pending_tabs.insert(tab_id, initial_url);

        let Some(env) = &self.env else {
            return;
        };

        let events = Arc::clone(&self.events);
        let hwnd = self.hwnd;
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |result, controller| {
                if result.is_ok() {
                    if let Some(ctrl) = controller {
                        push_event(
                            &events,
                            hwnd,
                            BrowserEvent::ControllerReady {
                                tab_id,
                                controller: ctrl,
                            },
                        );
                    }
                }
                Ok(())
            },
        ));

        unsafe {
            if self.is_private {
                if let Ok(env10) = env.cast::<ICoreWebView2Environment10>() {
                    if let Ok(opts) = env10.CreateCoreWebView2ControllerOptions() {
                        let _ = opts.SetIsInPrivateModeEnabled(true);
                        let _ = env10
                            .CreateCoreWebView2ControllerWithOptions(self.hwnd, &opts, &handler);
                        return;
                    }
                }
            }
            let _ = env.CreateCoreWebView2Controller(self.hwnd, &handler);
        }
    }

    pub fn attach_controller(
        &mut self,
        tab_id: TabId,
        controller: ICoreWebView2Controller,
        bounds: RECT,
        visible: bool,
    ) -> Option<String> {
        // Guard against orphaned controllers if the tab was closed while creation was in flight.
        let Some(initial_url) = self.pending_tabs.remove(&tab_id) else {
            unsafe {
                let _ = controller.Close();
            }
            return None;
        };

        let Ok(webview) = (unsafe { controller.CoreWebView2() }) else {
            unsafe {
                let _ = controller.Close();
            }
            return Some(initial_url);
        };

        unsafe {
            let _ = controller.SetBounds(bounds);
            let _ = controller.SetIsVisible(visible);

            if let Ok(settings) = webview.Settings() {
                let _ = settings.SetAreDefaultContextMenusEnabled(true);
                let _ = settings.SetAreDevToolsEnabled(true);
                let _ = settings.SetIsStatusBarEnabled(true);
                let _ = settings.SetAreHostObjectsAllowed(false);
                let _ = settings.SetIsWebMessageEnabled(false);
            }
        }

        if self.browser_pid.is_none() {
            let mut pid = 0u32;
            if unsafe { webview.BrowserProcessId(&mut pid) }.is_ok() && pid > 0 {
                self.browser_pid = Some(pid);
            }
        }

        let scheme = if self.is_private {
            COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK
        } else {
            match self.preferred_color_scheme {
                ThemeMode::System => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_AUTO,
                ThemeMode::Light => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_LIGHT,
                ThemeMode::Dark => COREWEBVIEW2_PREFERRED_COLOR_SCHEME_DARK,
            }
        };
        Self::apply_color_scheme_to_webview(&webview, scheme);

        let tokens = self.subscribe_events(tab_id, &controller, &webview);

        if is_safe_navigation_uri(&initial_url) {
            let hurl = HSTRING::from(initial_url.as_str());
            unsafe {
                let _ = webview.Navigate(&hurl);
            }
        }

        self.controllers.insert(
            tab_id,
            TabController {
                controller,
                webview,
                tokens,
            },
        );
        if visible {
            if let Some(prev) = self.visible_tab_id.replace(tab_id) {
                if prev != tab_id {
                    if let Some(prev_tc) = self.controllers.get(&prev) {
                        unsafe {
                            let _ = prev_tc.controller.SetIsVisible(false);
                        }
                    }
                }
            }
            self.last_bounds = Some(bounds);
        }
        Some(initial_url)
    }

    fn subscribe_events(
        &self,
        tab_id: TabId,
        controller: &ICoreWebView2Controller,
        webview: &ICoreWebView2,
    ) -> EventTokens {
        let hwnd = self.hwnd;
        let mut tokens = EventTokens::default();
        let active_page_url = Arc::new(std::sync::RwLock::new(String::new()));

        // NavigationStarting
        {
            let events = Arc::clone(&self.events);
            let shield = Arc::clone(&self.shield);
            let active_url = Arc::clone(&active_page_url);
            let mut token = EventRegistrationToken::default();
            let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { args.Uri(&mut uri_ptr) }.is_ok() {
                        let uri = take_pwstr(uri_ptr);
                        let mut nav_id = 0u64;
                        unsafe {
                            let _ = args.NavigationId(&mut nav_id);
                        }
                        if !is_safe_navigation_uri(&uri) {
                            unsafe {
                                let _ = args.SetCancel(true);
                            }
                            return Ok(());
                        }
                        if let Ok(mut g) = active_url.write() {
                            *g = uri.clone();
                        }
                        shield.reset_tab_counts(tab_id);
                        push_event(
                            &events,
                            hwnd,
                            BrowserEvent::NavigationStarting {
                                tab_id,
                                nav_id,
                                uri,
                            },
                        );
                    }
                }
                Ok(())
            }));
            if unsafe { webview.add_NavigationStarting(&handler, &mut token) }.is_ok() {
                tokens.nav_starting = Some(token);
            }
        }

        // SourceChanged
        {
            let events = Arc::clone(&self.events);
            let active_url = Arc::clone(&active_page_url);
            let mut token = EventRegistrationToken::default();
            let handler = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { wv.Source(&mut uri_ptr) }.is_ok() {
                        let uri = take_pwstr(uri_ptr);
                        if let Ok(mut g) = active_url.write() {
                            *g = uri.clone();
                        }
                        push_event(&events, hwnd, BrowserEvent::SourceChanged { tab_id, uri });
                    }
                }
                Ok(())
            }));
            if unsafe { webview.add_SourceChanged(&handler, &mut token) }.is_ok() {
                tokens.source_changed = Some(token);
            }
        }

        // HistoryChanged
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = HistoryChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut back = BOOL(0);
                    let mut fwd = BOOL(0);
                    unsafe {
                        let _ = wv.CanGoBack(&mut back);
                        let _ = wv.CanGoForward(&mut fwd);
                    }
                    push_event(
                        &events,
                        hwnd,
                        BrowserEvent::HistoryChanged {
                            tab_id,
                            can_go_back: back.as_bool(),
                            can_go_forward: fwd.as_bool(),
                        },
                    );
                }
                Ok(())
            }));
            if unsafe { webview.add_HistoryChanged(&handler, &mut token) }.is_ok() {
                tokens.history_changed = Some(token);
            }
        }

        // NavigationCompleted
        {
            let events = Arc::clone(&self.events);
            let shield = Arc::clone(&self.shield);
            let active_url = Arc::clone(&active_page_url);
            let mut token = EventRegistrationToken::default();
            let handler = NavigationCompletedEventHandler::create(Box::new(move |sender, args| {
                let (is_success, nav_id) = args
                    .map(|a| {
                        let mut ok = BOOL(0);
                        let mut nid = 0u64;
                        unsafe {
                            let _ = a.IsSuccess(&mut ok);
                            let _ = a.NavigationId(&mut nid);
                        }
                        (ok.as_bool(), nid)
                    })
                    .unwrap_or((false, 0));
                if is_success {
                    if let Some(wv) = sender {
                        let page_url = {
                            let mut s_ptr = PWSTR::null();
                            if unsafe { wv.Source(&mut s_ptr) }.is_ok() {
                                take_pwstr(s_ptr)
                            } else {
                                active_url.read().map(|g| g.clone()).unwrap_or_default()
                            }
                        };
                        if let Some((css, _)) = shield.cosmetic_css_for_url(tab_id, &page_url) {
                            let css_json = serde_json::to_string(&css).unwrap_or_default();
                            let js = format!(
                                "(()=>{{let s=document.getElementById('veloce-shield-cosmetic');if(!s){{s=document.createElement('style');s.id='veloce-shield-cosmetic';(document.head||document.documentElement).appendChild(s);}}s.textContent={css_json};}})();"
                            );
                            let hjs = HSTRING::from(js);
                            unsafe {
                                let _ = wv.ExecuteScript(&hjs, None);
                            }
                        }
                    }
                }
                push_event(
                    &events,
                    hwnd,
                    BrowserEvent::NavigationCompleted {
                        tab_id,
                        nav_id,
                        is_success,
                    },
                );
                Ok(())
            }));
            if unsafe { webview.add_NavigationCompleted(&handler, &mut token) }.is_ok() {
                tokens.nav_completed = Some(token);
            }
        }

        // DocumentTitleChanged
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = DocumentTitleChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut title_ptr = PWSTR::null();
                    if unsafe { wv.DocumentTitle(&mut title_ptr) }.is_ok() {
                        let title = take_pwstr(title_ptr);
                        push_event(
                            &events,
                            hwnd,
                            BrowserEvent::DocumentTitleChanged { tab_id, title },
                        );
                    }
                }
                Ok(())
            }));
            if unsafe { webview.add_DocumentTitleChanged(&handler, &mut token) }.is_ok() {
                tokens.title_changed = Some(token);
            }
        }

        // NewWindowRequested (user-initiated safe URLs open in a new tab)
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = NewWindowRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    let mut user_initiated = BOOL(0);
                    unsafe {
                        let _ = args.IsUserInitiated(&mut user_initiated);
                    }
                    if unsafe { args.Uri(&mut uri_ptr) }.is_ok() {
                        let uri = take_pwstr(uri_ptr);
                        unsafe {
                            let _ = args.SetHandled(true);
                        }
                        if user_initiated.as_bool() && is_safe_navigation_uri(&uri) {
                            push_event(&events, hwnd, BrowserEvent::NewWindowRequested { uri });
                        }
                    }
                }
                Ok(())
            }));
            if unsafe { webview.add_NewWindowRequested(&handler, &mut token) }.is_ok() {
                tokens.new_window = Some(token);
            }
        }

        // ProcessFailed
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = ProcessFailedEventHandler::create(Box::new(move |_, _| {
                push_event(&events, hwnd, BrowserEvent::ProcessFailed { tab_id });
                Ok(())
            }));
            if unsafe { webview.add_ProcessFailed(&handler, &mut token) }.is_ok() {
                tokens.process_failed = Some(token);
            }
        }

        // ContextMenuRequested -> "Search <Engine> for '<selection>'"
        if let Ok(wv11) = webview.cast::<ICoreWebView2_11>() {
            let events = Arc::clone(&self.events);
            let search_engine = Arc::clone(&self.search_engine);
            let env_opt = self.env.clone();
            let mut token = EventRegistrationToken::default();
            let handler = ContextMenuRequestedEventHandler::create(Box::new(move |_, args| {
                if let (Some(args), Some(ref env)) = (args, &env_opt) {
                    if let Ok(target) = unsafe { args.ContextMenuTarget() } {
                        let mut has_sel = BOOL(0);
                        let _ = unsafe { target.HasSelection(&mut has_sel) };
                        if has_sel.as_bool() {
                            let mut sel_ptr = PWSTR::null();
                            if unsafe { target.SelectionText(&mut sel_ptr) }.is_ok() {
                                let sel_text = take_pwstr(sel_ptr).trim().to_string();
                                if !sel_text.is_empty() {
                                    let engine =
                                        search_engine.lock().map(|g| *g).unwrap_or_default();
                                    let preview: String = if sel_text.chars().count() > 28 {
                                        let mut p: String = sel_text.chars().take(28).collect();
                                        p.push_str("...");
                                        p
                                    } else {
                                        sel_text.clone()
                                    };
                                    let label = HSTRING::from(format!(
                                        "Search {} for \"{}\"",
                                        engine.label(),
                                        preview
                                    ));
                                    if let Ok(env9) = env.cast::<ICoreWebView2Environment9>() {
                                        if let Ok(item) = unsafe {
                                            env9.CreateContextMenuItem(
                                                &label,
                                                None,
                                                COREWEBVIEW2_CONTEXT_MENU_ITEM_KIND_COMMAND,
                                            )
                                        } {
                                            let events_cmd = Arc::clone(&events);
                                            let url = engine.search_url(&sel_text);
                                            let mut sel_tok = EventRegistrationToken::default();
                                            let sel_handler =
                                                CustomItemSelectedEventHandler::create(Box::new(
                                                    move |_, _| {
                                                        push_event(
                                                            &events_cmd,
                                                            hwnd,
                                                            BrowserEvent::NewWindowRequested {
                                                                uri: url.clone(),
                                                            },
                                                        );
                                                        Ok(())
                                                    },
                                                ));
                                            let _ = unsafe {
                                                item.add_CustomItemSelected(
                                                    &sel_handler,
                                                    &mut sel_tok,
                                                )
                                            };
                                            if let Ok(items) = unsafe { args.MenuItems() } {
                                                let mut count = 0u32;
                                                let _ = unsafe { items.Count(&mut count) };
                                                let _ = unsafe {
                                                    items.InsertValueAtIndex(count.min(2), &item)
                                                };
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                Ok(())
            }));
            if unsafe { wv11.add_ContextMenuRequested(&handler, &mut token) }.is_ok() {
                tokens.context_menu = Some(token);
            }
        }

        // PermissionRequested -> evaluate origin-specific & default policies
        {
            let perms = Arc::clone(&self.permissions);
            let mut token = EventRegistrationToken::default();
            let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut raw_kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    let mut user_initiated = BOOL(0);
                    let mut uri_ptr = PWSTR::null();
                    unsafe {
                        let _ = args.PermissionKind(&mut raw_kind);
                        let _ = args.IsUserInitiated(&mut user_initiated);
                        let _ = args.Uri(&mut uri_ptr);
                    }
                    let origin_uri = take_pwstr(uri_ptr);
                    let kind = map_permission_kind(raw_kind);
                    let decision = perms
                        .read()
                        .map(|m| m.evaluate_for_origin(&origin_uri, kind, user_initiated.as_bool()))
                        .unwrap_or_else(|_| {
                            PermissionsManager::evaluate(kind, user_initiated.as_bool())
                        });
                    let state = match decision {
                        PermissionDecision::Allow => COREWEBVIEW2_PERMISSION_STATE_ALLOW,
                        PermissionDecision::Deny => COREWEBVIEW2_PERMISSION_STATE_DENY,
                        PermissionDecision::DefaultPrompt => COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
                    };
                    unsafe {
                        let _ = args.SetState(state);
                    }
                }
                Ok(())
            }));
            if unsafe { webview.add_PermissionRequested(&handler, &mut token) }.is_ok() {
                tokens.permission_requested = Some(token);
            }
        }

        // ContainsFullScreenElementChanged -> HTML5 video / element fullscreen
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler =
                ContainsFullScreenElementChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender {
                        let mut fs = BOOL(0);
                        if unsafe { wv.ContainsFullScreenElement(&mut fs) }.is_ok() {
                            push_event(
                                &events,
                                hwnd,
                                BrowserEvent::FullScreenChanged {
                                    tab_id,
                                    is_fullscreen: fs.as_bool(),
                                },
                            );
                        }
                    }
                    Ok(())
                }));
            if unsafe { webview.add_ContainsFullScreenElementChanged(&handler, &mut token) }.is_ok()
            {
                tokens.fullscreen_changed = Some(token);
            }
        }

        // AcceleratorKeyPressed
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = AcceleratorKeyPressedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut kind = Default::default();
                    let mut key = 0u32;
                    unsafe {
                        let _ = args.KeyEventKind(&mut kind);
                        let _ = args.VirtualKey(&mut key);
                    }
                    if (kind == COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN
                        || kind == COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN)
                        && is_browser_shortcut(key)
                    {
                        unsafe {
                            let _ = args.SetHandled(true);
                        }
                        push_event(&events, hwnd, BrowserEvent::AcceleratorKey { key });
                    }
                }
                Ok(())
            }));
            if unsafe { controller.add_AcceleratorKeyPressed(&handler, &mut token) }.is_ok() {
                tokens.accel_key = Some(token);
            }
        }

        // Audible state (ICoreWebView2_8)
        if let Ok(wv8) = webview.cast::<ICoreWebView2_8>() {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler =
                IsDocumentPlayingAudioChangedEventHandler::create(Box::new(move |sender, _| {
                    if let Some(wv) = sender.and_then(|s| s.cast::<ICoreWebView2_8>().ok()) {
                        let mut audible = BOOL(0);
                        if unsafe { wv.IsDocumentPlayingAudio(&mut audible) }.is_ok() {
                            push_event(
                                &events,
                                hwnd,
                                BrowserEvent::AudibleChanged {
                                    tab_id,
                                    is_audible: audible.as_bool(),
                                },
                            );
                        }
                    }
                    Ok(())
                }));
            if unsafe { wv8.add_IsDocumentPlayingAudioChanged(&handler, &mut token) }.is_ok() {
                tokens.audible_changed = Some(token);
            }
        }

        // FaviconChanged (ICoreWebView2_15) -> fetch PNG bytes from WebView2 cache without extra network requests
        if let Ok(wv15) = webview.cast::<ICoreWebView2_15>() {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = FaviconChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender.and_then(|s| s.cast::<ICoreWebView2_15>().ok()) {
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { wv.FaviconUri(&mut uri_ptr) }.is_ok() {
                        let favicon_uri = take_pwstr(uri_ptr);
                        if !favicon_uri.is_empty() {
                            let ev_clone = Arc::clone(&events);
                            let get_handler =
                                GetFaviconCompletedHandler::create(Box::new(move |hr, stream| {
                                    if hr.is_ok() {
                                        if let Some(st) = stream {
                                            let bytes = read_istream_bounded(&st, 64 * 1024);
                                            if !bytes.is_empty() {
                                                push_event(
                                                    &ev_clone,
                                                    hwnd,
                                                    BrowserEvent::FaviconBytes {
                                                        tab_id,
                                                        uri: favicon_uri.clone(),
                                                        png_bytes: bytes,
                                                    },
                                                );
                                            }
                                        }
                                    }
                                    Ok(())
                                }));
                            unsafe {
                                let _ = wv.GetFavicon(
                                    COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
                                    &get_handler,
                                );
                            }
                        }
                    }
                }
                Ok(())
            }));
            if unsafe { wv15.add_FaviconChanged(&handler, &mut token) }.is_ok() {
                tokens.favicon_changed = Some(token);
            }
        }

        // DownloadStarting (ICoreWebView2_4) -> collision-safe path + progress/state tracking
        if let Ok(wv4) = webview.cast::<ICoreWebView2_4>() {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let deferral = unsafe { args.GetDeferral()? };
                    push_event(
                        &events,
                        hwnd,
                        BrowserEvent::DownloadRequested {
                            tab_id,
                            args,
                            deferral,
                        },
                    );
                }
                Ok(())
            }));
            if unsafe { wv4.add_DownloadStarting(&handler, &mut token) }.is_ok() {
                tokens.download_starting = Some(token);
            }
        }

        // WebResourceRequested -> Veloce Shield ad & tracker filtering
        if let Some(env_clone) = self.env.clone() {
            let shield = Arc::clone(&self.shield);
            let active_url = Arc::clone(&active_page_url);
            let mut token = EventRegistrationToken::default();
            unsafe {
                let _ = webview
                    .AddWebResourceRequestedFilter(w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL);
            }
            let handler =
                WebResourceRequestedEventHandler::create(Box::new(move |sender, args| {
                    let Some(args) = args else {
                        return Ok(());
                    };
                    let Ok(req) = (unsafe { args.Request() }) else {
                        return Ok(());
                    };
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { req.Uri(&mut uri_ptr) }.is_err() {
                        return Ok(());
                    }
                    let req_uri = take_pwstr(uri_ptr);

                    let mut method_ptr = PWSTR::null();
                    let method = if unsafe { req.Method(&mut method_ptr) }.is_ok() {
                        take_pwstr(method_ptr)
                    } else {
                        String::from("GET")
                    };

                    let tracked = active_url.read().map(|g| g.clone()).unwrap_or_default();
                    let source_uri = if !tracked.is_empty() && tracked != "about:blank" {
                        tracked
                    } else {
                        sender
                            .and_then(|wv| {
                                let mut s_ptr = PWSTR::null();
                                unsafe { wv.Source(&mut s_ptr) }
                                    .ok()
                                    .map(|_| take_pwstr(s_ptr))
                            })
                            .unwrap_or_else(|| req_uri.clone())
                    };

                    let mut ctx = COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL;
                    unsafe {
                        let _ = args.ResourceContext(&mut ctx);
                    }
                    let res_type = map_resource_context(ctx);

                    if let ShieldDecision::Block(_) = shield.evaluate_request_with_method(
                        tab_id,
                        &req_uri,
                        &source_uri,
                        res_type,
                        &method,
                    ) {
                        if let Ok(resp) = unsafe {
                            env_clone.CreateWebResourceResponse(
                                None,
                                403,
                                w!("Blocked by Veloce Shield"),
                                w!(""),
                            )
                        } {
                            unsafe {
                                let _ = args.SetResponse(&resp);
                            }
                        }
                    }
                    Ok(())
                }));
            if unsafe { webview.add_WebResourceRequested(&handler, &mut token) }.is_ok() {
                tokens.web_resource_requested = Some(token);
            }
        }

        tokens
    }

    pub unsafe fn start_download(
        &self,
        tab_id: TabId,
        args: &webview2_com::Microsoft::Web::WebView2::Win32::ICoreWebView2DownloadStartingEventArgs,
    ) -> windows::core::Result<()> {
        let hwnd = self.hwnd;
        let events = &self.events;
        let op = args.DownloadOperation()?;
        let (dl_dir, ask) = self.download_options.borrow().clone();
        let mut path_ptr = PWSTR::null();
        let raw_path = if unsafe { args.ResultFilePath(&mut path_ptr) }.is_ok() {
            take_pwstr(path_ptr)
        } else {
            "download.bin".to_string()
        };
        let proposed = unique_download_path(&dl_dir, &sanitize_filename(&raw_path));
        let target_path = if ask {
            let Some(path) = crate::ui::file_dialog::choose(
                hwnd,
                crate::ui::file_dialog::Picker::SaveDownload,
                &proposed,
            )?
            else {
                return args.SetCancel(true);
            };
            path
        } else {
            std::fs::create_dir_all(&dl_dir)?;
            proposed
        };
        let safe_name = target_path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        args.SetResultFilePath(&HSTRING::from(target_path.as_os_str()))?;
        args.SetHandled(true)?;
        let mut uri_ptr = PWSTR::null();
        let source_url = if unsafe { op.Uri(&mut uri_ptr) }.is_ok() {
            take_pwstr(uri_ptr)
        } else {
            String::new()
        };

        let mut total_i64 = 0i64;
        let total_bytes =
            if unsafe { op.TotalBytesToReceive(&mut total_i64) }.is_ok() && total_i64 > 0 {
                Some(total_i64 as u64)
            } else {
                None
            };

        let download_id = if self.is_private {
            NEXT_DOWNLOAD_ID.fetch_add(1, Ordering::Relaxed)
        } else {
            crate::storage::sqlite::StorageHandle::insert_download(
                &self.database_path,
                &source_url,
                &safe_name,
                &target_path,
                total_bytes,
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs() as i64,
            )
            .map_err(|e| {
                windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string())
            })?
        };
        let is_exec = is_potentially_dangerous_filename(&safe_name);

        // BytesReceivedChanged
        let mut t_bytes = EventRegistrationToken::default();
        {
            let ev_p = Arc::clone(events);
            let bh = BytesReceivedChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(dl) = sender {
                    let mut rec = 0i64;
                    let mut tot = 0i64;
                    unsafe {
                        let _ = dl.BytesReceived(&mut rec);
                        let _ = dl.TotalBytesToReceive(&mut tot);
                    }
                    push_event(
                        &ev_p,
                        hwnd,
                        BrowserEvent::DownloadProgress {
                            download_id,
                            bytes_received: rec.max(0) as u64,
                            total_bytes: if tot > 0 { Some(tot as u64) } else { None },
                        },
                    );
                }
                Ok(())
            }));
            unsafe {
                let _ = op.add_BytesReceivedChanged(&bh, &mut t_bytes);
            }
        }

        // EstimatedEndTimeChanged
        let mut t_eta = EventRegistrationToken::default();
        {
            let ev_e = Arc::clone(events);
            let eh = EstimatedEndTimeChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(dl) = sender {
                    let mut rec = 0i64;
                    let mut tot = 0i64;
                    unsafe {
                        let _ = dl.BytesReceived(&mut rec);
                        let _ = dl.TotalBytesToReceive(&mut tot);
                    }
                    push_event(
                        &ev_e,
                        hwnd,
                        BrowserEvent::DownloadProgress {
                            download_id,
                            bytes_received: rec.max(0) as u64,
                            total_bytes: if tot > 0 { Some(tot as u64) } else { None },
                        },
                    );
                }
                Ok(())
            }));
            unsafe {
                let _ = op.add_EstimatedEndTimeChanged(&eh, &mut t_eta);
            }
        }

        // StateChanged
        let mut t_state = EventRegistrationToken::default();
        {
            let ev_s = Arc::clone(events);
            let sh = StateChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(dl) = sender {
                    let mut raw_st = COREWEBVIEW2_DOWNLOAD_STATE_IN_PROGRESS;
                    let mut reason = COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON::default();
                    let mut can_resume = BOOL(0);
                    unsafe {
                        let _ = dl.State(&mut raw_st);
                        let _ = dl.InterruptReason(&mut reason);
                        let _ = dl.CanResume(&mut can_resume);
                    }
                    let status = if raw_st == COREWEBVIEW2_DOWNLOAD_STATE_COMPLETED {
                        DownloadStatus::Completed
                    } else if raw_st == COREWEBVIEW2_DOWNLOAD_STATE_INTERRUPTED {
                        if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_PAUSED {
                            DownloadStatus::Paused
                        } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_CANCELED {
                            DownloadStatus::Canceled
                        } else {
                            DownloadStatus::Interrupted
                        }
                    } else {
                        DownloadStatus::InProgress
                    };
                    let interrupt_reason = if status == DownloadStatus::Interrupted {
                        Some(format_interrupt_reason(reason))
                    } else {
                        None
                    };
                    push_event(
                        &ev_s,
                        hwnd,
                        BrowserEvent::DownloadStateChanged {
                            tab_id,
                            download_id,
                            status,
                            can_resume: can_resume.as_bool(),
                            interrupt_reason,
                        },
                    );
                }
                Ok(())
            }));
            unsafe {
                let _ = op.add_StateChanged(&sh, &mut t_state);
            }
        }

        push_event(
            events,
            hwnd,
            BrowserEvent::DownloadStarted {
                tab_id,
                download_id,
                filename: safe_name,
                source_url,
                target_path,
                total_bytes,
                is_executable_warning: is_exec,
                operation: op,
                bytes_token: t_bytes,
                eta_token: t_eta,
                state_token: t_state,
            },
        );
        Ok(())
    }

    pub fn clear_browsing_data(&self, sel: BrowsingDataSelection, cutoff_epoch_s: i64) -> bool {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY;
        let mut kinds: u32 = 0;
        if sel.history {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_BROWSING_HISTORY.0 as u32;
        }
        if sel.cookies {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_COOKIES.0 as u32;
        }
        if sel.cache {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_DISK_CACHE.0 as u32;
        }
        if sel.site_storage {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_ALL_DOM_STORAGE.0 as u32;
        }
        if sel.downloads {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_DOWNLOAD_HISTORY.0 as u32;
        }
        if sel.autofill {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_GENERAL_AUTOFILL.0 as u32;
        }
        if sel.passwords {
            kinds |= COREWEBVIEW2_BROWSING_DATA_KINDS_PASSWORD_AUTOSAVE.0 as u32;
        }
        let hwnd = self.hwnd;
        let events = self.events.clone();
        let clear = move |view: &ICoreWebView2,
                          temporary: Option<ICoreWebView2Controller>|
              -> windows::core::Result<()> {
            let profile: ICoreWebView2Profile2 =
                unsafe { view.cast::<ICoreWebView2_13>()?.Profile()?.cast()? };
            let events = events.clone();
            let handler = ClearBrowsingDataCompletedHandler::create(Box::new(move |result| {
                if let Some(c) = &temporary {
                    unsafe {
                        let _ = c.Close();
                    }
                }
                push_event(
                    &events,
                    hwnd,
                    BrowserEvent::DataCleared {
                        cutoff: cutoff_epoch_s,
                        history: sel.history,
                        success: result.is_ok(),
                    },
                );
                Ok(())
            }));
            let kinds = COREWEBVIEW2_BROWSING_DATA_KINDS(kinds as i32);
            unsafe {
                if cutoff_epoch_s == 0 {
                    profile.ClearBrowsingData(kinds, &handler)
                } else {
                    let end = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs_f64();
                    profile.ClearBrowsingDataInTimeRange(
                        kinds,
                        cutoff_epoch_s as f64,
                        end,
                        &handler,
                    )
                }
            }
        };
        if let Some(tc) = self.controllers.values().next() {
            return clear(&tc.webview, None).is_ok();
        }
        let Some(env) = &self.env else { return false };
        let events = self.events.clone();
        let handler = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(
            move |result, controller| {
                let started = controller.as_ref().is_some_and(|c| unsafe {
                    let _ = c.SetIsVisible(false);
                    let ok = result.is_ok()
                        && c.CoreWebView2()
                            .and_then(|v| clear(&v, Some(c.clone())))
                            .is_ok();
                    if !ok {
                        let _ = c.Close();
                    }
                    ok
                });
                if !started {
                    push_event(
                        &events,
                        hwnd,
                        BrowserEvent::DataCleared {
                            cutoff: cutoff_epoch_s,
                            history: sel.history,
                            success: false,
                        },
                    );
                }
                Ok(())
            },
        ));
        unsafe {
            if self.is_private {
                if let Ok(env10) = env.cast::<ICoreWebView2Environment10>() {
                    return env10
                        .CreateCoreWebView2ControllerOptions()
                        .and_then(|opts| {
                            opts.SetIsInPrivateModeEnabled(true)?;
                            env10.CreateCoreWebView2ControllerWithOptions(hwnd, &opts, &handler)
                        })
                        .is_ok();
                }
            }
            env.CreateCoreWebView2Controller(hwnd, &handler).is_ok()
        }
    }

    pub fn navigate(&self, tab_id: TabId, url: &str) {
        if !is_safe_navigation_uri(url) {
            return;
        }
        if let Some(tc) = self.controllers.get(&tab_id) {
            let hurl = HSTRING::from(url);
            unsafe {
                let _ = tc.webview.Navigate(&hurl);
            }
        }
    }

    pub fn go_back(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.webview.GoBack();
            }
        }
    }

    pub fn go_forward(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.webview.GoForward();
            }
        }
    }

    pub fn exit_fullscreen(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            let hjs = HSTRING::from("if(document.fullscreenElement){document.exitFullscreen();}");
            unsafe {
                let _ = tc.webview.ExecuteScript(&hjs, None);
            }
        }
    }

    pub fn execute_script(&self, tab_id: TabId, js: &str) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            let hjs = HSTRING::from(js);
            unsafe {
                let _ = tc.webview.ExecuteScript(&hjs, None);
            }
        }
    }

    pub fn reload(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.webview.Reload();
            }
        }
    }

    pub fn stop(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.webview.Stop();
            }
        }
    }

    pub fn open_devtools(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.webview.OpenDevToolsWindow();
            }
        }
    }

    pub fn set_zoom(&self, tab_id: TabId, factor: f64) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc.controller.SetZoomFactor(factor.clamp(0.25, 4.0));
            }
        }
    }

    pub fn get_zoom(&self, tab_id: TabId) -> f64 {
        if let Some(tc) = self.controllers.get(&tab_id) {
            let mut factor = 1.0f64;
            if unsafe { tc.controller.ZoomFactor(&mut factor) }.is_ok() {
                return factor;
            }
        }
        1.0
    }

    pub fn set_muted(&self, tab_id: TabId, muted: bool) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            if let Ok(wv8) = tc.webview.cast::<ICoreWebView2_8>() {
                unsafe {
                    let _ = wv8.SetIsMuted(muted);
                }
            }
        }
    }

    pub fn print_page(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            if let Ok(wv16) = tc.webview.cast::<ICoreWebView2_16>() {
                unsafe {
                    let _ = wv16.ShowPrintUI(COREWEBVIEW2_PRINT_DIALOG_KIND_BROWSER);
                }
            } else {
                let hscript = HSTRING::from("window.print();");
                unsafe {
                    let _ = tc.webview.ExecuteScript(&hscript, None);
                }
            }
        }
    }

    pub fn find_in_page(&self, tab_id: TabId, query: &str, backwards: bool) {
        if query.is_empty() {
            return;
        }
        if let Some(tc) = self.controllers.get(&tab_id) {
            if let Ok(json_q) = serde_json::to_string(query) {
                let back_str = if backwards { "true" } else { "false" };
                let script =
                    format!("window.find({json_q}, false, {back_str}, true, false, true, false);");
                let hscript = HSTRING::from(script);
                let events = Arc::clone(&self.events);
                let hwnd = self.hwnd;
                let handler = ExecuteScriptCompletedHandler::create(Box::new(move |hr, res| {
                    if hr.is_ok() {
                        let found = res.trim() == "true";
                        push_event(&events, hwnd, BrowserEvent::FindResult { found });
                    }
                    Ok(())
                }));
                unsafe {
                    let _ = tc.webview.ExecuteScript(&hscript, &handler);
                }
            }
        }
    }

    pub fn focus_webview(&self, tab_id: TabId) {
        if let Some(tc) = self.controllers.get(&tab_id) {
            unsafe {
                let _ = tc
                    .controller
                    .MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
            }
        }
    }

    pub fn apply_privacy_settings(&self, password_autosave: bool, general_autofill: bool) {
        for tc in self.controllers.values() {
            if let Ok(settings) = unsafe { tc.webview.Settings() } {
                if let Ok(s4) = settings.cast::<ICoreWebView2Settings4>() {
                    unsafe {
                        let _ = s4.SetIsPasswordAutosaveEnabled(password_autosave);
                        let _ = s4.SetIsGeneralAutofillEnabled(general_autofill);
                    }
                }
            }
        }
    }

    pub fn register_download(&mut self, id: u64, entry: DownloadOpEntry) {
        self.downloads.insert(id, entry);
    }

    pub fn unregister_download(&mut self, id: u64) {
        if let Some(entry) = self.downloads.remove(&id) {
            let tab_id = entry.tab_id;
            entry.detach_events();
            let still_has_active = self.downloads.values().any(|e| e.tab_id == tab_id);
            if !still_has_active {
                if let Some(tc) = self.detached_controllers.remove(&tab_id) {
                    tc.teardown();
                }
            }
        }
    }

    pub fn download_bytes(&self, id: u64) -> Option<(u64, Option<u64>)> {
        let entry = self.downloads.get(&id)?;
        let (mut got, mut total) = (0, 0);
        unsafe {
            entry.operation.BytesReceived(&mut got).ok()?;
            entry.operation.TotalBytesToReceive(&mut total).ok()?;
        }
        Some((got.max(0) as u64, (total > 0).then_some(total as u64)))
    }
    pub fn pause_download(&self, id: u64) -> bool {
        self.downloads
            .get(&id)
            .is_some_and(|e| unsafe { e.operation.Pause().is_ok() })
    }
    pub fn resume_download(&self, id: u64) -> bool {
        self.downloads
            .get(&id)
            .is_some_and(|e| unsafe { e.operation.Resume().is_ok() })
    }
    pub fn cancel_download(&self, id: u64) -> bool {
        self.downloads
            .get(&id)
            .is_some_and(|e| unsafe { e.operation.Cancel().is_ok() })
    }
    pub fn cancel_all_downloads(&self) {
        for entry in self.downloads.values() {
            unsafe {
                let _ = entry.operation.Cancel();
            }
        }
    }
    pub fn try_suspend(&self, tab_id: TabId) -> bool {
        let Some(tc) = self.controllers.get(&tab_id) else {
            return false;
        };
        if let Ok(wv3) = tc.webview.cast::<ICoreWebView2_3>() {
            let events = Arc::clone(&self.events);
            let hwnd = self.hwnd;
            let handler = TrySuspendCompletedHandler::create(Box::new(move |hr, is_successful| {
                let ok = hr.is_ok() && is_successful;
                push_event(
                    &events,
                    hwnd,
                    BrowserEvent::SuspendResult {
                        tab_id,
                        succeeded: ok,
                    },
                );
                Ok(())
            }));
            unsafe {
                return wv3.TrySuspend(&handler).is_ok();
            }
        }
        false
    }

    pub fn resume(&self, tab_id: TabId) {
        let Some(tc) = self.controllers.get(&tab_id) else {
            return;
        };
        if let Ok(wv3) = tc.webview.cast::<ICoreWebView2_3>() {
            unsafe {
                let _ = wv3.Resume();
            }
        }
    }

    pub fn set_active_tab(&mut self, active_id: Option<TabId>, bounds: RECT, hide_all: bool) {
        let target_visible = if hide_all { None } else { active_id };
        let prev_visible = self.visible_tab_id;
        let bounds_changed = self.last_bounds.map(|b| {
            b.left != bounds.left
                || b.top != bounds.top
                || b.right != bounds.right
                || b.bottom != bounds.bottom
        }) != Some(false);

        // Show the new active controller FIRST so there is never an empty blank frame.
        if let Some(tid) = target_visible {
            if let Some(tc) = self.controllers.get(&tid) {
                unsafe {
                    if prev_visible != Some(tid) || bounds_changed {
                        let _ = tc.controller.SetBounds(bounds);
                    }
                    if prev_visible != Some(tid) {
                        let _ = tc.controller.SetIsVisible(true);
                    }
                }
            }
        }

        // Then hide only the previously visible controller (O(1) instead of scanning all tabs).
        if let Some(prev_id) = prev_visible {
            if Some(prev_id) != target_visible {
                if let Some(prev_tc) = self.controllers.get(&prev_id) {
                    unsafe {
                        let _ = prev_tc.controller.SetIsVisible(false);
                    }
                }
            }
        }

        self.visible_tab_id = target_visible;
        if target_visible.is_some() {
            self.last_bounds = Some(bounds);
        }
    }

    pub fn set_split_tabs(&mut self, primary: (TabId, RECT), secondary: (TabId, RECT)) {
        for (tid, b) in [primary, secondary] {
            if let Some(tc) = self.controllers.get(&tid) {
                unsafe {
                    let _ = tc.controller.SetBounds(b);
                    let _ = tc.controller.SetIsVisible(true);
                }
            }
        }
        for (&tid, tc) in &self.controllers {
            if tid != primary.0 && tid != secondary.0 {
                unsafe {
                    let _ = tc.controller.SetIsVisible(false);
                }
            }
        }
        self.visible_tab_id = Some(primary.0);
        self.last_bounds = None;
    }

    pub fn close_tab(&mut self, tab_id: TabId) {
        self.pending_tabs.remove(&tab_id);
        if self.visible_tab_id == Some(tab_id) {
            self.visible_tab_id = None;
        }
        if let Some(tc) = self.controllers.remove(&tab_id) {
            let has_active_dl = self.downloads.values().any(|e| e.tab_id == tab_id);
            if has_active_dl {
                // Keep the WebView2 controller hidden until its active downloads finish.
                unsafe {
                    let _ = tc.controller.SetIsVisible(BOOL(0));
                }
                self.detached_controllers.insert(tab_id, tc);
            } else {
                tc.teardown();
            }
        }
    }

    pub fn close_all(&mut self) {
        self.pending_tabs.clear();
        self.visible_tab_id = None;
        for (_, entry) in self.downloads.drain() {
            entry.detach_events();
        }
        for (_, tc) in self.controllers.drain() {
            tc.teardown();
        }
        for (_, tc) in self.detached_controllers.drain() {
            tc.teardown();
        }
        // Release environment reference so msedgewebview2 flushes persistent profile cookies/storage cleanly.
        self.env = None;
    }
}

fn read_istream_bounded(stream: &IStream, max_bytes: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buf = [0u8; 4096];
    loop {
        if out.len() >= max_bytes {
            break;
        }
        let mut read = 0u32;
        let to_read = buf.len().min(max_bytes - out.len()) as u32;
        let hr = unsafe { stream.Read(buf.as_mut_ptr() as *mut _, to_read, Some(&mut read)) };
        if hr.is_err() || read == 0 {
            break;
        }
        out.extend_from_slice(&buf[..read as usize]);
    }
    out
}

fn push_event(events: &Arc<Mutex<EventQueue>>, hwnd: HWND, event: BrowserEvent) {
    if let Ok(mut guard) = events.lock() {
        guard.push(event);
    }
    unsafe {
        let _ = PostMessageW(hwnd, WM_APP_BROWSER_EVENT, WPARAM(0), LPARAM(0));
    }
}

fn map_resource_context(ctx: COREWEBVIEW2_WEB_RESOURCE_CONTEXT) -> &'static str {
    match ctx {
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_DOCUMENT => "document",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_STYLESHEET => "stylesheet",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_IMAGE => "image",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_FONT => "font",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_SCRIPT => "script",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_XML_HTTP_REQUEST => "xmlhttprequest",
        c if c == COREWEBVIEW2_WEB_RESOURCE_CONTEXT_MEDIA => "media",
        _ => "other",
    }
}

fn map_permission_kind(kind: COREWEBVIEW2_PERMISSION_KIND) -> PermissionKind {
    match kind {
        k if k == COREWEBVIEW2_PERMISSION_KIND_MICROPHONE => PermissionKind::Microphone,
        k if k == COREWEBVIEW2_PERMISSION_KIND_CAMERA => PermissionKind::Camera,
        k if k == COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION => PermissionKind::Geolocation,
        k if k == COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS => PermissionKind::Notifications,
        k if k == COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS => PermissionKind::OtherSensors,
        k if k == COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ => PermissionKind::ClipboardRead,
        k if k == COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS => {
            PermissionKind::MultipleAutomaticDownloads
        }
        _ => PermissionKind::Unknown,
    }
}

fn format_interrupt_reason(reason: COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON) -> String {
    if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_FAILED {
        "File write failed".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_ACCESS_DENIED {
        "File access denied".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NO_SPACE {
        "Insufficient disk space".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_NAME_TOO_LONG {
        "Filename too long".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TOO_LARGE {
        "File too large for filesystem".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_MALICIOUS {
        "Blocked: potentially dangerous file".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_TRANSIENT_ERROR {
        "Temporary file error".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_BLOCKED_BY_POLICY {
        "Blocked by security policy".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_SECURITY_CHECK_FAILED {
        "Security check failed".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_FILE_HASH_MISMATCH {
        "File verification failed".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_FAILED {
        "Network connection failed".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_TIMEOUT {
        "Network request timed out".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_DISCONNECTED {
        "Network disconnected".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_SERVER_DOWN {
        "Server unavailable".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_NETWORK_INVALID_REQUEST {
        "Invalid download request".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FAILED {
        "Server error".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_NO_RANGE {
        "Server does not support resume".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_BAD_CONTENT {
        "Invalid server response".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_UNAUTHORIZED {
        "Authorization required".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CERTIFICATE_PROBLEM {
        "Server certificate error".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_FORBIDDEN {
        "Access forbidden by server".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_SERVER_CONTENT_LENGTH_MISMATCH {
        "File size mismatch".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_USER_SHUTDOWN {
        "Interrupted by browser shutdown".into()
    } else if reason == COREWEBVIEW2_DOWNLOAD_INTERRUPT_REASON_DOWNLOAD_PROCESS_CRASHED {
        "Download process crashed".into()
    } else {
        "Download interrupted".into()
    }
}

fn is_browser_shortcut(vk: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_D, VK_DELETE, VK_ESCAPE, VK_F11, VK_F12, VK_F5, VK_F6, VK_LEFT,
        VK_MENU, VK_RIGHT, VK_SHIFT,
    };
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU.0 as i32) } < 0;
    let pure_ctrl = ctrl && !alt;

    if (vk == VK_F11.0 as u32
        || vk == VK_F12.0 as u32
        || vk == VK_F5.0 as u32
        || vk == VK_F6.0 as u32)
        && !alt
    {
        return true;
    }
    if vk == VK_ESCAPE.0 as u32 && !ctrl && !alt {
        return true;
    }
    if pure_ctrl
        && matches!(
            vk as u16,
            x if x == b'T' as u16
                || x == b'W' as u16
                || x == b'L' as u16
                || x == b'R' as u16
                || x == 0x09
                || x == b'N' as u16
                || x == b'H' as u16
                || x == b'J' as u16
                || x == b'O' as u16
                || x == b'D' as u16
                || x == b'F' as u16
                || x == b'P' as u16
                || (x == b'B' as u16 && shift)
                || (b'0' as u16..=b'9' as u16).contains(&x)
                || (x == VK_DELETE.0 && shift)
                || x == 0xBB
                || x == 0xBC
                || x == 0xBD
                || x == 0x60
                || x == 0x6B
                || x == 0x6D
        )
    {
        return true;
    }
    if alt && !ctrl && matches!(vk as u16, x if x == VK_D.0 || x == VK_LEFT.0 || x == VK_RIGHT.0) {
        return true;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_queue_never_drops_critical_and_coalesces_redundant() {
        let mut q = EventQueue::default();
        for i in 0..300 {
            q.push(BrowserEvent::DocumentTitleChanged {
                tab_id: TabId(1),
                title: format!("Title {i}"),
            });
        }
        assert_eq!(q.coalesced_count, 299);
        assert_eq!(q.overflow_count, 0);

        q.push(BrowserEvent::NavigationCompleted {
            tab_id: TabId(1),
            nav_id: 1,
            is_success: true,
        });
        let drained = q.drain_all();
        assert_eq!(drained.len(), 2);
    }

    #[test]
    fn critical_queue_never_drops_events_under_overflow_stress() {
        let mut q = EventQueue::default();
        q.push(BrowserEvent::ProcessFailed { tab_id: TabId(99) });
        for i in 0..5000u64 {
            q.push(BrowserEvent::NavigationStarting {
                tab_id: TabId(1),
                nav_id: i,
                uri: format!("https://example.com/{i}"),
            });
        }
        q.push(BrowserEvent::SuspendResult {
            tab_id: TabId(2),
            succeeded: false,
        });
        let drained = q.drain_all();
        assert_eq!(drained.len(), 5002);
        assert!(q.critical_overflow_count > 0);
        assert!(drained
            .iter()
            .any(|e| matches!(e, BrowserEvent::ProcessFailed { tab_id } if *tab_id == TabId(99))));
        assert!(drained.iter().any(|e| matches!(
            e,
            BrowserEvent::SuspendResult {
                tab_id,
                succeeded: false
            } if *tab_id == TabId(2)
        )));
    }
}
