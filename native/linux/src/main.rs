// The Linux desktop app: the shared desktop app (`featherclip-desktop`: interface, history,
// settings, devices, pairing, OCR screen) on top of X11/Wayland, portals, D-Bus and GNOME.
use featherclip_core::{clipboard_markup, files, history, storage};
use featherclip_desktop::{
    DragGeometry, DragPreview, Events, FeatherClip, HistoryWindow, LaunchMode, OcrLanguage,
    Platform, Shortcut,
};
mod autostart;
mod bus;
mod clipboard;
mod cursor;
mod desktop;
mod drag;
mod gnome;
mod ocr;
mod paste_input;
mod shortcuts;

use clipboard::ClipboardService;
use history::{Clip, Store};
use slint::ComponentHandle;
use std::{
    cell::{OnceCell, RefCell},
    path::{Path, PathBuf},
    rc::Rc,
};

struct Linux {
    clipboard: ClipboardService,
    shortcuts: shortcuts::Service,
    dock: Rc<desktop::HistoryDock>,
    /// The D-Bus connection that serves commands; GNOME's tray extension talks to it.
    commands: OnceCell<bus::Connection>,
    gnome_tray_session: OnceCell<bus::Connection>,
    theme_monitor: RefCell<Option<gnome::ThemeMonitor>>,
    /// PRETTY_NAME from /etc/os-release.
    system: String,
}

impl Linux {
    fn start(dock: Rc<desktop::HistoryDock>, events: Events<shortcuts::Binding>, store: &Store) -> Self {
        let clipboard = ClipboardService::start(events.clipboard());
        let binding = shortcuts::Binding::saved(store.value(featherclip_desktop::SHORTCUT_PREFERENCE).as_deref());
        let shortcuts = shortcuts::Service::start(binding, events.messages());
        let system = std::fs::read_to_string("/etc/os-release")
            .ok()
            .and_then(|release| {
                release
                    .lines()
                    .find_map(|line| line.strip_prefix("PRETTY_NAME="))
                    .map(|name| name.trim_matches('"').to_owned())
            })
            .unwrap_or_else(|| "Linux".into());
        Self {
            clipboard,
            shortcuts,
            dock,
            commands: OnceCell::new(),
            gnome_tray_session: OnceCell::new(),
            theme_monitor: RefCell::new(None),
            system,
        }
    }
}

impl Shortcut for shortcuts::Binding {
    fn saved(value: Option<&str>) -> Option<Self> {
        shortcuts::Binding::saved(value)
    }

    fn capture(text: &str, modifiers: [bool; 4]) -> Option<Self> {
        shortcuts::Binding::capture(text, modifiers)
    }

    fn label(&self) -> String {
        shortcuts::Binding::label(self)
    }

    fn accelerator(&self) -> String {
        shortcuts::Binding::accelerator(self)
    }
}

impl Platform for Linux {
    type Shortcut = shortcuts::Binding;
    const DEVICE_FALLBACK: &'static str = "Linux device";
    const LIBRARY_GROUP: &'static str = "linux";
    const PASTE_ACCESS_LABEL: (&'static str, &'static str) =
        ("Automatic paste in Wayland apps", "Request keyboard access for this session");

    fn device_name() -> Option<String> {
        std::fs::read_to_string("/proc/sys/kernel/hostname")
            .ok()
            .map(|value| value.trim().chars().take(32).collect::<String>())
    }

    fn system_name(&self) -> String {
        self.system.clone()
    }

    fn platform_label(&self) -> String {
        format!("Linux · {}", self.system)
    }

    fn system_dark(&self) -> bool {
        gnome::color_scheme_is_dark().unwrap_or(false)
    }

