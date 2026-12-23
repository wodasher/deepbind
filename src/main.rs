// No console window in any build.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(any(windows, target_os = "linux"))]
fn main() {
    #[cfg(target_os = "linux")]
    if std::env::args().any(|a| a == deepbind::linux::setup::SETUP_ARG) {
        std::process::exit(deepbind::linux::setup::run());
    }
    std::process::exit(deepbind::ui::main_entry());
}

#[cfg(not(any(windows, target_os = "linux")))]
fn main() {
    eprintln!("Deepbind runs on Windows and Linux only.");
    std::process::exit(1);
}
