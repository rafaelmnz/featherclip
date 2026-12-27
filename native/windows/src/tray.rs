//! The notification-area (tray) icon and single instance, both served by one hidden window
//! on the main thread:
//! - left click on the icon opens or closes the history, right click shows the menu with the
//!   same three items as `FeatherClipTray` (owner rule for every desktop platform);
//! - later launches find the window by its name (one per data folder) and hand it
//!   "OpenMain", "ToggleHistory", "Ping" or "Quit" with `WM_COPYDATA`.
use crate::win::wide;
use std::cell::RefCell;
use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM},
        System::{
            DataExchange::COPYDATASTRUCT,
            LibraryLoader::{GetModuleHandleW, GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW},
        },
        UI::{
            Shell::{
                NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_NOSOUND, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFY_ICON_MESSAGE, NOTIFYICONDATAW,
                Shell_NotifyIconW,
            },
            WindowsAndMessaging::{
                AllowSetForegroundWindow, AppendMenuW, ChangeWindowMessageFilterEx, MSGFLT_ALLOW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
                FindWindowW, GetCursorPos, GetSystemMetrics, GetWindowThreadProcessId, HICON, IMAGE_ICON, LR_DEFAULTCOLOR,
                LoadImageW, MF_SEPARATOR, MF_STRING, PostMessageW, RegisterClassW, RegisterWindowMessageW,
                SM_CXSMICON, SM_CYSMICON, SMTO_ABORTIFHUNG, SendMessageTimeoutW, SetForegroundWindow, TPM_BOTTOMALIGN,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenu, WINDOW_EX_STYLE, WM_APP, WM_CONTEXTMENU, WM_COPYDATA,
                WM_CLOSE, WM_ENDSESSION, WM_LBUTTONUP, WM_SETTINGCHANGE, WM_NULL, WM_RBUTTONUP, WNDCLASSW, WS_POPUP,
            },
        },
    },
    core::{PCSTR, PCWSTR, w},
};

pub const OPEN_MAIN: u32 = 0;
pub const HISTORY: u32 = 1;
pub const QUIT: u32 = 2;
/// A left click on the icon.
pub const TOGGLE_HISTORY: u32 = 3;

pub const OPEN_MAIN_COMMAND: &str = "OpenMain";
pub const TOGGLE_HISTORY_COMMAND: &str = "ToggleHistory";
pub const PING_COMMAND: &str = "Ping";
/// `--quit` (the installer): a copy with admin rights can't be closed by `taskkill`.
pub const QUIT_COMMAND: &str = "Quit";

const CLASS: PCWSTR = w!("FeatherClipCommands");
const WM_TRAY: u32 = WM_APP + 10;
const ICON_ID: u32 = 1;
/// `WM_COPYDATA` tag of a FeatherClip command.
const COMMAND_TAG: usize = 0x4643_4C50;

struct Tray {
    window: HWND,
    taskbar_created: u32,
    handle: Box<dyn Fn(u32)>,
    icon: bool,
}

thread_local! {
    static TRAY: RefCell<Option<Tray>> = const { RefCell::new(None) };
}

/// One window name per data folder, so a test copy with `FEATHERCLIP_DATA_DIR` runs on its own.
fn window_name() -> Vec<u16> {
    let tag = featherclip_core::history::data_path()
        .map(|data| blake3::hash(data.as_os_str().as_encoded_bytes()).to_hex()[..16].to_owned())
        .unwrap_or_default();
    wide(&format!("FeatherClip {tag}"))
}

/// Sends a command to a running FeatherClip; `false` when none answers.
pub fn send(command: &str) -> bool {
    let name = window_name();
    let Ok(window) = (unsafe { FindWindowW(CLASS, PCWSTR(name.as_ptr())) }) else {
        return false;
    };
    // Let the running copy bring its window to the front.
    let mut process = 0;
    unsafe { GetWindowThreadProcessId(window, Some(&mut process)) };
    let _ = unsafe { AllowSetForegroundWindow(process) };
    let data = COPYDATASTRUCT {
        dwData: COMMAND_TAG,
        cbData: command.len() as u32,
        lpData: command.as_ptr() as *mut _,
    };
    let mut result = 0usize;
    let sent = unsafe {
        SendMessageTimeoutW(
            window,
            WM_COPYDATA,
            WPARAM(0),
            LPARAM(&raw const data as isize),
            SMTO_ABORTIFHUNG,
            2000,
            Some(&mut result),
        )
    };
    sent.0 != 0 && result == 1
}