    fn watch_theme(&self, main: &FeatherClip) {
        if let Some(folder) = featherclip_desktop::snapshot::folder() {
            featherclip_desktop::snapshot::start(folder, main.as_weak());
        }
        let monitor = if gnome::is_session() {
            let view = main.as_weak();
            gnome::watch_color_scheme(move |dark| {
                let _ = view.upgrade_in_event_loop(move |ui| ui.invoke_system_theme_changed(dark));
            })
            .ok()
        } else {
            None
        };
        if monitor.is_none() {
            let view = main.as_weak();
            desktop::watch_theme(main.window(), move |dark| {
                if let Some(ui) = view.upgrade() {
                    ui.invoke_system_theme_changed(dark);
                }
            });
        }
        *self.theme_monitor.borrow_mut() = monitor;
    }

    fn focus_window(&self, window: &slint::Window) {
        desktop::focus_window(window);
    }

    fn copy(&self, clip: Clip) -> Result<(), &'static str> {
        self.clipboard.copy(clip)
    }

    fn copy_quietly(&self, clip: Clip) -> Result<(), &'static str> {
        self.clipboard.copy_quietly(clip)
    }

    fn clear_private_text(&self, texts: &[String]) {
        self.clipboard.clear_if_holding(texts.to_vec());
    }

    fn cut(&self, id: i32, clip: Clip) -> Result<(), &'static str> {
        self.clipboard.cut(id, clip)
    }

    fn paste(&self, ui: &HistoryWindow, clip: Clip, record: bool) {
        let clipboard = self.clipboard.clone();
        let view = ui.as_weak();
        self.dock.close_then(ui, move |target| {
            if let Err(error) = clipboard.insert(clip, target, record)
                && let Some(ui) = view.upgrade()
            {
                ui.set_notice(error.into());
            }
        });
    }

    fn paste_access(&self) -> Option<bool> {
        paste_input::portal_available(std::env::var_os("WAYLAND_DISPLAY").is_some(), gnome::is_session())
            .then_some(false)
    }

    fn set_paste_access(&self, enabled: bool) -> Result<(), &'static str> {
        self.clipboard.set_wayland_paste_access(enabled)
    }

    fn create_history_window(&self) -> Result<HistoryWindow, slint::PlatformError> {
        self.dock.create_window()
    }

    fn connect_history_window(&self, ui: &HistoryWindow) {
        featherclip_desktop::snapshot::history_created(ui);
        let dock = Rc::downgrade(&self.dock);
        ui.on_cancel_drag(move || {
            if let Some(dock) = dock.upgrade() {
                dock.cancel_drag();
            }
        });
        let dock = Rc::downgrade(&self.dock);
        ui.on_finish_drag(move || {
            if let Some(dock) = dock.upgrade() {
                dock.finish_drag();
            }
        });
        let dock = Rc::downgrade(&self.dock);
        let window = ui.as_weak();
        ui.on_drag_motion(move |x, y, outside| {
            if let (Some(dock), Some(window)) = (dock.upgrade(), window.upgrade()) {
                dock.drag_motion(&window, x, y, outside);
            }
        });
        self.dock.connect_dismiss(ui);
    }

    fn toggle_history_window(&self, ui: &HistoryWindow, height: f32) -> Result<(), slint::PlatformError> {
        self.dock.toggle(ui, height)
    }

    fn history_window_open(&self) -> bool {
        self.dock.is_open()
    }

    fn close_history_window_then(&self, ui: &HistoryWindow, action: Box<dyn FnOnce()>) {
        self.dock.close_then(ui, move |_| action());
    }

    fn can_drag(&self) -> bool {
        self.dock.can_begin_drag()
    }

    fn drag(&self, ui: &HistoryWindow, clip: Clip, geometry: DragGeometry) -> history::Result<()> {
        let (origin, cancelled) = self.dock.begin_drag(ui, geometry)?;
        let weak = ui.as_weak();
        let clipboard = self.clipboard.clone();
        // As when pasting: a remote desktop clip must not count as copied on this device.
        let record = clip.source == history::Source::Here;
        std::thread::spawn(move || {
            let result = drag::run(clip, origin, &cancelled, |(x, y), outside| {
                let cancelled = cancelled.clone();
                let _ = weak.upgrade_in_event_loop(move |ui| {
                    if !cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                        ui.invoke_drag_motion(x, y, outside);
                    }
                });
            })
            .map_err(|error| error.to_string());
            let _ = weak.upgrade_in_event_loop(move |ui| {
                if cancelled.load(std::sync::atomic::Ordering::Relaxed) {
                    return;
                }
                ui.invoke_finish_drag();
                match result {
                    Ok(Some((clip, target))) => {
                        if let Err(error) = clipboard.insert(clip, Some(target), record) {
                            ui.set_notice(error.into());
                        }
                    }
                    Ok(None) => {}
                    Err(error) => ui.set_notice(error.into()),
                }
            });
        });
        Ok(())
    }

    fn set_shortcut(&self, binding: Option<Self::Shortcut>) -> Result<(), &'static str> {
        self.shortcuts.set(binding)
    }

    fn serve_commands(&self, main: &FeatherClip, tray_changed: Box<dyn Fn()>) -> bool {
        let history_window = main.as_weak();
        let main_window = main.as_weak();
        let open_history = main.as_weak();
        let Ok(connection) = desktop::serve_commands(
            move || {
                let _ = history_window.upgrade_in_event_loop(|ui| ui.invoke_history());
            },
            move || {
                let _ = main_window.upgrade_in_event_loop(|ui| ui.invoke_show_main());
            },
            move || {
                let _ = open_history.upgrade_in_event_loop(|ui| ui.invoke_show_history());
            },
            {
                let clipboard = self.clipboard.clone();
                move |focused| clipboard.file_manager_focused(focused)
            },
        ) else {
            return false;
        };
        self.dock.connect_session(&connection);
        if gnome::is_session() {
            let _ = self.gnome_tray_session.set(connection.clone());
            gnome::watch_tray(connection.clone(), tray_changed);
        }
        let _ = self.commands.set(connection);
        true
    }

    fn native_tray(&self) -> bool {
        self.gnome_tray_session.get().is_some_and(gnome::update_tray)
    }

    fn launch_at_login(&self) -> bool {
        autostart::enabled()
    }

    fn set_launch_at_login(&self, enabled: bool) -> history::Result<()> {
        autostart::set_enabled(enabled)
    }

    /// Pointer size changed on the desktop since start-up: once the watcher says so, check
    /// every few seconds and restart in place when no FeatherClip window is showing (see
    /// `cursor`). Nothing runs before that.
    fn started(app: &Rc<featherclip_desktop::App<Self>>) {
        let cursor_check = Rc::new(app.action(|app| {
            if !app.any_window_visible() && !app.choosing_path() {
                cursor::restart();
            }
        }));
        CURSOR_STALE.with(|slot| {
            *slot.borrow_mut() = Some(Rc::new(move || {
                let check = cursor_check.clone();
                CURSOR_TIMER.with(|timer| {
                    timer.start(slint::TimerMode::Repeated, std::time::Duration::from_secs(5), move || check());
                });
            }));
        });
        cursor::watch(|| {
            let _ = slint::invoke_from_event_loop(|| {
                if let Some(start) = CURSOR_STALE.with(|slot| slot.borrow().clone()) {
                    start();
                }
            });
        });
    }

    fn choose_path(folder: bool) -> history::Result<Vec<PathBuf>> {
        clipboard::choose_path(folder)
    }

    /// Opens a file with the desktop's default app (and reaps the helper process).
    fn open_path(path: &Path) -> history::Result<()> {
        let mut child = std::process::Command::new("xdg-open").arg(path).spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    /// ~/.cache, not $XDG_RUNTIME_DIR: confined viewers (Ubuntu's AppArmor profile for
    /// Loupe, for one) may read images under ~/.cache but not under /run/user.
    fn viewer_directory() -> Option<PathBuf> {
        std::env::var_os("XDG_CACHE_HOME")
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
            .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".cache")))
            .map(|base| base.join("featherclip/open"))
    }

    fn play_sound(id: &str, preview: bool) {
        let id = featherclip_core::sound::normalize(id);
        std::thread::spawn(move || {
            if !preview && gnome::do_not_disturb() {
                return;
            }
            // Without a runtime folder, FeatherClip's own (0700) data folder, never a
            // shared /tmp where another user could plant the file first.
            let Some(directory) = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).or_else(|| {
                history::data_path().ok().and_then(|path| path.parent().map(PathBuf::from))
            }) else {
                return;
            };
            let path = directory.join(featherclip_core::sound::file_name(id));
            if !path.exists() && std::fs::write(&path, featherclip_core::sound::wav(id)).is_err() {
                return;
            }
            for player in ["pw-play", "paplay", "aplay"] {
                let mut command = std::process::Command::new(player);
                if player == "aplay" {
                    command.arg("-q");
                }
                if let Ok(mut child) = command
                    .arg(&path)
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .spawn()
                {
                    let _ = child.wait();
                    return;
                }
            }
        });
    }

    fn ocr_available(language: &OcrLanguage) -> bool {
        language.is_available()
    }

    fn recognize_text(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
        ocr::recognize(png, languages)
    }

    fn recognize_text_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
        ocr::recognize_thorough(png, languages)
    }

    fn download_ocr(language: &OcrLanguage) -> history::Result<()> {
        ocr::download(language)
    }
}

