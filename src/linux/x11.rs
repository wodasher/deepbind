//! Window queries through X11 (also XWayland): the list of windows, the
//! active window, and showing or hiding Deepbind's own window.

use crate::engine::TargetWindow;
use std::collections::HashMap;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use x11rb::connection::Connection;
use x11rb::protocol::xinput::{ConnectionExt as _, XIDeviceInfo};
use x11rb::protocol::xproto::{
    AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt, EventMask,
    UnmapNotifyEvent, Window, UNMAP_NOTIFY_EVENT,
};
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;

x11rb::atom_manager! {
    pub Atoms: AtomsCookie {
        _NET_ACTIVE_WINDOW,
        _NET_CLIENT_LIST,
        _NET_WM_NAME,
        _NET_WM_PID,
        _NET_WM_STATE,
        _NET_WM_STATE_HIDDEN,
        WM_PROTOCOLS,
        WM_DELETE_WINDOW,
        UTF8_STRING,
    }
}

pub struct X {
    pub conn: RustConnection,
    pub root: Window,
    pub atoms: Atoms,
}

impl X {
    pub fn connect() -> Result<X, String> {
        let (conn, screen) = x11rb::connect(None)
            .map_err(|e| format!("no X11 display ({e}). On Wayland, Deepbind needs XWayland"))?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn)
            .map_err(|e| e.to_string())?
            .reply()
            .map_err(|e| e.to_string())?;
        Ok(X { conn, root, atoms })
    }

    fn u32s(&self, w: Window, atom: u32, kind: AtomEnum) -> Vec<u32> {
        self.conn
            .get_property(false, w, atom, kind, 0, 4096)
            .ok()
            .and_then(|c| c.reply().ok())
            .and_then(|r| r.value32().map(|v| v.collect()))
            .unwrap_or_default()
    }

    fn text(&self, w: Window, atom: u32, kind: u32) -> Vec<u8> {
        self.conn
            .get_property(false, w, atom, kind, 0, 256)
            .ok()
            .and_then(|c| c.reply().ok())
            .map(|r| r.value)
            .unwrap_or_default()
    }

    fn active(&self) -> Window {
        self.u32s(self.root, self.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW)
            .first()
            .copied()
            .unwrap_or(0)
    }

    fn clients(&self) -> Vec<Window> {
        self.u32s(self.root, self.atoms._NET_CLIENT_LIST, AtomEnum::WINDOW)
    }

    fn pid(&self, w: Window) -> u32 {
        self.u32s(w, self.atoms._NET_WM_PID, AtomEnum::CARDINAL)
            .first()
            .copied()
            .unwrap_or(0)
    }

    pub fn is_minimized(&self, w: Window) -> bool {
        self.u32s(w, self.atoms._NET_WM_STATE, AtomEnum::ATOM)
            .contains(&self.atoms._NET_WM_STATE_HIDDEN)
    }

    /// Asks the window manager to do something with a window.
    fn ask_wm(&self, w: Window, kind: u32, data: [u32; 5]) {
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            ClientMessageEvent::new(32, w, kind, data),
        );
    }

    /// Sends the requests and waits until the server has handled them, so
    /// that they are not lost when the connection closes right after.
    fn sync(&self) {
        if let Ok(c) = self.conn.get_input_focus() {
            let _ = c.reply();
        }
    }

    pub fn show(&self, w: Window) {
        let _ = self.conn.map_window(w);
        // Source 2 = a direct user action.
        self.ask_wm(w, self.atoms._NET_ACTIVE_WINDOW, [2, 0, 0, 0, 0]);
        self.sync();
    }

    /// Withdraws a window (ICCCM 4.1.4), which removes its taskbar button.
    pub fn hide(&self, w: Window) {
        let _ = self.conn.unmap_window(w);
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            UnmapNotifyEvent {
                response_type: UNMAP_NOTIFY_EVENT,
                sequence: 0,
                event: self.root,
                window: w,
                from_configure: false,
            },
        );
        self.sync();
    }

    /// The same request as the window's close button.
    pub fn close(&self, w: Window) {
        let data = [self.atoms.WM_DELETE_WINDOW, 0, 0, 0, 0];
        let _ = self.conn.send_event(
            false,
            w,
            EventMask::NO_EVENT,
            ClientMessageEvent::new(32, w, self.atoms.WM_PROTOCOLS, data),
        );
        self.sync();
    }

    /// Waits up to `limit` for an event.
    pub fn wait(&self, limit: Duration) -> Result<Option<Event>, String> {
        let poll = || self.conn.poll_for_event().map_err(|e| e.to_string());
        if let Some(e) = poll()? {
            return Ok(Some(e));
        }
        let mut fd = libc::pollfd {
            fd: self.conn.stream().as_raw_fd(),
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: one valid pollfd for the duration of the call.
        unsafe { libc::poll(&mut fd, 1, limit.as_millis() as i32) };
        poll()
    }
}

