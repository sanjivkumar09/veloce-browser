use windows::core::w;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
use windows::Win32::Graphics::Gdi::{
    CreateSolidBrush, DeleteObject, SetBkColor, SetTextColor, HBRUSH, HDC, HFONT,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{EnableWindow, SetFocus};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW,
    GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW, LoadCursorW,
    RegisterClassW, SendMessageW, SetWindowLongPtrW, ShowWindow, TranslateMessage, ES_AUTOHSCROLL,
    GWLP_USERDATA, IDC_ARROW, MSG, SW_SHOW, WM_CLOSE, WM_COMMAND, WM_CTLCOLOREDIT,
    WM_CTLCOLORSTATIC, WM_NCDESTROY, WM_SETFONT, WNDCLASSW, WS_CAPTION, WS_CHILD, WS_POPUP,
    WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};

use crate::core::bookmarks::{BookmarkFolder, BookmarkItem};
use crate::core::branding::BRANDING;
use crate::core::browsing_data::ClearTimeRange;
use crate::core::downloads::{
    format_bytes, format_eta, format_speed, DownloadRecord, DownloadStatus, FileCategory,
};
use crate::core::history::HistoryEntry;
use crate::core::importer::ExternalBrowser;
use crate::core::navigation::SearchEngine;
use crate::core::profile::ProfileInfo;
use crate::core::resource_manager::PerformanceProfile;
use crate::core::settings::{BrowserSettings, StartupBehavior, TabLayoutMode};
use crate::core::shield::ShieldMode;
use crate::core::shortcuts::BrowserCommand;
use crate::core::theme::{
    rgb_to_colorref, BackdropStyle, LightThemeVariant, MotionIntensity, NewTabStyle, ThemeMode,
    ThemePalette, UiDensity, ACCENT_PRESETS,
};
use crate::core::workspace::Workspace;
use crate::ui::chrome::{pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};
use crate::ui::manager_window::{ManagerAction, ManagerTab};
use crate::ui::migration_ui::{paint_welcome_and_wizard, MigrationAction, MigrationWizardState};
use crate::ui::settings_window::{SettingsCategory, SettingsCmd};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InternalPageKind {
    Welcome,
    Settings,
    Library(ManagerTab),
    Profiles,
    Performance,
}

impl InternalPageKind {
    pub fn from_url(url: &str) -> Option<Self> {
        let lower = url.trim().to_ascii_lowercase();
        let scheme = format!("{}://", BRANDING.internal_scheme);
        let rest = lower.strip_prefix(&scheme)?;
        let host = rest.trim_end_matches('/');
        match host {
            "welcome" | "onboarding" => Some(Self::Welcome),
            "settings" => Some(Self::Settings),
            "library" | "bookmarks" => Some(Self::Library(ManagerTab::Bookmarks)),
            "history" => Some(Self::Library(ManagerTab::History)),
            "downloads" => Some(Self::Library(ManagerTab::Downloads)),
            "profiles" => Some(Self::Profiles),
            "performance" => Some(Self::Performance),
            _ => None,
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Welcome => "Welcome to Veloce",
            Self::Settings => "Settings",
            Self::Library(ManagerTab::Bookmarks) => "Bookmarks — Library",
            Self::Library(ManagerTab::History) => "History — Library",
            Self::Library(ManagerTab::Downloads) => "Downloads — Library",
            Self::Library(ManagerTab::ProfilesAndImport) => "Library",
            Self::Profiles => "Profiles",
            Self::Performance => "Performance — Veloce",
        }
    }
}

#[derive(Debug, Clone)]
#[allow(dead_code)]
pub enum ProfileAction {
    CreateProfile,
    RenameProfile(String),
    CycleProfileIcon(String),
    SetProfileColor(String, u32),
    LaunchProfile(String),
    DeleteProfile(String),
    OpenGuestWindow,
    ImportFromBrowser(ExternalBrowser),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ThemeGalleryFilter {
    #[default]
    All,
    Light,
    Dark,
    Favorites,
    MyThemes,
}

impl ThemeGalleryFilter {
    pub const ALL: [Self; 5] = [
        Self::All,
        Self::Light,
        Self::Dark,
        Self::Favorites,
        Self::MyThemes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Favorites => "Favorites",
            Self::MyThemes => "My Themes",
        }
    }
}

#[derive(Debug, Clone)]
pub enum InternalHitAction {
    SelectSettingsCat(SettingsCategory),
    Settings(SettingsCmd),
    SetGalleryFilter(ThemeGalleryFilter),
    ToggleFavoriteTheme(crate::core::theme::VeloceThemePreset),
    ApplyCustomTheme(String),
    DeleteCustomTheme(String),
    SelectLibraryTab(ManagerTab),
    SelectBookmarkFolder(Option<i64>),
    ToggleBookmarkSort,
    SelectLibraryRow(usize),
    RenameBookmark(i64),
    Library(ManagerAction),
    Profile(ProfileAction),
    Migration(MigrationAction),
    PerfSuspendEligible,
    FocusSearch,
    ToggleShowWorkspaceSwitcher,
    SetLightVariant(LightThemeVariant),
    ChooseWallpaper,
    #[allow(dead_code)]
    ClearWallpaper,
    ToggleAskWhereToSave,
    ChooseDownloadFolder,
    ToggleClearData(crate::core::browsing_data::DataKind),
}

#[derive(Default)]
#[allow(dead_code)]
pub struct InternalPageState {
    pub settings_cat: SettingsCategory,
    pub settings_search: String,
    pub gallery_filter: ThemeGalleryFilter,
    pub clear_selection: crate::core::browsing_data::BrowsingDataSelection,
    pub clearing: bool,
    pub settings_scroll: i32,
    pub settings_max_scroll: i32,
    pub library_tab: ManagerTab,
    pub library_search: String,
    pub library_scroll: i32,
    pub library_max_scroll: i32,
    pub library_selected: Option<i64>,
    pub bookmark_folder_filter: Option<i64>,
    pub bookmark_sort_az: bool,
    pub folders: Vec<BookmarkFolder>,
    pub bookmarks: Vec<BookmarkItem>,
    pub history: Vec<HistoryEntry>,
    pub downloads: Vec<DownloadRecord>,
    pub profiles: Vec<ProfileInfo>,
    pub active_profile_id: String,
    pub status_message: String,
    pub error_message: Option<String>,
    pub migration: MigrationWizardState,
    pub perf_snapshot: Option<crate::ui::task_manager::TaskManagerSnapshot>,
    pub hit_rects: Vec<(RECT, InternalHitAction)>,
    pub search_box_rect: RECT,
    pub viewport_rect: RECT,
}

impl InternalPageState {
    pub fn row_key(&self, index: usize) -> Option<i64> {
        match self.library_tab {
            ManagerTab::Bookmarks => self.bookmarks.get(index).map(|b| b.id),
            ManagerTab::History => self.history.get(index).map(|v| v.id),
            ManagerTab::Downloads => self.downloads.get(index).map(|d| d.id as i64),
            ManagerTab::ProfilesAndImport => None,
        }
    }
    pub fn contains_row(&self, key: i64) -> bool {
        match self.library_tab {
            ManagerTab::Bookmarks => self.bookmarks.iter().any(|b| b.id == key),
            ManagerTab::History => self.history.iter().any(|v| v.id == key),
            ManagerTab::Downloads => self.downloads.iter().any(|d| d.id as i64 == key),
            ManagerTab::ProfilesAndImport => false,
        }
    }
}

