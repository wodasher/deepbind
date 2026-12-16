//! Windows smoke tests. They install real global hooks and send a real F24
//! key press, so they are ignored by default. Run them with:
//! `cargo test --test win32_smoke -- --ignored --test-threads=1`
#![cfg(windows)]

use deepbind::engine::{Command, Mode};
use deepbind::input::{Input, Key};
use deepbind::win32::{output, runtime::Runtime, window_list};
use std::time::{Duration, Instant};

#[test]
#[ignore = "installs global hooks"]
fn runtime_starts_switches_mode_and_stops() {
    let rt = Runtime::start(Box::new(|_| {})).expect("hooks install");
    assert!(rt.is_alive());
    rt.send(Command::SetMode(Mode::Test));
    let deadline = Instant::now() + Duration::from_secs(2);
    let mut seen = 0;
    let mut mode = None;
    while Instant::now() < deadline && mode != Some(Mode::Test) {
        if let Some((v, status, _)) = rt.take_update(seen) {
            seen = v;
            if let Some(s) = status {
                mode = Some(s.mode);
            }
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(mode, Some(Mode::Test));
    drop(rt);
}

#[test]
#[ignore = "sends a real F24 key press"]
fn send_input_accepts_f24() {
    output::send(Input::Key(Key::F24), true).expect("F24 down");
    output::send(Input::Key(Key::F24), false).expect("F24 up");
}

#[test]
#[ignore = "reads the window list of the desktop"]
fn window_list_never_contains_this_process() {
    let own = std::process::id();
    assert!(window_list::list(true).iter().all(|w| w.pid != own));
}
