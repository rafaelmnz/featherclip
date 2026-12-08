//! Make FeatherClip's pointer match the desktop pointer on Wayland.
//!
//! On GNOME, FeatherClip deliberately opens its windows through XWayland so the
//! dock can be positioned (see `desktop::HistoryDock::new`). Winit's X11 backend
//! loads cursors with libXcursor, which picks the size in this order:
//!
//! 1. the `XCURSOR_SIZE` environment variable,
//! 2. the `Xcursor.size` X resource,
//! 3. a value derived from `Xft.dpi` or the screen height.
//!
//! GNOME exports `XCURSOR_SIZE` (and often `XCURSOR_THEME`) for *Wayland*
//! clients. That value is the logical size (for example 24), so on any scaled
//! display it is too small for an XWayland client, which renders in physical
//! pixels. gnome-settings-daemon publishes the correct, already scaled value
//! for X clients in the `RESOURCE_MANAGER` root property (`Xcursor.size`), but
//! the environment variable wins and hides it. The result is a pointer that is
//! smaller (or a different theme) than the rest of the desktop.
//!
//! This module runs once at start-up, before any window or thread exists, and
//! points libXcursor (XWayland path) or the Wayland cursor loader (native path)
//! at the values the desktop actually uses.
//!
//! The pointer can still end up too small, which only a restart fixed:
//!
//! - At login FeatherClip can start before gnome-settings-daemon has published its
//!   X resources (GNOME starts XWayland on demand), so only the logical Wayland size
//!   was known. `configure` now waits a few seconds for them.
//! - libXcursor and winit read the size once and keep their cursors, so a later
//!   change (display scale, monitor plugged in or out, XWayland restarted) never
//!   reaches a running FeatherClip. `watch` notices when the desktop's values no
//!   longer match the ones FeatherClip started with, and the app then restarts
//!   itself in place (`restart`) the next time none of its windows is showing.

use std::{
    env,
    process::Command,
    sync::OnceLock,
    time::{Duration, Instant},
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{AtomEnum, ChangeWindowAttributesAux, ConnectionExt as _, EventMask},
    },
};

/// The cursor chosen at start-up.
static CONFIGURED: OnceLock<Choice> = OnceLock::new();
/// How long to wait at start-up for gnome-settings-daemon's X resources.
const RESOURCES_WAIT: Duration = Duration::from_secs(4);

const MIN_SIZE: u32 = 8;
const MAX_SIZE: u32 = 512;

#[derive(Debug, Default, PartialEq)]
struct XResources {
    cursor_size: Option<u32>,
    cursor_theme: Option<String>,
    dpi: Option<f64>,
}

#[derive(Debug, Default, PartialEq)]
struct DesktopCursor {
    size: Option<u32>,
    theme: Option<String>,
    text_scaling: f64,
}

#[derive(Debug, PartialEq)]
struct Choice {
    size: Option<u32>,
    theme: Option<String>,
}

/// Configure `XCURSOR_SIZE` and `XCURSOR_THEME` for this process.
///
/// Call this at the top of `main`, before any thread is spawned and before the
/// winit event loop opens its display connection.
pub fn configure() {
    if env::var_os("WAYLAND_DISPLAY").is_none() {
        // Plain X11 sessions: libXcursor already reads the desktop's X resources.
        return;
    }
    let mut resources = read_x_resources();
    let started = Instant::now();
    // Logged in a moment ago: XWayland is up but gnome-settings-daemon has not
    // published the scaled values for X clients yet.
    while resources.as_ref().is_some_and(|r| r.cursor_size.is_none() && r.dpi.is_none())
        && started.elapsed() < RESOURCES_WAIT
    {
        std::thread::sleep(Duration::from_millis(200));
        resources = read_x_resources();
    }
    let choice = desktop_choice(resources.as_ref());
    apply("XCURSOR_SIZE", choice.size.map(|size| size.to_string()));
    apply("XCURSOR_THEME", choice.theme.clone());
    let _ = CONFIGURED.set(choice);
}

fn desktop_choice(resources: Option<&XResources>) -> Choice {
    let needs_desktop = match resources {
        Some(resources) => resources.cursor_size.is_none() || resources.cursor_theme.is_none(),
        None => true,
    };
    let desktop = (crate::gnome::is_session() && needs_desktop)
        .then(read_gnome_cursor)
        .unwrap_or_default();
    choose(resources, &desktop)
}

