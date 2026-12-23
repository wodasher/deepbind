//! Single instance: an abstract Unix socket, which disappears with the
//! process. A second start asks the running one to show its window and exits.

use super::x11;
use std::io::{Read, Write};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixListener, UnixStream};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

pub const WINDOW_TITLE: &str = "Deepbind";

/// Passed to the new executable after an update: it waits for the old
/// instance to close instead of activating it.
pub const AFTER_UPDATE_ARG: &str = "--after-update";

const SHOW: &[u8] = b"show";

static APP_WINDOW: AtomicIsize = AtomicIsize::new(0);

/// The window to bring to the front on a second start.
pub fn set_app_window(window: isize) {
    APP_WINDOW.store(window, Ordering::Release);
}

/// Keeps the instance name for as long as the process runs.
pub struct InstanceGuard(());

fn address() -> std::io::Result<SocketAddr> {
    // SAFETY: trivial query.
    let uid = unsafe { libc::getuid() };
    SocketAddr::from_abstract_name(format!("deepbind.instance.v1.{uid}"))
}

/// `Some(guard)` if this is the only instance; otherwise activates the
/// existing window and returns `None`. With `wait`, first gives a closing
/// instance up to 10 s to exit.
pub fn acquire(wait: bool) -> Option<InstanceGuard> {
    let addr = address().ok()?;
    for _ in 0..if wait { 100 } else { 0 } {
        if let Some(g) = try_acquire(&addr) {
            return Some(g);
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let guard = try_acquire(&addr);
    if guard.is_none() {
        if let Ok(mut s) = UnixStream::connect_addr(&addr) {
            let _ = s.write_all(SHOW);
        }
    }
    guard
}

fn try_acquire(addr: &SocketAddr) -> Option<InstanceGuard> {
    let listener = UnixListener::bind_addr(addr).ok()?;
    std::thread::Builder::new()
        .name("deepbind-instance".into())
        .spawn(move || {
            for mut stream in listener.incoming().flatten() {
                let _ = stream.set_read_timeout(Some(Duration::from_secs(1)));
                let mut buf = [0u8; SHOW.len()];
                if stream.read_exact(&mut buf).is_ok() && buf == SHOW {
                    x11::show_window(APP_WINDOW.load(Ordering::Acquire));
                }
            }
        })
        .ok()?;
    Some(InstanceGuard(()))
}
