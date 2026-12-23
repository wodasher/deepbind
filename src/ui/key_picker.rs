//! On-screen keyboard for choosing one key or button (game binds, mantra
//! slots and keys used inside sequences), and keys taken straight from
//! Deepbind's window while a capture runs.
//!
//! Normally the low-level hook captures the key and swallows it, so the
//! window never receives it. If the window does receive a key press during
//! a capture, the hook did not take it, and the key is used from here.

use super::theme::{self, bold, weak};
use super::{App, CaptureTarget};
use crate::capture::{CaptureKind, CaptureResult};
use crate::engine::Level;
use crate::input::{Hotkey, Input, Key, Mods, MouseButton};
use crate::platform::{self, runtime};
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, CornerRadius, FontFamily, FontId, Rect, Sense, Stroke,
    StrokeKind, WidgetInfo, WidgetType,
};
use std::time::Duration;

/// One key cap: fixed virtual key, layout-dependent key at a scan code
/// (letters, digits, punctuation) or empty space; widths in key units.
#[derive(Clone, Copy)]
enum Cap {
    Vk(u8, f32),
    Sc(u16, f32),
    /// Fixed virtual key two rows high (ISO Enter).
    Tall(u8, f32),
    Gap(f32),
}

use Cap::{Gap, Sc, Tall, Vk};

/// Main block, ISO layout (15 units wide).
const MAIN: [&[Cap]; 6] = [
    &[
        Vk(0x1B, 1.0),
        Gap(1.0),
        Vk(0x70, 1.0),
        Vk(0x71, 1.0),
        Vk(0x72, 1.0),
        Vk(0x73, 1.0),
        Gap(0.5),
        Vk(0x74, 1.0),
        Vk(0x75, 1.0),
        Vk(0x76, 1.0),
        Vk(0x77, 1.0),
        Gap(0.5),
        Vk(0x78, 1.0),
        Vk(0x79, 1.0),
        Vk(0x7A, 1.0),
        Vk(0x7B, 1.0),
    ],
    &[
        Sc(0x29, 1.0),
        Sc(0x02, 1.0),
        Sc(0x03, 1.0),
        Sc(0x04, 1.0),
        Sc(0x05, 1.0),
        Sc(0x06, 1.0),
        Sc(0x07, 1.0),
        Sc(0x08, 1.0),
        Sc(0x09, 1.0),
        Sc(0x0A, 1.0),
        Sc(0x0B, 1.0),
        Sc(0x0C, 1.0),
        Sc(0x0D, 1.0),
        Vk(0x08, 2.0),
    ],
    &[
        Vk(0x09, 1.5),
        Sc(0x10, 1.0),
        Sc(0x11, 1.0),
        Sc(0x12, 1.0),
        Sc(0x13, 1.0),
        Sc(0x14, 1.0),
        Sc(0x15, 1.0),
        Sc(0x16, 1.0),
        Sc(0x17, 1.0),
        Sc(0x18, 1.0),
        Sc(0x19, 1.0),
        Sc(0x1A, 1.0),
        Sc(0x1B, 1.0),
        Gap(0.25),
        Tall(0x0D, 1.25),
    ],
    &[
        Vk(0x14, 1.75),
        Sc(0x1E, 1.0),
        Sc(0x1F, 1.0),
        Sc(0x20, 1.0),
        Sc(0x21, 1.0),
        Sc(0x22, 1.0),
        Sc(0x23, 1.0),
        Sc(0x24, 1.0),
        Sc(0x25, 1.0),
        Sc(0x26, 1.0),
        Sc(0x27, 1.0),
        Sc(0x28, 1.0),
        Sc(0x2B, 1.0),
    ],
    &[
        Vk(0xA0, 1.25),
        Sc(0x56, 1.0),
        Sc(0x2C, 1.0),
        Sc(0x2D, 1.0),
        Sc(0x2E, 1.0),
        Sc(0x2F, 1.0),
        Sc(0x30, 1.0),
        Sc(0x31, 1.0),
        Sc(0x32, 1.0),
        Sc(0x33, 1.0),
        Sc(0x34, 1.0),
        Sc(0x35, 1.0),
        Vk(0xA1, 2.75),
    ],
    &[
        Vk(0xA2, 1.5),
        Gap(1.0),
        Vk(0xA4, 1.5),
        Vk(0x20, 7.0),
        Vk(0xA5, 1.5),
        Gap(1.0),
        Vk(0xA3, 1.5),
    ],
];

