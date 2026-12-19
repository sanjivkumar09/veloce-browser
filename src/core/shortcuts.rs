use std::collections::HashMap;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BrowserCommand {
    NewTab,
    CloseTab,
    ReopenClosedTab,
    FocusOmnibox,
    Reload,
    NextTab,
    PrevTab,
    ToggleFullscreen,
    OpenDevTools,
    OpenTaskManager,
    ToggleSidebar,
    OpenSettings,
    Back,
    Forward,
    NewWindow,
    NewPrivateWindow,
    OpenHistory,
    OpenDownloads,
    OpenBookmarks,
    BookmarkPage,
    FindInPage,
    PrintPage,
    ZoomIn,
    ZoomOut,
    ZoomReset,
}

impl BrowserCommand {
    pub const ALL: [BrowserCommand; 25] = [
        Self::NewTab,
        Self::NewWindow,
        Self::NewPrivateWindow,
        Self::CloseTab,
        Self::ReopenClosedTab,
        Self::FocusOmnibox,
        Self::Reload,
        Self::NextTab,
        Self::PrevTab,
        Self::ToggleFullscreen,
        Self::OpenDevTools,
        Self::OpenTaskManager,
        Self::ToggleSidebar,
        Self::OpenSettings,
        Self::Back,
        Self::Forward,
        Self::OpenHistory,
        Self::OpenDownloads,
        Self::OpenBookmarks,
        Self::BookmarkPage,
        Self::FindInPage,
        Self::PrintPage,
        Self::ZoomIn,
        Self::ZoomOut,
        Self::ZoomReset,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::NewTab => "New Tab",
            Self::NewWindow => "New Window",
            Self::NewPrivateWindow => "New Private Window",
            Self::CloseTab => "Close Active Tab",
            Self::ReopenClosedTab => "Reopen Closed Tab",
            Self::FocusOmnibox => "Focus Address Bar",
            Self::Reload => "Reload Page",
            Self::NextTab => "Next Tab",
            Self::PrevTab => "Previous Tab",
            Self::ToggleFullscreen => "Toggle Fullscreen",
            Self::OpenDevTools => "Developer Tools",
            Self::OpenTaskManager => "Browser Task Manager",
            Self::ToggleSidebar => "Toggle Vertical Sidebar",
            Self::OpenSettings => "Open Settings",
            Self::Back => "Navigate Back",
            Self::Forward => "Navigate Forward",
            Self::OpenHistory => "History",
            Self::OpenDownloads => "Downloads",
            Self::OpenBookmarks => "Bookmarks Manager",
            Self::BookmarkPage => "Bookmark Current Page",
            Self::FindInPage => "Find in Page",
            Self::PrintPage => "Print Page",
            Self::ZoomIn => "Zoom In",
            Self::ZoomOut => "Zoom Out",
            Self::ZoomReset => "Reset Zoom",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct KeyBinding {
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub vk: u16,
}

impl KeyBinding {
    pub const fn new(ctrl: bool, shift: bool, alt: bool, vk: u16) -> Self {
        Self {
            ctrl,
            shift,
            alt,
            vk,
        }
    }

    #[allow(dead_code)]
    pub fn is_reserved_os_shortcut(self) -> bool {
        // Alt+F4 (0x73), Alt+Tab (0x09), Ctrl+Shift+Esc (0x1B), Alt+Space (0x20)
        (self.alt && !self.ctrl && (self.vk == 0x73 || self.vk == 0x09 || self.vk == 0x20))
            || (self.ctrl && self.shift && self.vk == 0x1B)
    }

    pub fn format_label(self) -> String {
        let mut parts = Vec::new();
        if self.ctrl {
            parts.push("Ctrl".to_string());
        }
        if self.alt {
            parts.push("Alt".to_string());
        }
        if self.shift {
            parts.push("Shift".to_string());
        }
        parts.push(vk_name(self.vk));
        parts.join("+")
    }
}

fn vk_name(vk: u16) -> String {
    match vk {
        0x09 => "Tab".to_string(),
        0x1B => "Esc".to_string(),
        0x25 => "Left".to_string(),
        0x27 => "Right".to_string(),
        0x74 => "F5".to_string(),
        0x7A => "F11".to_string(),
        0x7B => "F12".to_string(),
        0xBB => "+".to_string(),
        0xBC => ",".to_string(),
        0xBD => "-".to_string(),
        0x41..=0x5A | 0x30..=0x39 => ((vk as u8) as char).to_string(),
        _ => format!("0x{vk:02X}"),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutMap {
    bindings: HashMap<BrowserCommand, KeyBinding>,
}

impl Default for ShortcutMap {
    fn default() -> Self {
        let mut m = HashMap::new();
        m.insert(
            BrowserCommand::NewTab,
            KeyBinding::new(true, false, false, b'T' as u16),
        );
        m.insert(
            BrowserCommand::CloseTab,
            KeyBinding::new(true, false, false, b'W' as u16),
        );
        m.insert(
            BrowserCommand::ReopenClosedTab,
            KeyBinding::new(true, true, false, b'T' as u16),
        );
        m.insert(
            BrowserCommand::FocusOmnibox,
            KeyBinding::new(true, false, false, b'L' as u16),
        );
        m.insert(
            BrowserCommand::Reload,
            KeyBinding::new(true, false, false, b'R' as u16),
        );
        m.insert(
            BrowserCommand::NextTab,
            KeyBinding::new(true, false, false, 0x09),
        );
        m.insert(
            BrowserCommand::PrevTab,
            KeyBinding::new(true, true, false, 0x09),
        );
        m.insert(
            BrowserCommand::ToggleFullscreen,
            KeyBinding::new(false, false, false, 0x7A),
        );
        m.insert(
            BrowserCommand::OpenDevTools,
            KeyBinding::new(false, false, false, 0x7B),
        );
        m.insert(
            BrowserCommand::OpenTaskManager,
            KeyBinding::new(false, true, false, 0x1B),
        );
        m.insert(
            BrowserCommand::ToggleSidebar,
            KeyBinding::new(true, true, false, b'B' as u16),
        );
        m.insert(
            BrowserCommand::OpenSettings,
            KeyBinding::new(true, false, false, 0xBC),
        );
        m.insert(
            BrowserCommand::Back,
            KeyBinding::new(false, false, true, 0x25),
        );
        m.insert(
            BrowserCommand::Forward,
            KeyBinding::new(false, false, true, 0x27),
        );
        m.insert(
            BrowserCommand::NewWindow,
            KeyBinding::new(true, false, false, b'N' as u16),
        );
        m.insert(
            BrowserCommand::NewPrivateWindow,
            KeyBinding::new(true, true, false, b'N' as u16),
        );
        m.insert(
            BrowserCommand::OpenHistory,
            KeyBinding::new(true, false, false, b'H' as u16),
        );
        m.insert(
            BrowserCommand::OpenDownloads,
            KeyBinding::new(true, false, false, b'J' as u16),
        );
        m.insert(
            BrowserCommand::OpenBookmarks,
            KeyBinding::new(true, true, false, b'O' as u16),
        );
        m.insert(
            BrowserCommand::BookmarkPage,
            KeyBinding::new(true, false, false, b'D' as u16),
        );
        m.insert(
            BrowserCommand::FindInPage,
            KeyBinding::new(true, false, false, b'F' as u16),
        );
        m.insert(
            BrowserCommand::PrintPage,
            KeyBinding::new(true, false, false, b'P' as u16),
        );
        m.insert(
            BrowserCommand::ZoomIn,
            KeyBinding::new(true, false, false, 0xBB),
        );
        m.insert(
            BrowserCommand::ZoomOut,
            KeyBinding::new(true, false, false, 0xBD),
        );
        m.insert(
            BrowserCommand::ZoomReset,
            KeyBinding::new(true, false, false, b'0' as u16),
        );
        Self { bindings: m }
    }
}

impl ShortcutMap {
    pub fn get(&self, cmd: BrowserCommand) -> Option<KeyBinding> {
        self.bindings.get(&cmd).copied()
    }

    #[allow(dead_code)]
    pub fn rebind(&mut self, cmd: BrowserCommand, binding: KeyBinding) -> Result<(), String> {
        if binding.is_reserved_os_shortcut() {
            return Err("Shortcut is reserved by Windows".to_string());
        }
        if let Some((conflict, _)) = self
            .bindings
            .iter()
            .find(|(&c, &b)| c != cmd && b == binding)
        {
            return Err(format!("Conflicts with '{}'", conflict.label()));
        }
        self.bindings.insert(cmd, binding);
        Ok(())
    }

    pub fn reset_defaults(&mut self) {
        *self = Self::default();
    }

    pub fn match_key(&self, ctrl: bool, shift: bool, alt: bool, vk: u16) -> Option<BrowserCommand> {
        let probe = KeyBinding::new(ctrl, shift, alt, vk);
        // Also support built-in secondary aliases (F5, Alt+D, Ctrl+Shift+I)
        if !ctrl && !shift && !alt && vk == 0x74 {
            return Some(BrowserCommand::Reload);
        }
        if !ctrl && !shift && alt && vk == b'D' as u16 {
            return Some(BrowserCommand::FocusOmnibox);
        }
        if ctrl && shift && !alt && vk == b'I' as u16 {
            return Some(BrowserCommand::OpenDevTools);
        }
        self.bindings
            .iter()
            .find_map(|(&cmd, &b)| if b == probe { Some(cmd) } else { None })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_conflicts_and_reserved_shortcuts() {
        let mut map = ShortcutMap::default();
        assert!(map
            .rebind(
                BrowserCommand::NewTab,
                KeyBinding::new(false, false, true, 0x73)
            )
            .is_err());
        assert!(map
            .rebind(
                BrowserCommand::NewTab,
                KeyBinding::new(true, false, false, b'W' as u16)
            )
            .is_err());
        assert!(map
            .rebind(
                BrowserCommand::NewTab,
                KeyBinding::new(true, true, false, b'M' as u16)
            )
            .is_ok());
        assert_eq!(
            map.match_key(true, true, false, b'M' as u16),
            Some(BrowserCommand::NewTab)
        );
        map.reset_defaults();
        assert_eq!(
            map.match_key(true, false, false, b'T' as u16),
            Some(BrowserCommand::NewTab)
        );
    }

    #[test]
    fn ctrl_b_does_not_conflict_with_rich_text_editors() {
        let map = ShortcutMap::default();
        assert_eq!(map.match_key(true, false, false, b'B' as u16), None);
        assert_eq!(
            map.match_key(true, true, false, b'B' as u16),
            Some(BrowserCommand::ToggleSidebar)
        );
    }
}
