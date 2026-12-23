//! Keyboards and mice (`/dev/input/event*`) and the virtual keyboard and
//! mouse (`/dev/uinput`) that send Deepbind's output.
//!
//! Devices are normally only listened to: the desktop keeps receiving their
//! events directly. To keep a trigger from the game, the device has to be
//! taken over ("grabbed"); its other events are then passed on through the
//! virtual devices. That is done only while the engine may have to hold
//! something back, and starts and ends only while nothing is held on the
//! device, so no key can get stuck. The kernel ends it when Deepbind exits
//! for any reason.

use super::keymap::Keymap;
use crate::engine::{Source, Swallows};
use crate::input::{Input, MouseButton};
use evdev::uinput::VirtualDevice;
use evdev::{
    AttributeSet, Device, EventType, InputEvent, InputId, KeyCode, RelativeAxisCode,
    SynchronizationCode,
};
use std::collections::{BTreeSet, HashMap};
use std::os::fd::AsRawFd;
use std::os::linux::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// "DBND": identifies Deepbind's virtual devices.
pub const KEYBOARD_NAME: &str = "Deepbind virtual keyboard";
const VENDOR: u16 = 0x4442;
const PRODUCT: u16 = 0x4E44;

const BTN_MOUSE: std::ops::RangeInclusive<u16> = 0x110..=0x11F;
/// Wait before trying again to take over a device another program holds.
const GRAB_RETRY: Duration = Duration::from_secs(2);

pub fn input_from_code(map: &Keymap, code: u16) -> Option<Input> {
    Some(Input::Mouse(match code {
        0x110 => MouseButton::Left,
        0x111 => MouseButton::Right,
        0x112 => MouseButton::Middle,
        0x113 => MouseButton::X1,
        0x114 => MouseButton::X2,
        _ => return map.key(code).map(Input::Key),
    }))
}

fn code_from_input(map: &Keymap, input: Input) -> Option<u16> {
    match input {
        Input::Key(k) => map.code(k),
        Input::Mouse(b) => Some(0x110 + b.index() as u16),
    }
}

// ------------------------------------------------------------------ output

/// The virtual keyboard and mouse.
pub struct Output {
    keyboard: VirtualDevice,
    mouse: VirtualDevice,
    /// Codes that are down on the virtual devices.
    down: BTreeSet<u16>,
    /// Events passed on from a grabbed device, sent at the end of its frame.
    frame: Vec<InputEvent>,
}

impl Output {
    pub fn create() -> std::io::Result<Output> {
        let id = InputId::new(evdev::BusType::BUS_VIRTUAL, VENDOR, PRODUCT, 1);
        let keys: AttributeSet<KeyCode> = (1..0x100).map(KeyCode::new).collect();
        let buttons: AttributeSet<KeyCode> = BTN_MOUSE.map(KeyCode::new).collect();
        let axes: AttributeSet<RelativeAxisCode> = [
            RelativeAxisCode::REL_X,
            RelativeAxisCode::REL_Y,
            RelativeAxisCode::REL_WHEEL,
            RelativeAxisCode::REL_HWHEEL,
            RelativeAxisCode::REL_WHEEL_HI_RES,
            RelativeAxisCode::REL_HWHEEL_HI_RES,
        ]
        .into_iter()
        .collect();
        Ok(Output {
            keyboard: VirtualDevice::builder()?
                .name(KEYBOARD_NAME)
                .input_id(id.clone())
                .with_keys(&keys)?
                .build()?,
            mouse: VirtualDevice::builder()?
                .name("Deepbind virtual mouse")
                .input_id(id)
                .with_keys(&buttons)?
                .with_relative_axes(&axes)?
                .build()?,
            down: BTreeSet::new(),
            frame: Vec::new(),
        })
    }

    fn emit(&mut self, events: &[InputEvent]) -> std::io::Result<()> {
        let to_mouse =
            |e: &InputEvent| e.event_type() == EventType::RELATIVE || BTN_MOUSE.contains(&e.code());
        for e in events.iter().filter(|e| e.event_type() == EventType::KEY) {
            match e.value() {
                0 => self.down.remove(&e.code()),
                _ => self.down.insert(e.code()),
            };
        }
        let (mouse, keyboard): (Vec<_>, Vec<_>) = events.iter().copied().partition(to_mouse);
        if !keyboard.is_empty() {
            self.keyboard.emit(&keyboard)?;
        }
        if !mouse.is_empty() {
            self.mouse.emit(&mouse)?;
        }
        Ok(())
    }

    fn send_code(&mut self, code: u16, down: bool) -> std::io::Result<()> {
        self.emit(&[InputEvent::new(EventType::KEY.0, code, down as i32)])
    }

