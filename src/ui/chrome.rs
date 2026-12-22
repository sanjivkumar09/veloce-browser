use windows::Win32::Foundation::{COLORREF, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    AlphaBlend, CreateCompatibleDC, CreatePen, CreateSolidBrush, DeleteDC, DeleteObject, DrawTextW,
    Ellipse, FillRect, GetStockObject, LineTo, MoveToEx, Polygon, RoundRect, SelectObject,
    SetBkMode, SetTextColor, AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION, DT_CENTER, DT_END_ELLIPSIS,
    DT_LEFT, DT_SINGLELINE, DT_VCENTER, HDC, HFONT, NULL_BRUSH, PS_SOLID, TRANSPARENT,
};

use crate::core::favicon_cache::FaviconCache;
use crate::core::history::BookmarkEntry;
use crate::core::settings::{BrowserSettings, SidebarMode, TabLayoutMode};
use crate::core::tab::{TabLifecycleState, TabManager};
use crate::core::theme::{lerp_colorref, rgb_to_colorref, ThemePalette};
use crate::core::workspace::{TabGroupId, WorkspaceId};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};
use crate::ui::motion::MotionState;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChromeHit {
    None,
    Tab(usize),
    TabClose(usize),
    NewTab,
    TabScrollPrev,
    TabScrollNext,
    WorkspacePill(WorkspaceId),
    GroupHeader(TabGroupId),
    SidebarToggleMode,
    SidebarResizeEdge,
    Back,
    Forward,
    ReloadOrStop,
    Home,
    SiteInfo,
    Shield,
    Bookmark,
    Downloads,
    DevTools,
    TaskManager,
    Profile,
    Fullscreen,
    Settings,
    Menu,
    CaptionMinimize,
    CaptionMaximize,
    CaptionClose,
    BookmarkBarItem(usize),
}

#[derive(Debug, Clone, Default)]
pub struct ChromeLayout {
    pub dpi: u32,
    pub width: i32,
    pub height: i32,
    pub top_chrome_height: i32,
    pub sidebar_width: i32,
    pub tab_strip_height: i32,
    pub bookmarks_bar_rect: RECT,
    pub tab_entries: Vec<(usize, RECT, RECT)>, // (tab_index_in_TabManager, tab_rect, close_rect)
    pub workspace_pills: Vec<(WorkspaceId, RECT)>,
    pub group_headers: Vec<(TabGroupId, RECT)>,
    pub new_tab_rect: RECT,
    pub scroll_prev_rect: RECT,
    pub scroll_next_rect: RECT,
    pub sidebar_mode_rect: RECT,
    pub sidebar_resize_rect: RECT,
    pub back_rect: RECT,
    pub forward_rect: RECT,
    pub reload_rect: RECT,
    pub home_rect: RECT,
    pub site_info_rect: RECT,
    pub shield_rect: RECT,
    pub omnibox_outer_rect: RECT,
    pub omnibox_edit_rect: RECT,
    pub bookmark_rect: RECT,
    pub downloads_rect: RECT,
    pub devtools_rect: RECT,
    pub task_manager_rect: RECT,
    pub profile_rect: RECT,
    pub fullscreen_rect: RECT,
    pub settings_rect: RECT,
    pub menu_rect: RECT,
    pub caption_min_rect: RECT,
    pub caption_max_rect: RECT,
    pub caption_close_rect: RECT,
    pub bookmark_item_rects: Vec<RECT>,
    pub overflow_active: bool,
}

pub fn scale_px(px: i32, dpi: u32) -> i32 {
    (px * dpi as i32 + 48) / 96
}

