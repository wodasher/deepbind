//! Hotkey capture ("Rebind") state machine.
//!
//! Capture is fed with *physical* input events only. It ignores every input
//! that was already held when the capture started (for example the mouse
//! button or key that activated the "Rebind" button) until that input is
//! released, then records the next physical shortcut:
//!
//! * `Combo` mode (macro triggers): modifiers + one key/button, e.g.
//!   "Shift + Mouse 4". A modifier pressed and released on its own is
//!   captured as a modifier-only hotkey.
//! * `Single` mode: the first key or button.
//! * `Picker` mode (game binds, mantra slots, keys inside sequences, used
//!   with the on-screen keyboard): the first key, Mouse 3, Mouse 4 or
//!   Mouse 5. Mouse 1 and Mouse 2 pass through so the on-screen keyboard can
//!   be clicked; those two buttons are chosen there.
//!
//! In every mode Esc (without modifiers) cancels and Backspace (without
//! modifiers) clears the binding.

use crate::input::{Hotkey, Input, Key, Mods};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureKind {
    /// Modifiers + key/button (macro triggers, global commands).
    Combo,
    /// A single key or button.
    Single,
    /// A single key or Mouse 3–5, while the on-screen keyboard is open.
    Picker,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureResult {
    Captured(Hotkey),
    Cleared,
    Cancelled,
}

/// What the caller should do with the event that was fed to the capture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptureStep {
    /// Capture continues. `block` tells whether the event must be swallowed.
    Continue { block: bool },
    /// Capture finished with `result`.
    Done { result: CaptureResult, block: bool },
}

#[derive(Clone, Debug)]
pub struct Capture {
    token: u64,
    kind: CaptureKind,
    ignore: Vec<Input>,
    pending_modifier: Option<Input>,
}

impl Capture {
    /// `held` = inputs that are physically down when the capture starts.
    pub fn new(token: u64, kind: CaptureKind, held: Vec<Input>) -> Capture {
        Capture {
            token,
            kind,
            ignore: held,
            pending_modifier: None,
        }
    }

    pub fn token(&self) -> u64 {
        self.token
    }

    pub fn kind(&self) -> CaptureKind {
        self.kind
    }

    /// Whether the capture is still waiting for inputs that were held when
    /// it started to be released.
    pub fn waiting_for_release(&self) -> bool {
        !self.ignore.is_empty()
    }

    /// Physical key/button press. `mods` = physical modifiers currently
    /// held, not counting `input` itself.
    pub fn on_down(&mut self, input: Input, mods: Mods) -> CaptureStep {
        if self.ignore.contains(&input) {
            return CaptureStep::Continue { block: false };
        }
        if mods.is_empty() && input == Input::Key(Key::ESCAPE) {
            return CaptureStep::Done {
                result: CaptureResult::Cancelled,
                block: true,
            };
        }
        if mods.is_empty() && input == Input::Key(Key::BACKSPACE) {
            return CaptureStep::Done {
                result: CaptureResult::Cleared,
                block: true,
            };
        }
        match self.kind {
            CaptureKind::Picker if input == Input::MOUSE1 || input == Input::MOUSE2 => {
                // Clicks on the on-screen keyboard.
                CaptureStep::Continue { block: false }
            }
            CaptureKind::Single | CaptureKind::Picker => CaptureStep::Done {
                result: CaptureResult::Captured(Hotkey::plain(input)),
                block: true,
            },
            CaptureKind::Combo => {
                if input.modifier().is_some() {
                    // Might be the start of a combination or a modifier-only
                    // hotkey; decided when it is released.
                    self.pending_modifier = Some(input);
                    CaptureStep::Continue { block: false }
                } else {
                    CaptureStep::Done {
                        result: CaptureResult::Captured(Hotkey::new(mods, input)),
                        block: true,
                    }
                }
            }
        }
    }

