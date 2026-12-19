use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject, SetBkMode, StretchBlt, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBITMAP, HDC, HFONT, SRCCOPY, TRANSPARENT,
};

use crate::core::settings::NewTabConfig;
use crate::core::theme::{rgb_to_colorref, ThemePalette};
use crate::core::workspace::{Workspace, WorkspaceId};
use crate::ui::chrome::{draw_round_box, draw_text_aligned, fill_solid, pt_in_rect, scale_px};
use crate::ui::d2d::{D2dRenderer, TextAlign, TextStyle, VectorIcon};
use crate::ui::motion::MotionState;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewTabHit {
    None,
    FocusSearch,
    OpenUrl(String),
    SwitchWorkspace(WorkspaceId),
    Customize,
    AddShortcut,
    ShortcutMenu(usize),
    UndoRemove,
    HideFrequent(String),
}

#[derive(Default)]
pub struct WallpaperCache {
    loaded_path: Option<String>,
    loaded_blur_pct: u8,
    bitmap: Option<(HBITMAP, i32, i32)>,
    raw_bgra: Option<(Vec<u8>, u32, u32)>,
    bgra: Option<(Vec<u8>, u32, u32)>,
    cache_key: u64,
}

impl Drop for WallpaperCache {
    fn drop(&mut self) {
        if let Some((bmp, _, _)) = self.bitmap.take() {
            if !bmp.is_invalid() {
                unsafe {
                    let _ = DeleteObject(bmp);
                }
            }
        }
    }
}

impl WallpaperCache {
    pub fn get_or_load_bgra_with_blur(
        &mut self,
        path: Option<&str>,
        blur: f32,
    ) -> Option<(u64, &[u8], u32, u32)> {
        let p = path.filter(|s| !s.trim().is_empty())?;
        let blur_pct = (blur.clamp(0.0, 1.0) * 100.0).round() as u8;
        if self.loaded_path.as_deref() != Some(p) {
            if let Some((old, _, _)) = self.bitmap.take() {
                if !old.is_invalid() {
                    unsafe {
                        let _ = DeleteObject(old);
                    }
                }
            }
            self.loaded_path = Some(p.to_string());
            self.loaded_blur_pct = 255; // force blur recompute
            if let Some(builtin_id) = p.strip_prefix("builtin:") {
                let (buf, w, h) = generate_builtin_wallpaper(builtin_id);
                self.raw_bgra = Some((buf, w, h));
                self.bitmap = None;
            } else if let Some((hbmp, w, h, bgra)) = load_wallpaper_hbitmap(p) {
                self.bitmap = Some((hbmp, w, h));
                self.raw_bgra = Some((bgra, w as u32, h as u32));
            } else {
                self.bitmap = None;
                self.raw_bgra = None;
                self.bgra = None;
            }
        }
        let (raw, w, h) = self.raw_bgra.as_ref()?;
        if self.loaded_blur_pct != blur_pct || self.bgra.is_none() {
            self.loaded_blur_pct = blur_pct;
            let mut out = raw.clone();
            if blur_pct > 2 {
                let radius = ((blur_pct as u32) / 14).clamp(1, 7) as usize;
                box_blur_bgra(&mut out, *w as usize, *h as usize, radius);
            }
            let mut hash: u64 = 0x7777_0000_0000_0001 ^ (blur_pct as u64);
            for b in p.bytes() {
                hash = hash.wrapping_mul(1099511628211).wrapping_add(b as u64);
            }
            self.cache_key = hash;
            self.bgra = Some((out, *w, *h));
        }
        self.bgra
            .as_ref()
            .map(|(v, bw, bh)| (self.cache_key, v.as_slice(), *bw, *bh))
    }

    #[allow(dead_code)]
    pub fn get_or_load_bgra(&mut self, path: Option<&str>) -> Option<(&[u8], u32, u32)> {
        let (_, slice, w, h) = self.get_or_load_bgra_with_blur(path, 0.0)?;
        Some((slice, w, h))
    }
}

