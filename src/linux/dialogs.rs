//! File dialogs (desktop portal, or zenity without one), message boxes and
//! "open folder".

use crate::engine::WinId;
use std::path::{Path, PathBuf};
use std::process::Command;

fn dialog(title: &str) -> rfd::FileDialog {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter("Deepbind profile (*.json)", &["json"])
        .add_filter("All files", &["*"])
}

/// Modal "Open" dialog for profile files.
pub fn open_profile(_owner: WinId) -> Option<PathBuf> {
    dialog("Import Deepbind profile").pick_file()
}

/// Modal "Save as" dialog for profile files.
pub fn save_profile(_owner: WinId, suggested: &str) -> Option<PathBuf> {
    let path = dialog("Export Deepbind profile")
        .set_file_name(suggested)
        .save_file()?;
    // Linux dialogs do not add the extension by themselves.
    Some(if path.extension().is_none() {
        path.with_extension("json")
    } else {
        path
    })
}

/// Shows an error, also in the terminal in case no dialog program exists.
pub fn error_box(_owner: WinId, title: &str, text: &str) {
    eprintln!("{title}: {text}");
    let shown = Command::new("zenity")
        .args(["--error", "--no-markup", "--title", title, "--text", text])
        .status()
        .is_ok();
    if !shown {
        let _ = Command::new("kdialog")
            .args(["--title", title, "--error", text])
            .status();
    }
}

/// Opens a folder in the file manager.
pub fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    if let Ok(mut child) = Command::new("xdg-open").arg(dir).spawn() {
        // Collect the exit status so no zombie process stays behind.
        std::thread::spawn(move || child.wait());
    }
}