impl ChromeLayout {
    #[allow(clippy::too_many_arguments)]
    pub fn compute(
        width: i32,
        height: i32,
        dpi: u32,
        tab_mgr: &TabManager,
        settings: &BrowserSettings,
        bookmarks: &[BookmarkEntry],
        tab_scroll_offset: usize,
        fullscreen: bool,
        is_private: bool,
    ) -> Self {
        let mut layout = Self {
            dpi,
            width,
            height,
            top_chrome_height: 0,
            sidebar_width: 0,
            tab_strip_height: 0,
            bookmarks_bar_rect: RECT::default(),
            tab_entries: Vec::new(),
            workspace_pills: Vec::new(),
            group_headers: Vec::new(),
            new_tab_rect: RECT::default(),
            scroll_prev_rect: RECT::default(),
            scroll_next_rect: RECT::default(),
            sidebar_mode_rect: RECT::default(),
            sidebar_resize_rect: RECT::default(),
            back_rect: RECT::default(),
            forward_rect: RECT::default(),
            reload_rect: RECT::default(),
            home_rect: RECT::default(),
            site_info_rect: RECT::default(),
            shield_rect: RECT::default(),
            omnibox_outer_rect: RECT::default(),
            omnibox_edit_rect: RECT::default(),
            bookmark_rect: RECT::default(),
            downloads_rect: RECT::default(),
            devtools_rect: RECT::default(),
            task_manager_rect: RECT::default(),
            profile_rect: RECT::default(),
            fullscreen_rect: RECT::default(),
            settings_rect: RECT::default(),
            menu_rect: RECT::default(),
            caption_min_rect: RECT::default(),
            caption_max_rect: RECT::default(),
            caption_close_rect: RECT::default(),
            bookmark_item_rects: Vec::new(),
            overflow_active: false,
        };

        if fullscreen {
            return layout;
        }

        let pad = scale_px(6, dpi);
        let vertical = settings.tab_layout == TabLayoutMode::Vertical && settings.sidebar_visible;
        let tab_strip_h = if vertical {
            0
        } else {
            scale_px(settings.density.tab_strip_height_dp(), dpi)
        };
        let toolbar_h = scale_px(settings.density.toolbar_height_dp(), dpi);
        let show_bookmarks = settings.effective_bookmarks_bar_visible(
            tab_mgr
                .active_tab()
                .is_some_and(|t| t.url == crate::ui::window::VELOCE_NEWTAB_URL),
        );
        let bookmarks_h = if show_bookmarks { scale_px(28, dpi) } else { 0 };

        layout.tab_strip_height = tab_strip_h;
        layout.top_chrome_height = tab_strip_h + toolbar_h + bookmarks_h;

        let visible_indices = tab_mgr.workspace_tab_indices();

        if !vertical {
            // Horizontal tab strip with pinned tabs + overflow scrolling
            let new_tab_w = scale_px(28, dpi);
            let scroll_w = scale_px(22, dpi);
            let ws_w = scale_px(84, dpi);

            let mut x = pad;
            let show_ws =
                !is_private && (settings.show_workspace_switcher || tab_mgr.workspaces().len() > 1);
            if show_ws {
                for ws in tab_mgr.workspaces().iter().take(4) {
                    layout.workspace_pills.push((
                        ws.id,
                        RECT {
                            left: x,
                            top: scale_px(4, dpi),
                            right: x + ws_w,
                            bottom: tab_strip_h - scale_px(4, dpi),
                        },
                    ));
                    x += ws_w + scale_px(4, dpi);
                }
            }

            let cap_w = scale_px(42, dpi);
            let cap_total = cap_w * 3;
            layout.caption_min_rect = RECT {
                left: width - cap_total,
                top: 0,
                right: width - cap_w * 2,
                bottom: tab_strip_h,
            };
            layout.caption_max_rect = RECT {
                left: width - cap_w * 2,
                top: 0,
                right: width - cap_w,
                bottom: tab_strip_h,
            };
            layout.caption_close_rect = RECT {
                left: width - cap_w,
                top: 0,
                right: width,
                bottom: tab_strip_h,
            };

            let tabs_start = x + scale_px(4, dpi);
            let tabs_end = (width - cap_total - pad - new_tab_w - scroll_w * 2 - scale_px(8, dpi))
                .max(tabs_start + 40);
            let avail_w = tabs_end - tabs_start;

            let pinned_w = scale_px(36, dpi);
            let min_tab_w = scale_px(88, dpi);
            let max_tab_w = scale_px(196, dpi);
            let close_sz = scale_px(16, dpi);
            let tab_top = scale_px(4, dpi);

            let mut cur_x = tabs_start;
            let mut overflow = false;
            let mut seen_groups: Vec<TabGroupId> = Vec::new();
            for &tab_idx in visible_indices.iter().skip(tab_scroll_offset) {
                let Some(tab) = tab_mgr.tabs().get(tab_idx) else {
                    continue;
                };
                if let Some(gid) = tab.group_id {
                    if let Some(g) = tab_mgr.group(gid) {
                        if !seen_groups.contains(&gid) {
                            seen_groups.push(gid);
                            let gw = scale_px(82, dpi);
                            if cur_x + gw <= tabs_end {
                                layout.group_headers.push((
                                    gid,
                                    RECT {
                                        left: cur_x,
                                        top: tab_top + scale_px(2, dpi),
                                        right: cur_x + gw - scale_px(4, dpi),
                                        bottom: tab_strip_h - scale_px(2, dpi),
                                    },
                                ));
                                cur_x += gw;
                            }
                        }
                        if g.collapsed && tab_mgr.active_index() != Some(tab_idx) {
                            continue;
                        }
                    }
                }
                let tw = if tab.pinned {
                    pinned_w
                } else {
                    let count = visible_indices.len().max(1) as i32;
                    (avail_w / count).clamp(min_tab_w, max_tab_w)
                };
                if cur_x + tw > tabs_end {
                    overflow = true;
                    break;
                }
                let tr = RECT {
                    left: cur_x,
                    top: tab_top,
                    right: cur_x + tw - scale_px(2, dpi),
                    bottom: tab_strip_h,
                };
                let cr = if tab.pinned {
                    RECT::default()
                } else {
                    let cx = tr.right - close_sz - scale_px(6, dpi);
                    let cy = tab_top + ((tab_strip_h - tab_top) - close_sz) / 2;
                    RECT {
                        left: cx,
                        top: cy,
                        right: cx + close_sz,
                        bottom: cy + close_sz,
                    }
                };
                layout.tab_entries.push((tab_idx, tr, cr));
                cur_x += tw;
            }
            layout.overflow_active = overflow || tab_scroll_offset > 0;

            layout.new_tab_rect = RECT {
                left: (cur_x + scale_px(2, dpi)).min(tabs_end),
                top: tab_top + scale_px(2, dpi),
                right: (cur_x + scale_px(2, dpi) + new_tab_w).min(tabs_end + new_tab_w),
                bottom: tab_strip_h - scale_px(2, dpi),
            };
            if layout.overflow_active {
                let cap_total = scale_px(42, dpi) * 3;
                layout.scroll_prev_rect = RECT {
                    left: width - cap_total - pad - scroll_w * 2 - scale_px(2, dpi),
                    top: tab_top + scale_px(2, dpi),
                    right: width - cap_total - pad - scroll_w - scale_px(2, dpi),
                    bottom: tab_strip_h - scale_px(2, dpi),
                };
                layout.scroll_next_rect = RECT {
                    left: width - cap_total - pad - scroll_w,
                    top: tab_top + scale_px(2, dpi),
                    right: width - cap_total - pad,
                    bottom: tab_strip_h - scale_px(2, dpi),
                };
            }
        } else {
            // Vertical sidebar layout
            let sw = match settings.sidebar_mode {
                SidebarMode::CompactIcons => scale_px(54, dpi),
                SidebarMode::Expanded => scale_px(settings.sidebar_width, dpi),
            }
            .min(width / 2);
            layout.sidebar_width = sw;
            layout.sidebar_resize_rect = RECT {
                left: sw - scale_px(3, dpi),
                top: layout.top_chrome_height,
                right: sw + scale_px(3, dpi),
                bottom: height,
            };

            let mut sy = layout.top_chrome_height + scale_px(8, dpi);
            let mode_h = scale_px(24, dpi);
            layout.sidebar_mode_rect = RECT {
                left: pad,
                top: sy,
                right: sw - pad,
                bottom: sy + mode_h,
            };
            sy += mode_h + scale_px(8, dpi);

            let show_ws =
                !is_private && (settings.show_workspace_switcher || tab_mgr.workspaces().len() > 1);
            if settings.sidebar_mode == SidebarMode::Expanded && show_ws {
                let pill_h = scale_px(24, dpi);
                let count = tab_mgr.workspaces().len().clamp(1, 3) as i32;
                let pw = ((sw - pad * 2) - (count - 1) * scale_px(4, dpi)) / count;
                for (i, ws) in tab_mgr.workspaces().iter().take(3).enumerate() {
                    let px = pad + i as i32 * (pw + scale_px(4, dpi));
                    layout.workspace_pills.push((
                        ws.id,
                        RECT {
                            left: px,
                            top: sy,
                            right: px + pw,
                            bottom: sy + pill_h,
                        },
                    ));
                }
                sy += pill_h + scale_px(10, dpi);
            }

            let row_h = scale_px(28, dpi);
            let close_sz = scale_px(16, dpi);
            let mut seen_groups: Vec<TabGroupId> = Vec::new();
            let mut overflow = false;
            for &tab_idx in visible_indices.iter().skip(tab_scroll_offset) {
                if sy + row_h > height - scale_px(40, dpi) {
                    overflow = true;
                    break;
                }
                let Some(tab) = tab_mgr.tabs().get(tab_idx) else {
                    continue;
                };
                if let Some(gid) = tab.group_id {
                    if let Some(g) = tab_mgr.group(gid) {
                        if !seen_groups.contains(&gid) {
                            seen_groups.push(gid);
                            if sy + scale_px(24, dpi) <= height - scale_px(40, dpi) {
                                layout.group_headers.push((
                                    gid,
                                    RECT {
                                        left: pad,
                                        top: sy,
                                        right: sw - pad,
                                        bottom: sy + scale_px(22, dpi),
                                    },
                                ));
                                sy += scale_px(24, dpi);
                            }
                        }
                        if g.collapsed && tab_mgr.active_index() != Some(tab_idx) {
                            continue;
                        }
                    }
                }
                let tr = RECT {
                    left: pad,
                    top: sy,
                    right: sw - pad,
                    bottom: sy + row_h,
                };
                let cr = if settings.sidebar_mode == SidebarMode::CompactIcons || tab.pinned {
                    RECT::default()
                } else {
                    let cx = tr.right - close_sz - scale_px(4, dpi);
                    let cy = sy + (row_h - close_sz) / 2;
                    RECT {
                        left: cx,
                        top: cy,
                        right: cx + close_sz,
                        bottom: cy + close_sz,
                    }
                };
                layout.tab_entries.push((tab_idx, tr, cr));
                sy += row_h + scale_px(3, dpi);
            }
            layout.overflow_active = overflow || tab_scroll_offset > 0;

            layout.new_tab_rect = RECT {
                left: pad,
                top: (sy + scale_px(4, dpi)).min(height - scale_px(34, dpi)),
                right: sw - pad,
                bottom: (sy + scale_px(32, dpi)).min(height - scale_px(6, dpi)),
            };
        }

        // Toolbar row
        let btn_w = scale_px(28, dpi);
        let btn_h = scale_px(28, dpi);
        let btn_top = tab_strip_h + (toolbar_h - btn_h) / 2;
        let gap = scale_px(4, dpi);

        layout.back_rect = RECT {
            left: pad,
            top: btn_top,
            right: pad + btn_w,
            bottom: btn_top + btn_h,
        };
        layout.forward_rect = RECT {
            left: layout.back_rect.right + gap,
            top: btn_top,
            right: layout.back_rect.right + gap + btn_w,
            bottom: btn_top + btn_h,
        };
        layout.reload_rect = RECT {
            left: layout.forward_rect.right + gap,
            top: btn_top,
            right: layout.forward_rect.right + gap + btn_w,
            bottom: btn_top + btn_h,
        };
        layout.home_rect = if settings.show_home_btn {
            RECT {
                left: layout.reload_rect.right + gap,
                top: btn_top,
                right: layout.reload_rect.right + gap + btn_w,
                bottom: btn_top + btn_h,
            }
        } else {
            RECT::default()
        };

        // Right-side customizable buttons
        let mut rx = width - pad;
        if vertical {
            let cap_w = scale_px(42, dpi);
            let cap_total = cap_w * 3;
            layout.caption_min_rect = RECT {
                left: width - cap_total,
                top: 0,
                right: width - cap_w * 2,
                bottom: toolbar_h,
            };
            layout.caption_max_rect = RECT {
                left: width - cap_w * 2,
                top: 0,
                right: width - cap_w,
                bottom: toolbar_h,
            };
            layout.caption_close_rect = RECT {
                left: width - cap_w,
                top: 0,
                right: width,
                bottom: toolbar_h,
            };
            rx = width - cap_total - pad;
        }
        let mut alloc_right_w = |enabled: bool, w: i32| -> RECT {
            if !enabled {
                return RECT::default();
            }
            let r = RECT {
                left: rx - w,
                top: btn_top,
                right: rx,
                bottom: btn_top + btn_h,
            };
            rx -= w + gap;
            r
        };

        layout.menu_rect = alloc_right_w(true, btn_w);
        layout.settings_rect = RECT::default();
        layout.fullscreen_rect = RECT::default();
        layout.profile_rect = if is_private {
            alloc_right_w(true, scale_px(76, dpi))
        } else {
            alloc_right_w(settings.show_profile_btn, btn_w)
        };
        layout.task_manager_rect = alloc_right_w(settings.show_task_manager_btn, btn_w);
        layout.devtools_rect = alloc_right_w(settings.show_devtools_btn, btn_w);
        layout.downloads_rect = alloc_right_w(settings.show_downloads_btn, btn_w);
        layout.bookmark_rect = alloc_right_w(settings.show_bookmark_btn, btn_w);

        let omni_anchor = if settings.show_home_btn {
            layout.home_rect.right
        } else {
            layout.reload_rect.right
        };
        let omni_left = omni_anchor + scale_px(10, dpi);
        let omni_right = (rx - scale_px(8, dpi)).max(omni_left + scale_px(80, dpi));
        layout.omnibox_outer_rect = RECT {
            left: omni_left,
            top: btn_top,
            right: omni_right,
            bottom: btn_top + btn_h,
        };

        let site_w = scale_px(24, dpi);
        layout.site_info_rect = RECT {
            left: layout.omnibox_outer_rect.left + scale_px(4, dpi),
            top: btn_top + scale_px(2, dpi),
            right: layout.omnibox_outer_rect.left + scale_px(4, dpi) + site_w,
            bottom: btn_top + btn_h - scale_px(2, dpi),
        };
        layout.shield_rect = RECT {
            left: layout.site_info_rect.right + scale_px(2, dpi),
            top: btn_top + scale_px(2, dpi),
            right: layout.site_info_rect.right + scale_px(2, dpi) + site_w,
            bottom: btn_top + btn_h - scale_px(2, dpi),
        };

        let inset_y = scale_px(5, dpi);
        layout.omnibox_edit_rect = RECT {
            left: layout.shield_rect.right + scale_px(4, dpi),
            top: layout.omnibox_outer_rect.top + inset_y,
            right: (layout.omnibox_outer_rect.right - scale_px(10, dpi))
                .max(layout.shield_rect.right + 20),
            bottom: layout.omnibox_outer_rect.bottom - inset_y,
        };

        // Optional Bookmarks Bar
        if show_bookmarks {
            let b_top = tab_strip_h + toolbar_h;
            layout.bookmarks_bar_rect = RECT {
                left: 0,
                top: b_top,
                right: width,
                bottom: b_top + bookmarks_h,
            };
            let mut bx = pad;
            for bm in bookmarks.iter().take(12) {
                let lbl = if bm.title.is_empty() {
                    bm.url.as_str()
                } else {
                    bm.title.as_str()
                };
                let est_dp = (lbl.chars().count().min(22) as i32 * 7 + 38).clamp(72, 180);
                let bw = scale_px(est_dp, dpi);
                if bx + bw > width - pad {
                    break;
                }
                layout.bookmark_item_rects.push(RECT {
                    left: bx,
                    top: b_top + scale_px(3, dpi),
                    right: bx + bw,
                    bottom: b_top + bookmarks_h - scale_px(3, dpi),
                });
                bx += bw + scale_px(6, dpi);
            }
        }

        layout
    }

