//! Test mode tab: the same engine with simulated output, a drawing of the
//! five mouse buttons, the run log with relative times and a timeline.

use super::theme::{self, bold, weak};
use super::App;
use crate::engine::{Command, Mode, RunOutcome, TestRun};
use crate::input::{Hotkey, Input, MouseButton};
use crate::profile;
use eframe::egui::{
    self, pos2, vec2, Align2, Color32, FontId, Rect, RichText, Sense, Stroke, StrokeKind,
};

const LIT: Color32 = Color32::from_rgb(229, 162, 143);
const BODY: Color32 = Color32::from_rgb(35, 39, 44);
const PART: Color32 = Color32::from_rgb(52, 56, 63);

/// Draws a mouse seen from above, with Mouse 4 / Mouse 5 on the left side.
fn mouse_drawing(ui: &mut egui::Ui, pressed: [bool; 5]) {
    let (rect, _) = ui.allocate_exact_size(vec2(220.0, 300.0), Sense::hover());
    let p = ui.painter();
    let body = Rect::from_center_size(rect.center() + vec2(18.0, 10.0), vec2(140.0, 240.0));
    p.rect_filled(body, 60, BODY);
    p.rect_stroke(
        body,
        60,
        Stroke::new(1.5_f32, theme::BORDER),
        StrokeKind::Inside,
    );
    let fill = |on: bool| if on { LIT } else { PART };
    let text_color = |on: bool| if on { Color32::BLACK } else { theme::TEXT };
    let font = FontId::proportional(12.0);
    // Left / right buttons.
    let top = body.top() + 6.0;
    let left = Rect::from_min_max(
        pos2(body.left() + 8.0, top),
        pos2(body.center().x - 3.0, top + 92.0),
    );
    let right = Rect::from_min_max(
        pos2(body.center().x + 3.0, top),
        pos2(body.right() - 8.0, top + 92.0),
    );
    let corners_l = egui::CornerRadius {
        nw: 52,
        ne: 6,
        sw: 6,
        se: 6,
    };
    let corners_r = egui::CornerRadius {
        nw: 6,
        ne: 52,
        sw: 6,
        se: 6,
    };
    p.rect_filled(left, corners_l, fill(pressed[0]));
    p.rect_filled(right, corners_r, fill(pressed[1]));
    p.text(
        left.center() + vec2(4.0, 12.0),
        Align2::CENTER_CENTER,
        "M1",
        font.clone(),
        text_color(pressed[0]),
    );
    p.text(
        right.center() + vec2(-4.0, 12.0),
        Align2::CENTER_CENTER,
        "M2",
        font.clone(),
        text_color(pressed[1]),
    );
    // Wheel (Mouse 3).
    let wheel = Rect::from_center_size(pos2(body.center().x, top + 46.0), vec2(16.0, 40.0));
    p.rect_filled(wheel, 8, fill(pressed[2]));
    p.rect_stroke(wheel, 8, Stroke::new(1.0_f32, BODY), StrokeKind::Outside);
    p.text(
        wheel.center_bottom() + vec2(0.0, 12.0),
        Align2::CENTER_CENTER,
        "M3",
        font.clone(),
        theme::WEAK,
    );
    // Side buttons: Mouse 5 (forward) above Mouse 4 (back).
    let side_x = body.left() - 4.0;
    let m5 = Rect::from_min_size(pos2(side_x - 14.0, top + 112.0), vec2(22.0, 34.0));
    let m4 = Rect::from_min_size(pos2(side_x - 14.0, top + 152.0), vec2(22.0, 34.0));
    p.rect_filled(m5, 6, fill(pressed[4]));
    p.rect_filled(m4, 6, fill(pressed[3]));
    p.text(
        m5.left_center() - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "Mouse 5",
        font.clone(),
        text_color(false),
    );
    p.text(
        m4.left_center() - vec2(8.0, 0.0),
        Align2::RIGHT_CENTER,
        "Mouse 4",
        font,
        text_color(false),
    );
}