/// Navigation cluster (3 units wide), same rows as [`MAIN`].
const NAV: [&[Cap]; 6] = [
    &[],
    &[Vk(0x2D, 1.0), Vk(0x24, 1.0), Vk(0x21, 1.0)],
    &[Vk(0x2E, 1.0), Vk(0x23, 1.0), Vk(0x22, 1.0)],
    &[],
    &[Gap(1.0), Vk(0x26, 1.0)],
    &[Vk(0x25, 1.0), Vk(0x28, 1.0), Vk(0x27, 1.0)],
];

/// Keys not on a tenkeyless keyboard: F13–F24 and the numeric keypad.
const MORE_KEYS: [u8; 27] = [
    0x7C, 0x7D, 0x7E, 0x7F, 0x80, 0x81, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x60, 0x61, 0x62, 0x63,
    0x64, 0x65, 0x66, 0x67, 0x68, 0x69, 0x6F, 0x6A, 0x6D, 0x6B, 0x6E,
];

const NAV_OFFSET: f32 = 15.5;
const TOTAL_UNITS: f32 = 18.5;

/// Short text printed on a key cap.
fn cap_label(key: Key) -> String {
    let s = match key.vk() {
        0x08 => "Backspace",
        0x09 => "Tab",
        0x0D => "Enter",
        0x14 => "Caps",
        0x1B => "Esc",
        0x20 => "Space",
        0xA0 | 0xA1 => "Shift",
        0xA2 | 0xA3 => "Ctrl",
        0xA4 => "Alt",
        0xA5 => "Alt Gr",
        0x2D => "Ins",
        0x2E => "Del",
        0x24 => "Home",
        0x23 => "End",
        0x21 => "PgUp",
        0x22 => "PgDn",
        0x25 => "←",
        0x26 => "↑",
        0x27 => "→",
        0x28 => "↓",
        _ => {
            let l = key.label();
            return l
                .strip_prefix("Key ")
                .or_else(|| l.strip_prefix("OEM "))
                .map(str::to_string)
                .unwrap_or(l);
        }
    };
    s.to_string()
}