    pub fn hit_test(&self, x: i32, y: i32) -> ChromeHit {
        if self.top_chrome_height == 0 && self.sidebar_width == 0 {
            return ChromeHit::None;
        }
        if self.sidebar_width > 0 && pt_in_rect(self.sidebar_resize_rect, x, y) {
            return ChromeHit::SidebarResizeEdge;
        }
        if self.sidebar_width > 0 && pt_in_rect(self.sidebar_mode_rect, x, y) {
            return ChromeHit::SidebarToggleMode;
        }
        for (ws_id, r) in &self.workspace_pills {
            if pt_in_rect(*r, x, y) {
                return ChromeHit::WorkspacePill(*ws_id);
            }
        }
        for (gid, r) in &self.group_headers {
            if pt_in_rect(*r, x, y) {
                return ChromeHit::GroupHeader(*gid);
            }
        }
        for (tab_idx, tr, cr) in &self.tab_entries {
            if cr.right > cr.left && pt_in_rect(*cr, x, y) {
                return ChromeHit::TabClose(*tab_idx);
            }
            let hit_top = if self.tab_strip_height > 0 { 0 } else { tr.top };
            if x >= tr.left && x < tr.right && y >= hit_top && y < tr.bottom {
                return ChromeHit::Tab(*tab_idx);
            }
        }
        if self.overflow_active {
            if pt_in_rect(self.scroll_prev_rect, x, y) {
                return ChromeHit::TabScrollPrev;
            }
            if pt_in_rect(self.scroll_next_rect, x, y) {
                return ChromeHit::TabScrollNext;
            }
        }
        if pt_in_rect(self.new_tab_rect, x, y) {
            return ChromeHit::NewTab;
        }
        if pt_in_rect(self.back_rect, x, y) {
            return ChromeHit::Back;
        }
        if pt_in_rect(self.forward_rect, x, y) {
            return ChromeHit::Forward;
        }
        if pt_in_rect(self.reload_rect, x, y) {
            return ChromeHit::ReloadOrStop;
        }
        if pt_in_rect(self.home_rect, x, y) {
            return ChromeHit::Home;
        }
        if pt_in_rect(self.site_info_rect, x, y) {
            return ChromeHit::SiteInfo;
        }
        if pt_in_rect(self.shield_rect, x, y) {
            return ChromeHit::Shield;
        }
        if pt_in_rect(self.bookmark_rect, x, y) {
            return ChromeHit::Bookmark;
        }
        if pt_in_rect(self.downloads_rect, x, y) {
            return ChromeHit::Downloads;
        }
        if pt_in_rect(self.devtools_rect, x, y) {
            return ChromeHit::DevTools;
        }
        if pt_in_rect(self.task_manager_rect, x, y) {
            return ChromeHit::TaskManager;
        }
        if pt_in_rect(self.profile_rect, x, y) {
            return ChromeHit::Profile;
        }
        if pt_in_rect(self.fullscreen_rect, x, y) {
            return ChromeHit::Fullscreen;
        }
        if pt_in_rect(self.settings_rect, x, y) {
            return ChromeHit::Settings;
        }
        if pt_in_rect(self.menu_rect, x, y) {
            return ChromeHit::Menu;
        }
        if pt_in_rect(self.caption_min_rect, x, y) {
            return ChromeHit::CaptionMinimize;
        }
        if pt_in_rect(self.caption_max_rect, x, y) {
            return ChromeHit::CaptionMaximize;
        }
        if pt_in_rect(self.caption_close_rect, x, y) {
            return ChromeHit::CaptionClose;
        }
        for (i, r) in self.bookmark_item_rects.iter().enumerate() {
            if pt_in_rect(*r, x, y) {
                return ChromeHit::BookmarkBarItem(i);
            }
        }
        ChromeHit::None
    }

    #[allow(dead_code)]
    pub fn rect_for_hit(&self, hit: ChromeHit) -> Option<RECT> {
        let r = match hit {
            ChromeHit::Back => self.back_rect,
            ChromeHit::Forward => self.forward_rect,
            ChromeHit::ReloadOrStop => self.reload_rect,
            ChromeHit::Home => self.home_rect,
            ChromeHit::Bookmark => self.bookmark_rect,
            ChromeHit::Downloads => self.downloads_rect,
            ChromeHit::DevTools => self.devtools_rect,
            ChromeHit::TaskManager => self.task_manager_rect,
            ChromeHit::Profile => self.profile_rect,
            ChromeHit::Fullscreen => self.fullscreen_rect,
            ChromeHit::Settings => self.settings_rect,
            ChromeHit::Menu => self.menu_rect,
            ChromeHit::NewTab => self.new_tab_rect,
            ChromeHit::SiteInfo => self.site_info_rect,
            ChromeHit::Shield => self.shield_rect,
            ChromeHit::SidebarToggleMode => self.sidebar_mode_rect,
            ChromeHit::CaptionMinimize => self.caption_min_rect,
            ChromeHit::CaptionMaximize => self.caption_max_rect,
            ChromeHit::CaptionClose => self.caption_close_rect,
            ChromeHit::TabClose(i) => self
                .tab_entries
                .iter()
                .find(|(idx, _, _)| *idx == i)
                .map(|(_, _, cr)| *cr)
                .unwrap_or_default(),
            _ => return None,
        };
        if r.right > r.left {
            Some(r)
        } else {
            None
        }
    }

    pub fn is_caption_drag(&self, x: i32, y: i32) -> bool {
        if self.top_chrome_height == 0 {
            return false;
        }
        let in_top_bar = if self.tab_strip_height > 0 {
            y >= 0 && y < self.tab_strip_height
        } else {
            y >= 0 && y < self.top_chrome_height
        };
        in_top_bar && self.hit_test(x, y) == ChromeHit::None
    }
}

