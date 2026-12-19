use std::collections::{HashMap, VecDeque};
use std::path::Path;
use std::sync::{Arc, Mutex};

use webview2_com::Microsoft::Web::WebView2::Win32::{
    CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller,
    ICoreWebView2Environment, ICoreWebView2Environment8, ICoreWebView2_15, ICoreWebView2_3,
    ICoreWebView2_4, ICoreWebView2_8, COREWEBVIEW2_FAVICON_IMAGE_FORMAT_PNG,
    COREWEBVIEW2_KEY_EVENT_KIND_KEY_DOWN, COREWEBVIEW2_KEY_EVENT_KIND_SYSTEM_KEY_DOWN,
    COREWEBVIEW2_PERMISSION_KIND, COREWEBVIEW2_PERMISSION_KIND_CAMERA,
    COREWEBVIEW2_PERMISSION_KIND_CLIPBOARD_READ, COREWEBVIEW2_PERMISSION_KIND_GEOLOCATION,
    COREWEBVIEW2_PERMISSION_KIND_MICROPHONE,
    COREWEBVIEW2_PERMISSION_KIND_MULTIPLE_AUTOMATIC_DOWNLOADS,
    COREWEBVIEW2_PERMISSION_KIND_NOTIFICATIONS, COREWEBVIEW2_PERMISSION_KIND_OTHER_SENSORS,
    COREWEBVIEW2_PERMISSION_STATE_ALLOW, COREWEBVIEW2_PERMISSION_STATE_DEFAULT,
    COREWEBVIEW2_PERMISSION_STATE_DENY,
};
use webview2_com::{
    take_pwstr, AcceleratorKeyPressedEventHandler, CreateCoreWebView2ControllerCompletedHandler,
    CreateCoreWebView2EnvironmentCompletedHandler, DocumentTitleChangedEventHandler,
    DownloadStartingEventHandler, FaviconChangedEventHandler, GetFaviconCompletedHandler,
    HistoryChangedEventHandler, IsDocumentPlayingAudioChangedEventHandler,
    NavigationCompletedEventHandler, NavigationStartingEventHandler,
    NewWindowRequestedEventHandler, PermissionRequestedEventHandler, ProcessFailedEventHandler,
    SourceChangedEventHandler, TrySuspendCompletedHandler,
};
use windows::core::{Interface, HSTRING, PWSTR};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
use windows::Win32::System::Com::IStream;
use windows::Win32::System::WinRT::EventRegistrationToken;
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::core::downloads::sanitize_filename;
use crate::core::navigation::is_safe_navigation_uri;
use crate::core::permissions::{PermissionDecision, PermissionKind, PermissionsManager};
use crate::core::tab::TabId;

pub const WM_APP_BROWSER_EVENT: u32 = 0x8001;
const MAX_COALESCIBLE_EVENTS: usize = 256;

#[derive(Default)]
pub struct EventQueue {
    critical: VecDeque<BrowserEvent>,
    coalesced: VecDeque<BrowserEvent>,
    pub coalesced_count: u64,
    pub overflow_count: u64,
}

impl EventQueue {
    pub fn push(&mut self, event: BrowserEvent) {
        if event.is_critical() {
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
        uri: String,
    },
    SourceChanged {
        tab_id: TabId,
        uri: String,
    },
    HistoryChanged {
        tab_id: TabId,
        can_go_back: bool,
        can_go_forward: bool,
    },
    NavigationCompleted {
        tab_id: TabId,
        is_success: bool,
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
    DownloadStarted {
        tab_id: TabId,
        _filename: String,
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
                | Self::DownloadStarted { .. }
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
            let _ = self.controller.Close();
        }
    }
}

pub struct WebView2Host {
    hwnd: HWND,
    env: Option<ICoreWebView2Environment>,
    browser_pid: Option<u32>,
    controllers: HashMap<TabId, TabController>,
    pending_tabs: HashMap<TabId, String>,
    events: Arc<Mutex<EventQueue>>,
}

impl WebView2Host {
    #[allow(clippy::arc_with_non_send_sync)]
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            env: None,
            browser_pid: None,
            controllers: HashMap::new(),
            pending_tabs: HashMap::new(),
            events: Arc::new(Mutex::new(EventQueue::default())),
        }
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

