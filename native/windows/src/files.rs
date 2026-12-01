//! Add file (the + button) and Settings › Files › folder through the common file dialog,
//! opening files in their default app, and the sync chime.
use crate::win::wide;
use featherclip_core::history;
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::HWND,
        Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC},
        System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::{
            Shell::{
                FOS_ALLOWMULTISELECT, FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog,
                IFileOpenDialog, QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME, QUNS_RUNNING_D3D_FULL_SCREEN,
                SHQueryUserNotificationState, SIGDN_FILESYSPATH, ShellExecuteW,
            },
            WindowsAndMessaging::SW_SHOWNORMAL,
        },
    },
    core::{HRESULT, PCWSTR, w},
};

/// The user cancelled the dialog.
const CANCELLED: HRESULT = HRESULT(0x8007_04C7_u32 as i32);

/// Shows the open dialog and waits for it (called from a worker thread).
pub fn choose_path(folder: bool) -> history::Result<Vec<PathBuf>> {
    unsafe {
        let initialized = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let result = (|| -> windows::core::Result<Vec<PathBuf>> {
            let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?;
            let mut options = dialog.GetOptions()? | FOS_FORCEFILESYSTEM;
            options |= if folder { FOS_PICKFOLDERS } else { FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST };
            dialog.SetOptions(options)?;
            if folder {
                dialog.SetTitle(w!("Folder for synced files"))?;
                dialog.SetOkButtonLabel(w!("Use Folder"))?;
            } else {
                dialog.SetTitle(w!("Add files to FeatherClip"))?;
                dialog.SetOkButtonLabel(w!("Add"))?;
            }
            match dialog.Show(None::<HWND>) {
                Err(error) if error.code() == CANCELLED => return Ok(Vec::new()),
                other => other?,
            }
            let items = dialog.GetResults()?;
            let mut paths = Vec::new();
            for index in 0..items.GetCount()? {
                let name = items.GetItemAt(index)?.GetDisplayName(SIGDN_FILESYSPATH)?;
                paths.push(PathBuf::from(name.to_string()?));
                CoTaskMemFree(Some(name.0 as *const _));
            }
            Ok(paths)
        })();
        if initialized {
            CoUninitialize();
        }
        result.map_err(|error| error.message().into())
    }
}

/// Opens a file in its default app.
pub fn open_path(path: &Path) -> history::Result<()> {
    let target = wide(&path.to_string_lossy());
    let result = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(target.as_ptr()), None, None, SW_SHOWNORMAL) };
    // ShellExecute returns a value above 32 on success.
    if result.0 as usize <= 32 {
        return Err(format!("Windows could not open {}", path.display()).into());
    }
    Ok(())
}

/// Whether Windows asks apps to stay quiet now (Do not disturb, presentation, full screen).
fn quiet() -> bool {
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| {
        [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE, QUNS_QUIET_TIME].contains(&state)
    })
}

/// Plays a sync sound on a thread of its own. Unless `preview`, not while Windows is in Do
/// not disturb.
pub fn play_sound(id: &str, preview: bool) {
    if !preview && quiet() {
        return;
    }
    let id = featherclip_core::sound::normalize(id);
    std::thread::spawn(move || {
        let sound = featherclip_core::sound::wav(id);
        unsafe {
            let _ = PlaySoundW(PCWSTR(sound.as_ptr().cast()), None, SND_MEMORY | SND_SYNC | SND_NODEFAULT);
        }
    });
}

/// Opens a URL or `ms-settings:` page.
pub fn open_url(url: &str) -> history::Result<()> {
    let target = wide(url);
    let result = unsafe { ShellExecuteW(None, w!("open"), PCWSTR(target.as_ptr()), None, None, SW_SHOWNORMAL) };
    if result.0 as usize <= 32 {
        return Err(format!("Windows could not open {url}").into());
    }
    Ok(())
}
