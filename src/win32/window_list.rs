//! Lists top-level windows for the game-window picker. Only window titles,
//! class names and process ids are read; no process handle is opened.

use super::{from_wide, hwnd, hwnd_id};
use crate::engine::{TargetWindow, WinId};
use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindow, IsWindowVisible, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
};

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

/// Roblox player windows use the title "Roblox" and the class
/// "WINDOWSCLIENT".
pub fn looks_like_roblox(title: &str, class: &str) -> bool {
    title.trim() == "Roblox" || class == "WINDOWSCLIENT"
}

fn info(h: HWND) -> Option<WindowInfo> {
    // SAFETY: read-only queries on a window handle from EnumWindows.
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            return None;
        }
        let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 {
            return None;
        }
        let mut title = [0u16; 256];
        let n = GetWindowTextW(h, &mut title);
        if n <= 0 {
            return None;
        }
        let mut class = [0u16; 128];
        let c = GetClassNameW(h, &mut class);
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        let title = from_wide(&title[..n as usize]);
        let class = from_wide(&class[..c.max(0) as usize]);
        Some(WindowInfo {
            hwnd: hwnd_id(h),
            pid,
            is_roblox: looks_like_roblox(&title, &class),
            title,
            class,
        })
    }
}

unsafe extern "system" fn collect(h: HWND, lparam: LPARAM) -> BOOL {
    // SAFETY: lparam is the &mut Vec passed by `list` for the duration of
    // the EnumWindows call.
    let out = unsafe { &mut *(lparam.0 as *mut Vec<WindowInfo>) };
    if let Some(i) = info(h) {
        out.push(i);
    }
    BOOL(1)
}

/// Visible top-level windows. Roblox windows first; other windows only when
/// `all` is set. Deepbind's own windows are never listed.
pub fn list(all: bool) -> Vec<WindowInfo> {
    let mut out: Vec<WindowInfo> = Vec::new();
    // SAFETY: the callback only uses the vector for the duration of the call.
    unsafe {
        let _ = EnumWindows(
            Some(collect),
            LPARAM(&mut out as *mut Vec<WindowInfo> as isize),
        );
    }
    // SAFETY: trivial query.
    let own = unsafe { GetCurrentProcessId() };
    out.retain(|w| w.pid != own && (all || w.is_roblox));
    out.sort_by_key(|w| (!w.is_roblox, w.title.to_lowercase()));
    out
}

/// Whether `target` still exists and belongs to the same process.
pub fn alive(target: &TargetWindow) -> bool {
    let h = hwnd(target.hwnd);
    // SAFETY: read-only queries; a stale handle is handled by IsWindow.
    unsafe {
        if !IsWindow(Some(h)).as_bool() {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid == target.pid
    }
}