/// Virtual key for keys whose meaning does not depend on the layout, plus
/// letters and digits. Punctuation is read from the typed character.
fn vk_from_window_key(key: egui::Key) -> Option<u8> {
    use egui::Key as K;
    let name = key.name();
    if name.len() == 1 {
        let c = name.as_bytes()[0];
        if c.is_ascii_uppercase() || c.is_ascii_digit() {
            return Some(c);
        }
    }
    if let Some(n) = name.strip_prefix('F').and_then(|n| n.parse::<u8>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    Some(match key {
        K::Escape => 0x1B,
        K::Tab => 0x09,
        K::Backspace => 0x08,
        K::Enter => 0x0D,
        K::Space => 0x20,
        K::Insert => 0x2D,
        K::Delete => 0x2E,
        K::Home => 0x24,
        K::End => 0x23,
        K::PageUp => 0x21,
        K::PageDown => 0x22,
        K::ArrowLeft => 0x25,
        K::ArrowUp => 0x26,
        K::ArrowRight => 0x27,
        K::ArrowDown => 0x28,
        _ => return None,
    })
}

fn is_punctuation_vk(vk: u8) -> bool {
    matches!(vk, 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2)
}

/// What a key press received by the window means for the capture.
fn window_key_result(input: Input, mods: Mods, kind: CaptureKind) -> CaptureResult {
    if mods.is_empty() && input == Input::Key(Key::ESCAPE) {
        CaptureResult::Cancelled
    } else if mods.is_empty() && input == Input::Key(Key::BACKSPACE) {
        CaptureResult::Cleared
    } else if kind == CaptureKind::Combo {
        CaptureResult::Captured(Hotkey::new(mods, input))
    } else {
        CaptureResult::Captured(Hotkey::plain(input))
    }
}

fn mods_from(m: egui::Modifiers) -> Mods {
    let mut out = Mods::NONE;
    if m.ctrl {
        out = out.union(Mods::CTRL);
    }
    if m.shift {
        out = out.union(Mods::SHIFT);
    }
    if m.alt {
        out = out.union(Mods::ALT);
    }
    out
}

impl App {
    /// While a capture runs, takes every key event away from the widgets
    /// (so Space or Enter cannot press a focused button) and uses the first
    /// key press, if any, as the captured key.
    pub(super) fn take_window_keys(&mut self, ctx: &egui::Context) {
        let Some(pending) = self.capture.as_ref() else {
            return;
        };
        let kind = pending.target.kind();
        let seen_at_start = pending.keyboard_seen;
        let mut result = None;
        ctx.input_mut(|i| {
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key,
                    pressed,
                    repeat,
                    modifiers,
                    ..
                } => {
                    if *pressed && !*repeat && result.is_none() {
                        result = vk_from_window_key(*key)
                            .and_then(|vk| Key::from_vk(vk as u32))
                            .map(|k| window_key_result(Input::Key(k), mods_from(*modifiers), kind));
                    }
                    false
                }
                egui::Event::Text(t) => {
                    if result.is_none() {
                        let mut chars = t.chars();
                        if let (Some(c), None) = (chars.next(), chars.next()) {
                            result = platform::vk_for_char(c)
                                .filter(|vk| is_punctuation_vk(*vk))
                                .and_then(|vk| Key::from_vk(vk as u32))
                                .map(|k| window_key_result(Input::Key(k), Mods::NONE, kind));
                        }
                    }
                    false
                }
                _ => true,
            });
        });
        let Some(result) = result else {
            return;
        };
        // A key press reaches the window only after the hook was called, so
        // an unchanged count means the hook did not see it at all.
        #[cfg(target_os = "linux")]
        if runtime::keyboard_events_seen() == seen_at_start {
            // Here both receive it at the same time; let the engine catch up.
            std::thread::sleep(Duration::from_millis(20));
        }
        let hook_missed = runtime::keyboard_events_seen() == seen_at_start;
        self.finish_capture_here(result);
        if hook_missed {
            self.runtime.repair_hooks();
            self.toast(
                Level::Warning,
                if cfg!(windows) {
                    "The keyboard hook missed that key, so the window read it (hook reconnected). If \
                     F8/F12 stop working, see Settings → Input check."
                } else {
                    "Deepbind could not read that key from the keyboard, so the window read it. If \
                     F8/F12 do not work, see Settings → Input check."
                },
            );
        }
    }

    fn picker_current(&self, target: CaptureTarget) -> Option<Input> {
        let p = self.cfg.active();
        match target {
            CaptureTarget::Bind(a) => p.binds.action(a),
            CaptureTarget::Mantra(s) => p.binds.mantra(s),
            CaptureTarget::StepKey { macro_id, step } => p
                .macro_by_id(macro_id)
                .and_then(|m| m.steps.get(step))
                .and_then(|s| match s.target {
                    Some(crate::profile::Target::Key(k)) => Some(k),
                    _ => None,
                }),
            CaptureTarget::Trigger(_) | CaptureTarget::Global(_) => None,
        }
    }

    /// The on-screen keyboard, shown while a game bind, mantra slot or step
    /// key is being chosen.
    pub(super) fn key_picker(&mut self, ctx: &egui::Context) {
        let Some(target) = self.capture.as_ref().map(|c| c.target) else {
            return;
        };
        if target.kind() != CaptureKind::Picker {
            return;
        }
        let (title, own_name, can_clear) = match target {
            CaptureTarget::Bind(a) => (a.label().to_string(), a.label().to_string(), true),
            CaptureTarget::Mantra(s) => {
                (format!("Mantra slot {s}"), format!("Mantra slot {s}"), true)
            }
            _ => ("this step".to_string(), String::new(), false),
        };
        let current = self.picker_current(target);
        let binds = self.cfg.active().binds.clone();
        let others = |i: Input| -> Vec<String> {
            binds
                .uses_of(i)
                .into_iter()
                .filter(|n| *n != own_name)
                .collect()
        };
        let waiting = matches!(self.status.capture, Some((_, _, true)));
        let stats = runtime::hook_stats();

        let mut choice: Option<CaptureResult> = None;
        let modal = egui::Modal::new(egui::Id::new("key_picker")).show(ctx, |ui| {
            let width = (ui.ctx().screen_rect().width() - 80.0).clamp(420.0, 760.0);
            ui.set_width(width);
            ui.label(bold(format!("Choose the key for {title}"), 17.0));
            ui.label(weak(
                "Press it on your keyboard, press Mouse 3, 4 or 5, or click it below. Esc cancels, \
                 Backspace clears.",
            ));
            ui.add_space(2.0);
            let now = current
                .map(|i| i.label())
                .unwrap_or_else(|| "not bound".into());
            ui.horizontal(|ui| {
                ui.label(format!("Current: {now}"));
                ui.label(if waiting {
                    weak("· release the mouse button…")
                } else {
                    egui::RichText::new("· listening…")
                        .color(theme::ACCENT)
                        .size(12.5)
                });
            });
            ui.add_space(6.0);

            if let Some(i) = keyboard(ui, width, current, &others) {
                choice = Some(CaptureResult::Captured(Hotkey::plain(i)));
            }
            ui.add_space(6.0);
            ui.horizontal_wrapped(|ui| {
                ui.label(weak("Mouse"));
                for b in MouseButton::ALL {
                    let i = Input::Mouse(b);
                    if key_button(
                        ui,
                        b.label(),
                        current == Some(i),
                        &others(i),
                        b.description(),
                    )
                    .clicked()
                    {
                        choice = Some(CaptureResult::Captured(Hotkey::plain(i)));
                    }
                }
            });
            egui::CollapsingHeader::new("More keys (F13–F24, numeric keypad)")
                .id_salt("picker_more")
                .show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        for vk in MORE_KEYS {
                            let Some(k) = Key::from_vk(vk as u32) else {
                                continue;
                            };
                            let i = Input::Key(k);
                            if key_button(ui, &k.label(), current == Some(i), &others(i), "")
                                .clicked()
                            {
                                choice = Some(CaptureResult::Captured(Hotkey::plain(i)));
                            }
                        }
                    });
                });
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    choice = Some(CaptureResult::Cancelled);
                }
                if can_clear
                    && ui
                        .button("Clear bind")
                        .on_hover_text("Leave this unbound.")
                        .clicked()
                {
                    choice = Some(CaptureResult::Cleared);
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.label(weak(format!(
                        "Key events seen: {} from the keyboard · {} from software",
                        stats.keyboard_device, stats.keyboard_software
                    )))
                    .on_hover_text(
                        "Counted since Deepbind started, to check that its keyboard hook works. \
                         Which keys you press is never recorded.",
                    );
                });
            });
        });
        if choice.is_none() && modal.should_close() {
            choice = Some(CaptureResult::Cancelled);
        }
        if let Some(c) = choice {
            self.finish_capture_here(c);
        } else {
            // Live "listening" state and counters.
            ctx.request_repaint_after(Duration::from_millis(250));
        }
    }
}