/// Pressed intervals of one input, in ms from the start of the run.
type Segments = Vec<(f64, f64)>;

/// Lanes for the timeline: (input label, pressed intervals).
fn timeline_lanes(run: &TestRun) -> Vec<(String, Segments)> {
    let end = run.events.last().map(|e| e.at_ms).unwrap_or(0.0);
    // (label, closed intervals, start of an open interval)
    let mut lanes: Vec<(String, Segments, Option<f64>)> = Vec::new();
    for ev in &run.events {
        let (name, down) = if let Some(n) = ev.text.strip_suffix(" down") {
            (n, true)
        } else if let Some(n) = ev.text.strip_suffix(" up") {
            (n, false)
        } else if let Some(n) = ev.text.strip_suffix(" up (released on cancel)") {
            (n, false)
        } else {
            continue;
        };
        let idx = match lanes.iter().position(|l| l.0 == name) {
            Some(i) => i,
            None => {
                lanes.push((name.to_string(), Vec::new(), None));
                lanes.len() - 1
            }
        };
        let lane = &mut lanes[idx];
        if down {
            lane.2 = Some(ev.at_ms);
        } else if let Some(start) = lane.2.take() {
            lane.1.push((start, ev.at_ms));
        }
    }
    lanes
        .into_iter()
        .map(|(n, mut segs, open)| {
            if let Some(s) = open {
                segs.push((s, end.max(s)));
            }
            (n, segs)
        })
        .collect()
}

fn timeline(ui: &mut egui::Ui, run: &TestRun) {
    let lanes = timeline_lanes(run);
    if lanes.is_empty() {
        return;
    }
    let total = run.events.last().map(|e| e.at_ms).unwrap_or(0.0).max(1.0);
    let label_w = 90.0;
    let lane_h = 20.0;
    let width = ui.available_width().max(200.0);
    let (rect, _) = ui.allocate_exact_size(
        vec2(width, lane_h * lanes.len() as f32 + 22.0),
        Sense::hover(),
    );
    let p = ui.painter();
    let x0 = rect.left() + label_w;
    let w = rect.width() - label_w - 10.0;
    let x = |ms: f64| x0 + (ms / total) as f32 * w;
    for (i, (name, segs)) in lanes.iter().enumerate() {
        let y = rect.top() + i as f32 * lane_h;
        p.text(
            pos2(rect.left(), y + lane_h / 2.0),
            Align2::LEFT_CENTER,
            name,
            FontId::proportional(12.5),
            theme::TEXT,
        );
        p.line_segment(
            [pos2(x0, y + lane_h / 2.0), pos2(x0 + w, y + lane_h / 2.0)],
            Stroke::new(1.0_f32, theme::BORDER),
        );
        for (a, b) in segs {
            let r = Rect::from_min_max(
                pos2(x(*a), y + 4.0),
                pos2(x(*b).max(x(*a) + 3.0), y + lane_h - 4.0),
            );
            p.rect_filled(r, 3, LIT);
        }
    }
    let axis_y = rect.top() + lane_h * lanes.len() as f32 + 4.0;
    for frac in [0.0, 0.25, 0.5, 0.75, 1.0] {
        let ms = total * frac;
        p.text(
            pos2(x(ms), axis_y),
            Align2::CENTER_TOP,
            format!("{ms:.0} ms"),
            FontId::proportional(11.0),
            theme::WEAK,
        );
    }
}