/// Creates the hidden command window and, unless `FEATHERCLIP_NO_TRAY` is set, the tray icon.
/// `handle` receives the tray tags and the commands of later launches on the main thread
/// (`OPEN_MAIN`, `HISTORY`, `TOGGLE_HISTORY`, `QUIT`). Returns whether the icon is shown.
pub fn start(handle: impl Fn(u32) + 'static) -> windows::core::Result<bool> {
    allow_dark_menus();
    let name = window_name();
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassW(&class);
        let window = CreateWindowExW(
            WINDOW_EX_STYLE::default(),
            CLASS,
            PCWSTR(name.as_ptr()),
            WS_POPUP,
            0,
            0,
            0,
            0,
            None,
            None,
            Some(instance.into()),
            None,
        )?;
        let taskbar_created = RegisterWindowMessageW(w!("TaskbarCreated"));
        // With admin rights ("Work over administrator windows"), Windows drops messages from
        // apps without them: let the commands and the taskbar's restart message through.
        for message in [WM_COPYDATA, taskbar_created] {
            let _ = ChangeWindowMessageFilterEx(window, message, MSGFLT_ALLOW, None);
        }
        let icon = std::env::var_os("FEATHERCLIP_NO_TRAY").is_none();
        TRAY.with(|tray| *tray.borrow_mut() = Some(Tray { window, taskbar_created, handle: Box::new(handle), icon }));
        Ok(icon && add_icon(window))
    }
}

/// Removes the tray icon (at quit, so no dead icon stays behind).
pub fn remove() {
    TRAY.with(|tray| {
        if let Some(tray) = tray.borrow().as_ref() {
            let data = NOTIFYICONDATAW {
                cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                hWnd: tray.window,
                uID: ICON_ID,
                ..Default::default()
            };
            let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
        }
    });
}

/// Shows a short message as a silent Windows notification from the tray icon.
pub fn notify(message: &str) {
    TRAY.with(|tray| {
        let tray = tray.borrow();
        let Some(tray) = tray.as_ref().filter(|tray| tray.icon) else { return };
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: tray.window,
            uID: ICON_ID,
            uFlags: NIF_INFO,
            dwInfoFlags: NIIF_NOSOUND,
            ..Default::default()
        };
        // The last unit stays zero.
        let end = data.szInfo.len() - 1;
        for (target, source) in data.szInfo[..end].iter_mut().zip(message.encode_utf16()) {
            *target = source;
        }
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    });
}

fn add_icon(window: HWND) -> bool {
    notify_icon(window, NIM_ADD)
}

fn notify_icon(window: HWND, action: NOTIFY_ICON_MESSAGE) -> bool {
    let mut data = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: window,
        uID: ICON_ID,
        uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
        uCallbackMessage: WM_TRAY,
        hIcon: small_icon(),
        ..Default::default()
    };
    for (target, source) in data.szTip.iter_mut().zip("FeatherClip".encode_utf16()) {
        *target = source;
    }
    unsafe { Shell_NotifyIconW(action, &data) }.as_bool()
}

/// The top-bar mark at the tray's size: white on a dark taskbar (resource 2), near-black on a
/// light one (resource 3), like the Mac and Linux top-bar icon.
fn small_icon() -> HICON {
    let light = crate::win::user_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
    ) == Some(1);
    let resource: usize = if light { 3 } else { 2 };
    unsafe {
        let instance = GetModuleHandleW(None).unwrap_or_default();
        LoadImageW(
            Some(instance.into()),
            PCWSTR(resource as *const u16),
            IMAGE_ICON,
            GetSystemMetrics(SM_CXSMICON),
            GetSystemMetrics(SM_CYSMICON),
            LR_DEFAULTCOLOR,
        )
        .map(|handle| HICON(handle.0))
        .unwrap_or_default()
    }
}