fn generate_builtin_wallpaper(id: &str) -> (Vec<u8>, u32, u32) {
    let (w, h) = (480u32, 270u32);
    let (c0, c1, accent): ([f32; 3], [f32; 3], [f32; 3]) = match id {
        "ocean" => (
            [24.0, 56.0, 82.0],
            [16.0, 32.0, 50.0],
            [120.0, 185.0, 210.0],
        ),
        "forest" => (
            [26.0, 48.0, 36.0],
            [15.0, 26.0, 21.0],
            [126.0, 168.0, 134.0],
        ),
        "silk" => (
            [234.0, 224.0, 208.0],
            [198.0, 180.0, 155.0],
            [248.0, 244.0, 236.0],
        ),
        "dusk" => (
            [28.0, 26.0, 34.0],
            [16.0, 16.0, 20.0],
            [182.0, 155.0, 120.0],
        ),
        _ => (
            [235.0, 231.0, 222.0],
            [208.0, 202.0, 190.0],
            [182.0, 155.0, 120.0],
        ), // stone
    };
    let mut buf = vec![0u8; (w * h * 4) as usize];
    for y in 0..h {
        let ty = y as f32 / (h - 1) as f32;
        for x in 0..w {
            let tx = x as f32 / (w - 1) as f32;
            let wave = ((tx * 4.5 + ty * 2.2).sin() * 0.5 + 0.5) * 0.22;
            let diag = (tx * 0.45 + ty * 0.55).clamp(0.0, 1.0);
            let idx = ((y * w + x) * 4) as usize;
            for ch in 0..3 {
                let base = c0[ch] * (1.0 - diag) + c1[ch] * diag;
                let v = (base * (1.0 - wave) + accent[ch] * wave).clamp(0.0, 255.0) as u8;
                buf[idx + (2 - ch)] = v; // BGRA
            }
            buf[idx + 3] = 255;
        }
    }
    (buf, w, h)
}

fn box_blur_bgra(buf: &mut [u8], w: usize, h: usize, radius: usize) {
    if w < 2 || h < 2 || radius == 0 {
        return;
    }
    let mut tmp = buf.to_vec();
    let div = (radius * 2 + 1) as u32;
    // Horizontal pass
    for y in 0..h {
        for x in 0..w {
            let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
            for dx in -(radius as isize)..=(radius as isize) {
                let sx = (x as isize + dx).clamp(0, (w - 1) as isize) as usize;
                let i = (y * w + sx) * 4;
                sb += buf[i] as u32;
                sg += buf[i + 1] as u32;
                sr += buf[i + 2] as u32;
            }
            let o = (y * w + x) * 4;
            tmp[o] = (sb / div) as u8;
            tmp[o + 1] = (sg / div) as u8;
            tmp[o + 2] = (sr / div) as u8;
        }
    }
    // Vertical pass
    for y in 0..h {
        for x in 0..w {
            let (mut sb, mut sg, mut sr) = (0u32, 0u32, 0u32);
            for dy in -(radius as isize)..=(radius as isize) {
                let sy = (y as isize + dy).clamp(0, (h - 1) as isize) as usize;
                let i = (sy * w + x) * 4;
                sb += tmp[i] as u32;
                sg += tmp[i + 1] as u32;
                sr += tmp[i + 2] as u32;
            }
            let o = (y * w + x) * 4;
            buf[o] = (sb / div) as u8;
            buf[o + 1] = (sg / div) as u8;
            buf[o + 2] = (sr / div) as u8;
        }
    }
}

