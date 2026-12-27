// The macOS app (Apple silicon, macOS 14+): the shared desktop app (`featherclip-desktop`:
// interface, history, settings, devices, pairing, OCR screen) on top of AppKit.
//
// Step 3 of MACOS.md: clipboard history, copy/cut/paste, the hold-⌘V and key shortcuts,
// single instance and launch at login. OCR, file chooser and sound follow in step 5; until
// then those `Platform` methods report that they are not available yet.
use featherclip_core::{history, storage};
use featherclip_desktop::{
    DragGeometry, Events, FeatherClip, HistoryWindow, LaunchMode, OcrLanguage, Platform, RowAction,
    SHORTCUT_PREFERENCE, SettingRow, Shortcut as _, paste_wait, screens, snapshot,
};
use history::{Clip, Store};
use objc2_app_kit::{NSApplicationActivationOptions, NSWorkspace};
use objc2_foundation::{NSString, NSURL};
use slint::{ComponentHandle, winit_030::WinitWindowAccessor};
use std::{
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::Duration,
};

#[global_allocator]
static ALLOCATOR: memory::Allocator = memory::Allocator;

/// `FEATHERCLIP_DEBUG=1`: key, shortcut and window events on stderr (development aid).
macro_rules! debug {
    ($($arg:tt)*) => {
        if std::env::var_os("FEATHERCLIP_DEBUG").is_some() {
            eprintln!("{:?} {}", std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_millis() % 100_000, format!($($arg)*));
        }
    };
}
pub(crate) use debug;

mod appkit;
mod commands;
mod dock;
mod drag;
mod files;
mod fonts;
mod keyboard;
mod login;
mod memory;
mod ocr;
mod pasteboard;
mod shortcut;
mod status;

pub type EventMessage = featherclip_desktop::EventMessage<shortcut::Shortcut>;

const HOLD_PREFERENCE: &str = "hold-command-v";
const HOLD_TIME_PREFERENCE: &str = "hold-command-v-ms";
const HOLD_TIME_DEFAULT: i32 = 500;
const COPIED: &str = "Copied to clipboard. Press ⌘V to paste.";
const ACCESSIBILITY_SETTINGS: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility";

/// The clip is on the clipboard, but FeatherClip can't press ⌘V. Both its windows are closed
/// or behind, so the menu bar says it too.
fn tell_to_paste(messages: &Arc<dyn Fn(EventMessage) + Send + Sync>) {
    status::notify("Press ⌘V to paste");
    messages(EventMessage::Status(COPIED.into()));
}

struct MacOs {
    dock: Rc<dock::HistoryDock>,
    pasteboard: pasteboard::Pasteboard,
    keyboard: keyboard::Keyboard,
    messages: Arc<dyn Fn(EventMessage) + Send + Sync>,
    status_item: std::cell::RefCell<Option<status::StatusItem>>,
}

impl MacOs {
    fn start(dock: Rc<dock::HistoryDock>, events: Events<shortcut::Shortcut>, store: &Store) -> Self {
        let messages: Arc<dyn Fn(EventMessage) + Send + Sync> = Arc::new(events.messages());
        let pasteboard = pasteboard::Pasteboard::start(events.clipboard());
        let (enabled, milliseconds) = hold_settings(store);
        let open = messages.clone();
        let keyboard = keyboard::Keyboard::start(enabled, milliseconds, move || open(EventMessage::History));
        let saved = shortcut::Shortcut::saved(store.value(SHORTCUT_PREFERENCE).as_deref());
        keyboard.set_combo(saved.and_then(|binding| binding.combo()));
        watch_accessibility(messages.clone());
        if hold_settings(store).0 && !keyboard::trusted() {
            // The default shortcut needs Accessibility: macOS shows its prompt once.
            keyboard::request_trust();
        }
        Self { dock, pasteboard, keyboard, messages, status_item: Default::default() }
    }

    fn status(&self, message: impl Into<String>) {
        (self.messages)(EventMessage::Status(message.into()));
    }
}

fn hold_settings(store: &Store) -> (bool, u64) {
    let milliseconds = store.number(HOLD_TIME_PREFERENCE, HOLD_TIME_DEFAULT.into(), 300, 1000);
    (store.preference(HOLD_PREFERENCE, true), milliseconds as u64)
}

/// Settings follow Privacy & Security › Accessibility as the user changes it there.
fn watch_accessibility(messages: Arc<dyn Fn(EventMessage) + Send + Sync>) {
    std::thread::spawn(move || {
        let mut trusted = keyboard::trusted();
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let now = keyboard::trusted();
            if now != trusted {
                trusted = now;
                let message = if now { "Automatic paste and the ⌘V shortcut are on" } else { "" };
                messages(EventMessage::PasteAccess { enabled: now, message: message.into() });
            }
        }
    });
}

fn open_url(url: &str) {
    if let Some(url) = NSURL::URLWithString(&NSString::from_str(url)) {
        objc2_app_kit::NSWorkspace::sharedWorkspace().openURL(&url);
    }
}