/// Watches the desktop's X resources for a cursor size or theme other than the one
/// FeatherClip started with (see the module notes). Runs on its own thread and X
/// connection; calls `on_stale` once when they differ.
pub fn watch(on_stale: impl FnOnce() + Send + 'static) {
    // Also with nothing chosen at start-up: the desktop may publish its values later.
    let Some(configured) = CONFIGURED.get() else { return };
    let _ = std::thread::Builder::new()
        .name("featherclip-cursor".into())
        .spawn(move || {
            let Ok((connection, screen)) = x11rb::connect(None) else { return };
            let Some(root) = connection.setup().roots.get(screen).map(|screen| screen.root) else {
                return;
            };
            let events = ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE);
            if connection.change_window_attributes(root, &events).is_err() || connection.flush().is_err() {
                return;
            }
            let stale = || {
                let now = desktop_choice(read_x_resources().as_ref());
                now.size.is_some() && &now != configured
            };
            // The desktop can publish its values between `configure` and this point (at
            // login, gnome-settings-daemon updates them once the Xwayland scale is set):
            // no change event would follow, so compare once now.
            if stale() {
                on_stale();
                return;
            }
            while let Ok(event) = connection.wait_for_event() {
                let Event::PropertyNotify(event) = event else { continue };
                if event.window != root || event.atom != u32::from(AtomEnum::RESOURCE_MANAGER) {
                    continue;
                }
                // gnome-settings-daemon rewrites the database several times in a row.
                std::thread::sleep(Duration::from_secs(1));
                while connection.poll_for_event().ok().flatten().is_some() {}
                if stale() {
                    on_stale();
                    return;
                }
            }
        });
}

/// The binary to start again, by its installed path (after a package upgrade
/// `/proc/self/exe` points at the old, deleted file), so the process keeps its name
/// (`featherclip`, not `exe`).
fn restart_binary() -> std::path::PathBuf {
    let running = std::fs::read_link("/proc/self/exe").unwrap_or_default();
    let text = running.to_string_lossy();
    let installed = text.strip_suffix(" (deleted)").unwrap_or(&text);
    if std::path::Path::new(installed).is_file() {
        installed.into()
    } else {
        "/proc/self/exe".into()
    }
}

/// Starts FeatherClip again in this process, in the background, so the pointer is
/// loaded at the desktop's current size. Only returns if that fails.
pub fn restart() {
    use std::os::unix::process::CommandExt;
    let error = Command::new(restart_binary()).arg("--background").exec();
    eprintln!("FeatherClip could not restart to update the pointer size: {error}");
}

/// Set on the process `start_fresh` starts, which has asked for a running FeatherClip.
const FRESH_START: &str = "FEATHERCLIP_FRESH_START";

/// Whether this process was started by `start_fresh`. Clears the marker, so programs
/// FeatherClip starts don't inherit it. Call at the start of `main`, before any thread.
pub fn fresh_start() -> bool {
    let fresh = env::var_os(FRESH_START).is_some();
    if fresh {
        // SAFETY: called at the start of `main`, before any thread exists (see `apply`).
        unsafe { env::remove_var(FRESH_START) };
    }
    fresh
}

/// Runs FeatherClip again in this process with the same arguments, marked so that it
/// doesn't ask for a running FeatherClip first. Only returns if that fails.
pub fn start_fresh(args: &[String]) {
    use std::os::unix::process::CommandExt;
    let error = Command::new(restart_binary()).args(args).env(FRESH_START, "1").exec();
    eprintln!("FeatherClip could not start fresh: {error}");
}

fn apply(name: &str, value: Option<String>) {
    let Some(value) = value else { return };
    if env::var(name).ok().as_deref() == Some(value.as_str()) {
        return;
    }
    // SAFETY: `configure` runs at the start of `main`, before FeatherClip
    // spawns threads, opens D-Bus connections or creates the event loop, so
    // no other thread can read the environment concurrently.
    unsafe { env::set_var(name, value) };
}

fn choose(resources: Option<&XResources>, desktop: &DesktopCursor) -> Choice {
    match resources {
        // An X display is reachable, so FeatherClip will use XWayland. Use the
        // physical size that the desktop publishes for X clients.
        Some(resources) => Choice {
            size: resources.cursor_size.or_else(|| {
                let scale = resources
                    .dpi
                    .map(|dpi| dpi / 96. / desktop.text_scaling.max(0.5))
                    .filter(|scale| scale.is_finite())
                    .map_or(1, |scale| (scale.round() as u32).clamp(1, 8));
                desktop.size.map(|size| clamp_size(size * scale))
            }),
            theme: resources
                .cursor_theme
                .clone()
                .or_else(|| desktop.theme.clone()),
        },
        // Native Wayland windows: the cursor loader scales a logical size itself.
        None => Choice {
            size: desktop.size,
            theme: desktop.theme.clone(),
        },
    }
}

fn clamp_size(size: u32) -> u32 {
    size.clamp(MIN_SIZE, MAX_SIZE)
}