/// The keyboard layout in use: "rules\0model\0layout\0variant\0options\0".
/// Read it before adding a keyboard, which makes Xorg forget it.
pub fn layout_names() -> Option<String> {
    let x = X::connect().ok()?;
    let atom = x.conn.intern_atom(true, b"_XKB_RULES_NAMES").ok()?;
    let atom = atom.reply().ok()?.atom;
    let names = x.text(x.root, atom, AtomEnum::STRING.into());
    String::from_utf8(names).ok().filter(|n| !n.is_empty())
}

/// Gives the virtual keyboard the layout `names`. Under Xorg a keyboard that
/// is added later has the server's default layout unless the desktop takes
/// care of it (plain window managers do not). Under XWayland the device
/// never appears and nothing is done.
pub fn set_layout(device_name: &'static str, names: String) {
    let apply = move || -> Option<()> {
        let x = X::connect().ok()?;
        x.conn.xinput_xi_query_version(2, 0).ok()?.reply().ok()?;
        let find = || {
            let devices = x.conn.xinput_xi_query_device(0u16).ok()?.reply().ok()?;
            let is = |d: &&XIDeviceInfo| d.name == device_name.as_bytes();
            Some(devices.infos.iter().find(is)?.deviceid)
        };
        let id = (0..50).find_map(|_| {
            std::thread::sleep(Duration::from_millis(100));
            find()
        })?;
        let mut set = std::process::Command::new("setxkbmap");
        set.args(["-device", &id.to_string()]);
        let flags = ["-rules", "-model", "-layout", "-variant", "-option"];
        for (flag, value) in flags.into_iter().zip(names.split('\0')) {
            if !value.is_empty() {
                set.args([flag, value]);
            }
        }
        set.status().ok().map(|_| ())
    };
    let _ = std::thread::Builder::new()
        .name("deepbind-layout".into())
        .spawn(apply);
}

/// Shows and focuses a window of Deepbind (also when hidden in the tray).
pub fn show_window(w: isize) {
    if w != 0 {
        if let Ok(x) = X::connect() {
            x.show(w as Window);
        }
    }
}

pub struct RawWindow {
    pub id: Window,
    pub pid: u32,
    pub title: String,
    pub class: String,
}

/// Every window the window manager lists.
pub fn windows() -> Vec<RawWindow> {
    // Kept open: automatic detection asks once a second.
    static CONN: Mutex<Option<X>> = Mutex::new(None);
    let mut slot = CONN.lock().unwrap_or_else(|p| p.into_inner());
    if slot.is_none() {
        *slot = X::connect().ok();
    }
    let Some(x) = slot.as_ref() else {
        return Vec::new();
    };
    let list = x
        .clients()
        .into_iter()
        .map(|id| {
            let mut title = x.text(id, x.atoms._NET_WM_NAME, x.atoms.UTF8_STRING);
            if title.is_empty() {
                title = x.text(id, AtomEnum::WM_NAME.into(), AtomEnum::ANY.into());
            }
            // "instance\0class\0"
            let class = x.text(id, AtomEnum::WM_CLASS.into(), AtomEnum::STRING.into());
            let class = class.split(|b| *b == 0).nth(1).unwrap_or_default();
            RawWindow {
                id,
                pid: x.pid(id),
                title: String::from_utf8_lossy(&title).into_owned(),
                class: String::from_utf8_lossy(class).into_owned(),
            }
        })
        .collect();
    if x.conn
        .get_input_focus()
        .map(|c| c.reply().is_err())
        .unwrap_or(true)
    {
        *slot = None; // connection lost; reconnect next time
    }
    list
}

