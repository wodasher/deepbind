//! Translates between kernel key codes (positions on the keyboard) and
//! [`Key`], whose letters and punctuation follow the keyboard layout as on
//! Windows: on a French keyboard the key at the US "Q" position is `A`.
//!
//! The layout is read from the X server (XWayland mirrors the one of the
//! Wayland desktop). Without a usable layout the US one applies.

use super::x11::X;
use crate::input::Key;
use std::sync::{Arc, OnceLock, RwLock};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::ConnectionExt;

/// (key code, virtual key) of keys that do not depend on the layout. The
/// first entry of a virtual key is the one used for output.
const FIXED: &[(u16, u8)] = &[
    (1, 0x1B),   // Esc
    (14, 0x08),  // Backspace
    (15, 0x09),  // Tab
    (28, 0x0D),  // Enter
    (96, 0x0D),  // Num Enter
    (29, 0xA2),  // left Ctrl
    (97, 0xA3),  // right Ctrl
    (42, 0xA0),  // left Shift
    (54, 0xA1),  // right Shift
    (56, 0xA4),  // left Alt
    (100, 0xA5), // right Alt
    (57, 0x20),  // Space
    (58, 0x14),  // Caps Lock
    (2, 0x31),
    (3, 0x32),
    (4, 0x33),
    (5, 0x34),
    (6, 0x35),
    (7, 0x36),
    (8, 0x37),
    (9, 0x38),
    (10, 0x39),
    (11, 0x30),
    (59, 0x70), // F1
    (60, 0x71),
    (61, 0x72),
    (62, 0x73),
    (63, 0x74),
    (64, 0x75),
    (65, 0x76),
    (66, 0x77),
    (67, 0x78),
    (68, 0x79),
    (87, 0x7A),
    (88, 0x7B),  // F12
    (183, 0x7C), // F13
    (184, 0x7D),
    (185, 0x7E),
    (186, 0x7F),
    (187, 0x80),
    (188, 0x81),
    (189, 0x82),
    (190, 0x83),
    (191, 0x84),
    (192, 0x85),
    (193, 0x86),
    (194, 0x87), // F24
    (82, 0x60),  // Num 0
    (79, 0x61),
    (80, 0x62),
    (81, 0x63),
    (75, 0x64),
    (76, 0x65),
    (77, 0x66),
    (71, 0x67),
    (72, 0x68),
    (73, 0x69),
    (55, 0x6A), // Num *
    (78, 0x6B),
    (74, 0x6D),
    (83, 0x6E),
    (98, 0x6F),
    (105, 0x25), // arrows
    (103, 0x26),
    (106, 0x27),
    (108, 0x28),
    (110, 0x2D), // Insert
    (111, 0x2E),
    (102, 0x24), // Home
    (107, 0x23),
    (104, 0x21),
    (109, 0x22),
];

/// Keys whose meaning depends on the layout: (key code, US character, US
/// virtual key).
const LAYOUT: &[(u16, char, u8)] = &[
    (16, 'q', 0x51),
    (17, 'w', 0x57),
    (18, 'e', 0x45),
    (19, 'r', 0x52),
    (20, 't', 0x54),
    (21, 'y', 0x59),
    (22, 'u', 0x55),
    (23, 'i', 0x49),
    (24, 'o', 0x4F),
    (25, 'p', 0x50),
    (30, 'a', 0x41),
    (31, 's', 0x53),
    (32, 'd', 0x44),
    (33, 'f', 0x46),
    (34, 'g', 0x47),
    (35, 'h', 0x48),
    (36, 'j', 0x4A),
    (37, 'k', 0x4B),
    (38, 'l', 0x4C),
    (44, 'z', 0x5A),
    (45, 'x', 0x58),
    (46, 'c', 0x43),
    (47, 'v', 0x56),
    (48, 'b', 0x42),
    (49, 'n', 0x4E),
    (50, 'm', 0x4D),
    (12, '-', 0xBD),
    (13, '=', 0xBB),
    (26, '[', 0xDB),
    (27, ']', 0xDD),
    (39, ';', 0xBA),
    (40, '\'', 0xDE),
    (41, '`', 0xC0),
    (43, '\\', 0xDC),
    (51, ',', 0xBC),
    (52, '.', 0xBE),
    (53, '/', 0xBF),
    (86, '<', 0xE2),
];

const CODES: usize = 256;

