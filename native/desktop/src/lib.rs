//! The FeatherClip desktop app shared by every desktop platform: the Slint interface
//! (`ui/featherclip.slint`) and the `App` that drives it (history, search, settings, devices,
//! pairing, OCR screen). Each operating system crate implements [`Platform`] for what only it
//! can do (clipboard, paste, shortcut, history window, tray, single instance, ...) and calls
//! [`run`].

// History, sync, pairing and storage live in the shared core.
use featherclip_core::{devices, files, history, link_preview, preferences, storage};
use history::{Clip, Kind};
use std::path::{Path, PathBuf};

mod app;
mod characters;
pub mod dock;
pub mod images;
pub mod paste_wait;
mod previews;
#[cfg(test)]
mod keyboard_tests;
pub mod screens;
pub mod snapshot;

pub use app::{App, run};
pub use featherclip_core::ocr_languages::Language as OcrLanguage;

slint::include_modules!();

/// Settings › Appearance › scroll speed of the history window (percent).
pub const SCROLL_SENSITIVITY_DEFAULT: i32 = 115;
pub const SCROLL_SENSITIVITY_MIN: i32 = 60;
pub const SCROLL_SENSITIVITY_MAX: i32 = 180;
/// Stored accelerator of the history shortcut ("" when the user removed it).
pub const SHORTCUT_PREFERENCE: &str = "history-shortcut";

/// How the app was started.
#[derive(Clone, Copy)]
pub enum LaunchMode {
    Main,
    History,
    Background,
}

/// Messages from the platform's worker threads to the app (clipboard, file chooser, shortcut).
pub enum EventMessage<S> {
    Captured(Clip),
    PathChosen { folder: bool, result: Result<Vec<PathBuf>, String> },
    Cut(i32, [u8; 32]),
    Status(String),
    /// Automatic paste permission changed (Linux: the Wayland remote-desktop portal).
    PasteAccess { enabled: bool, message: String },
    History,
    ShortcutReady(S),
    ShortcutChanged(Result<(Option<S>, bool), String>),
}

/// A history shortcut as the platform stores, shows and registers it.
pub trait Shortcut: Clone + Send + 'static {
    /// The stored accelerator (`SHORTCUT_PREFERENCE`); `None` falls back to the default.
    fn saved(value: Option<&str>) -> Option<Self>;
    /// A key pressed in the shortcut dialog, with [meta, control, alt, shift].
    fn capture(text: &str, modifiers: [bool; 4]) -> Option<Self>;
    /// Shown in Settings and in the dialog.
    fn label(&self) -> String;
    /// Stored under `SHORTCUT_PREFERENCE`.
    fn accelerator(&self) -> String;
}

/// Hands platform events to the app from any thread.
pub struct Events<S> {
    clipboard: std::sync::mpsc::SyncSender<EventMessage<S>>,
    messages: std::sync::mpsc::Sender<EventMessage<S>>,
    view: slint::Weak<FeatherClip>,
}

impl<S: Send + 'static> Events<S> {
    /// For the clipboard watcher: a bounded queue, so a burst of copies cannot pile up.
    pub fn clipboard(&self) -> impl Fn(EventMessage<S>) + Send + Sync + 'static {
        let sender = self.clipboard.clone();
        let view = self.view.clone();
        move |event| {
            if sender.try_send(event).is_ok() {
                let _ = view.upgrade_in_event_loop(|ui| ui.invoke_drain_clipboard());
            }
        }
    }

    /// For everything else (shortcut service): never dropped.
    pub fn messages(&self) -> impl Fn(EventMessage<S>) + Send + Sync + 'static {
        let sender = self.messages.clone();
        let view = self.view.clone();
        move |event| {
            if sender.send(event).is_ok() {
                let _ = view.upgrade_in_event_loop(|ui| ui.invoke_drain_clipboard());
            }
        }
    }
}

