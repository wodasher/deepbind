//! egui interface.
//!
//! The interface edits the configuration and sends commands to the engine
//! thread; it never sends input itself. Everything shown about the engine
//! comes from the status snapshots the engine thread publishes.

mod binds;
mod key_picker;
mod macros;
mod settings;
mod test_tab;
mod theme;

use crate::capture::{CaptureKind, CaptureResult};
use crate::engine::{Command, EngineConfig, Level, Mode, Notice, Status, StatusKind, TestView};
use crate::input::{Hotkey, Input};
use crate::profile::{self, Action, Profile, Template, MAX_PROFILES};
use crate::storage::{self, Config};
use crate::platform::runtime::{self, Runtime};
use crate::platform::tray::{Tray, TrayLink};
use crate::platform::window_list::{self, WindowInfo};
use crate::platform::{dialogs, instance};
use crate::update;
use eframe::egui::{self, Align, Color32, Layout, RichText};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use theme::{bold, weak};

const SAVE_DELAY: Duration = Duration::from_millis(600);
const TOAST_TIME: Duration = Duration::from_secs(8);
const ROBLOX_SCAN: Duration = Duration::from_secs(1);
const MAX_IMPORT_BYTES: u64 = 1024 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tab {
    Macros,
    Binds,
    Test,
    Settings,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GlobalKind {
    Pause,
    Emergency,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CaptureTarget {
    Trigger(u64),
    Bind(Action),
    Mantra(u8),
    StepKey { macro_id: u64, step: usize },
    Global(GlobalKind),
}

impl CaptureTarget {
    fn kind(self) -> CaptureKind {
        match self {
            CaptureTarget::Trigger(_) | CaptureTarget::Global(_) => CaptureKind::Combo,
            // Chosen with the on-screen keyboard.
            CaptureTarget::Bind(_) | CaptureTarget::Mantra(_) | CaptureTarget::StepKey { .. } => {
                CaptureKind::Picker
            }
        }
    }
}

struct PendingCapture {
    token: u64,
    target: CaptureTarget,
    /// Keyboard events the hook had seen when the capture started.
    keyboard_seen: u64,
}

enum Dialog {
    NewProfile { name: String, copy_of: Option<u64> },
    RenameProfile { id: u64, name: String },
    DeleteProfile { id: u64 },
    DeleteMacro { id: u64 },
    Message { title: String, text: String },
    UpdateReady { version: String },
}

/// State of the automatic update check.
enum UpdateState {
    Idle,
    Checking,
    Done(update::Outcome),
}

struct Toast {
    level: Level,
    text: String,
    at: Instant,
}

pub struct App {
    dir: PathBuf,
    cfg: Config,
    runtime: Runtime,
    _tray: Option<Tray>,
    link: TrayLink,
    own_window: isize,
    status: Status,
    status_version: u64,
    tab: Tab,
    selected: Option<u64>,
    search: String,
    capture: Option<PendingCapture>,
    next_token: u64,
    dialog: Option<Dialog>,
    first_run: bool,
    toasts: Vec<Toast>,
    save_due: Option<Instant>,
    save_error: Option<String>,
    sent_config: Option<EngineConfig>,
    windows: Vec<WindowInfo>,
    preview_macro: Option<u64>,
    applied_zoom: f32,
    /// Zoom slider value while it is being dragged (applied on release).
    zoom_drag: Option<i32>,
    update: UpdateState,
    /// Results of the update checks, which run on their own threads.
    update_results: (Sender<update::Outcome>, Receiver<update::Outcome>),
    /// The setting "Update automatically", for the background thread.
    auto_update: Arc<AtomicBool>,
    /// Last scan for a Roblox window (automatic detection).
    roblox_scan: Option<Instant>,
    engine_dead: bool,
    /// The running permission setup, see `access_notice`.
    #[cfg(target_os = "linux")]
    input_setup: Option<std::process::Child>,
}

/// Shown after a window title. Some Linux windows have no process id.
fn pid_text(pid: u32) -> String {
    if pid == 0 {
        String::new()
    } else {
        format!(" · PID {pid}")
    }
}

fn initial_status() -> Status {
    Status {
        mode: Mode::Paused,
        emergency_latched: false,
        target: None,
        target_focused: false,
        own_focused: false,
        running: None,
        capture: None,
        last_cancel: None,
        test: TestView::default(),
    }
}

impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        dir: PathBuf,
        loaded: storage::Loaded,
    ) -> Result<App, String> {
        theme::install_fonts(&cc.egui_ctx);
        theme::apply(&cc.egui_ctx);
        cc.egui_ctx.set_zoom_factor(loaded.config.settings.zoom);

        let own_window = {
            use raw_window_handle::{HasWindowHandle, RawWindowHandle};
            match cc.window_handle().map(|h| h.as_raw()) {
                #[cfg(windows)]
                Ok(RawWindowHandle::Win32(w)) => w.hwnd.get(),
                #[cfg(target_os = "linux")]
                Ok(RawWindowHandle::Xlib(w)) => w.window as isize,
                #[cfg(target_os = "linux")]
                Ok(RawWindowHandle::Xcb(w)) => w.window.get() as isize,
                _ => 0,
            }
        };
        let link = TrayLink::default();
        link.set_app_window(own_window);
        link.set_minimize_to_tray(loaded.config.settings.minimize_to_tray);

        let ctx = cc.egui_ctx.clone();
        let tray_link = link.clone();
        let runtime = Runtime::start(Box::new(move |status: &Status| {
            tray_link.set_state(status.kind());
            ctx.request_repaint();
        }))?;
        runtime.send(Command::SetOwnWindow(own_window));
        let tray = Tray::start(link.clone(), runtime.sender()).ok();

        let mut app = App {
            dir,
            first_run: !loaded.config.settings.first_run_done,
            applied_zoom: loaded.config.settings.zoom,
            zoom_drag: None,
            update: UpdateState::Idle,
            update_results: std::sync::mpsc::channel(),
            auto_update: Arc::default(),
            roblox_scan: None,
            cfg: loaded.config,
            runtime,
            _tray: tray,
            link,
            own_window,
            status: initial_status(),
            status_version: 0,
            tab: Tab::Macros,
            selected: None,
            search: String::new(),
            capture: None,
            next_token: 1,
            dialog: None,
            toasts: Vec::new(),
            save_due: None,
            save_error: None,
            sent_config: None,
            windows: Vec::new(),
            preview_macro: None,
            engine_dead: false,
            #[cfg(target_os = "linux")]
            input_setup: None,
        };
        if app._tray.is_none() {
            if cfg!(windows) {
                app.toast(
                    Level::Warning,
                    "The notification-area icon could not be created.",
                );
            } else {
                app.toast(
                    Level::Info,
                    "This desktop has no notification area (GNOME needs the AppIndicator \
                     extension), so there is no tray icon.",
                );
            }
        }
        if !loaded.notices.is_empty() {
            app.dialog = Some(Dialog::Message {
                title: "Configuration".into(),
                text: loaded.notices.join("\n\n"),
            });
            app.changed();
        }
        if loaded.first_start {
            app.changed();
        }
        update::remove_previous();
        app.start_auto_update(&cc.egui_ctx);
        app.selected = app.cfg.active().macros.first().map(|m| m.id);
        app.refresh_windows();
        app.sync_engine();
        Ok(app)
    }

    // ------------------------------------------------------------ helpers

    fn toast(&mut self, level: Level, text: impl Into<String>) {
        self.toasts.push(Toast {
            level,
            text: text.into(),
            at: Instant::now(),
        });
        if self.toasts.len() > 4 {
            self.toasts.remove(0);
        }
    }

    /// Marks the configuration as modified (debounced save).
    fn changed(&mut self) {
        self.save_due = Some(Instant::now() + SAVE_DELAY);
    }

    fn save_now(&mut self) {
        self.save_due = None;
        match storage::save(&self.dir, &self.cfg) {
            Ok(()) => self.save_error = None,
            Err(e) => {
                let msg = format!("Could not save the configuration: {e}");
                if self.save_error.as_deref() != Some(msg.as_str()) {
                    self.toast(Level::Error, msg.clone());
                }
                self.save_error = Some(msg);
            }
        }
    }

    fn sync_engine(&mut self) {
        let cfg = profile::engine_config(self.cfg.active(), &self.cfg.settings.hotkeys);
        if self.sent_config.as_ref() != Some(&cfg) {
            self.runtime.send(Command::SetConfig(cfg.clone()));
            self.sent_config = Some(cfg);
        }
    }

    fn refresh_windows(&mut self) {
        self.windows = window_list::list(self.cfg.settings.show_all_windows);
    }

    /// With automatic detection on: once a second while no game window is
    /// selected, selects the Roblox window if there is exactly one and turns
    /// macros on. A manual pause (F8) or switch-off is not undone while the
    /// window stays selected, and an emergency stop is always respected.
    fn auto_detect_roblox(&mut self, ctx: &egui::Context) {
        if !self.cfg.settings.auto_roblox || self.engine_dead {
            return;
        }
        ctx.request_repaint_after(ROBLOX_SCAN);
        if self.status.target.is_some()
            || self.roblox_scan.is_some_and(|t| t.elapsed() < ROBLOX_SCAN)
        {
            return;
        }
        self.roblox_scan = Some(Instant::now());
        let found: Vec<_> = window_list::list(false)
            .into_iter()
            .filter(|w| w.is_roblox)
            .collect();
        let [w] = found.as_slice() else {
            return;
        };
        self.runtime.send(Command::SetTarget(Some(w.target())));
        if self.tab != Tab::Test && self.status.kind() != StatusKind::EmergencyStop {
            self.set_mode(Mode::Live);
            self.toast(Level::Info, "Roblox detected: macros are on.");
        } else {
            self.toast(Level::Info, "Roblox detected and selected.");
        }
        self.refresh_windows();
    }

    fn set_mode(&mut self, mode: Mode) {
        self.runtime.send(Command::SetMode(mode));
    }

    fn start_capture(&mut self, target: CaptureTarget) {
        let token = self.next_token;
        self.next_token += 1;
        self.runtime.send(Command::StartCapture {
            token,
            kind: target.kind(),
        });
        self.capture = Some(PendingCapture {
            token,
            target,
            keyboard_seen: runtime::keyboard_events_seen(),
        });
    }

    /// Ends the capture with a result chosen in Deepbind's window (on-screen
    /// keyboard or a key the window received) instead of by the hook.
    fn finish_capture_here(&mut self, result: CaptureResult) {
        if let Some(token) = self.capture.as_ref().map(|c| c.token) {
            self.runtime.send(Command::CancelCapture);
            self.finish_capture(token, result);
        }
    }

    fn cancel_capture(&mut self) {
        if self.capture.take().is_some() {
            self.runtime.send(Command::CancelCapture);
        }
    }

    fn capturing(&self, target: CaptureTarget) -> bool {
        self.capture.as_ref().is_some_and(|c| c.target == target)
    }

    /// Text for a capture button: the live combination while capturing.
    fn capture_text(&self, current: String) -> String {
        match &self.status.capture {
            Some((_, _, true)) => "Release the button…".to_string(),
            Some((kind, mods, false)) => {
                let m: Vec<&str> = mods.labels().collect();
                if *kind == CaptureKind::Combo && !m.is_empty() {
                    format!("{} + …", m.join(" + "))
                } else {
                    "Press a key or button…".to_string()
                }
            }
            None => current,
        }
    }

    fn select_profile(&mut self, id: u64) {
        if self.cfg.settings.active_profile != id {
            self.cancel_capture();
            self.cfg.settings.active_profile = id;
            self.selected = self.cfg.active().macros.first().map(|m| m.id);
            self.preview_macro = None;
            self.changed();
        }
    }

    // ------------------------------------------------------------ updates

    /// Checks GitHub in the background and installs a newer release.
    fn check_for_update(&mut self, ctx: &egui::Context) {
        if matches!(self.update, UpdateState::Checking) {
            return;
        }
        let tx = self.update_results.0.clone();
        let ctx = ctx.clone();
        let started = std::thread::Builder::new()
            .name("update".into())
            .spawn(move || {
                let _ = tx.send(update::check_and_install());
                ctx.request_repaint();
            });
        self.update = match started {
            Ok(_) => UpdateState::Checking,
            Err(e) => UpdateState::Done(update::Outcome::Failed(e.to_string())),
        };
    }

    /// Checks now and then every few hours, while the setting is on and until
    /// an update is installed. On its own thread, because the interface does
    /// not run while the window is hidden.
    fn start_auto_update(&mut self, ctx: &egui::Context) {
        let on = self.cfg.settings.auto_update;
        self.auto_update.store(on, Ordering::Relaxed);
        if on {
            self.check_for_update(ctx);
        }
        let (tx, ctx) = (self.update_results.0.clone(), ctx.clone());
        let enabled = self.auto_update.clone();
        let _ = std::thread::Builder::new()
            .name("auto-update".into())
            .spawn(move || loop {
                std::thread::sleep(update::CHECK_INTERVAL);
                if !enabled.load(Ordering::Relaxed) {
                    continue;
                }
                let outcome = update::check_and_install();
                let installed = matches!(outcome, update::Outcome::Installed(_));
                if tx.send(outcome).is_err() {
                    return;
                }
                ctx.request_repaint();
                if installed {
                    return;
                }
            });
    }

    fn pull_update(&mut self) {
        let Ok(outcome) = self.update_results.1.try_recv() else {
            return;
        };
        if matches!(self.update, UpdateState::Done(update::Outcome::Installed(_))) {
            // Already announced.
            return;
        }
        if let update::Outcome::Installed(v) = &outcome {
            if self.dialog.is_none() {
                self.dialog = Some(Dialog::UpdateReady { version: v.clone() });
            } else {
                self.toast(
                    Level::Info,
                    format!("Deepbind {v} is installed. Restart from Settings to use it."),
                );
            }
        }
        self.update = UpdateState::Done(outcome);
    }

    /// Starts the updated executable and closes this one.
    fn restart_for_update(&mut self, ctx: &egui::Context) {
        let started = update::exe_path()
            .ok_or(std::io::ErrorKind::NotFound.into())
            .and_then(|exe| {
                std::process::Command::new(exe)
                    .arg(instance::AFTER_UPDATE_ARG)
                    .spawn()
            });
        match started {
            Ok(_) => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Err(e) => self.toast(
                Level::Warning,
                format!("Deepbind could not be restarted ({e}). Close it and start it again."),
            ),
        }
    }

    /// Text and actions for the Settings tab.
    pub(super) fn update_controls(&mut self, ui: &mut egui::Ui) {
        let mut on = self.cfg.settings.auto_update;
        if ui
            .checkbox(&mut on, "Update automatically")
            .on_hover_text(format!(
                "On start and every few hours, checks the releases of github.com/{} and installs a newer version. It is used after a restart.",
                update::REPO
            ))
            .changed()
        {
            self.cfg.settings.auto_update = on;
            self.auto_update.store(on, Ordering::Relaxed);
            self.changed();
        }
        ui.horizontal(|ui| {
            let can_check = !matches!(
                self.update,
                UpdateState::Checking | UpdateState::Done(update::Outcome::Installed(_))
            );
            if ui
                .add_enabled(can_check, egui::Button::new("Check now"))
                .clicked()
            {
                self.check_for_update(ui.ctx());
            }
            let text = match &self.update {
                UpdateState::Idle => format!("Version {}", env!("CARGO_PKG_VERSION")),
                UpdateState::Checking => "Checking…".to_string(),
                UpdateState::Done(update::Outcome::UpToDate) => {
                    format!("Version {} is the latest.", env!("CARGO_PKG_VERSION"))
                }
                UpdateState::Done(update::Outcome::Installed(v)) => {
                    format!("Version {v} is installed.")
                }
                UpdateState::Done(update::Outcome::Failed(e)) => format!("Update failed: {e}"),
            };
            ui.label(text);
        });
        if let UpdateState::Done(update::Outcome::Installed(_)) = self.update {
            if ui.add(theme::primary("Restart now")).clicked() {
                self.restart_for_update(ui.ctx());
            }
        }
    }

    // -------------------------------------------------------- engine sync

    fn pull_engine_state(&mut self) {
        if let Some((version, status, notices)) = self.runtime.take_update(self.status_version) {
            self.status_version = version;
            if let Some(s) = status {
                self.status = s;
            }
            for n in notices {
                match n {
                    Notice::Message { level, text } => self.toast(level, text),
                    Notice::Capture { token, result } => self.finish_capture(token, result),
                }
            }
        }
        if !self.engine_dead && !self.runtime.is_alive() {
            self.engine_dead = true;
            self.dialog = Some(Dialog::Message {
                title: "Engine stopped".into(),
                text: "The macro engine stopped unexpectedly and every key it held was released. \
                       Restart Deepbind. Details are in crash.log in the data folder."
                    .into(),
            });
        }
    }

    fn finish_capture(&mut self, token: u64, result: CaptureResult) {
        let Some(pending) = self.capture.take_if(|c| c.token == token) else {
            return;
        };
        let hk = match result {
            CaptureResult::Cancelled => return,
            CaptureResult::Cleared => None,
            CaptureResult::Captured(hk) => Some(hk),
        };
        match pending.target {
            CaptureTarget::Trigger(id) => {
                let on =
                    hk.is_some() && self.cfg.active().macro_by_id(id).is_some_and(|m| m.enabled);
                self.update_macro_binding(id, hk, on);
            }
            CaptureTarget::Bind(a) => {
                self.cfg
                    .active_mut()
                    .binds
                    .set_action(a, hk.map(|h| h.input()));
                self.changed();
            }
            CaptureTarget::Mantra(slot) => {
                if let Some(b) = self
                    .cfg
                    .active_mut()
                    .binds
                    .mantras
                    .get_mut(slot as usize - 1)
                {
                    *b = hk.map(|h| h.input());
                }
                self.changed();
            }
            CaptureTarget::StepKey { macro_id, step } => {
                if let Some(hk) = hk {
                    if let Some(m) = self.cfg.active_mut().macro_by_id_mut(macro_id) {
                        macros::set_step_target(m, step, profile::Target::Key(hk.input()));
                    }
                    self.changed();
                }
            }
            CaptureTarget::Global(kind) => {
                let Some(hk) = hk else {
                    self.toast(
                        Level::Warning,
                        "Global commands cannot be cleared; choose another shortcut.",
                    );
                    return;
                };
                let g = self.cfg.settings.hotkeys;
                let other = if kind == GlobalKind::Pause {
                    g.emergency
                } else {
                    g.pause
                };
                match profile::check_global_hotkey(hk, other, &self.cfg.profiles) {
                    Ok(()) => {
                        if kind == GlobalKind::Pause {
                            self.cfg.settings.hotkeys.pause = hk;
                        } else {
                            self.cfg.settings.hotkeys.emergency = hk;
                        }
                        self.changed();
                    }
                    Err(e) => self.toast(Level::Error, e),
                }
            }
        }
    }

    fn set_enabled(&mut self, id: u64, on: bool) {
        if let Some(m) = self.cfg.active().macro_by_id(id) {
            self.update_macro_binding(id, m.trigger, on);
        }
    }

    fn update_macro_binding(&mut self, id: u64, trigger: Option<Hotkey>, on: bool) -> bool {
        let globals = self.cfg.settings.hotkeys;
        match self
            .cfg
            .active_mut()
            .set_macro_binding(id, trigger, on, &globals)
        {
            Ok(replaced) => {
                if let Some(name) = replaced {
                    self.toast(
                        Level::Info,
                        format!("\"{name}\" was switched off and kept its trigger."),
                    );
                }
                self.changed();
                true
            }
            Err(error) => {
                self.toast(Level::Warning, error);
                false
            }
        }
    }

    // -------------------------------------------------------- profiles

    fn profile_names(&self, except: Option<u64>) -> Vec<String> {
        self.cfg
            .profiles
            .iter()
            .filter(|p| Some(p.id) != except)
            .map(|p| p.name.clone())
            .collect()
    }

    fn unique_profile_name(&self, name: &str, except: Option<u64>) -> String {
        let names = self.profile_names(except);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        profile::unique_name(name, &refs)
    }

    fn import_profile(&mut self) {
        if self.cfg.profiles.len() >= MAX_PROFILES {
            self.toast(Level::Warning, format!("At most {MAX_PROFILES} profiles."));
            return;
        }
        let Some(path) = dialogs::open_profile(self.own_window) else {
            return;
        };
        let text = match std::fs::metadata(&path) {
            Ok(m) if m.len() > MAX_IMPORT_BYTES => {
                Err("The file is too large to be a Deepbind profile.".to_string())
            }
            Ok(_) => {
                std::fs::read_to_string(&path).map_err(|e| format!("Could not read the file: {e}"))
            }
            Err(e) => Err(format!("Could not read the file: {e}")),
        };
        let names = self.profile_names(None);
        let refs: Vec<&str> = names.iter().map(String::as_str).collect();
        let result =
            text.and_then(|t| profile::import_profile(&t, &self.cfg.settings.hotkeys, &refs));
        match result {
            Ok((p, notes)) => {
                let name = p.name.clone();
                let id = p.id;
                self.cfg.profiles.push(p);
                self.select_profile(id);
                let mut text = format!(
                    "Imported \"{name}\". Every macro is switched off; review them before use."
                );
                for n in notes {
                    text.push_str("\n\n");
                    text.push_str(&n);
                }
                self.dialog = Some(Dialog::Message {
                    title: "Profile imported".into(),
                    text,
                });
                self.changed();
            }
            Err(e) => {
                self.dialog = Some(Dialog::Message {
                    title: "Import failed".into(),
                    text: e,
                })
            }
        }
    }

    fn export_profile(&mut self) {
        let p = self.cfg.active();
        let suggested: String = p
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || c == ' ' || c == '-' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let json = profile::export_profile(p);
        let Some(path) =
            dialogs::save_profile(self.own_window, &format!("{suggested}.deepbind.json"))
        else {
            return;
        };
        match std::fs::write(&path, json) {
            Ok(()) => self.toast(Level::Info, format!("Exported to {}", path.display())),
            Err(e) => self.toast(
                Level::Error,
                format!("Could not write {}: {e}", path.display()),
            ),
        }
    }

    // ---------------------------------------------------------- top bar

    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top")
            .frame(
                egui::Frame::new()
                    .fill(theme::BAR)
                    .inner_margin(egui::Margin::symmetric(14, 10)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    theme::logo(ui, 30.0);
                    ui.label(bold("Deepbind", 20.0).color(Color32::WHITE));
                    ui.add_space(14.0);
                    self.profile_controls(ui);
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        self.master_switch(ui);
                        ui.add_space(6.0);
                        let kind = self.status.kind();
                        let text = match kind {
                            StatusKind::EmergencyStop => "Paused · emergency stop",
                            k => k.label(),
                        };
                        theme::status_pill(ui, kind, text);
                    });
                });
                ui.add_space(6.0);
                // Wraps instead of clipping when the window is narrow.
                ui.horizontal_wrapped(|ui| {
                    self.side_button(ui, Input::MOUSE4);
                    ui.add_space(10.0);
                    self.side_button(ui, Input::MOUSE5);
                    ui.add_space(10.0);
                    ui.separator();
                    self.window_picker(ui);
                });
                ui.add_space(4.0);
                let g = self.cfg.settings.hotkeys;
                ui.horizontal_wrapped(|ui| {
                    ui.label(weak(format!(
                        "Press {} to pause before typing in the Roblox chat · {} = emergency stop (works everywhere).",
                        g.pause.label(),
                        g.emergency.label()
                    )));
                    ui.label(
                        RichText::new(
                            "Macros can lead to sanctions; check the current rules of the experience and of Roblox.",
                        )
                        .color(theme::WARNING)
                        .size(12.5),
                    );
                });
            });
    }

    fn profile_controls(&mut self, ui: &mut egui::Ui) {
        ui.label(weak("Profile"));
        let active = self.cfg.settings.active_profile;
        let mut choice = active;
        egui::ComboBox::from_id_salt("profile")
            .selected_text(bold(self.cfg.active().name.clone(), 14.5))
            .width(170.0)
            .show_ui(ui, |ui| {
                for p in &self.cfg.profiles {
                    ui.selectable_value(&mut choice, p.id, p.name.clone());
                }
            });
        if choice != active {
            self.select_profile(choice);
        }
        let full = self.cfg.profiles.len() >= MAX_PROFILES;
        ui.menu_button("Profiles ⏷", |ui| {
            if ui
                .add_enabled(!full, egui::Button::new("New profile…"))
                .clicked()
            {
                self.dialog = Some(Dialog::NewProfile {
                    name: self.unique_profile_name("New build", None),
                    copy_of: None,
                });
                ui.close();
            }
            if ui
                .add_enabled(!full, egui::Button::new("Copy this profile…"))
                .clicked()
            {
                let p = self.cfg.active();
                self.dialog = Some(Dialog::NewProfile {
                    name: self.unique_profile_name(&format!("{} (copy)", p.name), None),
                    copy_of: Some(p.id),
                });
                ui.close();
            }
            if ui.button("Rename…").clicked() {
                let p = self.cfg.active();
                self.dialog = Some(Dialog::RenameProfile {
                    id: p.id,
                    name: p.name.clone(),
                });
                ui.close();
            }
            let can_delete = self.cfg.profiles.len() > 1;
            if ui
                .add_enabled(can_delete, egui::Button::new("Delete…"))
                .clicked()
            {
                self.dialog = Some(Dialog::DeleteProfile {
                    id: self.cfg.active().id,
                });
                ui.close();
            }
            ui.separator();
            if ui
                .add_enabled(!full, egui::Button::new("Import…"))
                .clicked()
            {
                ui.close();
                self.import_profile();
            }
            if ui.button("Export…").clicked() {
                ui.close();
                self.export_profile();
            }
        });
    }

    fn master_switch(&mut self, ui: &mut egui::Ui) {
        let in_test = self.tab == Tab::Test;
        let mut on = self.status.mode == Mode::Live;
        let resp = ui
            .add_enabled_ui(!in_test && !self.engine_dead, |ui| {
                theme::switch(ui, &mut on)
            })
            .inner;
        let resp = if in_test {
            resp.on_disabled_hover_text("Leave the Test mode tab to enable macros.")
        } else {
            resp.on_hover_text(
                "Master switch. It always starts off. F8 toggles it; F12 stops everything.",
            )
        };
        if resp.changed() {
            if on {
                self.set_mode(Mode::Live);
                if self.status.target.is_none() {
                    self.toast(
                        Level::Info,
                        "Macros enabled. Select the Roblox window to activate them.",
                    );
                }
                if self
                    .sent_config
                    .as_ref()
                    .is_some_and(|c| c.macros.is_empty())
                {
                    self.toast(Level::Info, "No macro is switched on in this profile.");
                }
            } else {
                self.set_mode(Mode::Paused);
            }
        }
        ui.label(bold("Enable macros", 14.5));
    }

    fn side_button(&mut self, ui: &mut egui::Ui, input: Input) {
        let hk = Hotkey::plain(input);
        let p = self.cfg.active();
        let selection = ui.make_persistent_id(("side-selection", p.id, input.id()));
        let preferred = ui.data(|data| data.get_temp::<u64>(selection));
        let current = p
            .macros
            .iter()
            .filter(|m| m.trigger == Some(hk))
            .min_by_key(|m| (!m.enabled, Some(m.id) != preferred))
            .map(|m| (m.id, m.name.clone(), m.enabled));
        ui.label(bold(input.label(), 14.0).color(theme::ACCENT));
        let before = current.as_ref().map(|c| c.0);
        let mut choice = before;
        let active = current.as_ref().is_some_and(|c| c.2);
        let text = match &current {
            Some((_, name, _)) => name.clone(),
            None => "Unassigned".to_string(),
        };
        egui::ComboBox::from_id_salt(("side", input.id()))
            .selected_text(text)
            .width(150.0)
            .show_ui(ui, |ui| {
                if active {
                    ui.selectable_value(&mut choice, None, "Switch button off");
                }
                for m in &p.macros {
                    let label = if m.enabled {
                        m.name.clone()
                    } else {
                        format!("{} (off)", m.name)
                    };
                    ui.selectable_value(&mut choice, Some(m.id), label);
                }
            })
            .response
            .on_hover_text("Choose a macro for this button. If the button is on, this switches to the chosen macro. Other macros keep their triggers.");
        if choice != before {
            if let Some(id) = choice {
                let on = active || p.macro_by_id(id).is_some_and(|m| m.enabled);
                if self.update_macro_binding(id, Some(hk), on) {
                    ui.data_mut(|data| data.insert_temp(selection, id));
                }
            } else if let Some(id) = before {
                self.set_enabled(id, false);
            }
            return;
        }
        if let Some((id, _, enabled)) = current {
            let mut on = enabled;
            if theme::switch(ui, &mut on)
                .on_hover_text("Switch this macro on or off")
                .changed()
            {
                self.set_enabled(id, on);
            }
        }
    }

    fn window_picker(&mut self, ui: &mut egui::Ui) {
        ui.label(weak("Game window"));
        let selected = self.status.target.clone();
        let text = match &selected {
            Some(t) => format!("{}{}", t.title, pid_text(t.pid)),
            None => "Not selected".to_string(),
        };
        // A Roblox window was found but not chosen yet: leave room for the
        // "Use Roblox window" button.
        let offer = selected.is_none() && self.windows.len() == 1 && self.windows[0].is_roblox;
        let resp = egui::ComboBox::from_id_salt("target")
            .selected_text(text)
            .width(if offer { 150.0 } else { 230.0 })
            .show_ui(ui, |ui| {
                if self.windows.is_empty() {
                    ui.label(weak(if self.cfg.settings.show_all_windows {
                        "No window found."
                    } else {
                        "No Roblox window found. Start Roblox and open this list again."
                    }));
                }
                let mut pick = None;
                for w in &self.windows {
                    let is_sel = selected.as_ref().is_some_and(|t| t.hwnd == w.hwnd);
                    let label = format!(
                        "{}{}{}",
                        if w.is_roblox { "" } else { "[other] " },
                        w.title,
                        pid_text(w.pid)
                    );
                    if ui.selectable_label(is_sel, label).clicked() {
                        pick = Some(Some(w.target()));
                    }
                }
                if selected.is_some() {
                    ui.separator();
                    if ui.button("Clear selection").clicked() {
                        pick = Some(None);
                    }
                }
                pick
            });
        if resp.response.clicked() {
            self.refresh_windows();
        }
        if let Some(Some(pick)) = resp.inner {
            self.runtime.send(Command::SetTarget(pick));
        }
        resp.response.on_hover_text(
            "Macros only run while this window is in front. The window alone does not identify \
             which experience you are in. If it closes, the selection is cleared and macros pause.",
        );
        if ui
            .button("⟳")
            .on_hover_text("Refresh the window list")
            .clicked()
        {
            self.refresh_windows();
        }
        if offer {
            let w = self.windows[0].clone();
            if ui
                .add(theme::primary("Use Roblox window"))
                .on_hover_text(format!("{}{}", w.title, pid_text(w.pid)))
                .clicked()
            {
                self.runtime.send(Command::SetTarget(Some(w.target())));
            }
        }
    }

    // ------------------------------------------------------- status bar

    fn status_bar(&mut self, ctx: &egui::Context) {
        self.toasts.retain(|t| t.at.elapsed() < TOAST_TIME);
        egui::TopBottomPanel::bottom("status")
            .frame(
                egui::Frame::new()
                    .fill(theme::BAR)
                    .inner_margin(egui::Margin::symmetric(14, 6)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if let Some(t) = self.toasts.last() {
                        let (c, icon) = match t.level {
                            Level::Info => (theme::ACCENT, "ℹ"),
                            Level::Warning => (theme::WARNING, "⚠"),
                            Level::Error => (theme::ERROR, "✖"),
                        };
                        theme::message(ui, c, icon, &t.text);
                    } else if let Some(running) = &self.status.running {
                        ui.label(weak(format!("Running: {running}")));
                    } else if let Some(c) = &self.status.last_cancel {
                        ui.label(weak(c.clone()));
                    } else {
                        ui.label(weak("Ready."));
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if let Some(e) = &self.save_error {
                            ui.label(RichText::new("Not saved").color(theme::ERROR))
                                .on_hover_text(e.clone());
                        } else if self.save_due.is_some() {
                            ui.label(weak("Saving…"));
                        } else {
                            ui.label(weak("Saved"));
                        }
                    });
                });
            });
        if let Some(t) = self.toasts.first() {
            ctx.request_repaint_after(
                TOAST_TIME.saturating_sub(t.at.elapsed()) + Duration::from_millis(50),
            );
        }
    }

    // ---------------------------------------------------------- dialogs

    fn dialogs(&mut self, ctx: &egui::Context) {
        if self.first_run {
            let mut close = false;
            egui::Modal::new(egui::Id::new("first_run")).show(ctx, |ui| {
                ui.set_max_width(560.0);
                ui.heading("Welcome to Deepbind");
                ui.add_space(6.0);
                settings::first_run_text(ui, &self.cfg.settings.hotkeys);
                ui.add_space(10.0);
                if ui.add(theme::primary("I understand")).clicked() {
                    close = true;
                }
            });
            if close {
                self.first_run = false;
                self.cfg.settings.first_run_done = true;
                self.changed();
            }
            return;
        }
        let Some(mut dialog) = self.dialog.take() else {
            return;
        };
        let keep = if matches!(
            dialog,
            Dialog::NewProfile { .. } | Dialog::RenameProfile { .. }
        ) {
            self.name_dialog(ctx, &mut dialog)
        } else {
            self.simple_dialog(ctx, &dialog)
        };
        if keep && self.dialog.is_none() {
            self.dialog = Some(dialog);
        }
    }

    /// Message and confirmation dialogs. Returns whether the
    /// dialog stays open.
    fn simple_dialog(&mut self, ctx: &egui::Context, dialog: &Dialog) -> bool {
        let mut keep = true;
        let modal = egui::Modal::new(egui::Id::new("dialog")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            match dialog {
                Dialog::Message { title, text } => {
                    ui.heading(title);
                    ui.add_space(4.0);
                    ui.label(text);
                    ui.add_space(8.0);
                    if ui.add(theme::primary("OK")).clicked() {
                        keep = false;
                    }
                }
                Dialog::UpdateReady { version } => {
                    ui.heading("Update installed");
                    ui.add_space(4.0);
                    ui.label(format!(
                        "Deepbind {version} was downloaded and installed. Restart to use it; \
                         your profiles and settings are kept."
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::primary("Restart now")).clicked() {
                            self.restart_for_update(ctx);
                            keep = false;
                        }
                        if ui.button("Later").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::NewProfile { .. } | Dialog::RenameProfile { .. } => {}
                Dialog::DeleteProfile { id } => {
                    let name = self.cfg.profiles.iter().find(|p| p.id == *id).map(|p| p.name.clone());
                    ui.heading("Delete profile");
                    ui.label(format!(
                        "Delete \"{}\" and all its macros? This cannot be undone (export it first to keep a copy).",
                        name.unwrap_or_default()
                    ));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::danger("Delete")).clicked() {
                            let id = *id;
                            self.cfg.profiles.retain(|p| p.id != id);
                            let first = self.cfg.profiles[0].id;
                            self.select_profile(first);
                            self.changed();
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
                Dialog::DeleteMacro { id } => {
                    let name = self.cfg.active().macro_by_id(*id).map(|m| m.name.clone());
                    ui.heading("Delete macro");
                    ui.label(format!("Delete \"{}\"?", name.unwrap_or_default()));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.add(theme::danger("Delete")).clicked() {
                            let id = *id;
                            let p = self.cfg.active_mut();
                            let idx = p.macros.iter().position(|m| m.id == id);
                            p.macros.retain(|m| m.id != id);
                            let next = idx.and_then(|i| p.macros.get(i.min(p.macros.len().saturating_sub(1))));
                            self.selected = next.map(|m| m.id);
                            self.changed();
                            keep = false;
                        }
                        if ui.button("Cancel").clicked() {
                            keep = false;
                        }
                    });
                }
            }
        });
        if modal.should_close() {
            keep = false;
        }
        keep
    }

    /// New / copy / rename profile dialogs (with a name field). Returns
    /// whether the dialog stays open.
    fn name_dialog(&mut self, ctx: &egui::Context, dialog: &mut Dialog) -> bool {
        let mut keep = true;
        match dialog {
            Dialog::NewProfile { name, copy_of } => {
                let mut result = None;
                egui::Modal::new(egui::Id::new("name_dialog")).show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.heading(if copy_of.is_some() { "Copy profile" } else { "New profile" });
                    ui.label(weak(if copy_of.is_some() {
                        "The copy keeps the game binds and macros."
                    } else {
                        "New profiles start with the suggested game binds and all nine macros switched off."
                    }));
                    let r = ui.add(egui::TextEdit::singleline(name).char_limit(profile::MAX_NAME_CHARS));
                    r.request_focus();
                    ui.horizontal(|ui| {
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.add(theme::primary("Create")).clicked() || enter {
                            result = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            result = Some(false);
                        }
                    });
                });
                if let Some(ok) = result {
                    keep = false;
                    if ok {
                        let n = self.unique_profile_name(name, None);
                        let p = match copy_of
                            .and_then(|id| self.cfg.profiles.iter().find(|p| p.id == id))
                        {
                            Some(src) => src.copy_named(&n),
                            None => Profile::new(&n, &Template::ALL),
                        };
                        let id = p.id;
                        self.cfg.profiles.push(p);
                        self.select_profile(id);
                        self.changed();
                    }
                }
            }
            Dialog::RenameProfile { id, name } => {
                let mut result = None;
                egui::Modal::new(egui::Id::new("name_dialog")).show(ctx, |ui| {
                    ui.set_max_width(420.0);
                    ui.heading("Rename profile");
                    let r = ui
                        .add(egui::TextEdit::singleline(name).char_limit(profile::MAX_NAME_CHARS));
                    r.request_focus();
                    ui.horizontal(|ui| {
                        let enter = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                        if ui.add(theme::primary("Rename")).clicked() || enter {
                            result = Some(true);
                        }
                        if ui.button("Cancel").clicked() {
                            result = Some(false);
                        }
                    });
                });
                if let Some(ok) = result {
                    keep = false;
                    if ok {
                        let n = self.unique_profile_name(name, Some(*id));
                        if let Some(p) = self.cfg.profiles.iter_mut().find(|p| p.id == *id) {
                            p.name = n;
                        }
                        self.changed();
                    }
                }
            }
            _ => keep = false,
        }
        keep
    }

    /// Shown while Deepbind has no permission for the input devices.
    #[cfg(target_os = "linux")]
    fn access_notice(&mut self, ui: &mut egui::Ui) {
        use crate::platform::{runtime::InputAccess, setup};
        if self.input_setup.as_mut().is_some_and(|c| {
            // Collects the finished process; a failure leaves the notice.
            !matches!(c.try_wait(), Ok(None))
        }) {
            self.input_setup = None;
        }
        let problem = match runtime::input_access() {
            InputAccess::Ok => return,
            InputAccess::CannotRead => "Deepbind may not read the keyboard and mouse yet.",
            InputAccess::CannotSend => "Deepbind may not send keys and clicks yet.",
        };
        let command = setup::command();
        theme::callout(ui, theme::WARNING, |ui| {
            ui.label(bold(problem, 14.0).color(theme::WARNING));
            ui.label(
                "Macros do not work until you allow it once, with your administrator password. \
                 This lets programs you run read your keyboards and mice and send input.",
            );
            ui.horizontal_wrapped(|ui| {
                let waiting = self.input_setup.is_some();
                if ui
                    .add_enabled(!waiting, theme::primary("Allow input access"))
                    .on_hover_text("Installs a udev rule for the user who is logged in.")
                    .clicked()
                {
                    match setup::run_as_admin() {
                        Ok(child) => self.input_setup = Some(child),
                        Err(e) => self.toast(
                            Level::Warning,
                            format!("The password prompt could not be opened ({e}). Use the command instead."),
                        ),
                    }
                }
                ui.label(weak("or run in a terminal:"));
                ui.label(egui::RichText::new(&command).monospace());
                if ui.button("Copy").clicked() {
                    ui.ctx().copy_text(command);
                }
            });
        });
        ui.add_space(6.0);
        ui.ctx().request_repaint_after(Duration::from_secs(1));
    }

    fn tab_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            for (tab, label) in [
                (Tab::Macros, "Macros"),
                (Tab::Binds, "Game binds"),
                (Tab::Test, "Test mode"),
                (Tab::Settings, "Settings & about"),
            ] {
                let selected = self.tab == tab;
                let text = if selected {
                    bold(label, 15.0).color(Color32::WHITE)
                } else {
                    RichText::new(label).size(15.0).color(theme::WEAK)
                };
                let resp = ui
                    .add(egui::Button::selectable(selected, text).min_size(egui::vec2(0.0, 30.0)));
                if resp.clicked() && !selected {
                    self.switch_tab(tab);
                }
            }
        });
        ui.separator();
    }

    fn switch_tab(&mut self, tab: Tab) {
        self.cancel_capture();
        if self.tab == Tab::Test {
            // Leaving the test always returns to Paused.
            self.set_mode(Mode::Paused);
        }
        if tab == Tab::Test {
            self.set_mode(Mode::Test);
        }
        self.tab = tab;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.pull_engine_state();
        self.pull_update();
        self.auto_detect_roblox(ctx);
        // Before any widget reads the keyboard.
        self.take_window_keys(ctx);

        // Keep the zoom setting in sync (Ctrl +/- also changes it).
        let zoom = ctx.zoom_factor();
        if (zoom - self.applied_zoom).abs() > 0.001 {
            self.applied_zoom = zoom.clamp(storage::ZOOM_MIN, storage::ZOOM_MAX);
            if (self.applied_zoom - zoom).abs() > 0.001 {
                ctx.set_zoom_factor(self.applied_zoom);
            }
            self.cfg.settings.zoom = self.applied_zoom;
            self.changed();
        }

        theme::paint_backdrop(ctx);
        self.top_bar(ctx);
        self.status_bar(ctx);
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(Color32::TRANSPARENT)
                    .inner_margin(egui::Margin::symmetric(14, 8)),
            )
            .show(ctx, |ui| {
                #[cfg(target_os = "linux")]
                self.access_notice(ui);
                self.tab_bar(ui);
                match self.tab {
                    Tab::Macros => self.macros_tab(ui),
                    Tab::Binds => self.binds_tab(ui),
                    Tab::Test => self.test_tab(ui),
                    Tab::Settings => self.settings_tab(ui),
                }
            });
        self.dialogs(ctx);
        self.key_picker(ctx);

        if self.cfg.settings.zoom != self.applied_zoom {
            self.applied_zoom = self.cfg.settings.zoom;
            ctx.set_zoom_factor(self.applied_zoom);
        }
        self.link
            .set_minimize_to_tray(self.cfg.settings.minimize_to_tray);
        self.sync_engine();
        if let Some(due) = self.save_due {
            let now = Instant::now();
            if now >= due {
                self.save_now();
            } else {
                ctx.request_repaint_after(due - now);
            }
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.runtime.send(Command::SetMode(Mode::Paused));
        if self.save_due.is_some() || self.save_error.is_some() {
            self.save_now();
        }
    }
}

