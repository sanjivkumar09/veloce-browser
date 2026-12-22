use std::collections::HashSet;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

use windows::Win32::Foundation::RECT;

use crate::core::migration::{
    BrowserKind, DiscoveredBrowser, MigrationCategory, MigrationProgress, MigrationReport,
    ProfileConflictResolution,
};
use crate::core::profile::ProfileInfo;
use crate::core::theme::ThemePalette;
use crate::ui::chrome::scale_px;
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum OnboardingStep {
    #[default]
    Welcome,
    SelectBrowser,
    SelectProfiles,
    SelectCategories,
    Preview,
    Progress,
    Report,
}

impl OnboardingStep {
    pub fn step_number(self) -> Option<(usize, &'static str)> {
        match self {
            Self::Welcome => None,
            Self::SelectBrowser => Some((1, "Select Source Browser")),
            Self::SelectProfiles => Some((2, "Select Profiles")),
            Self::SelectCategories => Some((3, "Select Data Categories")),
            Self::Preview => Some((4, "Preview Migration")),
            Self::Progress => Some((5, "Importing Data")),
            Self::Report => Some((6, "Migration Complete")),
        }
    }
}

#[derive(Debug, Clone)]
pub enum MigrationAction {
    StartImportFlow,
    StartFresh,
    SkipForNow,
    RefreshDiscovery,
    ToggleBrowser(BrowserKind),
    ToggleProfile(usize, usize),
    CycleConflict(usize, usize),
    SelectAllProfiles(bool),
    ToggleCategory(MigrationCategory),
    GoToStep(OnboardingStep),
    BeginMigration,
    CancelMigration,
    OpenImportedProfile(String),
    SignInAgain,
    Finish,
}

#[derive(Clone)]
pub struct MigrationWizardState {
    pub step: OnboardingStep,
    pub discovered: Vec<DiscoveredBrowser>,
    pub selected_browsers: HashSet<BrowserKind>,
    /// Keyed by `(browser_idx, profile_idx)` in `discovered`.
    pub selected_profiles: HashSet<(usize, usize)>,
    pub conflicts: Vec<((usize, usize), ProfileConflictResolution)>,
    pub categories: HashSet<MigrationCategory>,
    pub progress: Arc<Mutex<MigrationProgress>>,
    pub report: Arc<Mutex<Option<MigrationReport>>>,
    pub cancel_flag: Arc<AtomicBool>,
    pub running: bool,
}

impl Default for MigrationWizardState {
    fn default() -> Self {
        let mut categories = HashSet::new();
        categories.insert(MigrationCategory::Bookmarks);
        categories.insert(MigrationCategory::History);
        categories.insert(MigrationCategory::Shortcuts);
        categories.insert(MigrationCategory::Appearance);
        categories.insert(MigrationCategory::Downloads);
        categories.insert(MigrationCategory::OpenTabs);
        Self {
            step: OnboardingStep::Welcome,
            discovered: Vec::new(),
            selected_browsers: HashSet::new(),
            selected_profiles: HashSet::new(),
            conflicts: Vec::new(),
            categories,
            progress: Arc::new(Mutex::new(MigrationProgress::default())),
            report: Arc::new(Mutex::new(None)),
            cancel_flag: Arc::new(AtomicBool::new(false)),
            running: false,
        }
    }
}

impl MigrationWizardState {
    pub fn set_discovered(
        &mut self,
        browsers: Vec<DiscoveredBrowser>,
        existing_profiles: &[ProfileInfo],
    ) {
        self.selected_browsers.clear();
        self.selected_profiles.clear();
        self.conflicts.clear();
        for (bi, b) in browsers.iter().enumerate() {
            self.selected_browsers.insert(b.browser);
            for (pi, p) in b.profiles.iter().enumerate() {
                self.selected_profiles.insert((bi, pi));
                let src_key = format!("{}:{}", b.browser.short_tag(), p.dir_name);
                let res = if let Some(existing) = existing_profiles
                    .iter()
                    .find(|ep| ep.source_key.as_deref() == Some(src_key.as_str()))
                {
                    ProfileConflictResolution::MergeIntoExisting(existing.id.clone())
                } else {
                    ProfileConflictResolution::CreateNew
                };
                self.conflicts.push(((bi, pi), res));
            }
        }
        self.discovered = browsers;
    }

