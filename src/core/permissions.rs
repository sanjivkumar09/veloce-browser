#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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

#[allow(dead_code)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermissionDecision {
    DefaultPrompt,
    Allow,
    Deny,
}

/// Evaluates permission requests from untrusted webpages.
/// By default, sensitive capabilities are denied unless explicitly prompted/allowed.
pub struct PermissionsManager;

impl PermissionsManager {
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
}