pub struct Keymap {
    vk: [u8; CODES],
    code: [u16; 256],
    /// Character each layout-dependent key types without Shift.
    chars: Vec<(u8, char)>,
}

fn is_oem(vk: u8) -> bool {
    vk >= 0xBA
}

impl Keymap {
    /// `typed` = character a key code types without modifiers.
    fn new(typed: impl Fn(u16) -> Option<char>) -> Keymap {
        let mut typed: Vec<Option<char>> = LAYOUT.iter().map(|(c, ..)| typed(*c)).collect();
        let latin = |c: &Option<char>| c.is_some_and(|c| c.is_ascii_lowercase());
        if typed.iter().filter(|c| latin(c)).count() < 20 {
            // No layout, or one without Latin letters (e.g. Russian).
            typed = LAYOUT.iter().map(|(_, c, _)| Some(*c)).collect();
        }
        let mut vks: Vec<u8> = vec![0; LAYOUT.len()];
        // Letters and the characters of the US keyboard first…
        for (i, c) in typed.iter().enumerate() {
            let known = match c {
                Some(c) if c.is_ascii_lowercase() => Some(c.to_ascii_uppercase() as u8),
                Some(c) => LAYOUT.iter().find(|l| l.1 == *c).map(|l| l.2),
                None => None,
            };
            if let Some(vk) = known.filter(|vk| !vks.contains(vk)) {
                vks[i] = vk;
            }
        }
        // …then the other keys (ç, ´, º …): the punctuation key at that
        // position on a US keyboard, or any one that is still free.
        for i in 0..vks.len() {
            if vks[i] != 0 || typed[i].is_none() {
                continue;
            }
            let free = |vk: &u8| is_oem(*vk) && !vks.contains(vk);
            let all = LAYOUT.iter().map(|l| l.2);
            if let Some(vk) = std::iter::once(LAYOUT[i].2).chain(all).find(free) {
                vks[i] = vk;
            }
        }
        let mut map = Keymap {
            vk: [0; CODES],
            code: [0; 256],
            chars: Vec::new(),
        };
        let layout = LAYOUT.iter().zip(&vks).map(|(l, vk)| (l.0, *vk));
        for (code, vk) in FIXED.iter().copied().chain(layout) {
            if vk != 0 {
                map.vk[code as usize] = vk;
                if map.code[vk as usize] == 0 {
                    map.code[vk as usize] = code;
                }
            }
        }
        for (vk, c) in vks.iter().zip(&typed) {
            if let (true, Some(c)) = (*vk != 0, c) {
                map.chars.push((*vk, *c));
            }
        }
        map
    }

    fn read() -> Option<Keymap> {
        let x = X::connect().ok()?;
        let setup = x.conn.setup();
        let (min, max) = (setup.min_keycode, setup.max_keycode);
        let r = x
            .conn
            .get_keyboard_mapping(min, max - min + 1)
            .ok()?
            .reply()
            .ok()?;
        let per = r.keysyms_per_keycode as usize;
        Some(Keymap::new(|code| {
            // X key codes are the kernel's plus 8.
            let i = (code as usize + 8).checked_sub(min as usize)?;
            keysym_char(*r.keysyms.get(i * per)?)
        }))
    }

    pub fn key(&self, code: u16) -> Option<Key> {
        let vk = *self.vk.get(code as usize)?;
        Key::from_vk(vk as u32).filter(|_| vk != 0)
    }

    pub fn code(&self, key: Key) -> Option<u16> {
        Some(self.code[key.vk() as usize]).filter(|c| *c != 0)
    }
}

fn keysym_char(sym: u32) -> Option<char> {
    // Dead keys, shown with the character they put on a letter.
    const DEAD: &[(u32, char)] = &[
        (0xFE50, '`'),
        (0xFE51, '´'),
        (0xFE52, '^'),
        (0xFE53, '~'),
        (0xFE54, '¯'),
        (0xFE55, '˘'),
        (0xFE56, '˙'),
        (0xFE57, '¨'),
        (0xFE58, '°'),
        (0xFE59, '˝'),
        (0xFE5A, 'ˇ'),
        (0xFE5B, '¸'),
        (0xFE5C, '˛'),
    ];
    match sym {
        0x20..=0x7E | 0xA0..=0xFF => char::from_u32(sym),
        0x0100_0100..=0x0110_FFFF => char::from_u32(sym - 0x0100_0000),
        _ => DEAD.iter().find(|d| d.0 == sym).map(|d| d.1),
    }
}