/// Starts Deepbind. Returns the process exit code.
pub fn main_entry() -> i32 {
    // Remembers the path before an update can replace the file.
    let _ = update::exe_path();
    let dir = storage::default_dir();
    let log_dir = dir.display().to_string();
    install_panic_hook(dir.clone());
    let after_update = std::env::args().any(|a| a == instance::AFTER_UPDATE_ARG);
    let Some(_guard) = instance::acquire(after_update) else {
        return 0;
    };
    #[cfg(target_os = "linux")]
    if let Some(e) = crate::platform::setup::missing_libraries() {
        dialogs::error_box(0, "Deepbind", &e);
        return 1;
    }
    crate::platform::install_keyboard_labels();
    let loaded = storage::load(&dir);
    let icon = crate::icon::draw_brand_icon(64);
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_app_id("deepbind")
            .with_title(instance::WINDOW_TITLE)
            .with_inner_size([1080.0, 720.0])
            .with_min_inner_size([900.0, 600.0])
            .with_icon(egui::IconData {
                rgba: icon,
                width: 64,
                height: 64,
            }),
        ..Default::default()
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        eframe::run_native(
            instance::WINDOW_TITLE,
            options,
            Box::new(move |cc| Ok(Box::new(App::new(cc, dir, loaded)?))),
        )
    }));
    match result {
        Ok(Ok(())) => 0,
        Ok(Err(e)) => {
            dialogs::error_box(0, "Deepbind", &format!("Deepbind could not start:\n\n{e}"));
            1
        }
        Err(_) => {
            dialogs::error_box(
                0,
                "Deepbind",
                &format!(
                    "Deepbind stopped because of an internal error. Every key it held was released.\n\
                     Details are in crash.log in {log_dir}."
                ),
            );
            2
        }
    }
}

fn install_panic_hook(dir: PathBuf) {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let _ = std::fs::create_dir_all(&dir);
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("crash.log"))
        {
            let when = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let thread = std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string();
            let _ = writeln!(
                f,
                "[unix {when}] Deepbind {} panicked on thread '{thread}': {info}\n{}\n",
                env!("CARGO_PKG_VERSION"),
                std::backtrace::Backtrace::force_capture()
            );
        }
        default(info);
    }));
}