/// Hands a tag to the app once the window procedure has returned (Slint must not be
/// re-entered from inside winit's message dispatch).
fn dispatch(tag: u32) {
    let _ = slint::invoke_from_event_loop(move || {
        TRAY.with(|tray| {
            if let Some(tray) = tray.borrow().as_ref() {
                (tray.handle)(tag);
            }
        });
    });
}

fn show_menu(window: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(menu, MF_STRING, OPEN_MAIN as usize + 1, w!("Open FeatherClip"));
        let _ = AppendMenuW(menu, MF_STRING, HISTORY as usize + 1, w!("Clipboard History"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, QUIT as usize + 1, w!("Quit FeatherClip"));
        let mut point = POINT::default();
        let _ = GetCursorPos(&mut point);
        // The menu closes when clicked elsewhere only if its window is in front.
        let _ = SetForegroundWindow(window);
        let chosen =
            TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_BOTTOMALIGN, point.x, point.y, None, window, None);
        let _ = PostMessageW(Some(window), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(menu);
        if chosen.0 > 0 {
            dispatch(chosen.0 as u32 - 1);
        }
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        WM_TRAY => {
            match lparam.0 as u32 {
                WM_LBUTTONUP => dispatch(TOGGLE_HISTORY),
                WM_RBUTTONUP | WM_CONTEXTMENU => show_menu(window),
                _ => {}
            }
            LRESULT(0)
        }
        // `taskkill` (the installer) and signing out: quit cleanly, without a dead tray icon.
        WM_CLOSE => {
            dispatch(QUIT);
            LRESULT(0)
        }
        // The taskbar switched between light and dark: swap the icon's colour.
        WM_SETTINGCHANGE => {
            let shown = TRAY.with(|tray| tray.borrow().as_ref().is_some_and(|tray| tray.icon));
            if shown && lparam.0 != 0 {
                let name = unsafe { PCWSTR(lparam.0 as *const u16).to_string() }.unwrap_or_default();
                if name == "ImmersiveColorSet" {
                    notify_icon(window, NIM_MODIFY);
                }
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
        WM_ENDSESSION if wparam.0 != 0 => {
            remove();
            LRESULT(0)
        }
        WM_COPYDATA => {
            // SAFETY: for WM_COPYDATA, lparam points at a COPYDATASTRUCT valid during the call.
            let data = unsafe { &*(lparam.0 as *const COPYDATASTRUCT) };
            if data.dwData != COMMAND_TAG || data.lpData.is_null() {
                return LRESULT(0);
            }
            let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
            let tag = match bytes {
                b"OpenMain" => Some(OPEN_MAIN),
                b"ToggleHistory" => Some(TOGGLE_HISTORY),
                b"Ping" => None,
                b"Quit" => Some(QUIT),
                _ => return LRESULT(0),
            };
            if let Some(tag) = tag {
                dispatch(tag);
            }
            LRESULT(1)
        }
        _ => {
            let restart = TRAY.with(|tray| {
                tray.borrow().as_ref().is_some_and(|tray| tray.icon && message == tray.taskbar_created && tray.taskbar_created != 0)
            });
            if restart {
                // Explorer restarted: put the icon back.
                add_icon(window);
            }
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

/// Lets the tray menu follow dark mode (uxtheme's unnamed `SetPreferredAppMode`, ordinal
/// 135, "allow dark"), as Explorer's own menus do. Without it the menu is always light.
fn allow_dark_menus() {
    unsafe {
        // Only from System32, never from the program's or the current folder.
        let Ok(uxtheme) = LoadLibraryExW(w!("uxtheme.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32) else { return };
        if let Some(set_preferred_app_mode) = GetProcAddress(uxtheme, PCSTR(135 as *const u8)) {
            let set: unsafe extern "system" fn(i32) -> i32 = std::mem::transmute(set_preferred_app_mode);
            set(1);
        }
        if let Some(flush) = GetProcAddress(uxtheme, PCSTR(136 as *const u8)) {
            let flush: unsafe extern "system" fn() = std::mem::transmute(flush);
            flush();
        }
    }
}
