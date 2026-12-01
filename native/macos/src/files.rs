//! + › Add file and Settings › Files › folder (`NSOpenPanel`), and the sync chime.
use dispatch2::DispatchQueue;
use featherclip_core::history;
use objc2::MainThreadMarker;
use objc2_app_kit::{NSModalResponseOK, NSOpenPanel};
use objc2_foundation::NSString;
use std::path::PathBuf;

/// Shows the open panel on the main thread and waits for it (called from a worker thread).
pub fn choose_path(folder: bool) -> history::Result<Vec<PathBuf>> {
    let mut chosen = Vec::new();
    DispatchQueue::main().exec_sync(|| {
        let Some(mtm) = MainThreadMarker::new() else {
            return;
        };
        let panel = NSOpenPanel::openPanel(mtm);
        panel.setCanChooseFiles(!folder);
        panel.setCanChooseDirectories(folder);
        panel.setAllowsMultipleSelection(!folder);
        panel.setCanCreateDirectories(folder);
        let (title, button) =
            if folder { ("Folder for synced files", "Use Folder") } else { ("Add files to FeatherClip", "Add") };
        panel.setMessage(Some(&NSString::from_str(title)));
        panel.setPrompt(Some(&NSString::from_str(button)));
        objc2_app_kit::NSApplication::sharedApplication(mtm).activate();
        if panel.runModal() == NSModalResponseOK {
            chosen = panel.URLs().iter().filter_map(|url| url.path()).map(|path| PathBuf::from(path.to_string())).collect();
        }
    });
    Ok(chosen)
}

/// Plays a sync sound with `afplay` (macOS offers apps no Do Not Disturb status to check).
pub fn play_sound(id: &str) {
    let id = featherclip_core::sound::normalize(id);
    std::thread::spawn(move || {
        let path = std::env::temp_dir().join(featherclip_core::sound::file_name(id));
        if !path.exists() && std::fs::write(&path, featherclip_core::sound::wav(id)).is_err() {
            return;
        }
        let _ = std::process::Command::new("/usr/bin/afplay").arg(&path).status();
    });
}