    pub fn conflict_for(&self, bi: usize, pi: usize) -> ProfileConflictResolution {
        self.conflicts
            .iter()
            .find(|(k, _)| *k == (bi, pi))
            .map(|(_, v)| v.clone())
            .unwrap_or(ProfileConflictResolution::CreateNew)
    }

    pub fn cycle_conflict(&mut self, bi: usize, pi: usize, existing: &[ProfileInfo]) {
        let cur = self.conflict_for(bi, pi);
        let first_existing = existing
            .first()
            .map(|p| p.id.clone())
            .unwrap_or_else(|| "default".to_string());
        let next = match cur {
            ProfileConflictResolution::CreateNew => {
                ProfileConflictResolution::MergeIntoExisting(first_existing)
            }
            ProfileConflictResolution::MergeIntoExisting(_) => ProfileConflictResolution::Skip,
            ProfileConflictResolution::Skip => ProfileConflictResolution::CreateNew,
        };
        if let Some(entry) = self.conflicts.iter_mut().find(|(k, _)| *k == (bi, pi)) {
            entry.1 = next;
        } else {
            self.conflicts.push(((bi, pi), next));
        }
    }
}

pub fn format_bytes_short(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0))
    } else if bytes >= 1024 {
        format!("{:.0} KB", bytes as f64 / 1024.0)
    } else {
        format!("{bytes} B")
    }
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_welcome_and_wizard(
    d2d: &mut D2dRenderer,
    wiz: &MigrationWizardState,
    existing_profiles: &[ProfileInfo],
    rc: RECT,
    dpi: u32,
    palette: &ThemePalette,
    hits: &mut Vec<(RECT, MigrationAction)>,
) {
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let page_w = (rc.right - rc.left).max(400);
    let card_w = (page_w - scale_px(96, dpi)).clamp(scale_px(520, dpi), scale_px(820, dpi));
    let left = rc.left + (page_w - card_w) / 2;
    let mut y = rc.top + scale_px(40, dpi);

    // Subtle Champagne/Graphite hero card
    let card_h = (rc.bottom - y - scale_px(32, dpi)).max(scale_px(420, dpi));
    let card_rc = RECT {
        left,
        top: y,
        right: left + card_w,
        bottom: y + card_h,
    };
    d2d.fill_rounded_rect(card_rc, 16.0 * dpi_s, palette.surface_elevated, 0.96);
    d2d.stroke_rounded_rect(card_rc, 16.0 * dpi_s, palette.omnibox_border, 1.0, 1.0);

    let pad = scale_px(32, dpi);
    let ix = left + pad;
    let iw = card_w - pad * 2;
    y += pad;

    // Brand Pill
    d2d.draw_text_scaled(
        "VELOCE BROWSER",
        RECT {
            left: ix,
            top: y,
            right: ix + iw,
            bottom: y + scale_px(20, dpi),
        },
        palette.accent,
        1.0,
        TextStyle::Caption,
        TextAlign::Left,
        dpi_s,
    );
    y += scale_px(24, dpi);

    if let Some((num, title)) = wiz.step.step_number() {
        d2d.draw_text_scaled(
            &format!("Step {num} of 6 — {title}"),
            RECT {
                left: ix,
                top: y,
                right: ix + iw,
                bottom: y + scale_px(34, dpi),
            },
            palette.text_primary,
            1.0,
            TextStyle::Heading,
            TextAlign::Left,
            dpi_s,
        );
        y += scale_px(42, dpi);
    }

    let add_btn = |d2d: &mut D2dRenderer,
                   hits: &mut Vec<(RECT, MigrationAction)>,
                   label: &str,
                   primary: bool,
                   bx: i32,
                   bw: i32,
                   by: i32,
                   act: MigrationAction| {
        let br = RECT {
            left: bx,
            top: by,
            right: bx + bw,
            bottom: by + scale_px(36, dpi),
        };
        if primary {
            d2d.fill_rounded_rect(br, 9.0 * dpi_s, palette.accent, 1.0);
            d2d.draw_text_scaled(
                label,
                br,
                0xFFFFFF,
                1.0,
                TextStyle::BodySemiBold,
                TextAlign::Center,
                dpi_s,
            );
        } else {
            d2d.fill_rounded_rect(br, 9.0 * dpi_s, palette.tab_hover_bg, 1.0);
            d2d.stroke_rounded_rect(br, 9.0 * dpi_s, palette.omnibox_border, 1.0, 1.0);
            d2d.draw_text_scaled(
                label,
                br,
                palette.text_primary,
                1.0,
                TextStyle::Body,
                TextAlign::Center,
                dpi_s,
            );
        }
        hits.push((br, act));
    };

    match wiz.step {
        OnboardingStep::Welcome => {
            d2d.draw_text_scaled(
                "Welcome to Veloce",
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(44, dpi),
                },
                palette.text_primary,
                1.0,
                TextStyle::Heading,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(46, dpi);
            d2d.draw_text_scaled(
                "Fast, resource-efficient native browsing.",
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(24, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Body,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(24, dpi);
            d2d.draw_text_scaled(
                "Bring bookmarks, history, shortcuts, and profiles from Chrome, Edge, Brave, or Chromium.",
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(24, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Body,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(44, dpi);

            add_btn(
                d2d,
                hits,
                "Import from another browser",
                true,
                ix,
                scale_px(250, dpi),
                y,
                MigrationAction::StartImportFlow,
            );
            add_btn(
                d2d,
                hits,
                "Start fresh",
                false,
                ix + scale_px(262, dpi),
                scale_px(130, dpi),
                y,
                MigrationAction::StartFresh,
            );
            add_btn(
                d2d,
                hits,
                "Skip for now",
                false,
                ix + scale_px(404, dpi),
                scale_px(130, dpi),
                y,
                MigrationAction::SkipForNow,
            );
            y += scale_px(64, dpi);
            d2d.draw_text_scaled(
                "All migration runs locally on your device. Passwords, cookies, and active login tokens are never extracted.",
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(24, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
        }
        OnboardingStep::SelectBrowser => {
            if wiz.discovered.is_empty() {
                d2d.draw_text_scaled(
                    "No supported browsers (Chrome, Edge, Brave, Chromium) were detected under this Windows user account.",
                    RECT {
                        left: ix,
                        top: y,
                        right: ix + iw,
                        bottom: y + scale_px(44, dpi),
                    },
                    palette.text_muted,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                y += scale_px(56, dpi);
            } else {
                for b in &wiz.discovered {
                    let sel = wiz.selected_browsers.contains(&b.browser);
                    let row = RECT {
                        left: ix,
                        top: y,
                        right: ix + iw,
                        bottom: y + scale_px(54, dpi),
                    };
                    d2d.fill_rounded_rect(
                        row,
                        10.0 * dpi_s,
                        if sel {
                            palette.accent
                        } else {
                            palette.tab_hover_bg
                        },
                        if sel { 0.14 } else { 0.85 },
                    );
                    d2d.stroke_rounded_rect(
                        row,
                        10.0 * dpi_s,
                        if sel {
                            palette.accent
                        } else {
                            palette.omnibox_border
                        },
                        1.0,
                        1.0,
                    );
                    let status = if b.is_running {
                        " • Running (close if DB locked)"
                    } else if b.managed_restricted {
                        " • Managed policy detected"
                    } else {
                        ""
                    };
                    let lbl = format!(
                        "{} {}  —  {} profile(s){}",
                        if sel { "☑" } else { "☐" },
                        b.browser.label(),
                        b.profiles.len(),
                        status
                    );
                    d2d.draw_text_scaled(
                        &lbl,
                        RECT {
                            left: row.left + scale_px(14, dpi),
                            top: row.top,
                            right: row.right - scale_px(14, dpi),
                            bottom: row.bottom,
                        },
                        palette.text_primary,
                        1.0,
                        TextStyle::BodySemiBold,
                        TextAlign::Left,
                        dpi_s,
                    );
                    hits.push((row, MigrationAction::ToggleBrowser(b.browser)));
                    y += scale_px(64, dpi);
                }
            }
            add_btn(
                d2d,
                hits,
                "Refresh",
                false,
                ix,
                scale_px(110, dpi),
                y,
                MigrationAction::RefreshDiscovery,
            );
            if !wiz.selected_browsers.is_empty() {
                add_btn(
                    d2d,
                    hits,
                    "Next: Select Profiles",
                    true,
                    ix + iw - scale_px(190, dpi),
                    scale_px(190, dpi),
                    y,
                    MigrationAction::GoToStep(OnboardingStep::SelectProfiles),
                );
            }
        }
        OnboardingStep::SelectProfiles => {
            add_btn(
                d2d,
                hits,
                "Select All",
                false,
                ix,
                scale_px(110, dpi),
                y,
                MigrationAction::SelectAllProfiles(true),
            );
            add_btn(
                d2d,
                hits,
                "Deselect All",
                false,
                ix + scale_px(120, dpi),
                scale_px(120, dpi),
                y,
                MigrationAction::SelectAllProfiles(false),
            );
            y += scale_px(48, dpi);

            for (bi, b) in wiz.discovered.iter().enumerate() {
                if !wiz.selected_browsers.contains(&b.browser) {
                    continue;
                }
                for (pi, p) in b.profiles.iter().enumerate() {
                    if y + scale_px(62, dpi) > card_rc.bottom - scale_px(64, dpi) {
                        break;
                    }
                    let sel = wiz.selected_profiles.contains(&(bi, pi));
                    let row = RECT {
                        left: ix,
                        top: y,
                        right: ix + iw - scale_px(176, dpi),
                        bottom: y + scale_px(50, dpi),
                    };
                    d2d.fill_rounded_rect(
                        row,
                        9.0 * dpi_s,
                        if sel {
                            palette.accent
                        } else {
                            palette.tab_hover_bg
                        },
                        if sel { 0.14 } else { 0.85 },
                    );
                    d2d.stroke_rounded_rect(
                        row,
                        9.0 * dpi_s,
                        if sel {
                            palette.accent
                        } else {
                            palette.omnibox_border
                        },
                        1.0,
                        1.0,
                    );
                    let summary = format!(
                        "{} {} {} ({}) — {} bookmarks, {} history, {}",
                        if sel { "☑" } else { "☐" },
                        p.avatar_icon,
                        p.display_name,
                        b.browser.short_tag(),
                        p.bookmark_count,
                        p.history_count,
                        format_bytes_short(p.estimated_bytes),
                    );
                    d2d.draw_text_scaled(
                        &summary,
                        RECT {
                            left: row.left + scale_px(12, dpi),
                            top: row.top,
                            right: row.right - scale_px(8, dpi),
                            bottom: row.bottom,
                        },
                        palette.text_primary,
                        1.0,
                        TextStyle::Body,
                        TextAlign::Left,
                        dpi_s,
                    );
                    hits.push((row, MigrationAction::ToggleProfile(bi, pi)));

                    let conflict_lbl = match wiz.conflict_for(bi, pi) {
                        ProfileConflictResolution::CreateNew => {
                            let dup = existing_profiles
                                .iter()
                                .any(|ep| ep.name.eq_ignore_ascii_case(&p.display_name));
                            if dup {
                                "New (Rename)"
                            } else {
                                "Create New"
                            }
                        }
                        ProfileConflictResolution::MergeIntoExisting(_) => "Merge Existing",
                        ProfileConflictResolution::Skip => "Skip",
                    };
                    add_btn(
                        d2d,
                        hits,
                        conflict_lbl,
                        false,
                        ix + iw - scale_px(166, dpi),
                        scale_px(166, dpi),
                        y + scale_px(7, dpi),
                        MigrationAction::CycleConflict(bi, pi),
                    );
                    y += scale_px(58, dpi);
                }
            }

            let btn_y = card_rc.bottom - pad - scale_px(36, dpi);
            add_btn(
                d2d,
                hits,
                "Back",
                false,
                ix,
                scale_px(100, dpi),
                btn_y,
                MigrationAction::GoToStep(OnboardingStep::SelectBrowser),
            );
            if !wiz.selected_profiles.is_empty() {
                add_btn(
                    d2d,
                    hits,
                    "Next: Data Categories",
                    true,
                    ix + iw - scale_px(210, dpi),
                    scale_px(210, dpi),
                    btn_y,
                    MigrationAction::GoToStep(OnboardingStep::SelectCategories),
                );
            }
        }
        OnboardingStep::SelectCategories => {
            for cat in MigrationCategory::ALL {
                let checked = wiz.categories.contains(&cat);
                let row = RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(38, dpi),
                };
                d2d.fill_rounded_rect(
                    row,
                    8.0 * dpi_s,
                    if !cat.is_supported() {
                        palette.tab_hover_bg
                    } else if checked {
                        palette.accent
                    } else {
                        palette.tab_hover_bg
                    },
                    if checked && cat.is_supported() {
                        0.14
                    } else {
                        0.7
                    },
                );
                let mark = if !cat.is_supported() {
                    "⊘"
                } else if checked {
                    "☑"
                } else {
                    "☐"
                };
                d2d.draw_text_scaled(
                    &format!("{mark}  {}", cat.label()),
                    RECT {
                        left: row.left + scale_px(12, dpi),
                        top: row.top,
                        right: row.right - scale_px(12, dpi),
                        bottom: row.bottom,
                    },
                    if cat.is_supported() {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                if cat.is_supported() {
                    hits.push((row, MigrationAction::ToggleCategory(cat)));
                }
                y += scale_px(44, dpi);
            }
            d2d.draw_text_scaled(
                "Google remains Veloce's default search engine. Authentication cookies, tokens, and passwords are never transferred.",
                RECT {
                    left: ix,
                    top: y + scale_px(6, dpi),
                    right: ix + iw,
                    bottom: y + scale_px(30, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
            let btn_y = card_rc.bottom - pad - scale_px(36, dpi);
            add_btn(
                d2d,
                hits,
                "Back",
                false,
                ix,
                scale_px(100, dpi),
                btn_y,
                MigrationAction::GoToStep(OnboardingStep::SelectProfiles),
            );
            add_btn(
                d2d,
                hits,
                "Next: Preview",
                true,
                ix + iw - scale_px(170, dpi),
                scale_px(170, dpi),
                btn_y,
                MigrationAction::GoToStep(OnboardingStep::Preview),
            );
        }
        OnboardingStep::Preview => {
            let sel_count = wiz.selected_profiles.len();
            let mut total_bm = 0usize;
            let mut total_hist = 0usize;
            let mut total_bytes = 0u64;
            for &(bi, pi) in &wiz.selected_profiles {
                if let Some(p) = wiz.discovered.get(bi).and_then(|b| b.profiles.get(pi)) {
                    total_bm += p.bookmark_count;
                    total_hist += p.history_count;
                    total_bytes += p.estimated_bytes;
                }
            }
            let lines = [
                format!(
                    "Profiles selected: {sel_count} (each kept isolated in its own Veloce profile)"
                ),
                format!("Estimated bookmarks: {total_bm} | History entries: {total_hist}"),
                format!("Estimated source data: {}", format_bytes_short(total_bytes)),
                format!("Categories: {} selected", wiz.categories.len()),
                "Source browsers are read-only; no original files will be modified.".to_string(),
            ];
            for line in lines {
                d2d.draw_text_scaled(
                    &line,
                    RECT {
                        left: ix,
                        top: y,
                        right: ix + iw,
                        bottom: y + scale_px(26, dpi),
                    },
                    palette.text_primary,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                y += scale_px(30, dpi);
            }
            let btn_y = card_rc.bottom - pad - scale_px(36, dpi);
            add_btn(
                d2d,
                hits,
                "Back",
                false,
                ix,
                scale_px(100, dpi),
                btn_y,
                MigrationAction::GoToStep(OnboardingStep::SelectCategories),
            );
            add_btn(
                d2d,
                hits,
                "Start Import",
                true,
                ix + iw - scale_px(170, dpi),
                scale_px(170, dpi),
                btn_y,
                MigrationAction::BeginMigration,
            );
        }
        OnboardingStep::Progress => {
            let prog = wiz.progress.lock().map(|g| g.clone()).unwrap_or_default();
            let pct = prog.percent.unwrap_or(0.0).clamp(0.0, 100.0);
            let eta_str = prog
                .eta_seconds
                .map(|s| format!(" • ~{s}s remaining"))
                .unwrap_or_default();
            d2d.draw_text_scaled(
                &format!(
                    "{} — {} ({})",
                    prog.current_browser, prog.current_profile, prog.current_category
                ),
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(26, dpi),
                },
                palette.text_primary,
                1.0,
                TextStyle::BodySemiBold,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(36, dpi);
            let bar_bg = RECT {
                left: ix,
                top: y,
                right: ix + iw,
                bottom: y + scale_px(12, dpi),
            };
            d2d.fill_rounded_rect(bar_bg, 6.0 * dpi_s, palette.tab_hover_bg, 1.0);
            let fill_w = ((iw as f32) * (pct / 100.0)).round() as i32;
            if fill_w > 0 {
                d2d.fill_rounded_rect(
                    RECT {
                        left: ix,
                        top: y,
                        right: ix + fill_w.min(iw),
                        bottom: y + scale_px(12, dpi),
                    },
                    6.0 * dpi_s,
                    palette.accent,
                    1.0,
                );
            }
            y += scale_px(24, dpi);
            d2d.draw_text_scaled(
                &format!(
                    "{:.0}% complete • {} records imported{eta_str}",
                    pct, prog.records_imported
                ),
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(24, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
            let btn_y = card_rc.bottom - pad - scale_px(36, dpi);
            add_btn(
                d2d,
                hits,
                "Cancel Import",
                false,
                ix,
                scale_px(140, dpi),
                btn_y,
                MigrationAction::CancelMigration,
            );
        }
        OnboardingStep::Report => {
            let rep = wiz
                .report
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .unwrap_or_default();
            let header = if rep.cancelled {
                "Migration cancelled — uncommitted changes were rolled back cleanly."
            } else {
                "Migration completed successfully."
            };
            d2d.draw_text_scaled(
                header,
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(26, dpi),
                },
                palette.text_primary,
                1.0,
                TextStyle::BodySemiBold,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(34, dpi);
            let stats = format!(
                "Profiles: {}  •  Bookmarks: {}  •  History: {}  •  Shortcuts: {}  •  Downloads: {}  •  Tabs: {}  •  Duplicates skipped: {}  •  Failed: {}",
                rep.profiles_imported,
                rep.bookmarks_imported,
                rep.history_imported,
                rep.shortcuts_imported,
                rep.downloads_imported,
                rep.open_tabs_imported,
                rep.duplicates_skipped,
                rep.failed_records
            );
            d2d.draw_text_scaled(
                &stats,
                RECT {
                    left: ix,
                    top: y,
                    right: ix + iw,
                    bottom: y + scale_px(40, dpi),
                },
                palette.text_muted,
                1.0,
                TextStyle::Body,
                TextAlign::Left,
                dpi_s,
            );
            y += scale_px(48, dpi);

            for prof in rep.imported_profiles.iter().take(4) {
                let row = RECT {
                    left: ix,
                    top: y,
                    right: ix + iw - scale_px(150, dpi),
                    bottom: y + scale_px(36, dpi),
                };
                d2d.draw_text_scaled(
                    &format!(
                        "{} (from {}) — {} bookmarks, {} history",
                        prof.display_name,
                        prof.source_browser.short_tag(),
                        prof.bookmarks,
                        prof.history
                    ),
                    row,
                    palette.text_primary,
                    1.0,
                    TextStyle::Body,
                    TextAlign::Left,
                    dpi_s,
                );
                add_btn(
                    d2d,
                    hits,
                    "Open Profile",
                    false,
                    ix + iw - scale_px(140, dpi),
                    scale_px(140, dpi),
                    y,
                    MigrationAction::OpenImportedProfile(prof.profile_id.clone()),
                );
                y += scale_px(44, dpi);
            }

            let btn_y = card_rc.bottom - pad - scale_px(36, dpi);
            add_btn(
                d2d,
                hits,
                "Sign In Again",
                false,
                ix,
                scale_px(140, dpi),
                btn_y,
                MigrationAction::SignInAgain,
            );
            add_btn(
                d2d,
                hits,
                "Done",
                true,
                ix + iw - scale_px(130, dpi),
                scale_px(130, dpi),
                btn_y,
                MigrationAction::Finish,
            );
        }
    }
}
