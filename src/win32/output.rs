//! Generated input through `SendInput`.

use crate::input::{Input, MouseButton};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, MAPVK_VK_TO_VSC_EX,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
    VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{XBUTTON1, XBUTTON2};

/// Marker stored in `dwExtraInfo` of every event Deepbind generates
/// ("DBND"). Injected events without it come from other programs.
pub const MAGIC: usize = 0x4442_4E44;

fn build(input: Input, down: bool) -> INPUT {
    match input {
        Input::Key(k) => {
            let vk = k.vk();
            // SAFETY: pure lookup in the active keyboard layout.
            let sc = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC_EX) };
            let mut flags = if down {
                KEYBD_EVENT_FLAGS(0)
            } else {
                KEYEVENTF_KEYUP
            };
            if k.is_extended() || (sc & 0xFF00) == 0xE000 {
                flags |= KEYEVENTF_EXTENDEDKEY;
            }
            INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: VIRTUAL_KEY(vk as u16),
                        wScan: (sc & 0xFF) as u16,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: MAGIC,
                    },
                },
            }
        }
        Input::Mouse(b) => {
            let (flags, data) = match (b, down) {
                (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
                (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
                (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                (MouseButton::X1, true) => (MOUSEEVENTF_XDOWN, XBUTTON1 as u32),
                (MouseButton::X1, false) => (MOUSEEVENTF_XUP, XBUTTON1 as u32),
                (MouseButton::X2, true) => (MOUSEEVENTF_XDOWN, XBUTTON2 as u32),
                (MouseButton::X2, false) => (MOUSEEVENTF_XUP, XBUTTON2 as u32),
            };
            INPUT {
                r#type: INPUT_MOUSE,
                Anonymous: INPUT_0 {
                    mi: MOUSEINPUT {
                        dx: 0,
                        dy: 0,
                        mouseData: data,
                        dwFlags: flags,
                        time: 0,
                        dwExtraInfo: MAGIC,
                    },
                },
            }
        }
    }
}

/// Sends one key or button transition. Errors carry the Windows message.
pub fn send(input: Input, down: bool) -> Result<(), String> {
    let event = build(input, down);
    // SAFETY: one fully initialised INPUT structure.
    let sent = unsafe { SendInput(&[event], std::mem::size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        let e = windows::core::Error::from_win32();
        let msg = e.message();
        Err(if msg.trim().is_empty() {
            "SendInput was blocked".to_string()
        } else {
            msg.trim().to_string()
        })
    }
}
