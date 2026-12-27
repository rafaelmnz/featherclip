//! Small Win32 helpers: wide strings, the `HWND` behind a Slint window, screen geometry,
//! theme, focus and the window frame.
use slint::winit_030::{
    WinitWindowAccessor,
    winit::raw_window_handle::{HasWindowHandle, RawWindowHandle},
};
use windows::{
    Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::{
            Dwm::{DWMWA_CAPTION_COLOR, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute},
            Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint},
        },
        System::{
            Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW},
            Threading::{AttachThreadInput, GetCurrentThreadId},
        },
        UI::{
            Input::KeyboardAndMouse::{INPUT, INPUT_0, INPUT_MOUSE, MOUSEINPUT, SendInput, SetFocus},
            WindowsAndMessaging::{
                BringWindowToTop, GetClassNameW, GetCursorPos, GetForegroundWindow, GetWindowThreadProcessId,
                GA_ROOTOWNER, GetAncestor, SW_SHOW, SetForegroundWindow, ShowWindow,
            },
        },
    },
    core::{PCWSTR, w},
};

/// A NUL-terminated UTF-16 copy of `text`.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(Some(0)).collect()
}

/// The `HWND` of a shown Slint window.
pub fn hwnd(window: &slint::Window) -> Option<HWND> {
    window
        .with_winit_window(|native| {
            let RawWindowHandle::Win32(handle) = native.window_handle().ok()?.as_raw() else {
                return None;
            };
            Some(HWND(handle.hwnd.get() as *mut _))
        })
        .flatten()
}

/// The whole monitor with the pointer (taskbar included), in physical pixels.
pub fn pointer_monitor_area() -> Option<RECT> {
    let mut point = POINT::default();
    unsafe { GetCursorPos(&mut point) }.ok()?;
    let monitor = unsafe { MonitorFromPoint(point, MONITOR_DEFAULTTONEAREST) };
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    unsafe { GetMonitorInfoW(monitor, &mut info) }.as_bool().then_some(info.rcMonitor)
}

/// The taskbar, on the main monitor or another one.
pub fn is_taskbar(window: HWND) -> bool {
    let mut name = [0u16; 64];
    let length = unsafe { GetClassNameW(window, &mut name) } as usize;
    let name = String::from_utf16_lossy(&name[..length.min(name.len())]);
    name == "Shell_TrayWnd" || name == "Shell_SecondaryTrayWnd"
}

/// A DWORD under `HKEY_CURRENT_USER`.
pub fn user_dword(key: PCWSTR, value: PCWSTR) -> Option<u32> {
    let mut data = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some((&raw mut data).cast()), Some(&mut size))
    };
    status.is_ok().then_some(data)
}

/// Settings › Personalization › Colors › "Choose your app mode" is Dark.
pub fn system_dark() -> bool {
    user_dword(w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), w!("AppsUseLightTheme")) == Some(0)
}

/// Gives a window the keyboard focus even when another app is in front: Windows only lets
/// the foreground app hand the focus over, so join its input queue for a moment.
pub fn force_foreground(window: HWND) {
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground == window {
            let _ = SetFocus(Some(window));
            return;
        }
        // Windows lets the process that sent the last input event take the foreground: an
        // empty mouse input (no movement, no buttons) makes that FeatherClip, harmlessly.
        let nudge = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT::default() } };
        SendInput(&[nudge], size_of::<INPUT>() as i32);
        let ours = GetCurrentThreadId();
        let theirs = GetWindowThreadProcessId(foreground, None);
        let joined = theirs != 0 && theirs != ours && AttachThreadInput(ours, theirs, true).as_bool();
        let _ = ShowWindow(window, SW_SHOW);
        let _ = BringWindowToTop(window);
        let _ = SetForegroundWindow(window);
        let _ = SetFocus(Some(window));
        if joined {
            let _ = AttachThreadInput(ours, theirs, false);
        }
    }
}

/// Whether `target` is in front, or a window that belongs with it: its owner or a dialog of
/// it. Not just any window of the same app: that can be another document, or the taskbar.
pub fn in_front(target: HWND) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_invalid() {
            return false;
        }
        let owner = GetAncestor(front, GA_ROOTOWNER);
        front == target || (!owner.is_invalid() && owner == GetAncestor(target, GA_ROOTOWNER))
    }
}

/// The title bar takes the colour of the window's content, so the frame blends into the
/// app as in the Windows mockup (Windows 11; older versions keep their standard bar).
pub fn style_frame(window: HWND, dark: bool, background: slint::Color) {
    let colorref = |color: slint::Color| {
        u32::from(color.red()) | u32::from(color.green()) << 8 | u32::from(color.blue()) << 16
    };
    let dark_mode = u32::from(dark);
    let caption = colorref(background);
    let text = if dark { 0x00e3_e3e3u32 } else { 0x001f_1f1fu32 };
    unsafe {
        let _ = DwmSetWindowAttribute(window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark_mode).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_CAPTION_COLOR, (&raw const caption).cast(), 4);
        let _ = DwmSetWindowAttribute(window, DWMWA_TEXT_COLOR, (&raw const text).cast(), 4);
    }
}

/// Turns Explorer's own Win+V (the Windows clipboard history) off or back on, through the
/// per-user `DisabledHotkeys` list. Explorer reads it when it starts, so it takes full effect
/// at the next sign-in; until then the keyboard hook catches Win+V first.
pub fn set_explorer_win_v(disabled: bool) {
    let key = w!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced");
    let value = w!("DisabledHotkeys");
    let mut buffer = vec![0u16; 256];
    let mut size = (buffer.len() * 2) as u32;
    let read = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
    };
    let current = if read.is_ok() {
        String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)])
    } else {
        String::new()
    };
    let others: String = current.chars().filter(|&key| !key.eq_ignore_ascii_case(&'v')).collect();
    let wanted = if disabled { format!("{others}V") } else { others };
    if wanted == current {
        return;
    }
    let data = wide(&wanted);
    unsafe {
        let _ = RegSetKeyValueW(
            HKEY_CURRENT_USER,
            key,
            value,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        );
    }
}