fn run_card(ui: &mut egui::Ui, run: &TestRun, latest: bool) {
    let (outcome, color) = match &run.outcome {
        RunOutcome::Running => ("Running".to_string(), theme::ACCENT),
        RunOutcome::Finished => ("Finished".to_string(), theme::OK),
        RunOutcome::Cancelled(r) => (format!("Cancelled: {r}"), theme::WARNING),
        RunOutcome::Ignored(r) => (format!("Ignored: {r}"), theme::WEAK),
    };
    let title = format!(
        "{}{}",
        run.macro_name,
        match (&run.trigger, run.preview) {
            (_, true) => " · Preview".to_string(),
            (Some(t), false) => format!(" · {t}"),
            (None, false) => String::new(),
        }
    );
    let body = |ui: &mut egui::Ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(outcome.clone()).color(color));
            if !run.preview {
                ui.label(weak(if run.trigger_blocked {
                    "· the trigger would be kept from the game"
                } else {
                    "· the trigger would also reach the game"
                }));
            }
        });
        ui.add_space(2.0);
        ui.label(weak("Planned steps"));
        ui.label(RichText::new(run.planned.join("  ·  ")).monospace());
        ui.add_space(4.0);
        ui.label(weak("Simulated output (time from start)"));
        if run.events.is_empty() {
            ui.label(weak("—"));
        } else {
            egui::Grid::new(("events", run.seq))
                .num_columns(2)
                .spacing([14.0, 2.0])
                .show(ui, |ui| {
                    for ev in &run.events {
                        ui.label(
                            RichText::new(format!("{:>7.1} ms", ev.at_ms))
                                .monospace()
                                .color(theme::WEAK),
                        );
                        ui.label(RichText::new(&ev.text).monospace());
                        ui.end_row();
                    }
                });
        }
        if !run.events.is_empty() {
            ui.add_space(6.0);
            timeline(ui, run);
        }
    };
    if latest {
        theme::card().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(bold(title.clone(), 16.0));
            body(ui);
        });
    } else {
        egui::CollapsingHeader::new(title)
            .id_salt(("run", run.seq))
            .default_open(false)
            .show(ui, body);
    }
}

