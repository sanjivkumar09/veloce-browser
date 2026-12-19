use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionKind {
    Unknown,
    Microphone,
    Camera,
    Geolocation,
    Notifications,
    OtherSensors,
    ClipboardRead,
    MultipleAutomaticDownloads,
}

impl PermissionKind {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::Unknown => "Unknown",
            Self::Microphone => "Microphone",
            Self::Camera => "Camera",
            Self::Geolocation => "Location",
            Self::Notifications => "Notifications",
            Self::OtherSensors => "Sensors",
            Self::ClipboardRead => "Clipboard",
            Self::MultipleAutomaticDownloads => "Auto Downloads",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionDecision {
    DefaultPrompt,
    Allow,
    Deny,
}

impl PermissionDecision {
    #[allow(dead_code)]
    pub fn label(self) -> &'static str {
        match self {
            Self::DefaultPrompt => "Ask",
            Self::Allow => "Allow",
            Self::Deny => "Block",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionScope {
    Persistent,
    SessionOnly,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OriginPermissionRule {
    pub origin: String,
    pub kind: PermissionKind,
    pub decision: PermissionDecision,
    pub scope: PermissionScope,
}

/// Evaluates permission requests from untrusted webpages with origin-specific overrides.
#[derive(Default)]
pub struct PermissionsManager {
    persistent: HashMap<(String, PermissionKind), PermissionDecision>,
    session_only: HashMap<(String, PermissionKind), PermissionDecision>,
}

impl PermissionsManager {
    pub fn from_rules(rules: &[OriginPermissionRule]) -> Self {
        let mut mgr = Self::default();
        for r in rules {
            if r.scope == PermissionScope::Persistent {
                mgr.persistent
                    .insert((r.origin.clone(), r.kind), r.decision);
            }
        }
        mgr
    }

    #[allow(dead_code)]
    pub fn to_persistent_rules(&self) -> Vec<OriginPermissionRule> {
        self.persistent
            .iter()
            .map(|((origin, kind), &decision)| OriginPermissionRule {
                origin: origin.clone(),
                kind: *kind,
                decision,
                scope: PermissionScope::Persistent,
            })
            .collect()
    }

    #[allow(dead_code)]
    pub fn set_rule(
        &mut self,
        origin: String,
        kind: PermissionKind,
        decision: PermissionDecision,
        scope: PermissionScope,
        is_private: bool,
    ) {
        let norm = normalize_origin(&origin);
        if is_private || scope == PermissionScope::SessionOnly {
            self.session_only.insert((norm, kind), decision);
        } else {
            self.persistent.insert((norm, kind), decision);
        }
    }

    #[allow(dead_code)]
    pub fn revoke_origin(&mut self, origin: &str) {
        let norm = normalize_origin(origin);
        self.persistent.retain(|(o, _), _| o != &norm);
        self.session_only.retain(|(o, _), _| o != &norm);
    }

    pub fn clear_all(&mut self) {
        self.persistent.clear();
        self.session_only.clear();
    }

    pub fn evaluate_for_origin(
        &self,
        origin_url: &str,
        kind: PermissionKind,
        is_user_initiated: bool,
    ) -> PermissionDecision {
        let norm = normalize_origin(origin_url);
        if let Some(&d) = self.session_only.get(&(norm.clone(), kind)) {
            return d;
        }
        if let Some(&d) = self.persistent.get(&(norm, kind)) {
            return d;
        }
        Self::evaluate(kind, is_user_initiated)
    }

    pub fn evaluate(kind: PermissionKind, is_user_initiated: bool) -> PermissionDecision {
        match kind {
            PermissionKind::ClipboardRead if is_user_initiated => PermissionDecision::DefaultPrompt,
            PermissionKind::Microphone
            | PermissionKind::Camera
            | PermissionKind::Geolocation
            | PermissionKind::Notifications => PermissionDecision::DefaultPrompt,
            PermissionKind::OtherSensors | PermissionKind::MultipleAutomaticDownloads => {
                PermissionDecision::Deny
            }
            _ => PermissionDecision::Deny,
        }
    }
}

pub fn normalize_origin(raw: &str) -> String {
    if let Ok(u) = Url::parse(raw) {
        if let Some(host) = u.host_str() {
            return format!("{}://{}", u.scheme(), host.to_ascii_lowercase());
        }
    }
    raw.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn denies_background_sensors_and_bulk_downloads() {
        assert_eq!(
            PermissionsManager::evaluate(PermissionKind::MultipleAutomaticDownloads, false),
            PermissionDecision::Deny
        );
        assert_eq!(
            PermissionsManager::evaluate(PermissionKind::Camera, true),
            PermissionDecision::DefaultPrompt
        );
    }

    #[test]
    fn private_permissions_never_leak_into_persistent_rules() {
        let mut mgr = PermissionsManager::default();
        mgr.set_rule(
            "https://meet.example.com/room".into(),
            PermissionKind::Camera,
            PermissionDecision::Allow,
            PermissionScope::Persistent,
            true,
        );
        assert!(mgr.to_persistent_rules().is_empty());
        assert_eq!(
            mgr.evaluate_for_origin(
                "https://meet.example.com/other",
                PermissionKind::Camera,
                true
            ),
            PermissionDecision::Allow
        );
    }
}
