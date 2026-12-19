use std::collections::{HashMap, VecDeque};

use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};

use crate::core::tab::TabId;

const MAX_FAVICONS: usize = 128;
const MAX_FAVICON_BYTES: usize = 64 * 1024;

pub struct CachedFavicon {
    pub hbitmap: HBITMAP,
    pub bgra: Vec<u8>,
    pub width: i32,
    pub height: i32,
}

impl Drop for CachedFavicon {
    fn drop(&mut self) {
        if !self.hbitmap.is_invalid() {
            unsafe {
                let _ = DeleteObject(self.hbitmap);
            }
        }
    }
}

/// Bounded LRU-eviction cache of decoded tab favicons (up to 128 entries).
pub struct FaviconCache {
    entries: HashMap<String, CachedFavicon>,
    order: VecDeque<String>,
    tab_urls: HashMap<TabId, String>,
}

impl Default for FaviconCache {
    fn default() -> Self {
        Self::new()
    }
}

impl FaviconCache {
    pub fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
            tab_urls: HashMap::new(),
        }
    }

    pub fn set_tab_favicon_uri(&mut self, tab_id: TabId, uri: String) {
        self.tab_urls.insert(tab_id, uri);
    }

    pub fn remove_tab(&mut self, tab_id: TabId) {
        self.tab_urls.remove(&tab_id);
    }

    pub fn has_uri(&self, uri: &str) -> bool {
        self.entries.contains_key(uri)
    }

    pub fn get_for_tab(&self, tab_id: TabId) -> Option<&CachedFavicon> {
        let uri = self.tab_urls.get(&tab_id)?;
        self.entries.get(uri)
    }

    pub fn get_for_domain(&self, site_url: &str) -> Option<&CachedFavicon> {
        let host = crate::core::shield::extract_host_str(site_url)?;
        let bare = host.strip_prefix("www.").unwrap_or(&host);
        self.entries.iter().find_map(|(uri, fav)| {
            let fhost = crate::core::shield::extract_host_str(uri)?;
            let fbare = fhost.strip_prefix("www.").unwrap_or(&fhost);
            if fbare == bare {
                Some(fav)
            } else {
                None
            }
        })
    }

    pub fn insert_png_bytes(&mut self, uri: String, png_bytes: &[u8]) -> bool {
        if png_bytes.is_empty() || png_bytes.len() > MAX_FAVICON_BYTES {
            return false;
        }
        if self.entries.contains_key(&uri) {
            return true;
        }
        let Some(decoded) = decode_image_to_pbgra_hbitmap(png_bytes) else {
            return false;
        };
        if self.entries.len() >= MAX_FAVICONS {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            }
        }
        self.order.push_back(uri.clone());
        self.entries.insert(uri, decoded);
        true
    }
}

#[cfg(windows)]
fn decode_image_to_pbgra_hbitmap(bytes: &[u8]) -> Option<CachedFavicon> {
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
        let stream = factory.CreateStream().ok()?;
        stream.InitializeFromMemory(bytes).ok()?;
        let decoder = factory
            .CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnLoad)
            .ok()?;
        let frame = decoder.GetFrame(0).ok()?;

        let mut width = 0u32;
        let mut height = 0u32;
        frame.GetSize(&mut width, &mut height).ok()?;
        if width == 0 || height == 0 || width > 512 || height > 512 {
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
                biWidth: width as i32,
                biHeight: -(height as i32), // top-down
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };

        let mut bits_ptr: *mut core::ffi::c_void = std::ptr::null_mut();
        let hbitmap = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits_ptr, None, 0).ok()?;
        if bits_ptr.is_null() {
            let _ = DeleteObject(hbitmap);
            return None;
        }

        let stride = width * 4;
        let buf_len = (stride * height) as usize;
        let slice = std::slice::from_raw_parts_mut(bits_ptr as *mut u8, buf_len);
        if converter
            .CopyPixels(std::ptr::null(), stride, slice)
            .is_err()
        {
            let _ = DeleteObject(hbitmap);
            return None;
        }

        Some(CachedFavicon {
            hbitmap,
            bgra: slice.to_vec(),
            width: width as i32,
            height: height as i32,
        })
    }
}

#[cfg(not(windows))]
fn decode_image_to_pbgra_hbitmap(_bytes: &[u8]) -> Option<CachedFavicon> {
    None
}