fn slot() -> &'static RwLock<Arc<Keymap>> {
    static MAP: OnceLock<RwLock<Arc<Keymap>>> = OnceLock::new();
    MAP.get_or_init(|| RwLock::new(Arc::new(Keymap::read().unwrap_or(Keymap::new(|_| None)))))
}

/// The current layout.
pub fn current() -> Arc<Keymap> {
    slot().read().unwrap_or_else(|p| p.into_inner()).clone()
}

/// Reads the layout again (it changed).
pub fn reload() {
    if let Some(m) = Keymap::read() {
        *slot().write().unwrap_or_else(|p| p.into_inner()) = Arc::new(m);
    }
}

/// Virtual-key code of the key at `scan_code` in the current keyboard
/// layout. PC scan codes of the main block equal the kernel's key codes.
pub fn vk_for_scan_code(scan_code: u16) -> Option<u8> {
    current().key(scan_code).map(Key::vk)
}

/// Virtual-key code of the key that types `c` without Shift, Ctrl or Alt
/// in the current keyboard layout.
pub fn vk_for_char(c: char) -> Option<u8> {
    let found = current().chars.iter().find(|(_, t)| *t == c).map(|f| f.0);
    found
}

/// Layout-specific labels for punctuation keys, e.g. "Ç" on a Portuguese
/// keyboard, installed into [`crate::input`].
pub fn install_keyboard_labels() {
    let labels = current()
        .chars
        .iter()
        .filter(|(vk, _)| is_oem(*vk))
        .map(|(vk, c)| (*vk, c.to_uppercase().collect()))
        .collect();
    crate::input::install_key_labels(labels);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn typed(layout: &'static [(u16, char)]) -> Keymap {
        Keymap::new(|code| {
            let own = layout.iter().find(|l| l.0 == code).map(|l| l.1);
            own.or_else(|| LAYOUT.iter().find(|l| l.0 == code).map(|l| l.1))
        })
    }

    #[test]
    fn every_supported_key_can_be_read_and_sent() {
        let m = Keymap::new(|_| None);
        for key in Key::all() {
            let code = m.code(key).unwrap_or_else(|| panic!("{}", key.id()));
            assert_eq!(m.key(code), Some(key));
        }
        assert_eq!(m.key(96), Key::from_vk(0x0D), "Num Enter is Enter");
        assert_eq!(m.key(116), None, "the power button is not a key");
        assert_eq!(m.key(0x110), None);
    }

    #[test]
    fn letters_follow_the_layout() {
        let fr = typed(&[
            (16, 'a'),
            (17, 'z'),
            (30, 'q'),
            (44, 'w'),
            (39, 'm'),
            (50, ','),
            (51, ';'),
            (52, ':'),
            (53, '!'),
        ]);
        assert_eq!(fr.key(16), Key::from_vk(0x41));
        assert_eq!(fr.code(Key::Q), Some(30));
        assert_eq!(fr.key(2), Key::from_vk(0x31), "digit row stays digits");
    }

    #[test]
    fn every_layout_key_gets_its_own_virtual_key() {
        // Portuguese: ç º ´ ~ « + ' and < beside the letters.
        let pt = typed(&[
            (12, '\''),
            (13, '«'),
            (26, '+'),
            (27, '´'),
            (39, 'ç'),
            (40, 'º'),
            (41, '\\'),
            (43, '~'),
            (53, '-'),
        ]);
        let mut seen: Vec<u8> = LAYOUT
            .iter()
            .map(|l| pt.key(l.0).expect("mapped").vk())
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert_eq!(seen.len(), LAYOUT.len());
        assert_eq!(pt.key(39).map(Key::vk), Some(0xBA));
    }

    #[test]
    fn non_latin_layouts_use_the_us_positions() {
        let ru = Keymap::new(|code| (code == 16).then_some('й'));
        assert_eq!(ru.key(16), Some(Key::Q));
    }

    #[test]
    fn keysyms_become_characters() {
        assert_eq!(keysym_char(0x71), Some('q'));
        assert_eq!(keysym_char(0xE7), Some('ç'));
        assert_eq!(keysym_char(0xFE53), Some('~'));
        assert_eq!(keysym_char(0x0100_0439), Some('й'));
        assert_eq!(keysym_char(0xFF0D), None);
    }
}
