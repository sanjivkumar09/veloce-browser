/// Centralized branding configuration.
///
/// Keeps the existing Veloce identity, data directory names, internal URL scheme,
/// and profile paths temporarily for backward compatibility until a final name
/// is provided by the owner.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy)]
pub struct BrandingConfig {
    /// Human-facing application display name (e.g. "Veloce").
    pub display_name: &'static str,
    /// Full product name for About / installer metadata (e.g. "Veloce Browser").
    pub full_name: &'static str,
    /// Internal application identifier (e.g. "veloce-browser").
    pub app_id: &'static str,
    /// Windows AppUserModelID / class prefix.
    pub window_class_prefix: &'static str,
    /// Internal navigation URL scheme (e.g. "veloce").
    pub internal_scheme: &'static str,
    /// Data directory name under `%LOCALAPPDATA%` (preserved for backward compatibility).
    pub data_dir_name: &'static str,
    /// SQLite database filename per profile (preserved for backward compatibility).
    pub database_filename: &'static str,
    /// Application version string from Cargo package metadata.
    pub version: &'static str,
    /// Short tagline / description for About & installer metadata.
    pub description: &'static str,
    /// Publisher / author metadata.
    pub publisher: &'static str,
    /// Legacy data directory names for future non-breaking migration.
    pub legacy_data_dir_names: &'static [&'static str],
}

pub const BRANDING: BrandingConfig = BrandingConfig {
    display_name: "Veloce",
    full_name: "Veloce Browser",
    app_id: env!("CARGO_PKG_NAME"),
    window_class_prefix: "Veloce",
    internal_scheme: "veloce",
    data_dir_name: "VeloceBrowser",
    database_filename: "veloce.db",
    version: env!("CARGO_PKG_VERSION"),
    description: env!("CARGO_PKG_DESCRIPTION"),
    publisher: "Veloce Browser Contributors",
    legacy_data_dir_names: &["VeloceBrowser"],
};

impl BrandingConfig {
    pub fn internal_url(&self, host: &str) -> String {
        format!("{}://{}", self.internal_scheme, host)
    }

    pub fn window_title(&self, page_title: &str, is_private: bool) -> String {
        let base = if page_title.trim().is_empty() {
            "New Tab"
        } else {
            page_title.trim()
        };
        if is_private {
            format!("{base} — {} (Private)", self.display_name)
        } else {
            format!("{base} — {}", self.display_name)
        }
    }

    #[allow(dead_code)]
    pub fn tool_window_title(&self, tool_name: &str) -> String {
        format!("{} {tool_name}", self.display_name)
    }
}

/// Loads the embedded multi-resolution `veloce.ico` (resource ID 1) at the
/// requested pixel size.
#[cfg(windows)]
pub unsafe fn load_brand_icon(size_px: i32) -> windows::Win32::UI::WindowsAndMessaging::HICON {
    use windows::core::PCWSTR;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        LoadImageW, HICON, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED,
    };
    let Ok(hinst) = GetModuleHandleW(None) else {
        return HICON::default();
    };
    LoadImageW(
        hinst,
        PCWSTR(std::ptr::dangling::<u16>()),
        IMAGE_ICON,
        size_px.max(16),
        size_px.max(16),
        LR_DEFAULTCOLOR | LR_SHARED,
    )
    .ok()
    .map(|h| HICON(h.0))
    .unwrap_or_default()
}

/// Applies DPI-appropriate `ICON_BIG` and `ICON_SMALL` from `veloce.ico` to `hwnd`.
#[cfg(windows)]
pub unsafe fn apply_window_icons(hwnd: windows::Win32::Foundation::HWND, dpi: u32) {
    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::HiDpi::GetSystemMetricsForDpi;
    use windows::Win32::UI::WindowsAndMessaging::{
        SendMessageW, ICON_BIG, ICON_SMALL, SM_CXICON, SM_CXSMICON, WM_SETICON,
    };
    let d = dpi.max(96);
    let big_sz = GetSystemMetricsForDpi(SM_CXICON, d).max(32);
    let small_sz = GetSystemMetricsForDpi(SM_CXSMICON, d).max(16);
    let big = load_brand_icon(big_sz);
    let small = load_brand_icon(small_sz);
    if !big.is_invalid() {
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_BIG as usize),
            LPARAM(big.0 as isize),
        );
    }
    if !small.is_invalid() {
        let _ = SendMessageW(
            hwnd,
            WM_SETICON,
            WPARAM(ICON_SMALL as usize),
            LPARAM(small.0 as isize),
        );
    }
}
