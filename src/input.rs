//! Input identifiers shared by triggers, game binds and sequence steps:
//! keyboard keys, mouse buttons (including XBUTTON1/XBUTTON2), modifier sets
//! and hotkeys (modifiers + one key or button).
//!
//! Everything here is platform independent. Windows virtual-key codes are
//! used as the canonical key identity because they are what the low-level
//! hooks report and what `SendInput` consumes.

use serde::{de, Deserialize, Deserializer, Serialize, Serializer};
use std::fmt;
use std::sync::OnceLock;

/// Mouse buttons supported as triggers and as sequence steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MouseButton {
    /// Mouse 1.
    Left,
    /// Mouse 2.
    Right,
    /// Mouse 3 (wheel click).
    Middle,
    /// Mouse 4 = XBUTTON1 (usually "Back").
    X1,
    /// Mouse 5 = XBUTTON2 (usually "Forward").
    X2,
}

impl MouseButton {
    pub const ALL: [MouseButton; 5] = [
        MouseButton::Left,
        MouseButton::Right,
        MouseButton::Middle,
        MouseButton::X1,
        MouseButton::X2,
    ];

    /// 0-based index (Left = 0 … X2 = 4).
    pub fn index(self) -> usize {
        self as usize
    }

    /// Stable identifier used in JSON ("Mouse1" … "Mouse5").
    pub fn id(self) -> &'static str {
        match self {
            MouseButton::Left => "Mouse1",
            MouseButton::Right => "Mouse2",
            MouseButton::Middle => "Mouse3",
            MouseButton::X1 => "Mouse4",
            MouseButton::X2 => "Mouse5",
        }
    }

    /// Human readable label ("Mouse 1" … "Mouse 5").
    pub fn label(self) -> &'static str {
        match self {
            MouseButton::Left => "Mouse 1",
            MouseButton::Right => "Mouse 2",
            MouseButton::Middle => "Mouse 3",
            MouseButton::X1 => "Mouse 4",
            MouseButton::X2 => "Mouse 5",
        }
    }

    /// Short description of the physical button.
    pub fn description(self) -> &'static str {
        match self {
            MouseButton::Left => "left button",
            MouseButton::Right => "right button",
            MouseButton::Middle => "wheel button",
            MouseButton::X1 => "side button XBUTTON1 (Back)",
            MouseButton::X2 => "side button XBUTTON2 (Forward)",
        }
    }
}

/// Set of modifier classes (left/right variants are treated as the same
/// modifier when used as part of a hotkey).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Mods(u8);

impl Mods {
    pub const NONE: Mods = Mods(0);
    pub const CTRL: Mods = Mods(1);
    pub const SHIFT: Mods = Mods(2);
    pub const ALT: Mods = Mods(4);

    pub fn bits(self) -> u8 {
        self.0
    }
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }
    pub fn contains(self, other: Mods) -> bool {
        self.0 & other.0 == other.0
    }
    pub fn union(self, other: Mods) -> Mods {
        Mods(self.0 | other.0)
    }
    pub fn without(self, other: Mods) -> Mods {
        Mods(self.0 & !other.0)
    }
    pub fn count(self) -> u32 {
        self.0.count_ones()
    }

    /// Labels in canonical order (Ctrl, Shift, Alt).
    pub fn labels(self) -> impl Iterator<Item = &'static str> {
        [
            (Mods::CTRL, "Ctrl"),
            (Mods::SHIFT, "Shift"),
            (Mods::ALT, "Alt"),
        ]
        .into_iter()
        .filter(move |(m, _)| self.contains(*m))
        .map(|(_, l)| l)
    }
}

/// A supported keyboard key, identified by its Windows virtual-key code.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Key(u8);

