use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileInfo {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color_rgb: u32,
}

impl Default for ProfileInfo {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Default".to_string(),
            icon: "◉".to_string(),
            color_rgb: 0x2563EB,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileRegistry {
    pub profiles: Vec<ProfileInfo>,
}

impl Default for ProfileRegistry {
    fn default() -> Self {
        Self {
            profiles: vec![ProfileInfo::default()],
        }
    }
}

impl ProfileRegistry {
    pub fn load_or_default(root: &Path) -> Self {
        let path = root.join("profiles.json");
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn save(&self, root: &Path) {
        let _ = std::fs::create_dir_all(root);
        let path = root.join("profiles.json");
        if let Ok(json) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(path, json);
        }
    }

    pub fn create(&mut self, name: String, icon: String, color_rgb: u32) -> ProfileInfo {
        let id = sanitize_profile_id(&name);
        let unique_id = if self.profiles.iter().any(|p| p.id == id) {
            format!("{id}_{}", self.profiles.len() + 1)
        } else {
            id
        };
        let info = ProfileInfo {
            id: unique_id,
            name,
            icon,
            color_rgb,
        };
        self.profiles.push(info.clone());
        info
    }

    #[allow(dead_code)]
    pub fn rename(&mut self, id: &str, new_name: String) -> bool {
        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
            p.name = new_name;
            return true;
        }
        false
    }

    pub fn delete(&mut self, id: &str) -> bool {
        if id == "default" || self.profiles.len() <= 1 {
            return false;
        }
        let before = self.profiles.len();
        self.profiles.retain(|p| p.id != id);
        self.profiles.len() < before
    }
}

pub fn sanitize_profile_id(name: &str) -> String {
    let s: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c.to_ascii_lowercase()
            } else {
                '_'
            }
        })
        .collect();
    if s.is_empty() {
        "profile".to_string()
    } else {
        s
    }
}

#[derive(Debug, Clone)]
pub struct ProfilePaths {
    pub name: String,
    pub is_private: bool,
    pub profiles_root: PathBuf,
    pub root_dir: PathBuf,
    pub webview_user_data_dir: PathBuf,
    pub database_path: PathBuf,
    pub crash_marker_path: PathBuf,
}

impl ProfilePaths {
    pub fn profiles_base_dir() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join("VeloceBrowser").join("Profiles")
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
            is_private: false,
            profiles_root,
            root_dir,
            webview_user_data_dir,
            database_path,
            crash_marker_path,
        }
    }

    pub fn ephemeral_private() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let root_dir =
            std::env::temp_dir().join(format!("veloce_private_{}_{stamp}", std::process::id()));
        Self {
            name: "Private".to_string(),
            is_private: true,
            profiles_root: Self::profiles_base_dir(),
            webview_user_data_dir: root_dir.join("WebView2"),
            database_path: root_dir.join("ephemeral.db"),
            crash_marker_path: root_dir.join(".private.lock"),
            root_dir,
        }
    }

    pub fn ensure_dirs(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.root_dir)?;
        std::fs::create_dir_all(&self.webview_user_data_dir)?;
        Ok(())
    }

    pub fn cleanup_private_dir(&self) {
        if self.is_private {
            let _ = std::fs::remove_dir_all(&self.root_dir);
        }
    }

    /// Sweeps abandoned `veloce_private_<pid>_*` temp directories whose owning PID has exited.
    pub fn sweep_abandoned_private_dirs() {
        let tmp = std::env::temp_dir();
        let Ok(entries) = std::fs::read_dir(&tmp) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if let Some(rest) = s.strip_prefix("veloce_private_") {
                if let Some((pid_str, _)) = rest.split_once('_') {
                    if let Ok(pid) = pid_str.parse::<u32>() {
                        if pid != std::process::id() && !is_process_alive(pid) {
                            let _ = std::fs::remove_dir_all(entry.path());
                        }
                    }
                }
            }
        }
    }
}

#[cfg(windows)]
fn is_process_alive(pid: u32) -> bool {
    use windows::Win32::Foundation::{CloseHandle, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let Ok(handle) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        let mut code = 0u32;
        let alive = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        let _ = CloseHandle(handle);
        alive
    }
}

#[cfg(not(windows))]
fn is_process_alive(_pid: u32) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitizes_profile_name_and_isolates_paths() {
        let p1 = ProfilePaths::for_name("../evil/profile", PathBuf::from("C:\\Test"));
        let p2 = ProfilePaths::for_name("work", PathBuf::from("C:\\Test"));
        assert_eq!(p1.name, "___evil_profile");
        assert_ne!(p1.webview_user_data_dir, p2.webview_user_data_dir);
        assert_ne!(p1.database_path, p2.database_path);
    }

    #[test]
    fn private_profile_is_ephemeral_and_isolated() {
        let priv_p = ProfilePaths::ephemeral_private();
        assert!(priv_p.is_private);
        priv_p.ensure_dirs().unwrap();
        assert!(priv_p.root_dir.exists());
        priv_p.cleanup_private_dir();
        assert!(!priv_p.root_dir.exists());
    }
}
