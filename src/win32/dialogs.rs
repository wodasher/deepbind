//! Standard file dialogs, message boxes and "open folder".

use super::{from_wide, hwnd, wide};
use crate::engine::WinId;
use std::path::{Path, PathBuf};
use windows::core::{PCWSTR, PWSTR};
use windows::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, GetSaveFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
    OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    MessageBoxW, MB_ICONERROR, MB_ICONWARNING, MB_OK, SW_SHOWNORMAL,
};

const FILTER: &str = "Deepbind profile (*.json)\0*.json\0All files (*.*)\0*.*\0\0";

fn dialog(owner: WinId, save: bool, title: &str, suggested: &str) -> Option<PathBuf> {
    let filter: Vec<u16> = FILTER.encode_utf16().collect();
    let title = wide(title);
    let ext = wide("json");
    let mut file = vec![0u16; 1024];
    super::copy_wide(&mut file, suggested);
    let mut ofn = OPENFILENAMEW {
        lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd(owner),
        lpstrFilter: PCWSTR(filter.as_ptr()),
        lpstrFile: PWSTR(file.as_mut_ptr()),
        nMaxFile: file.len() as u32,
        lpstrTitle: PCWSTR(title.as_ptr()),
        lpstrDefExt: PCWSTR(ext.as_ptr()),
        Flags: OFN_EXPLORER | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST,
        ..Default::default()
    };
    // SAFETY: every pointer in `ofn` refers to a buffer alive for the call.
    let ok = unsafe {
        if save {
            ofn.Flags |= OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut ofn)
        } else {
            ofn.Flags |= OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut ofn)
        }
    };
    if !ok.as_bool() {
        return None;
    }
    let path = from_wide(&file);
    (!path.is_empty()).then(|| PathBuf::from(path))
}

/// Modal "Open" dialog for profile files.
pub fn open_profile(owner: WinId) -> Option<PathBuf> {
    dialog(owner, false, "Import Deepbind profile", "")
}

/// Modal "Save as" dialog for profile files.
pub fn save_profile(owner: WinId, suggested: &str) -> Option<PathBuf> {
    dialog(owner, true, "Export Deepbind profile", suggested)
}

pub fn error_box(owner: WinId, title: &str, text: &str) {
    let (t, c) = (wide(text), wide(title));
    let owner = (owner != 0).then(|| hwnd(owner));
    // SAFETY: buffers outlive the call.
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(t.as_ptr()),
            PCWSTR(c.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

pub fn warning_box(owner: WinId, title: &str, text: &str) {
    let (t, c) = (wide(text), wide(title));
    let owner = (owner != 0).then(|| hwnd(owner));
    // SAFETY: buffers outlive the call.
    unsafe {
        MessageBoxW(
            owner,
            PCWSTR(t.as_ptr()),
            PCWSTR(c.as_ptr()),
            MB_OK | MB_ICONWARNING,
        );
    }
}

/// Opens a folder in File Explorer.
pub fn open_folder(dir: &Path) {
    let _ = std::fs::create_dir_all(dir);
    let path = wide(&dir.to_string_lossy());
    let verb = wide("open");
    // SAFETY: buffers outlive the call.
    unsafe {
        ShellExecuteW(
            None,
            PCWSTR(verb.as_ptr()),
            PCWSTR(path.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}