/// (virtual-key code, JSON id, display label)
const KEY_TABLE: &[(u8, &str, &str)] = &[
    (0x41, "A", "A"),
    (0x42, "B", "B"),
    (0x43, "C", "C"),
    (0x44, "D", "D"),
    (0x45, "E", "E"),
    (0x46, "F", "F"),
    (0x47, "G", "G"),
    (0x48, "H", "H"),
    (0x49, "I", "I"),
    (0x4A, "J", "J"),
    (0x4B, "K", "K"),
    (0x4C, "L", "L"),
    (0x4D, "M", "M"),
    (0x4E, "N", "N"),
    (0x4F, "O", "O"),
    (0x50, "P", "P"),
    (0x51, "Q", "Q"),
    (0x52, "R", "R"),
    (0x53, "S", "S"),
    (0x54, "T", "T"),
    (0x55, "U", "U"),
    (0x56, "V", "V"),
    (0x57, "W", "W"),
    (0x58, "X", "X"),
    (0x59, "Y", "Y"),
    (0x5A, "Z", "Z"),
    (0x30, "0", "0"),
    (0x31, "1", "1"),
    (0x32, "2", "2"),
    (0x33, "3", "3"),
    (0x34, "4", "4"),
    (0x35, "5", "5"),
    (0x36, "6", "6"),
    (0x37, "7", "7"),
    (0x38, "8", "8"),
    (0x39, "9", "9"),
    (0x70, "F1", "F1"),
    (0x71, "F2", "F2"),
    (0x72, "F3", "F3"),
    (0x73, "F4", "F4"),
    (0x74, "F5", "F5"),
    (0x75, "F6", "F6"),
    (0x76, "F7", "F7"),
    (0x77, "F8", "F8"),
    (0x78, "F9", "F9"),
    (0x79, "F10", "F10"),
    (0x7A, "F11", "F11"),
    (0x7B, "F12", "F12"),
    (0x7C, "F13", "F13"),
    (0x7D, "F14", "F14"),
    (0x7E, "F15", "F15"),
    (0x7F, "F16", "F16"),
    (0x80, "F17", "F17"),
    (0x81, "F18", "F18"),
    (0x82, "F19", "F19"),
    (0x83, "F20", "F20"),
    (0x84, "F21", "F21"),
    (0x85, "F22", "F22"),
    (0x86, "F23", "F23"),
    (0x87, "F24", "F24"),
    (0x60, "Numpad0", "Num 0"),
    (0x61, "Numpad1", "Num 1"),
    (0x62, "Numpad2", "Num 2"),
    (0x63, "Numpad3", "Num 3"),
    (0x64, "Numpad4", "Num 4"),
    (0x65, "Numpad5", "Num 5"),
    (0x66, "Numpad6", "Num 6"),
    (0x67, "Numpad7", "Num 7"),
    (0x68, "Numpad8", "Num 8"),
    (0x69, "Numpad9", "Num 9"),
    (0x6A, "NumpadMultiply", "Num *"),
    (0x6B, "NumpadAdd", "Num +"),
    (0x6D, "NumpadSubtract", "Num -"),
    (0x6E, "NumpadDecimal", "Num ."),
    (0x6F, "NumpadDivide", "Num /"),
    (0xA0, "LShift", "Shift"),
    (0xA1, "RShift", "Right Shift"),
    (0xA2, "LCtrl", "Ctrl"),
    (0xA3, "RCtrl", "Right Ctrl"),
    (0xA4, "LAlt", "Alt"),
    (0xA5, "RAlt", "Right Alt"),
    (0x20, "Space", "Space"),
    (0x09, "Tab", "Tab"),
    (0x0D, "Enter", "Enter"),
    (0x1B, "Escape", "Esc"),
    (0x08, "Backspace", "Backspace"),
    (0x14, "CapsLock", "Caps Lock"),
    (0x25, "Left", "Left Arrow"),
    (0x26, "Up", "Up Arrow"),
    (0x27, "Right", "Right Arrow"),
    (0x28, "Down", "Down Arrow"),
    (0x2D, "Insert", "Insert"),
    (0x2E, "Delete", "Delete"),
    (0x24, "Home", "Home"),
    (0x23, "End", "End"),
    (0x21, "PageUp", "Page Up"),
    (0x22, "PageDown", "Page Down"),
    (0xBA, "Oem1", "OEM ;"),
    (0xBB, "OemPlus", "OEM ="),
    (0xBC, "OemComma", "OEM ,"),
    (0xBD, "OemMinus", "OEM -"),
    (0xBE, "OemPeriod", "OEM ."),
    (0xBF, "Oem2", "OEM /"),
    (0xC0, "Oem3", "OEM `"),
    (0xDB, "Oem4", "OEM ["),
    (0xDC, "Oem5", "OEM \\"),
    (0xDD, "Oem6", "OEM ]"),
    (0xDE, "Oem7", "OEM '"),
    (0xE2, "Oem102", "OEM <>"),
];

/// Aliases accepted when parsing (case-insensitive).
const KEY_ALIASES: &[(&str, u8)] = &[
    ("Ctrl", 0xA2),
    ("Control", 0xA2),
    ("LControl", 0xA2),
    ("RControl", 0xA3),
    ("Shift", 0xA0),
    ("Alt", 0xA4),
    ("Esc", 0x1B),
    ("Return", 0x0D),
];

