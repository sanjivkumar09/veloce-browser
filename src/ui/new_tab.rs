use windows::Win32::Foundation::RECT;
use windows::Win32::Graphics::Gdi::{
    CreateCompatibleDC, DeleteDC, DeleteObject, SelectObject, SetBkMode, StretchBlt, DT_CENTER,
    DT_END_ELLIPSIS, DT_LEFT, DT_SINGLELINE, DT_VCENTER, HBITMAP, HDC, HFONT, SRCCOPY, TRANSPARENT,
};

use crate::core::settings::NewTabConfig;
use crate::core::theme::{rgb_to_colorref, ThemePalette};
use crate::core::workspace::{Workspace, WorkspaceId};
use crate::ui::chrome::{draw_round_box, draw_text_aligned, fill_solid, pt_in_rect, scale_px};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewTabHit {
    None,
    FocusSearch,
    OpenUrl(String),
    SwitchWorkspace(WorkspaceId),
}

#[derive(Default)]
pub struct WallpaperCache {
    loaded_path: Option<String>,
    bitmap: Option<(HBITMAP, i32, i32)>,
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
    pub fn get_or_load(&mut self, path: Option<&str>) -> Option<(HBITMAP, i32, i32)> {
        let p = path.filter(|s| !s.trim().is_empty())?;
        if self.loaded_path.as_deref() == Some(p) {
            return self.bitmap;
        }
        if let Some((old, _, _)) = self.bitmap.take() {
            if !old.is_invalid() {
                unsafe {
                    let _ = DeleteObject(old);
                }
            }
        }
        self.loaded_path = Some(p.to_string());
        self.bitmap = load_wallpaper_hbitmap(p);
        self.bitmap
    }
}

#[cfg(windows)]
fn load_wallpaper_hbitmap(path: &str) -> Option<(HBITMAP, i32, i32)> {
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
        Some((hbmp, w as i32, h as i32))
    }
}

#[cfg(not(windows))]
fn load_wallpaper_hbitmap(_path: &str) -> Option<(HBITMAP, i32, i32)> {
    None
}

#[derive(Default)]
pub struct NewTabLayout {
    pub area: RECT,
    pub search_box: RECT,
    pub ws_pills: Vec<(WorkspaceId, RECT)>,
    pub shortcut_cards: Vec<(String, String, RECT)>,
    pub frequent_cards: Vec<(String, String, RECT)>,
}

impl NewTabLayout {
    pub fn compute(
        area: RECT,
        dpi: u32,
        cfg: &NewTabConfig,
        workspaces: &[Workspace],
        frequent: &[(String, String)],
    ) -> Self {
        let w = (area.right - area.left).max(200);
        let cx = area.left + w / 2;
        let mut y = area.top + scale_px(56, dpi);

        if cfg.show_clock {
            y += scale_px(54, dpi);
        }

        let search_w = scale_px(520, dpi).min(w - scale_px(48, dpi));
        let search_h = scale_px(42, dpi);
        let search_box = RECT {
            left: cx - search_w / 2,
            top: y,
            right: cx + search_w / 2,
            bottom: y + search_h,
        };
        y += search_h + scale_px(20, dpi);

        // Workspace pills (only when multiple workspaces exist, avoiding duplication with tab strip)
        let mut ws_pills = Vec::new();
        if workspaces.len() > 1 {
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

        // Shortcut cards
        let mut shortcut_cards = Vec::new();
        if cfg.show_shortcuts && !cfg.shortcuts.is_empty() {
            let card_w = scale_px(120, dpi);
            let card_h = scale_px(54, dpi);
            let gap = scale_px(12, dpi);
            let count = cfg.shortcuts.len().min(6);
            let total_w = count as i32 * card_w + (count.saturating_sub(1)) as i32 * gap;
            let mut sx = cx - total_w / 2;
            for sc in cfg.shortcuts.iter().take(count) {
                shortcut_cards.push((
                    sc.title.clone(),
                    sc.url.clone(),
                    RECT {
                        left: sx,
                        top: y,
                        right: sx + card_w,
                        bottom: y + card_h,
                    },
                ));
                sx += card_w + gap;
            }
            y += card_h + scale_px(26, dpi);
        }

        // Frequent sites
        let mut frequent_cards = Vec::new();
        if cfg.show_frequent && !frequent.is_empty() {
            let card_w = scale_px(150, dpi);
            let card_h = scale_px(38, dpi);
            let gap = scale_px(10, dpi);
            let count = frequent.len().min(4);
            let total_w = count as i32 * card_w + (count.saturating_sub(1)) as i32 * gap;
            let mut fx = cx - total_w / 2;
            for (url, title) in frequent.iter().take(count) {
                let label = if title.is_empty() { url } else { title };
                frequent_cards.push((
                    label.to_string(),
                    url.to_string(),
                    RECT {
                        left: fx,
                        top: y,
                        right: fx + card_w,
                        bottom: y + card_h,
                    },
                ));
                fx += card_w + gap;
            }
        }

        Self {
            area,
            search_box,
            ws_pills,
            shortcut_cards,
            frequent_cards,
        }
    }

    pub fn hit_test(&self, x: i32, y: i32) -> NewTabHit {
        if !pt_in_rect(self.area, x, y) {
            return NewTabHit::None;
        }
        if pt_in_rect(self.search_box, x, y) {
            return NewTabHit::FocusSearch;
        }
        for (id, r) in &self.ws_pills {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::SwitchWorkspace(*id);
            }
        }
        for (_, url, r) in &self.shortcut_cards {
            if pt_in_rect(*r, x, y) {
                return NewTabHit::OpenUrl(url.clone());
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
        let clock = format!("{:02}:{:02}  —  Veloce", st.wHour, st.wMinute);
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
