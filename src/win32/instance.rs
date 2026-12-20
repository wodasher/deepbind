//! Single instance: a named mutex; a second start brings the running window
//! to the front and exits.

use super::wide;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowW, SetForegroundWindow, ShowWindow, SW_RESTORE, SW_SHOW,
};

pub const WINDOW_TITLE: &str = "Deepbind";

/// Passed to the new executable after an update: it waits for the old
/// instance to close instead of activating it.
pub const AFTER_UPDATE_ARG: &str = "--after-update";

pub struct InstanceGuard(HANDLE);

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        // SAFETY: handle owned by this guard.
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

/// `Some(guard)` if this is the only instance; otherwise activates the
/// existing window and returns `None`. With `wait`, first gives a closing
/// instance up to 10 s to exit.
pub fn acquire(wait: bool) -> Option<InstanceGuard> {
    if wait {
        for _ in 0..100 {
            if let Some(g) = try_acquire(false) {
                return Some(g);
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    try_acquire(true)
}

fn try_acquire(activate: bool) -> Option<InstanceGuard> {
    let name = wide("Local\\Deepbind.SingleInstance.v1");
    // SAFETY: plain Win32 calls; the name buffer outlives the call.
    unsafe {
        let handle = CreateMutexW(None, false, PCWSTR(name.as_ptr())).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            if !activate {
                return None;
            }
            let title = wide(WINDOW_TITLE);
            if let Ok(h) = FindWindowW(PCWSTR::null(), PCWSTR(title.as_ptr())) {
                let _ = ShowWindow(h, SW_SHOW);
                let _ = ShowWindow(h, SW_RESTORE);
                let _ = SetForegroundWindow(h);
            }
            return None;
        }
        Some(InstanceGuard(handle))
    }
}