fn table_index() -> &'static [u8; 256] {
    static INDEX: OnceLock<[u8; 256]> = OnceLock::new();
    INDEX.get_or_init(|| {
        let mut idx = [0u8; 256];
        for (i, (vk, _, _)) in KEY_TABLE.iter().enumerate() {
            idx[*vk as usize] = (i + 1) as u8;
        }
        idx
    })
}

static LABEL_OVERRIDES: OnceLock<Vec<Option<String>>> = OnceLock::new();

/// Installs keyboard-layout specific labels (e.g. from `GetKeyNameTextW`)
/// for punctuation keys. Can be called once; later calls are ignored.
pub fn install_key_labels(labels: Vec<(u8, String)>) {
    let mut table = vec![None; 256];
    for (vk, label) in labels {
        let label = label.trim().to_string();
        if !label.is_empty() {
            table[vk as usize] = Some(label);
        }
    }
    let _ = LABEL_OVERRIDES.set(table);
}

impl Key {
    pub const Q: Key = Key(0x51);
    pub const E: Key = Key(0x45);
    pub const F: Key = Key(0x46);
    pub const LCTRL: Key = Key(0xA2);
    pub const RCTRL: Key = Key(0xA3);
    pub const LSHIFT: Key = Key(0xA0);
    pub const RSHIFT: Key = Key(0xA1);
    pub const LALT: Key = Key(0xA4);
    pub const RALT: Key = Key(0xA5);
    pub const ESCAPE: Key = Key(0x1B);
    pub const BACKSPACE: Key = Key(0x08);
    pub const F8: Key = Key(0x77);
    pub const F12: Key = Key(0x7B);
    pub const F24: Key = Key(0x87);
    pub const SPACE: Key = Key(0x20);
    pub const TAB: Key = Key(0x09);

    /// Converts a virtual-key code reported by Windows into a supported key.
    /// Generic modifier codes (VK_SHIFT/VK_CONTROL/VK_MENU) map to the left
    /// variant. Unsupported keys return `None`.
    pub fn from_vk(vk: u32) -> Option<Key> {
        let vk = match vk {
            0x10 => 0xA0,
            0x11 => 0xA2,
            0x12 => 0xA4,
            v => v,
        };
        if vk > 0xFF {
            return None;
        }
        if table_index()[vk as usize] == 0 {
            None
        } else {
            Some(Key(vk as u8))
        }
    }

    /// All supported keys in display order.
    pub fn all() -> impl Iterator<Item = Key> {
        KEY_TABLE.iter().map(|(vk, _, _)| Key(*vk))
    }

    pub fn vk(self) -> u8 {
        self.0
    }

    fn entry(self) -> &'static (u8, &'static str, &'static str) {
        let i = table_index()[self.0 as usize];
        debug_assert!(i != 0, "Key constructed with unsupported vk");
        &KEY_TABLE[(i.max(1) - 1) as usize]
    }

    /// Stable identifier used in JSON.
    pub fn id(self) -> &'static str {
        self.entry().1
    }

    /// Display label (layout specific for punctuation keys when available).
    pub fn label(self) -> String {
        if let Some(table) = LABEL_OVERRIDES.get() {
            if (0xBA..=0xE2).contains(&self.0) {
                if let Some(l) = &table[self.0 as usize] {
                    return format!("Key {l}");
                }
            }
        }
        self.entry().2.to_string()
    }

    /// Modifier class of this key, if it is a modifier.
    pub fn modifier(self) -> Option<Mods> {
        match self.0 {
            0xA0 | 0xA1 => Some(Mods::SHIFT),
            0xA2 | 0xA3 => Some(Mods::CTRL),
            0xA4 | 0xA5 => Some(Mods::ALT),
            _ => None,
        }
    }

    /// Whether `SendInput` must set KEYEVENTF_EXTENDEDKEY for this key.
    pub fn is_extended(self) -> bool {
        matches!(self.0, 0xA3 | 0xA5 | 0x21..=0x28 | 0x2D | 0x2E | 0x6F)
    }

    pub fn parse(s: &str) -> Option<Key> {
        let s = s.trim();
        if let Some((vk, _, _)) = KEY_TABLE
            .iter()
            .find(|(_, id, _)| id.eq_ignore_ascii_case(s))
        {
            return Some(Key(*vk));
        }
        KEY_ALIASES
            .iter()
            .find(|(alias, _)| alias.eq_ignore_ascii_case(s))
            .map(|(_, vk)| Key(*vk))
    }
}

