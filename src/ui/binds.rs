//! Game binds tab: the keys the game receives, per profile.

use super::theme::{self, bold, weak};
use super::{App, CaptureTarget};
use crate::input::Input;
use crate::profile::{Action, GameBinds, Target, MANTRA_SLOTS};
use eframe::egui::{self, vec2};

impl App {
    fn bind_row(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        current: Option<Input>,
        target: CaptureTarget,
        users: usize,
    ) {
        ui.label(bold(label, 14.0));
        let capturing = self.capturing(target);
        let text = if capturing {
            self.capture_text(String::new())
        } else {
            current
                .map(|i| i.label())
                .unwrap_or_else(|| "Not bound".into())
        };
        let b = egui::Button::new(bold(text, 14.0))
            .min_size(vec2(150.0, 28.0))
            .fill(if capturing {
                theme::ACCENT_DIM
            } else {
                theme::CARD_HI
            });
        if ui
            .add(b)
            .on_hover_text(
                "Click to choose the key or button the game uses: press it, or click it on the on-screen keyboard.",
            )
            .clicked()
        {
            if capturing {
                self.cancel_capture();
            } else {
                self.start_capture(target);
            }
        }
        if users > 0 {
            ui.label(weak(format!(
                "used by {users} macro{}",
                if users == 1 { "" } else { "s" }
            )));
        } else {
            ui.label("");
        }
        ui.end_row();
    }

    pub(super) fn binds_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.cfg.active().clone();
        let uses = |t: Target| {
            p.macros
                .iter()
                .filter(|m| m.steps.iter().any(|s| s.target == Some(t)))
                .count()
        };
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.add_space(4.0);
            ui.label(bold(format!("Game binds · {}", p.name), 17.0));
            ui.label(weak(
                "These are the keys Deepwoken receives. Macros refer to them by name, so changing a bind \
                 updates every macro that uses it. Triggers stay the same. Set them to match the game's \
                 own control settings.",
            ));
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                theme::column_card(&mut cols[0], |ui| {
                    theme::section(ui, "Actions");
                    egui::Grid::new("actions").num_columns(3).spacing([12.0, 8.0]).show(ui, |ui| {
                        for a in Action::ALL {
                            let n = uses(Target::Action(a));
                            self.bind_row(ui, a.label(), p.binds.action(a), CaptureTarget::Bind(a), n);
                        }
                    });
                });
                theme::column_card(&mut cols[1], |ui| {
                    theme::section(ui, "Mantra slots");
                    ui.label(weak("Macros that use a mantra choose their slot in the editor."));
                    egui::Grid::new("mantras").num_columns(3).spacing([12.0, 6.0]).show(ui, |ui| {
                        for s in 1..=MANTRA_SLOTS as u8 {
                            let n = p
                                .macros
                                .iter()
                                .filter(|m| m.mantra_slot == Some(s) && m.uses_mantra())
                                .count();
                            self.bind_row(ui, &format!("Slot {s}"), p.binds.mantra(s), CaptureTarget::Mantra(s), n);
                        }
                    });
                });
            });
            ui.add_space(8.0);
            for w in p.binds.warnings() {
                theme::message(ui, theme::WARNING, "⚠", &w);
            }
            ui.horizontal(|ui| {
                if ui
                    .button("Restore suggested binds")
                    .on_hover_text("Dodge = Q, Basic Attack = Mouse 1, Feint/Cancel = Mouse 2, Crouch = Ctrl, slots 1–0")
                    .clicked()
                {
                    self.cancel_capture();
                    self.cfg.active_mut().binds = GameBinds::default();
                    self.changed();
                }
            });
            ui.add_space(10.0);
            theme::callout(ui, theme::ACCENT, |ui| {
                ui.label(bold("No autoclicker", 14.0));
                ui.label(
                    "Deepbind runs one finite sequence per physical press and has no repeating or \
                     continuous clicking. For continuous attacks, use the game's \"Hold to Attack\" \
                     setting, if it is available.",
                );
            });
        });
    }
}