pub const PROFILE_ICONS: [&str; 6] = ["◉", "◈", "★", "◆", "▲", "●"];

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_internal_page_d2d(
    d2d: &mut D2dRenderer,
    kind: InternalPageKind,
    area: RECT,
    dpi: u32,
    palette: &ThemePalette,
    settings: &BrowserSettings,
    workspaces: &[Workspace],
    is_private: bool,
    st: &mut InternalPageState,
) {
    st.hit_rects.clear();
    st.search_box_rect = RECT::default();
    st.viewport_rect = area;
    let dpi_s = (dpi as f32 / 96.0).max(1.0);

    d2d.push_clip(area);
    d2d.fill_rect(area, palette.page_bg, 1.0);

    let sidebar_w = scale_px(230, dpi).min((area.right - area.left) / 3);
    let sidebar_r = RECT {
        left: area.left,
        top: area.top,
        right: area.left + sidebar_w,
        bottom: area.bottom,
    };
    d2d.fill_rect(sidebar_r, palette.surface_subtle, 1.0);
    d2d.fill_rect(
        RECT {
            left: sidebar_r.right - 1,
            top: area.top,
            right: sidebar_r.right,
            bottom: area.bottom,
        },
        palette.border_subtle,
        1.0,
    );

    let main_r = RECT {
        left: sidebar_r.right,
        top: area.top,
        right: area.right,
        bottom: area.bottom,
    };

    match kind {
        InternalPageKind::Welcome => {
            let mut mig_hits = Vec::new();
            paint_welcome_and_wizard(
                d2d,
                &st.migration,
                &st.profiles,
                area,
                dpi,
                palette,
                &mut mig_hits,
            );
            for (r, act) in mig_hits {
                st.hit_rects.push((r, InternalHitAction::Migration(act)));
            }
        }
        InternalPageKind::Settings => {
            paint_settings_page(
                d2d, sidebar_r, main_r, dpi, dpi_s, palette, settings, workspaces, st,
            );
        }
        InternalPageKind::Library(_) => {
            paint_library_page(d2d, sidebar_r, main_r, dpi, dpi_s, palette, is_private, st);
        }
        InternalPageKind::Profiles => {
            paint_profiles_page(d2d, sidebar_r, main_r, dpi, dpi_s, palette, st);
        }
        InternalPageKind::Performance => {
            paint_performance_page(d2d, main_r, dpi, dpi_s, palette, settings, st);
        }
    }
    for (r, _) in &mut st.hit_rects {
        r.left = r.left.max(area.left);
        r.top = r.top.max(area.top);
        r.right = r.right.min(area.right);
        r.bottom = r.bottom.min(area.bottom);
    }
    st.hit_rects
        .retain(|(r, _)| r.right > r.left && r.bottom > r.top);
    d2d.pop_clip();
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_performance_page(
    d2d: &mut D2dRenderer,
    main_r: RECT,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    settings: &BrowserSettings,
    st: &mut InternalPageState,
) {
    let pad = scale_px(24, dpi);
    let left = main_r.left + pad;
    let right = (main_r.right - pad).max(left + 200);
    let mut y = main_r.top + pad;

    d2d.draw_text_scaled(
        "Veloce Performance Engine",
        RECT {
            left,
            top: y,
            right,
            bottom: y + scale_px(32, dpi),
        },
        palette.text_primary,
        1.0,
        TextStyle::Heading,
        TextAlign::Left,
        dpi_s,
    );
    y += scale_px(42, dpi);

    if let Some(ref snap) = st.perf_snapshot {
        let sleeping = snap
            .rows
            .iter()
            .filter(|r| r.state == "Suspended" || r.state == "Discarded")
            .count();
        let active = snap.rows.len().saturating_sub(sleeping);
        let cards = [
            (
                "Process-Tree Private Memory",
                format!(
                    "{:.1} MB",
                    snap.metrics.total_private_bytes as f64 / (1024.0 * 1024.0)
                ),
            ),
            (
                "Total Working Set",
                format!(
                    "{:.1} MB",
                    snap.metrics.total_working_set_bytes as f64 / (1024.0 * 1024.0)
                ),
            ),
            (
                "CPU & Processes",
                format!(
                    "{:.1}%  •  {} procs",
                    snap.metrics.cpu_percent, snap.metrics.process_count
                ),
            ),
            (
                "System RAM & Tabs",
                format!(
                    "{}% load ({} MB free)  •  {} active / {} sleeping",
                    snap.sys_mem.load_percent, snap.sys_mem.available_phys_mb, active, sleeping
                ),
            ),
        ];
        for (k, v) in cards {
            let row = RECT {
                left,
                top: y,
                right,
                bottom: y + scale_px(34, dpi),
            };
            d2d.fill_rounded_rect(row, 8.0 * dpi_s, palette.surface_elevated, 0.9);
            d2d.draw_text_scaled(
                k,
                RECT {
                    left: row.left + scale_px(12, dpi),
                    top: row.top,
                    right: row.left + scale_px(260, dpi),
                    bottom: row.bottom,
                },
                palette.text_muted,
                1.0,
                TextStyle::Body,
                TextAlign::Left,
                dpi_s,
            );
            d2d.draw_text_scaled(
                &v,
                RECT {
                    left: row.left + scale_px(260, dpi),
                    top: row.top,
                    right: row.right - scale_px(12, dpi),
                    bottom: row.bottom,
                },
                palette.text_primary,
                1.0,
                TextStyle::BodySemiBold,
                TextAlign::Right,
                dpi_s,
            );
            y += scale_px(40, dpi);
        }
    }

    y += scale_px(10, dpi);
    let mut bx = left;
    for prof in crate::core::resource_manager::PerformanceProfile::ALL {
        let bw = scale_px(155, dpi);
        let active = settings.performance_profile == prof;
        draw_pill_btn(
            d2d,
            RECT {
                left: bx,
                top: y,
                right: bx + bw,
                bottom: y + scale_px(32, dpi),
            },
            prof.label(),
            active,
            false,
            dpi_s,
            palette,
            &mut st.hit_rects,
            InternalHitAction::Settings(SettingsCmd::SetPerfProfile(prof)),
        );
        bx += bw + scale_px(10, dpi);
    }
    draw_pill_btn(
        d2d,
        RECT {
            left: bx,
            top: y,
            right: bx + scale_px(190, dpi),
            bottom: y + scale_px(32, dpi),
        },
        "Suspend Eligible Tabs",
        false,
        false,
        dpi_s,
        palette,
        &mut st.hit_rects,
        InternalHitAction::PerfSuspendEligible,
    );
}

pub fn hit_test_internal_page(st: &InternalPageState, x: i32, y: i32) -> Option<InternalHitAction> {
    if !pt_in_rect(st.viewport_rect, x, y) {
        return None;
    }
    if pt_in_rect(st.search_box_rect, x, y) {
        return Some(InternalHitAction::FocusSearch);
    }
    for (r, act) in st.hit_rects.iter().rev() {
        if pt_in_rect(*r, x, y) {
            return Some(act.clone());
        }
    }
    None
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_search_box(
    d2d: &mut D2dRenderer,
    r: RECT,
    query: &str,
    placeholder: &str,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    st: &mut InternalPageState,
) {
    st.search_box_rect = r;
    d2d.fill_rounded_rect(r, 8.0 * dpi_s, palette.input_bg, 1.0);
    d2d.stroke_rounded_rect(r, 8.0 * dpi_s, palette.input_border, 1.0, 1.0);
    let icon_r = RECT {
        left: r.left + scale_px(10, dpi),
        top: r.top,
        right: r.left + scale_px(28, dpi),
        bottom: r.bottom,
    };
    d2d.draw_icon(VectorIcon::Search, icon_r, palette.icon_muted, 1.0, dpi_s);
    let text_r = RECT {
        left: icon_r.right + scale_px(6, dpi),
        top: r.top,
        right: r.right - scale_px(10, dpi),
        bottom: r.bottom,
    };
    let (txt, col) = if query.is_empty() {
        (placeholder, palette.text_muted)
    } else {
        (query, palette.text_primary)
    };
    d2d.draw_text_scaled(
        txt,
        text_r,
        col,
        1.0,
        TextStyle::Body,
        TextAlign::Left,
        dpi_s,
    );
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_pill_btn(
    d2d: &mut D2dRenderer,
    r: RECT,
    label: &str,
    active: bool,
    danger: bool,
    dpi_s: f32,
    palette: &ThemePalette,
    hit_rects: &mut Vec<(RECT, InternalHitAction)>,
    action: InternalHitAction,
) {
    let (bg, fg, border, fill_alpha) = if active {
        (palette.accent, palette.accent, palette.accent, 0.14)
    } else if danger {
        (palette.card_bg, palette.danger, palette.danger, 1.0)
    } else {
        (palette.card_bg, palette.text_primary, palette.border, 1.0)
    };
    if active {
        d2d.fill_rounded_rect(r, 7.0 * dpi_s, palette.card_bg, 1.0);
    }
    d2d.fill_rounded_rect(r, 7.0 * dpi_s, bg, fill_alpha);
    d2d.stroke_rounded_rect(r, 7.0 * dpi_s, border, 1.0, if active { 1.5 } else { 1.0 });
    d2d.draw_text_scaled(
        label,
        r,
        fg,
        1.0,
        if active {
            TextStyle::BodySemiBold
        } else {
            TextStyle::Caption
        },
        TextAlign::Center,
        dpi_s,
    );
    hit_rects.push((r, action));
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_switch(
    d2d: &mut D2dRenderer,
    r: RECT,
    on: bool,
    dpi: u32,
    _dpi_s: f32,
    palette: &ThemePalette,
    hit_rects: &mut Vec<(RECT, InternalHitAction)>,
    action: InternalHitAction,
) {
    let track_w = scale_px(42, dpi);
    let track_h = scale_px(22, dpi);
    let tr = RECT {
        left: r.right - track_w,
        top: r.top + ((r.bottom - r.top) - track_h) / 2,
        right: r.right,
        bottom: r.top + ((r.bottom - r.top) - track_h) / 2 + track_h,
    };
    let bg = if on { palette.accent } else { palette.border };
    d2d.fill_rounded_rect(tr, (track_h as f32) * 0.5, bg, 1.0);
    let knob = scale_px(16, dpi);
    let pad = scale_px(3, dpi);
    let kx = if on {
        tr.right - knob - pad
    } else {
        tr.left + pad
    };
    let kr = RECT {
        left: kx,
        top: tr.top + pad,
        right: kx + knob,
        bottom: tr.top + pad + knob,
    };
    d2d.fill_rounded_rect(kr, (knob as f32) * 0.5, rgb_to_colorref(0xFFFFFF), 1.0);
    hit_rects.push((tr, action));
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_toggle_row(
    d2d: &mut D2dRenderer,
    left: i32,
    right: i32,
    main_r: RECT,
    y: &mut i32,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    hit_rects: &mut Vec<(RECT, InternalHitAction)>,
    title: &str,
    desc: &str,
    on: bool,
    act: InternalHitAction,
) {
    let row_h = scale_px(54, dpi);
    if *y + row_h > main_r.top && *y < main_r.bottom {
        let card = RECT {
            left,
            top: *y,
            right,
            bottom: *y + row_h,
        };
        d2d.fill_rounded_rect(card, 10.0 * dpi_s, palette.card_bg, 1.0);
        d2d.stroke_rounded_rect(card, 10.0 * dpi_s, palette.border_subtle, 1.0, 1.0);
        d2d.draw_text_scaled(
            title,
            RECT {
                left: left + scale_px(14, dpi),
                top: *y + scale_px(8, dpi),
                right: right - scale_px(70, dpi),
                bottom: *y + scale_px(28, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        d2d.draw_text_scaled(
            desc,
            RECT {
                left: left + scale_px(14, dpi),
                top: *y + scale_px(28, dpi),
                right: right - scale_px(70, dpi),
                bottom: *y + scale_px(48, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        draw_toggle_switch(
            d2d,
            RECT {
                left: right - scale_px(60, dpi),
                top: *y,
                right: right - scale_px(14, dpi),
                bottom: *y + row_h,
            },
            on,
            dpi,
            dpi_s,
            palette,
            hit_rects,
            act,
        );
    }
    *y += row_h + scale_px(10, dpi);
}

#[allow(clippy::too_many_arguments)]
unsafe fn draw_section_hdr(
    d2d: &mut D2dRenderer,
    left: i32,
    right: i32,
    main_r: RECT,
    y: &mut i32,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    label: &str,
) {
    if *y + scale_px(24, dpi) > main_r.top && *y < main_r.bottom {
        d2d.draw_text_scaled(
            label,
            RECT {
                left,
                top: *y,
                right,
                bottom: *y + scale_px(22, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
    }
    *y += scale_px(28, dpi);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_settings_page(
    d2d: &mut D2dRenderer,
    sidebar_r: RECT,
    main_r: RECT,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    settings: &BrowserSettings,
    workspaces: &[Workspace],
    st: &mut InternalPageState,
) {
    let pad = scale_px(16, dpi);
    let mut sy = sidebar_r.top + pad;

    d2d.draw_text_scaled(
        "Settings",
        RECT {
            left: sidebar_r.left + pad,
            top: sy,
            right: sidebar_r.right - pad,
            bottom: sy + scale_px(28, dpi),
        },
        palette.text_primary,
        1.0,
        TextStyle::Title,
        TextAlign::Left,
        dpi_s,
    );
    sy += scale_px(36, dpi);

    let settings_search = st.settings_search.clone();
    draw_search_box(
        d2d,
        RECT {
            left: sidebar_r.left + pad,
            top: sy,
            right: sidebar_r.right - pad,
            bottom: sy + scale_px(32, dpi),
        },
        &settings_search,
        "Search settings...",
        dpi,
        dpi_s,
        palette,
        st,
    );
    sy += scale_px(44, dpi);

    let q = st.settings_search.trim().to_ascii_lowercase();
    for cat in SettingsCategory::ALL {
        let label = if cat == SettingsCategory::About {
            format!("About {}", BRANDING.display_name)
        } else {
            cat.label().to_string()
        };
        if !q.is_empty() && !label.to_ascii_lowercase().contains(&q) {
            continue;
        }
        let item_r = RECT {
            left: sidebar_r.left + scale_px(10, dpi),
            top: sy,
            right: sidebar_r.right - scale_px(10, dpi),
            bottom: sy + scale_px(34, dpi),
        };
        let active = st.settings_cat == cat;
        if active {
            d2d.fill_rounded_rect(item_r, 8.0 * dpi_s, palette.accent, 0.14);
        }
        d2d.draw_text_scaled(
            &label,
            RECT {
                left: item_r.left + scale_px(12, dpi),
                top: item_r.top,
                right: item_r.right - scale_px(8, dpi),
                bottom: item_r.bottom,
            },
            if active {
                palette.accent
            } else {
                palette.text_primary
            },
            1.0,
            if active {
                TextStyle::BodySemiBold
            } else {
                TextStyle::Body
            },
            TextAlign::Left,
            dpi_s,
        );
        st.hit_rects
            .push((item_r, InternalHitAction::SelectSettingsCat(cat)));
        sy += scale_px(38, dpi);
    }

    // Main content column (centered max 760px)
    let avail_w = (main_r.right - main_r.left).max(320);
    let content_w = scale_px(760, dpi).min(avail_w - pad * 2);
    let left = main_r.left + (avail_w - content_w) / 2;
    let right = left + content_w;
    let mut y = main_r.top + scale_px(24, dpi) - st.settings_scroll.max(0);
    d2d.push_clip(main_r);

    let cat_title = if st.settings_cat == SettingsCategory::About {
        format!("About {}", BRANDING.full_name)
    } else {
        st.settings_cat.label().to_string()
    };
    if y >= main_r.top - scale_px(40, dpi) {
        d2d.draw_text_scaled(
            &cat_title,
            RECT {
                left,
                top: y,
                right,
                bottom: y + scale_px(32, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::Title,
            TextAlign::Left,
            dpi_s,
        );
    }
    y += scale_px(44, dpi);

    let hit_rects = &mut st.hit_rects;
    let active_cat = st.settings_cat;
    let toggle_row = |d2d: &mut D2dRenderer,
                      y: &mut i32,
                      hit_rects: &mut Vec<(RECT, InternalHitAction)>,
                      title: &str,
                      desc: &str,
                      on: bool,
                      act: InternalHitAction| {
        draw_toggle_row(
            d2d, left, right, main_r, y, dpi, dpi_s, palette, hit_rects, title, desc, on, act,
        );
    };
    let section_hdr = |d2d: &mut D2dRenderer, y: &mut i32, label: &str| {
        draw_section_hdr(d2d, left, right, main_r, y, dpi, dpi_s, palette, label);
    };

    match active_cat {
        SettingsCategory::Appearance => {
            section_hdr(d2d, &mut y, "Live Browser Preview & Color Mode");
            let live_h = scale_px(96, dpi);
            if y + live_h > main_r.top && y < main_r.bottom {
                crate::ui::customization_studio::draw_mini_browser_preview(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + content_w.min(scale_px(320, dpi)),
                        bottom: y + live_h,
                    },
                    palette,
                    palette,
                    "Current Active Appearance",
                    true,
                    dpi,
                    dpi_s,
                    hit_rects,
                    InternalHitAction::SelectSettingsCat(SettingsCategory::Appearance),
                );
            }
            y += live_h + scale_px(14, dpi);

            let card_w = ((content_w - scale_px(24, dpi)) / 3).max(scale_px(100, dpi));
            let seg_h = scale_px(34, dpi);
            if y + seg_h > main_r.top && y < main_r.bottom {
                for (i, mode) in ThemeMode::ALL.iter().enumerate() {
                    let cx = left + i as i32 * (card_w + scale_px(12, dpi));
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: cx,
                            top: y,
                            right: cx + card_w,
                            bottom: y + seg_h,
                        },
                        mode.label(),
                        settings.theme_mode == *mode && settings.theme_preset.is_none(),
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetTheme(*mode)),
                    );
                }
            }
            y += seg_h + scale_px(18, dpi);

            section_hdr(d2d, &mut y, "Theme Gallery (12 Curated Themes)");
            section_hdr(d2d, &mut y, "Theme Gallery");
            let mut fx = left;
            let f_h = scale_px(28, dpi);
            let f_gap = scale_px(8, dpi);
            for f in ThemeGalleryFilter::ALL {
                let lbl = f.label();
                let fw = ((lbl.chars().count() as i32 * scale_px(8, dpi)) + scale_px(26, dpi))
                    .clamp(scale_px(64, dpi), content_w);
                if fx > left && fx + fw > right {
                    fx = left;
                    y += f_h + scale_px(8, dpi);
                }
                let fr = RECT {
                    left: fx,
                    top: y,
                    right: (fx + fw).min(right),
                    bottom: y + f_h,
                };
                if fr.bottom > main_r.top && fr.top < main_r.bottom {
                    draw_pill_btn(
                        d2d,
                        fr,
                        lbl,
                        st.gallery_filter == f,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::SetGalleryFilter(f),
                    );
                }
                fx += fw + f_gap;
            }
            y += f_h + scale_px(10, dpi);

            if st.gallery_filter == ThemeGalleryFilter::MyThemes {
                if settings.custom_themes.is_empty() {
                    if y + scale_px(28, dpi) > main_r.top && y < main_r.bottom {
                        d2d.draw_text_scaled(
                            "No saved custom themes yet. Save your current look below.",
                            RECT {
                                left,
                                top: y,
                                right,
                                bottom: y + scale_px(24, dpi),
                            },
                            palette.text_muted,
                            1.0,
                            TextStyle::Caption,
                            TextAlign::Left,
                            dpi_s,
                        );
                    }
                    y += scale_px(32, dpi);
                } else {
                    for ct in &settings.custom_themes {
                        let row_h = scale_px(40, dpi);
                        if y + row_h > main_r.top && y < main_r.bottom {
                            let is_active =
                                settings.custom_theme_id.as_deref() == Some(ct.id.as_str());
                            let card = RECT {
                                left,
                                top: y,
                                right: (left + scale_px(420, dpi)).min(right),
                                bottom: y + row_h,
                            };
                            d2d.fill_rounded_rect(card, 8.0 * dpi_s, palette.surface_subtle, 1.0);
                            d2d.stroke_rounded_rect(
                                card,
                                8.0 * dpi_s,
                                if is_active {
                                    palette.accent
                                } else {
                                    palette.border
                                },
                                1.0,
                                if is_active { 1.5 } else { 1.0 },
                            );
                            d2d.fill_rounded_rect(
                                RECT {
                                    left: card.left + scale_px(10, dpi),
                                    top: card.top + scale_px(10, dpi),
                                    right: card.left + scale_px(30, dpi),
                                    bottom: card.top + scale_px(30, dpi),
                                },
                                10.0 * dpi_s,
                                rgb_to_colorref(ct.accent_rgb),
                                1.0,
                            );
                            d2d.draw_text_scaled(
                                &ct.name,
                                RECT {
                                    left: card.left + scale_px(40, dpi),
                                    top: card.top,
                                    right: card.right - scale_px(140, dpi),
                                    bottom: card.bottom,
                                },
                                palette.text_primary,
                                1.0,
                                TextStyle::Body,
                                TextAlign::Left,
                                dpi_s,
                            );
                            draw_pill_btn(
                                d2d,
                                RECT {
                                    left: card.right - scale_px(136, dpi),
                                    top: card.top + scale_px(6, dpi),
                                    right: card.right - scale_px(72, dpi),
                                    bottom: card.bottom - scale_px(6, dpi),
                                },
                                if is_active { "Active" } else { "Apply" },
                                is_active,
                                false,
                                dpi_s,
                                palette,
                                hit_rects,
                                InternalHitAction::ApplyCustomTheme(ct.id.clone()),
                            );
                            draw_pill_btn(
                                d2d,
                                RECT {
                                    left: card.right - scale_px(66, dpi),
                                    top: card.top + scale_px(6, dpi),
                                    right: card.right - scale_px(8, dpi),
                                    bottom: card.bottom - scale_px(6, dpi),
                                },
                                "Delete",
                                false,
                                false,
                                dpi_s,
                                palette,
                                hit_rects,
                                InternalHitAction::DeleteCustomTheme(ct.id.clone()),
                            );
                        }
                        y += row_h + scale_px(8, dpi);
                    }
                }
            } else {
                let filtered_presets: Vec<crate::core::theme::VeloceThemePreset> =
                    crate::core::theme::VeloceThemePreset::ALL
                        .iter()
                        .copied()
                        .filter(|p| {
                            let is_dark = ThemePalette::from_preset(*p).is_dark;
                            match st.gallery_filter {
                                ThemeGalleryFilter::All => true,
                                ThemeGalleryFilter::Light => !is_dark,
                                ThemeGalleryFilter::Dark => is_dark,
                                ThemeGalleryFilter::Favorites => {
                                    settings.favorite_themes.contains(p)
                                }
                                ThemeGalleryFilter::MyThemes => false,
                            }
                        })
                        .collect();
                if filtered_presets.is_empty() {
                    if y + scale_px(28, dpi) > main_r.top && y < main_r.bottom {
                        d2d.draw_text_scaled(
                            "No themes match this filter yet.",
                            RECT {
                                left,
                                top: y,
                                right,
                                bottom: y + scale_px(24, dpi),
                            },
                            palette.text_muted,
                            1.0,
                            TextStyle::Caption,
                            TextAlign::Left,
                            dpi_s,
                        );
                    }
                    y += scale_px(32, dpi);
                } else {
                    let cols = if content_w >= scale_px(640, dpi) {
                        4
                    } else {
                        3
                    };
                    let gap = scale_px(12, dpi);
                    let gal_w = ((content_w - gap * (cols - 1)) / cols).max(scale_px(120, dpi));
                    let gal_h = scale_px(82, dpi);
                    let rows = (filtered_presets.len() as i32 + cols - 1) / cols;
                    for (i, preset) in filtered_presets.iter().enumerate() {
                        let c = (i as i32) % cols;
                        let r = (i as i32) / cols;
                        let gx = left + c * (gal_w + gap);
                        let gy = y + r * (gal_h + gap);
                        if gy + gal_h > main_r.top && gy < main_r.bottom {
                            let preview_pal = ThemePalette::from_preset(*preset);
                            crate::ui::customization_studio::draw_mini_browser_preview(
                                d2d,
                                RECT {
                                    left: gx,
                                    top: gy,
                                    right: gx + gal_w,
                                    bottom: gy + gal_h,
                                },
                                &preview_pal,
                                palette,
                                preset.label(),
                                settings.theme_preset == Some(*preset),
                                dpi,
                                dpi_s,
                                hit_rects,
                                InternalHitAction::Settings(SettingsCmd::SelectThemePreset(
                                    *preset,
                                )),
                            );
                            let fav = settings.favorite_themes.contains(preset);
                            let fav_r = RECT {
                                left: gx + gal_w - scale_px(24, dpi),
                                top: gy + scale_px(4, dpi),
                                right: gx + gal_w - scale_px(4, dpi),
                                bottom: gy + scale_px(22, dpi),
                            };
                            d2d.draw_text_scaled(
                                if fav { "★" } else { "☆" },
                                fav_r,
                                if fav {
                                    palette.accent
                                } else {
                                    palette.text_muted
                                },
                                1.0,
                                TextStyle::Caption,
                                TextAlign::Center,
                                dpi_s,
                            );
                            hit_rects
                                .push((fav_r, InternalHitAction::ToggleFavoriteTheme(*preset)));
                        }
                    }
                    y += rows * (gal_h + gap) + scale_px(6, dpi);
                }
            }
            if y + scale_px(32, dpi) > main_r.top && y < main_r.bottom {
                draw_pill_btn(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + scale_px(210, dpi),
                        bottom: y + scale_px(30, dpi),
                    },
                    "Save Current as Custom Theme...",
                    false,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::SaveCustomTheme),
                );
            }
            y += scale_px(42, dpi);

            section_hdr(d2d, &mut y, "Light Theme Style");
            let lv_h = scale_px(30, dpi);
            let lv_w = scale_px(136, dpi);
            if y + lv_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                for v in LightThemeVariant::ALL {
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + lv_w,
                            bottom: y + lv_h,
                        },
                        v.label(),
                        settings.light_variant == v,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::SetLightVariant(v),
                    );
                    px += lv_w + scale_px(10, dpi);
                }
            }
            y += lv_h + scale_px(18, dpi);

            section_hdr(d2d, &mut y, "Accent Color");
            let sw_sz = scale_px(32, dpi);
            if y + sw_sz > main_r.top && y < main_r.bottom {
                for (i, acc) in ACCENT_PRESETS.iter().enumerate() {
                    let sx = left + i as i32 * (sw_sz + scale_px(12, dpi));
                    let sr = RECT {
                        left: sx,
                        top: y,
                        right: sx + sw_sz,
                        bottom: y + sw_sz,
                    };
                    let active = settings.accent_rgb == acc.rgb;
                    d2d.fill_rounded_rect(sr, (sw_sz as f32) * 0.5, rgb_to_colorref(acc.rgb), 1.0);
                    if active {
                        d2d.stroke_rounded_rect(
                            sr,
                            (sw_sz as f32) * 0.5,
                            palette.text_primary,
                            1.0,
                            2.5,
                        );
                    }
                    hit_rects.push((
                        sr,
                        InternalHitAction::Settings(SettingsCmd::SetAccent(acc.rgb)),
                    ));
                }
            }
            y += sw_sz + scale_px(18, dpi);

            section_hdr(d2d, &mut y, "Tab Layout & Density");
            let pill_h = scale_px(32, dpi);
            let pill_w = scale_px(136, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                for layout_m in TabLayoutMode::ALL {
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + pill_w,
                            bottom: y + pill_h,
                        },
                        layout_m.label(),
                        settings.tab_layout == layout_m,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetTabLayout(layout_m)),
                    );
                    px += pill_w + scale_px(10, dpi);
                }
                for dens in UiDensity::ALL {
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + pill_w,
                            bottom: y + pill_h,
                        },
                        dens.label(),
                        settings.density == dens,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetDensity(dens)),
                    );
                    px += pill_w + scale_px(10, dpi);
                }
            }
            y += pill_h + scale_px(18, dpi);

            let draw_wrapped_pills =
                |d2d: &mut D2dRenderer,
                 y: &mut i32,
                 hit_rects: &mut Vec<(RECT, InternalHitAction)>,
                 items: Vec<(&str, bool, InternalHitAction)>| {
                    let mut px = left;
                    let gap = scale_px(10, dpi);
                    let row_h = pill_h;
                    let mut row_used = false;
                    for (lbl, active, act) in items {
                        let bw = ((lbl.chars().count() as i32 * scale_px(8, dpi))
                            + scale_px(28, dpi))
                        .clamp(scale_px(88, dpi), content_w);
                        if row_used && px + bw > right {
                            px = left;
                            *y += row_h + scale_px(8, dpi);
                        }
                        let pr = RECT {
                            left: px,
                            top: *y,
                            right: (px + bw).min(right),
                            bottom: *y + row_h,
                        };
                        if pr.bottom > main_r.top && pr.top < main_r.bottom {
                            draw_pill_btn(
                                d2d, pr, lbl, active, false, dpi_s, palette, hit_rects, act,
                            );
                        }
                        px += bw + gap;
                        row_used = true;
                    }
                    if row_used {
                        *y += row_h + scale_px(16, dpi);
                    }
                };

            section_hdr(d2d, &mut y, "Tab Shape");
            draw_wrapped_pills(
                d2d,
                &mut y,
                hit_rects,
                crate::core::settings::TabShape::ALL
                    .iter()
                    .map(|&shape| {
                        (
                            shape.label(),
                            settings.tab_shape == shape,
                            InternalHitAction::Settings(SettingsCmd::SetTabShape(shape)),
                        )
                    })
                    .collect(),
            );

            section_hdr(d2d, &mut y, "Motion");
            draw_wrapped_pills(
                d2d,
                &mut y,
                hit_rects,
                MotionIntensity::ALL
                    .iter()
                    .map(|&m| {
                        (
                            m.label(),
                            settings.motion_intensity == m,
                            InternalHitAction::Settings(SettingsCmd::SetMotionIntensity(m)),
                        )
                    })
                    .collect(),
            );

            section_hdr(d2d, &mut y, "Window Backdrop");
            draw_wrapped_pills(
                d2d,
                &mut y,
                hit_rects,
                BackdropStyle::ALL
                    .iter()
                    .map(|&b| {
                        (
                            b.label(),
                            settings.backdrop_style == b,
                            InternalHitAction::Settings(SettingsCmd::SetBackdropStyle(b)),
                        )
                    })
                    .collect(),
            );

            section_hdr(d2d, &mut y, "Toolbar & Bookmarks Bar");
            if y + pill_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                for bm_mode in crate::core::settings::BookmarksBarMode::ALL {
                    let bw = scale_px(116, dpi);
                    let cur = if settings.bookmarks_bar_mode
                        == crate::core::settings::BookmarksBarMode::Never
                        && settings.show_bookmarks_bar
                    {
                        crate::core::settings::BookmarksBarMode::Always
                    } else {
                        settings.bookmarks_bar_mode
                    };
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + bw,
                            bottom: y + pill_h,
                        },
                        bm_mode.label(),
                        cur == bm_mode,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetBookmarksBarMode(bm_mode)),
                    );
                    px += bw + scale_px(10, dpi);
                }
            }
            y += pill_h + scale_px(14, dpi);
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Workspace Switcher in Tab Bar",
                "Keep workspace pills visible even when only one workspace exists",
                settings.show_workspace_switcher,
                InternalHitAction::ToggleShowWorkspaceSwitcher,
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Profile Button",
                "Display the profile selector button in the main toolbar",
                settings.show_profile_btn,
                InternalHitAction::Settings(SettingsCmd::ToggleProfileBtn),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Downloads Button",
                "Quick-access downloads button in the toolbar",
                settings.show_downloads_btn,
                InternalHitAction::Settings(SettingsCmd::ToggleDownloadsBtn),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show DevTools Button",
                "Quick-access developer tools button in the toolbar",
                settings.show_devtools_btn,
                InternalHitAction::Settings(SettingsCmd::ToggleDevToolsBtn),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Task Manager Button",
                "Quick-access process and tab memory monitor button",
                settings.show_task_manager_btn,
                InternalHitAction::Settings(SettingsCmd::ToggleTaskMgrBtn),
            );

            section_hdr(d2d, &mut y, "New-Tab Customization");
            if y + pill_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                for style in NewTabStyle::ALL {
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + scale_px(148, dpi),
                            bottom: y + pill_h,
                        },
                        style.label(),
                        settings.new_tab.style == style,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetNewTabStyle(style)),
                    );
                    px += scale_px(156, dpi);
                }
            }
            y += pill_h + scale_px(14, dpi);
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Brand Mark on New Tab",
                "Display the Veloce emblem above the clock",
                settings.new_tab.show_brand,
                InternalHitAction::Settings(SettingsCmd::ToggleNewTabBrand),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Clock on New Tab",
                "Display local time above the new-tab search box",
                settings.new_tab.show_clock,
                InternalHitAction::Settings(SettingsCmd::ToggleNewTabClock),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Shortcuts on New Tab",
                "Display pinned quick-launch site cards",
                settings.new_tab.show_shortcuts,
                InternalHitAction::Settings(SettingsCmd::ToggleNewTabShortcuts),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Frequent Sites on New Tab",
                "Display top visited sites below shortcuts (hidden in Private mode)",
                settings.new_tab.show_frequent,
                InternalHitAction::Settings(SettingsCmd::ToggleNewTabFrequent),
            );

            section_hdr(d2d, &mut y, "Curated Wallpapers, Blur & Dim");
            if y + pill_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                draw_pill_btn(
                    d2d,
                    RECT {
                        left: px,
                        top: y,
                        right: px + scale_px(76, dpi),
                        bottom: y + pill_h,
                    },
                    "Solid",
                    settings.new_tab.wallpaper_path.is_none(),
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::SetBuiltinWallpaper(None)),
                );
                px += scale_px(84, dpi);
                for (id, label) in crate::core::settings::BUILTIN_WALLPAPERS {
                    let sel = settings.new_tab.wallpaper_path.as_deref() == Some(id);
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + scale_px(82, dpi),
                            bottom: y + pill_h,
                        },
                        label,
                        sel,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetBuiltinWallpaper(Some(id))),
                    );
                    px += scale_px(90, dpi);
                }
                let is_custom = settings
                    .new_tab
                    .wallpaper_path
                    .as_deref()
                    .is_some_and(|p| !p.starts_with("builtin:"));
                draw_pill_btn(
                    d2d,
                    RECT {
                        left: px,
                        top: y,
                        right: px + scale_px(110, dpi),
                        bottom: y + pill_h,
                    },
                    "Custom...",
                    is_custom,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::ChooseWallpaper,
                );
            }
            y += pill_h + scale_px(10, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                let mut px = left;
                for dim in [0u8, 15, 35, 55] {
                    let sel = ((settings.new_tab.wallpaper_dim * 100.0).round() as i32
                        - dim as i32)
                        .abs()
                        <= 5;
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + scale_px(76, dpi),
                            bottom: y + pill_h,
                        },
                        &format!("Dim {dim}%"),
                        sel,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetWallpaperDim(dim)),
                    );
                    px += scale_px(84, dpi);
                }
                for blur in [0u8, 25, 50, 75, 100] {
                    let sel = ((settings.new_tab.wallpaper_blur * 100.0).round() as i32
                        - blur as i32)
                        .abs()
                        <= 8;
                    draw_pill_btn(
                        d2d,
                        RECT {
                            left: px,
                            top: y,
                            right: px + scale_px(80, dpi),
                            bottom: y + pill_h,
                        },
                        &format!("Blur {blur}%"),
                        sel,
                        false,
                        dpi_s,
                        palette,
                        hit_rects,
                        InternalHitAction::Settings(SettingsCmd::SetWallpaperBlur(blur)),
                    );
                    px += scale_px(86, dpi);
                }
            }
            y += pill_h + scale_px(12, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                draw_pill_btn(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + scale_px(160, dpi),
                        bottom: y + pill_h,
                    },
                    "Reset Appearance",
                    false,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::ResetAppearance),
                );
            }
            y += pill_h + scale_px(18, dpi);
        }
        SettingsCategory::Search => {
            section_hdr(d2d, &mut y, "Default Search Engine");
            for eng in SearchEngine::ALL {
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    eng.label(),
                    "Used for omnibox queries and the New-Tab search bar",
                    settings.search_engine == eng,
                    InternalHitAction::Settings(SettingsCmd::SetSearchEngine(eng)),
                );
            }
            section_hdr(d2d, &mut y, "Suggestions");
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Online Search Suggestions",
                "Fetch live search suggestions when typing queries (disabled in Private mode)",
                settings.online_search_suggestions,
                InternalHitAction::Settings(SettingsCmd::ToggleOnlineSuggestions),
            );
        }
        SettingsCategory::General => {
            section_hdr(d2d, &mut y, "On Startup");
            for sb in StartupBehavior::ALL {
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    sb.label(),
                    "Choose what opens when launching a normal profile window",
                    settings.startup_behavior == sb,
                    InternalHitAction::Settings(SettingsCmd::SetStartup(sb)),
                );
            }
        }
        SettingsCategory::TabsAndWorkspaces => {
            section_hdr(d2d, &mut y, "Workspaces");
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Show Workspace Switcher in Tab Bar",
                &format!("{} workspace(s) configured", workspaces.len()),
                settings.show_workspace_switcher,
                InternalHitAction::ToggleShowWorkspaceSwitcher,
            );
            let pill_h = scale_px(32, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                draw_pill_btn(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + scale_px(160, dpi),
                        bottom: y + pill_h,
                    },
                    "+ Create Workspace",
                    false,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::CreateWorkspace),
                );
                draw_pill_btn(
                    d2d,
                    RECT {
                        left: left + scale_px(172, dpi),
                        top: y,
                        right: left + scale_px(332, dpi),
                        bottom: y + pill_h,
                    },
                    "+ Group Active Tab",
                    false,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::CreateTabGroup),
                );
            }
        }
        SettingsCategory::Performance => {
            section_hdr(d2d, &mut y, "Performance Profile");
            for prof in PerformanceProfile::ALL {
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    prof.label(),
                    &format!(
                        "Background tab sleep after {}s",
                        prof.default_sleep_seconds()
                    ),
                    settings.performance_profile == prof,
                    InternalHitAction::Settings(SettingsCmd::SetPerfProfile(prof)),
                );
            }
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Suspend Idle Background Tabs",
                "Automatically free renderer memory for inactive tabs",
                settings.suspend_background_tabs,
                InternalHitAction::Settings(SettingsCmd::ToggleSleepTabs),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Auto-Discard Deeply Idle Tabs",
                "Unload suspended tabs when memory pressure rises",
                settings.auto_discard_suspended_tabs,
                InternalHitAction::Settings(SettingsCmd::ToggleAutoDiscard),
            );
        }
        SettingsCategory::PrivacySecurity => {
            section_hdr(d2d, &mut y, "Tracker & Ad Shield");
            for mode in ShieldMode::ALL {
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    mode.label(),
                    "Built-in network request & tracker filtering",
                    settings.shield.mode == mode,
                    InternalHitAction::Settings(SettingsCmd::SetShieldMode(mode)),
                );
            }
            section_hdr(d2d, &mut y, "Clear Browsing Data");
            use crate::core::browsing_data::DataKind::*;
            for (kind, title, desc) in [
                (
                    History,
                    "Browsing history",
                    "Visited pages and address suggestions from history",
                ),
                (Cookies, "Cookies", "Sign out of websites in this profile"),
                (
                    Cache,
                    "Cached files",
                    "Saved copies of images and other page resources",
                ),
                (
                    SiteStorage,
                    "Site storage",
                    "Local website data and offline content",
                ),
            ] {
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    title,
                    desc,
                    *st.clear_selection.value_mut(kind),
                    InternalHitAction::ToggleClearData(kind),
                );
            }
            let pill_h = scale_px(32, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                draw_pill_btn(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + scale_px(170, dpi),
                        bottom: y + pill_h,
                    },
                    "Clear Last Hour",
                    false,
                    true,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::ClearBrowsingData(
                        ClearTimeRange::LastHour,
                    )),
                );
                draw_pill_btn(
                    d2d,
                    RECT {
                        left: left + scale_px(182, dpi),
                        top: y,
                        right: left + scale_px(352, dpi),
                        bottom: y + pill_h,
                    },
                    "Clear Selected · All Time",
                    false,
                    true,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::ClearBrowsingData(
                        ClearTimeRange::AllTime,
                    )),
                );
            }
        }
        SettingsCategory::Downloads => {
            section_hdr(d2d, &mut y, "Downloads");
            let dir_str = settings
                .download_dir
                .as_deref()
                .unwrap_or("Default system Downloads folder");
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Download Location · Change…",
                dir_str,
                true,
                InternalHitAction::ChooseDownloadFolder,
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Ask Where to Save Each File",
                "Prompt for filename and destination before downloading",
                settings.ask_where_to_save,
                InternalHitAction::ToggleAskWhereToSave,
            );
        }
        SettingsCategory::Shortcuts => {
            section_hdr(d2d, &mut y, "Keyboard Shortcuts");
            let pill_h = scale_px(32, dpi);
            if y + pill_h > main_r.top && y < main_r.bottom {
                draw_pill_btn(
                    d2d,
                    RECT {
                        left,
                        top: y,
                        right: left + scale_px(210, dpi),
                        bottom: y + pill_h,
                    },
                    "Restore Default Shortcuts",
                    false,
                    false,
                    dpi_s,
                    palette,
                    hit_rects,
                    InternalHitAction::Settings(SettingsCmd::ResetShortcuts),
                );
            }
            y += pill_h + scale_px(14, dpi);
            for cmd in BrowserCommand::ALL {
                let sc_label = settings
                    .shortcuts
                    .get(cmd)
                    .map(|b| b.format_label())
                    .unwrap_or_else(|| "Unbound".to_string());
                toggle_row(
                    d2d,
                    &mut y,
                    hit_rects,
                    cmd.label(),
                    &sc_label,
                    true,
                    InternalHitAction::SelectSettingsCat(SettingsCategory::Shortcuts),
                );
            }
        }
        SettingsCategory::About => {
            section_hdr(d2d, &mut y, BRANDING.full_name);
            let logo_h = scale_px(52, dpi);
            let icon_r = RECT {
                left,
                top: y,
                right: (left + logo_h).min(right),
                bottom: y + logo_h,
            };
            d2d.draw_brand_image(crate::ui::d2d::BrandImage::AppIcon, icon_r, 1.0);
            let wm_left = left + logo_h + scale_px(14, dpi);
            let wm_r = RECT {
                left: wm_left,
                top: y,
                right: (wm_left + scale_px(184, dpi)).min(right),
                bottom: y + logo_h,
            };
            if wm_r.right > wm_r.left {
                d2d.draw_brand_image(
                    if palette.is_dark {
                        crate::ui::d2d::BrandImage::WordmarkDark
                    } else {
                        crate::ui::d2d::BrandImage::WordmarkLight
                    },
                    wm_r,
                    1.0,
                );
            }
            y += logo_h + scale_px(14, dpi);
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                &format!("{} v{}", BRANDING.full_name, BRANDING.version),
                "Speed, refined.",
                true,
                InternalHitAction::SelectSettingsCat(SettingsCategory::About),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Overview",
                BRANDING.description,
                true,
                InternalHitAction::SelectSettingsCat(SettingsCategory::About),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Architecture",
                "Rust + Win32 + Direct2D + WebView2 + SQLite",
                true,
                InternalHitAction::SelectSettingsCat(SettingsCategory::About),
            );
        }
        SettingsCategory::Profiles => {
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Import Browser Data",
                "Migrate bookmarks, history, shortcuts, and separate profiles from Chrome, Edge, Brave, or Chromium",
                true,
                InternalHitAction::Settings(SettingsCmd::OpenImportWizard),
            );
            toggle_row(
                d2d,
                &mut y,
                hit_rects,
                "Manage Veloce Profiles",
                "Create, rename, customize, or launch isolated browser profiles",
                false,
                InternalHitAction::Settings(SettingsCmd::OpenProfilesPage),
            );
        }
    }

    let content_end_unscrolled = y + st.settings_scroll.max(0);
    let view_h = (main_r.bottom - main_r.top).max(1);
    let total_h = (content_end_unscrolled - main_r.top + scale_px(24, dpi)).max(view_h);
    st.settings_max_scroll = (total_h - view_h).max(0);
    st.settings_scroll = st.settings_scroll.clamp(0, st.settings_max_scroll);
    draw_scrollbar_thumb(
        d2d,
        main_r,
        st.settings_scroll,
        total_h,
        dpi,
        dpi_s,
        palette,
    );
    d2d.pop_clip();
}

