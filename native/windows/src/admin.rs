//! Settings › Shortcuts › "Work over administrator windows". Windows hides the keyboard from
//! an app without admin rights while an admin window is in front, so Win+V (and paste) can't
//! work there. With the switch on, a Task Scheduler task with the highest run level starts
//! FeatherClip: setting it up asks for admin approval once, starting it never does. The task
//! starts a copy in Program Files (only administrators can change it), refreshed with one
//! approval after each update.
use featherclip_core::history;
use std::{
    os::windows::process::CommandExt as _,
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
        System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegGetValueW, RegSetKeyValueW},
        System::Threading::{GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::{PCWSTR, w},
};

pub const TASK: &str = "FeatherClip (administrator)";
/// The task's argument: a background start that waits for a FeatherClip without admin
/// rights to make way.
pub const TASK_ARGUMENT: &str = "--background-admin";
const NO_WINDOW: u32 = 0x0800_0000;

/// FeatherClip runs with admin rights.
pub fn elevated() -> bool {
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut size = 0;
        let read = GetTokenInformation(
            token,
            TokenElevation,
            Some((&raw mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut size,
        );
        let _ = CloseHandle(token);
        read.is_ok() && elevation.TokenIsElevated != 0
    }
}

/// Folder of the administrator copy: under Program Files, which only administrators can
/// change. The task never starts the per-user install (`%LOCALAPPDATA%\Programs`), which
/// any program running as the user could replace to get admin rights without a prompt.
fn admin_folder() -> Option<PathBuf> {
    std::env::var_os("ProgramFiles").map(|folder| PathBuf::from(folder).join("FeatherClip"))
}

fn admin_exe() -> Option<PathBuf> {
    admin_folder().map(|folder| folder.join("FeatherClip.exe"))
}

fn same_path(a: &Path, b: &Path) -> bool {
    a.as_os_str().to_string_lossy().eq_ignore_ascii_case(&b.as_os_str().to_string_lossy())
}

/// This process is the administrator copy.
pub fn running_admin_copy() -> bool {
    match (std::env::current_exe(), admin_exe()) {
        (Ok(current), Some(admin)) => same_path(&current, &admin),
        _ => false,
    }
}

const USER_EXE_KEY: PCWSTR = w!(r"Software\FeatherClip");
const USER_EXE_VALUE: PCWSTR = w!("UserExe");

/// The FeatherClip the user installed or unpacked (what sign-in starts and the administrator
/// copy is made from), also when this process is the administrator copy.
pub fn user_exe() -> history::Result<PathBuf> {
    if running_admin_copy() {
        let mut buffer = vec![0u16; 1024];
        let mut size = (buffer.len() * 2) as u32;
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                USER_EXE_KEY,
                USER_EXE_VALUE,
                RRF_RT_REG_SZ,
                None,
                Some(buffer.as_mut_ptr().cast()),
                Some(&mut size),
            )
        };
        if read.is_ok() {
            return Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)])));
        }
    }
    Ok(std::env::current_exe()?)
}

/// Whether the administrator copy is this very build of FeatherClip (same size and time as
/// the user's copy, which `Copy-Item` keeps). After an update it is not: it is copied again.
pub fn copy_is_current() -> bool {
    let (Ok(user), Some(admin)) = (user_exe(), admin_exe()) else {
        return false;
    };
    match (std::fs::metadata(user), std::fs::metadata(admin)) {
        (Ok(user), Ok(admin)) => {
            user.len() == admin.len() && user.modified().ok().is_some() && user.modified().ok() == admin.modified().ok()
        }
        _ => false,
    }
}

/// Copies FeatherClip to Program Files and creates the task that starts that copy (Windows
/// asks for admin approval). No trigger: the sign-in entry and the switch start it. It runs
/// on battery and has no time limit. Running it again refreshes the copy after an update.
pub fn create_task() -> history::Result<()> {
    if !running_admin_copy() {
        // The elevated script reads the source from the registry: no path in the script.
        let path = crate::win::wide(&std::env::current_exe()?.display().to_string());
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                USER_EXE_KEY,
                USER_EXE_VALUE,
                REG_SZ.0,
                Some(path.as_ptr().cast()),
                (path.len() * 2) as u32,
            )
        }
        .ok()
        .map_err(|error| error.message())?;
    }
    run_elevated(&format!(
        "$source = (Get-ItemProperty -LiteralPath 'HKCU:\\Software\\FeatherClip' -Name UserExe).UserExe
         $folder = Join-Path $env:ProgramFiles 'FeatherClip'
         $exe = Join-Path $folder 'FeatherClip.exe'
         New-Item -ItemType Directory -Force -Path $folder | Out-Null
         if ($source -ne $exe) {{ Copy-Item -LiteralPath $source -Destination $exe -Force }}
         $a = New-ScheduledTaskAction -Execute $exe -Argument '{TASK_ARGUMENT}'
         $p = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -RunLevel Highest -LogonType Interactive
         $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -MultipleInstances IgnoreNew
         Register-ScheduledTask -TaskName '{TASK}' -Action $a -Principal $p -Settings $s -Force | Out-Null"
    ))
}

/// Removes the task and the administrator copy (Windows asks for admin approval). `stop`
/// also ends a running administrator copy first (the uninstaller).
pub fn delete_task(stop: bool) -> history::Result<()> {
    let stop = if stop {
        "Get-Process FeatherClip -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe } | Stop-Process -Force
         Start-Sleep -Milliseconds 500"
    } else {
        ""
    };
    run_elevated(&format!(
        "$exe = Join-Path (Join-Path $env:ProgramFiles 'FeatherClip') 'FeatherClip.exe'
         Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue
         {stop}
         Remove-Item -LiteralPath (Join-Path $env:ProgramFiles 'FeatherClip') -Recurse -Force -ErrorAction SilentlyContinue"
    ))
}

/// Whether an administrator copy is installed (for the uninstaller).
pub fn copy_exists() -> bool {
    admin_exe().is_some_and(|exe| exe.exists())
}

/// Starts FeatherClip through the task; false when there is no task (or it can't run).
pub fn run_task() -> bool {
    std::process::Command::new("schtasks")
        .args(["/run", "/tn", TASK])
        .creation_flags(NO_WINDOW)
        .output()
        .is_ok_and(|output| output.status.success())
}

/// PowerShell's -EncodedCommand: Base64 of the UTF-16LE script, so no quoting of the script
/// itself is involved.
fn encoded(script: &str) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let bytes: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        for (index, shift) in [18, 12, 6, 0].into_iter().enumerate() {
            if index <= chunk.len() {
                out.push(ALPHABET[(n >> shift) as usize & 63] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Runs a PowerShell script with admin rights after the Windows approval prompt, and waits.
fn run_elevated(script: &str) -> history::Result<()> {
    // Stop at the first error, and report success or failure as the exit code.
    let script = format!("$ErrorActionPreference = 'Stop'\ntry {{\n{script}\n}} catch {{ exit 1 }}\nexit 0");
    let parameters = crate::win::wide(&format!(
        "-NoProfile -NonInteractive -WindowStyle Hidden -EncodedCommand {}",
        encoded(&script)
    ));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS,
        lpVerb: w!("runas"),
        lpFile: w!("powershell.exe"),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_HIDE.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }.map_err(|_| "Administrator approval was not given")?;
    let mut code = 1u32;
    unsafe {
        WaitForSingleObject(info.hProcess, INFINITE);
        let _ = GetExitCodeProcess(info.hProcess, &mut code);
        let _ = CloseHandle(info.hProcess);
    }
    if code == 0 { Ok(()) } else { Err("Windows could not set up the task".into()) }
}
