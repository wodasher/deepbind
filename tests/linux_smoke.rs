//! Linux smoke tests. They need a real desktop (X11 or XWayland) with access
//! to the input devices and send a real F24 key press, so they are ignored
//! by default. Run them with:
//! `cargo test --test linux_smoke -- --ignored --test-threads=1`
#![cfg(target_os = "linux")]

use deepbind::engine::{Command, Mode};
use deepbind::input::{Input, Key};
use deepbind::linux::runtime::{input_access, InputAccess, Runtime};
use deepbind::linux::{devices::Output, keymap, window_list};
use std::time::{Duration, Instant};

#[test]
#[ignore = "opens the input devices"]
fn runtime_starts_switches_mode_and_stops() {
    let rt = Runtime::start(Box::new(|_| {})).expect("X11 display");
    assert_eq!(input_access(), InputAccess::Ok);
    rt.send(Command::SetMode(Mode::Test));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = 0;
    let mut mode = None;
    while Instant::now() < deadline && mode != Some(Mode::Test) {
        if let Some((v, status, _)) = rt.take_update(seen) {
            seen = v;
            mode = status.map(|s| s.mode).or(mode);
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(mode, Some(Mode::Test));
    assert!(rt.is_alive());
}

#[test]
#[ignore = "sends a real F24 key press"]
fn uinput_accepts_f24() {
    let map = keymap::current();
    let mut out = Output::create().expect("/dev/uinput");
    out.send(&map, Input::Key(Key::F24), true)
        .expect("F24 down");
    out.send(&map, Input::Key(Key::F24), false).expect("F24 up");
}

#[test]
#[ignore = "reads the window list of the desktop"]
fn window_list_never_contains_this_process() {
    let own = std::process::id();
    assert!(window_list::list(true).iter().all(|w| w.pid != own));
}

#[test]
#[ignore = "downloads from GitHub"]
fn updater_reaches_github() {
    let api = format!(
        "https://api.github.com/repos/{}/releases/latest",
        deepbind::update::REPO
    );
    let json = deepbind::linux::http::get(&api, &[]).expect("GitHub answers");
    assert!(deepbind::update::parse_latest(&json, "deepbind.exe")
        .expect("release JSON")
        .is_some());
}