/// A key or a mouse button.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Input {
    Key(Key),
    Mouse(MouseButton),
}

/// Number of distinct input slots (256 virtual keys + 5 mouse buttons).
pub const INPUT_SLOTS: usize = 256 + 5;

impl Input {
    pub const MOUSE1: Input = Input::Mouse(MouseButton::Left);
    pub const MOUSE2: Input = Input::Mouse(MouseButton::Right);
    pub const MOUSE3: Input = Input::Mouse(MouseButton::Middle);
    pub const MOUSE4: Input = Input::Mouse(MouseButton::X1);
    pub const MOUSE5: Input = Input::Mouse(MouseButton::X2);

    /// Dense index used for per-input state arrays.
    pub fn slot(self) -> usize {
        match self {
            Input::Key(k) => k.vk() as usize,
            Input::Mouse(b) => 256 + b.index(),
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Input::Key(k) => k.id(),
            Input::Mouse(b) => b.id(),
        }
    }

    pub fn label(self) -> String {
        match self {
            Input::Key(k) => k.label(),
            Input::Mouse(b) => b.label().to_string(),
        }
    }

    pub fn modifier(self) -> Option<Mods> {
        match self {
            Input::Key(k) => k.modifier(),
            Input::Mouse(_) => None,
        }
    }

    pub fn is_mouse(self) -> bool {
        matches!(self, Input::Mouse(_))
    }

    pub fn parse(s: &str) -> Option<Input> {
        let t = s.trim();
        for b in MouseButton::ALL {
            if b.id().eq_ignore_ascii_case(t) || b.label().eq_ignore_ascii_case(t) {
                return Some(Input::Mouse(b));
            }
        }
        Key::parse(t).map(Input::Key)
    }

    /// All supported inputs (mouse buttons first).
    pub fn all() -> impl Iterator<Item = Input> {
        MouseButton::ALL
            .into_iter()
            .map(Input::Mouse)
            .chain(Key::all().map(Input::Key))
    }
}

impl fmt::Display for Input {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

impl Serialize for Input {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.id())
    }
}

impl<'de> Deserialize<'de> for Input {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Input::parse(&s).ok_or_else(|| de::Error::custom(format!("unknown key or button \"{s}\"")))
    }
}

/// Modifiers plus one key or mouse button. A modifier key used as the main
/// input never lists its own class among the modifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Hotkey {
    mods: Mods,
    input: Input,
}

impl Hotkey {
    pub fn new(mods: Mods, input: Input) -> Hotkey {
        let mods = match input.modifier() {
            Some(own) => mods.without(own),
            None => mods,
        };
        Hotkey { mods, input }
    }

    pub fn plain(input: Input) -> Hotkey {
        Hotkey::new(Mods::NONE, input)
    }

    pub fn mods(self) -> Mods {
        self.mods
    }

    pub fn input(self) -> Input {
        self.input
    }

    /// Exact match: same input and exactly the same modifier set.
    pub fn matches_exact(self, held: Mods, input: Input) -> bool {
        self.input == input && Hotkey::new(held, input).mods == self.mods
    }

    /// Lenient match: same input and at least the required modifiers.
    pub fn matches_subset(self, held: Mods, input: Input) -> bool {
        self.input == input && Hotkey::new(held, input).mods.contains(self.mods)
    }

    /// Display label, e.g. "Shift + Mouse 4".
    pub fn label(self) -> String {
        let mut parts: Vec<String> = self.mods.labels().map(str::to_string).collect();
        parts.push(self.input.label());
        parts.join(" + ")
    }

    /// Stable identifier, e.g. "Shift+Mouse4".
    pub fn id(self) -> String {
        let mut parts: Vec<&str> = self.mods.labels().collect();
        parts.push(self.input.id());
        parts.join("+")
    }

    pub fn parse(s: &str) -> Option<Hotkey> {
        let parts: Vec<&str> = s.split('+').map(str::trim).collect();
        let (last, rest) = parts.split_last()?;
        if last.is_empty() {
            return None;
        }
        let input = Input::parse(last)?;
        let mut mods = Mods::NONE;
        for p in rest {
            let m = if p.eq_ignore_ascii_case("ctrl") || p.eq_ignore_ascii_case("control") {
                Mods::CTRL
            } else if p.eq_ignore_ascii_case("shift") {
                Mods::SHIFT
            } else if p.eq_ignore_ascii_case("alt") {
                Mods::ALT
            } else {
                return None;
            };
            mods = mods.union(m);
        }
        Some(Hotkey::new(mods, input))
    }
}

