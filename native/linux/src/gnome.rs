use crate::{
    bus::{Connection, Proxy},
    history::Result,
    shortcuts::{self, Binding},
};
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
    thread,
    time::Duration,
};

const SHELL: &str = "org.gnome.shell.keybindings";
const NOTIFICATIONS: &str = "toggle-message-tray";
const MEDIA: &str = "org.gnome.settings-daemon.plugins.media-keys";
const CUSTOM: &str = "custom-keybindings";
const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/featherclip/";
const SHELL_REBIND_DELAY: Duration = Duration::from_millis(500);
const SHELL_REBIND_RETRY: Duration = Duration::from_secs(1);
const INTEGRATION: &str = "io.github.featherclip.Gnome";
const INTEGRATION_PATH: &str = "/io/github/featherclip/Gnome";

pub struct FocusTarget {
    connection: Connection,
    token: u32,
}

pub fn capture_focus(connection: &Connection) -> Option<(FocusTarget, [i32; 4])> {
    let proxy = Proxy::new(connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION).ok()?;
    let (token, x, y, stage_width, stage_height): (u32, i32, i32, i32, i32) =
        proxy.call("CaptureTarget", &()).ok()?;
    (token != 0).then(|| {
        (
            FocusTarget {
                connection: connection.clone(),
                token,
            },
            [x, y, stage_width, stage_height],
        )
    })
}

/// File managers and desktop-icon views: they save a pasted image as "Pasted image.png"
/// whenever image data is offered (Files 51 checks for an image first), so they get the
/// image as a named file only.
/// Shared with the GNOME Shell integration, which reports when one of them is in front.
const FILE_MANAGERS: &str = include_str!("../gnome-extension/file-managers.txt");

impl FocusTarget {
    /// Whether the target is a file manager or the desktop. False when the GNOME Shell
    /// integration is too old to say (it is updated at the next login).
    pub fn is_file_manager(&self) -> bool {
        let Ok(proxy) = Proxy::new(&self.connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION) else {
            return false;
        };
        let ids: String = proxy.call("TargetApp", &(self.token,)).unwrap_or_default();
        is_file_manager_id(&ids)
    }

    pub fn paste(self) -> Result<bool> {
        let proxy = Proxy::new(&self.connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION)?;
        Ok(proxy.call("Paste", &(self.token,))?)
    }
}

fn is_file_manager_id(ids: &str) -> bool {
    ids.lines().any(|id| {
        let id = id.trim().to_lowercase();
        let id = id.strip_suffix(".desktop").unwrap_or(&id);
        FILE_MANAGERS.split_whitespace().any(|manager| manager == id)
    })
}

/// Asks the GNOME Shell integration to report (through `FileManagerFocused`) whether a
/// file manager is in front, or to stop. False when the integration cannot (too old).
pub fn watch_focus(connection: &Connection, enable: bool) -> bool {
    Proxy::new(connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION)
        .and_then(|proxy| proxy.call::<_, ()>("WatchFocus", &(enable,)))
        .is_ok()
}

/// Asks the GNOME Shell integration to slide the history dock in (or out) itself, at the
/// display's refresh rate (see `HistoryDock::set_open`). False when it can't: no dock
/// window found, or an integration from before 0.9.1 (it is updated at the next login).
pub fn slide_dock(connection: &Connection, open: bool, duration: std::time::Duration) -> bool {
    let millis = u32::try_from(duration.as_millis()).unwrap_or(u32::MAX);
    Proxy::new(connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION)
        .and_then(|proxy| proxy.call::<_, bool>("SlideDock", &(open, millis)))
        .unwrap_or(false)
}

pub struct DragPosition {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub pressed: bool,
}

pub struct DragPointer<'a> {
    connection: &'a Connection,
    proxy: Proxy,
    watching_escape: bool,
}

impl<'a> DragPointer<'a> {
    pub fn new(connection: &'a Connection) -> Option<Self> {
        let proxy = Proxy::new(connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION).ok()?;
        let watching_escape = proxy.call("BeginDrag", &()).unwrap_or(false);
        let pointer = Self {
            connection,
            proxy,
            watching_escape,
        };
        // Probe the method so an older extension still falls back to native drops.
        pointer.position().ok()?.as_ref()?;
        Some(pointer)
    }

    pub fn position(&self) -> Result<Option<DragPosition>> {
        let (x, y, width, height, pressed) = self.proxy.call("DragPointer", &())?;
        Ok((width > 0 && height > 0).then_some(DragPosition {
            x,
            y,
            width,
            height,
            pressed,
        }))
    }