thread_local! {
    static CURSOR_TIMER: slint::Timer = slint::Timer::default();
    static CURSOR_STALE: RefCell<Option<Rc<dyn Fn()>>> = const { RefCell::new(None) };
}

fn main() -> history::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let launch = match args.as_slice() {
        [] => Some((LaunchMode::Main, "OpenMain")),
        [option] if option == "--toggle-history" => Some((LaunchMode::History, "ToggleHistory")),
        [option] if option == "--background" => Some((LaunchMode::Background, "Ping")),
        _ => None,
    };
    if let Some((_, command)) = launch {
        if !cursor::fresh_start() {
            // A running FeatherClip answers at once: ask it before the pointer setup,
            // which can take a while (Super+V must open the history without delay).
            if desktop::send_command(command) {
                return Ok(());
            }
            // Nobody answered, so this process becomes FeatherClip. The pointer setup
            // must run before any thread exists and D-Bus has started some: start
            // again, fresh. Only returns if that fails; then go on without the pointer
            // setup, since threads exist now.
            cursor::start_fresh(&args);
        } else {
            // Must run before any thread, D-Bus connection or window exists.
            cursor::configure();
        }
    }
    if launch.is_some_and(|(_, command)| desktop::send_command(command)) {
        return Ok(());
    }
    let storage_error = if launch.is_some() {
        storage::apply_pending_directory()
            .err()
            .map(|error| error.to_string())
    } else {
        None
    };
    let mut store = Store::open(&history::data_path()?)?;
    match args.as_slice() {
        [option] if option == "--check-db" => {
            store.search("fts", None)?;
            println!("SQLite {} · FTS5 available", rusqlite::version());
            return Ok(());
        }
        [option, query] if option == "--search" => {
            for entry in store.search(query, None)? {
                println!(
                    "{}\t{}\t{}",
                    entry.id,
                    entry.kind.key(),
                    entry.text.replace('\n', " ")
                );
            }
            return Ok(());
        }
        [option, path] if option == "--import" => {
            println!("Imported {} items", store.import(Path::new(path))?);
            return Ok(());
        }
        _ => {}
    }
    let (mode, _) = launch.ok_or(
        "Usage: featherclip [--background | --toggle-history | --check-db | --search QUERY | --import PATH]",
    )?;
    // Chooses the Slint backend (XWayland on GNOME), so it comes before any window.
    let dock = desktop::HistoryDock::new()?;
    featherclip_desktop::run(store, mode, storage_error, |events, store| Linux::start(dock, events, store))
}