        // NavigationStarting
        {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = NavigationStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { args.Uri(&mut uri_ptr) }.is_ok() {
                        let uri = take_pwstr(uri_ptr);
                        if !is_safe_navigation_uri(&uri) {
                            unsafe {
                                let _ = args.SetCancel(true);
                            }
                            return Ok(());
                        }
                        push_event(
                            &events,
                            hwnd,
                            BrowserEvent::NavigationStarting { tab_id, uri },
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
            let mut token = EventRegistrationToken::default();
            let handler = SourceChangedEventHandler::create(Box::new(move |sender, _| {
                if let Some(wv) = sender {
                    let mut uri_ptr = PWSTR::null();
                    if unsafe { wv.Source(&mut uri_ptr) }.is_ok() {
                        let uri = take_pwstr(uri_ptr);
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
            let mut token = EventRegistrationToken::default();
            let handler = NavigationCompletedEventHandler::create(Box::new(move |_, args| {
                let is_success = args
                    .and_then(|a| {
                        let mut ok = BOOL(0);
                        unsafe { a.IsSuccess(&mut ok) }.ok().map(|_| ok.as_bool())
                    })
                    .unwrap_or(false);
                push_event(
                    &events,
                    hwnd,
                    BrowserEvent::NavigationCompleted { tab_id, is_success },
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

        // PermissionRequested
        {
            let mut token = EventRegistrationToken::default();
            let handler = PermissionRequestedEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut raw_kind = COREWEBVIEW2_PERMISSION_KIND::default();
                    let mut user_initiated = BOOL(0);
                    unsafe {
                        let _ = args.PermissionKind(&mut raw_kind);
                        let _ = args.IsUserInitiated(&mut user_initiated);
                    }
                    let kind = map_permission_kind(raw_kind);
                    let decision = PermissionsManager::evaluate(kind, user_initiated.as_bool());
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

        // DownloadStarting (ICoreWebView2_4)
        if let Ok(wv4) = webview.cast::<ICoreWebView2_4>() {
            let events = Arc::clone(&self.events);
            let mut token = EventRegistrationToken::default();
            let handler = DownloadStartingEventHandler::create(Box::new(move |_, args| {
                if let Some(args) = args {
                    let mut path_ptr = PWSTR::null();
                    if unsafe { args.ResultFilePath(&mut path_ptr) }.is_ok() {
                        let raw_path = take_pwstr(path_ptr);
                        let safe_name = sanitize_filename(&raw_path);
                        push_event(
                            &events,
                            hwnd,
                            BrowserEvent::DownloadStarted {
                                tab_id,
                                _filename: safe_name,
                            },
                        );
                    }
                }
                Ok(())
            }));
            if unsafe { wv4.add_DownloadStarting(&handler, &mut token) }.is_ok() {
                tokens.download_starting = Some(token);
            }
        }

        tokens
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

    pub fn set_active_tab(&self, active_id: Option<TabId>, bounds: RECT, hide_all: bool) {
        for (&id, tc) in &self.controllers {
            let show = !hide_all && active_id == Some(id);
            unsafe {
                if show {
                    let _ = tc.controller.SetBounds(bounds);
                }
                let _ = tc.controller.SetIsVisible(show);
            }
        }
    }

    pub fn close_tab(&mut self, tab_id: TabId) {
        self.pending_tabs.remove(&tab_id);
        if let Some(tc) = self.controllers.remove(&tab_id) {
            tc.teardown();
        }
    }

    pub fn close_all(&mut self) {
        self.pending_tabs.clear();
        for (_, tc) in self.controllers.drain() {
            tc.teardown();
        }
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

fn is_browser_shortcut(vk: u32) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyState, VK_CONTROL, VK_D, VK_ESCAPE, VK_F11, VK_F12, VK_F5, VK_I, VK_L, VK_LEFT,
        VK_MENU, VK_R, VK_RIGHT, VK_SHIFT, VK_T, VK_TAB, VK_W,
    };
    let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
    let alt = unsafe { GetKeyState(VK_MENU.0 as i32) } < 0;

    if vk == VK_F11.0 as u32
        || vk == VK_F12.0 as u32
        || vk == VK_F5.0 as u32
        || (vk == VK_ESCAPE.0 as u32 && !ctrl && !alt)
    {
        return true;
    }
    if shift && vk == VK_ESCAPE.0 as u32 {
        return true;
    }
    if ctrl
        && matches!(
            vk as u16,
            x if x == VK_T.0
                || x == VK_W.0
                || x == VK_L.0
                || x == VK_R.0
                || x == VK_TAB.0
                || x == VK_I.0
        )
    {
        return true;
    }
    if alt && matches!(vk as u16, x if x == VK_D.0 || x == VK_LEFT.0 || x == VK_RIGHT.0) {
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
            is_success: true,
        });
        let drained = q.drain_all();
        assert_eq!(drained.len(), 2);
    }
}
