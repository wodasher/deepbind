//! Macros tab: searchable list on the left, editor of the selected macro on
//! the right.

use super::theme::{self, bold, weak};
use super::{App, CaptureTarget, Dialog};
use crate::engine::{describe_ops, Level};
use crate::input::{Input, Key};
use crate::profile::{
    self, Action, GameBinds, Macro, Severity, Step, StepKind, Target, Template, MANTRA_SLOTS,
    MAX_MACROS, MAX_NAME_CHARS, MAX_NOTES_CHARS, MAX_STEPS,
};
use eframe::egui::{
    self, vec2, Align, Color32, Layout, Margin, RichText, Sense, Stroke, UiBuilder,
};

/// Sets the target of step `idx`. When a Press or Release changes key, the
/// matching Release or Press of the old key follows, so held keys stay
/// paired (e.g. changing Rising Star's Ctrl updates both steps).
pub(super) fn set_step_target(m: &mut Macro, idx: usize, new: Target) {
    let Some(step) = m.steps.get(idx).copied() else {
        return;
    };
    m.steps[idx].target = Some(new);
    let Some(old) = step.target else { return };
    if old == new {
        return;
    }
    let partner = match step.kind {
        StepKind::Press => (idx + 1..m.steps.len())
            .find(|&j| m.steps[j].kind == StepKind::Release && m.steps[j].target == Some(old)),
        StepKind::Release => (0..idx)
            .rev()
            .find(|&j| m.steps[j].kind == StepKind::Press && m.steps[j].target == Some(old)),
        _ => None,
    };
    if let Some(j) = partner {
        m.steps[j].target = Some(new);
    }
}

enum StepOp {
    Up(usize),
    Down(usize),
    Remove(usize),
    InsertAfter(usize),
    SetTarget(usize, Target),
    CaptureKey(usize),
    Add(StepKind),
}

enum EditorAction {
    Toggle(bool),
    Rebind,
    CancelCapture,
    ClearTrigger,
    Duplicate,
    DuplicateForSlot(u8),
    Reset,
    Delete,
}

fn input_label(i: Option<Input>) -> String {
    i.map(|i| i.label())
        .unwrap_or_else(|| "not bound".to_string())
}

fn target_text(t: Option<Target>, binds: &GameBinds, slot: Option<u8>) -> String {
    match t {
        None => "Choose…".to_string(),
        Some(Target::Action(a)) => format!("{} · {}", a.label(), input_label(binds.action(a))),
        Some(Target::Mantra) => match slot {
            Some(s) => format!("Mantra slot {s} · {}", input_label(binds.mantra(s))),
            None => "Mantra slot · choose a slot".to_string(),
        },
        Some(Target::Key(_)) => "Specific key".to_string(),
    }
}