fn read_x_resources() -> Option<XResources> {
    let (connection, screen) = x11rb::connect(None).ok()?;
    let root = connection.setup().roots.get(screen)?.root;
    let reply = connection
        .get_property(
            false,
            root,
            AtomEnum::RESOURCE_MANAGER,
            AtomEnum::STRING,
            0,
            // Length in 32-bit units: 256 KiB is far above any real database.
            64 * 1024,
        )
        .ok()?
        .reply()
        .ok()?;
    Some(parse_resources(&String::from_utf8_lossy(&reply.value)))
}

fn parse_resources(database: &str) -> XResources {
    let mut resources = XResources::default();
    for line in database.lines() {
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        let value = value.trim();
        match key.trim() {
            "Xcursor.size" => {
                resources.cursor_size = value
                    .parse::<f64>()
                    .ok()
                    .filter(|size| size.is_finite() && *size >= 1.)
                    .map(|size| clamp_size(size.round() as u32));
            }
            "Xcursor.theme" if valid_theme(value) => {
                resources.cursor_theme = Some(value.to_owned());
            }
            "Xft.dpi" => {
                resources.dpi = value
                    .parse::<f64>()
                    .ok()
                    .filter(|dpi| dpi.is_finite() && *dpi > 0.);
            }
            _ => {}
        }
    }
    resources
}

fn valid_theme(theme: &str) -> bool {
    !theme.is_empty()
        && theme.len() <= 255
        && !theme.contains(['/', '\0'])
        && !theme.chars().any(char::is_control)
}

fn read_gnome_cursor() -> DesktopCursor {
    const SCHEMA: &str = "org.gnome.desktop.interface";
    let get = |key: &str| {
        let output = Command::new("gsettings")
            .args(["get", SCHEMA, key])
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    parse_gnome(
        get("cursor-size").as_deref(),
        get("cursor-theme").as_deref(),
        get("text-scaling-factor").as_deref(),
    )
}

fn parse_gnome(size: Option<&str>, theme: Option<&str>, scaling: Option<&str>) -> DesktopCursor {
    // gsettings prints integers as `24` (or `int32 24`), strings as `'Adwaita'`.
    let size = size
        .map(|value| value.trim_start_matches("int32").trim())
        .and_then(|value| value.parse::<u32>().ok())
        .filter(|size| *size > 0)
        .map(clamp_size);
    let theme = theme
        .map(|value| value.trim().trim_matches(['\'', '"']))
        .filter(|value| valid_theme(value))
        .map(str::to_owned);
    let text_scaling = scaling
        .and_then(|value| value.trim().parse::<f64>().ok())
        .filter(|value| value.is_finite() && *value > 0.)
        .unwrap_or(1.);
    DesktopCursor {
        size,
        theme,
        text_scaling,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_scaled_cursor_published_for_x_clients() {
        let database =
            "Xft.antialias:\t1\nXft.dpi:\t192\nXcursor.size:\t48\nXcursor.theme:\tAdwaita\n";
        assert_eq!(
            parse_resources(database),
            XResources {
                cursor_size: Some(48),
                cursor_theme: Some("Adwaita".into()),
                dpi: Some(192.),
            }
        );
        assert_eq!(
            parse_resources("Xcursor.theme:\t../evil\n").cursor_theme,
            None
        );
        assert_eq!(parse_resources("Xcursor.size:\tbogus\n").cursor_size, None);
    }

    #[test]
    fn x_resources_win_over_the_logical_wayland_environment() {
        // GNOME at 200 %: Wayland env says 24, gsd publishes 48 for X clients.
        let resources =
            parse_resources("Xft.dpi:\t192\nXcursor.size:\t48\nXcursor.theme:\tAdwaita\n");
        let choice = choose(Some(&resources), &DesktopCursor::default());
        assert_eq!(choice.size, Some(48));
        assert_eq!(choice.theme.as_deref(), Some("Adwaita"));
    }

    #[test]
    fn scales_the_gnome_setting_when_x_resources_lack_a_size() {
        let resources = parse_resources("Xft.dpi:\t240\n");
        let desktop = parse_gnome(Some("24"), Some("'Bibata'"), Some("1.25"));
        // 240 dpi / 96 / 1.25 text scaling = scale 2.
        assert_eq!(
            choose(Some(&resources), &desktop),
            Choice {
                size: Some(48),
                theme: Some("Bibata".into()),
            }
        );
    }

    #[test]
    fn native_wayland_uses_the_logical_gnome_size() {
        let desktop = parse_gnome(Some("int32 32"), Some("'Adwaita'"), None);
        assert_eq!(
            choose(None, &desktop),
            Choice {
                size: Some(32),
                theme: Some("Adwaita".into()),
            }
        );
    }
}
