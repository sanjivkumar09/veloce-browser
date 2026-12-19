use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};
use url::Url;

use crate::core::tab::{TabId, TabLifecycleState, TabRecord};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum PerformanceProfile {
    UltraSaver,
    #[default]
    Balanced,
    Performance,
}

impl PerformanceProfile {
    pub const ALL: [PerformanceProfile; 3] = [
        PerformanceProfile::UltraSaver,
        PerformanceProfile::Balanced,
        PerformanceProfile::Performance,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::UltraSaver => "Ultra Saver",
            Self::Balanced => "Balanced",
            Self::Performance => "Performance",
        }
    }

    pub fn default_sleep_seconds(self) -> u64 {
        match self {
            Self::UltraSaver => 30,
            Self::Balanced => 300,
            Self::Performance => 1200,
        }
    }

    pub fn default_discard_after_sleep_seconds(self) -> u64 {
        match self {
            Self::UltraSaver => 180,
            Self::Balanced => 1800,
            Self::Performance => 7200,
        }
    }

    #[allow(dead_code)]
    pub fn allows_preloading(self) -> bool {
        match self {
            Self::UltraSaver => false,
            Self::Balanced | Self::Performance => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemoryPressureLevel {
    Normal,
    Elevated,
    Critical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SystemMemoryStatus {
    pub load_percent: u32,
    pub available_phys_mb: u64,
    pub total_phys_mb: u64,
    pub pressure: MemoryPressureLevel,
}

impl Default for SystemMemoryStatus {
    fn default() -> Self {
        Self {
            load_percent: 0,
            available_phys_mb: 0,
            total_phys_mb: 0,
            pressure: MemoryPressureLevel::Normal,
        }
    }
}

#[cfg(windows)]
pub fn query_system_memory() -> SystemMemoryStatus {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};

    let mut stat = MEMORYSTATUSEX {
        dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    if unsafe { GlobalMemoryStatusEx(&mut stat) }.is_err() {
        return SystemMemoryStatus::default();
    }
    let avail_mb = stat.ullAvailPhys / (1024 * 1024);
    let total_mb = stat.ullTotalPhys / (1024 * 1024);
    let load = stat.dwMemoryLoad;
    let pressure = if load >= 88 || avail_mb < 512 {
        MemoryPressureLevel::Critical
    } else if load >= 75 || avail_mb < 1536 {
        MemoryPressureLevel::Elevated
    } else {
        MemoryPressureLevel::Normal
    };
    SystemMemoryStatus {
        load_percent: load,
        available_phys_mb: avail_mb,
        total_phys_mb: total_mb,
        pressure,
    }
}

#[cfg(not(windows))]
pub fn query_system_memory() -> SystemMemoryStatus {
    SystemMemoryStatus::default()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtectionReason {
    ActiveTab,
    Loading,
    PlayingAudio,
    ActiveDownload,
    MediaCaptureOrCall,
    UnsavedInput,
    AuthOrPaymentFlow,
    UserKeepAwake,
    SiteExclusion,
    Crashed,
    UnloadedOrClosed,
    RetryLimitReached,
}

impl ProtectionReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::ActiveTab => "Active tab",
            Self::Loading => "Page loading",
            Self::PlayingAudio => "Playing audio/media",
            Self::ActiveDownload => "Active download",
            Self::MediaCaptureOrCall => "Call/capture active",
            Self::UnsavedInput => "Unsaved form input",
            Self::AuthOrPaymentFlow => "Auth/payment flow",
            Self::UserKeepAwake => "Pinned Keep Awake",
            Self::SiteExclusion => "Site excluded",
            Self::Crashed => "Renderer crashed",
            Self::UnloadedOrClosed => "Not loaded",
            Self::RetryLimitReached => "Suspend retry limit",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabResourceAction {
    KeepRunning(Option<ProtectionReason>),
    Suspend,
    Discard,
}

const MAX_SUSPEND_RETRIES: u8 = 3;

pub struct ResourceManager {
    protected_tabs: HashSet<TabId>,
    suspend_retries: HashMap<TabId, u8>,
    last_eval_ms: u64,
}

impl Default for ResourceManager {
    fn default() -> Self {
        Self::new()
    }
}

impl ResourceManager {
    pub fn new() -> Self {
        Self {
            protected_tabs: HashSet::new(),
            suspend_retries: HashMap::new(),
            last_eval_ms: 0,
        }
    }

    pub fn toggle_keep_awake(&mut self, id: TabId) -> bool {
        if self.protected_tabs.contains(&id) {
            self.protected_tabs.remove(&id);
            false
        } else {
            self.protected_tabs.insert(id);
            true
        }
    }

    #[allow(dead_code)]
    pub fn is_keep_awake(&self, id: TabId) -> bool {
        self.protected_tabs.contains(&id)
    }

    pub fn remove_tab(&mut self, id: TabId) {
        self.protected_tabs.remove(&id);
        self.suspend_retries.remove(&id);
    }

    pub fn record_suspend_attempt(&mut self, id: TabId, succeeded: bool) {
        if succeeded {
            self.suspend_retries.remove(&id);
        } else {
            let count = self.suspend_retries.entry(id).or_insert(0);
            *count = count.saturating_add(1);
        }
    }

    /// Adaptive sampling interval: 2s under elevated/critical memory pressure, 5s normally.
    pub fn should_evaluate(&mut self, now_ms: u64, pressure: MemoryPressureLevel) -> bool {
        let interval = match pressure {
            MemoryPressureLevel::Normal => 5_000,
            MemoryPressureLevel::Elevated | MemoryPressureLevel::Critical => 2_000,
        };
        if now_ms.saturating_sub(self.last_eval_ms) >= interval {
            self.last_eval_ms = now_ms;
            true
        } else {
            false
        }
    }

    pub fn protection_reason(
        &self,
        tab: &TabRecord,
        exclusions: &[String],
    ) -> Option<ProtectionReason> {
        if tab.state == TabLifecycleState::Active {
            return Some(ProtectionReason::ActiveTab);
        }
        if matches!(
            tab.state,
            TabLifecycleState::Unloaded
                | TabLifecycleState::Discarded
                | TabLifecycleState::Closed
                | TabLifecycleState::Restoring
        ) {
            return Some(ProtectionReason::UnloadedOrClosed);
        }
        if tab.is_crashed {
            return Some(ProtectionReason::Crashed);
        }
        if tab.is_loading {
            return Some(ProtectionReason::Loading);
        }
        if self.protected_tabs.contains(&tab.id) || tab.user_protected {
            return Some(ProtectionReason::UserKeepAwake);
        }
        if tab.is_audible {
            return Some(ProtectionReason::PlayingAudio);
        }
        if tab.active_downloads > 0 {
            return Some(ProtectionReason::ActiveDownload);
        }
        if tab.has_active_call_or_capture {
            return Some(ProtectionReason::MediaCaptureOrCall);
        }
        if tab.has_unsaved_input {
            return Some(ProtectionReason::UnsavedInput);
        }
        if is_sensitive_auth_or_payment_url(&tab.url) {
            return Some(ProtectionReason::AuthOrPaymentFlow);
        }
        if is_url_excluded(&tab.url, exclusions) {
            return Some(ProtectionReason::SiteExclusion);
        }
        if self.suspend_retries.get(&tab.id).copied().unwrap_or(0) >= MAX_SUSPEND_RETRIES {
            return Some(ProtectionReason::RetryLimitReached);
        }
        None
    }

    #[allow(clippy::too_many_arguments)]
    pub fn evaluate_tab(
        &self,
        tab: &TabRecord,
        now_ms: u64,
        profile: PerformanceProfile,
        sleep_override_secs: Option<u64>,
        auto_discard: bool,
        pressure: MemoryPressureLevel,
        exclusions: &[String],
    ) -> TabResourceAction {
        if let Some(reason) = self.protection_reason(tab, exclusions) {
            return TabResourceAction::KeepRunning(Some(reason));
        }

        let base_sleep_ms = sleep_override_secs
            .unwrap_or_else(|| profile.default_sleep_seconds())
            .saturating_mul(1000);
        let effective_sleep_ms = match pressure {
            MemoryPressureLevel::Normal => base_sleep_ms,
            MemoryPressureLevel::Elevated => (base_sleep_ms / 2).max(15_000),
            MemoryPressureLevel::Critical => (base_sleep_ms / 4).max(10_000),
        };

        let idle_ms = now_ms.saturating_sub(tab.last_active_ms);
        match tab.state {
            TabLifecycleState::Background => {
                if idle_ms >= effective_sleep_ms {
                    TabResourceAction::Suspend
                } else {
                    TabResourceAction::KeepRunning(None)
                }
            }
            TabLifecycleState::Suspended => {
                if !auto_discard {
                    return TabResourceAction::KeepRunning(None);
                }
                let discard_ms = profile
                    .default_discard_after_sleep_seconds()
                    .saturating_mul(1000);
                let effective_discard_ms = match pressure {
                    MemoryPressureLevel::Critical => (discard_ms / 4).max(60_000),
                    MemoryPressureLevel::Elevated => (discard_ms / 2).max(120_000),
                    MemoryPressureLevel::Normal => discard_ms,
                };
                if idle_ms >= effective_discard_ms {
                    TabResourceAction::Discard
                } else {
                    TabResourceAction::KeepRunning(None)
                }
            }
            _ => TabResourceAction::KeepRunning(None),
        }
    }
}

/// Conservative heuristic for sensitive auth/checkout/payment flows that must not be discarded or slept.
pub fn is_sensitive_auth_or_payment_url(raw: &str) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    let host = url.host_str().unwrap_or("").to_ascii_lowercase();
    let path = url.path().to_ascii_lowercase();
    host.contains("checkout")
        || host.contains("accounts.google.")
        || host.contains("login.microsoftonline.")
        || host.contains("auth0.")
        || path.contains("/checkout")
        || path.contains("/payment")
        || path.contains("/oauth")
        || path.contains("/signin")
}

pub fn is_url_excluded(raw: &str, exclusions: &[String]) -> bool {
    let Ok(url) = Url::parse(raw) else {
        return false;
    };
    let Some(host) = url.host_str() else {
        return false;
    };
    let host_lower = host.to_ascii_lowercase();
    exclusions.iter().any(|pattern| {
        let p = pattern.trim().to_ascii_lowercase();
        !p.is_empty() && (host_lower == p || host_lower.ends_with(&format!(".{p}")))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_auth_and_exclusions() {
        let mut mgr = ResourceManager::new();
        let mut tab = TabRecord::new(TabId(1), "https://accounts.google.com/signin".into(), 1000);
        tab.state = TabLifecycleState::Background;
        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                900_000,
                PerformanceProfile::UltraSaver,
                None,
                false,
                MemoryPressureLevel::Critical,
                &[]
            ),
            TabResourceAction::KeepRunning(Some(ProtectionReason::AuthOrPaymentFlow))
        );

        tab.url = "https://docs.rs/tokio".into();
        let exclusions = vec!["docs.rs".to_string()];
        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                900_000,
                PerformanceProfile::UltraSaver,
                None,
                false,
                MemoryPressureLevel::Normal,
                &exclusions
            ),
            TabResourceAction::KeepRunning(Some(ProtectionReason::SiteExclusion))
        );

        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                40_000,
                PerformanceProfile::UltraSaver,
                None,
                false,
                MemoryPressureLevel::Normal,
                &[]
            ),
            TabResourceAction::Suspend
        );

        // Suspended tabs remain non-destructively suspended when auto_discard is false.
        tab.state = TabLifecycleState::Suspended;
        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                900_000,
                PerformanceProfile::UltraSaver,
                None,
                false,
                MemoryPressureLevel::Critical,
                &[]
            ),
            TabResourceAction::KeepRunning(None)
        );
        // When opt-in auto_discard is true, long-idle suspended tabs can be discarded.
        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                900_000,
                PerformanceProfile::UltraSaver,
                None,
                true,
                MemoryPressureLevel::Critical,
                &[]
            ),
            TabResourceAction::Discard
        );

        tab.state = TabLifecycleState::Background;
        mgr.record_suspend_attempt(TabId(1), false);
        mgr.record_suspend_attempt(TabId(1), false);
        mgr.record_suspend_attempt(TabId(1), false);
        assert_eq!(
            mgr.evaluate_tab(
                &tab,
                900_000,
                PerformanceProfile::UltraSaver,
                None,
                false,
                MemoryPressureLevel::Normal,
                &[]
            ),
            TabResourceAction::KeepRunning(Some(ProtectionReason::RetryLimitReached))
        );
    }
}
