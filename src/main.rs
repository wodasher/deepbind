// No console window in any build.
#![windows_subsystem = "windows"]

#[cfg(windows)]
fn main() {
    std::process::exit(deepbind::ui::main_entry());
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Deepbind runs on Windows only.");
    std::process::exit(1);
}