    pub fn target(&self, (x, y): (i32, i32)) -> Result<Option<FocusTarget>> {
        let token: u32 = self.proxy.call("CaptureDropTarget", &(x, y))?;
        Ok((token != 0).then(|| FocusTarget {
            connection: self.connection.clone(),
            token,
        }))
    }
}

impl Drop for DragPointer<'_> {
    fn drop(&mut self) {
        if self.watching_escape {
            let _ = self.proxy.call::<_, ()>("EndDrag", &());
        }
    }
}

pub fn is_session() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .unwrap_or_default()
        .split(':')
        .any(|desktop| desktop.eq_ignore_ascii_case("GNOME"))
}

pub fn update_tray(connection: &Connection) -> bool {
    Proxy::new(connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION)
        // Older extensions use this argument to select the regular icon.
        .and_then(|proxy| proxy.call::<_, bool>("SetTrayIcon", &(false,)))
        .unwrap_or(false)
}

pub fn watch_tray(connection: Connection, changed: impl Fn() + 'static) {
    use futures_lite::StreamExt;
    let _ = slint::spawn_local(async move {
        let Ok(proxy) =
            zbus::Proxy::new(&connection, INTEGRATION, INTEGRATION_PATH, INTEGRATION).await
        else {
            return;
        };
        let Ok(mut owners) = proxy.receive_owner_changed().await else {
            return;
        };
        changed();
        while owners.next().await.is_some() {
            changed();
        }
    });
}

const APPEARANCE_SCHEMA: &str = "org.gnome.desktop.interface";
const COLOR_SCHEME: &str = "color-scheme";

pub fn color_scheme_is_dark() -> Option<bool> {
    gsettings(&["get", APPEARANCE_SCHEMA, COLOR_SCHEME])
        .ok()
        .map(|value| value == "'prefer-dark'")
}

pub struct ThemeMonitor(Child);

impl Drop for ThemeMonitor {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

pub fn watch_color_scheme(
    changed: impl Fn(bool) + Send + 'static,
) -> std::io::Result<ThemeMonitor> {
    let mut monitor = ThemeMonitor(
        Command::new("gsettings")
            .args(["monitor", APPEARANCE_SCHEMA, COLOR_SCHEME])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()?,
    );
    let stdout = monitor
        .0
        .stdout
        .take()
        .expect("gsettings monitor stdout was piped");
    thread::Builder::new()
        .name("system-appearance".into())
        .spawn(move || {
            if let Some(dark) = color_scheme_is_dark() {
                changed(dark);
            }
            for line in BufReader::new(stdout)
                .lines()
                .map_while(std::io::Result::ok)
            {
                if let Some(value) = line.strip_prefix("color-scheme:") {
                    changed(value.trim() == "'prefer-dark'");
                }
            }
        })?;
    Ok(monitor)
}

/// Whether the desktop is in Do Not Disturb: GNOME turns banners off; KDE, XFCE and other
/// freedesktop notification servers report `Inhibited`.
pub fn do_not_disturb() -> bool {
    if gsettings(&["get", "org.gnome.desktop.notifications", "show-banners"]).is_ok_and(|value| value == "false") {
        return true;
    }
    Command::new("busctl")
        .args([
            "--user",
            "get-property",
            "org.freedesktop.Notifications",
            "/org/freedesktop/Notifications",
            "org.freedesktop.Notifications",
            "Inhibited",
        ])
        .stderr(std::process::Stdio::null())
        .output()
        .is_ok_and(|output| output.status.success() && String::from_utf8_lossy(&output.stdout).trim() == "b true")
}

fn gsettings(args: &[&str]) -> Result<String> {
    let output = Command::new("gsettings").args(args).output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr)
            .trim()
            .to_owned()
            .into());
    }
    Ok(String::from_utf8(output.stdout)?.trim().to_owned())
}

fn list(schema: &str, key: &str) -> Result<Vec<String>> {
    let value = gsettings(&["get", schema, key])?;
    let items = value
        .strip_prefix("@as ")
        .unwrap_or(&value)
        .strip_prefix('[')
        .and_then(|value| value.strip_suffix(']'))
        .ok_or("Expected a GNOME shortcut list")?;
    if items.is_empty() {
        return Ok(Vec::new());
    }
    items
        .split(',')
        .map(|item| {
            let item = item.trim();
            let value = item
                .strip_prefix('\'')
                .and_then(|value| value.strip_suffix('\''))
                .or_else(|| {
                    item.strip_prefix('"')
                        .and_then(|value| value.strip_suffix('"'))
                })
                .filter(|value| !value.contains(['\\', '\'', '"']))
                .ok_or("Could not read a GNOME shortcut list")?;
            Ok(value.to_owned())
        })
        .collect()
}

