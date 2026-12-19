use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct ProfilePaths {
    #[allow(dead_code)]
    pub name: String,
    pub root_dir: PathBuf,
    pub webview_user_data_dir: PathBuf,
    pub database_path: PathBuf,
    pub crash_marker_path: PathBuf,
}

impl ProfilePaths {
    pub fn default_profile() -> Self {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        Self::for_name("default", base.join("VeloceBrowser").join("Profiles"))
    }

    pub fn for_name(name: &str, profiles_root: PathBuf) -> Self {
        let safe_name: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let root_dir = profiles_root.join(&safe_name);
        let webview_user_data_dir = root_dir.join("WebView2");
        let database_path = root_dir.join("veloce.db");
        let crash_marker_path = root_dir.join(".running.lock");
        Self {
            name: safe_name,
            root_dir,
            webview_user_data_dir,
            database_path,
            crash_marker_path,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root_dir)?;
        std::fs::create_dir_all(&self.webview_user_data_dir)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_profile_name() {
        let p = ProfilePaths::for_name("../evil/profile", PathBuf::from("C:\\Test"));
        assert_eq!(p.name, "___evil_profile");
        assert!(p.database_path.ends_with("veloce.db"));
    }
}