/// What a desktop operating system provides. Linux: X11/Wayland, portals, D-Bus and GNOME.
pub trait Platform: Sized + 'static {
    type Shortcut: Shortcut;

    /// Used when the device has no saved name and `device_name()` finds none.
    const DEVICE_FALLBACK: &'static str;
    /// This app's group in `libraries.json` (About › Libraries).
    const LIBRARY_GROUP: &'static str;
    /// Label and description of the Settings › Automatic paste switch (when `paste_access`
    /// is not `None`).
    const PASTE_ACCESS_LABEL: (&'static str, &'static str);

    /// The computer's own name (host name), offered as the device name.
    fn device_name() -> Option<String>;
    /// Settings › About › Platform, for example "Ubuntu 26.04".
    fn system_name(&self) -> String;
    /// Under the device name on the Devices page, for example "Linux · Ubuntu 26.04".
    fn platform_label(&self) -> String;

    /// Whether the desktop is in dark mode at start-up.
    fn system_dark(&self) -> bool;
    /// Keeps `FeatherClip::invoke_system_theme_changed` informed of desktop theme changes.
    fn watch_theme(&self, main: &FeatherClip);
    /// Brings a FeatherClip window to the front.
    fn focus_window(&self, window: &slint::Window);

    /// Copies a clip to the clipboard (recorded in the history like any copy).
    fn copy(&self, clip: Clip) -> Result<(), &'static str>;
    /// Copies a clip without recording it again (received from another device, OCR text).
    fn copy_quietly(&self, clip: Clip) -> Result<(), &'static str>;
    /// Clears the clipboard if it still holds one of these texts (private text whose time
    /// is up).
    fn clear_private_text(&self, _texts: &[String]) {}
    /// Copies a clip and removes it from the history once something pastes it.
    fn cut(&self, id: i32, clip: Clip) -> Result<(), &'static str>;
    /// Closes the history window, then pastes `clip` once into the app that had focus.
    fn paste(&self, ui: &HistoryWindow, clip: Clip, record: bool);
    /// `None` when automatic paste needs no permission here; otherwise whether it has it.
    fn paste_access(&self) -> Option<bool>;
    /// Settings › Automatic paste switch.
    fn set_paste_access(&self, enabled: bool) -> Result<(), &'static str>;

    /// Creates the history window (the dock).
    fn create_history_window(&self) -> Result<HistoryWindow, slint::PlatformError>;
    /// Placement, dismissal and drag callbacks of a new history window.
    fn connect_history_window(&self, ui: &HistoryWindow);
    /// Slides the history window in or out; `height` is Settings › Appearance › height.
    fn toggle_history_window(&self, ui: &HistoryWindow, height: f32) -> Result<(), slint::PlatformError>;
    fn history_window_open(&self) -> bool;
    /// Closes the history window and runs `action` once it is gone.
    fn close_history_window_then(&self, ui: &HistoryWindow, action: Box<dyn FnOnce()>);
    /// Whether a clip can be dragged out of the history window now.
    fn can_drag(&self) -> bool;
    /// Drags `clip` out of the history window into another app.
    fn drag(&self, ui: &HistoryWindow, clip: Clip, geometry: DragGeometry) -> history::Result<()>;

    /// Registers the history shortcut (`None` removes it). The result arrives as
    /// `EventMessage::ShortcutChanged`.
    fn set_shortcut(&self, binding: Option<Self::Shortcut>) -> Result<(), &'static str>;
    /// Extra rows on Settings › Shortcuts (macOS: hold ⌘V and its hold time). Toggles and
    /// sliders are stored as preferences under their `key`; `preference_changed` follows.
    fn shortcut_rows(&self, _store: &history::Store) -> Vec<SettingRow> {
        Vec::new()
    }
    /// Shown next to Settings › Shortcuts when no key shortcut is set.
    fn shortcut_summary(&self, _store: &history::Store) -> Option<String> {
        None
    }
    /// A switch or slider of the settings pages changed its stored value.
    fn preference_changed(&self, _key: &str, _store: &history::Store) {}

    /// Serves "toggle history", "open main window" and "show history" to later launches
    /// (single instance). `tray_changed` is called when the desktop's own tray comes or goes.
    /// Returns whether a later launch can reach this one (closing the main window then only
    /// hides it).
    fn serve_commands(&self, main: &FeatherClip, tray_changed: Box<dyn Fn()>) -> bool;
    /// Whether the desktop shows FeatherClip's tray itself (then the Slint tray is hidden).
    fn native_tray(&self) -> bool;
    /// Launch at login.
    fn launch_at_login(&self) -> bool;
    fn set_launch_at_login(&self, enabled: bool) -> history::Result<()>;
    /// Platform work that needs the running app (Linux: the pointer-size watcher).
    fn started(_app: &std::rc::Rc<App<Self>>) {}

    /// Add file (several files allowed), or the synced-files folder in Settings when
    /// `folder` is set (one). Empty when cancelled. Runs on a worker thread.
    fn choose_path(folder: bool) -> history::Result<Vec<PathBuf>>;
    /// Opens a file in its default app.
    fn open_path(path: &Path) -> history::Result<()>;
    /// Private folder for the copies "Open image" hands to the image viewer.
    fn viewer_directory() -> Option<PathBuf>;
    /// Plays a sync sound (`featherclip_core::sound` id) on a thread of its own. Unless
    /// `preview` (picked in Settings), not while the desktop is in Do Not Disturb.
    fn play_sound(id: &str, preview: bool);

    /// OCR: whether a language can be used now (Linux: its Tesseract pack is installed).
    fn ocr_available(language: &OcrLanguage) -> bool;
    /// OCR: recognized text of a PNG, in the user's language order. Runs on a worker thread.
    fn recognize_text(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String>;
    /// The font family that draws a symbol of the symbol picker: "" for the default font
    /// (Linux: fontconfig falls back per character), `None` to leave the symbol out.
    fn symbol_font(_glyph: &str) -> Option<String> {
        Some(String::new())
    }
    /// OCR again, more thoroughly (smaller text, enlarged image), for "Copy text" on an
    /// image where the automatic pass found nothing. Runs on a worker thread.
    fn recognize_text_thorough(png: &[u8], languages: &[&OcrLanguage]) -> history::Result<String> {
        Self::recognize_text(png, languages)
    }
    /// OCR: downloads a language. Runs on a worker thread.
    fn download_ocr(language: &OcrLanguage) -> history::Result<()>;
}
