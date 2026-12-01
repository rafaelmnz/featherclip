//! Launch at sign-in: a value under `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`
//! that starts FeatherClip with `--background` (no admin rights needed, and it shows in
//! Task Manager › Startup apps where it can also be switched off).
use crate::win::wide;
use featherclip_core::history;
use windows::{
    Win32::System::Registry::{
        HKEY, HKEY_CURRENT_USER, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteValueW,
        RegGetValueW, RegOpenKeyExW, RegSetValueExW,
    },
    core::{PCWSTR, w},
};

const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
const NAME: PCWSTR = w!("FeatherClip");

fn command() -> history::Result<String> {
    // The user's own copy, also when this is the administrator copy in Program Files.
    let executable = crate::admin::user_exe()?;
    Ok(format!("\"{}\" --background", executable.display()))
}

/// Whether the Run value exists and starts this copy of FeatherClip.
pub fn enabled() -> bool {
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
    };
    if status.is_err() {
        return false;
    }
    let value = String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]);
    command().is_ok_and(|command| value.eq_ignore_ascii_case(&command))
}

pub fn set_enabled(enabled: bool) -> history::Result<()> {
    let mut key = HKEY::default();
    let access = if enabled { KEY_SET_VALUE } else { KEY_SET_VALUE | KEY_QUERY_VALUE };
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, RUN, None, access, &mut key) }
        .ok()
        .map_err(|error| error.message())?;
    let result = if enabled {
        let value = wide(&command()?);
        let bytes = unsafe { std::slice::from_raw_parts(value.as_ptr().cast::<u8>(), value.len() * 2) };
        unsafe { RegSetValueExW(key, NAME, None, REG_SZ, Some(bytes)) }.ok()
    } else {
        match unsafe { RegDeleteValueW(key, NAME) }.ok() {
            Err(error) if error.code() == windows::Win32::Foundation::ERROR_FILE_NOT_FOUND.to_hresult() => Ok(()),
            other => other,
        }
    };
    let _ = unsafe { RegCloseKey(key) };
    result.map_err(|error| error.message().into())
}