impl fmt::Display for Hotkey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.label())
    }
}

impl Serialize for Hotkey {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(&self.id())
    }
}

impl<'de> Deserialize<'de> for Hotkey {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        Hotkey::parse(&s).ok_or_else(|| de::Error::custom(format!("invalid hotkey \"{s}\"")))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_table_key_round_trips() {
        for k in Key::all() {
            assert_eq!(Key::from_vk(k.vk() as u32), Some(k));
            assert_eq!(Key::parse(k.id()), Some(k), "{}", k.id());
            let i = Input::Key(k);
            assert_eq!(Input::parse(i.id()), Some(i));
        }
        for b in MouseButton::ALL {
            assert_eq!(Input::parse(b.id()), Some(Input::Mouse(b)));
            assert_eq!(Input::parse(b.label()), Some(Input::Mouse(b)));
        }
    }

    #[test]
    fn slots_are_unique() {
        let mut seen = vec![false; INPUT_SLOTS];
        for i in Input::all() {
            assert!(!seen[i.slot()]);
            seen[i.slot()] = true;
        }
    }

    #[test]
    fn side_buttons_are_distinct() {
        assert_ne!(Input::MOUSE4, Input::MOUSE5);
        assert_eq!(Input::MOUSE4.label(), "Mouse 4");
        assert_eq!(Input::MOUSE5.label(), "Mouse 5");
        assert_eq!(Input::MOUSE4.id(), "Mouse4");
    }

    #[test]
    fn generic_modifier_vks_map_to_left_variants() {
        assert_eq!(Key::from_vk(0x10), Some(Key::LSHIFT));
        assert_eq!(Key::from_vk(0x11), Some(Key::LCTRL));
        assert_eq!(Key::from_vk(0x12), Some(Key::LALT));
        assert_eq!(Key::from_vk(0x5B), None, "Windows key is not supported");
        assert_eq!(Key::from_vk(0x1FF), None);
    }

    #[test]
    fn hotkey_parse_and_label() {
        let hk = Hotkey::parse("Shift+Mouse4").unwrap();
        assert_eq!(hk.mods(), Mods::SHIFT);
        assert_eq!(hk.input(), Input::MOUSE4);
        assert_eq!(hk.label(), "Shift + Mouse 4");
        assert_eq!(hk.id(), "Shift+Mouse4");
        assert_eq!(Hotkey::parse(&hk.id()), Some(hk));
        let ctrl = Hotkey::parse("ctrl + alt + f5").unwrap();
        assert_eq!(ctrl.label(), "Ctrl + Alt + F5");
        assert!(Hotkey::parse("Hyper+Q").is_none());
        assert!(Hotkey::parse("Shift+").is_none());
        assert!(Hotkey::parse("").is_none());
    }

    #[test]
    fn modifier_key_hotkey_drops_own_class() {
        let hk = Hotkey::new(Mods::CTRL.union(Mods::SHIFT), Input::Key(Key::LCTRL));
        assert_eq!(hk.mods(), Mods::SHIFT);
        assert_eq!(hk.label(), "Shift + Ctrl");
    }

    #[test]
    fn exact_and_subset_matching() {
        let m4 = Hotkey::plain(Input::MOUSE4);
        let sm4 = Hotkey::new(Mods::SHIFT, Input::MOUSE4);
        assert!(m4.matches_exact(Mods::NONE, Input::MOUSE4));
        assert!(!m4.matches_exact(Mods::SHIFT, Input::MOUSE4));
        assert!(sm4.matches_exact(Mods::SHIFT, Input::MOUSE4));
        assert!(!sm4.matches_exact(Mods::NONE, Input::MOUSE4));
        assert!(m4.matches_subset(Mods::SHIFT, Input::MOUSE4));
        assert!(!sm4.matches_subset(Mods::CTRL, Input::MOUSE4));
        assert!(!m4.matches_exact(Mods::NONE, Input::MOUSE5));
    }

    #[test]
    fn serde_uses_readable_ids() {
        let hk = Hotkey::new(Mods::SHIFT, Input::MOUSE4);
        let json = serde_json::to_string(&hk).unwrap();
        assert_eq!(json, "\"Shift+Mouse4\"");
        let back: Hotkey = serde_json::from_str(&json).unwrap();
        assert_eq!(back, hk);
        let err = serde_json::from_str::<Input>("\"Mouse9\"").unwrap_err();
        assert!(err.to_string().contains("Mouse9"));
    }
}