impl App {
    pub(super) fn test_tab(&mut self, ui: &mut egui::Ui) {
        let status = self.status.clone();
        let p = self.cfg.active().clone();
        let globals = self.cfg.settings.hotkeys;
        let active = status.mode == Mode::Test;
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            theme::callout(ui, theme::status_color(crate::engine::StatusKind::Test), |ui| {
                ui.label(bold("Test mode: simulated output", 15.0));
                ui.label(
                    "Macros that are switched on run in the same engine, but nothing is sent to Roblox or \
                     any other application. Keep this window in front and press a trigger, for example \
                     Mouse 4. Leaving this tab returns to Paused.",
                );
            });
            ui.add_space(6.0);
            if !active {
                theme::callout(ui, theme::WARNING, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(if status.emergency_latched {
                            "Test mode was stopped by the emergency stop."
                        } else {
                            "Test mode is paused."
                        });
                        if ui.add(theme::primary("Restart test mode")).clicked() {
                            self.set_mode(Mode::Test);
                        }
                    });
                });
            } else if !status.own_focused {
                theme::message(ui, theme::WARNING, "⚠", "Click this window: triggers are only tested while Deepbind is in front.");
            }
            ui.add_space(4.0);
            ui.columns(2, |cols| {
                let left = &mut cols[0];
                theme::column_card(left, |ui| {
                    theme::section(ui, "Mouse");
                    ui.vertical_centered(|ui| mouse_drawing(ui, status.test.buttons));
                    let lit: Vec<&str> = MouseButton::ALL
                        .iter()
                        .filter(|b| status.test.buttons[b.index()])
                        .map(|b| b.label())
                        .collect();
                    ui.label(weak(if lit.is_empty() {
                        "No button pressed.".to_string()
                    } else {
                        format!("Pressed: {}", lit.join(", "))
                    }));
                    ui.add_space(6.0);
                    theme::section(ui, "Triggers in this profile");
                    let armed = profile::engine_config(&p, &globals);
                    for m in &p.macros {
                        let Some(t) = m.trigger else { continue };
                        let on = armed.macros.iter().any(|a| a.id == m.id);
                        ui.horizontal(|ui| {
                            theme::chip(ui, &t.label(), Color32::WHITE, theme::ACCENT_DIM);
                            ui.label(&m.name);
                            ui.label(if on { RichText::new("on").color(theme::OK) } else { weak("off") });
                        });
                    }
                    for b in [Input::MOUSE4, Input::MOUSE5] {
                        if !p.macros.iter().any(|m| m.trigger == Some(Hotkey::plain(b))) {
                            ui.label(weak(format!("{} has no macro.", b.label())));
                        }
                    }
                });
                let right = &mut cols[1];
                theme::column_card(right, |ui| {
                    theme::section(ui, "Preview a macro");
                    ui.label(weak("Runs the selected macro once with simulated output, even if it is switched off."));
                    if self.preview_macro.is_none_or(|id| p.macro_by_id(id).is_none()) {
                        self.preview_macro = self.selected.or(p.macros.first().map(|m| m.id));
                    }
                    ui.horizontal(|ui| {
                        let name = self
                            .preview_macro
                            .and_then(|id| p.macro_by_id(id))
                            .map(|m| m.name.clone())
                            .unwrap_or_else(|| "—".into());
                        egui::ComboBox::from_id_salt("preview")
                            .selected_text(name)
                            .width(200.0)
                            .show_ui(ui, |ui| {
                                for m in &p.macros {
                                    ui.selectable_value(&mut self.preview_macro, Some(m.id), m.name.clone());
                                }
                            });
                        let chosen = self.preview_macro.and_then(|id| p.macro_by_id(id));
                        let ready = chosen.map(|m| profile::preview(m, &p.binds));
                        let ok = active && matches!(ready, Some(Ok(_)));
                        let r = ui.add_enabled(ok, theme::primary("▶ Preview"));
                        let r = match &ready {
                            Some(Err(c)) => r.on_disabled_hover_text(c.first_error().unwrap_or_default()),
                            _ if !active => r.on_disabled_hover_text("Restart test mode first."),
                            _ => r,
                        };
                        if r.clicked() {
                            if let Some(Ok(armed)) = ready {
                                self.runtime.send(Command::Preview(armed));
                            }
                        }
                        if ui.button("Clear log").clicked() {
                            self.runtime.send(Command::ClearTestLog);
                        }
                    });
                    if let Some(Err(c)) = self
                        .preview_macro
                        .and_then(|id| p.macro_by_id(id))
                        .map(|m| profile::preview(m, &p.binds))
                    {
                        theme::message(ui, theme::ERROR, "✖", &c.first_error().unwrap_or_default());
                    }
                    ui.add_space(8.0);
                    theme::section(ui, "Runs");
                    if status.test.runs.is_empty() {
                        ui.label(weak("Nothing yet. Press a trigger or use Preview."));
                    }
                    for (i, run) in status.test.runs.iter().enumerate() {
                        run_card(ui, run, i == 0);
                    }
                });
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::TestEvent;

    #[test]
    fn timeline_pairs_down_and_up() {
        let ev = |at_ms: f64, text: &str| TestEvent {
            at_ms,
            text: text.into(),
        };
        let run = TestRun {
            seq: 1,
            macro_name: "Uppercut".into(),
            trigger: Some("Mouse 5".into()),
            preview: false,
            trigger_blocked: true,
            planned: vec![],
            events: vec![
                ev(0.0, "Ctrl down"),
                ev(40.0, "Mouse 1 down"),
                ev(70.0, "Mouse 1 up"),
                ev(110.0, "Ctrl up"),
            ],
            outcome: RunOutcome::Finished,
        };
        let lanes = timeline_lanes(&run);
        assert_eq!(lanes.len(), 2);
        assert_eq!(lanes[0], ("Ctrl".to_string(), vec![(0.0, 110.0)]));
        assert_eq!(lanes[1], ("Mouse 1".to_string(), vec![(40.0, 70.0)]));
    }
}