impl Platform for MacOs {
    type Shortcut = shortcut::Shortcut;
    const DEVICE_FALLBACK: &'static str = "Mac";
    const LIBRARY_GROUP: &'static str = "macos";
    const PASTE_ACCESS_LABEL: (&'static str, &'static str) =
        ("Automatic paste", "Paste and the ⌘V shortcut need Accessibility permission");

    fn device_name() -> Option<String> {
        let output = std::process::Command::new("scutil").args(["--get", "ComputerName"]).output().ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().chars().take(32).collect())
    }

    fn system_name(&self) -> String {
        let version = std::process::Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()
            .filter(|output| output.status.success())
            .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned());
        match version {
            Some(version) => format!("macOS {version}"),
            None => "macOS".into(),
        }
    }

    fn platform_label(&self) -> String {
        "macOS · Apple silicon".into()
    }

    fn system_dark(&self) -> bool {
        appkit::system_dark()
    }

    fn watch_theme(&self, main: &FeatherClip) {
        if let Some(folder) = snapshot::folder() {
            snapshot::start(folder, main.as_weak());
        }
        let follow = appkit::follow_main_window(main.as_weak());
        let view = main.as_weak();
        main.window().on_winit_window_event(move |window, event| {
            use slint::winit_030::winit::event::WindowEvent;
            // Showing the main window focuses it, and hiding it takes the focus away.
            if matches!(event, WindowEvent::Focused(_) | WindowEvent::Occluded(_) | WindowEvent::CloseRequested) {
                follow();
            }
            if let slint::winit_030::winit::event::WindowEvent::ThemeChanged(theme) = event {
                let dark = *theme == slint::winit_030::winit::window::Theme::Dark;
                if let Some(ui) = view.upgrade() {
                    ui.invoke_system_theme_changed(dark);
                }
            }
            let _ = window;
            slint::winit_030::EventResult::Propagate
        });
        let view = main.as_weak();
        // The window's theme is known once winit has created it.
        slint::Timer::single_shot(std::time::Duration::ZERO, move || {
            if let Some(ui) = view.upgrade() {
                let dark = ui
                    .window()
                    .with_winit_window(|native| native.theme())
                    .flatten()
                    .is_some_and(|theme| theme == slint::winit_030::winit::window::Theme::Dark);
                ui.invoke_system_theme_changed(dark);
            }
        });
    }

    fn focus_window(&self, window: &slint::Window) {
        window.with_winit_window(|native| native.focus_window());
    }

    fn copy(&self, clip: Clip) -> Result<(), &'static str> {
        match self.pasteboard.write(&clip, false) {
            Ok(()) => self.status("Copied to clipboard"),
            Err(error) => self.status(error.to_string()),
        }
        Ok(())
    }

    fn clear_private_text(&self, texts: &[String]) {
        self.pasteboard.clear_if_holding(texts);
    }

    fn copy_quietly(&self, clip: Clip) -> Result<(), &'static str> {
        if let Err(error) = self.pasteboard.write(&clip, true) {
            self.status(error.to_string());
        }
        Ok(())
    }

    fn cut(&self, id: i32, clip: Clip) -> Result<(), &'static str> {
        let fingerprint = *clip.fingerprint().as_bytes();
        match self.pasteboard.write(&clip, true) {
            Ok(()) => (self.messages)(EventMessage::Cut(id, fingerprint)),
            Err(error) => self.status(error.to_string()),
        }
        Ok(())
    }

    fn paste(&self, ui: &HistoryWindow, clip: Clip, record: bool) {
        let pasteboard = self.pasteboard.clone();
        let messages = self.messages.clone();
        let dock = Rc::downgrade(&self.dock);
        self.dock.close_then(
            ui,
            Box::new(move || {
                if let Err(error) = pasteboard.write(&clip, !record) {
                    messages(EventMessage::Status(error.to_string()));
                    return;
                }
                if !keyboard::trusted() {
                    tell_to_paste(&messages);
                    return;
                }
                let target = dock.upgrade().and_then(|dock| dock.take_previous());
                let activated = target
                    .as_ref()
                    .is_some_and(|app| app.activateWithOptions(NSApplicationActivationOptions::empty()));
                if !activated && let Some(mtm) = objc2::MainThreadMarker::new() {
                    objc2_app_kit::NSApplication::sharedApplication(mtm).hide(None);
                }
                let Some(target) = target else {
                    // No app to look for: give whichever is next a moment to come to the front.
                    slint::Timer::single_shot(Duration::from_millis(120), keyboard::post_command_v);
                    return;
                };
                let process = target.processIdentifier();
                paste_wait::when_in_front(
                    move || {
                        NSWorkspace::sharedWorkspace()
                            .frontmostApplication()
                            .is_some_and(|front| front.processIdentifier() == process)
                    },
                    keyboard::other_modifier_held,
                    keyboard::post_command_v,
                    move || tell_to_paste(&messages),
                );
            }),
        );
    }

    fn paste_access(&self) -> Option<bool> {
        Some(keyboard::trusted())
    }

    fn set_paste_access(&self, enabled: bool) -> Result<(), &'static str> {
        if enabled && keyboard::request_trust() {
            return Ok(());
        }
        open_url(ACCESSIBILITY_SETTINGS);
        self.status(if enabled {
            "Turn on FeatherClip in Accessibility"
        } else {
            "Turn off FeatherClip in Accessibility"
        });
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
        self.pasteboard.check_now();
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
            // AppKit kept the button release for itself: let the card know it was let go.
            let position = slint::LogicalPosition::new(grab.0, grab.1);
            ui.window().dispatch_event(slint::platform::WindowEvent::PointerReleased {
                position,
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
                return Err("⌘V pastes. Use \"Hold ⌘V to open\" above, or pick another shortcut");
            }
            Some(binding) => Some(binding.combo().ok_or("This key can't be used in a shortcut")?),
            None => None,
        };
        self.keyboard.set_combo(combo);
        (self.messages)(EventMessage::ShortcutChanged(Ok((binding, false))));
        Ok(())
    }

    fn shortcut_rows(&self, store: &Store) -> Vec<SettingRow> {
        let (enabled, _) = hold_settings(store);
        let mut rows = vec![SettingRow {
            description: "A quick ⌘V still pastes".into(),
            ..screens::toggle(store, "Hold ⌘V to open", HOLD_PREFERENCE, "keyboard", screens::BLUE, true)
        }];
        if enabled {
            rows.push(SettingRow {
                action: RowAction::Slider,
                ..screens::number(store, "Hold time", HOLD_TIME_PREFERENCE, "keyboard", screens::BLUE, HOLD_TIME_DEFAULT, 300, 1000, 50, " ms")
            });
        }
        rows
    }

    fn shortcut_summary(&self, store: &Store) -> Option<String> {
        hold_settings(store).0.then(|| "Hold ⌘V".into())
    }

    fn preference_changed(&self, key: &str, store: &Store) {
        if matches!(key, HOLD_PREFERENCE | HOLD_TIME_PREFERENCE) {
            let (enabled, milliseconds) = hold_settings(store);
            self.keyboard.set_hold(enabled, milliseconds);
        }
    }

    fn serve_commands(&self, main: &FeatherClip, _tray_changed: Box<dyn Fn()>) -> bool {
        let view = main.as_weak();
        let dock = self.dock.clone();
        *self.status_item.borrow_mut() = status::StatusItem::new(move |tag| {
            if let Some(ui) = view.upgrade() {
                match tag {
                    status::OPEN_MAIN => ui.invoke_show_main(),
                    // A left click on the icon opens and closes the history.
                    status::TOGGLE_HISTORY => {
                        if dock.is_open() {
                            ui.invoke_history();
                        } else if !dock.open_or_just_closed() {
                            ui.invoke_show_history();
                        }
                    }
                    status::HISTORY => ui.invoke_show_history(),
                    _ => ui.invoke_quit(),
                }
            }
        });
        let view = main.as_weak();
        commands::serve(move |command| {
            let toggle = command == commands::TOGGLE_HISTORY;
            let _ = view.upgrade_in_event_loop(move |ui| {
                if toggle { ui.invoke_history() } else { ui.invoke_show_main() }
            });
        })
        .is_ok()
    }

    fn native_tray(&self) -> bool {
        self.status_item.borrow().is_some()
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
        let mut child = std::process::Command::new("/usr/bin/open").arg("--").arg(path).spawn()?;
        std::thread::spawn(move || {
            let _ = child.wait();
        });
        Ok(())
    }

    fn viewer_directory() -> Option<PathBuf> {
        std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|home| home.is_absolute())
            .map(|home| home.join("Library/Caches/FeatherClip/open"))
    }

    fn play_sound(id: &str, _preview: bool) {
        files::play_sound(id);
    }

    fn ocr_available(language: &OcrLanguage) -> bool {
        ocr::vision_language(language).is_some()
    }

    fn recognize_text(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
        ocr::recognize(png, languages)
    }

    fn symbol_font(glyph: &str) -> Option<String> {
        fonts::symbol_font(glyph)
    }

    fn recognize_text_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
        ocr::recognize_thorough(png, languages)
    }

    fn download_ocr(_language: &OcrLanguage) -> history::Result<()> {
        // Vision has every language built in.
        Ok(())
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

fn main() -> history::Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let mode = match args.as_slice() {
        [] => LaunchMode::Main,
        [option] if option == "--toggle-history" => LaunchMode::History,
        [option] if option == "--background" => LaunchMode::Background,
        _ => return Err("Usage: featherclip [--background | --toggle-history]".into()),
    };
    // Single instance: hand the request to a running FeatherClip.
    let command = match mode {
        LaunchMode::Main => commands::OPEN_MAIN,
        LaunchMode::History => commands::TOGGLE_HISTORY,
        LaunchMode::Background => commands::PING,
    };
    if commands::send(command) {
        return Ok(());
    }
    let storage_error = storage::apply_pending_directory().err().map(|error| error.to_string());
    let store = Store::open(&history::data_path()?)?;
    // Chooses the Slint backend with the macOS window frames, so it comes before any window.
    let dock = dock::HistoryDock::new()?;
    register_fonts();
    featherclip_desktop::run(store, mode, storage_error, |events, store| MacOs::start(dock, events, store))
}
