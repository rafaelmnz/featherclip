use crate::history::Result;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

fn entry_path() -> Result<PathBuf> {
    let config = env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .or_else(|| {
            env::var_os("HOME")
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".config"))
        })
        .ok_or("Could not locate the desktop configuration directory")?;
    Ok(config.join("autostart/featherclip.desktop"))
}

pub fn enabled() -> bool {
    entry_path()
        .ok()
        .and_then(|path| fs::read_to_string(path).ok())
        .is_some_and(|entry| entry_enabled(&entry))
}

fn entry_enabled(entry: &str) -> bool {
    !entry.lines().any(|line| {
        matches!(
            line.trim(),
            "Hidden=true" | "X-GNOME-Autostart-enabled=false"
        )
    })
}

pub fn set_enabled(enabled: bool) -> Result<()> {
    let path = entry_path()?;
    if !enabled {
        return match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(error.into()),
        };
    }

    write_entry(&path, &desktop_entry(&env::current_exe()?)?)
}

fn write_entry(path: &Path, entry: &str) -> Result<()> {
    let directory = path.parent().ok_or("Invalid desktop configuration path")?;
    fs::create_dir_all(directory)?;
    let timestamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    let temporary = directory.join(format!(
        ".featherclip-{timestamp}-{}.tmp",
        std::process::id()
    ));
    let mut file = fs::File::create_new(&temporary)?;
    let written = file
        .write_all(entry.as_bytes())
        .and_then(|()| file.sync_all())
        .and_then(|()| fs::rename(&temporary, path));
    if written.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    written.map_err(Into::into)
}

fn desktop_entry(executable: &Path) -> Result<String> {
    let program = executable
        .to_str()
        .filter(|path| !path.chars().any(char::is_control))
        .ok_or("This executable path cannot be used for desktop autostart")?;
    let mut exec = String::new();
    // The desktop entry unescapes backslashes before splitting the quoted Exec argument.
    for character in program.chars() {
        if matches!(character, '\\' | '"' | '$' | '`') {
            exec.push_str("\\\\");
        }
        if matches!(character, '\\' | '%') {
            exec.push(character);
        }
        exec.push(character);
    }
    Ok(format!(
        "[Desktop Entry]\nType=Application\nName=FeatherClip\nExec=\"{exec}\" --background\nIcon=featherclip\nTerminal=false\n"
    ))
}
