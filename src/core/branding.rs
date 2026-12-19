/// Centralized branding configuration.
///
/// Keeps the existing Veloce identity, data directory names, internal URL scheme,
/// and profile paths temporarily for backward compatibility until a final name
/// is provided by the owner.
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

    pub fn tool_window_title(&self, tool_name: &str) -> String {
        format!("{} {tool_name}", self.display_name)
    }
}
