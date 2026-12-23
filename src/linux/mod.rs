//! Linux integration, with the same functions as `win32`: reading and
//! sending input (runtime, devices), windows through X11 or XWayland,
//! notification-area icon, file dialogs and small helpers.
//!
//! Input is read from `/dev/input` and sent through `/dev/uinput`, the
//! kernel's public input interfaces, so it works the same under X11 and
//! Wayland. Deepbind never touches another process or its memory.

pub mod devices;
pub mod dialogs;
pub mod http;
pub mod instance;
pub mod keymap;
pub mod runtime;
pub mod setup;
pub mod tray;
pub mod window_list;
pub mod x11;

pub use keymap::{install_keyboard_labels, vk_for_char, vk_for_scan_code};