/// The active window, the open windows and the keyboard layout, kept current by a thread of its
/// own so that the engine thread never waits for the X server.
pub struct Watcher {
    active: AtomicIsize,
    /// Window → process id.
    open: Mutex<HashMap<Window, u32>>,
    stop: AtomicBool,
}

impl Watcher {
    /// `changed` is called after every change.
    pub fn start(changed: impl Fn() + Send + 'static) -> Result<Arc<Watcher>, String> {
        let x = X::connect()?;
        let mask = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
        x.conn
            .change_window_attributes(x.root, &mask)
            .map_err(|e| e.to_string())?
            .check()
            .map_err(|e| format!("could not watch the active window: {e}"))?;
        let watcher = Arc::new(Watcher {
            active: AtomicIsize::new(0),
            open: Mutex::new(HashMap::new()),
            stop: AtomicBool::new(false),
        });
        watcher.update_open(&x);
        watcher.update_active(&x);
        let shared = watcher.clone();
        std::thread::Builder::new()
            .name("deepbind-windows".into())
            .spawn(move || shared.run(x, changed))
            .map_err(|e| e.to_string())?;
        Ok(watcher)
    }

    fn update_active(&self, x: &X) {
        self.active.store(x.active() as isize, Ordering::Release);
    }

    fn update_open(&self, x: &X) {
        let mut open = self.open.lock().unwrap_or_else(|p| p.into_inner()).clone();
        let list = x.clients();
        open.retain(|w, _| list.contains(w));
        for w in list {
            open.entry(w).or_insert_with(|| x.pid(w));
        }
        *self.open.lock().unwrap_or_else(|p| p.into_inner()) = open;
    }

    fn run(&self, x: X, changed: impl Fn()) {
        // The keyboard layout changed. Handled once a burst of events is over.
        let mut layout_changed = false;
        while !self.stop.load(Ordering::Acquire) {
            let limit = if layout_changed { 50 } else { 500 };
            match x.wait(Duration::from_millis(limit)) {
                // Sent to every client without asking.
                Ok(Some(Event::MappingNotify(_))) => layout_changed = true,
                Ok(None) if layout_changed => {
                    layout_changed = false;
                    super::keymap::reload();
                    changed();
                }
                Ok(Some(Event::PropertyNotify(e))) if e.atom == x.atoms._NET_ACTIVE_WINDOW => {
                    self.update_active(&x);
                    changed();
                }
                Ok(Some(Event::PropertyNotify(e))) if e.atom == x.atoms._NET_CLIENT_LIST => {
                    self.update_open(&x);
                    changed();
                }
                Ok(_) => {}
                Err(_) => {
                    // The X server is gone: no window is in front any more.
                    self.active.store(0, Ordering::Release);
                    changed();
                    return;
                }
            }
        }
    }

    pub fn foreground(&self) -> isize {
        self.active.load(Ordering::Acquire)
    }

    /// Whether `target` is still open and belongs to the same process.
    pub fn alive(&self, target: &TargetWindow) -> bool {
        let open = self.open.lock().unwrap_or_else(|p| p.into_inner());
        // 0 = the program had not set (or never sets) its process id.
        open.get(&(target.hwnd as Window))
            .is_some_and(|pid| *pid == target.pid || *pid == 0 || target.pid == 0)
    }

    pub fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }
}
