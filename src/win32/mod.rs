//! Windows integration: low-level hooks and `SendInput` (runtime), window
//! enumeration, notification-area icon, file dialogs and small helpers.
//!
//! Only documented public APIs are used. Deepbind never opens a handle to
//! another process, never reads or writes another process's memory and
//! never injects code.

pub mod dialogs;
pub mod http;
pub mod instance;
pub mod output;
pub mod runtime;
pub mod tray;
pub mod window_list;

use windows::Win32::Foundation::HWND;

/// NUL-terminated UTF-16 copy of `s`.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// String from a (possibly NUL-terminated) UTF-16 buffer.
pub fn from_wide(buf: &[u16]) -> String {
    let n = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut core::ffi::c_void)
}

pub fn hwnd_id(h: HWND) -> isize {
    h.0 as isize
}

/// Copies `s` into a fixed UTF-16 buffer, truncating and NUL-terminating.
pub fn copy_wide(dst: &mut [u16], s: &str) {
    let mut n = 0;
    for (i, c) in s
        .encode_utf16()
        .take(dst.len().saturating_sub(1))
        .enumerate()
    {
        dst[i] = c;
        n = i + 1;
    }
    if n < dst.len() {
        dst[n] = 0;
    }
}

/// Virtual-key code of the key at `scan_code` in the current keyboard
/// layout (e.g. the key next to L is "Ç" on a Portuguese keyboard).
pub fn vk_for_scan_code(scan_code: u16) -> Option<u8> {
    use windows::Win32::UI::Input::KeyboardAndMouse::{MapVirtualKeyW, MAPVK_VSC_TO_VK};
    // SAFETY: plain Win32 query.
    let vk = unsafe { MapVirtualKeyW(scan_code as u32, MAPVK_VSC_TO_VK) };
    u8::try_from(vk).ok().filter(|v| *v != 0)
}

/// Virtual-key code of the key that types `c` without Shift, Ctrl or Alt
/// in the current keyboard layout.
pub fn vk_for_char(c: char) -> Option<u8> {
    use windows::Win32::UI::Input::KeyboardAndMouse::VkKeyScanW;
    let mut buf = [0u16; 2];
    let [unit] = c.encode_utf16(&mut buf) else {
        return None;
    };
    // SAFETY: plain Win32 query.
    let r = unsafe { VkKeyScanW(*unit) };
    if r == -1 {
        return None;
    }
    let [vk, shift_state] = (r as u16).to_le_bytes();
    (shift_state == 0 && vk != 0).then_some(vk)
}

/// Layout-specific labels for punctuation keys, e.g. "´" on a Portuguese
/// keyboard, installed into [`crate::input`].
pub fn install_keyboard_labels() {
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyNameTextW, MapVirtualKeyW, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
    };
    let mut labels = Vec::new();
    for vk in [
        0xBAu32, 0xBB, 0xBC, 0xBD, 0xBE, 0xBF, 0xC0, 0xDB, 0xDC, 0xDD, 0xDE, 0xE2,
    ] {
        // SAFETY: plain Win32 calls with a valid output buffer.
        unsafe {
            // The character the key types without Shift (the high bit marks
            // dead keys such as ´ or ~), e.g. "Ç" rather than its key name.
            let ch = MapVirtualKeyW(vk, MAPVK_VK_TO_CHAR) & 0x7FFF_FFFF;
            if let Some(c) = char::from_u32(ch).filter(|c| !c.is_control() && !c.is_whitespace()) {
                labels.push((vk as u8, c.to_uppercase().collect()));
                continue;
            }
            let sc = MapVirtualKeyW(vk, MAPVK_VK_TO_VSC);
            if sc == 0 {
                continue;
            }
            let mut buf = [0u16; 32];
            let n = GetKeyNameTextW((sc << 16) as i32, &mut buf);
            if n > 0 {
                labels.push((vk as u8, from_wide(&buf[..n as usize])));
            }
        }
    }
    crate::input::install_key_labels(labels);
}