#[cfg(windows)]
fn load_wallpaper_hbitmap(path: &str) -> Option<(HBITMAP, i32, i32, Vec<u8>)> {
    use windows::core::HSTRING;
    use windows::Win32::Foundation::GENERIC_READ;
    use windows::Win32::Graphics::Gdi::{
        CreateDIBSection, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory,
        WICBitmapDitherTypeNone, WICBitmapPaletteTypeMedianCut, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_INPROC_SERVER};

    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let hpath = HSTRING::from(path);
        let decoder = factory
            .CreateDecoderFromFilename(&hpath, None, GENERIC_READ, WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;
        let mut w = 0u32;
        let mut h = 0u32;
        frame.GetSize(&mut w, &mut h).ok()?;
        if w == 0 || h == 0 || w > 4096 || h > 4096 {
            return None;
        }
        let converter = factory.CreateFormatConverter().ok()?;
        converter
            .Initialize(
                &frame,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeMedianCut,
            )
            .ok()?;
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w as i32,
                biHeight: -(h as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbmp = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        if bits.is_null() {
            let _ = DeleteObject(hbmp);
            return None;
        }
        let stride = w * 4;
        let slice = std::slice::from_raw_parts_mut(bits as *mut u8, (stride * h) as usize);
        if converter
            .CopyPixels(std::ptr::null(), stride, slice)
            .is_err()
        {
            let _ = DeleteObject(hbmp);
            return None;
        }
        Some((hbmp, w as i32, h as i32, slice.to_vec()))
    }
}

#[cfg(not(windows))]
fn load_wallpaper_hbitmap(_path: &str) -> Option<(HBITMAP, i32, i32, Vec<u8>)> {
    None
}

#[derive(Default)]
pub struct NewTabLayout {
    pub area: RECT,
    pub brand_rect: RECT,
    pub search_box: RECT,
    pub ws_pills: Vec<(WorkspaceId, RECT)>,
    pub shortcut_cards: Vec<(String, String, RECT)>,
    pub shortcut_menu_rects: Vec<(usize, RECT)>,
    pub add_shortcut_rect: RECT,
    pub frequent_cards: Vec<(String, String, RECT)>,
    pub frequent_hide_rects: Vec<(String, RECT)>,
    pub customize_rect: RECT,
    pub undo_rect: RECT,
}

impl NewTabLayout {
    pub fn compute(
        area: RECT,
        dpi: u32,
        cfg: &NewTabConfig,
        workspaces: &[Workspace],
        frequent: &[(String, String)],
        is_private: bool,
    ) -> Self {
        let w = (area.right - area.left).max(200);
        let h = (area.bottom - area.top).max(200);
        let cx = area.left + w / 2;
        let top_margin = ((h - scale_px(420, dpi)) * 32 / 100).max(scale_px(44, dpi));
        let mut y = area.top + top_margin;

        let brand_rect = if cfg.show_brand {
            let sz = scale_px(36, dpi);
            let r = RECT {
                left: cx - sz / 2,
                top: y,
                right: cx + sz / 2,
                bottom: y + sz,
            };
            y += sz + scale_px(10, dpi);
            r
        } else {
            RECT::default()
        };

        if cfg.show_clock {
            y += scale_px(58, dpi);
        }

        let search_w = scale_px(540, dpi).min(w - scale_px(48, dpi));
        let search_h = scale_px(46, dpi);
        let search_box = RECT {
            left: cx - search_w / 2,
            top: y,
            right: cx + search_w / 2,
            bottom: y + search_h,
        };
        y += search_h + scale_px(20, dpi);
        if is_private {
            let info_w_dp = ((search_w * 96) / dpi.max(96) as i32).max(240);
            let est_lines = ((125 * 7) / (info_w_dp - 28).max(160) + 1).clamp(2, 5);
            y += scale_px(24 + est_lines * 18 + 14, dpi);
        }

        // Workspace pills (only when multiple workspaces exist, avoiding duplication with tab strip)
        let mut ws_pills = Vec::new();
        if !is_private && workspaces.len() > 1 {
            let pill_w = scale_px(108, dpi);
            let pill_h = scale_px(28, dpi);
            let pill_gap = scale_px(8, dpi);
            let total_ws_w = workspaces.len() as i32 * pill_w
                + (workspaces.len().saturating_sub(1)) as i32 * pill_gap;
            let mut wx = cx - total_ws_w / 2;
            for ws in workspaces {
                ws_pills.push((
                    ws.id,
                    RECT {
                        left: wx,
                        top: y,
                        right: wx + pill_w,
                        bottom: y + pill_h,
                    },
                ));
                wx += pill_w + pill_gap;
            }
            y += pill_h + scale_px(28, dpi);
        }

        // Shortcut cards + Add Shortcut tile
        let mut shortcut_cards = Vec::new();
        let mut shortcut_menu_rects = Vec::new();
        let mut add_shortcut_rect = RECT::default();
        if cfg.show_shortcuts {
            let card_w = scale_px(108, dpi);
            let card_h = scale_px(76, dpi);
            let gap = scale_px(12, dpi);
            let count = cfg.shortcuts.len().min(5);
            let total_tiles = count + 1;
            let total_w =
                total_tiles as i32 * card_w + (total_tiles.saturating_sub(1)) as i32 * gap;
            let mut sx = cx - total_w / 2;
            let menu_sz = scale_px(20, dpi);
            for (idx, sc) in cfg.shortcuts.iter().take(count).enumerate() {
                let cr = RECT {
                    left: sx,
                    top: y,
                    right: sx + card_w,
                    bottom: y + card_h,
                };
                shortcut_cards.push((sc.title.clone(), sc.url.clone(), cr));
                shortcut_menu_rects.push((
                    idx,
                    RECT {
                        left: cr.right - menu_sz - scale_px(4, dpi),
                        top: cr.top + scale_px(4, dpi),
                        right: cr.right - scale_px(4, dpi),
                        bottom: cr.top + scale_px(4, dpi) + menu_sz,
                    },
                ));
                sx += card_w + gap;
            }
            add_shortcut_rect = RECT {
                left: sx,
                top: y,
                right: sx + card_w,
                bottom: y + card_h,
            };
            y += card_h + scale_px(26, dpi);
        }

        // Frequent sites
        let mut frequent_cards = Vec::new();
        let mut frequent_hide_rects = Vec::new();
        if cfg.show_frequent && !frequent.is_empty() {
            let card_w = scale_px(150, dpi);
            let card_h = scale_px(38, dpi);
            let gap = scale_px(10, dpi);
            let count = frequent.len().min(4);
            let total_w = count as i32 * card_w + (count.saturating_sub(1)) as i32 * gap;
            let mut fx = cx - total_w / 2;
            let hide_sz = scale_px(18, dpi);
            for (url, title) in frequent.iter().take(count) {
                let label = if title.is_empty() { url } else { title };
                let fr = RECT {
                    left: fx,
                    top: y,
                    right: fx + card_w,
                    bottom: y + card_h,
                };
                frequent_cards.push((label.to_string(), url.to_string(), fr));
                frequent_hide_rects.push((
                    url.to_string(),
                    RECT {
                        left: fr.right - hide_sz - scale_px(4, dpi),
                        top: fr.top + (card_h - hide_sz) / 2,
                        right: fr.right - scale_px(4, dpi),
                        bottom: fr.top + (card_h + hide_sz) / 2,
                    },
                ));
                fx += card_w + gap;
            }
        }

        let cust_w = scale_px(116, dpi);
        let cust_h = scale_px(32, dpi);
        let customize_rect = RECT {
            left: area.right - cust_w - scale_px(20, dpi),
            top: area.bottom - cust_h - scale_px(20, dpi),
            right: area.right - scale_px(20, dpi),
            bottom: area.bottom - scale_px(20, dpi),
        };
        let undo_w = scale_px(250, dpi);
        let undo_rect = RECT {
            left: cx - undo_w / 2,
            top: area.bottom - cust_h - scale_px(20, dpi),
            right: cx + undo_w / 2,
            bottom: area.bottom - scale_px(20, dpi),
        };
        let _ = h;

        Self {
            area,
            brand_rect,
            search_box,
            ws_pills,
            shortcut_cards,
            shortcut_menu_rects,
            add_shortcut_rect,
            frequent_cards,
            frequent_hide_rects,
            customize_rect,
            undo_rect,
        }
    }

    pub fn shortcut_index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.shortcut_cards
            .iter()
            .position(|(_, _, r)| pt_in_rect(*r, x, y))
    }

    pub fn frequent_index_at(&self, x: i32, y: i32) -> Option<usize> {
        self.frequent_cards
            .iter()
            .position(|(_, _, r)| pt_in_rect(*r, x, y))
    }

    pub fn hit_test(&self, x: i32, y: i32) -> NewTabHit {
        if !pt_in_rect(self.area, x, y) {
            return NewTabHit::None;
        }
        if pt_in_rect(self.customize_rect, x, y) {
            return NewTabHit::Customize;
        }
        if pt_in_rect(self.undo_rect, x, y) {
            return NewTabHit::UndoRemove;
        }
        if pt_in_rect(self.search_box, x, y) {
            return NewTabHit::FocusSearch;
        }
        if self.add_shortcut_rect.right > self.add_shortcut_rect.left
            && pt_in_rect(self.add_shortcut_rect, x, y)
        {
            return NewTabHit::AddShortcut;
        }
        for (id, r) in &self.ws_pills {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::SwitchWorkspace(*id);
            }
        }
        for (idx, mr) in &self.shortcut_menu_rects {
            if pt_in_rect(*mr, x, y) {
                return NewTabHit::ShortcutMenu(*idx);
            }
        }
        for (_, url, r) in &self.shortcut_cards {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::OpenUrl(url.clone());
            }
        }
        for (url, hr) in &self.frequent_hide_rects {
            if pt_in_rect(*hr, x, y) {
                return NewTabHit::HideFrequent(url.clone());
            }
        }
        for (_, url, r) in &self.frequent_cards {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::OpenUrl(url.clone());
            }
        }
        NewTabHit::None
    }
}