impl App {
    pub(super) fn macros_tab(&mut self, ui: &mut egui::Ui) {
        let p = self.cfg.active();
        if self.selected.is_none_or(|id| p.macro_by_id(id).is_none()) {
            self.selected = p.macros.first().map(|m| m.id);
        }
        egui::SidePanel::left("macro_list")
            .resizable(true)
            .default_width(340.0)
            .width_range(280.0..=480.0)
            .frame(egui::Frame::new().inner_margin(Margin {
                right: 10,
                top: 4,
                ..Default::default()
            }))
            .show_inside(ui, |ui| self.macro_list(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(Margin {
                left: 14,
                top: 4,
                ..Default::default()
            }))
            .show_inside(ui, |ui| self.macro_editor(ui));
    }

    fn add_macro(&mut self, after: Option<u64>, mut m: Macro) {
        let globals = self.cfg.settings.hotkeys;
        let p = self.cfg.active_mut();
        if p.macros.len() >= MAX_MACROS {
            self.toast(
                Level::Warning,
                format!("A profile can hold at most {MAX_MACROS} macros."),
            );
            return;
        }
        if let Some(t) = m.trigger {
            if globals.conflict(t).is_some() {
                m.trigger = None;
            }
        }
        let id = m.id;
        let at = after
            .and_then(|a| p.macros.iter().position(|x| x.id == a))
            .map(|i| i + 1)
            .unwrap_or(p.macros.len());
        p.macros.insert(at, m);
        self.selected = Some(id);
        self.search.clear();
        self.changed();
    }

    fn macro_list(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let w = (ui.available_width() - 92.0).max(80.0);
            ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search macros")
                    .desired_width(w),
            );
            let full = self.cfg.active().macros.len() >= MAX_MACROS;
            ui.add_enabled_ui(!full, |ui| {
                ui.menu_button(bold("+ New", 14.0), |ui| {
                    if ui.button("Blank macro").clicked() {
                        self.add_macro(None, Macro::blank());
                        ui.close();
                    }
                    ui.separator();
                    ui.label(weak("From a template"));
                    for group in Template::GROUPS {
                        ui.menu_button(group, |ui| {
                            for t in Template::ALL.into_iter().filter(|t| t.group() == group) {
                                if ui.button(t.name()).clicked() {
                                    self.add_macro(None, t.build());
                                    ui.close();
                                }
                            }
                        });
                    }
                });
            });
        });
        ui.add_space(6.0);

        let globals = self.cfg.settings.hotkeys;
        let p = self.cfg.active().clone();
        let query = self.search.trim().to_lowercase();
        let mut toggle = None;
        let mut select = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let mut shown = 0;
                for m in &p.macros {
                    let trigger = m.trigger.map(|t| t.label()).unwrap_or_default();
                    if !query.is_empty()
                        && !m.name.to_lowercase().contains(&query)
                        && !trigger.to_lowercase().contains(&query)
                    {
                        continue;
                    }
                    shown += 1;
                    let check = profile::check_macro(&p, m, &globals);
                    let selected = self.selected == Some(m.id);
                    let resp = ui
                        .scope_builder(UiBuilder::new().sense(Sense::click()), |ui| {
                            egui::Frame::new()
                                .fill(if selected {
                                    theme::CARD_HI
                                } else {
                                    theme::CARD
                                })
                                .stroke(Stroke::new(
                                    1.0_f32,
                                    if selected {
                                        theme::ACCENT
                                    } else {
                                        theme::BORDER
                                    },
                                ))
                                .corner_radius(14)
                                .inner_margin(Margin::symmetric(10, 8))
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.horizontal(|ui| {
                                        let mut on = m.enabled;
                                        if theme::switch(ui, &mut on)
                                            .on_hover_text("Switch this macro on or off")
                                            .changed()
                                        {
                                            toggle = Some((m.id, on));
                                        }
                                        ui.label(bold(m.name.clone(), 14.5));
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| match m.trigger {
                                                Some(hk) => {
                                                    theme::chip(
                                                        ui,
                                                        &hk.label(),
                                                        Color32::WHITE,
                                                        theme::ACCENT_DIM,
                                                    );
                                                }
                                                None => {
                                                    theme::chip(
                                                        ui,
                                                        "No trigger",
                                                        theme::WEAK,
                                                        theme::CARD_HI,
                                                    );
                                                }
                                            },
                                        );
                                    });
                                    ui.horizontal_wrapped(|ui| {
                                        if let Some(err) = check.first_error() {
                                            let (text, color) = if m.enabled {
                                                ("Not armed", theme::ERROR)
                                            } else {
                                                ("Incomplete", theme::WARNING)
                                            };
                                            ui.label(
                                                RichText::new(format!("⚠ {text}"))
                                                    .color(color)
                                                    .size(12.0),
                                            )
                                            .on_hover_text(err);
                                        }
                                        ui.label(weak(m.summary(&p.binds)));
                                    });
                                });
                        })
                        .response;
                    if resp.clicked() {
                        select = Some(m.id);
                    }
                    ui.add_space(4.0);
                }
                if shown == 0 {
                    ui.label(weak(if p.macros.is_empty() {
                        "This profile has no macros. Use + New."
                    } else {
                        "No macro matches the search."
                    }));
                }
            });
        if let Some(id) = select {
            if self.selected != Some(id) {
                self.cancel_capture();
            }
            self.selected = Some(id);
        }
        if let Some((id, on)) = toggle {
            self.set_enabled(id, on);
        }
    }

    fn macro_editor(&mut self, ui: &mut egui::Ui) {
        let Some(id) = self.selected else {
            ui.add_space(30.0);
            ui.vertical_centered(|ui| {
                ui.label(weak(
                    "Select a macro on the left, or create one with + New.",
                ))
            });
            return;
        };
        let p = self.cfg.active();
        let Some(orig) = p.macro_by_id(id).cloned() else {
            return;
        };
        let binds = p.binds.clone();
        let globals = self.cfg.settings.hotkeys;
        let check = profile::check_macro(p, &orig, &globals);
        let mut m = orig.clone();
        let mut ops: Vec<StepOp> = Vec::new();
        let mut action: Option<EditorAction> = None;
        let capturing_trigger = self.capturing(CaptureTarget::Trigger(id));
        let capturing_step = match self.capture.as_ref().map(|c| c.target) {
            Some(CaptureTarget::StepKey { macro_id, step }) if macro_id == id => Some(step),
            _ => None,
        };
        let live_capture = self.capture_text(String::new());

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                // ------------------------------------------------ header
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut m.name)
                            .char_limit(MAX_NAME_CHARS)
                            .font(egui::TextStyle::Heading)
                            .desired_width(320.0),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let mut on = m.enabled;
                        if theme::switch(ui, &mut on).changed() {
                            action = Some(EditorAction::Toggle(on));
                        }
                        ui.label(if m.enabled { bold("On", 14.0).color(theme::OK) } else { weak("Off") });
                    });
                });
                if let Some(t) = m.template {
                    ui.label(weak(format!("Based on the {} template", t.name())));
                }
                ui.add_space(6.0);

                // ------------------------------------------------ trigger
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::section(ui, "Trigger");
                    ui.label(weak("Macros can share a trigger. Switching one on switches the others with that trigger off."));
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        let text = if capturing_trigger {
                            live_capture.clone()
                        } else {
                            m.trigger.map(|t| t.label()).unwrap_or_else(|| "Not assigned".into())
                        };
                        let btn = egui::Button::new(bold(text, 15.0))
                            .min_size(vec2(190.0, 32.0))
                            .fill(if capturing_trigger { theme::ACCENT_DIM } else { theme::CARD_HI });
                        let r = ui.add(btn).on_hover_text(
                            "Click, then press the new shortcut. Esc cancels, Backspace clears.",
                        );
                        if r.clicked() {
                            action = Some(if capturing_trigger {
                                EditorAction::CancelCapture
                            } else {
                                EditorAction::Rebind
                            });
                        }
                        if capturing_trigger {
                            ui.label(weak("Press the new shortcut · Esc cancels · Backspace clears"));
                        } else {
                            if ui.button("Rebind").clicked() {
                                action = Some(EditorAction::Rebind);
                            }
                            if m.trigger.is_some() && ui.button("Clear").clicked() {
                                action = Some(EditorAction::ClearTrigger);
                            }
                        }
                    });
                    ui.checkbox(&mut m.pass_through, "Also send the trigger to the game").on_hover_text(
                        "Off: while this macro is on and the Roblox window is in front, the game does not \
                         receive the trigger. Everywhere else (and while paused) it works normally.",
                    );
                });
                ui.add_space(6.0);

                // ------------------------------------------------ mantra slot
                if m.uses_mantra() || m.mantra_slot.is_some() {
                    theme::card().show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        theme::section(ui, "Mantra slot");
                        ui.horizontal(|ui| {
                            let text = match m.mantra_slot {
                                Some(s) => format!("Slot {s} · key {}", input_label(binds.mantra(s))),
                                None => "Choose a mantra slot".to_string(),
                            };
                            egui::ComboBox::from_id_salt(("slot", id))
                                .selected_text(text)
                                .width(200.0)
                                .show_ui(ui, |ui| {
                                    for s in 1..=MANTRA_SLOTS as u8 {
                                        ui.selectable_value(
                                            &mut m.mantra_slot,
                                            Some(s),
                                            format!("Slot {s} · key {}", input_label(binds.mantra(s))),
                                        );
                                    }
                                });
                            ui.menu_button("Duplicate for another slot ⏷", |ui| {
                                for s in 1..=MANTRA_SLOTS as u8 {
                                    if Some(s) != m.mantra_slot && ui.button(format!("Slot {s}")).clicked() {
                                        action = Some(EditorAction::DuplicateForSlot(s));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        if m.mantra_slot.is_none() {
                            theme::message(ui, theme::ERROR, "⚠", "Choose a mantra slot");
                        }
                    });
                    ui.add_space(6.0);
                }

                // ------------------------------------------------ steps
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::section(ui, "Sequence");
                    ui.label(weak(
                        "Tap / Click press and release with a hold time · Press holds until a Release · \
                         Wait pauses. Actions use this profile's Game binds. Times are starting values: \
                         adjust them for your weapon, ping and game version.",
                    ));
                    ui.add_space(4.0);
                    let slot = m.mantra_slot;
                    egui::Grid::new(("steps", id))
                        .num_columns(5)
                        .spacing([8.0, 6.0])
                        .show(ui, |ui| {
                            for h in ["#", "Step", "What", "Time", ""] {
                                ui.label(weak(h));
                            }
                            ui.end_row();
                            let count = m.steps.len();
                            for (i, step) in m.steps.iter_mut().enumerate() {
                                let marker = check.issues.iter().find(|x| x.step == Some(i));
                                let num = RichText::new(format!("{}", i + 1));
                                ui.label(match marker.map(|x| x.severity) {
                                    Some(Severity::Error) => num.color(theme::ERROR).strong(),
                                    Some(Severity::Warning) => num.color(theme::WARNING),
                                    None => num.color(theme::WEAK),
                                })
                                .on_hover_text(marker.map(|x| x.text.clone()).unwrap_or_default());
                                let mut kind = step.kind;
                                egui::ComboBox::from_id_salt(("kind", id, i))
                                    .selected_text(kind.label())
                                    .width(86.0)
                                    .show_ui(ui, |ui| {
                                        for k in StepKind::ALL {
                                            ui.selectable_value(&mut kind, k, k.label()).on_hover_text(k.help());
                                        }
                                    });
                                if kind != step.kind {
                                    *step = step.with_kind(kind);
                                }
                                ui.horizontal(|ui| {
                                    if !step.kind.has_target() {
                                        return;
                                    }
                                    let mut pick = None;
                                    egui::ComboBox::from_id_salt(("target", id, i))
                                        .selected_text(target_text(step.target, &binds, slot))
                                        .width(210.0)
                                        .show_ui(ui, |ui| {
                                            for a in Action::ALL {
                                                let t = Target::Action(a);
                                                if ui
                                                    .selectable_label(step.target == Some(t), target_text(Some(t), &binds, slot))
                                                    .clicked()
                                                {
                                                    pick = Some(t);
                                                }
                                            }
                                            if ui
                                                .selectable_label(
                                                    step.target == Some(Target::Mantra),
                                                    target_text(Some(Target::Mantra), &binds, slot),
                                                )
                                                .clicked()
                                            {
                                                pick = Some(Target::Mantra);
                                            }
                                            let is_key = matches!(step.target, Some(Target::Key(_)));
                                            if ui.selectable_label(is_key, "Specific key…").clicked() && !is_key {
                                                ops.push(StepOp::CaptureKey(i));
                                                pick = Some(Target::Key(Input::Key(Key::LCTRL)));
                                            }
                                        });
                                    if let Some(t) = pick {
                                        ops.push(StepOp::SetTarget(i, t));
                                    }
                                    if let Some(Target::Key(k)) = step.target {
                                        let capturing = capturing_step == Some(i);
                                        let text = if capturing { live_capture.clone() } else { k.label() };
                                        let b = egui::Button::new(bold(text, 13.5))
                                            .fill(if capturing { theme::ACCENT_DIM } else { theme::CARD_HI });
                                        if ui
                                            .add(b)
                                            .on_hover_text("Click to choose the key or button: press it, or click it on the on-screen keyboard.")
                                            .clicked()
                                        {
                                            ops.push(StepOp::CaptureKey(i));
                                        }
                                    }
                                });
                                if step.kind.has_ms() {
                                    let (lo, hi) = step.kind.ms_range();
                                    let what = if step.kind == StepKind::Wait { "wait" } else { "hold" };
                                    ui.add(
                                        egui::DragValue::new(&mut step.ms)
                                            .range(lo..=hi)
                                            .suffix(" ms")
                                            .speed(1.0),
                                    )
                                    .on_hover_text(format!("{what} ({lo}–{hi} ms). Drag or type a value."));
                                } else {
                                    ui.label("");
                                }
                                ui.horizontal(|ui| {
                                    if ui.add_enabled(i > 0, egui::Button::new("↑")).on_hover_text("Move up").clicked() {
                                        ops.push(StepOp::Up(i));
                                    }
                                    if ui
                                        .add_enabled(i + 1 < count, egui::Button::new("↓"))
                                        .on_hover_text("Move down")
                                        .clicked()
                                    {
                                        ops.push(StepOp::Down(i));
                                    }
                                    if ui
                                        .add_enabled(count < MAX_STEPS, egui::Button::new("+"))
                                        .on_hover_text("Insert a step below")
                                        .clicked()
                                    {
                                        ops.push(StepOp::InsertAfter(i));
                                    }
                                    if ui.button("×").on_hover_text("Remove this step").clicked() {
                                        ops.push(StepOp::Remove(i));
                                    }
                                });
                                ui.end_row();
                            }
                        });
                    ui.add_space(4.0);
                    ui.horizontal(|ui| {
                        ui.add_enabled_ui(m.steps.len() < MAX_STEPS, |ui| {
                            ui.menu_button("+ Add step ⏷", |ui| {
                                for k in StepKind::ALL {
                                    if ui.button(k.label()).on_hover_text(k.help()).clicked() {
                                        ops.push(StepOp::Add(k));
                                        ui.close();
                                    }
                                }
                            });
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let total = m.total_ms();
                            let color = if total > profile::TOTAL_MAX_MS { theme::ERROR } else { theme::TEXT };
                            ui.label(bold(format!("{total} ms"), 14.5).color(color));
                            ui.label(weak("Total duration"));
                        });
                    });
                    ui.add_space(4.0);
                    ui.label(weak("Keys this sequence sends with the current Game binds:"));
                    match profile::check_sequence(&m, &binds).ops {
                        Some(ops) => {
                            let text = describe_ops(&ops).join("  →  ");
                            ui.label(RichText::new(text).monospace().color(theme::ACCENT));
                        }
                        None => {
                            ui.label(weak("Fix the problems below to see the resolved keys."));
                        }
                    }
                });
                ui.add_space(6.0);

                // ------------------------------------------------ checks
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::section(ui, "Checks");
                    let live = profile::check_macro(self.cfg.active(), &m, &globals);
                    if live.issues.is_empty() {
                        theme::message(ui, theme::OK, "✔", "Ready. Switch it on to use it.");
                    }
                    for issue in live.errors() {
                        theme::message(ui, theme::ERROR, "✖", &issue.display());
                    }
                    for issue in live.warnings() {
                        theme::message(ui, theme::WARNING, "⚠", &issue.display());
                    }
                });
                ui.add_space(6.0);

                // ------------------------------------------------ notes
                theme::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    theme::section(ui, "Notes");
                    ui.add(
                        egui::TextEdit::multiline(&mut m.notes)
                            .char_limit(MAX_NOTES_CHARS)
                            .desired_rows(3)
                            .desired_width(f32::INFINITY),
                    );
                });
                ui.add_space(8.0);

                ui.horizontal(|ui| {
                    if ui.button("Duplicate").on_hover_text("Copy without trigger, switched off").clicked() {
                        action = Some(EditorAction::Duplicate);
                    }
                    if m.template.is_some()
                        && ui
                            .button("Reset to template")
                            .on_hover_text("Restore the template's steps, timings and notes (keeps name, trigger and slot)")
                            .clicked()
                    {
                        action = Some(EditorAction::Reset);
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(theme::danger("Delete macro")).clicked() {
                            action = Some(EditorAction::Delete);
                        }
                    });
                });
                ui.add_space(12.0);
            });

        // ---------------------------------------------- apply step edits
        let mut capture_step = None;
        for op in ops {
            match op {
                StepOp::Up(i) if i > 0 && i < m.steps.len() => m.steps.swap(i - 1, i),
                StepOp::Down(i) if i + 1 < m.steps.len() => m.steps.swap(i, i + 1),
                StepOp::Remove(i) if i < m.steps.len() => {
                    m.steps.remove(i);
                }
                StepOp::InsertAfter(i) if m.steps.len() < MAX_STEPS => {
                    let at = (i + 1).min(m.steps.len());
                    m.steps.insert(at, Step::wait(50));
                }
                StepOp::Add(k) if m.steps.len() < MAX_STEPS => {
                    let base = Step::tap(Target::Action(Action::Dodge), profile::DEFAULT_HOLD_MS);
                    let mut s = base.with_kind(k);
                    if k == StepKind::Click {
                        s.target = Some(Target::Action(Action::BasicAttack));
                    }
                    m.steps.push(s);
                }
                StepOp::SetTarget(i, t) => set_step_target(&mut m, i, t),
                StepOp::CaptureKey(i) => capture_step = Some(i),
                _ => {}
            }
        }
        let mut select = None;
        let mut insert = None;
        match action {
            Some(EditorAction::ClearTrigger) => {
                m.trigger = None;
                m.enabled = false;
            }
            Some(EditorAction::Reset) => {
                m.reset_to_template();
            }
            _ => {}
        }
        if m != orig {
            if let Some(slot) = self.cfg.active_mut().macro_by_id_mut(id) {
                *slot = m.clone();
            }
            self.changed();
        }
        match action {
            Some(EditorAction::Toggle(on)) => self.set_enabled(id, on),
            Some(EditorAction::Rebind) => self.start_capture(CaptureTarget::Trigger(id)),
            Some(EditorAction::CancelCapture) => self.cancel_capture(),
            Some(EditorAction::Duplicate) => insert = Some(m.duplicate()),
            Some(EditorAction::DuplicateForSlot(s)) => insert = Some(m.duplicate_for_slot(s)),
            Some(EditorAction::Delete) => self.dialog = Some(Dialog::DeleteMacro { id }),
            _ => {}
        }
        if let Some(d) = insert {
            select = Some(d.id);
            self.add_macro(Some(id), d);
        }
        if let Some(i) = capture_step {
            self.start_capture(CaptureTarget::StepKey {
                macro_id: id,
                step: i,
            });
        }
        if let Some(s) = select {
            self.selected = Some(s);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changing_a_held_key_updates_its_release() {
        let mut m = Template::RisingStar.build();
        let alt = Target::Key(Input::Key(Key::LALT));
        set_step_target(&mut m, 2, alt);
        assert_eq!(m.steps[2].target, Some(alt));
        assert_eq!(m.steps[6].target, Some(alt));
        // And the other way round.
        let shift = Target::Key(Input::Key(Key::LSHIFT));
        set_step_target(&mut m, 6, shift);
        assert_eq!(m.steps[2].target, Some(shift));
        // Taps are independent.
        set_step_target(&mut m, 4, Target::Action(Action::Dodge));
        assert_eq!(m.steps[4].target, Some(Target::Action(Action::Dodge)));
        assert_eq!(m.steps[2].target, Some(shift));
    }
}