/// Small key button used for mouse buttons and extra keys.
fn key_button(
    ui: &mut egui::Ui,
    label: &str,
    current: bool,
    others: &[String],
    hint: &str,
) -> egui::Response {
    let mut b = egui::Button::new(bold(label, 13.0)).min_size(vec2(64.0, 28.0));
    if current {
        b = b
            .fill(theme::ACCENT_DIM)
            .stroke(Stroke::new(1.0_f32, theme::ACCENT));
    } else if !others.is_empty() {
        b = b.stroke(Stroke::new(1.0_f32, theme::WARNING.gamma_multiply(0.7)));
    }
    let r = ui.add(b);
    let mut tip = hint.to_string();
    if !others.is_empty() {
        if !tip.is_empty() {
            tip.push('\n');
        }
        tip.push_str(&format!("Also used by: {}", others.join(", ")));
    }
    if tip.is_empty() {
        r
    } else {
        r.on_hover_text(tip)
    }
}

/// Draws the tenkeyless keyboard and returns the key that was clicked.
fn keyboard(
    ui: &mut egui::Ui,
    width: f32,
    current: Option<Input>,
    others: &dyn Fn(Input) -> Vec<String>,
) -> Option<Input> {
    let unit = (width / TOTAL_UNITS).floor().clamp(22.0, 42.0);
    let row_h = (unit * 0.9).round();
    let (area, _) =
        ui.allocate_exact_size(vec2(unit * TOTAL_UNITS, row_h * 6.0 + 6.0), Sense::hover());
    let mut clicked = None;
    for (offset, rows) in [(0.0, &MAIN), (NAV_OFFSET, &NAV)] {
        for (r, row) in rows.iter().enumerate() {
            // The function-key row stands a little apart.
            let y = area.top() + r as f32 * row_h + if r > 0 { 6.0 } else { 0.0 };
            let mut x = offset;
            for cap in row.iter() {
                let (vk, w, rows_high) = match *cap {
                    Gap(w) => {
                        x += w;
                        continue;
                    }
                    Vk(vk, w) => (Some(vk), w, 1.0),
                    Tall(vk, w) => (Some(vk), w, 2.0),
                    Sc(sc, w) => (platform::vk_for_scan_code(sc), w, 1.0),
                };
                let rect = Rect::from_min_size(
                    pos2(area.left() + x * unit, y),
                    vec2(w * unit, row_h * rows_high),
                )
                .shrink(2.0);
                x += w;
                let Some(key) = vk.and_then(|v| Key::from_vk(v as u32)) else {
                    // A key this layout does not use.
                    ui.painter().rect(
                        rect,
                        CornerRadius::same(4),
                        Color32::TRANSPARENT,
                        Stroke::new(1.0_f32, theme::BORDER.gamma_multiply(0.5)),
                        StrokeKind::Inside,
                    );
                    continue;
                };
                let input = Input::Key(key);
                if draw_key(ui, rect, key, current == Some(input), &others(input)) {
                    clicked = Some(input);
                }
            }
        }
    }
    clicked
}

