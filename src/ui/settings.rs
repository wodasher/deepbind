//! Settings & about tab, and the first-start text.

use super::theme::{self, bold, weak};
use super::{App, CaptureTarget, GlobalKind};
use crate::profile::GlobalHotkeys;
use crate::storage;
use crate::platform::{dialogs, runtime};
use eframe::egui::{self, vec2};

/// Explanation shown on first start (and on request from Settings).
pub(super) fn first_run_text(ui: &mut egui::Ui, g: &GlobalHotkeys) {
    let items = [
        "Deepbind always starts paused. Turn on \"Enable macros\" and select the Roblox window to use it.".to_string(),
        "The \"PvP\" and \"Silentheart\" profiles were created with suggested triggers (Roll Cancel = Mouse 4, \
         Uppercut = Mouse 5, M1 Feint = Shift + Mouse 4). Every macro starts switched off."
            .to_string(),
        format!(
            "{} pauses and resumes macros. {} is the emergency stop: it cancels everything and keeps macros \
             off until you enable them again here. Pause before typing in the Roblox chat.",
            g.pause.label(),
            g.emergency.label()
        ),
        "Timings are starting values, not perfect values. They depend on the weapon, animation, ping and game \
         version. Use Test mode to see exactly what a macro sends."
            .to_string(),
        "There is no autoclicker. For continuous attacks use the game's \"Hold to Attack\" setting, if it is \
         available."
            .to_string(),
    ];
    for i in items {
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new("•").color(theme::ACCENT));
            ui.label(i);
        });
    }
    ui.add_space(6.0);
    theme::callout(ui, theme::WARNING, |ui| {
        ui.label(bold("Risk of sanctions", 14.0).color(theme::WARNING));
        ui.label(
            "Using macros can lead to bans in Roblox experiences, including Deepwoken. Check the current \
             rules of the experience and of Roblox before using them. You are responsible for how you use \
             this tool.",
        );
    });
}

impl App {
    fn global_row(
        &mut self,
        ui: &mut egui::Ui,
        kind: GlobalKind,
        label: &str,
        current: crate::input::Hotkey,
    ) {
        let target = CaptureTarget::Global(kind);
        ui.label(bold(label, 14.0));
        let capturing = self.capturing(target);
        let text = if capturing {
            self.capture_text(String::new())
        } else {
            current.label()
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
            .on_hover_text("Click, then press the new shortcut. Esc cancels.")
            .clicked()
        {
            if capturing {
                self.cancel_capture();
            } else {
                self.start_capture(target);
            }
        }
        ui.end_row();
    }

    /// Live counts of what the low-level hooks receive, to tell whether
    /// keys reach Deepbind (only counts; keys are never recorded).
    fn input_check(&mut self, ui: &mut egui::Ui) {
        theme::section(ui, "Input check");
        let s = runtime::hook_stats();
        ui.label(weak(
            "What Deepbind received from the keyboard and mouse since it started. Press a few keys \
             anywhere: the keyboard count should go up. Only counts are kept, never which keys.",
        ));
        egui::Grid::new("input_check").num_columns(2).spacing([12.0, 4.0]).show(ui, |ui| {
            ui.label("Keys from the keyboard");
            ui.label(bold(s.keyboard_device.to_string(), 13.5));
            ui.end_row();
            ui.label("Keys sent by other programs")
                .on_hover_text("For example Razer Synapse, input-remapper or other device software, macro tools or on-screen keyboards.");
            ui.label(bold(s.keyboard_software.to_string(), 13.5));
            ui.end_row();
            ui.label("Mouse button events");
            ui.label(bold(s.mouse_buttons.to_string(), 13.5));
            ui.end_row();
            ui.label("Last key event");
            ui.label(match s.since_keyboard {
                Some(d) if d.as_secs() < 1 => "just now".to_string(),
                Some(d) => format!("{} s ago", d.as_secs()),
                None => "none yet".to_string(),
            });
            ui.end_row();
            ui.label("Reconnections")
                .on_hover_text("Times Deepbind reconnected to the keyboard and mouse because it had stopped receiving input.");
            ui.label(s.repairs.to_string());
            ui.end_row();
        });
        if ui
            .button("Reconnect input")
            .on_hover_text(if cfg!(windows) {
                "Reinstalls the keyboard and mouse hooks. Deepbind also does this by itself when needed."
            } else {
                "Opens the keyboards and mice again and reads the keyboard layout. New devices are found without this."
            })
            .clicked()
        {
            self.runtime.repair_hooks();
        }
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(500));
    }