    /// Sends one key or button transition.
    pub fn send(&mut self, map: &Keymap, input: Input, down: bool) -> Result<(), String> {
        let code = code_from_input(map, input)
            .ok_or_else(|| format!("{} is not on this keyboard layout", input.label()))?;
        self.send_code(code, down).map_err(|e| e.to_string())
    }

    fn queue(&mut self, e: InputEvent) {
        self.frame.push(e);
    }

    fn flush(&mut self) {
        if !self.frame.is_empty() {
            let frame = std::mem::take(&mut self.frame);
            let _ = self.emit(&frame);
        }
    }

    /// Releases every code on the virtual devices that `keep` does not want
    /// down. A physical release does not lift a key held by another device,
    /// so a key pressed by a macro and then by the user would stay down.
    pub fn release_unless(&mut self, map: &Keymap, keep: impl Fn(Input) -> bool) {
        let stale: Vec<u16> = self
            .down
            .iter()
            .copied()
            .filter(|c| input_from_code(map, *c).is_some_and(|i| !keep(i)))
            .collect();
        for code in stale {
            let _ = self.send_code(code, false);
        }
    }
}

// ----------------------------------------------------------------- devices

/// One key or button transition of a device.
pub struct Change {
    pub input: Input,
    pub down: bool,
    pub source: Source,
}

struct InputDevice {
    device: Device,
    path: PathBuf,
    source: Source,
    /// Has positions (touchpad, tablet): these cannot be passed on, so the
    /// device is only ever listened to.
    absolute: bool,
    grabbed: bool,
    retry_at: Option<Instant>,
    /// Codes that are physically down.
    down: BTreeSet<u16>,
}

impl InputDevice {
    fn can_send(&self, map: &Keymap, wanted: &Swallows) -> bool {
        self.device.supported_keys().is_some_and(|keys| {
            keys.iter()
                .filter_map(|k| input_from_code(map, k.0))
                .any(|i| wanted.contains(i))
        })
    }

    /// Reads what is waiting. An error means that the device is gone.
    fn read(&mut self) -> std::io::Result<Vec<InputEvent>> {
        let mut all = Vec::new();
        loop {
            match self.device.fetch_events() {
                Ok(events) => {
                    let before = all.len();
                    all.extend(events);
                    if all.len() == before {
                        return Ok(all);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => return Ok(all),
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e),
            }
        }
    }
}

/// All keyboards and mice.
#[derive(Default)]
pub struct Devices {
    list: Vec<InputDevice>,
    /// Nodes that were looked at and are not used, with their change time.
    ignored: HashMap<PathBuf, (i64, i64)>,
    /// Nodes that could not be opened for lack of permission.
    pub denied: usize,
}

/// Remappers (keyd, input-remapper, …) create their devices with uinput,
/// which places them here. Bluetooth devices are elsewhere under `virtual`.
fn made_by_software(node: &Path) -> bool {
    let sys = Path::new("/sys/class/input").join(node.file_name().unwrap_or_default());
    std::fs::canonicalize(sys).is_ok_and(|p| p.starts_with("/sys/devices/virtual/input"))
}

fn is_absolute(device: &Device) -> bool {
    // Volume knobs and vendor values (0x20 and up) are not positions.
    device
        .supported_absolute_axes()
        .is_some_and(|axes| axes.iter().any(|a| a.0 < 0x20 || a.0 >= 0x2F))
}

impl Devices {
    pub fn len(&self) -> usize {
        self.list.len()
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Looks for connected devices. Cheap when nothing changed.
    pub fn scan(&mut self, map: &Keymap) {
        self.denied = 0;
        let Ok(dir) = std::fs::read_dir("/dev/input") else {
            return;
        };
        let mut present = Vec::new();
        for path in dir.flatten().map(|e| e.path()) {
            let is_event = path
                .file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("event"));
            if !is_event {
                continue;
            }
            present.push(path.clone());
            if self.list.iter().any(|d| d.path == path) {
                continue;
            }
            // Changes when the node is created again or gets permissions.
            let Ok(stamp) = std::fs::metadata(&path).map(|m| (m.st_ctime(), m.st_ctime_nsec()))
            else {
                continue;
            };
            if self.ignored.get(&path) == Some(&stamp) {
                continue;
            }
            match Device::open(&path) {
                Ok(device) => match Self::usable(device, &path, map) {
                    Some(d) => self.list.push(d),
                    None => {
                        self.ignored.insert(path, stamp);
                    }
                },
                Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => self.denied += 1,
                Err(_) => {}
            }
        }
        self.ignored.retain(|p, _| present.contains(p));
    }