    /// Physical key/button release. `mods` = physical modifiers still held
    /// after this release.
    pub fn on_up(&mut self, input: Input, mods: Mods) -> CaptureStep {
        if let Some(pos) = self.ignore.iter().position(|i| *i == input) {
            self.ignore.swap_remove(pos);
            return CaptureStep::Continue { block: false };
        }
        if self.kind == CaptureKind::Combo && self.pending_modifier == Some(input) {
            return CaptureStep::Done {
                result: CaptureResult::Captured(Hotkey::new(mods, input)),
                block: false,
            };
        }
        CaptureStep::Continue { block: false }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn done(step: CaptureStep) -> CaptureResult {
        match step {
            CaptureStep::Done { result, .. } => result,
            CaptureStep::Continue { .. } => panic!("capture should have finished"),
        }
    }

    #[test]
    fn waits_for_release_of_the_opening_button() {
        let mut c = Capture::new(1, CaptureKind::Combo, vec![Input::MOUSE1]);
        assert!(c.waiting_for_release());
        // Release of the button that opened the editor is ignored.
        assert_eq!(
            c.on_up(Input::MOUSE1, Mods::NONE),
            CaptureStep::Continue { block: false }
        );
        assert!(!c.waiting_for_release());
        // The next physical press is captured, even Mouse 1 itself.
        assert_eq!(
            done(c.on_down(Input::MOUSE1, Mods::NONE)),
            CaptureResult::Captured(Hotkey::plain(Input::MOUSE1))
        );
    }

    #[test]
    fn captures_shift_mouse4_combination() {
        let mut c = Capture::new(7, CaptureKind::Combo, vec![]);
        let shift = Input::Key(Key::LSHIFT);
        assert_eq!(
            c.on_down(shift, Mods::NONE),
            CaptureStep::Continue { block: false }
        );
        let step = c.on_down(Input::MOUSE4, Mods::SHIFT);
        assert_eq!(
            step,
            CaptureStep::Done {
                result: CaptureResult::Captured(Hotkey::new(Mods::SHIFT, Input::MOUSE4)),
                block: true
            }
        );
    }

    #[test]
    fn modifier_alone_is_captured_on_release() {
        let mut c = Capture::new(1, CaptureKind::Combo, vec![]);
        let ctrl = Input::Key(Key::LCTRL);
        assert!(matches!(
            c.on_down(ctrl, Mods::NONE),
            CaptureStep::Continue { .. }
        ));
        assert_eq!(
            c.on_up(ctrl, Mods::NONE),
            CaptureStep::Done {
                result: CaptureResult::Captured(Hotkey::plain(ctrl)),
                block: false
            }
        );
    }

    #[test]
    fn escape_cancels_and_backspace_clears() {
        let mut c = Capture::new(1, CaptureKind::Combo, vec![]);
        assert_eq!(
            done(c.on_down(Input::Key(Key::ESCAPE), Mods::NONE)),
            CaptureResult::Cancelled
        );
        let mut c = Capture::new(1, CaptureKind::Single, vec![]);
        assert_eq!(
            done(c.on_down(Input::Key(Key::BACKSPACE), Mods::NONE)),
            CaptureResult::Cleared
        );
        // With a modifier held, Esc is just a key of the combination.
        let mut c = Capture::new(1, CaptureKind::Combo, vec![]);
        assert_eq!(
            done(c.on_down(Input::Key(Key::ESCAPE), Mods::SHIFT)),
            CaptureResult::Captured(Hotkey::new(Mods::SHIFT, Input::Key(Key::ESCAPE)))
        );
    }

    #[test]
    fn picker_lets_clicks_through_and_takes_keys_and_side_buttons() {
        let mut c = Capture::new(1, CaptureKind::Picker, vec![]);
        for click in [Input::MOUSE1, Input::MOUSE2] {
            assert_eq!(
                c.on_down(click, Mods::NONE),
                CaptureStep::Continue { block: false }
            );
            assert_eq!(
                c.on_up(click, Mods::NONE),
                CaptureStep::Continue { block: false }
            );
        }
        assert_eq!(
            done(c.on_down(Input::MOUSE4, Mods::NONE)),
            CaptureResult::Captured(Hotkey::plain(Input::MOUSE4))
        );
        let mut c = Capture::new(1, CaptureKind::Picker, vec![]);
        let z = Input::Key(Key::from_vk(0x5A).expect("Z"));
        assert_eq!(
            done(c.on_down(z, Mods::SHIFT)),
            CaptureResult::Captured(Hotkey::plain(z))
        );
    }

    #[test]
    fn single_mode_takes_modifier_keys_directly() {
        let mut c = Capture::new(1, CaptureKind::Single, vec![]);
        assert_eq!(
            done(c.on_down(Input::Key(Key::LCTRL), Mods::NONE)),
            CaptureResult::Captured(Hotkey::plain(Input::Key(Key::LCTRL)))
        );
    }
}