fn set(schema: &str, key: &str, value: &str) -> Result<()> {
    gsettings(&["set", schema, key, value]).map(|_| ())
}

fn shortcut_command() -> Result<String> {
    let executable = std::env::current_exe()?;
    let executable = executable.to_str().ok_or("Non-UTF-8 executable path")?;
    let command = format!("'{}' --toggle-history", executable.replace('\'', "'\\''"));
    Ok(serde_json::to_string(&command)?)
}

fn shortcut_path(paths: &[String]) -> Result<Option<&str>> {
    if let Some(path) = paths.iter().find(|path| *path == PATH) {
        return Ok(Some(path));
    }
    for path in paths {
        let schema = format!("{MEDIA}.custom-keybinding:{path}");
        if is_shortcut_command(&gsettings(&["get", &schema, "command"])?, "featherclip") {
            return Ok(Some(path));
        }
    }
    Ok(None)
}

pub fn history_binding() -> Result<Option<Binding>> {
    let paths = list(MEDIA, CUSTOM)?;
    let Some(path) = shortcut_path(&paths)? else {
        return Ok(None);
    };
    let schema = format!("{MEDIA}.custom-keybinding:{path}");
    let name = gsettings(&["get", &schema, "binding"])?;
    Ok(Binding::parse(name.trim_matches(['\'', '"'])))
}

pub fn clear_history_shortcut() -> Result<()> {
    let paths = list(MEDIA, CUSTOM)?;
    if let Some(path) = shortcut_path(&paths)? {
        let schema = format!("{MEDIA}.custom-keybinding:{path}");
        set(&schema, "binding", "''")?;
    }
    Ok(())
}