fn draw_key(ui: &mut egui::Ui, rect: Rect, key: Key, current: bool, others: &[String]) -> bool {
    let label = cap_label(key);
    let id = ui.id().with(("picker_key", key.vk()));
    let resp = ui.interact(rect, id, Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, key.label()));
    let (fill, stroke) = if current {
        (theme::ACCENT_DIM, theme::ACCENT)
    } else if resp.hovered() {
        (theme::BORDER, theme::WEAK)
    } else if !others.is_empty() {
        (theme::CARD_HI, theme::WARNING.gamma_multiply(0.7))
    } else {
        (theme::CARD_HI, theme::BORDER)
    };
    ui.painter().rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0_f32, stroke),
        StrokeKind::Inside,
    );
    let size = if label.chars().count() <= 2 {
        14.0
    } else {
        11.5
    };
    ui.painter().text(
        rect.center(),
        Align2::CENTER_CENTER,
        &label,
        FontId::new(size, FontFamily::Name(theme::BOLD.into())),
        if current { Color32::WHITE } else { theme::TEXT },
    );
    let mut tip = key.label();
    if !others.is_empty() {
        tip.push_str(&format!("\nAlso used by: {}", others.join(", ")));
    }
    resp.on_hover_text(tip).clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row_units(row: &[Cap]) -> f32 {
        row.iter()
            .map(|c| match *c {
                Vk(_, w) | Sc(_, w) | Tall(_, w) | Gap(w) => w,
            })
            .sum()
    }

    #[test]
    fn rows_fit_the_keyboard() {
        for row in MAIN {
            assert!(row_units(row) <= 15.0 + 0.01);
        }
        for row in NAV {
            assert!(row_units(row) <= TOTAL_UNITS - NAV_OFFSET + 0.01);
        }
    }

    #[test]
    fn every_fixed_key_is_supported() {
        for rows in [&MAIN, &NAV] {
            for row in rows.iter() {
                for cap in row.iter() {
                    if let Vk(vk, _) | Tall(vk, _) = *cap {
                        assert!(Key::from_vk(vk as u32).is_some(), "{vk:#x}");
                    }
                }
            }
        }
        for vk in MORE_KEYS {
            assert!(Key::from_vk(vk as u32).is_some(), "{vk:#x}");
        }
    }

    #[test]
    fn window_keys_map_to_the_same_virtual_keys_as_the_hook() {
        assert_eq!(vk_from_window_key(egui::Key::Z), Some(0x5A));
        assert_eq!(vk_from_window_key(egui::Key::Num7), Some(0x37));
        assert_eq!(vk_from_window_key(egui::Key::F12), Some(0x7B));
        assert_eq!(vk_from_window_key(egui::Key::F24), Some(0x87));
        assert_eq!(vk_from_window_key(egui::Key::F25), None);
        assert_eq!(vk_from_window_key(egui::Key::Escape), Some(0x1B));
        assert_eq!(vk_from_window_key(egui::Key::Backspace), Some(0x08));
        // Punctuation depends on the layout and comes from the typed text.
        assert_eq!(vk_from_window_key(egui::Key::Minus), None);
        assert_eq!(vk_from_window_key(egui::Key::Semicolon), None);
    }

    #[test]
    fn window_esc_cancels_and_backspace_clears() {
        let esc = Input::Key(Key::ESCAPE);
        let bs = Input::Key(Key::BACKSPACE);
        let z = Input::Key(Key::from_vk(0x5A).expect("Z"));
        let k = CaptureKind::Picker;
        assert_eq!(
            window_key_result(esc, Mods::NONE, k),
            CaptureResult::Cancelled
        );
        assert_eq!(window_key_result(bs, Mods::NONE, k), CaptureResult::Cleared);
        assert_eq!(
            window_key_result(z, Mods::SHIFT, k),
            CaptureResult::Captured(Hotkey::plain(z))
        );
        assert_eq!(
            window_key_result(z, Mods::SHIFT, CaptureKind::Combo),
            CaptureResult::Captured(Hotkey::new(Mods::SHIFT, z))
        );
    }
}
