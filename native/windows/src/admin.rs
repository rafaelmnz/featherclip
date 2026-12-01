//! Settings › Shortcuts › "Work over administrator windows". Windows hides the keyboard from
//! an app without admin rights while an admin window is in front, so Win+V (and paste) can't
//! work there. With the switch on, a Task Scheduler task with the highest run level starts
//! FeatherClip: setting it up asks for admin approval once, starting it never does.
use featherclip_core::history;
use std::os::windows::process::CommandExt as _;
use windows::{
    Win32::{
        Foundation::{CloseHandle, HANDLE},
        Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation},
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

/// Creates the task (Windows asks for admin approval). No trigger: the sign-in entry and the
/// switch start it. It runs on battery and has no time limit.
pub fn create_task() -> history::Result<()> {
    let executable = std::env::current_exe()?;
    let script = format!(
        "$a = New-ScheduledTaskAction -Execute '{exe}' -Argument '{TASK_ARGUMENT}'; \
         $p = New-ScheduledTaskPrincipal -UserId ([Security.Principal.WindowsIdentity]::GetCurrent().Name) -RunLevel Highest -LogonType Interactive; \
         $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -MultipleInstances IgnoreNew; \
         Register-ScheduledTask -TaskName '{TASK}' -Action $a -Principal $p -Settings $s -Force | Out-Null",
        exe = executable.display().to_string().replace('\'', "''"),
    );
    run_elevated(&script)
}

/// Removes the task (Windows asks for admin approval).
pub fn delete_task() -> history::Result<()> {
    run_elevated(&format!("Unregister-ScheduledTask -TaskName '{TASK}' -Confirm:$false -ErrorAction SilentlyContinue"))
}

/// Starts FeatherClip through the task; false when there is no task (or it can't run).
pub fn run_task() -> bool {
    std::process::Command::new("schtasks")
        .args(["/run", "/tn", TASK])
        .creation_flags(NO_WINDOW)
        .output()
        .is_ok_and(|output| output.status.success())
}

/// Runs a PowerShell script with admin rights after the Windows approval prompt, and waits.
fn run_elevated(script: &str) -> history::Result<()> {
    let parameters = crate::win::wide(&format!(
        "-NoProfile -NonInteractive -WindowStyle Hidden -Command \"{}; exit $(if ($?) {{0}} else {{1}})\"",
        script.replace('"', "\\\"")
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