    pub(super) fn settings_tab(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.columns(2, |cols| {
                theme::column_card(&mut cols[0], |ui| {
                    theme::section(ui, "Global commands");
                    ui.label(weak(
                        "Work everywhere, even when Roblox is not in front (the key still reaches the \
                         application in front). They cannot be cleared, cannot use Mouse 1 / Mouse 2 and cannot \
                         overlap a macro trigger, so there is always a way to stop.",
                    ));
                    ui.add_space(4.0);
                    let g = self.cfg.settings.hotkeys;
                    egui::Grid::new("globals").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        self.global_row(ui, GlobalKind::Pause, "Pause / resume", g.pause);
                        self.global_row(ui, GlobalKind::Emergency, "Emergency stop", g.emergency);
                    });
                    ui.add_space(8.0);
                    theme::section(ui, "Window");
                    let s = &mut self.cfg.settings;
                    let mut changed = false;
                    changed |= ui
                        .checkbox(&mut s.minimize_to_tray, "Minimize to the notification area")
                        .on_hover_text("When minimized, Deepbind hides its taskbar button; use the tray icon to show it.")
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.auto_roblox, "Detect Roblox automatically")
                        .on_hover_text("When a Roblox window appears and no game window is selected, select it and turn macros on. F8 / the switch still pause, and an emergency stop (F12) is respected. Macros pause again when Roblox closes.")
                        .changed();
                    changed |= ui
                        .checkbox(&mut s.show_all_windows, "List all windows in the game-window picker")
                        .on_hover_text("For testing with another application, e.g. a text editor. Roblox windows are always listed.")
                        .changed();
                    ui.horizontal(|ui| {
                        ui.label("Interface zoom");
                        // While dragging, only the slider moves: zooming the
                        // window under the pointer would move the slider too.
                        let mut pct = self
                            .zoom_drag
                            .unwrap_or_else(|| (s.zoom * 100.0).round() as i32);
                        let lo = (storage::ZOOM_MIN * 100.0) as i32;
                        let hi = (storage::ZOOM_MAX * 100.0) as i32;
                        let r = ui
                            .add(egui::Slider::new(&mut pct, lo..=hi).step_by(10.0).suffix(" %"))
                            .on_hover_text("Applied when you release the mouse button. On top of the system display scale. Ctrl + / Ctrl − also work.");
                        if r.dragged() {
                            self.zoom_drag = Some(pct);
                        } else {
                            let pending = self.zoom_drag.take();
                            if r.changed() || pending.is_some() {
                                let z = pct as f32 / 100.0;
                                if (z - s.zoom).abs() > 0.001 {
                                    s.zoom = z;
                                    changed = true;
                                }
                            }
                        }
                    });
                    if changed {
                        self.refresh_windows();
                        self.changed();
                    }
                    ui.add_space(8.0);
                    theme::section(ui, "Updates");
                    self.update_controls(ui);
                    ui.add_space(8.0);
                    theme::section(ui, "Data");
                    ui.label(weak("Profiles and settings are saved automatically (atomic write with a backup)."));
                    ui.add(
                        egui::Label::new(
                            egui::RichText::new(self.dir.display().to_string()).monospace(),
                        )
                        .wrap(),
                    );
                    if ui.button("Open folder").clicked() {
                        dialogs::open_folder(&self.dir);
                    }
                });
                theme::column_card(&mut cols[1], |ui| {
                    self.input_check(ui);
                    ui.add_space(8.0);
                    theme::section(ui, "About Deepbind");
                    ui.label(format!("Version {}", env!("CARGO_PKG_VERSION")));
                    ui.add_space(4.0);
                    ui.label(
                        "Deepbind is an external application for manual PvP macros. Each physical press \
                         of a trigger runs at most one finite sequence of key and mouse events while the selected \
                         Roblox window is in front.",
                    );
                    ui.add_space(4.0);
                    ui.label(bold("What it does not do", 14.0));
                    ui.label(if cfg!(windows) {
                        "It only uses public Windows APIs (low-level keyboard and mouse hooks and SendInput)."
                    } else {
                        "It only uses public Linux interfaces (evdev to read the keyboard and mouse, uinput to \
                         send keys and clicks, and X11 to see which window is in front)."
                    });
                    ui.label(
                        "It does not inject code into Roblox, read or write game memory, use drivers, touch \
                         network traffic, read the screen, detect opponents, parry automatically or run \
                         autonomous loops, and it never stores what you type.",
                    );
                    ui.add_space(4.0);
                    ui.label(bold("Limitations", 14.0));
                    ui.label(if cfg!(windows) {
                        "If Roblox runs as administrator, Windows blocks input from a normal application (run \
                         both at the same level)."
                    } else {
                        "On Wayland the game window is only found when it runs through XWayland (see the \
                         README for Sober). While a macro that hides its trigger from the game is on and the \
                         game is in front, that mouse or keyboard goes through Deepbind's virtual device."
                    });
                    ui.label(
                        "The game may ignore or treat generated input differently from physical input. Timings are starting values and are not guaranteed for any \
                         weapon, animation or game version. Deepbind is not affiliated with Roblox or Deepwoken.",
                    );
                    ui.add_space(8.0);
                    if ui.button("Show the first-start notes again").clicked() {
                        self.first_run = true;
                    }
                });
            });
        });
    }
}
