// The Windows app (Windows 11 on Arm64, also x64): the shared desktop app
// (`featherclip-desktop`: interface, history, settings, devices, pairing, OCR screen) on top
// of Win32. Same plan as the macOS port (`MACOS.md`): only the operating-system layer is new.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
// Elsewhere only the shortcut tests build (`cargo test -p featherclip-windows` on any host).
#![cfg_attr(not(windows), allow(dead_code, unused_macros))]

#[cfg(not(windows))]
fn main() {
    eprintln!("featherclip-windows builds for Windows only (tools/build-windows.sh cross-compiles it).");
}

/// `FEATHERCLIP_DEBUG=1`: key, shortcut and window events on stderr; `FEATHERCLIP_DEBUG=<file>`
/// appends them to that file instead (development aid).
macro_rules! debug {
    ($($arg:tt)*) => {
        if let Some(target) = std::env::var_os("FEATHERCLIP_DEBUG") {
            let line = format!("{:?} {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() % 100_000, format!($($arg)*));
            if target == "1" {
                eprintln!("{line}");
            } else if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(&target) {
                use std::io::Write as _;
                let _ = writeln!(file, "{line}");
            }
        }
    };
}
#[allow(unused_imports)]
pub(crate) use debug;

#[cfg(windows)]
mod admin;
#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
mod dock;
#[cfg(windows)]
mod drag;
#[cfg(windows)]
mod files;
#[cfg(windows)]
mod fonts;
#[cfg(windows)]
mod keyboard;
#[cfg(windows)]
mod login;
#[cfg(windows)]
mod ocr;
mod shortcut;
#[cfg(windows)]
mod tray;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() -> featherclip_core::history::Result<()> {
    app::main()
}

#[cfg(windows)]
mod app {
    use crate::{admin, clipboard, dock, drag, files, keyboard, login, ocr, shortcut, tray, win};
    use featherclip_core::{history, storage};
    use featherclip_desktop::{
        DragGeometry, Events, FeatherClip, HistoryWindow, LaunchMode, OcrLanguage, Palette, Platform,
        SHORTCUT_PREFERENCE, SettingRow, Shortcut as _, paste_wait, screens, snapshot,
    };
    use history::{Clip, Store};
    use slint::{ComponentHandle, Global as _, winit_030::WinitWindowAccessor};
    use std::{
        path::{Path, PathBuf},
        rc::Rc,
        sync::Arc,
        time::Duration,
    };
    use windows::{
        Win32::{
            System::SystemInformation::{ComputerNameDnsHostname, GetComputerNameExW},
            UI::WindowsAndMessaging::SetForegroundWindow,
        },
        core::{PWSTR, w},
    };

    pub type EventMessage = featherclip_desktop::EventMessage<shortcut::Shortcut>;

    const HOLD_PREFERENCE: &str = "hold-control-v";
    const HOLD_TIME_PREFERENCE: &str = "hold-control-v-ms";
    const HOLD_TIME_DEFAULT: i32 = 500;

    struct Windows {
        dock: Rc<dock::HistoryDock>,
        clipboard: clipboard::Clipboard,
        keyboard: keyboard::Keyboard,
        messages: Arc<dyn Fn(EventMessage) + Send + Sync>,
        tray_shown: std::cell::Cell<bool>,
    }

    impl Windows {
        fn start(dock: Rc<dock::HistoryDock>, events: Events<shortcut::Shortcut>, store: &Store) -> Self {
            let messages: Arc<dyn Fn(EventMessage) + Send + Sync> = Arc::new(events.messages());
            let clipboard = clipboard::Clipboard::start(events.clipboard());
            let (enabled, milliseconds) = hold_settings(store);
            let open = messages.clone();
            let keyboard = keyboard::Keyboard::start(enabled, milliseconds, move || open(EventMessage::History));
            let saved = shortcut::Shortcut::saved(store.value(SHORTCUT_PREFERENCE).as_deref());
            keyboard.set_combo(saved.and_then(|binding| binding.combo()));
            win::set_explorer_win_v(uses_win_v(store));
            let windows = Self { dock, clipboard, keyboard, messages, tray_shown: Default::default() };
            // After an update (or from 0.9.0, whose task started the per-user copy) the
            // administrator copy in Program Files is copied again, with one approval.
            if store.preference(ADMIN_PREFERENCE, false) && !admin::elevated() && !admin::copy_is_current() {
                windows.status("Updating FeatherClip's administrator copy: approve it to keep working over administrator windows");
                windows.set_admin(true);
            }
            windows
        }

        /// Sets up or removes the admin task on a thread (the approval prompt waits for the user).
        /// Turning it on restarts FeatherClip through the task right away.
        fn set_admin(&self, on: bool) {
            let messages = self.messages.clone();
            std::thread::spawn(move || {
                let result = if on { admin::create_task() } else { admin::delete_task(false) };
                let message = match (&result, on) {
                    (Ok(()), true) => "Restarting FeatherClip with administrator rights".to_owned(),
                    (Ok(()), false) => "FeatherClip runs without administrator rights from its next start".to_owned(),
                    (Err(error), _) => error.to_string(),
                };
                messages(EventMessage::Status(message));
                let failed = result.is_err();
                let _ = slint::invoke_from_event_loop(move || {
                    if failed {
                        // Show the switch as it really is.
                        if let Ok(store) = Store::open(&history::data_path().unwrap_or_default()) {
                            let _ = store.set_preference(ADMIN_PREFERENCE, !on);
                        }
                    } else if on && admin::run_task() {
                        tray::remove();
                        let _ = slint::quit_event_loop();
                    }
                });
            });
        }

        fn status(&self, message: impl Into<String>) {
            (self.messages)(EventMessage::Status(message.into()));
        }
    }

    /// Bumped when the Windows defaults change; installs from before get them once.
    const DEFAULTS_PREFERENCE: &str = "windows-defaults";
    const DEFAULTS_VERSION: &str = "2";

    /// The Windows defaults (owner, 2026-12-01): Win+V opens the history in place of Windows'
    /// own clipboard history, hold Ctrl+V is off, and the history window is 300 px tall.
    /// Earlier test builds saved hold Ctrl+V and no key shortcut, so those are reset once.
    fn apply_defaults(store: &Store) {
        if store.value(DEFAULTS_PREFERENCE).as_deref() == Some(DEFAULTS_VERSION) {
            return;
        }
        let history = shortcut::Shortcut::default_history().accelerator();
        let _ = store.set_value(SHORTCUT_PREFERENCE, &history);
        let _ = store.set_preference(HOLD_PREFERENCE, false);
        let _ = store.set_value(DOCK_HEIGHT_PREFERENCE, &DOCK_HEIGHT_DEFAULT.to_string());
        let _ = store.set_value(DEFAULTS_PREFERENCE, DEFAULTS_VERSION);
    }

    /// The shared app's history window height preference (Settings › Search window).
    /// Settings › Shortcuts › "Use Win+V for FeatherClip" (mirrors the history shortcut).
    const WIN_V_PREFERENCE: &str = "use-win-v";

    fn uses_win_v(store: &Store) -> bool {
        shortcut::Shortcut::saved(store.value(SHORTCUT_PREFERENCE).as_deref())
            == Some(shortcut::Shortcut::default_history())
    }

    /// Settings › Shortcuts › "Work over administrator windows" (see `admin.rs`).
    const ADMIN_PREFERENCE: &str = "run-as-administrator";

    const DOCK_HEIGHT_PREFERENCE: &str = "dock-height";
    const DOCK_HEIGHT_DEFAULT: i32 = 300;

    fn hold_settings(store: &Store) -> (bool, u64) {
        let milliseconds = store.number(HOLD_TIME_PREFERENCE, HOLD_TIME_DEFAULT.into(), 300, 1000);
        // Off by default: Win+V opens the history (owner, 2026-12-01).
        let _ = store;
        (false, milliseconds as u64)
    }

    /// A string value under `HKEY_LOCAL_MACHINE`.
    fn machine_string(key: windows::core::PCWSTR, value: windows::core::PCWSTR) -> Option<String> {
        use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        let mut buffer = vec![0u16; 256];
        let mut size = (buffer.len() * 2) as u32;
        unsafe {
            RegGetValueW(HKEY_LOCAL_MACHINE, key, value, RRF_RT_REG_SZ, None, Some(buffer.as_mut_ptr().cast()), Some(&mut size))
        }
        .ok()
        .ok()?;
        Some(String::from_utf16_lossy(&buffer[..(size as usize / 2).saturating_sub(1)]))
    }

    /// "Windows 11" (build 22000 and later), with the feature update ("25H2") and build.
    fn windows_version() -> (String, Option<String>) {
        let key = w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
        let build = machine_string(key, w!("CurrentBuildNumber"));
        let major = match build.as_deref().and_then(|build| build.parse::<u32>().ok()) {
            Some(number) if number >= 22_000 => "Windows 11",
            Some(_) => "Windows 10",
            None => "Windows",
        };
        let detail = match (machine_string(key, w!("DisplayVersion")), build) {
            (Some(release), Some(build)) => Some(format!("{release} (build {build})")),
            (None, Some(build)) => Some(format!("build {build}")),
            _ => None,
        };
        (major.into(), detail)
    }

    fn architecture() -> &'static str {
        match std::env::consts::ARCH {
            "aarch64" => "Arm64",
            "x86_64" => "x64",
            other => other,
        }
    }

    impl Platform for Windows {
        type Shortcut = shortcut::Shortcut;
        const DEVICE_FALLBACK: &'static str = "Windows PC";
        const LIBRARY_GROUP: &'static str = "windows";
        const PASTE_ACCESS_LABEL: (&'static str, &'static str) = ("Automatic paste", "");

        fn device_name() -> Option<String> {
            let mut buffer = vec![0u16; 256];
            let mut size = buffer.len() as u32;
            unsafe { GetComputerNameExW(ComputerNameDnsHostname, Some(PWSTR(buffer.as_mut_ptr())), &mut size) }.ok()?;
            let name = String::from_utf16_lossy(&buffer[..size as usize]);
            (!name.is_empty()).then(|| name.chars().take(32).collect())
        }

        fn system_name(&self) -> String {
            match windows_version() {
                (major, Some(detail)) => format!("{major} {detail}"),
                (major, None) => major,
            }
        }

        fn platform_label(&self) -> String {
            format!("{} · {}", windows_version().0, architecture())
        }

        fn system_dark(&self) -> bool {
            win::system_dark()
        }

        fn watch_theme(&self, main: &FeatherClip) {
            if let Some(folder) = snapshot::folder() {
                snapshot::start(folder, main.as_weak());
            }
            // The title bar follows FeatherClip's own theme (Settings › Appearance), which can
            // differ from the system's. It is checked after the window's own events (showing it
            // focuses it; a theme change comes from a click or key in it, or from the system),
            // instead of polling.
            let view = main.as_weak();
            let applied: std::rc::Rc<std::cell::Cell<Option<(isize, bool)>>> = Default::default();
            let check = move || {
                let Some(ui) = view.upgrade() else { return };
                let Some(window) = win::hwnd(ui.window()) else { return };
                let palette = Palette::get(&ui);
                let dark = palette.get_dark();
                if applied.get() != Some((window.0 as isize, dark)) {
                    applied.set(Some((window.0 as isize, dark)));
                    win::style_frame(window, dark, palette.get_background());
                }
            };
            let view = main.as_weak();
            main.window().on_winit_window_event(move |_, event| {
                use slint::winit_030::winit::event::WindowEvent;
                if let WindowEvent::ThemeChanged(theme) = event
                    && let Some(ui) = view.upgrade()
                {
                    ui.invoke_system_theme_changed(*theme == slint::winit_030::winit::window::Theme::Dark);
                }
                if matches!(
                    event,
                    WindowEvent::ThemeChanged(_)
                        | WindowEvent::Focused(_)
                        | WindowEvent::Occluded(_)
                        | WindowEvent::Resized(_)
                        | WindowEvent::MouseInput { .. }
                        | WindowEvent::KeyboardInput { .. }
                ) {
                    check();
                    // Again once Slint has handled the event (a click may switch the theme).
                    slint::Timer::single_shot(Duration::ZERO, check.clone());
                }
                slint::winit_030::EventResult::Propagate
            });
            let dark = win::system_dark();
            main.invoke_system_theme_changed(dark);
        }

        fn focus_window(&self, window: &slint::Window) {
            match win::hwnd(window) {
                Some(handle) => win::force_foreground(handle),
                None => {
                    window.with_winit_window(|native| native.focus_window());
                }
            }
        }

        fn copy(&self, clip: Clip) -> Result<(), &'static str> {
            match self.clipboard.write(&clip, false) {
                Ok(()) => self.status("Copied to clipboard"),
                Err(error) => self.status(error.to_string()),
            }
            Ok(())
        }

        fn clear_private_text(&self, texts: &[String]) {
            self.clipboard.clear_if_holding(texts);
        }

        fn copy_quietly(&self, clip: Clip) -> Result<(), &'static str> {
            if let Err(error) = self.clipboard.write(&clip, true) {
                self.status(error.to_string());
            }
            Ok(())
        }

        fn cut(&self, id: i32, clip: Clip) -> Result<(), &'static str> {
            let fingerprint = *clip.fingerprint().as_bytes();
            match self.clipboard.write(&clip, true) {
                Ok(()) => (self.messages)(EventMessage::Cut(id, fingerprint)),
                Err(error) => self.status(error.to_string()),
            }
            Ok(())
        }

        fn paste(&self, ui: &HistoryWindow, clip: Clip, record: bool) {
            let clipboard = self.clipboard.clone();
            let messages = self.messages.clone();
            let dock = Rc::downgrade(&self.dock);
            self.dock.close_then(
                ui,
                Box::new(move || {
                    if let Err(error) = clipboard.write(&clip, !record) {
                        messages(EventMessage::Status(error.to_string()));
                        return;
                    }
                    let Some(target) = dock.upgrade().and_then(|dock| dock.take_previous()) else {
                        // No window to look for: give whichever is next a moment to come to the front.
                        slint::Timer::single_shot(Duration::from_millis(120), keyboard::post_control_v);
                        return;
                    };
                    // FeatherClip is in front, so Windows lets it give the focus back.
                    let _ = unsafe { SetForegroundWindow(target) };
                    paste_wait::when_in_front(
                        move || win::in_front(target),
                        keyboard::other_modifier_held,
                        keyboard::post_control_v,
                        move || {
                            let message = "Copied to clipboard. Press Ctrl+V to paste.";
                            tray::notify(message); // both windows are closed or behind
                            messages(EventMessage::Status(message.into()));
                        },
                    );
                }),
            );
        }

        fn paste_access(&self) -> Option<bool> {
            None
        }

        fn set_paste_access(&self, _enabled: bool) -> Result<(), &'static str> {
            Ok(())
        }

        fn create_history_window(&self) -> Result<HistoryWindow, slint::PlatformError> {
            self.dock.create_window()
        }

        fn connect_history_window(&self, ui: &HistoryWindow) {
            self.dock.connect(ui);
            snapshot::history_created(ui);
        }

        fn toggle_history_window(&self, ui: &HistoryWindow, height: f32) -> Result<(), slint::PlatformError> {
            self.dock.toggle(ui, height)
        }

        fn history_window_open(&self) -> bool {
            self.dock.is_open()
        }

        fn close_history_window_then(&self, ui: &HistoryWindow, action: Box<dyn FnOnce()>) {
            self.dock.close_then(ui, action);
        }

        fn can_drag(&self) -> bool {
            true
        }

        fn drag(&self, ui: &HistoryWindow, clip: Clip, geometry: DragGeometry) -> history::Result<()> {
            let dock = Rc::downgrade(&self.dock);
            let view = ui.as_weak();
            let grab = (geometry.x + geometry.grab_x, geometry.y + geometry.grab_y);
            drag::start(ui, &clip, geometry, Self::viewer_directory(), move |dropped| {
                let (Some(dock), Some(ui)) = (dock.upgrade(), view.upgrade()) else {
                    return;
                };
                // The drag loop kept the button release for itself: let the card know it was let go.
                ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
                    position: slint::LogicalPosition::new(grab.0, grab.1),
                    button: slint::platform::PointerEventButton::Left,
                });
                if dropped {
                    dock.dismiss(&ui);
                }
            })
        }

        fn set_shortcut(&self, binding: Option<Self::Shortcut>) -> Result<(), &'static str> {
            let combo = match &binding {
                Some(binding) if binding.is_paste() => {
                    return Err("Ctrl+V pastes. Pick another shortcut");
                }
                Some(binding) => Some(binding.combo().ok_or("This key can't be used in a shortcut")?),
                None => None,
            };
            self.keyboard.set_combo(combo);
            win::set_explorer_win_v(binding == Some(shortcut::Shortcut::default_history()));
            (self.messages)(EventMessage::ShortcutChanged(Ok((binding, false))));
            Ok(())
        }

        fn shortcut_rows(&self, store: &Store) -> Vec<SettingRow> {
            // The switch shows whether the history shortcut is Win+V.
            let _ = store.set_preference(WIN_V_PREFERENCE, uses_win_v(store));
            vec![
                SettingRow {
                    description: "Opens FeatherClip instead of the Windows clipboard history".into(),
                    ..screens::toggle(store, "Use Win+V for FeatherClip", WIN_V_PREFERENCE, "keyboard", screens::BLUE, true)
                },
                SettingRow {
                    description: "Runs FeatherClip with administrator rights, so Win+V and paste also work while an \
                                  administrator window is in front. Windows asks for approval once"
                        .into(),
                    ..screens::toggle(store, "Work over administrator windows", ADMIN_PREFERENCE, "shield", screens::BLUE, false)
                },
            ]
        }

        fn preference_changed(&self, key: &str, store: &Store) {
            if key == ADMIN_PREFERENCE {
                self.set_admin(store.preference(ADMIN_PREFERENCE, false));
                return;
            }
            if key != WIN_V_PREFERENCE {
                return;
            }
            let on = store.preference(WIN_V_PREFERENCE, true);
            if on {
                let _ = self.set_shortcut(Some(shortcut::Shortcut::default_history()));
            } else if uses_win_v(store) {
                // Win+V goes back to Windows; a different shortcut chosen earlier stays.
                let _ = self.set_shortcut(None);
            }
        }

        fn serve_commands(&self, main: &FeatherClip, _tray_changed: Box<dyn Fn()>) -> bool {
            let view = main.as_weak();
            let dock = self.dock.clone();
            let started = tray::start(move |tag| {
                let Some(ui) = view.upgrade() else { return };
                match tag {
                    tray::OPEN_MAIN => ui.invoke_show_main(),
                    // A left click on the icon (or `--toggle-history`) opens and closes the history.
                    tray::TOGGLE_HISTORY => {
                        if dock.is_open() {
                            ui.invoke_history();
                        } else if !dock.open_or_just_closed() {
                            ui.invoke_show_history();
                        }
                    }
                    tray::HISTORY => ui.invoke_show_history(),
                    _ => {
                        tray::remove();
                        ui.invoke_quit();
                    }
                }
            });
            match started {
                Ok(shown) => {
                    self.tray_shown.set(shown);
                    true
                }
                Err(error) => {
                    crate::debug!("command window: {error}");
                    false
                }
            }
        }

        fn native_tray(&self) -> bool {
            self.tray_shown.get()
        }

        fn launch_at_login(&self) -> bool {
            login::enabled()
        }

        fn set_launch_at_login(&self, enabled: bool) -> history::Result<()> {
            login::set_enabled(enabled)
        }

        fn choose_path(folder: bool) -> history::Result<Vec<PathBuf>> {
            files::choose_path(folder)
        }

        fn open_path(path: &Path) -> history::Result<()> {
            files::open_path(path)
        }

        fn viewer_directory() -> Option<PathBuf> {
            std::env::var_os("LOCALAPPDATA")
                .map(PathBuf::from)
                .filter(|folder| folder.is_absolute())
                .map(|folder| folder.join(r"FeatherClip\Cache\open"))
        }

        fn play_sound(id: &str, preview: bool) {
            files::play_sound(id, preview);
        }

        fn ocr_available(language: &OcrLanguage) -> bool {
            ocr::available(language)
        }

        fn recognize_text(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
            ocr::recognize(png, languages)
        }

        fn symbol_font(glyph: &str) -> Option<String> {
            crate::fonts::symbol_font(glyph)
        }

        fn recognize_text_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
            ocr::recognize_thorough(png, languages)
        }

        fn download_ocr(language: &OcrLanguage) -> history::Result<()> {
            ocr::download(language)
        }
    }

    /// Liberation Sans, bundled so text has the same metrics as on Linux (`DESIGN.md` §4).
    fn register_fonts() {
        use slint::fontique_012::fontique;
        let mut collection = slint::fontique_012::shared_collection();
        for font in [
            &include_bytes!("../../desktop/fonts/LiberationSans-Regular.ttf")[..],
            &include_bytes!("../../desktop/fonts/LiberationSans-Bold.ttf")[..],
        ] {
            collection.register_fonts(fontique::Blob::new(std::sync::Arc::new(font)), None);
        }
    }

    /// With `FEATHERCLIP_DEBUG`, the messages go to the console FeatherClip was started from.
    fn attach_console() {
        if std::env::var_os("FEATHERCLIP_DEBUG").is_some() || std::env::var_os("FEATHERCLIP_SNAPSHOTS").is_some() {
            use windows::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole};
            let _ = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) };
        }
    }

    pub fn main() -> history::Result<()> {
        attach_console();
        let args: Vec<_> = std::env::args().skip(1).collect();
        // The uninstaller gives Win+V back to Windows' clipboard history.
        if args == ["--restore-win-v"] {
            win::set_explorer_win_v(false);
            return Ok(());
        }
        // The uninstaller removes the administrator task and copy (one approval).
        if args == ["--remove-admin"] {
            if admin::copy_exists() {
                admin::delete_task(true)?;
            }
            return Ok(());
        }
        if args == ["--quit"] {
            tray::send(tray::QUIT_COMMAND);
            return Ok(());
        }
        let mode = match args.as_slice() {
            [] => LaunchMode::Main,
            [option] if option == "--toggle-history" => LaunchMode::History,
            [option] if option == "--background" || option == admin::TASK_ARGUMENT => LaunchMode::Background,
            _ => return Err("Usage: FeatherClip [--background | --toggle-history]".into()),
        };
        if args.first().is_some_and(|option| option == admin::TASK_ARGUMENT) {
            // Started with admin rights: give the copy that started this a moment to quit.
            for _ in 0..20 {
                if !tray::send(tray::PING_COMMAND) {
                    break;
                }
                std::thread::sleep(Duration::from_millis(250));
            }
        }
        // Single instance: hand the request to a running FeatherClip.
        let command = match mode {
            LaunchMode::Main => tray::OPEN_MAIN_COMMAND,
            LaunchMode::History => tray::TOGGLE_HISTORY_COMMAND,
            LaunchMode::Background => tray::PING_COMMAND,
        };
        if tray::send(command) {
            return Ok(());
        }
        let storage_error = storage::apply_pending_directory().err().map(|error| error.to_string());
        let store = Store::open(&history::data_path()?)?;
        apply_defaults(&store);
        // "Work over administrator windows": start the copy with admin rights instead.
        if store.preference(ADMIN_PREFERENCE, false)
            && !admin::elevated()
            && admin::copy_is_current()
            && admin::run_task()
        {
            return Ok(());
        }
        let dock = dock::HistoryDock::new()?;
        register_fonts();
        let result =
            featherclip_desktop::run(store, mode, storage_error, |events, store| Windows::start(dock, events, store));
        tray::remove();
        result
    }
}
