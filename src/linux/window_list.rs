//! Lists top-level windows for the game-window picker, from the window
//! manager's own list (X11 and XWayland windows).

use super::x11;
use crate::engine::{TargetWindow, WinId};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowInfo {
    pub hwnd: WinId,
    pub pid: u32,
    pub title: String,
    pub class: String,
    pub is_roblox: bool,
}

impl WindowInfo {
    pub fn target(&self) -> TargetWindow {
        TargetWindow {
            hwnd: self.hwnd,
            pid: self.pid,
            title: self.title.clone(),
        }
    }
}

/// Roblox runs on Linux in Sober (`org.vinegarhq.Sober`); a Windows player
/// under Wine keeps its executable name as the class.
pub fn looks_like_roblox(title: &str, class: &str) -> bool {
    let class = class.to_lowercase();
    title.trim() == "Roblox"
        || class == "sober"
        || class.ends_with(".sober")
        || class.starts_with("robloxplayer")
}

/// Open windows. Roblox windows first; other windows only when `all` is
/// set. Deepbind's own windows are never listed.
pub fn list(all: bool) -> Vec<WindowInfo> {
    let own = std::process::id();
    let mut out: Vec<WindowInfo> = x11::windows()
        .into_iter()
        .map(|w| WindowInfo {
            hwnd: w.id as WinId,
            pid: w.pid,
            is_roblox: looks_like_roblox(&w.title, &w.class),
            title: if w.title.is_empty() {
                w.class.clone()
            } else {
                w.title
            },
            class: w.class,
        })
        .filter(|w| w.pid != own && !w.title.is_empty() && (all || w.is_roblox))
        .collect();
    out.sort_by_key(|w| (!w.is_roblox, w.title.to_lowercase()));
    out
}

#[cfg(test)]
mod tests {
    use super::looks_like_roblox;

    #[test]
    fn roblox_windows_are_recognised() {
        assert!(looks_like_roblox("Roblox", ""));
        assert!(looks_like_roblox("Sober", "org.vinegarhq.Sober"));
        assert!(looks_like_roblox("", "sober"));
        assert!(looks_like_roblox("x", "robloxplayerbeta.exe"));
        assert!(!looks_like_roblox("Roblox - Mozilla Firefox", "firefox"));
        assert!(!looks_like_roblox("notes on sober living", "gedit"));
    }
}
