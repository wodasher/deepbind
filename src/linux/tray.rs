//! Notification-area icon (StatusNotifierItem) with a Show / Pause macros /
//! Exit menu, coloured by state, and "minimize to tray".
//!
//! Some desktops, such as GNOME without an extension, have no notification
//! area. The window is only ever hidden while the icon is really shown.

use super::runtime::CommandSender;
use super::x11::{self, X};
use crate::engine::{Command, Mode, StatusKind};
use crate::icon;
use ksni::blocking::{Handle, TrayMethods};
use ksni::menu::{MenuItem, StandardItem};
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use x11rb::protocol::xproto::{ChangeWindowAttributesAux, ConnectionExt, EventMask, Window};
use x11rb::protocol::Event;

/// Shared between the interface, the engine thread and the tray.
#[derive(Clone, Default)]
pub struct TrayLink {
    icon: Arc<Mutex<Option<Handle<TrayIcon>>>>,
    /// The icon is in a notification area right now.
    shown: Arc<AtomicBool>,
    app_window: Arc<AtomicIsize>,
    minimize_to_tray: Arc<AtomicBool>,
    stop: Arc<AtomicBool>,
}

impl TrayLink {
    /// Updates the icon colour and tooltip (callable from any thread).
    pub fn set_state(&self, kind: StatusKind) {
        let icon = self.icon.lock().unwrap_or_else(|p| p.into_inner()).clone();
        if let Some(icon) = icon {
            icon.update(|t| t.state = kind);
        }
    }

    pub fn set_minimize_to_tray(&self, on: bool) {
        self.minimize_to_tray.store(on, Ordering::Release);
    }

    pub fn set_app_window(&self, w: isize) {
        self.app_window.store(w, Ordering::Release);
        super::instance::set_app_window(w);
    }

    fn show(&self) {
        x11::show_window(self.app_window.load(Ordering::Acquire));
    }
}

pub struct TrayIcon {
    link: TrayLink,
    commands: CommandSender,
    state: StatusKind,
}

impl ksni::Tray for TrayIcon {
    fn id(&self) -> String {
        "deepbind".into()
    }

    fn title(&self) -> String {
        let detail = if self.state == StatusKind::EmergencyStop {
            "Paused (emergency stop)"
        } else {
            self.state.label()
        };
        format!("Deepbind - {detail}")
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.title(),
            ..Default::default()
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [22, 32, 48]
            .into_iter()
            .map(|size| {
                let mut data = icon::draw_icon(size, icon::status_rgb(self.state));
                for px in data.chunks_exact_mut(4) {
                    px.rotate_right(1); // RGBA to ARGB
                }
                ksni::Icon {
                    width: size as i32,
                    height: size as i32,
                    data,
                }
            })
            .collect()
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.link.show();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Show Deepbind".into(),
                activate: Box::new(|t: &mut Self| t.link.show()),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Pause macros".into(),
                activate: Box::new(|t: &mut Self| t.commands.send(Command::SetMode(Mode::Paused))),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Exit".into(),
                activate: Box::new(|t: &mut Self| {
                    t.commands.send(Command::SetMode(Mode::Paused));
                    let w = t.link.app_window.load(Ordering::Acquire);
                    if let (true, Ok(x)) = (w != 0, X::connect()) {
                        x.show(w as Window);
                        x.close(w as Window);
                    }
                }),
                ..Default::default()
            }
            .into(),
        ]
    }

    fn watcher_online(&self) {
        self.link.shown.store(true, Ordering::Release);
    }

    fn watcher_offline(&self, _reason: ksni::OfflineReason) -> bool {
        // Never leave the window hidden without an icon to bring it back.
        if self.link.shown.swap(false, Ordering::AcqRel) {
            self.link.show();
        }
        true
    }
}

pub struct Tray {
    link: TrayLink,
}

impl Tray {
    pub fn start(link: TrayLink, commands: CommandSender) -> Result<Tray, String> {
        let icon = TrayIcon {
            link: link.clone(),
            commands,
            state: StatusKind::Paused,
        }
        .spawn()
        .map_err(|e| e.to_string())?;
        *link.icon.lock().unwrap_or_else(|p| p.into_inner()) = Some(icon);
        link.shown.store(true, Ordering::Release);
        let watch = link.clone();
        std::thread::Builder::new()
            .name("deepbind-minimize".into())
            .spawn(move || watch_minimize(&watch))
            .map_err(|e| e.to_string())?;
        Ok(Tray { link })
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        self.link.stop.store(true, Ordering::Release);
        let icon = self
            .link
            .icon
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .take();
        if let Some(icon) = icon {
            icon.shutdown().wait();
        }
    }
}

/// Hides the window when it is minimized, if the setting is on.
fn watch_minimize(link: &TrayLink) {
    let window = link.app_window.load(Ordering::Acquire) as Window;
    let Ok(x) = X::connect() else { return };
    let mask = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    if window == 0 || x.conn.change_window_attributes(window, &mask).is_err() {
        return;
    }
    while !link.stop.load(Ordering::Acquire) {
        match x.wait(Duration::from_millis(500)) {
            Ok(Some(Event::PropertyNotify(e))) if e.atom == x.atoms._NET_WM_STATE => {
                if link.minimize_to_tray.load(Ordering::Acquire)
                    && link.shown.load(Ordering::Acquire)
                    && x.is_minimized(window)
                {
                    x.hide(window);
                }
            }
            Ok(_) => {}
            Err(_) => return,
        }
    }
}