pub fn set_history_shortcut(binding: &Binding) -> Result<()> {
    let mut paths = list(MEDIA, CUSTOM)?;
    let existing = shortcut_path(&paths)?;
    let path = existing.unwrap_or(PATH);
    let new_entry = existing.is_none();
    let schema = format!("{MEDIA}.custom-keybinding:{path}");
    for other in paths.iter().filter(|other| *other != path) {
        let other = format!("{MEDIA}.custom-keybinding:{other}");
        let current = gsettings(&["get", &other, "binding"])?;
        if Binding::parse(current.trim_matches(['\'', '"'])).as_ref() == Some(binding) {
            let name = gsettings(&["get", &other, "name"])?;
            return Err(format!(
                "This shortcut is assigned to {}.",
                name.trim_matches(['\'', '"'])
            )
            .into());
        }
    }
    for category in [
        SHELL,
        MEDIA,
        "org.gnome.desktop.wm.keybindings",
        "org.gnome.mutter.keybindings",
    ] {
        let Ok(settings) = gsettings(&["list-recursively", category]) else {
            continue;
        };
        for line in settings.lines() {
            let Some((_, entry)) = line.split_once(' ') else {
                continue;
            };
            let Some((key, value)) = entry.split_once(' ') else {
                continue;
            };
            if category == SHELL && key == NOTIFICATIONS && *binding == Binding::default_history() {
                continue;
            }
            if value
                .split(['\'', '"'])
                .skip(1)
                .step_by(2)
                .any(|value| Binding::parse(value).as_ref() == Some(binding))
            {
                return Err("This shortcut is already assigned in GNOME Keyboard Settings.".into());
            }
        }
    }

    let command = shortcut_command()?;
    let accelerator = serde_json::to_string(&binding.accelerator())?;
    set(&schema, "command", &command)?;
    if new_entry {
        set(&schema, "name", "'FeatherClip Clipboard History'")?;
    }
    let previous = gsettings(&["get", &schema, "binding"])?;
    set(&schema, "binding", &accelerator)?;
    let result = (|| {
        if new_entry {
            paths.push(PATH.to_owned());
            set(MEDIA, CUSTOM, &serde_json::to_string(&paths)?)?;
        }
        if *binding == Binding::default_history() {
            register_history_shortcut()?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = set(&schema, "binding", &previous);
    }
    result
}

pub fn register_history_shortcut() -> Result<()> {
    let mut paths = list(MEDIA, CUSTOM)?;
    let command = shortcut_command()?;
    if let Some(path) = shortcut_path(&paths)? {
        let schema = format!("{MEDIA}.custom-keybinding:{path}");
        let binding = gsettings(&["get", &schema, "binding"])?;
        if !is_history_accelerator(&binding) {
            return set(&schema, "command", &command);
        }
    }
    let mut existing = None;
    for path in &paths {
        let schema = format!("{MEDIA}.custom-keybinding:{path}");
        let binding = gsettings(&["get", &schema, "binding"])?;
        let selected = is_history_accelerator(&binding);
        if path == PATH {
            existing = Some((path.clone(), binding));
        } else if selected {
            let old_command = gsettings(&["get", &schema, "command"])?;
            if !is_shortcut_command(&old_command, "featherclip") {
                if let Ok(name) = gsettings(&["get", &schema, "name"])
                    && !name.trim_matches(['\'', '"']).is_empty()
                {
                    let name = name.trim_matches(['\'', '"']);
                    return Err(format!(
                        "Super+V is already assigned to '{name}' in GNOME Keyboard Settings"
                    )
                    .into());
                }
                return Err("Super+V is already assigned to another custom shortcut".into());
            }
            existing.get_or_insert((path.clone(), binding));
        }
    }

    let notifications = list(SHELL, NOTIFICATIONS)?;
    let mut remaining = notifications.clone();
    remaining.retain(|binding| !is_history_accelerator(binding));
    if remaining.is_empty() && !notifications.is_empty() {
        remaining.push("<Super>m".to_owned());
    }

    let (path, binding) = existing
        .as_ref()
        .cloned()
        .unwrap_or_else(|| (PATH.to_owned(), format!("'{}'", shortcuts::DEFAULT)));
    let schema = format!("{MEDIA}.custom-keybinding:{path}");
    if existing.is_none() {
        set(&schema, "name", "'FeatherClip Clipboard History'")?;
        set(&schema, "binding", &binding)?;
    }
    set(&schema, "command", &command)?;
    let released_notifications = remaining != notifications;
    if released_notifications {
        set(SHELL, NOTIFICATIONS, &serde_json::to_string(&remaining)?)?;
        if list(SHELL, NOTIFICATIONS)? != remaining {
            return Err("GNOME did not release its notification shortcut".into());
        }
        // Mutter rebuilds the key map from an idle callback. The media keys
        // daemon tries a custom binding only once per settings change.
        thread::sleep(SHELL_REBIND_DELAY);
    }

    let bind = if existing.is_some() {
        // A saved binding can have no Shell grab after a prior conflict. A
        // binding change asks the settings daemon to try again.
        rebind(&schema, &binding)
    } else {
        paths.push(path.clone());
        set(MEDIA, CUSTOM, &serde_json::to_string(&paths)?)
    };
    if let Err(error) = bind {
        if released_notifications {
            let _ = set(
                SHELL,
                NOTIFICATIONS,
                &serde_json::to_string(&notifications)?,
            );
        }
        return Err(error);
    }
    if released_notifications {
        // A busy Shell can still reject the first grab. Ask once more after
        // the idle rebuild, provided the user has kept this shortcut.
        thread::sleep(SHELL_REBIND_RETRY);
        if list(MEDIA, CUSTOM)?.contains(&path)
            && gsettings(&["get", &schema, "binding"])? == binding
            && gsettings(&["get", &schema, "command"])? == command
        {
            rebind(&schema, &binding)?;
        }
    }
    Ok(())
}

fn rebind(schema: &str, binding: &str) -> Result<()> {
    set(schema, "binding", "''")?;
    let result = set(schema, "binding", binding);
    if result.is_err() {
        let _ = set(schema, "binding", binding);
    }
    result
}

fn is_history_accelerator(value: &str) -> bool {
    let value = value.trim_matches(['\'', '"']);
    value.eq_ignore_ascii_case(shortcuts::DEFAULT) || value.eq_ignore_ascii_case("<Mod4>v")
}

fn is_shortcut_command(value: &str, command: &str) -> bool {
    let Some(executable) = value
        .trim_matches(['\'', '"'])
        .strip_suffix(" --toggle-history")
    else {
        return false;
    };
    let executable = executable.trim_end_matches('\'');
    executable == command
        || (executable.starts_with('/')
            && executable.rsplit('/').next() == Some(command)
            && !executable.chars().any(char::is_whitespace))
}

#[cfg(test)]
mod file_manager_tests {
    use super::is_file_manager_id;

    #[test]
    fn recognises_file_managers_and_the_desktop() {
        assert!(is_file_manager_id("org.gnome.Nautilus.desktop\norg.gnome.Nautilus\norg.gnome.Nautilus"));
        assert!(is_file_manager_id("\ncom.rastersoft.ding"));
        assert!(is_file_manager_id("nemo"));
        assert!(!is_file_manager_id("org.gnome.TextEditor.desktop\ngnome-text-editor"));
        assert!(!is_file_manager_id(""));
    }
}