pub fn pt_in_rect(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub unsafe fn paint_chrome(
    hdc: HDC,
    layout: &ChromeLayout,
    tab_mgr: &TabManager,
    settings: &BrowserSettings,
    bookmarks: &[BookmarkEntry],
    favicons: &FaviconCache,
    hover: ChromeHit,
    focused_hit: Option<ChromeHit>,
    palette: &ThemePalette,
    font: HFONT,
) {
    if layout.top_chrome_height == 0 && layout.sidebar_width == 0 {
        return;
    }

    let prev_font = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);
    let corner = scale_px(settings.density.corner_radius_dp(), layout.dpi);

    // 1. Tab strip / Sidebar background
    if layout.tab_strip_height > 0 {
        fill_solid(
            hdc,
            RECT {
                left: 0,
                top: 0,
                right: layout.width,
                bottom: layout.tab_strip_height,
            },
            palette.tab_strip_bg,
        );
    }
    if layout.sidebar_width > 0 {
        fill_solid(
            hdc,
            RECT {
                left: 0,
                top: layout.top_chrome_height,
                right: layout.sidebar_width,
                bottom: layout.height,
            },
            palette.tab_strip_bg,
        );
        let s_pen = CreatePen(PS_SOLID, 1, COLORREF(palette.separator));
        let old = SelectObject(hdc, s_pen);
        let _ = MoveToEx(
            hdc,
            layout.sidebar_width - 1,
            layout.top_chrome_height,
            None,
        );
        let _ = LineTo(hdc, layout.sidebar_width - 1, layout.height);
        SelectObject(hdc, old);
        let _ = DeleteObject(s_pen);

        let mode_lbl = match settings.sidebar_mode {
            SidebarMode::Expanded => "⇄ Collapse",
            SidebarMode::CompactIcons => "⇄",
        };
        draw_round_box(
            hdc,
            layout.sidebar_mode_rect,
            corner,
            palette.omnibox_bg,
            palette.omnibox_border,
        );
        draw_text_aligned(
            hdc,
            mode_lbl,
            layout.sidebar_mode_rect,
            palette.text_muted,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    // 2. Toolbar background
    let toolbar_top = layout.tab_strip_height;
    let toolbar_bottom = layout.top_chrome_height
        - if settings.show_bookmarks_bar {
            scale_px(28, layout.dpi)
        } else {
            0
        };
    fill_solid(
        hdc,
        RECT {
            left: 0,
            top: toolbar_top,
            right: layout.width,
            bottom: toolbar_bottom,
        },
        palette.toolbar_bg,
    );

    // 3. Workspace pills
    for (ws_id, r) in &layout.workspace_pills {
        if let Some(ws) = tab_mgr.workspaces().iter().find(|w| w.id == *ws_id) {
            let active = tab_mgr.active_workspace_id() == *ws_id;
            let bg = if active {
                rgb_to_colorref(ws.color_rgb)
            } else if hover == ChromeHit::WorkspacePill(*ws_id) {
                palette.tab_hover_bg
            } else {
                palette.omnibox_bg
            };
            let fg = if active {
                0x00FFFFFF
            } else {
                palette.text_muted
            };
            draw_round_box(hdc, *r, corner, bg, palette.omnibox_border);
            let lbl = format!("{} {}", ws.icon, ws.name);
            draw_text_aligned(
                hdc,
                &lbl,
                *r,
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }

    // 4. Group headers (vertical sidebar)
    for (gid, r) in &layout.group_headers {
        if let Some(g) = tab_mgr.group(*gid) {
            let bg = rgb_to_colorref(g.color_rgb);
            draw_round_box(hdc, *r, scale_px(4, layout.dpi), bg, bg);
            let mark = if g.collapsed { "▸" } else { "▾" };
            let lbl = format!("{mark} {}", g.label);
            draw_text_aligned(
                hdc,
                &lbl,
                *r,
                0x00FFFFFF,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }

    // 5. Tabs
    let active_idx = tab_mgr.active_index();
    let compact_icons =
        layout.sidebar_width > 0 && settings.sidebar_mode == SidebarMode::CompactIcons;

    for &(tab_idx, tr, cr) in layout.tab_entries.iter() {
        let Some(tab) = tab_mgr.tabs().get(tab_idx) else {
            continue;
        };
        let is_active = active_idx == Some(tab_idx);
        let is_hover = hover == ChromeHit::Tab(tab_idx) || hover == ChromeHit::TabClose(tab_idx);
        let bg = if is_active {
            palette.tab_active_bg
        } else if is_hover {
            palette.tab_hover_bg
        } else {
            palette.tab_strip_bg
        };

        if is_active || is_hover {
            draw_round_box(hdc, tr, corner, bg, bg);
        }
        if is_active {
            let bar = if let Some(gid) = tab.group_id {
                tab_mgr
                    .group(gid)
                    .map(|g| rgb_to_colorref(g.color_rgb))
                    .unwrap_or(palette.accent)
            } else {
                palette.accent
            };
            fill_solid(
                hdc,
                RECT {
                    left: tr.left + scale_px(6, layout.dpi),
                    top: tr.top,
                    right: tr.right - scale_px(6, layout.dpi),
                    bottom: tr.top + scale_px(2, layout.dpi),
                },
                bar,
            );
        }

        let mut text_left = tr.left + scale_px(8, layout.dpi);
        if let Some(icon) = favicons.get_for_tab(tab.id) {
            let icon_sz = scale_px(14, layout.dpi);
            let icon_y = tr.top + ((tr.bottom - tr.top) - icon_sz) / 2;
            let icon_dc = CreateCompatibleDC(hdc);
            let old_icon = SelectObject(icon_dc, icon.hbitmap);
            let bf = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: 255,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = AlphaBlend(
                hdc,
                text_left,
                icon_y,
                icon_sz,
                icon_sz,
                icon_dc,
                0,
                0,
                icon.width,
                icon.height,
                bf,
            );
            SelectObject(icon_dc, old_icon);
            let _ = DeleteDC(icon_dc);
            text_left += icon_sz + scale_px(6, layout.dpi);
        }

        if !tab.pinned && !compact_icons {
            let title_rect = RECT {
                left: text_left,
                top: tr.top,
                right: if cr.right > cr.left {
                    cr.left - scale_px(4, layout.dpi)
                } else {
                    tr.right - scale_px(4, layout.dpi)
                },
                bottom: tr.bottom,
            };
            let label = if tab.is_crashed {
                format!("[Crashed] {}", tab.title)
            } else if tab.state == TabLifecycleState::Discarded {
                format!("[Discarded] {}", tab.title)
            } else if tab.state == TabLifecycleState::Suspended {
                format!("[Sleep] {}", tab.title)
            } else if tab.is_loading {
                format!("• {}", tab.title)
            } else {
                tab.title.clone()
            };
            let text_color = if tab.is_crashed {
                palette.danger
            } else if is_active {
                palette.text_primary
            } else {
                palette.text_muted
            };
            draw_text_aligned(
                hdc,
                &label,
                title_rect,
                text_color,
                DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        } else if tab.pinned && favicons.get_for_tab(tab.id).is_none() {
            let initial = tab.title.chars().next().unwrap_or('•').to_string();
            draw_text_aligned(
                hdc,
                &initial,
                tr,
                palette.text_primary,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }

        if cr.right > cr.left {
            if hover == ChromeHit::TabClose(tab_idx) {
                draw_round_box(
                    hdc,
                    cr,
                    scale_px(4, layout.dpi),
                    palette.omnibox_border,
                    palette.omnibox_border,
                );
            }
            draw_text_aligned(
                hdc,
                "×",
                cr,
                if hover == ChromeHit::TabClose(tab_idx) {
                    palette.text_primary
                } else {
                    palette.text_muted
                },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE,
            );
        }
    }

    // New tab + overflow buttons
    if hover == ChromeHit::NewTab {
        draw_round_box(
            hdc,
            layout.new_tab_rect,
            corner,
            palette.tab_hover_bg,
            palette.tab_hover_bg,
        );
    }
    let new_lbl = if layout.sidebar_width > 0 && !compact_icons {
        "+ New Tab"
    } else {
        "+"
    };
    draw_text_aligned(
        hdc,
        new_lbl,
        layout.new_tab_rect,
        palette.text_primary,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );

    if layout.overflow_active {
        draw_toolbar_btn(
            hdc,
            layout.scroll_prev_rect,
            "‹",
            true,
            hover == ChromeHit::TabScrollPrev,
            false,
            palette,
            layout.dpi,
        );
        draw_toolbar_btn(
            hdc,
            layout.scroll_next_rect,
            "›",
            true,
            hover == ChromeHit::TabScrollNext,
            false,
            palette,
            layout.dpi,
        );
    }

    // 6. Toolbar buttons with crisp GDI line icons
    let active_tab = tab_mgr.active_tab();
    let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
    let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
    let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

    draw_icon_btn(
        hdc,
        layout.back_rect,
        ChromeHit::Back,
        can_back,
        hover == ChromeHit::Back,
        palette,
        layout.dpi,
    );
    draw_icon_btn(
        hdc,
        layout.forward_rect,
        ChromeHit::Forward,
        can_fwd,
        hover == ChromeHit::Forward,
        palette,
        layout.dpi,
    );
    draw_icon_btn(
        hdc,
        layout.reload_rect,
        ChromeHit::ReloadOrStop,
        active_tab.is_some(),
        hover == ChromeHit::ReloadOrStop,
        palette,
        layout.dpi,
    );
    let reload_fg = if active_tab.is_some() {
        palette.text_primary
    } else {
        palette.text_muted
    };
    if is_loading {
        draw_line_x(hdc, layout.reload_rect, reload_fg, layout.dpi);
    } else {
        draw_line_reload(hdc, layout.reload_rect, reload_fg, layout.dpi);
    }
    draw_icon_btn(
        hdc,
        layout.home_rect,
        ChromeHit::Home,
        true,
        hover == ChromeHit::Home,
        palette,
        layout.dpi,
    );

    // Omnibox + Site Info button
    draw_round_box(
        hdc,
        layout.omnibox_outer_rect,
        scale_px(8, layout.dpi),
        palette.omnibox_bg,
        palette.omnibox_border,
    );
    let is_https = active_tab
        .map(|t| t.url.starts_with("https://"))
        .unwrap_or(false);
    draw_site_info_icon(hdc, layout.site_info_rect, is_https, palette, layout.dpi);
    let shield_active = settings.shield.mode != crate::core::shield::ShieldMode::Off
        && active_tab
            .and_then(|t| crate::core::shield::extract_host_str(&t.url))
            .map(|h| !settings.shield.is_site_disabled(&h))
            .unwrap_or(true);
    draw_shield_icon(
        hdc,
        layout.shield_rect,
        shield_active,
        hover == ChromeHit::Shield,
        palette,
        layout.dpi,
    );

    if settings.show_bookmark_btn {
        draw_icon_btn(
            hdc,
            layout.bookmark_rect,
            ChromeHit::Bookmark,
            active_tab.is_some(),
            hover == ChromeHit::Bookmark,
            palette,
            layout.dpi,
        );
    }
    if settings.show_downloads_btn {
        draw_icon_btn(
            hdc,
            layout.downloads_rect,
            ChromeHit::Downloads,
            true,
            hover == ChromeHit::Downloads,
            palette,
            layout.dpi,
        );
    }
    if settings.show_devtools_btn {
        draw_toolbar_btn(
            hdc,
            layout.devtools_rect,
            "</>",
            active_tab.is_some(),
            hover == ChromeHit::DevTools,
            false,
            palette,
            layout.dpi,
        );
    }
    if settings.show_task_manager_btn {
        draw_icon_btn(
            hdc,
            layout.task_manager_rect,
            ChromeHit::TaskManager,
            true,
            hover == ChromeHit::TaskManager,
            palette,
            layout.dpi,
        );
    }
    if settings.show_profile_btn {
        draw_icon_btn(
            hdc,
            layout.profile_rect,
            ChromeHit::Profile,
            true,
            hover == ChromeHit::Profile,
            palette,
            layout.dpi,
        );
    }
    draw_icon_btn(
        hdc,
        layout.fullscreen_rect,
        ChromeHit::Fullscreen,
        true,
        hover == ChromeHit::Fullscreen,
        palette,
        layout.dpi,
    );
    draw_icon_btn(
        hdc,
        layout.settings_rect,
        ChromeHit::Settings,
        true,
        hover == ChromeHit::Settings,
        palette,
        layout.dpi,
    );

    // 7. Optional Bookmarks Bar
    if settings.show_bookmarks_bar {
        fill_solid(hdc, layout.bookmarks_bar_rect, palette.toolbar_bg);
        for (i, r) in layout.bookmark_item_rects.iter().enumerate() {
            if let Some(bm) = bookmarks.get(i) {
                if hover == ChromeHit::BookmarkBarItem(i) {
                    draw_round_box(
                        hdc,
                        *r,
                        scale_px(4, layout.dpi),
                        palette.tab_hover_bg,
                        palette.tab_hover_bg,
                    );
                }
                let lbl = if bm.title.is_empty() {
                    &bm.url
                } else {
                    &bm.title
                };
                draw_text_aligned(
                    hdc,
                    lbl,
                    *r,
                    palette.text_muted,
                    DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
                );
            }
        }
    }

    // Bottom separator & loading bar
    let sep_pen = CreatePen(PS_SOLID, 1, COLORREF(palette.separator));
    let old_pen = SelectObject(hdc, sep_pen);
    let _ = MoveToEx(hdc, 0, layout.top_chrome_height - 1, None);
    let _ = LineTo(hdc, layout.width, layout.top_chrome_height - 1);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(sep_pen);

    if is_loading {
        fill_solid(
            hdc,
            RECT {
                left: 0,
                top: layout.top_chrome_height - scale_px(2, layout.dpi),
                right: layout.width / 2,
                bottom: layout.top_chrome_height,
            },
            palette.accent,
        );
    }

    if let Some(fhit) = focused_hit {
        if let Some(fr) = layout.rect_for_hit(fhit) {
            let fpen = CreatePen(
                PS_SOLID,
                scale_px(2, layout.dpi).max(2),
                COLORREF(palette.accent),
            );
            let old_p = SelectObject(hdc, fpen);
            let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let _ = RoundRect(
                hdc,
                fr.left,
                fr.top,
                fr.right,
                fr.bottom,
                scale_px(6, layout.dpi),
                scale_px(6, layout.dpi),
            );
            SelectObject(hdc, old_b);
            SelectObject(hdc, old_p);
            let _ = DeleteObject(fpen);
        }
    }

    SelectObject(hdc, prev_font);
}

#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
unsafe fn draw_icon_btn(
    hdc: HDC,
    rect: RECT,
    kind: ChromeHit,
    enabled: bool,
    hovered: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    if rect.right <= rect.left {
        return;
    }
    if hovered && enabled {
        draw_round_box(
            hdc,
            rect,
            scale_px(6, dpi),
            palette.tab_hover_bg,
            palette.omnibox_border,
        );
    }
    let fg = if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let r = scale_px(5, dpi);
    let pen = CreatePen(PS_SOLID, scale_px(1, dpi).max(1), COLORREF(fg));
    let old = SelectObject(hdc, pen);

    match kind {
        ChromeHit::Back => {
            let _ = MoveToEx(hdc, cx + r, cy, None);
            let _ = LineTo(hdc, cx - r, cy);
            let _ = MoveToEx(hdc, cx - r + scale_px(4, dpi), cy - scale_px(4, dpi), None);
            let _ = LineTo(hdc, cx - r, cy);
            let _ = LineTo(hdc, cx - r + scale_px(4, dpi), cy + scale_px(4, dpi));
        }
        ChromeHit::Forward => {
            let _ = MoveToEx(hdc, cx - r, cy, None);
            let _ = LineTo(hdc, cx + r, cy);
            let _ = MoveToEx(hdc, cx + r - scale_px(4, dpi), cy - scale_px(4, dpi), None);
            let _ = LineTo(hdc, cx + r, cy);
            let _ = LineTo(hdc, cx + r - scale_px(4, dpi), cy + scale_px(4, dpi));
        }
        ChromeHit::Bookmark => {
            let _ = MoveToEx(hdc, cx, cy - r, None);
            let _ = LineTo(hdc, cx + scale_px(3, dpi), cy + r);
            let _ = LineTo(hdc, cx - r, cy - scale_px(1, dpi));
            let _ = LineTo(hdc, cx + r, cy - scale_px(1, dpi));
            let _ = LineTo(hdc, cx - scale_px(3, dpi), cy + r);
            let _ = LineTo(hdc, cx, cy - r);
        }
        ChromeHit::Downloads => {
            let _ = MoveToEx(hdc, cx, cy - r, None);
            let _ = LineTo(hdc, cx, cy + scale_px(2, dpi));
            let _ = MoveToEx(hdc, cx - scale_px(3, dpi), cy - scale_px(1, dpi), None);
            let _ = LineTo(hdc, cx, cy + scale_px(2, dpi));
            let _ = LineTo(hdc, cx + scale_px(3, dpi), cy - scale_px(1, dpi));
            let _ = MoveToEx(hdc, cx - r, cy + r, None);
            let _ = LineTo(hdc, cx + r, cy + r);
        }
        ChromeHit::TaskManager => {
            let _ = MoveToEx(hdc, cx - r, cy, None);
            let _ = LineTo(hdc, cx - scale_px(2, dpi), cy);
            let _ = LineTo(hdc, cx, cy - r);
            let _ = LineTo(hdc, cx + scale_px(2, dpi), cy + r - scale_px(1, dpi));
            let _ = LineTo(hdc, cx + scale_px(4, dpi), cy);
            let _ = LineTo(hdc, cx + r, cy);
        }
        ChromeHit::Profile => {
            let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
            let _ = Ellipse(
                hdc,
                cx - scale_px(3, dpi),
                cy - r,
                cx + scale_px(3, dpi),
                cy + scale_px(1, dpi),
            );
            SelectObject(hdc, old_b);
            let _ = MoveToEx(hdc, cx - r, cy + r, None);
            let _ = LineTo(hdc, cx + r, cy + r);
        }
        ChromeHit::Fullscreen => {
            let c = scale_px(2, dpi);
            let _ = MoveToEx(hdc, cx - r, cy - c, None);
            let _ = LineTo(hdc, cx - r, cy - r);
            let _ = LineTo(hdc, cx - c, cy - r);
            let _ = MoveToEx(hdc, cx + c, cy - r, None);
            let _ = LineTo(hdc, cx + r, cy - r);
            let _ = LineTo(hdc, cx + r, cy - c);
            let _ = MoveToEx(hdc, cx - r, cy + c, None);
            let _ = LineTo(hdc, cx - r, cy + r);
            let _ = LineTo(hdc, cx - c, cy + r);
            let _ = MoveToEx(hdc, cx + c, cy + r, None);
            let _ = LineTo(hdc, cx + r, cy + r);
            let _ = LineTo(hdc, cx + r, cy + c);
        }
        ChromeHit::Settings => {
            let dy = scale_px(4, dpi);
            for offset in [-dy, 0, dy] {
                let _ = MoveToEx(hdc, cx - r, cy + offset, None);
                let _ = LineTo(hdc, cx + r, cy + offset);
            }
        }
        _ => {}
    }

    SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

#[allow(dead_code)]
unsafe fn draw_line_x(hdc: HDC, rect: RECT, fg: u32, dpi: u32) {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let r = scale_px(4, dpi);
    let pen = CreatePen(PS_SOLID, scale_px(1, dpi).max(1), COLORREF(fg));
    let old = SelectObject(hdc, pen);
    let _ = MoveToEx(hdc, cx - r, cy - r, None);
    let _ = LineTo(hdc, cx + r, cy + r);
    let _ = MoveToEx(hdc, cx + r, cy - r, None);
    let _ = LineTo(hdc, cx - r, cy + r);
    SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

#[allow(dead_code)]
unsafe fn draw_line_reload(hdc: HDC, rect: RECT, fg: u32, dpi: u32) {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let r = scale_px(5, dpi);
    let pen = CreatePen(PS_SOLID, scale_px(1, dpi).max(1), COLORREF(fg));
    let old = SelectObject(hdc, pen);
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    SelectObject(hdc, old_b);
    let _ = MoveToEx(hdc, cx + r - scale_px(2, dpi), cy - scale_px(3, dpi), None);
    let _ = LineTo(hdc, cx + r, cy);
    let _ = LineTo(hdc, cx + r - scale_px(3, dpi), cy);
    SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

#[allow(dead_code)]
unsafe fn draw_site_info_icon(
    hdc: HDC,
    rect: RECT,
    is_https: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let fg = if is_https {
        palette.accent
    } else {
        palette.text_muted
    };
    let pen = CreatePen(PS_SOLID, 1, COLORREF(fg));
    let old = SelectObject(hdc, pen);
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    if is_https {
        let _ = RoundRect(
            hdc,
            cx - scale_px(4, dpi),
            cy - scale_px(1, dpi),
            cx + scale_px(4, dpi),
            cy + scale_px(5, dpi),
            2,
            2,
        );
        let _ = Ellipse(
            hdc,
            cx - scale_px(2, dpi),
            cy - scale_px(5, dpi),
            cx + scale_px(2, dpi),
            cy,
        );
    } else {
        let r = scale_px(4, dpi);
        let _ = Ellipse(hdc, cx - r, cy - r, cx + r, cy + r);
    }
    SelectObject(hdc, old_b);
    SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

#[allow(dead_code)]
unsafe fn draw_shield_icon(
    hdc: HDC,
    rect: RECT,
    active: bool,
    hovered: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    if rect.right <= rect.left {
        return;
    }
    if hovered {
        draw_round_box(
            hdc,
            rect,
            scale_px(5, dpi),
            palette.tab_hover_bg,
            palette.omnibox_border,
        );
    }
    let cx = (rect.left + rect.right) / 2;
    let cy = (rect.top + rect.bottom) / 2;
    let w = scale_px(5, dpi);
    let h_top = scale_px(5, dpi);
    let h_mid = scale_px(1, dpi);
    let h_bot = scale_px(6, dpi);
    let color = if active {
        palette.accent
    } else {
        palette.text_muted
    };
    let pen = CreatePen(PS_SOLID, scale_px(1, dpi).max(1), COLORREF(color));
    let old = SelectObject(hdc, pen);
    let old_b = SelectObject(hdc, GetStockObject(NULL_BRUSH));
    let pts = [
        POINT {
            x: cx,
            y: cy - h_top,
        },
        POINT {
            x: cx + w,
            y: cy - h_top + scale_px(2, dpi),
        },
        POINT {
            x: cx + w,
            y: cy + h_mid,
        },
        POINT {
            x: cx,
            y: cy + h_bot,
        },
        POINT {
            x: cx - w,
            y: cy + h_mid,
        },
        POINT {
            x: cx - w,
            y: cy - h_top + scale_px(2, dpi),
        },
    ];
    let _ = Polygon(hdc, &pts);
    SelectObject(hdc, old_b);
    SelectObject(hdc, old);
    let _ = DeleteObject(pen);
}

#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
unsafe fn draw_toolbar_btn(
    hdc: HDC,
    rect: RECT,
    label: &str,
    enabled: bool,
    hovered: bool,
    active: bool,
    palette: &ThemePalette,
    dpi: u32,
) {
    if rect.right <= rect.left {
        return;
    }
    if active {
        draw_round_box(hdc, rect, scale_px(6, dpi), palette.accent, palette.accent);
    } else if hovered && enabled {
        draw_round_box(
            hdc,
            rect,
            scale_px(6, dpi),
            palette.tab_hover_bg,
            palette.omnibox_border,
        );
    }
    let color = if active {
        0x00FFFFFF
    } else if enabled {
        palette.text_primary
    } else {
        palette.text_muted
    };
    draw_text_aligned(
        hdc,
        label,
        rect,
        color,
        DT_CENTER | DT_VCENTER | DT_SINGLELINE,
    );
}

#[allow(dead_code)]
pub unsafe fn fill_solid(hdc: HDC, rect: RECT, colorref: u32) {
    let brush = CreateSolidBrush(COLORREF(colorref));
    FillRect(hdc, &rect, brush);
    let _ = DeleteObject(brush);
}

#[allow(dead_code)]
pub unsafe fn draw_round_box(hdc: HDC, rect: RECT, radius: i32, fill: u32, border: u32) {
    let brush = CreateSolidBrush(COLORREF(fill));
    let pen = CreatePen(PS_SOLID, 1, COLORREF(border));
    let old_brush = SelectObject(hdc, brush);
    let old_pen = SelectObject(hdc, pen);
    let _ = RoundRect(
        hdc,
        rect.left,
        rect.top,
        rect.right,
        rect.bottom,
        radius,
        radius,
    );
    SelectObject(hdc, old_brush);
    SelectObject(hdc, old_pen);
    let _ = DeleteObject(brush);
    let _ = DeleteObject(pen);
}

#[allow(dead_code)]
pub unsafe fn draw_text_aligned(
    hdc: HDC,
    text: &str,
    mut rect: RECT,
    colorref: u32,
    flags: windows::Win32::Graphics::Gdi::DRAW_TEXT_FORMAT,
) {
    SetTextColor(hdc, COLORREF(colorref));
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    if !wide.is_empty() {
        DrawTextW(hdc, &mut wide, &mut rect, flags);
    }
}

fn hash_str(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DownloadToolbarVisual {
    pub active_count: usize,
    pub paused_count: usize,
    pub progress: Option<f32>,
    pub has_error: bool,
    pub completion_t: f32,
    pub start_pulse_t: f32,
    pub indeterminate_phase: f32,
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_chrome_d2d(
    d2d: &mut D2dRenderer,
    layout: &ChromeLayout,
    tab_mgr: &TabManager,
    settings: &BrowserSettings,
    bookmarks: &[BookmarkEntry],
    favicons: &FaviconCache,
    hover: ChromeHit,
    pressed_hit: Option<ChromeHit>,
    focused_hit: Option<ChromeHit>,
    palette: &ThemePalette,
    is_private: bool,
    profile_name: &str,
    shield_active: bool,
    is_maximized: bool,
    motion: &MotionState,
    dl_visual: DownloadToolbarVisual,
    now: std::time::Instant,
) {
    if layout.top_chrome_height == 0 && layout.sidebar_width == 0 {
        return;
    }
    let dpi_s = (layout.dpi as f32 / 96.0).max(1.0);
    let corner = settings.density.corner_radius_dp() as f32 * dpi_s;
    let tab_corner = settings.tab_shape.radius_dp(layout.sidebar_width > 0) * dpi_s;
    let strip_bg = palette.tab_strip_bg;

    // 1. Tab strip / Sidebar background
    if layout.tab_strip_height > 0 {
        d2d.fill_rect(
            RECT {
                left: 0,
                top: 0,
                right: layout.width,
                bottom: layout.tab_strip_height,
            },
            strip_bg,
            1.0,
        );
    }
    if layout.sidebar_width > 0 {
        d2d.fill_rect(
            RECT {
                left: 0,
                top: layout.top_chrome_height,
                right: layout.sidebar_width,
                bottom: layout.height,
            },
            strip_bg,
            1.0,
        );
        d2d.draw_line(
            (layout.sidebar_width - 1) as f32,
            layout.top_chrome_height as f32,
            (layout.sidebar_width - 1) as f32,
            layout.height as f32,
            palette.separator,
            1.0,
            1.0,
        );
        if layout.sidebar_mode_rect.right > layout.sidebar_mode_rect.left {
            let hov = hover == ChromeHit::SidebarToggleMode;
            if hov {
                d2d.fill_rounded_rect(layout.sidebar_mode_rect, corner, palette.tab_hover_bg, 1.0);
            }
            d2d.draw_icon(
                VectorIcon::Sidebar,
                layout.sidebar_mode_rect,
                palette.text_primary,
                1.0,
                dpi_s,
            );
        }
    }

    // 2. Toolbar background
    let toolbar_top = layout.tab_strip_height;
    let toolbar_bottom = toolbar_top + scale_px(settings.density.toolbar_height_dp(), layout.dpi);
    d2d.fill_rect(
        RECT {
            left: 0,
            top: toolbar_top,
            right: layout.width,
            bottom: toolbar_bottom,
        },
        palette.toolbar_bg,
        1.0,
    );

    // 3. Workspace pills
    let active_ws = tab_mgr.active_workspace_id();
    for &(ws_id, wr) in &layout.workspace_pills {
        if let Some(ws) = tab_mgr.workspaces().iter().find(|w| w.id == ws_id) {
            let active = ws_id == active_ws;
            let hov = hover == ChromeHit::WorkspacePill(ws_id);
            let bg = if active {
                rgb_to_colorref(ws.color_rgb)
            } else if hov {
                palette.tab_hover_bg
            } else {
                palette.surface_subtle
            };
            d2d.fill_rounded_rect(wr, corner, bg, 1.0);
            let lbl =
                if layout.sidebar_width > 0 && settings.sidebar_mode == SidebarMode::CompactIcons {
                    ws.icon.clone()
                } else {
                    format!("{} {}", ws.icon, ws.name)
                };
            let fg = if active {
                0x00FFFFFF
            } else {
                palette.text_primary
            };
            d2d.draw_text_scaled(
                &lbl,
                wr,
                fg,
                1.0,
                TextStyle::Caption,
                TextAlign::Center,
                dpi_s,
            );
        }
    }

    // 4. Tab Group headers
    for &(gid, gr) in &layout.group_headers {
        if let Some(g) = tab_mgr.group(gid) {
            let gc = rgb_to_colorref(g.color_rgb);
            d2d.fill_rounded_rect(gr, corner * 0.7, gc, 0.16);
            d2d.stroke_rounded_rect(gr, corner * 0.7, gc, 0.7, 1.0);
            let arrow = if g.collapsed { "▸" } else { "▾" };
            d2d.draw_text_scaled(
                &format!("{} {}", arrow, g.label),
                RECT {
                    left: gr.left + scale_px(8, layout.dpi),
                    top: gr.top,
                    right: gr.right - scale_px(6, layout.dpi),
                    bottom: gr.bottom,
                },
                palette.text_primary,
                1.0,
                TextStyle::Caption,
                TextAlign::Left,
                dpi_s,
            );
        }
    }

    // 5. Tabs
    let active_idx = tab_mgr.active_index();
    let compact_icons =
        layout.sidebar_width > 0 && settings.sidebar_mode == SidebarMode::CompactIcons;
    let hover_t = motion.hover_t.value_at(now);
    let tab_hover_t = motion.tab_hover_t.value_at(now);
    let press_t = motion.press_t.value_at(now);

    for (entry_pos, &(tab_idx, tr, cr)) in layout.tab_entries.iter().enumerate() {
        let Some(tab) = tab_mgr.tabs().get(tab_idx) else {
            continue;
        };
        let is_active = Some(tab_idx) == active_idx;
        let is_hover = hover == ChromeHit::Tab(tab_idx) || hover == ChromeHit::TabClose(tab_idx);
        let is_sleeping = matches!(
            tab.state,
            TabLifecycleState::Suspended
                | TabLifecycleState::Discarded
                | TabLifecycleState::Unloaded
        );
        let scale = motion.tab_scale(tab.id, now);
        let mut draw_tr = tr;
        if scale < 0.999 && layout.tab_strip_height > 0 {
            let w = ((tr.right - tr.left) as f32 * scale).max(20.0) as i32;
            draw_tr.right = draw_tr.left + w;
        }

        if is_active {
            d2d.fill_rounded_rect(draw_tr, tab_corner, palette.tab_active_bg, 1.0);
            if layout.sidebar_width > 0 {
                d2d.stroke_rounded_rect(draw_tr, tab_corner, palette.border_subtle, 1.0, 1.0);
                d2d.fill_rounded_rect(
                    RECT {
                        left: draw_tr.left + scale_px(3, layout.dpi),
                        top: draw_tr.top + scale_px(7, layout.dpi),
                        right: draw_tr.left + scale_px(5, layout.dpi),
                        bottom: draw_tr.bottom - scale_px(7, layout.dpi),
                    },
                    1.0 * dpi_s,
                    palette.accent,
                    0.85,
                );
            } else if settings.tab_shape != crate::core::settings::TabShape::Pill {
                // Merge active tab bottom seamlessly into toolbar_bg
                d2d.fill_rect(
                    RECT {
                        left: draw_tr.left,
                        top: draw_tr.bottom - scale_px(6, layout.dpi),
                        right: draw_tr.right,
                        bottom: draw_tr.bottom,
                    },
                    palette.tab_active_bg,
                    1.0,
                );
            }
        } else if pressed_hit == Some(ChromeHit::Tab(tab_idx)) {
            let bg = lerp_colorref(strip_bg, palette.pressed_bg, press_t.max(0.75));
            d2d.fill_rounded_rect(draw_tr, tab_corner, bg, 1.0);
        } else if is_hover {
            let bg = lerp_colorref(strip_bg, palette.tab_hover_bg, tab_hover_t.max(0.25));
            d2d.fill_rounded_rect(draw_tr, tab_corner, bg, 1.0);
        }

        if let Some(gid) = tab.group_id {
            if let Some(g) = tab_mgr.group(gid) {
                d2d.fill_rounded_rect(
                    RECT {
                        left: draw_tr.left + scale_px(4, layout.dpi),
                        top: draw_tr.top + scale_px(8, layout.dpi),
                        right: draw_tr.left + scale_px(7, layout.dpi),
                        bottom: draw_tr.bottom - scale_px(8, layout.dpi),
                    },
                    1.5 * dpi_s,
                    rgb_to_colorref(g.color_rgb),
                    1.0,
                );
            }
        }

        let content_alpha = if is_sleeping && !is_active { 0.55 } else { 1.0 };
        let fav_sz = scale_px(16, layout.dpi);
        let fav_x = if tab.pinned || compact_icons {
            draw_tr.left + ((draw_tr.right - draw_tr.left) - fav_sz) / 2
        } else {
            draw_tr.left + scale_px(10, layout.dpi)
        };
        let fav_y = draw_tr.top + ((draw_tr.bottom - draw_tr.top) - fav_sz) / 2;
        let fav_rect = RECT {
            left: fav_x,
            top: fav_y,
            right: fav_x + fav_sz,
            bottom: fav_y + fav_sz,
        };

        let mut drew_fav = false;
        if let Some(icon) = favicons.get_for_tab(tab.id) {
            if !icon.bgra.is_empty() {
                d2d.draw_bgra_bitmap(
                    hash_str(&format!("fav:{}", tab.id.0)),
                    icon.width as u32,
                    icon.height as u32,
                    &icon.bgra,
                    fav_rect,
                    content_alpha,
                );
                drew_fav = true;
            }
        }
        if !drew_fav {
            d2d.draw_icon(
                VectorIcon::Globe,
                fav_rect,
                if is_active {
                    palette.accent
                } else {
                    palette.text_muted
                },
                content_alpha,
                dpi_s * 0.85,
            );
        }

        if !tab.pinned && !compact_icons {
            let text_left = fav_x + fav_sz + scale_px(7, layout.dpi);
            let text_right = if cr.right > cr.left {
                cr.left - scale_px(4, layout.dpi)
            } else {
                draw_tr.right - scale_px(8, layout.dpi)
            };
            if text_right > text_left + 12 {
                let title = if tab.title.is_empty() {
                    tab.url.as_str()
                } else {
                    tab.title.as_str()
                };
                d2d.draw_text_scaled(
                    title,
                    RECT {
                        left: text_left,
                        top: draw_tr.top,
                        right: text_right,
                        bottom: draw_tr.bottom,
                    },
                    if is_active {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                    content_alpha,
                    if is_active {
                        TextStyle::BodySemiBold
                    } else {
                        TextStyle::Body
                    },
                    TextAlign::Left,
                    dpi_s,
                );
            }
        }

        if cr.right > cr.left && (is_active || is_hover) {
            let close_hov = hover == ChromeHit::TabClose(tab_idx);
            if close_hov {
                d2d.fill_rounded_rect(cr, 4.0 * dpi_s, palette.omnibox_border, 1.0);
            }
            d2d.draw_icon(
                VectorIcon::Close,
                cr,
                if close_hov {
                    palette.text_primary
                } else {
                    palette.text_muted
                },
                1.0,
                dpi_s * 0.78,
            );
        }

        // Subtle vertical divider between adjacent inactive horizontal tabs
        if layout.tab_strip_height > 0 && !is_active {
            let next_active = layout
                .tab_entries
                .get(entry_pos + 1)
                .is_some_and(|&(nidx, _, _)| Some(nidx) == active_idx);
            if !next_active && entry_pos + 1 < layout.tab_entries.len() {
                let dx = draw_tr.right as f32 + 1.0;
                d2d.draw_line(
                    dx,
                    (draw_tr.top + scale_px(8, layout.dpi)) as f32,
                    dx,
                    (draw_tr.bottom - scale_px(8, layout.dpi)) as f32,
                    palette.separator,
                    0.55,
                    1.0,
                );
            }
        }
    }

    // New Tab + Scroll buttons
    if hover == ChromeHit::NewTab {
        d2d.fill_rounded_rect(layout.new_tab_rect, corner, palette.tab_hover_bg, 1.0);
    }
    if layout.sidebar_width > 0 && !compact_icons {
        d2d.draw_text_scaled(
            "+ New Tab",
            layout.new_tab_rect,
            palette.text_primary,
            1.0,
            TextStyle::Body,
            TextAlign::Center,
            dpi_s,
        );
    } else {
        d2d.draw_icon(
            VectorIcon::Plus,
            layout.new_tab_rect,
            palette.text_primary,
            1.0,
            dpi_s,
        );
    }

    if layout.overflow_active {
        let draw_small = |r: RECT, ic: VectorIcon, hit: ChromeHit| {
            if hover == hit {
                d2d.fill_rounded_rect(r, corner * 0.7, palette.tab_hover_bg, 1.0);
            }
            d2d.draw_icon(ic, r, palette.text_primary, 1.0, dpi_s * 0.9);
        };
        draw_small(
            layout.scroll_prev_rect,
            VectorIcon::ChevronLeft,
            ChromeHit::TabScrollPrev,
        );
        draw_small(
            layout.scroll_next_rect,
            VectorIcon::ChevronRight,
            ChromeHit::TabScrollNext,
        );
    }

    // (Horizontal active tab merges cleanly into toolbar_bg without a floating underline)

    // 6. Toolbar buttons
    let active_tab = tab_mgr.active_tab();
    let can_back = active_tab.map(|t| t.can_go_back).unwrap_or(false);
    let can_fwd = active_tab.map(|t| t.can_go_forward).unwrap_or(false);
    let is_loading = active_tab.map(|t| t.is_loading).unwrap_or(false);

    let draw_tb_icon =
        |r: RECT, ic: VectorIcon, enabled: bool, hit: ChromeHit, col_override: Option<u32>| {
            if r.right <= r.left {
                return;
            }
            let prs = pressed_hit == Some(hit) && enabled;
            let hov = hover == hit && enabled;
            let foc = focused_hit == Some(hit);
            if prs {
                let bg = lerp_colorref(palette.toolbar_bg, palette.pressed_bg, press_t.max(0.75));
                d2d.fill_rounded_rect(r, 7.0 * dpi_s, bg, 1.0);
            } else if hov {
                let bg = lerp_colorref(palette.toolbar_bg, palette.hover_bg, hover_t.max(0.25));
                d2d.fill_rounded_rect(r, 7.0 * dpi_s, bg, 1.0);
            }
            if foc {
                d2d.stroke_rounded_rect(r, 7.0 * dpi_s, palette.focus_ring, 1.0, 1.5);
            }
            let fg = col_override.unwrap_or(if enabled {
                palette.icon_primary
            } else {
                palette.text_disabled
            });
            d2d.draw_icon(ic, r, fg, if enabled { 1.0 } else { 0.45 }, dpi_s);
        };

    draw_tb_icon(
        layout.back_rect,
        VectorIcon::Back,
        can_back,
        ChromeHit::Back,
        None,
    );
    draw_tb_icon(
        layout.forward_rect,
        VectorIcon::Forward,
        can_fwd,
        ChromeHit::Forward,
        None,
    );
    draw_tb_icon(
        layout.reload_rect,
        if is_loading {
            VectorIcon::Stop
        } else {
            VectorIcon::Reload
        },
        active_tab.is_some(),
        ChromeHit::ReloadOrStop,
        None,
    );
    if settings.show_home_btn && layout.home_rect.right > layout.home_rect.left {
        draw_tb_icon(
            layout.home_rect,
            VectorIcon::Home,
            true,
            ChromeHit::Home,
            None,
        );
    }

    // 7. Omnibox with selectable shape and restrained focus border
    let focus_t = motion.omnibox_focus_t.value_at(now);
    let omni_border = lerp_colorref(palette.omnibox_border, palette.focus_ring, focus_t * 0.75);
    let omni_r = match settings.omnibox_style {
        crate::core::settings::OmniboxStylePreset::Capsule => {
            ((layout.omnibox_outer_rect.bottom - layout.omnibox_outer_rect.top) as f32) * 0.5
        }
        crate::core::settings::OmniboxStylePreset::Rounded => 10.0 * dpi_s,
        crate::core::settings::OmniboxStylePreset::Classic => 6.0 * dpi_s,
        crate::core::settings::OmniboxStylePreset::Compact => 4.0 * dpi_s,
    };
    d2d.fill_rounded_rect(layout.omnibox_outer_rect, omni_r, palette.omnibox_bg, 1.0);
    d2d.stroke_rounded_rect(
        layout.omnibox_outer_rect,
        omni_r,
        omni_border,
        0.9,
        1.0 + focus_t * 0.3,
    );

    let is_https = active_tab
        .map(|t| t.url.starts_with("https://"))
        .unwrap_or(false);
    draw_tb_icon(
        layout.site_info_rect,
        if is_https {
            VectorIcon::Lock
        } else {
            VectorIcon::Globe
        },
        true,
        ChromeHit::SiteInfo,
        Some(if is_https {
            palette.accent
        } else {
            palette.text_muted
        }),
    );
    draw_tb_icon(
        layout.shield_rect,
        VectorIcon::Shield,
        true,
        ChromeHit::Shield,
        Some(if shield_active {
            palette.accent
        } else {
            palette.text_muted
        }),
    );

    // Right-side toolbar buttons
    if settings.show_bookmark_btn {
        let is_bm = active_tab
            .map(|t| bookmarks.iter().any(|b| b.url == t.url))
            .unwrap_or(false);
        draw_tb_icon(
            layout.bookmark_rect,
            if is_bm {
                VectorIcon::StarFilled
            } else {
                VectorIcon::Star
            },
            active_tab.is_some(),
            ChromeHit::Bookmark,
            if is_bm { Some(palette.accent) } else { None },
        );
    }
    if settings.show_downloads_btn {
        let r = layout.downloads_rect;
        if r.right > r.left {
            let total_live = dl_visual.active_count + dl_visual.paused_count;
            let show_check = dl_visual.completion_t > 0.0 && total_live == 0;
            let icon = if show_check {
                VectorIcon::Checkmark
            } else {
                VectorIcon::Downloads
            };
            let icon_col = if dl_visual.active_count > 0 || show_check {
                Some(palette.accent)
            } else {
                None
            };
            draw_tb_icon(r, icon, true, ChromeHit::Downloads, icon_col);

            let cx = (r.left + r.right) as f32 * 0.5;
            let cy = (r.top + r.bottom) as f32 * 0.5;
            let base_rad = ((r.right - r.left).min(r.bottom - r.top) as f32 * 0.5) - 2.5 * dpi_s;
            let pulse_rad = base_rad + dl_visual.start_pulse_t * 2.0 * dpi_s;

            if total_live > 0 {
                // Track ring
                d2d.stroke_arc_ring(
                    cx,
                    cy,
                    pulse_rad,
                    0.0,
                    std::f32::consts::TAU,
                    palette.border_subtle,
                    0.65,
                    1.8 * dpi_s,
                );
                let start = -std::f32::consts::FRAC_PI_2;
                if dl_visual.active_count > 0 {
                    if let Some(p) = dl_visual.progress {
                        let sweep = p.clamp(0.02, 1.0) * std::f32::consts::TAU;
                        d2d.stroke_arc_ring(
                            cx,
                            cy,
                            pulse_rad,
                            start,
                            sweep,
                            palette.accent,
                            1.0,
                            2.2 * dpi_s,
                        );
                    } else {
                        let rot = start + dl_visual.indeterminate_phase * std::f32::consts::TAU;
                        d2d.stroke_arc_ring(
                            cx,
                            cy,
                            pulse_rad,
                            rot,
                            std::f32::consts::TAU * 0.34,
                            palette.accent,
                            1.0,
                            2.2 * dpi_s,
                        );
                    }
                } else {
                    // Paused indicator ring
                    let sweep = dl_visual
                        .progress
                        .map(|p| p.clamp(0.05, 1.0) * std::f32::consts::TAU)
                        .unwrap_or(std::f32::consts::TAU * 0.5);
                    d2d.stroke_arc_ring(
                        cx,
                        cy,
                        pulse_rad,
                        start,
                        sweep,
                        palette.text_muted,
                        0.85,
                        2.0 * dpi_s,
                    );
                }

                // Active count badge
                let bx = r.right as f32 - 5.5 * dpi_s;
                let by = r.top as f32 + 5.5 * dpi_s;
                let brad = 5.5 * dpi_s;
                d2d.fill_circle(bx, by, brad, palette.accent, 1.0);
                let cnt_txt = if total_live > 9 {
                    "9+".to_string()
                } else {
                    total_live.to_string()
                };
                let badge_r = RECT {
                    left: (bx - brad) as i32,
                    top: (by - brad) as i32,
                    right: (bx + brad) as i32,
                    bottom: (by + brad) as i32,
                };
                d2d.draw_text_scaled(
                    &cnt_txt,
                    badge_r,
                    0x00121417,
                    1.0,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s * 0.78,
                );
            } else if show_check {
                d2d.stroke_arc_ring(
                    cx,
                    cy,
                    base_rad,
                    0.0,
                    std::f32::consts::TAU,
                    palette.accent,
                    dl_visual.completion_t.clamp(0.0, 1.0),
                    2.0 * dpi_s,
                );
            }

            if dl_visual.has_error {
                let bx = r.right as f32 - 5.0 * dpi_s;
                let by = r.bottom as f32 - 5.0 * dpi_s;
                d2d.fill_circle(bx, by, 3.6 * dpi_s, palette.danger, 1.0);
            }
        }
    }
    if settings.show_devtools_btn {
        draw_tb_icon(
            layout.devtools_rect,
            VectorIcon::DevTools,
            active_tab.is_some(),
            ChromeHit::DevTools,
            None,
        );
    }
    if settings.show_task_manager_btn {
        draw_tb_icon(
            layout.task_manager_rect,
            VectorIcon::TaskManager,
            true,
            ChromeHit::TaskManager,
            None,
        );
    }
    if (is_private || settings.show_profile_btn)
        && layout.profile_rect.right > layout.profile_rect.left
    {
        let hov = hover == ChromeHit::Profile;
        if is_private {
            d2d.fill_rounded_rect(layout.profile_rect, 7.0 * dpi_s, palette.accent, 0.22);
            d2d.stroke_rounded_rect(layout.profile_rect, 7.0 * dpi_s, palette.accent, 0.85, 1.0);
            d2d.draw_text_scaled(
                "Private",
                layout.profile_rect,
                palette.text_primary,
                1.0,
                TextStyle::Caption,
                TextAlign::Center,
                dpi_s,
            );
        } else {
            if hov {
                d2d.fill_rounded_rect(layout.profile_rect, 7.0 * dpi_s, palette.tab_hover_bg, 1.0);
            }
            let _ = profile_name;
            d2d.draw_icon(
                VectorIcon::Profile,
                layout.profile_rect,
                palette.text_primary,
                1.0,
                dpi_s,
            );
        }
    }
    draw_tb_icon(
        layout.fullscreen_rect,
        VectorIcon::Fullscreen,
        true,
        ChromeHit::Fullscreen,
        None,
    );
    draw_tb_icon(
        layout.settings_rect,
        VectorIcon::Settings,
        true,
        ChromeHit::Settings,
        None,
    );
    draw_tb_icon(
        layout.menu_rect,
        VectorIcon::Menu,
        true,
        ChromeHit::Menu,
        None,
    );

    // 8. Integrated Window Caption Buttons
    let draw_cap = |r: RECT, ic: VectorIcon, hit: ChromeHit, is_close: bool| {
        if r.right <= r.left {
            return;
        }
        let hov = hover == hit;
        if hov {
            d2d.fill_rect(
                r,
                if is_close {
                    palette.danger
                } else {
                    palette.tab_hover_bg
                },
                1.0,
            );
        }
        let fg = if hov && is_close {
            0x00FFFFFF
        } else {
            palette.text_primary
        };
        d2d.draw_icon(ic, r, fg, 0.9, dpi_s);
    };
    draw_cap(
        layout.caption_min_rect,
        VectorIcon::Minimize,
        ChromeHit::CaptionMinimize,
        false,
    );
    draw_cap(
        layout.caption_max_rect,
        if is_maximized {
            VectorIcon::Restore
        } else {
            VectorIcon::Maximize
        },
        ChromeHit::CaptionMaximize,
        false,
    );
    draw_cap(
        layout.caption_close_rect,
        VectorIcon::Close,
        ChromeHit::CaptionClose,
        true,
    );

    // 9. Optional Bookmarks Bar
    if layout.bookmarks_bar_rect.bottom > layout.bookmarks_bar_rect.top {
        d2d.fill_rect(layout.bookmarks_bar_rect, palette.toolbar_bg, 1.0);
        for (i, r) in layout.bookmark_item_rects.iter().enumerate() {
            if let Some(bm) = bookmarks.get(i) {
                let is_hov = hover == ChromeHit::BookmarkBarItem(i);
                if is_hov {
                    d2d.fill_rounded_rect(*r, 6.0 * dpi_s, palette.tab_hover_bg, 1.0);
                }
                let ic_sz = scale_px(14, layout.dpi);
                let ic_r = RECT {
                    left: r.left + scale_px(7, layout.dpi),
                    top: r.top + ((r.bottom - r.top) - ic_sz) / 2,
                    right: r.left + scale_px(7, layout.dpi) + ic_sz,
                    bottom: r.top + ((r.bottom - r.top) + ic_sz) / 2,
                };
                d2d.draw_icon(
                    VectorIcon::Globe,
                    ic_r,
                    if is_hov {
                        palette.text_primary
                    } else {
                        palette.text_muted
                    },
                    0.85,
                    dpi_s * 0.72,
                );
                let lbl = if bm.title.is_empty() {
                    &bm.url
                } else {
                    &bm.title
                };
                d2d.draw_text_scaled(
                    lbl,
                    RECT {
                        left: ic_r.right + scale_px(6, layout.dpi),
                        top: r.top,
                        right: r.right - scale_px(8, layout.dpi),
                        bottom: r.bottom,
                    },
                    palette.text_primary,
                    0.92,
                    TextStyle::Caption,
                    TextAlign::Left,
                    dpi_s,
                );
            }
        }
    }

    // Subtle bottom hairline separating chrome (and bookmarks bar) from page content
    if layout.top_chrome_height > 0 {
        let line_y = (layout.top_chrome_height - 1) as f32;
        d2d.draw_line(
            layout.sidebar_width as f32,
            line_y,
            layout.width as f32,
            line_y,
            palette.separator,
            0.55,
            1.0,
        );
    }

    // 10. Bottom separator + animated loading bar
    let sep_y = layout.top_chrome_height - 1;
    d2d.draw_line(
        0.0,
        sep_y as f32,
        layout.width as f32,
        sep_y as f32,
        palette.separator,
        1.0,
        1.0,
    );
    if is_loading {
        let lw = (layout.width as f32 * 0.65) as i32;
        d2d.fill_rect(
            RECT {
                left: 0,
                top: layout.top_chrome_height - scale_px(2, layout.dpi),
                right: lw,
                bottom: layout.top_chrome_height,
            },
            palette.accent,
            1.0,
        );
    }
}