    fn usable(device: Device, path: &Path, map: &Keymap) -> Option<InputDevice> {
        let id = device.input_id();
        if id.vendor() == VENDOR && id.product() == PRODUCT {
            return None; // our own output
        }
        let any = |k: &KeyCode| input_from_code(map, k.0).is_some();
        if !device
            .supported_keys()
            .is_some_and(|k| k.iter().any(|k| any(&k)))
        {
            return None;
        }
        device.set_nonblocking(true).ok()?;
        let down = device.get_key_state().ok()?.iter().map(|k| k.0).collect();
        Some(InputDevice {
            absolute: is_absolute(&device),
            source: if made_by_software(path) {
                Source::Software
            } else {
                Source::Device
            },
            path: path.to_path_buf(),
            grabbed: false,
            retry_at: None,
            down,
            device,
        })
    }

    pub fn fds(&self) -> impl Iterator<Item = i32> + '_ {
        self.list.iter().map(|d| d.device.as_raw_fd())
    }

    pub fn is_down(&self, map: &Keymap, input: Input) -> bool {
        let is = |c: &u16| input_from_code(map, *c) == Some(input);
        self.list.iter().any(|d| d.down.iter().any(is))
    }

    /// Reads device `index`; `decide` returns whether an event may pass.
    /// Returns false when the device was unplugged (and is removed).
    pub fn read(
        &mut self,
        index: usize,
        map: &Keymap,
        output: &mut Option<Output>,
        decide: &mut dyn FnMut(Change) -> bool,
    ) -> bool {
        let events = self.list[index].read();
        let gone = events.is_err();
        Self::handle(
            &mut self.list[index],
            events.unwrap_or_default(),
            map,
            output,
            decide,
        );
        if gone {
            // Release what was held on it.
            let mut d = self.list.remove(index);
            let ups = d
                .down
                .iter()
                .map(|c| InputEvent::new(EventType::KEY.0, *c, 0));
            let ups = ups.collect();
            Self::handle(&mut d, ups, map, output, decide);
        }
        !gone
    }

    fn handle(
        d: &mut InputDevice,
        events: Vec<InputEvent>,
        map: &Keymap,
        output: &mut Option<Output>,
        decide: &mut dyn FnMut(Change) -> bool,
    ) {
        let mut out = output.as_mut().filter(|_| d.grabbed);
        for e in events {
            let mut pass = true;
            match e.event_type() {
                EventType::KEY => {
                    let down = e.value() != 0;
                    if down {
                        d.down.insert(e.code());
                    } else {
                        d.down.remove(&e.code());
                    }
                    if let Some(input) = input_from_code(map, e.code()) {
                        let source = d.source;
                        pass = decide(Change {
                            input,
                            down,
                            source,
                        });
                    }
                }
                EventType::RELATIVE => {}
                EventType::SYNCHRONIZATION if e.code() == SynchronizationCode::SYN_REPORT.0 => {
                    if let Some(o) = out.as_mut() {
                        o.flush();
                    }
                    continue;
                }
                _ => continue,
            }
            if let (true, Some(o)) = (pass, out.as_mut()) {
                o.queue(e);
            }
        }
        if let Some(o) = out {
            o.flush();
        }
    }

    /// Takes over the devices that can send one of the `wanted` inputs and
    /// lets go of the others, each as soon as nothing is held on it.
    pub fn update_grabs(
        &mut self,
        wanted: &Swallows,
        map: &Keymap,
        output: &mut Option<Output>,
        decide: &mut dyn FnMut(Change) -> bool,
    ) {
        let now = Instant::now();
        for d in &mut self.list {
            // Without the virtual devices nothing could be passed on.
            let want = output.is_some()
                && !d.absolute
                && d.source == Source::Device
                && d.can_send(map, wanted);
            if want == d.grabbed || !d.down.is_empty() || d.retry_at.is_some_and(|t| t > now) {
                continue;
            }
            // Read errors are handled by the next `read`.
            if want {
                if d.device.grab().is_err() {
                    d.retry_at = Some(now + GRAB_RETRY);
                    continue;
                }
                d.retry_at = None;
                // The desktop has already received what was waiting.
                let events = d.read().unwrap_or_default();
                Self::handle(d, events, map, output, decide);
                d.grabbed = true;
                if !d.down.is_empty() {
                    // Pressed just before: wait for its release after all.
                    let _ = d.device.ungrab();
                    d.grabbed = false;
                }
            } else {
                let _ = d.device.ungrab();
                let events = d.read().unwrap_or_default();
                Self::handle(d, events, map, output, decide);
                d.grabbed = false;
            }
        }
    }

    /// Lets go of every device now.
    pub fn release_all(&mut self) {
        for d in &mut self.list {
            if std::mem::take(&mut d.grabbed) {
                let _ = d.device.ungrab();
            }
        }
    }
}
