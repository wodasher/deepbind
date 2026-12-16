//! Notification-area icon with a Show / Pause macros / Exit menu, coloured by
//! state, and "minimize to tray".
//!
//! Runs on its own thread with a hidden window. The icon is re-added when
//! Explorer restarts ("TaskbarCreated"). Showing and hiding use
//! `ShowWindow` on the main window directly because the interface does not
//! run its update loop while the window is hidden.

use super::runtime::CommandSender;
use super::{copy_wide, hwnd, hwnd_id, wide};
use crate::engine::{Command, Mode, StatusKind};
use crate::icon;
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc};
use std::thread::JoinHandle;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS, HGDIOBJ,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE,
    NIM_MODIFY, NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyIcon,
    DestroyMenu, DestroyWindow, DispatchMessageW, GetCursorPos, GetMessageW, GetSystemMetrics,
    IsIconic, PostMessageW, PostQuitMessage, RegisterClassExW, RegisterWindowMessageW,
    SetForegroundWindow, SetMenuDefaultItem, ShowWindow, ShowWindowAsync, TrackPopupMenu,
    TranslateMessage, EVENT_SYSTEM_MINIMIZESTART, HICON, ICONINFO, MF_SEPARATOR, MF_STRING, MSG,
    SM_CXSMICON, SW_HIDE, SW_RESTORE, SW_SHOW, TPM_BOTTOMALIGN, TPM_RETURNCMD, TPM_RIGHTBUTTON,
    WINDOW_EX_STYLE, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE, WM_DESTROY, WM_LBUTTONDBLCLK,
    WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSEXW, WS_OVERLAPPED,
};

const WM_TRAY: u32 = WM_APP + 1;
const WM_STATE: u32 = WM_APP + 2;
const ID_SHOW: usize = 1;
const ID_PAUSE: usize = 2;
const ID_EXIT: usize = 3;
const STATES: [StatusKind; 5] = [
    StatusKind::Paused,
    StatusKind::EmergencyStop,
    StatusKind::WaitingForRoblox,
    StatusKind::Active,
    StatusKind::Test,
];

/// Shared between the interface, the engine thread and the tray thread.
#[derive(Clone)]
pub struct TrayLink {
    tray_window: Arc<AtomicIsize>,
    app_window: Arc<AtomicIsize>,
    minimize_to_tray: Arc<AtomicBool>,
}