#[allow(clippy::too_many_arguments)]
#[allow(dead_code)]
pub unsafe fn paint_new_tab(
    hdc: HDC,
    layout: &NewTabLayout,
    cfg: &NewTabConfig,
    workspaces: &[Workspace],
    active_ws: WorkspaceId,
    wallpaper: Option<(HBITMAP, i32, i32)>,
    palette: &ThemePalette,
    font: HFONT,
    dpi: u32,
) {
    let prev = SelectObject(hdc, font);
    SetBkMode(hdc, TRANSPARENT);

    let bg = cfg
        .background_rgb
        .map(rgb_to_colorref)
        .unwrap_or(palette.tab_active_bg);
    fill_solid(hdc, layout.area, bg);

    if let Some((bmp, bw, bh)) = wallpaper {
        let mem = CreateCompatibleDC(hdc);
        let old = SelectObject(mem, bmp);
        let _ = StretchBlt(
            hdc,
            layout.area.left,
            layout.area.top,
            layout.area.right - layout.area.left,
            layout.area.bottom - layout.area.top,
            mem,
            0,
            0,
            bw,
            bh,
            SRCCOPY,
        );
        SelectObject(mem, old);
        let _ = DeleteDC(mem);
    }

    if cfg.show_clock {
        let st = windows::Win32::System::SystemInformation::GetLocalTime();
        let clock = format!(
            "{:02}:{:02}  —  {}",
            st.wHour,
            st.wMinute,
            crate::core::branding::BRANDING.display_name
        );
        let clock_rect = RECT {
            left: layout.area.left,
            top: layout.area.top + scale_px(48, dpi),
            right: layout.area.right,
            bottom: layout.area.top + scale_px(96, dpi),
        };
        draw_text_aligned(
            hdc,
            &clock,
            clock_rect,
            palette.text_primary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE,
        );
    }

    // Search prompt pill
    draw_round_box(
        hdc,
        layout.search_box,
        scale_px(10, dpi),
        palette.omnibox_bg,
        palette.omnibox_border,
    );
    let prompt_rect = RECT {
        left: layout.search_box.left + scale_px(16, dpi),
        top: layout.search_box.top,
        right: layout.search_box.right - scale_px(16, dpi),
        bottom: layout.search_box.bottom,
    };
    draw_text_aligned(
        hdc,
        "Search the web or enter URL (Ctrl+L)...",
        prompt_rect,
        palette.text_muted,
        DT_LEFT | DT_VCENTER | DT_SINGLELINE,
    );

    // Workspace pills
    for (ws_id, r) in &layout.ws_pills {
        if let Some(ws) = workspaces.iter().find(|w| w.id == *ws_id) {
            let active = *ws_id == active_ws;
            let fill = if active {
                rgb_to_colorref(ws.color_rgb)
            } else {
                palette.omnibox_bg
            };
            let fg = if active {
                0x00FFFFFF
            } else {
                palette.text_primary
            };
            draw_round_box(hdc, *r, scale_px(6, dpi), fill, palette.omnibox_border);
            let label = format!("{} {}", ws.icon, ws.name);
            draw_text_aligned(
                hdc,
                &label,
                *r,
                fg,
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
            );
        }
    }

    // Shortcut cards
    for (title, _, r) in &layout.shortcut_cards {
        draw_round_box(
            hdc,
            *r,
            scale_px(8, dpi),
            palette.omnibox_bg,
            palette.omnibox_border,
        );
        draw_text_aligned(
            hdc,
            title,
            *r,
            palette.text_primary,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    // Frequent sites
    for (title, _, r) in &layout.frequent_cards {
        draw_round_box(
            hdc,
            *r,
            scale_px(6, dpi),
            palette.tab_hover_bg,
            palette.omnibox_border,
        );
        let text_r = RECT {
            left: r.left + scale_px(8, dpi),
            top: r.top,
            right: r.right - scale_px(8, dpi),
            bottom: r.bottom,
        };
        draw_text_aligned(
            hdc,
            title,
            text_r,
            palette.text_muted,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
        );
    }

    SelectObject(hdc, prev);
}

#[allow(clippy::too_many_arguments)]
pub unsafe fn paint_new_tab_d2d(
    d2d: &mut D2dRenderer,
    layout: &NewTabLayout,
    dpi: u32,
    cfg: &NewTabConfig,
    workspaces: &[Workspace],
    active_ws: WorkspaceId,
    palette: &ThemePalette,
    clock_str: &str,
    wallpapers: &mut WallpaperCache,
    is_private: bool,
    search_engine_label: &str,
    motion: &MotionState,
    now: std::time::Instant,
    hovered_shortcut: Option<usize>,
    hovered_frequent: Option<usize>,
    undo_banner: Option<&str>,
) {
    let dpi_s = (dpi as f32 / 96.0).max(1.0);
    let ent = motion.ntp_entrance_t.value_at(now);
    let hover_t = motion.ntp_hover_t.value_at(now);
    let stagger = |start: f32, span: f32| -> f32 {
        let p = ((ent - start) / span).clamp(0.0, 1.0);
        1.0 - (1.0 - p).powi(3)
    };
    let t_brand = stagger(0.0, 0.55);
    let t_search = stagger(0.10, 0.55);
    let t_cards = stagger(0.22, 0.60);
    let t_freq = stagger(0.35, 0.65);
    let slide_brand = ((1.0 - t_brand) * 14.0 * dpi_s) as i32;
    let slide_y = ((1.0 - t_search) * 16.0 * dpi_s) as i32;
    let slide_cards = ((1.0 - t_cards) * 20.0 * dpi_s) as i32;
    let slide_freq = ((1.0 - t_freq) * 22.0 * dpi_s) as i32;

    if let Some(bg_rgb) = cfg.background_rgb.filter(|_| !is_private) {
        d2d.fill_rect(layout.area, rgb_to_colorref(bg_rgb), 1.0);
    } else {
        let (top_c, bot_c) = palette.ntp_gradient(if is_private {
            crate::core::theme::NewTabStyle::Default
        } else {
            cfg.style
        });
        d2d.fill_linear_gradient_rect(layout.area, top_c, bot_c);
    }

    if !is_private {
        if let Some((key, bgra, bw, bh)) =
            wallpapers.get_or_load_bgra_with_blur(cfg.wallpaper_path.as_deref(), cfg.wallpaper_blur)
        {
            d2d.draw_bgra_bitmap(key, bw, bh, bgra, layout.area, 1.0);
            if cfg.wallpaper_dim > 0.01 {
                d2d.fill_rect(
                    layout.area,
                    rgb_to_colorref(0x000000),
                    cfg.wallpaper_dim.clamp(0.0, 0.85),
                );
            }
        } else {
            // Subtle ambient focal stage when using solid/gradient canvas
            let halo_w =
                scale_px(760, dpi).min((layout.area.right - layout.area.left) - scale_px(32, dpi));
            let halo_h = scale_px(360, dpi);
            let hcx = (layout.area.left + layout.area.right) / 2;
            let hcy = layout.search_box.top + scale_px(40, dpi);
            d2d.fill_rounded_rect(
                RECT {
                    left: hcx - halo_w / 2,
                    top: (hcy - halo_h / 2).max(layout.area.top + scale_px(16, dpi)),
                    right: hcx + halo_w / 2,
                    bottom: hcy + halo_h / 2,
                },
                32.0 * dpi_s,
                palette.accent,
                0.045 * t_brand,
            );
        }
    }

    let ent = t_brand;
    let slide_y = slide_brand;

    if (cfg.show_brand || is_private) && layout.brand_rect.right > layout.brand_rect.left {
        if is_private {
            let br = RECT {
                left: layout.brand_rect.left,
                top: layout.brand_rect.top + slide_y,
                right: layout.brand_rect.right,
                bottom: layout.brand_rect.bottom + slide_y,
            };
            d2d.fill_rounded_rect(br, 10.0 * dpi_s, palette.accent, 0.18 * ent);
            d2d.draw_icon(VectorIcon::Shield, br, palette.accent, ent, dpi_s);
        } else {
            let cx = (layout.area.left + layout.area.right) / 2;
            let avail_w = layout.area.right - layout.area.left;
            if avail_w < scale_px(420, dpi) {
                let br = RECT {
                    left: layout.brand_rect.left,
                    top: layout.brand_rect.top + slide_y,
                    right: layout.brand_rect.right,
                    bottom: layout.brand_rect.bottom + slide_y,
                };
                d2d.draw_brand_image(
                    if palette.is_dark {
                        crate::ui::d2d::BrandImage::Symbol
                    } else {
                        crate::ui::d2d::BrandImage::SymbolLight
                    },
                    br,
                    ent,
                );
            } else {
                let wm_h = scale_px(50, dpi);
                let wm_w = scale_px(180, dpi);
                let wr = RECT {
                    left: cx - wm_w / 2,
                    top: layout.brand_rect.top + slide_y - scale_px(4, dpi),
                    right: cx + wm_w / 2,
                    bottom: layout.brand_rect.top + slide_y - scale_px(4, dpi) + wm_h,
                };
                d2d.draw_brand_image(
                    if palette.is_dark {
                        crate::ui::d2d::BrandImage::WordmarkDark
                    } else {
                        crate::ui::d2d::BrandImage::WordmarkLight
                    },
                    wr,
                    ent,
                );
            }
        }
    }

    if is_private {
        let heading_top = if layout.brand_rect.right > layout.brand_rect.left {
            layout.brand_rect.bottom + scale_px(6, dpi) + slide_y
        } else {
            layout.area.top + scale_px(44, dpi) + slide_y
        };
        let heading_r = RECT {
            left: layout.area.left,
            top: heading_top,
            right: layout.area.right,
            bottom: heading_top + scale_px(42, dpi),
        };
        d2d.draw_text_scaled(
            "Private Browsing",
            heading_r,
            palette.text_primary,
            ent,
            TextStyle::Title,
            TextAlign::Center,
            dpi_s,
        );
    } else if cfg.show_clock {
        let clock_top = if cfg.show_brand {
            layout.brand_rect.bottom + scale_px(6, dpi) + slide_y
        } else {
            layout.area.top + scale_px(44, dpi) + slide_y
        };
        let clock_r = RECT {
            left: layout.area.left,
            top: clock_top,
            right: layout.area.right,
            bottom: clock_top + scale_px(52, dpi),
        };
        d2d.draw_text_scaled(
            clock_str,
            clock_r,
            palette.text_primary,
            ent,
            TextStyle::Clock,
            TextAlign::Center,
            dpi_s,
        );
    }

    let sb = RECT {
        left: layout.search_box.left,
        top: layout.search_box.top + ((1.0 - t_search) * 16.0 * dpi_s) as i32,
        right: layout.search_box.right,
        bottom: layout.search_box.bottom + ((1.0 - t_search) * 16.0 * dpi_s) as i32,
    };
    d2d.fill_rounded_rect(sb, 23.0 * dpi_s, palette.surface_elevated, 0.96 * t_search);
    d2d.stroke_rounded_rect(sb, 23.0 * dpi_s, palette.omnibox_border, t_search, 1.0);
    let icon_r = RECT {
        left: sb.left + scale_px(14, dpi),
        top: sb.top,
        right: sb.left + scale_px(36, dpi),
        bottom: sb.bottom,
    };
    d2d.draw_icon(VectorIcon::Search, icon_r, palette.text_muted, ent, dpi_s);
    let prompt_r = RECT {
        left: icon_r.right + scale_px(8, dpi),
        top: sb.top,
        right: sb.right - scale_px(18, dpi),
        bottom: sb.bottom,
    };
    let search_prompt = if is_private {
        format!("Private search with {search_engine_label} or enter web address...")
    } else {
        format!("Search with {search_engine_label} or enter address...")
    };
    d2d.draw_text_scaled(
        &search_prompt,
        prompt_r,
        palette.text_muted,
        ent,
        TextStyle::Body,
        TextAlign::Left,
        dpi_s,
    );

    if is_private {
        let info_w = (sb.right - sb.left).max(scale_px(240, dpi));
        let info_w_dp = ((info_w * 96) / dpi.max(96) as i32).max(240);
        let est_lines = ((125 * 7) / (info_w_dp - 28).max(160) + 1).clamp(2, 5);
        let info_h = scale_px(20 + est_lines * 18, dpi);
        let info_r = RECT {
            left: sb.left,
            top: sb.bottom + scale_px(14, dpi),
            right: sb.left + info_w,
            bottom: sb.bottom + scale_px(14, dpi) + info_h,
        };
        d2d.fill_rounded_rect(info_r, 10.0 * dpi_s, palette.card_bg, 0.88 * ent);
        d2d.stroke_rounded_rect(info_r, 10.0 * dpi_s, palette.border_subtle, 0.85 * ent, 1.0);
        let pad_in = scale_px(14, dpi);
        d2d.draw_text_wrapped(
            "History, cookies, and site data are cleared when Private windows close. Your network or sites can still see activity.",
            RECT {
                left: info_r.left + pad_in,
                top: info_r.top + scale_px(10, dpi),
                right: info_r.right - pad_in,
                bottom: info_r.bottom - scale_px(10, dpi),
            },
            palette.text_muted,
            ent,
            TextStyle::Caption,
            TextAlign::Left,
            dpi_s,
        );
    }

    if !is_private {
        for (ws_id, r) in &layout.ws_pills {
            if let Some(ws) = workspaces.iter().find(|w| w.id == *ws_id) {
                let active = *ws_id == active_ws;
                let wr = RECT {
                    left: r.left,
                    top: r.top + slide_y,
                    right: r.right,
                    bottom: r.bottom + slide_y,
                };
                let bg = if active {
                    rgb_to_colorref(ws.color_rgb)
                } else {
                    palette.surface_elevated
                };
                d2d.fill_rounded_rect(wr, 14.0 * dpi_s, bg, ent);
                d2d.draw_text_scaled(
                    &format!("{} {}", ws.icon, ws.name),
                    wr,
                    if active {
                        0x00FFFFFF
                    } else {
                        palette.text_primary
                    },
                    ent,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            }
        }
    }

    for (idx, (title, _, r)) in layout.shortcut_cards.iter().enumerate() {
        let is_hovered = hovered_shortcut == Some(idx);
        let lift = if is_hovered {
            (hover_t * 3.0 * dpi_s).round() as i32
        } else {
            0
        };
        let cr = RECT {
            left: r.left,
            top: r.top + slide_cards - lift,
            right: r.right,
            bottom: r.bottom + slide_cards - lift,
        };
        let bg = if is_hovered {
            palette.surface_elevated
        } else {
            palette.card_bg
        };
        let border = if is_hovered {
            palette.accent
        } else {
            palette.border_subtle
        };
        d2d.fill_rounded_rect(
            cr,
            12.0 * dpi_s,
            bg,
            if is_hovered { 0.99 } else { 0.95 } * t_cards,
        );
        d2d.stroke_rounded_rect(cr, 12.0 * dpi_s, border, 0.9 * t_cards, 1.0);

        let badge_sz = scale_px(32, dpi);
        let bx = cr.left + ((cr.right - cr.left) - badge_sz) / 2;
        let by = cr.top + scale_px(9, dpi);
        let badge = RECT {
            left: bx,
            top: by,
            right: bx + badge_sz,
            bottom: by + badge_sz,
        };
        d2d.fill_rounded_rect(
            badge,
            (badge_sz as f32) * 0.5,
            palette.accent,
            if is_hovered { 0.24 } else { 0.14 } * t_cards,
        );
        d2d.stroke_rounded_rect(
            badge,
            (badge_sz as f32) * 0.5,
            palette.accent,
            0.35 * t_cards,
            1.0,
        );
        let mono = title
            .chars()
            .next()
            .unwrap_or('V')
            .to_ascii_uppercase()
            .to_string();
        d2d.draw_text_scaled(
            &mono,
            badge,
            palette.text_primary,
            t_cards,
            TextStyle::BodySemiBold,
            TextAlign::Center,
            dpi_s,
        );

        if is_hovered {
            if let Some((_, mr)) = layout.shortcut_menu_rects.get(idx) {
                let mrr = RECT {
                    left: mr.left,
                    top: mr.top + slide_y,
                    right: mr.right,
                    bottom: mr.bottom + slide_y,
                };
                d2d.fill_rounded_rect(mrr, 5.0 * dpi_s, palette.surface_subtle, 0.95 * ent);
                d2d.draw_text_scaled(
                    "...",
                    mrr,
                    palette.text_primary,
                    ent,
                    TextStyle::Caption,
                    TextAlign::Center,
                    dpi_s,
                );
            }
        }

        let lbl_r = RECT {
            left: cr.left + scale_px(6, dpi),
            top: badge.bottom + scale_px(4, dpi),
            right: cr.right - scale_px(6, dpi),
            bottom: cr.bottom - scale_px(6, dpi),
        };
        d2d.draw_text_scaled(
            title,
            lbl_r,
            palette.text_primary,
            ent,
            TextStyle::Caption,
            TextAlign::Center,
            dpi_s,
        );
    }

    if layout.add_shortcut_rect.right > layout.add_shortcut_rect.left {
        let ar = RECT {
            left: layout.add_shortcut_rect.left,
            top: layout.add_shortcut_rect.top + slide_y,
            right: layout.add_shortcut_rect.right,
            bottom: layout.add_shortcut_rect.bottom + slide_y,
        };
        d2d.fill_rounded_rect(ar, 10.0 * dpi_s, palette.surface_subtle, 0.85 * ent);
        d2d.stroke_rounded_rect(ar, 10.0 * dpi_s, palette.border_subtle, 0.8 * ent, 1.0);
        let ic_r = RECT {
            left: ar.left,
            top: ar.top + scale_px(10, dpi),
            right: ar.right,
            bottom: ar.top + scale_px(42, dpi),
        };
        d2d.draw_icon(VectorIcon::Plus, ic_r, palette.text_muted, ent, dpi_s);
        d2d.draw_text_scaled(
            "Add",
            RECT {
                left: ar.left,
                top: ic_r.bottom,
                right: ar.right,
                bottom: ar.bottom - scale_px(6, dpi),
            },
            palette.text_muted,
            ent,
            TextStyle::Caption,
            TextAlign::Center,
            dpi_s,
        );
    }

    if !is_private {
        for (idx, (title, _, r)) in layout.frequent_cards.iter().enumerate() {
            let is_hov = hovered_frequent == Some(idx);
            let lift = if is_hov {
                (hover_t * 2.0 * dpi_s).round() as i32
            } else {
                0
            };
            let fr = RECT {
                left: r.left,
                top: r.top + slide_freq - lift,
                right: r.right,
                bottom: r.bottom + slide_freq - lift,
            };
            d2d.fill_rounded_rect(
                fr,
                10.0 * dpi_s,
                palette.surface_elevated,
                if is_hov { 0.98 } else { 0.88 } * t_freq,
            );
            d2d.stroke_rounded_rect(
                fr,
                10.0 * dpi_s,
                if is_hov {
                    palette.accent
                } else {
                    palette.omnibox_border
                },
                0.75 * t_freq,
                1.0,
            );
            d2d.draw_text_scaled(
                title,
                RECT {
                    left: fr.left + scale_px(10, dpi),
                    top: fr.top,
                    right: fr.right - scale_px(if is_hov { 24 } else { 10 }, dpi),
                    bottom: fr.bottom,
                },
                palette.text_primary,
                0.9 * ent,
                TextStyle::Caption,
                TextAlign::Center,
                dpi_s,
            );
            if is_hov {
                if let Some((_, hr)) = layout.frequent_hide_rects.get(idx) {
                    let hrr = RECT {
                        left: hr.left,
                        top: hr.top + slide_y,
                        right: hr.right,
                        bottom: hr.bottom + slide_y,
                    };
                    d2d.draw_text_scaled(
                        "x",
                        hrr,
                        palette.text_muted,
                        ent,
                        TextStyle::Caption,
                        TextAlign::Center,
                        dpi_s,
                    );
                }
            }
        }
    }

    if let Some(msg) = undo_banner {
        d2d.fill_rounded_rect(
            layout.undo_rect,
            16.0 * dpi_s,
            palette.surface_elevated,
            0.96,
        );
        d2d.stroke_rounded_rect(layout.undo_rect, 16.0 * dpi_s, palette.accent, 0.85, 1.0);
        d2d.draw_text_scaled(
            msg,
            layout.undo_rect,
            palette.text_primary,
            1.0,
            TextStyle::Caption,
            TextAlign::Center,
            dpi_s,
        );
    }

    // Discreet Customize Studio pill
    d2d.fill_rounded_rect(
        layout.customize_rect,
        16.0 * dpi_s,
        palette.surface_elevated,
        0.92,
    );
    d2d.stroke_rounded_rect(
        layout.customize_rect,
        16.0 * dpi_s,
        palette.omnibox_border,
        0.85,
        1.0,
    );
    d2d.draw_text_scaled(
        "Customize",
        layout.customize_rect,
        palette.text_primary,
        1.0,
        TextStyle::Caption,
        TextAlign::Center,
        dpi_s,
    );
}