unsafe fn draw_scrollbar_thumb(
    d2d: &D2dRenderer,
    viewport: RECT,
    scroll: i32,
    total_h: i32,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
) {
    let view_h = (viewport.bottom - viewport.top).max(1);
    if total_h <= view_h {
        return;
    }
    let max_scroll = (total_h - view_h).max(1);
    let ratio = (view_h as f32 / total_h as f32).clamp(0.08, 1.0);
    let thumb_h = ((view_h as f32 * ratio) as i32).max(scale_px(28, dpi));
    let track_h = (view_h - thumb_h - scale_px(8, dpi)).max(1);
    let frac = (scroll.clamp(0, max_scroll) as f32) / (max_scroll as f32);
    let top = viewport.top + scale_px(4, dpi) + (track_h as f32 * frac) as i32;
    let w_bar = scale_px(6, dpi);
    let r = RECT {
        left: viewport.right - w_bar - scale_px(4, dpi),
        top,
        right: viewport.right - scale_px(4, dpi),
        bottom: top + thumb_h,
    };
    d2d.fill_rounded_rect(r, 3.0 * dpi_s, palette.text_muted, 0.42);
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_library_page(
    d2d: &mut D2dRenderer,
    sidebar_r: RECT,
    main_r: RECT,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    is_private: bool,
    st: &mut InternalPageState,
) {
    let pad = scale_px(16, dpi);
    let mut sy = sidebar_r.top + pad;

    d2d.draw_text_scaled(
        "Library",
        RECT {
            left: sidebar_r.left + pad,
            top: sy,
            right: sidebar_r.right - pad,
            bottom: sy + scale_px(28, dpi),
        },
        palette.text_primary,
        1.0,
        TextStyle::Title,
        TextAlign::Left,
        dpi_s,
    );
    sy += scale_px(38, dpi);

    for tab in [
        ManagerTab::Bookmarks,
        ManagerTab::History,
        ManagerTab::Downloads,
    ] {
        let item_r = RECT {
            left: sidebar_r.left + scale_px(10, dpi),
            top: sy,
            right: sidebar_r.right - scale_px(10, dpi),
            bottom: sy + scale_px(36, dpi),
        };
        let active = st.library_tab == tab;
        if active {
            d2d.fill_rounded_rect(item_r, 8.0 * dpi_s, palette.accent, 0.14);
        }
        d2d.draw_text_scaled(
            tab.label(),
            RECT {
                left: item_r.left + scale_px(12, dpi),
                top: item_r.top,
                right: item_r.right - scale_px(8, dpi),
                bottom: item_r.bottom,
            },
            if active {
                palette.accent
            } else {
                palette.text_primary
            },
            1.0,
            if active {
                TextStyle::BodySemiBold
            } else {
                TextStyle::Body
            },
            TextAlign::Left,
            dpi_s,
        );
        st.hit_rects
            .push((item_r, InternalHitAction::SelectLibraryTab(tab)));
        sy += scale_px(42, dpi);
    }

    if st.library_tab == ManagerTab::Bookmarks && !st.folders.is_empty() {
        sy += scale_px(10, dpi);
        d2d.draw_text_scaled(
            "Folders",
            RECT {
                left: sidebar_r.left + pad,
                top: sy,
                right: sidebar_r.right - pad,
                bottom: sy + scale_px(20, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        sy += scale_px(24, dpi);
        let all_r = RECT {
            left: sidebar_r.left + scale_px(10, dpi),
            top: sy,
            right: sidebar_r.right - scale_px(10, dpi),
            bottom: sy + scale_px(28, dpi),
        };
        let all_act = st.bookmark_folder_filter.is_none();
        if all_act {
            d2d.fill_rounded_rect(all_r, 6.0 * dpi_s, palette.hover_bg, 1.0);
        }
        d2d.draw_text_scaled(
            "All Bookmarks",
            RECT {
                left: all_r.left + scale_px(12, dpi),
                top: all_r.top,
                right: all_r.right - scale_px(8, dpi),
                bottom: all_r.bottom,
            },
            palette.text_primary,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        st.hit_rects
            .push((all_r, InternalHitAction::SelectBookmarkFolder(None)));
        sy += scale_px(30, dpi);

        let folders = st.folders.clone();
        for f in &folders {
            let fr = RECT {
                left: sidebar_r.left + scale_px(10, dpi),
                top: sy,
                right: sidebar_r.right - scale_px(10, dpi),
                bottom: sy + scale_px(28, dpi),
            };
            let act = st.bookmark_folder_filter == Some(f.id);
            if act {
                d2d.fill_rounded_rect(fr, 6.0 * dpi_s, palette.hover_bg, 1.0);
            }
            d2d.draw_text_scaled(
                &format!("▸ {}", f.name),
                RECT {
                    left: fr.left + scale_px(12, dpi),
                    top: fr.top,
                    right: fr.right - scale_px(8, dpi),
                    bottom: fr.bottom,
                },
                palette.text_primary,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
            st.hit_rects
                .push((fr, InternalHitAction::SelectBookmarkFolder(Some(f.id))));
            sy += scale_px(30, dpi);
        }
    }

    // Main header: Title + Search + Action buttons
    let left = main_r.left + scale_px(24, dpi);
    let right = main_r.right - scale_px(24, dpi);
    let mut y = main_r.top + scale_px(20, dpi);

    let placeholder = match st.library_tab {
        ManagerTab::Bookmarks => "Search bookmarks...",
        ManagerTab::History => "Search browsing history...",
        ManagerTab::Downloads => "Search downloads...",
        ManagerTab::ProfilesAndImport => "Search...",
    };
    let lib_search = st.library_search.clone();
    draw_search_box(
        d2d,
        RECT {
            left,
            top: y,
            right: (left + scale_px(340, dpi)).min(right),
            bottom: y + scale_px(34, dpi),
        },
        &lib_search,
        placeholder,
        dpi,
        dpi_s,
        palette,
        st,
    );

    if is_private {
        d2d.draw_text_scaled(
            "Private session (history & downloads not saved)",
            RECT {
                left: left + scale_px(356, dpi),
                top: y,
                right,
                bottom: y + scale_px(34, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    } else if !st.status_message.is_empty() {
        d2d.draw_text_scaled(
            &st.status_message,
            RECT {
                left: left + scale_px(356, dpi),
                top: y,
                right,
                bottom: y + scale_px(34, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    }
    y += scale_px(44, dpi);

    let sel_bm = st
        .library_selected
        .and_then(|id| st.bookmarks.iter().find(|v| v.id == id))
        .cloned();
    let sel_he = st
        .library_selected
        .and_then(|id| st.history.iter().find(|v| v.id == id))
        .cloned();
    let _sel_dl = st
        .library_selected
        .and_then(|id| st.downloads.iter().find(|v| v.id as i64 == id))
        .cloned();
    let sort_az = st.bookmark_sort_az;

    // Toolbar row for current section (wraps cleanly)
    let btn_h = scale_px(28, dpi);
    let mut bx = left;
    let lib_tab = st.library_tab;
    let err_msg = st.error_message.clone();
    let bm_len = st.bookmarks.len();
    let hi_len = st.history.len();
    let dl_len = st.downloads.len();
    let hit_rects = &mut st.hit_rects;
    let mut add_top_btn = |lbl: &str, w_dp: i32, danger: bool, act: InternalHitAction| {
        let bw = scale_px(w_dp, dpi);
        if bx + bw > right {
            bx = left;
            y += btn_h + scale_px(6, dpi);
        }
        draw_pill_btn(
            d2d,
            RECT {
                left: bx,
                top: y,
                right: bx + bw,
                bottom: y + btn_h,
            },
            lbl,
            false,
            danger,
            dpi_s,
            palette,
            hit_rects,
            act,
        );
        bx += bw + scale_px(8, dpi);
    };

    match lib_tab {
        ManagerTab::Bookmarks => {
            add_top_btn(
                "+ Add bookmark…",
                126,
                false,
                InternalHitAction::Library(ManagerAction::BookmarkCurrentPage),
            );
            add_top_btn(
                "+ New Folder",
                108,
                false,
                InternalHitAction::Library(ManagerAction::CreateBookmarkFolder),
            );
            add_top_btn(
                if sort_az {
                    "Sort: A–Z"
                } else {
                    "Sort: Newest"
                },
                104,
                false,
                InternalHitAction::ToggleBookmarkSort,
            );
            add_top_btn(
                "Export HTML",
                98,
                false,
                InternalHitAction::Library(ManagerAction::ExportBookmarksHtml),
            );
            add_top_btn(
                "Import HTML",
                98,
                false,
                InternalHitAction::Library(ManagerAction::ImportBookmarksHtml),
            );
            if let Some(bm) = sel_bm {
                add_top_btn(
                    "Open",
                    72,
                    false,
                    InternalHitAction::Library(ManagerAction::OpenUrl(bm.url.clone())),
                );
                add_top_btn(
                    "Rename",
                    80,
                    false,
                    InternalHitAction::RenameBookmark(bm.id),
                );
                add_top_btn(
                    "Delete",
                    76,
                    true,
                    InternalHitAction::Library(ManagerAction::DeleteBookmark(bm.id)),
                );
            }
        }
        ManagerTab::History => {
            add_top_btn(
                "Clear Last Hour",
                124,
                true,
                InternalHitAction::Library(ManagerAction::ClearHistoryHour),
            );
            add_top_btn(
                "Clear All",
                90,
                true,
                InternalHitAction::Library(ManagerAction::ClearHistoryAll),
            );
            if let Some(he) = sel_he {
                add_top_btn(
                    "Open",
                    72,
                    false,
                    InternalHitAction::Library(ManagerAction::OpenUrl(he.url.clone())),
                );
                add_top_btn(
                    "Delete",
                    76,
                    true,
                    InternalHitAction::Library(ManagerAction::DeleteHistory(he.id)),
                );
            }
        }
        ManagerTab::Downloads => {
            add_top_btn(
                "Open downloads folder",
                156,
                false,
                InternalHitAction::Library(ManagerAction::OpenDownloadsFolder),
            );
            add_top_btn(
                "Clear download history",
                156,
                false,
                InternalHitAction::Library(ManagerAction::ClearCompletedDownloads),
            );
        }
        ManagerTab::ProfilesAndImport => {}
    }
    y += btn_h + scale_px(14, dpi);

    if let Some(ref err) = err_msg {
        let err_r = RECT {
            left,
            top: y,
            right,
            bottom: y + scale_px(36, dpi),
        };
        d2d.fill_rounded_rect(err_r, 8.0 * dpi_s, palette.danger, 0.14);
        d2d.stroke_rounded_rect(err_r, 8.0 * dpi_s, palette.danger, 1.0, 1.0);
        d2d.draw_text_scaled(
            err,
            RECT {
                left: err_r.left + scale_px(12, dpi),
                top: err_r.top,
                right: err_r.right - scale_px(12, dpi),
                bottom: err_r.bottom,
            },
            palette.danger,
            1.0,
            TextStyle::Body,
            TextAlign::Left,
            dpi_s,
        );
        return;
    }

    let list_top = y;
    if lib_tab == ManagerTab::Downloads {
        paint_downloads_library(d2d, st, main_r, left, right, list_top, palette, dpi, dpi_s);
        return;
    }
    let row_h = scale_px(44, dpi);
    let count = match lib_tab {
        ManagerTab::Bookmarks => bm_len,
        ManagerTab::History => hi_len,
        ManagerTab::Downloads => dl_len,
        ManagerTab::ProfilesAndImport => 0,
    };

    if count == 0 {
        let empty_msg = match st.library_tab {
            ManagerTab::Bookmarks => "No bookmarks match this view.",
            ManagerTab::History => "No browsing history recorded yet.",
            ManagerTab::Downloads => "No downloads yet.",
            ManagerTab::ProfilesAndImport => "",
        };
        d2d.draw_text_scaled(
            empty_msg,
            RECT {
                left,
                top: list_top + scale_px(24, dpi),
                right,
                bottom: list_top + scale_px(60, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
        return;
    }

    let mut ry = list_top - st.library_scroll.max(0);
    for i in 0..count {
        if ry + row_h < list_top {
            ry += row_h + scale_px(6, dpi);
            continue;
        }
        if ry > main_r.bottom - scale_px(12, dpi) {
            break;
        }
        let rr = RECT {
            left,
            top: ry,
            right,
            bottom: ry + row_h,
        };
        let sel = st.library_selected.is_some() && st.library_selected == st.row_key(i);
        d2d.fill_rounded_rect(
            rr,
            8.0 * dpi_s,
            if sel {
                palette.hover_bg
            } else {
                palette.card_bg
            },
            1.0,
        );
        d2d.stroke_rounded_rect(
            rr,
            8.0 * dpi_s,
            if sel {
                palette.accent
            } else {
                palette.border_subtle
            },
            1.0,
            1.0,
        );

        let (primary, secondary, progress_frac) = match st.library_tab {
            ManagerTab::Bookmarks => {
                let b = &st.bookmarks[i];
                (b.title.clone(), b.url.clone(), None)
            }
            ManagerTab::History => {
                let h = &st.history[i];
                (h.title.clone(), h.url.clone(), None)
            }
            ManagerTab::Downloads => {
                let d = &st.downloads[i];
                let st_lbl = match d.status {
                    DownloadStatus::InProgress => "In progress",
                    DownloadStatus::Paused => "Paused",
                    DownloadStatus::Completed => "Completed",
                    DownloadStatus::Interrupted => "Interrupted",
                    DownloadStatus::Canceled => "Canceled",
                };
                let frac = match d.total_bytes {
                    Some(t) if t > 0 => Some((d.bytes_received as f32 / t as f32).clamp(0.0, 1.0)),
                    _ => None,
                };
                let prog = match d.total_bytes {
                    Some(t) if t > 0 => format!("{} / {} B", d.bytes_received, t),
                    _ => format!("{} B", d.bytes_received),
                };
                (d.filename.clone(), format!("{} — {}", st_lbl, prog), frac)
            }
            ManagerTab::ProfilesAndImport => (String::new(), String::new(), None),
        };

        d2d.draw_text_scaled(
            &primary,
            RECT {
                left: rr.left + scale_px(12, dpi),
                top: rr.top + scale_px(4, dpi),
                right: rr.right - scale_px(12, dpi),
                bottom: rr.top + scale_px(22, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        d2d.draw_text_scaled(
            &secondary,
            RECT {
                left: rr.left + scale_px(12, dpi),
                top: rr.top + scale_px(22, dpi),
                right: rr.right - scale_px(12, dpi),
                bottom: rr.bottom - scale_px(4, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );

        if let Some(frac) = progress_frac {
            let bar_w = scale_px(140, dpi);
            let bar_r = RECT {
                left: rr.right - bar_w - scale_px(14, dpi),
                top: rr.top + scale_px(18, dpi),
                right: rr.right - scale_px(14, dpi),
                bottom: rr.top + scale_px(24, dpi),
            };
            d2d.fill_rounded_rect(bar_r, 3.0 * dpi_s, palette.border, 1.0);
            let fill_w = ((bar_w as f32) * frac) as i32;
            if fill_w > 0 {
                d2d.fill_rounded_rect(
                    RECT {
                        left: bar_r.left,
                        top: bar_r.top,
                        right: bar_r.left + fill_w,
                        bottom: bar_r.bottom,
                    },
                    3.0 * dpi_s,
                    palette.accent,
                    1.0,
                );
            }
        }

        st.hit_rects
            .push((rr, InternalHitAction::SelectLibraryRow(i)));
        ry += row_h + scale_px(6, dpi);
    }

    let total_rows_h = count as i32 * (row_h + scale_px(6, dpi));
    let view_h = (main_r.bottom - list_top).max(1);
    st.library_max_scroll = (total_rows_h - view_h + scale_px(24, dpi)).max(0);
    draw_scrollbar_thumb(
        d2d,
        RECT {
            top: list_top,
            ..main_r
        },
        st.library_scroll,
        total_rows_h + scale_px(24, dpi),
        dpi,
        dpi_s,
        palette,
    );
}

fn dl_category_color(cat: FileCategory, accent: u32) -> u32 {
    match cat {
        FileCategory::Video => 0x00C86B5A,
        FileCategory::Audio => 0x00B87AD9,
        FileCategory::Image => 0x005BB38A,
        FileCategory::Document => 0x00E07A5F,
        FileCategory::Archive => accent,
        FileCategory::Executable => 0x005E7CE2,
        FileCategory::Code => 0x0062B6CB,
        FileCategory::Other => 0x008A929E,
    }
}

fn today_midnight_epoch_s() -> i64 {
    let now_s = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    let lt = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let since_midnight = (lt.wHour as i64) * 3600 + (lt.wMinute as i64) * 60 + (lt.wSecond as i64);
    now_s - since_midnight
}

fn local_tz_offset_s() -> i64 {
    let lt = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    let st = unsafe { windows::Win32::System::SystemInformation::GetSystemTime() };
    let mut diff_min = ((lt.wHour as i64) * 60 + (lt.wMinute as i64))
        - ((st.wHour as i64) * 60 + (st.wMinute as i64));
    if diff_min > 720 {
        diff_min -= 1440;
    } else if diff_min < -720 {
        diff_min += 1440;
    }
    diff_min * 60
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (y + if m <= 2 { 1 } else { 0 }, m as u32, d as u32)
}

fn format_download_time(epoch_s: i64, today_midnight: i64) -> String {
    if epoch_s <= 0 {
        return String::new();
    }
    let yesterday_midnight = today_midnight - 86_400;
    let local_s = epoch_s + local_tz_offset_s();
    let days = local_s.div_euclid(86_400);
    let sec_of_day = local_s.rem_euclid(86_400);
    let hour = (sec_of_day / 3600) as u32;
    let minute = ((sec_of_day % 3600) / 60) as u32;
    let h12 = match hour % 12 {
        0 => 12,
        h => h,
    };
    let ampm = if hour < 12 { "AM" } else { "PM" };
    let time_str = format!("{h12}:{minute:02} {ampm}");
    if epoch_s >= today_midnight {
        format!("Today, {time_str}")
    } else if epoch_s >= yesterday_midnight {
        format!("Yesterday, {time_str}")
    } else {
        let (year, month_n, day) = civil_from_days(days);
        let month = match month_n {
            1 => "Jan",
            2 => "Feb",
            3 => "Mar",
            4 => "Apr",
            5 => "May",
            6 => "Jun",
            7 => "Jul",
            8 => "Aug",
            9 => "Sep",
            10 => "Oct",
            11 => "Nov",
            _ => "Dec",
        };
        format!("{month} {day}, {year} • {time_str}")
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn paint_downloads_library(
    d2d: &mut D2dRenderer,
    st: &mut InternalPageState,
    main_r: RECT,
    left: i32,
    right: i32,
    list_top: i32,
    palette: &ThemePalette,
    dpi: u32,
    dpi_s: f32,
) {
    if st.downloads.is_empty() {
        st.library_max_scroll = 0;
        let msg = if st.library_search.trim().is_empty() {
            "No downloads yet."
        } else {
            "No downloads match your search."
        };
        d2d.draw_text_scaled(
            msg,
            RECT {
                left,
                top: list_top + scale_px(32, dpi),
                right,
                bottom: list_top + scale_px(68, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
        return;
    }

    let today_mid = today_midnight_epoch_s();
    let yesterday_mid = today_mid - 86_400;

    let mut active_idx = Vec::new();
    let mut today_idx = Vec::new();
    let mut yesterday_idx = Vec::new();
    let mut older_idx = Vec::new();

    for (i, dl) in st.downloads.iter().enumerate() {
        if dl.status.is_active() {
            active_idx.push(i);
        } else if dl.started_epoch_s >= today_mid {
            today_idx.push(i);
        } else if dl.started_epoch_s >= yesterday_mid {
            yesterday_idx.push(i);
        } else {
            older_idx.push(i);
        }
    }

    let sections: [(&str, &[usize]); 4] = [
        ("Active downloads", &active_idx),
        ("Today", &today_idx),
        ("Yesterday", &yesterday_idx),
        ("Previous downloads", &older_idx),
    ];

    let downloads_snapshot = st.downloads.clone();
    let sec_hdr_h = scale_px(28, dpi);
    let active_row_h = scale_px(76, dpi);
    let done_row_h = scale_px(62, dpi);
    let row_gap = scale_px(4, dpi);
    let sec_gap = scale_px(12, dpi);

    let mut ry = list_top - st.library_scroll.max(0);
    let start_y = ry;

    for (sec_title, indices) in sections {
        if indices.is_empty() {
            continue;
        }
        if ry + sec_hdr_h >= list_top && ry <= main_r.bottom {
            d2d.draw_text_scaled(
                sec_title,
                RECT {
                    left,
                    top: ry,
                    right,
                    bottom: ry + sec_hdr_h,
                },
                palette.text_muted,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s * 1.05,
            );
        }
        ry += sec_hdr_h + scale_px(4, dpi);

        for &idx in indices {
            let dl = &downloads_snapshot[idx];
            let is_active = dl.status.is_active();
            let row_h = if is_active { active_row_h } else { done_row_h };

            if ry + row_h >= list_top && ry <= main_r.bottom - scale_px(8, dpi) {
                let rr = RECT {
                    left,
                    top: ry,
                    right,
                    bottom: ry + row_h,
                };
                let sel = st.library_selected == Some(dl.id as i64);
                if sel {
                    d2d.fill_rounded_rect(rr, 10.0 * dpi_s, palette.hover_bg, 1.0);
                }

                // Subtle bottom separator (no heavy card boxes)
                d2d.draw_line(
                    (rr.left + scale_px(56, dpi)) as f32,
                    rr.bottom as f32,
                    (rr.right - scale_px(12, dpi)) as f32,
                    rr.bottom as f32,
                    palette.border_subtle,
                    0.4,
                    1.0,
                );

                // File-type icon badge
                let icon_sz = scale_px(36, dpi);
                let icon_r = RECT {
                    left: rr.left + scale_px(10, dpi),
                    top: rr.top + (row_h - icon_sz) / 2,
                    right: rr.left + scale_px(10, dpi) + icon_sz,
                    bottom: rr.top + (row_h + icon_sz) / 2,
                };
                let cat = dl.file_category();
                let cat_col = dl_category_color(cat, palette.accent);
                d2d.fill_rounded_rect(icon_r, 8.0 * dpi_s, cat_col, 0.16);
                d2d.draw_text_scaled(
                    cat.badge_label(),
                    icon_r,
                    cat_col,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s * 0.9,
                );

                // Right-aligned contextual action buttons
                let btn_h = scale_px(28, dpi);
                let btn_y = rr.top + (row_h - btn_h) / 2;
                let mut bx = rr.right - scale_px(10, dpi);
                let mut add_row_btn =
                    |lbl: &str, w_dp: i32, danger: bool, act: InternalHitAction| {
                        let bw = scale_px(w_dp, dpi);
                        let br = RECT {
                            left: bx - bw,
                            top: btn_y,
                            right: bx,
                            bottom: btn_y + btn_h,
                        };
                        draw_pill_btn(
                            d2d,
                            br,
                            lbl,
                            false,
                            danger,
                            dpi_s,
                            palette,
                            &mut st.hit_rects,
                            act,
                        );
                        bx -= bw + scale_px(6, dpi);
                    };

                match dl.status {
                    DownloadStatus::InProgress => {
                        add_row_btn(
                            "Cancel",
                            68,
                            true,
                            InternalHitAction::Library(ManagerAction::CancelDownload(dl.id)),
                        );
                        add_row_btn(
                            "Pause",
                            64,
                            false,
                            InternalHitAction::Library(ManagerAction::PauseDownload(dl.id)),
                        );
                    }
                    DownloadStatus::Paused => {
                        add_row_btn(
                            "Cancel",
                            68,
                            true,
                            InternalHitAction::Library(ManagerAction::CancelDownload(dl.id)),
                        );
                        add_row_btn(
                            "Resume",
                            72,
                            false,
                            InternalHitAction::Library(ManagerAction::ResumeDownload(dl.id)),
                        );
                    }
                    DownloadStatus::Completed => {
                        add_row_btn(
                            "Remove",
                            70,
                            false,
                            InternalHitAction::Library(ManagerAction::RemoveDownload(dl.id)),
                        );
                        add_row_btn(
                            "Copy link",
                            78,
                            false,
                            InternalHitAction::Library(ManagerAction::CopyDownloadLink(dl.id)),
                        );
                        add_row_btn(
                            "Show in folder",
                            108,
                            false,
                            InternalHitAction::Library(ManagerAction::ShowDownloadInFolder(dl.id)),
                        );
                        add_row_btn(
                            "Open file",
                            80,
                            false,
                            InternalHitAction::Library(ManagerAction::OpenDownloadFile(dl.id)),
                        );
                    }
                    DownloadStatus::Interrupted => {
                        add_row_btn(
                            "Remove",
                            70,
                            false,
                            InternalHitAction::Library(ManagerAction::RemoveDownload(dl.id)),
                        );
                        add_row_btn(
                            "Copy link",
                            78,
                            false,
                            InternalHitAction::Library(ManagerAction::CopyDownloadLink(dl.id)),
                        );
                        if dl.can_resume || dl.source_url.starts_with("http") {
                            add_row_btn(
                                "Retry",
                                64,
                                false,
                                InternalHitAction::Library(ManagerAction::RetryDownload(dl.id)),
                            );
                        }
                    }
                    DownloadStatus::Canceled => {
                        add_row_btn(
                            "Remove",
                            70,
                            false,
                            InternalHitAction::Library(ManagerAction::RemoveDownload(dl.id)),
                        );
                        if dl.source_url.starts_with("http") {
                            add_row_btn(
                                "Retry",
                                64,
                                false,
                                InternalHitAction::Library(ManagerAction::RetryDownload(dl.id)),
                            );
                        }
                    }
                }

                let text_l = icon_r.right + scale_px(14, dpi);
                let text_r = (bx - scale_px(12, dpi)).max(text_l + 60);

                // Filename
                let title = if dl.is_executable_warning {
                    format!("{}  [Executable]", dl.filename)
                } else {
                    dl.filename.clone()
                };
                d2d.draw_text_scaled(
                    &title,
                    RECT {
                        left: text_l,
                        top: rr.top + scale_px(9, dpi),
                        right: text_r,
                        bottom: rr.top + scale_px(29, dpi),
                    },
                    palette.text_primary,
                    1.0,
                    TextStyle::BodySemiBold,
                    TextAlign::Left,
                    dpi_s,
                );

                // Metadata line
                let host = dl.source_host();
                let time_lbl = format_download_time(dl.started_epoch_s, today_mid);
                let meta = match dl.status {
                    DownloadStatus::InProgress => {
                        let sz = match dl.total_bytes {
                            Some(t) if t > 0 => format!(
                                "{} of {}",
                                format_bytes(dl.bytes_received),
                                format_bytes(t)
                            ),
                            _ => format_bytes(dl.bytes_received),
                        };
                        let spd = if dl.speed_bps > 0 {
                            format_speed(dl.speed_bps)
                        } else {
                            "Starting...".into()
                        };
                        let eta = format_eta(dl.eta_seconds, false, dl.speed_bps > 0);
                        match dl.progress_percent() {
                            Some(pct) => format!("{host} • {sz} • {spd} • {eta} • {pct}%"),
                            None => format!("{host} • {sz} • {spd} • {eta}"),
                        }
                    }
                    DownloadStatus::Paused => {
                        let sz = match dl.total_bytes {
                            Some(t) if t > 0 => format!(
                                "{} of {}",
                                format_bytes(dl.bytes_received),
                                format_bytes(t)
                            ),
                            _ => format_bytes(dl.bytes_received),
                        };
                        format!("{host} • {sz} • Paused")
                    }
                    DownloadStatus::Completed => {
                        let final_sz = dl
                            .total_bytes
                            .filter(|&t| t > 0)
                            .unwrap_or(dl.bytes_received);
                        format!(
                            "{host} • {} • {time_lbl} • Completed",
                            format_bytes(final_sz)
                        )
                    }
                    DownloadStatus::Interrupted => {
                        let reason = dl.interrupt_reason.as_deref().unwrap_or("Download failed");
                        format!("{host} • {time_lbl} • Failed: {reason}")
                    }
                    DownloadStatus::Canceled => {
                        format!("{host} • {time_lbl} • Canceled")
                    }
                };
                let meta_col = if dl.status == DownloadStatus::Interrupted {
                    palette.danger
                } else {
                    palette.text_muted
                };
                d2d.draw_text_scaled(
                    &meta,
                    RECT {
                        left: text_l,
                        top: rr.top + scale_px(30, dpi),
                        right: text_r,
                        bottom: rr.top + scale_px(48, dpi),
                    },
                    meta_col,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Left,
                    dpi_s,
                );

                // Horizontal progress bar ONLY for active downloads (removed from completed!)
                if is_active {
                    let bar_r = RECT {
                        left: text_l,
                        top: rr.bottom - scale_px(14, dpi),
                        right: text_r,
                        bottom: rr.bottom - scale_px(9, dpi),
                    };
                    d2d.fill_rounded_rect(bar_r, 2.5 * dpi_s, palette.border_subtle, 0.8);
                    let bar_w = (bar_r.right - bar_r.left).max(1);
                    if let Some(frac) = dl.progress_fraction() {
                        let fw = ((bar_w as f32) * frac).round() as i32;
                        if fw > 0 {
                            let col = if dl.status == DownloadStatus::Paused {
                                palette.text_muted
                            } else {
                                palette.accent
                            };
                            d2d.fill_rounded_rect(
                                RECT {
                                    right: bar_r.left + fw.min(bar_w),
                                    ..bar_r
                                },
                                2.5 * dpi_s,
                                col,
                                1.0,
                            );
                        }
                    } else {
                        let seg_w = (bar_w / 4).max(32);
                        let travel = bar_w - seg_w;
                        let phase = ((std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .unwrap_or_default()
                            .as_millis()
                            % 1400) as f32)
                            / 1400.0;
                        let sx = bar_r.left + ((travel as f32) * phase).round() as i32;
                        d2d.fill_rounded_rect(
                            RECT {
                                left: sx,
                                right: (sx + seg_w).min(bar_r.right),
                                ..bar_r
                            },
                            2.5 * dpi_s,
                            palette.accent,
                            1.0,
                        );
                    }
                }

                st.hit_rects
                    .push((rr, InternalHitAction::SelectLibraryRow(idx)));
            }
            ry += row_h + row_gap;
        }
        ry += sec_gap;
    }

    let total_h = (ry - start_y).max(0);
    let view_h = (main_r.bottom - list_top).max(1);
    st.library_max_scroll = (total_h - view_h + scale_px(24, dpi)).max(0);
    draw_scrollbar_thumb(
        d2d,
        RECT {
            top: list_top,
            ..main_r
        },
        st.library_scroll,
        total_h + scale_px(24, dpi),
        dpi,
        dpi_s,
        palette,
    );
}

unsafe fn paint_profiles_page(
    d2d: &mut D2dRenderer,
    sidebar_r: RECT,
    main_r: RECT,
    dpi: u32,
    dpi_s: f32,
    palette: &ThemePalette,
    st: &mut InternalPageState,
) {
    let pad = scale_px(16, dpi);
    d2d.draw_text_scaled(
        "Profiles",
        RECT {
            left: sidebar_r.left + pad,
            top: sidebar_r.top + pad,
            right: sidebar_r.right - pad,
            bottom: sidebar_r.top + pad + scale_px(28, dpi),
        },
        palette.text_primary,
        1.0,
        TextStyle::Title,
        TextAlign::Left,
        dpi_s,
    );
    d2d.draw_text_wrapped(
        "Each profile keeps isolated cookies, storage, history, bookmarks, and settings.",
        RECT {
            left: sidebar_r.left + pad,
            top: sidebar_r.top + pad + scale_px(38, dpi),
            right: sidebar_r.right - pad,
            bottom: sidebar_r.top + pad + scale_px(130, dpi),
        },
        palette.text_muted,
        1.0,
        TextStyle::Caption,
        TextAlign::Left,
        dpi_s,
    );

    let left = main_r.left + scale_px(24, dpi);
    let right = main_r.right - scale_px(24, dpi);
    let mut y = main_r.top + scale_px(24, dpi);

    let btn_h = scale_px(32, dpi);
    draw_pill_btn(
        d2d,
        RECT {
            left,
            top: y,
            right: left + scale_px(140, dpi),
            bottom: y + btn_h,
        },
        "+ Add Profile",
        true,
        false,
        dpi_s,
        palette,
        &mut st.hit_rects,
        InternalHitAction::Profile(ProfileAction::CreateProfile),
    );
    draw_pill_btn(
        d2d,
        RECT {
            left: left + scale_px(152, dpi),
            top: y,
            right: left + scale_px(312, dpi),
            bottom: y + btn_h,
        },
        "Open Guest Window",
        false,
        false,
        dpi_s,
        palette,
        &mut st.hit_rects,
        InternalHitAction::Profile(ProfileAction::OpenGuestWindow),
    );
    y += btn_h + scale_px(18, dpi);

    if !st.status_message.is_empty() {
        d2d.draw_text_scaled(
            &st.status_message,
            RECT {
                left,
                top: y,
                right,
                bottom: y + scale_px(22, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
        y += scale_px(28, dpi);
    }

    let profiles = st.profiles.clone();
    for prof in &profiles {
        let card = RECT {
            left,
            top: y,
            right,
            bottom: y + scale_px(64, dpi),
        };
        let is_cur = prof.id == st.active_profile_id;
        d2d.fill_rounded_rect(card, 10.0 * dpi_s, palette.card_bg, 1.0);
        d2d.stroke_rounded_rect(
            card,
            10.0 * dpi_s,
            if is_cur {
                palette.accent
            } else {
                palette.border_subtle
            },
            1.0,
            1.0,
        );

        let badge = RECT {
            left: card.left + scale_px(14, dpi),
            top: card.top + scale_px(14, dpi),
            right: card.left + scale_px(50, dpi),
            bottom: card.top + scale_px(50, dpi),
        };
        d2d.fill_rounded_rect(badge, 18.0 * dpi_s, rgb_to_colorref(prof.color_rgb), 1.0);
        d2d.draw_text_scaled(
            &prof.icon,
            badge,
            rgb_to_colorref(0xFFFFFF),
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Center,
            dpi_s,
        );
        st.hit_rects.push((
            badge,
            InternalHitAction::Profile(ProfileAction::CycleProfileIcon(prof.id.clone())),
        ));

        let title = if is_cur {
            format!("{} (Active)", prof.name)
        } else {
            prof.name.clone()
        };
        d2d.draw_text_scaled(
            &title,
            RECT {
                left: badge.right + scale_px(12, dpi),
                top: card.top + scale_px(12, dpi),
                right: card.right - scale_px(320, dpi),
                bottom: card.top + scale_px(34, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::BodySemiBold,
            TextAlign::Left,
            dpi_s,
        );
        d2d.draw_text_scaled(
            &format!("ID: {}  (click icon to customize)", prof.id),
            RECT {
                left: badge.right + scale_px(12, dpi),
                top: card.top + scale_px(34, dpi),
                right: card.right - scale_px(320, dpi),
                bottom: card.bottom - scale_px(10, dpi),
            },
            palette.text_muted,
            1.0,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );

        let mut bx = card.right - scale_px(14, dpi);
        let bh = scale_px(28, dpi);
        let bt = card.top + scale_px(18, dpi);
        if prof.id != "default" {
            let dw = scale_px(74, dpi);
            draw_pill_btn(
                d2d,
                RECT {
                    left: bx - dw,
                    top: bt,
                    right: bx,
                    bottom: bt + bh,
                },
                "Delete",
                false,
                true,
                dpi_s,
                palette,
                &mut st.hit_rects,
                InternalHitAction::Profile(ProfileAction::DeleteProfile(prof.id.clone())),
            );
            bx -= dw + scale_px(8, dpi);
        }
        let rw = scale_px(76, dpi);
        draw_pill_btn(
            d2d,
            RECT {
                left: bx - rw,
                top: bt,
                right: bx,
                bottom: bt + bh,
            },
            "Rename",
            false,
            false,
            dpi_s,
            palette,
            &mut st.hit_rects,
            InternalHitAction::Profile(ProfileAction::RenameProfile(prof.id.clone())),
        );
        bx -= rw + scale_px(8, dpi);

        let ow = scale_px(108, dpi);
        draw_pill_btn(
            d2d,
            RECT {
                left: bx - ow,
                top: bt,
                right: bx,
                bottom: bt + bh,
            },
            "Open Window",
            false,
            false,
            dpi_s,
            palette,
            &mut st.hit_rects,
            InternalHitAction::Profile(ProfileAction::LaunchProfile(prof.id.clone())),
        );

        y += scale_px(74, dpi);
    }

    y += scale_px(12, dpi);
    d2d.draw_text_scaled(
        "Import Browsing Data into Current Profile",
        RECT {
            left,
            top: y,
            right,
            bottom: y + scale_px(24, dpi),
        },
        palette.text_muted,
        1.0,
        TextStyle::BodySemiBold,
        TextAlign::Left,
        dpi_s,
    );
    y += scale_px(30, dpi);
    let mut ix = left;
    let wiz_w = scale_px(220, dpi);
    draw_pill_btn(
        d2d,
        RECT {
            left: ix,
            top: y,
            right: ix + wiz_w,
            bottom: y + scale_px(30, dpi),
        },
        "Import Browser Data...",
        true,
        false,
        dpi_s,
        palette,
        &mut st.hit_rects,
        InternalHitAction::Migration(MigrationAction::StartImportFlow),
    );
    ix += wiz_w + scale_px(10, dpi);
    for b in ExternalBrowser::ALL {
        let iw = scale_px(140, dpi);
        draw_pill_btn(
            d2d,
            RECT {
                left: ix,
                top: y,
                right: ix + iw,
                bottom: y + scale_px(30, dpi),
            },
            &format!("Import {}", b.label()),
            false,
            false,
            dpi_s,
            palette,
            &mut st.hit_rects,
            InternalHitAction::Profile(ProfileAction::ImportFromBrowser(b)),
        );
        ix += iw + scale_px(10, dpi);
    }
}

struct PromptState {
    edit_hwnd: HWND,
    edit_box: RECT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    palette: ThemePalette,
    dpi: u32,
    result: Option<String>,
    done: bool,
}

/// Shows a themed modal Win32 text-input dialog and returns `Some(text)` if OK was clicked.
pub unsafe fn prompt_text_dialog(
    parent: HWND,
    title: &str,
    label: &str,
    initial: &str,
    palette: ThemePalette,
    font: HFONT,
) -> Option<String> {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    let dpi = GetDpiForWindow(parent).max(96);
    let sc = |dp: i32| scale_px(dp, dpi);

    let hinstance = GetModuleHandleW(None).ok()?;
    let class_name = w!("VelocePromptDialog");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(prompt_wnd_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        hIcon: crate::core::branding::load_brand_icon(32),
        hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
        hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.dialog_bg)),
        ..Default::default()
    };
    RegisterClassW(&wc);

    let mut pr = RECT::default();
    let _ = GetWindowRect(parent, &mut pr);
    let dw = sc(420);
    let dh = sc(200);
    let dx = pr.left + ((pr.right - pr.left) - dw) / 2;
    let dy = pr.top + ((pr.bottom - pr.top) - dh) / 2;

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = CreateWindowExW(
        Default::default(),
        class_name,
        windows::core::PCWSTR(title_w.as_ptr()),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        dx,
        dy,
        dw,
        dh,
        parent,
        None,
        hinstance,
        None,
    )
    .ok()?;

    crate::core::branding::apply_window_icons(hwnd, dpi);
    let dark: i32 = if palette.is_dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const i32 as *const core::ffi::c_void,
        std::mem::size_of::<i32>() as u32,
    );
    let cap_c = palette.dialog_bg;
    let _ = DwmSetWindowAttribute(
        hwnd,
        windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(35),
        &cap_c as *const u32 as *const core::ffi::c_void,
        std::mem::size_of::<u32>() as u32,
    );

    let mut cr = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut cr);
    let cw = (cr.right - cr.left).max(sc(360));
    let pad = sc(24);
    let field_w = cw - pad * 2;
    let input_h = sc(36);

    let lbl_w: Vec<u16> = label.encode_utf16().chain(std::iter::once(0)).collect();
    let lbl_hwnd = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        windows::core::PCWSTR(lbl_w.as_ptr()),
        WS_CHILD | WS_VISIBLE,
        pad,
        sc(16),
        field_w,
        sc(20),
        hwnd,
        None,
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(lbl_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let edit_box = RECT {
        left: pad,
        top: sc(42),
        right: pad + field_w,
        bottom: sc(42) + input_h,
    };
    let init_w: Vec<u16> = initial.encode_utf16().chain(std::iter::once(0)).collect();
    let edit_hwnd = CreateWindowExW(
        Default::default(),
        w!("EDIT"),
        windows::core::PCWSTR(init_w.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        edit_box.left + sc(12),
        edit_box.top + sc(8),
        field_w - sc(24),
        sc(20),
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(101 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(edit_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    let _ = windows::Win32::UI::Shell::SetWindowSubclass(
        edit_hwnd,
        Some(dlg_edit_subclass_proc),
        12,
        0,
    );

    let btn_w = sc(90);
    let btn_h = sc(34);
    let btn_y = sc(100);
    let ok_x = cw - pad - btn_w;
    let cancel_x = ok_x - sc(10) - btn_w;

    let cancel_hwnd = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        w!("Cancel"),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0000_000B),
        cancel_x,
        btn_y,
        btn_w,
        btn_h,
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(2 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(cancel_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let ok_hwnd = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        w!("OK"),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0000_000B),
        ok_x,
        btn_y,
        btn_w,
        btn_h,
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(1 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(ok_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let st = Box::new(PromptState {
        edit_hwnd,
        edit_box,
        bg_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.dialog_bg)),
        edit_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.input_bg)),
        palette,
        dpi,
        result: None,
        done: false,
    });
    let st_ptr = Box::into_raw(st);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, st_ptr as isize);

    let _ = EnableWindow(parent, false);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetFocus(edit_hwnd);

    let mut msg = MSG::default();
    while !(*st_ptr).done && GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN {
            if msg.wParam.0 == 0x0D {
                (*st_ptr).result = Some(read_hwnd_text((*st_ptr).edit_hwnd));
                (*st_ptr).done = true;
                break;
            } else if msg.wParam.0 == 0x1B {
                (*st_ptr).result = None;
                (*st_ptr).done = true;
                break;
            }
        }
        if windows::Win32::UI::WindowsAndMessaging::IsDialogMessageW(hwnd, &msg).as_bool() {
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    let res = (*st_ptr).result.clone();
    let _ = EnableWindow(parent, true);
    let _ = DestroyWindow(hwnd);
    res
}

unsafe extern "system" fn prompt_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut PromptState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_PAINT => {
            use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
            let border = if focus == st.edit_hwnd {
                st.palette.accent
            } else {
                st.palette.omnibox_border
            };
            draw_rounded_gdi_box(
                hdc,
                st.edit_box,
                scale_px(10, st.dpi),
                st.palette.input_bg,
                border,
            );
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        0x002B => {
            use windows::Win32::Foundation::COLORREF;
            use windows::Win32::Graphics::Gdi::{
                DrawTextW, FillRect, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
                TRANSPARENT,
            };
            #[repr(C)]
            struct DrawItemStruct {
                ctl_type: u32,
                ctl_id: u32,
                item_id: u32,
                item_action: u32,
                item_state: u32,
                hwnd_item: HWND,
                hdc: HDC,
                rc_item: RECT,
                item_data: usize,
            }
            let dis = &*(lparam.0 as *const DrawItemStruct);
            let _ = FillRect(dis.hdc, &dis.rc_item, st.bg_brush);
            let is_ok = dis.ctl_id == 1;
            let (fill, border, fg) = if is_ok {
                (st.palette.accent, st.palette.accent, 0x00FF_FFFF)
            } else {
                (
                    st.palette.surface_subtle,
                    st.palette.border_subtle,
                    st.palette.text_primary,
                )
            };
            draw_rounded_gdi_box(dis.hdc, dis.rc_item, scale_px(10, st.dpi), fill, border);
            let _ = SetBkMode(dis.hdc, TRANSPARENT);
            let _ = SetTextColor(dis.hdc, COLORREF(fg));
            let mut txt: Vec<u16> = if is_ok { "OK" } else { "Cancel" }.encode_utf16().collect();
            let mut rc = dis.rc_item;
            let _ = DrawTextW(
                dis.hdc,
                &mut txt,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.text_primary),
            );
            SetBkColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.dialog_bg),
            );
            LRESULT(st.bg_brush.0 as isize)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.text_primary),
            );
            SetBkColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.input_bg),
            );
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            if id == 1 {
                let len = GetWindowTextLengthW(st.edit_hwnd);
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = GetWindowTextW(st.edit_hwnd, &mut buf);
                st.result = Some(String::from_utf16_lossy(&buf[..copied as usize]));
                st.done = true;
            } else if id == 2 {
                st.result = None;
                st.done = true;
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            st.result = None;
            st.done = true;
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let boxed = Box::from_raw(ptr);
            let _ = DeleteObject(boxed.bg_brush);
            let _ = DeleteObject(boxed.edit_brush);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Validates and normalizes shortcut Name + URL inputs.
/// Supports `localhost:PORT`, IP addresses, and domain names missing a scheme,
/// while rejecting unsafe schemes (`javascript:`, `file:`, etc.) and plain search queries.
pub fn validate_shortcut_inputs(name: &str, raw_url: &str) -> Result<(String, String), String> {
    let clean_name = name.trim();
    if clean_name.is_empty() {
        return Err("Enter a shortcut name.".to_string());
    }
    let trimmed_url = raw_url.trim();
    if trimmed_url.is_empty() {
        return Err("Enter a website URL.".to_string());
    }
    match crate::core::navigation::resolve_omnibox_input(trimmed_url, SearchEngine::Google) {
        crate::core::navigation::NavigationTarget::Url(u) => Ok((clean_name.to_string(), u)),
        crate::core::navigation::NavigationTarget::Blocked { reason } => Err(reason),
        crate::core::navigation::NavigationTarget::Search { .. } => {
            Err("Enter a valid URL (e.g. https://example.com or localhost:3000).".to_string())
        }
    }
}

struct ShortcutDialogState {
    name_hwnd: HWND,
    url_hwnd: HWND,
    err_hwnd: HWND,
    done_hwnd: HWND,
    cancel_hwnd: HWND,
    name_box: RECT,
    url_box: RECT,
    bg_brush: HBRUSH,
    edit_brush: HBRUSH,
    palette: ThemePalette,
    dpi: u32,
    dirty: bool,
    result: Option<(String, String)>,
    done: bool,
}

unsafe fn read_hwnd_text(hwnd: HWND) -> String {
    let len = GetWindowTextLengthW(hwnd);
    if len <= 0 {
        return String::new();
    }
    let mut buf = vec![0u16; (len + 1) as usize];
    let copied = GetWindowTextW(hwnd, &mut buf);
    String::from_utf16_lossy(&buf[..copied as usize])
}

unsafe fn update_shortcut_dialog_validation(st: &ShortcutDialogState) -> Option<(String, String)> {
    let name = read_hwnd_text(st.name_hwnd);
    let url = read_hwnd_text(st.url_hwnd);
    match validate_shortcut_inputs(&name, &url) {
        Ok(pair) => {
            let empty_w: Vec<u16> = vec![0];
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                st.err_hwnd,
                windows::core::PCWSTR(empty_w.as_ptr()),
            );
            let _ = EnableWindow(st.done_hwnd, true);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(st.done_hwnd, None, false);
            Some(pair)
        }
        Err(msg) => {
            let shown = if st.dirty { msg.as_str() } else { "" };
            let wmsg: Vec<u16> = shown.encode_utf16().chain(std::iter::once(0)).collect();
            let _ = windows::Win32::UI::WindowsAndMessaging::SetWindowTextW(
                st.err_hwnd,
                windows::core::PCWSTR(wmsg.as_ptr()),
            );
            let _ = EnableWindow(st.done_hwnd, false);
            let _ = windows::Win32::Graphics::Gdi::InvalidateRect(st.done_hwnd, None, false);
            None
        }
    }
}

/// Shows a themed modal Win32 dialog for adding or editing a New Tab shortcut.
pub unsafe fn prompt_shortcut_dialog(
    parent: HWND,
    title: &str,
    initial_name: &str,
    initial_url: &str,
    palette: ThemePalette,
    font: HFONT,
) -> Option<(String, String)> {
    use windows::Win32::UI::HiDpi::GetDpiForWindow;
    let dpi = GetDpiForWindow(parent).max(96);
    let sc = |dp: i32| scale_px(dp, dpi);

    let hinstance = GetModuleHandleW(None).ok()?;
    let class_name = w!("VeloceShortcutDialog");
    let wc = WNDCLASSW {
        lpfnWndProc: Some(shortcut_dlg_proc),
        hInstance: hinstance.into(),
        lpszClassName: class_name,
        hIcon: crate::core::branding::load_brand_icon(32),
        hCursor: LoadCursorW(None, IDC_ARROW).ok()?,
        hbrBackground: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.dialog_bg)),
        ..Default::default()
    };
    RegisterClassW(&wc);

    let mut pr = RECT::default();
    let _ = GetWindowRect(parent, &mut pr);
    let dw = sc(440);
    let dh = sc(282);
    let dx = pr.left + ((pr.right - pr.left) - dw) / 2;
    let dy = pr.top + ((pr.bottom - pr.top) - dh) / 2;

    let title_w: Vec<u16> = title.encode_utf16().chain(std::iter::once(0)).collect();
    let hwnd = CreateWindowExW(
        Default::default(),
        class_name,
        windows::core::PCWSTR(title_w.as_ptr()),
        WS_POPUP | WS_CAPTION | WS_SYSMENU,
        dx,
        dy,
        dw,
        dh,
        parent,
        None,
        hinstance,
        None,
    )
    .ok()?;

    crate::core::branding::apply_window_icons(hwnd, dpi);
    let dark: i32 = if palette.is_dark { 1 } else { 0 };
    let _ = DwmSetWindowAttribute(
        hwnd,
        DWMWA_USE_IMMERSIVE_DARK_MODE,
        &dark as *const i32 as *const core::ffi::c_void,
        std::mem::size_of::<i32>() as u32,
    );
    let cap_c = palette.dialog_bg;
    let _ = DwmSetWindowAttribute(
        hwnd,
        windows::Win32::Graphics::Dwm::DWMWINDOWATTRIBUTE(35), // DWMWA_CAPTION_COLOR
        &cap_c as *const u32 as *const core::ffi::c_void,
        std::mem::size_of::<u32>() as u32,
    );

    let mut cr = RECT::default();
    let _ = windows::Win32::UI::WindowsAndMessaging::GetClientRect(hwnd, &mut cr);
    let cw = (cr.right - cr.left).max(sc(380));
    let pad = sc(24);
    let field_w = cw - pad * 2;
    let input_h = sc(36);

    let lbl1 = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        w!("Name"),
        WS_CHILD | WS_VISIBLE,
        pad,
        sc(16),
        field_w,
        sc(20),
        hwnd,
        None,
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(lbl1, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let name_box = RECT {
        left: pad,
        top: sc(40),
        right: pad + field_w,
        bottom: sc(40) + input_h,
    };
    let init_nw: Vec<u16> = initial_name
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let name_hwnd = CreateWindowExW(
        Default::default(),
        w!("EDIT"),
        windows::core::PCWSTR(init_nw.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        name_box.left + sc(12),
        name_box.top + sc(8),
        field_w - sc(24),
        sc(20),
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(101 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(name_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    let _ = windows::Win32::UI::Shell::SetWindowSubclass(
        name_hwnd,
        Some(dlg_edit_subclass_proc),
        10,
        0,
    );

    let lbl2 = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        w!("URL"),
        WS_CHILD | WS_VISIBLE,
        pad,
        sc(88),
        field_w,
        sc(20),
        hwnd,
        None,
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(lbl2, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let url_box = RECT {
        left: pad,
        top: sc(112),
        right: pad + field_w,
        bottom: sc(112) + input_h,
    };
    let init_uw: Vec<u16> = initial_url
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    let url_hwnd = CreateWindowExW(
        Default::default(),
        w!("EDIT"),
        windows::core::PCWSTR(init_uw.as_ptr()),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(ES_AUTOHSCROLL as u32),
        url_box.left + sc(12),
        url_box.top + sc(8),
        field_w - sc(24),
        sc(20),
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(102 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(url_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));
    let _ =
        windows::Win32::UI::Shell::SetWindowSubclass(url_hwnd, Some(dlg_edit_subclass_proc), 11, 0);

    let err_hwnd = CreateWindowExW(
        Default::default(),
        w!("STATIC"),
        w!(""),
        WS_CHILD | WS_VISIBLE,
        pad,
        sc(156),
        field_w,
        sc(20),
        hwnd,
        None,
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(err_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let btn_w = sc(90);
    let btn_h = sc(34);
    let btn_y = sc(188);
    let done_x = cw - pad - btn_w;
    let cancel_x = done_x - sc(10) - btn_w;

    let cancel_hwnd = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        w!("Cancel"),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0000_000B), // BS_OWNERDRAW
        cancel_x,
        btn_y,
        btn_w,
        btn_h,
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(2 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(cancel_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let done_hwnd = CreateWindowExW(
        Default::default(),
        w!("BUTTON"),
        w!("Done"),
        WS_CHILD
            | WS_VISIBLE
            | WS_TABSTOP
            | windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE(0x0000_000B), // BS_OWNERDRAW
        done_x,
        btn_y,
        btn_w,
        btn_h,
        hwnd,
        windows::Win32::UI::WindowsAndMessaging::HMENU(1 as _),
        hinstance,
        None,
    )
    .ok()?;
    SendMessageW(done_hwnd, WM_SETFONT, WPARAM(font.0 as usize), LPARAM(1));

    let st = Box::new(ShortcutDialogState {
        name_hwnd,
        url_hwnd,
        err_hwnd,
        done_hwnd,
        cancel_hwnd,
        name_box,
        url_box,
        bg_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.dialog_bg)),
        edit_brush: CreateSolidBrush(windows::Win32::Foundation::COLORREF(palette.input_bg)),
        palette,
        dpi,
        dirty: false,
        result: None,
        done: false,
    });
    let st_ptr = Box::into_raw(st);
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, st_ptr as isize);
    let _ = update_shortcut_dialog_validation(&*st_ptr);

    let _ = EnableWindow(parent, false);
    let _ = ShowWindow(hwnd, SW_SHOW);
    let _ = SetFocus(name_hwnd);

    let mut msg = MSG::default();
    while !(*st_ptr).done && GetMessageW(&mut msg, None, 0, 0).as_bool() {
        if msg.message == windows::Win32::UI::WindowsAndMessaging::WM_KEYDOWN {
            if msg.wParam.0 == 0x0D {
                (*st_ptr).dirty = true;
                if let Some(pair) = update_shortcut_dialog_validation(&*st_ptr) {
                    (*st_ptr).result = Some(pair);
                    (*st_ptr).done = true;
                    break;
                }
            } else if msg.wParam.0 == 0x1B {
                (*st_ptr).result = None;
                (*st_ptr).done = true;
                break;
            }
        }
        if windows::Win32::UI::WindowsAndMessaging::IsDialogMessageW(hwnd, &msg).as_bool() {
            continue;
        }
        let _ = TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }

    let res = (*st_ptr).result.clone();
    let _ = EnableWindow(parent, true);
    let _ = DestroyWindow(hwnd);
    res
}

unsafe fn draw_rounded_gdi_box(hdc: HDC, r: RECT, radius: i32, fill_rgb: u32, border_rgb: u32) {
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::{
        CreatePen, CreateSolidBrush, DeleteObject, RoundRect, SelectObject, PS_SOLID,
    };
    let pen = CreatePen(PS_SOLID, 1, COLORREF(border_rgb));
    let brush = CreateSolidBrush(COLORREF(fill_rgb));
    let old_pen = SelectObject(hdc, pen);
    let old_brush = SelectObject(hdc, brush);
    let _ = RoundRect(hdc, r.left, r.top, r.right, r.bottom, radius, radius);
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
    let _ = DeleteObject(pen);
    let _ = DeleteObject(brush);
}

unsafe extern "system" fn dlg_edit_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _uid: usize,
    _ref_data: usize,
) -> LRESULT {
    if let Some(res) = crate::ui::omnibox::handle_edit_ctrl_shortcuts(hwnd, msg, wparam) {
        return res;
    }
    windows::Win32::UI::Shell::DefSubclassProc(hwnd, msg, wparam, lparam)
}

unsafe extern "system" fn shortcut_dlg_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut ShortcutDialogState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;
    match msg {
        windows::Win32::UI::WindowsAndMessaging::WM_PAINT => {
            use windows::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
            let mut ps = PAINTSTRUCT::default();
            let hdc = BeginPaint(hwnd, &mut ps);
            let focus = windows::Win32::UI::Input::KeyboardAndMouse::GetFocus();
            let rad = scale_px(10, st.dpi);
            let name_border = if focus == st.name_hwnd {
                st.palette.accent
            } else {
                st.palette.omnibox_border
            };
            let url_border = if focus == st.url_hwnd {
                st.palette.accent
            } else {
                st.palette.omnibox_border
            };
            draw_rounded_gdi_box(hdc, st.name_box, rad, st.palette.input_bg, name_border);
            draw_rounded_gdi_box(hdc, st.url_box, rad, st.palette.input_bg, url_border);
            let _ = EndPaint(hwnd, &ps);
            LRESULT(0)
        }
        0x002B => {
            // WM_DRAWITEM for modern rounded Done / Cancel buttons
            use windows::Win32::Foundation::COLORREF;
            use windows::Win32::Graphics::Gdi::{
                DrawTextW, FillRect, SetBkMode, SetTextColor, DT_CENTER, DT_SINGLELINE, DT_VCENTER,
                TRANSPARENT,
            };
            #[repr(C)]
            struct DrawItemStruct {
                ctl_type: u32,
                ctl_id: u32,
                item_id: u32,
                item_action: u32,
                item_state: u32,
                hwnd_item: HWND,
                hdc: HDC,
                rc_item: RECT,
                item_data: usize,
            }
            let dis = &*(lparam.0 as *const DrawItemStruct);
            let _ = FillRect(dis.hdc, &dis.rc_item, st.bg_brush);
            let is_done = dis.ctl_id == 1;
            let disabled = (dis.item_state & 0x0004) != 0; // ODS_DISABLED
            let (fill, border, fg) = if is_done {
                if disabled {
                    (
                        st.palette.surface_subtle,
                        st.palette.border_subtle,
                        st.palette.text_muted,
                    )
                } else {
                    (st.palette.accent, st.palette.accent, 0x00FF_FFFF)
                }
            } else {
                (
                    st.palette.surface_subtle,
                    st.palette.border_subtle,
                    st.palette.text_primary,
                )
            };
            let rad = scale_px(10, st.dpi);
            draw_rounded_gdi_box(dis.hdc, dis.rc_item, rad, fill, border);
            let _ = SetBkMode(dis.hdc, TRANSPARENT);
            let _ = SetTextColor(dis.hdc, COLORREF(fg));
            let mut txt: Vec<u16> = if is_done { "Done" } else { "Cancel" }
                .encode_utf16()
                .collect();
            let mut rc = dis.rc_item;
            let _ = DrawTextW(
                dis.hdc,
                &mut txt,
                &mut rc,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
            let _ = st.cancel_hwnd;
            LRESULT(1)
        }
        WM_CTLCOLORSTATIC => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            let ctrl = HWND(lparam.0 as *mut core::ffi::c_void);
            let fg = if ctrl == st.err_hwnd {
                st.palette.danger
            } else {
                st.palette.text_primary
            };
            SetTextColor(hdc, windows::Win32::Foundation::COLORREF(fg));
            SetBkColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.dialog_bg),
            );
            LRESULT(st.bg_brush.0 as isize)
        }
        WM_CTLCOLOREDIT => {
            let hdc = HDC(wparam.0 as *mut core::ffi::c_void);
            SetTextColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.text_primary),
            );
            SetBkColor(
                hdc,
                windows::Win32::Foundation::COLORREF(st.palette.input_bg),
            );
            LRESULT(st.edit_brush.0 as isize)
        }
        WM_COMMAND => {
            let id = wparam.0 & 0xFFFF;
            let code = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if id == 1 {
                st.dirty = true;
                if let Some(pair) = update_shortcut_dialog_validation(st) {
                    st.result = Some(pair);
                    st.done = true;
                }
            } else if id == 2 {
                st.result = None;
                st.done = true;
            } else if (id == 101 || id == 102)
                && code == windows::Win32::UI::WindowsAndMessaging::EN_CHANGE
            {
                st.dirty = true;
                let _ = update_shortcut_dialog_validation(st);
            } else if (id == 101 || id == 102) && (code == 0x0100 || code == 0x0200) {
                // EN_SETFOCUS / EN_KILLFOCUS -> repaint rounded input border
                let _ = windows::Win32::Graphics::Gdi::InvalidateRect(hwnd, None, false);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            st.result = None;
            st.done = true;
            LRESULT(0)
        }
        WM_NCDESTROY => {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            let boxed = Box::from_raw(ptr);
            let _ = DeleteObject(boxed.bg_brush);
            let _ = DeleteObject(boxed.edit_brush);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::validate_shortcut_inputs;

    #[test]
    fn normalizes_and_validates_shortcuts() {
        assert_eq!(
            validate_shortcut_inputs("Rust", "rust-lang.org").unwrap(),
            ("Rust".to_string(), "https://rust-lang.org/".to_string())
        );
        assert_eq!(
            validate_shortcut_inputs("Local", "localhost:3000").unwrap(),
            ("Local".to_string(), "http://localhost:3000/".to_string())
        );
        assert!(validate_shortcut_inputs("", "https://example.com").is_err());
        assert!(validate_shortcut_inputs("Bad", "javascript:alert(1)").is_err());
        assert!(validate_shortcut_inputs("Query", "not a url").is_err());
    }

    #[test]
    fn hit_test_respects_viewport_clipping() {
        let mut st = super::InternalPageState {
            viewport_rect: windows::Win32::Foundation::RECT {
                left: 0,
                top: 100,
                right: 1000,
                bottom: 700,
            },
            ..Default::default()
        };
        st.hit_rects.push((
            windows::Win32::Foundation::RECT {
                left: 260,
                top: 60,
                right: 400,
                bottom: 130,
            },
            super::InternalHitAction::PerfSuspendEligible,
        ));
        // Point inside the rect's original top (60..100), but above the content viewport (top=100)
        assert!(super::hit_test_internal_page(&st, 300, 80).is_none());
        // Point inside both the hit rect and the content viewport
        assert!(super::hit_test_internal_page(&st, 300, 110).is_some());
    }
}