impl Default for TrayLink {
    fn default() -> Self {
        TrayLink {
            tray_window: Arc::new(AtomicIsize::new(0)),
            app_window: Arc::new(AtomicIsize::new(0)),
            minimize_to_tray: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl TrayLink {
    /// Updates the icon colour and tooltip (callable from any thread).
    pub fn set_state(&self, kind: StatusKind) {
        let h = self.tray_window.load(Ordering::Acquire);
        if h != 0 {
            // SAFETY: posting to a window of this process.
            unsafe {
                let _ = PostMessageW(Some(hwnd(h)), WM_STATE, WPARAM(kind.code()), LPARAM(0));
            }
        }
    }

    pub fn set_minimize_to_tray(&self, on: bool) {
        self.minimize_to_tray.store(on, Ordering::Release);
    }

    pub fn set_app_window(&self, h: isize) {
        self.app_window.store(h, Ordering::Release);
    }
}

/// Shows and focuses the main window (also when hidden in the tray).
pub fn show_app_window(h: isize) {
    if h == 0 {
        return;
    }
    let w = hwnd(h);
    // SAFETY: window of this process.
    unsafe {
        let _ = ShowWindow(w, SW_SHOW);
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        let _ = SetForegroundWindow(w);
    }
}

pub struct Tray {
    link: TrayLink,
    thread: Option<JoinHandle<()>>,
}

impl Tray {
    pub fn start(link: TrayLink, commands: CommandSender) -> Result<Tray, String> {
        let (ready_tx, ready_rx) = mpsc::channel();
        let thread_link = link.clone();
        let thread = std::thread::Builder::new()
            .name("deepbind-tray".into())
            .spawn(move || tray_main(thread_link, commands, ready_tx))
            .map_err(|e| e.to_string())?;
        match ready_rx.recv() {
            Ok(Ok(())) => Ok(Tray {
                link,
                thread: Some(thread),
            }),
            Ok(Err(e)) => {
                let _ = thread.join();
                Err(e)
            }
            Err(_) => {
                let _ = thread.join();
                Err("the tray thread stopped during start-up".into())
            }
        }
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let h = self.link.tray_window.swap(0, Ordering::AcqRel);
        if h != 0 {
            // SAFETY: posting to our own hidden window.
            unsafe {
                let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

struct TrayCtx {
    link: TrayLink,
    commands: CommandSender,
    icons: Vec<HICON>,
    state: StatusKind,
    taskbar_created: u32,
}

thread_local! {
    static CTX: RefCell<Option<TrayCtx>> = const { RefCell::new(None) };
}

fn make_icon(size: i32, rgb: [u8; 3]) -> Option<HICON> {
    let rgba = icon::draw_icon(size as u32, rgb);
    let header = BITMAPINFOHEADER {
        biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
        biWidth: size,
        biHeight: -size, // top-down rows
        biPlanes: 1,
        biBitCount: 32,
        biCompression: BI_RGB.0,
        ..Default::default()
    };
    let info = BITMAPINFO {
        bmiHeader: header,
        ..Default::default()
    };
    // SAFETY: the DIB section is sized for size*size 32-bit pixels and is
    // filled before use; GDI objects are deleted after the icon is created.
    unsafe {
        let mut bits: *mut core::ffi::c_void = std::ptr::null_mut();
        let color = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dst = std::slice::from_raw_parts_mut(bits as *mut u8, rgba.len());
        for (d, s) in dst.chunks_exact_mut(4).zip(rgba.chunks_exact(4)) {
            d.copy_from_slice(&[s[2], s[1], s[0], s[3]]); // BGRA
        }
        let mask = CreateBitmap(size, size, 1, 1, None);
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info).ok();
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        icon
    }
}

fn notify_data(window: HWND, ctx: &TrayCtx) -> NOTIFYICONDATAW {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: 1,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
        uCallbackMessage: WM_TRAY,
        hIcon: ctx.icons.get(ctx.state.code()).copied().unwrap_or_default(),
        ..Default::default()
    };
    let detail = if ctx.state == StatusKind::EmergencyStop {
        "Paused (emergency stop)"
    } else {
        ctx.state.label()
    };
    copy_wide(&mut nid.szTip, &format!("Deepbind - {detail}"));
    nid
}

fn show_menu(window: HWND, ctx: &TrayCtx) {
    // SAFETY: menu created, shown and destroyed on this thread.
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let show = wide("Show Deepbind");
        let pause = wide("Pause macros");
        let exit = wide("Exit");
        let _ = AppendMenuW(menu, MF_STRING, ID_SHOW, PCWSTR(show.as_ptr()));
        let _ = AppendMenuW(menu, MF_STRING, ID_PAUSE, PCWSTR(pause.as_ptr()));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(menu, MF_STRING, ID_EXIT, PCWSTR(exit.as_ptr()));
        let _ = SetMenuDefaultItem(menu, ID_SHOW as u32, 0);
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        // Required so the menu closes when clicking elsewhere.
        let _ = SetForegroundWindow(window);
        let cmd = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN,
            pt.x,
            pt.y,
            None,
            window,
            None,
        );
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        let app = ctx.link.app_window.load(Ordering::Acquire);
        match cmd.0 as usize {
            ID_SHOW => show_app_window(app),
            ID_PAUSE => ctx.commands.send(Command::SetMode(Mode::Paused)),
            ID_EXIT => {
                ctx.commands.send(Command::SetMode(Mode::Paused));
                show_app_window(app);
                if app != 0 {
                    let _ = PostMessageW(Some(hwnd(app)), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
            }
            _ => {}
        }
    }
}

unsafe extern "system" fn wndproc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = CTX.with(|c| {
        let mut b = c.try_borrow_mut().ok()?;
        let ctx = b.as_mut()?;
        match msg {
            WM_TRAY => {
                match lparam.0 as u32 {
                    WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                        show_app_window(ctx.link.app_window.load(Ordering::Acquire))
                    }
                    WM_RBUTTONUP => show_menu(window, ctx),
                    _ => {}
                }
                Some(LRESULT(0))
            }
            WM_STATE => {
                ctx.state = StatusKind::from_code(wparam.0);
                let nid = notify_data(window, ctx);
                // SAFETY: valid structure for our own icon.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_MODIFY, &nid);
                }
                Some(LRESULT(0))
            }
            m if m == ctx.taskbar_created && m != 0 => {
                let nid = notify_data(window, ctx);
                // SAFETY: valid structure for our own icon.
                unsafe {
                    let _ = Shell_NotifyIconW(NIM_ADD, &nid);
                }
                Some(LRESULT(0))
            }
            _ => None,
        }
    });
    if let Some(r) = handled {
        return r;
    }
    match msg {
        WM_CLOSE => {
            // SAFETY: our own window.
            unsafe {
                let _ = DestroyWindow(window);
            }
            LRESULT(0)
        }
        WM_DESTROY => {
            // SAFETY: ends this thread's message loop.
            unsafe { PostQuitMessage(0) };
            LRESULT(0)
        }
        // SAFETY: default handling.
        _ => unsafe { DefWindowProcW(window, msg, wparam, lparam) },
    }
}

static MINIMIZE_LINK: std::sync::OnceLock<TrayLink> = std::sync::OnceLock::new();

unsafe extern "system" fn minimize_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    window: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_SYSTEM_MINIMIZESTART || object != 0 {
        return;
    }
    if let Some(link) = MINIMIZE_LINK.get() {
        let app = link.app_window.load(Ordering::Acquire);
        if app != 0 && hwnd_id(window) == app && link.minimize_to_tray.load(Ordering::Acquire) {
            // SAFETY: hiding our own main window.
            unsafe {
                let _ = ShowWindowAsync(window, SW_HIDE);
            }
        }
    }
}

fn tray_main(link: TrayLink, commands: CommandSender, ready: mpsc::Sender<Result<(), String>>) {
    // SAFETY: window class, hidden window, icons and hooks are created and
    // destroyed on this thread.
    unsafe {
        let Ok(module) = GetModuleHandleW(PCWSTR::null()) else {
            let _ = ready.send(Err("GetModuleHandle failed".into()));
            return;
        };
        let class = wide("DeepbindTrayWindow");
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: module.into(),
            lpszClassName: PCWSTR(class.as_ptr()),
            ..Default::default()
        };
        RegisterClassExW(&wc);
        let title = wide("Deepbind tray");
        let window = match CreateWindowExW(
            WINDOW_EX_STYLE(0),
            PCWSTR(class.as_ptr()),
            PCWSTR(title.as_ptr()),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(module.into()),
            None,
        ) {
            Ok(w) => w,
            Err(e) => {
                let _ = ready.send(Err(format!(
                    "could not create the tray window: {}",
                    e.message()
                )));
                return;
            }
        };
        let size = GetSystemMetrics(SM_CXSMICON).clamp(16, 64);
        let icons: Vec<HICON> = STATES
            .iter()
            .map(|s| make_icon(size, icon::status_rgb(*s)).unwrap_or_default())
            .collect();
        let taskbar_created = RegisterWindowMessageW(PCWSTR(wide("TaskbarCreated").as_ptr()));
        let ctx = TrayCtx {
            link: link.clone(),
            commands,
            icons,
            state: StatusKind::Paused,
            taskbar_created,
        };
        let nid = notify_data(window, &ctx);
        let _ = Shell_NotifyIconW(NIM_ADD, &nid);
        CTX.with(|c| *c.borrow_mut() = Some(ctx));
        let _ = MINIMIZE_LINK.set(link.clone());
        let hook = SetWinEventHook(
            EVENT_SYSTEM_MINIMIZESTART,
            EVENT_SYSTEM_MINIMIZESTART,
            None,
            Some(minimize_proc),
            GetCurrentProcessId(),
            0,
            WINEVENT_OUTOFCONTEXT,
        );
        link.tray_window.store(hwnd_id(window), Ordering::Release);
        let _ = ready.send(Ok(()));

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }

        if !hook.is_invalid() {
            let _ = UnhookWinEvent(hook);
        }
        let delete = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: 1,
            ..Default::default()
        };
        let _ = Shell_NotifyIconW(NIM_DELETE, &delete);
        if let Some(ctx) = CTX.with(|c| c.borrow_mut().take()) {
            for i in ctx.icons {
                if !i.is_invalid() {
                    let _ = DestroyIcon(i);
                }
            }
        }
    }
}
