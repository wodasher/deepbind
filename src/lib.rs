//! Deepbind: configurable manual PvP macros for Deepwoken on Windows.
//!
//! The library holds everything that can be tested without a window:
//! inputs and hotkeys, hotkey capture, the macro engine, profiles and
//! persistence. The Windows runtime (hooks, `SendInput`, tray) and the
//! egui interface live in `win32` and `ui`.

pub mod capture;
pub mod engine;
pub mod input;
pub mod profile;
pub mod storage;
pub mod update;
#[cfg(windows)]
pub mod ui;
#[cfg(windows)]
pub mod win32;

/// Application icon artwork and state colours.
pub mod icon {
    use crate::engine::StatusKind;

    include!("icon_art.rs");

    /// Colour used for a state (status text and notification-area icon).
    pub fn status_rgb(kind: StatusKind) -> [u8; 3] {
        match kind {
            StatusKind::Paused => [100, 116, 139],
            StatusKind::EmergencyStop => [220, 38, 38],
            StatusKind::WaitingForRoblox => [217, 119, 6],
            StatusKind::Active => [22, 163, 74],
            StatusKind::Test => [59, 130, 246],
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn icon_has_transparent_corners_and_opaque_centre() {
            let px = super::draw_icon(32, super::BRAND);
            assert_eq!(px.len(), 32 * 32 * 4);
            assert_eq!(px[3], 0, "top-left corner is transparent");
            let centre = (16 * 32 + 16) * 4;
            assert_eq!(px[centre + 3], 255);
        }
    }
}
