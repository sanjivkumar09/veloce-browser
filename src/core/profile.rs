use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfileInfo {
    pub id: String,
    pub name: String,
    pub icon: String,
    pub color_rgb: u32,
    #[serde(default)]
    pub source_key: Option<String>,
}

impl Default for ProfileInfo {
    fn default() -> Self {
        Self {
            id: "default".to_string(),
            name: "Default".to_string(),
            icon: "◉".to_string(),
            color_rgb: 0x2563EB,
            source_key: None,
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
            source_key: None,
        };
        self.profiles.push(info.clone());
        info
    }

    pub fn rename(&mut self, id: &str, new_name: String) -> bool {
        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
            p.name = new_name;
            return true;
        }
        false
    }

    pub fn update_profile(&mut self, id: &str, name: String, icon: String, color_rgb: u32) -> bool {
        if let Some(p) = self.profiles.iter_mut().find(|p| p.id == id) {
            if !name.trim().is_empty() {
                p.name = name.trim().to_string();
            }
            if !icon.trim().is_empty() {
                p.icon = icon;
            }
            p.color_rgb = color_rgb;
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
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("portable.flag").exists() {
                    return dir.join("UserData").join("Profiles");
                }
            }
        }
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(crate::core::branding::BRANDING.data_dir_name)
            .join("Profiles")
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
        let database_path = root_dir.join(crate::core::branding::BRANDING.database_filename);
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

    pub fn ephemeral_guest() -> Self {
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let root_dir =
            std::env::temp_dir().join(format!("veloce_guest_{}_{stamp}", std::process::id()));
        Self {
            name: "Guest".to_string(),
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
        if self.is_private {
            let marker = self.root_dir.join(".veloce_private_marker.json");
            let payload = format!(
                "{{\"pid\":{},\"creation_100ns\":{}}}",
                std::process::id(),
                current_process_creation_100ns()
            );
            let _ = std::fs::write(marker, payload);
        }
        Ok(())
    }

    pub fn cleanup_private_dir(&self) {
        if self.is_private {
            let _ = std::fs::remove_dir_all(&self.root_dir);
        }
    }

    /// Sweeps abandoned `veloce_private_<pid>_*` temp directories only when ownership marker matches
    /// and the owning process is dead or its PID was reused.
    pub fn sweep_abandoned_private_dirs() {
        let tmp = std::env::temp_dir();
        let Ok(entries) = std::fs::read_dir(&tmp) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let name = entry.file_name();
            let s = name.to_string_lossy();
            if !s.starts_with("veloce_private_") {
                continue;
            }
            let marker_path = path.join(".veloce_private_marker.json");
            let Ok(raw) = std::fs::read_to_string(&marker_path) else {
                // Never delete directories lacking our ownership marker.
                continue;
            };
            let Ok(val) = serde_json::from_str::<serde_json::Value>(&raw) else {
                continue;
            };
            let Some(pid) = val.get("pid").and_then(|v| v.as_u64()).map(|v| v as u32) else {
                continue;
            };
            let marker_ctime = val
                .get("creation_100ns")
                .and_then(|v| v.as_u64())
                .unwrap_or(0);
            if pid == std::process::id() {
                continue;
            }
            let same_live_process = process_creation_100ns(pid)
                .map(|ct| marker_ctime == 0 || ct == marker_ctime)
                .unwrap_or(false);
            if !same_live_process {
                let _ = std::fs::remove_dir_all(&path);
            }
        }
    }
}

#[cfg(windows)]
fn current_process_creation_100ns() -> u64 {
    process_creation_100ns(std::process::id()).unwrap_or(0)
}

#[cfg(not(windows))]
fn current_process_creation_100ns() -> u64 {
    0
}

#[cfg(windows)]
fn process_creation_100ns(pid: u32) -> Option<u64> {
    use windows::Win32::Foundation::{CloseHandle, FILETIME, STILL_ACTIVE};
    use windows::Win32::System::Threading::{
        GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut code = 0u32;
        let alive = GetExitCodeProcess(handle, &mut code).is_ok() && code == STILL_ACTIVE.0 as u32;
        if !alive {
            let _ = CloseHandle(handle);
            return None;
        }
        let mut c = FILETIME::default();
        let mut e = FILETIME::default();
        let mut k = FILETIME::default();
        let mut u = FILETIME::default();
        let res = if GetProcessTimes(handle, &mut c, &mut e, &mut k, &mut u).is_ok() {
            Some(((c.dwHighDateTime as u64) << 32) | (c.dwLowDateTime as u64))
        } else {
            Some(0)
        };
        let _ = CloseHandle(handle);
        res
    }
}

#[cfg(not(windows))]
fn process_creation_100ns(_pid: u32) -> Option<u64> {
    None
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
        assert!(priv_p.root_dir.join(".veloce_private_marker.json").exists());
        priv_p.cleanup_private_dir();
        assert!(!priv_p.root_dir.exists());
    }

    #[test]
    fn sweep_ignores_unmarked_directories() {
        let unmarked = std::env::temp_dir().join("veloce_private_999999_unmarked");
        let _ = std::fs::create_dir_all(&unmarked);
        ProfilePaths::sweep_abandoned_private_dirs();
        assert!(unmarked.exists());
        let _ = std::fs::remove_dir_all(&unmarked);
    }
}
