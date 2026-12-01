//! Development aid: `FEATHERCLIP_SNAPSHOTS=<folder>` renders the main window screens and the
//! history window, in light and dark, to PNG files at the sizes of `docs/design/screens`, then
//! quits. Slint draws the windows itself, so no screen capture permission is needed; the
//! window frame the operating system draws is not in the images.
use crate::{FeatherClip, HistoryWindow, Screen};
use slint::{ComponentHandle, LogicalSize, Timer, TimerMode, Weak};
use std::{cell::RefCell, path::PathBuf, rc::Rc, time::Duration};

const SCREENS: [(Screen, &str); 10] = [
    (Screen::Devices, "devices"),
    (Screen::AddDevice, "join"),
    (Screen::Settings, "settings"),
    (Screen::Appearance, "appearance"),
    (Screen::Sounds, "sounds"),
    (Screen::Storage, "storage"),
    (Screen::Ocr, "ocr"),
    (Screen::About, "about"),
    (Screen::Security, "security"),
    (Screen::Libraries, "libraries"),
];

enum Step {
    Theme(bool),
    Go(Screen),
    Main(String),
    /// The main window at another size (long texts wrap differently).
    Size(f32, f32),
    History,
    Dock(String),
    Panel(i32),
    /// The history window at a regular screen width.
    DockWidth(f32),
    Quit,
}

pub fn folder() -> Option<PathBuf> {
    std::env::var_os("FEATHERCLIP_SNAPSHOTS").map(PathBuf::from)
}

thread_local! {
    static HISTORY: RefCell<Option<Weak<HistoryWindow>>> = const { RefCell::new(None) };
}

/// Remembers the history window for the `Dock` steps.
pub fn history_created(ui: &HistoryWindow) {
    HISTORY.with(|history| *history.borrow_mut() = Some(ui.as_weak()));
}

pub fn start(folder: PathBuf, main: Weak<FeatherClip>) {
    let _ = std::fs::create_dir_all(&folder);
    let mut steps = Vec::new();
    for dark in [false, true] {
        let tag = if dark { "dark" } else { "light" };
        steps.push(Step::Theme(dark));
        for (screen, name) in SCREENS {
            steps.push(Step::Go(screen));
            steps.push(Step::Main(format!("{name}-{tag}")));
        }
        // Long descriptions, whole pages at a narrow, a wider and a wide window, and back.
        for (screen, name) in [(Screen::Security, "security"), (Screen::Libraries, "libraries")] {
            steps.push(Step::Go(screen));
            for (width, height) in [(680., 2200.), (980., 1600.), (1400., 1200.)] {
                steps.push(Step::Size(width, height));
                steps.push(Step::Main(format!("{name}-{}-{tag}", width as i32)));
            }
            steps.push(Step::Size(660., 700.));
        }
        steps.push(Step::History);
        steps.push(Step::Dock(format!("history-{tag}")));
        for (panel, name) in [(1, "emoji"), (2, "symbols")] {
            steps.push(Step::Panel(panel));
            steps.push(Step::Dock(format!("history-{name}-{tag}")));
        }
        steps.push(Step::DockWidth(1920.));
        steps.push(Step::Dock(format!("history-symbols-1920-{tag}")));
        steps.push(Step::History);
    }
    steps.push(Step::Quit);
    steps.reverse();
    let steps = RefCell::new(steps);
    let timer = Rc::new(Timer::default());
    let keep = timer.clone();
    timer.start(TimerMode::Repeated, Duration::from_millis(600), move || {
        let Some(ui) = main.upgrade() else { return };
        let Some(step) = steps.borrow_mut().pop() else { return };
        match step {
            Step::Theme(dark) => {
                ui.window().set_size(LogicalSize::new(660., 700.));
                ui.invoke_system_theme_changed(dark);
            }
            Step::Go(screen) => ui.invoke_go(screen),
            Step::Main(name) => save(ui.window(), &folder, &name),
            Step::Size(width, height) => ui.window().set_size(LogicalSize::new(width, height)),
            Step::History => ui.invoke_history(),
            Step::DockWidth(width) => {
                if let Some(dock) = HISTORY.with(|history| history.borrow().as_ref().and_then(Weak::upgrade)) {
                    dock.window().set_size(LogicalSize::new(width, 354.));
                }
            }
            Step::Panel(panel) => {
                if let Some(dock) = HISTORY.with(|history| history.borrow().as_ref().and_then(Weak::upgrade)) {
                    dock.invoke_show_panel(panel);
                }
            }
            Step::Dock(name) => {
                if let Some(dock) = HISTORY.with(|history| history.borrow().as_ref().and_then(Weak::upgrade)) {
                    save(dock.window(), &folder, &name);
                }
            }
            Step::Quit => {
                keep.stop();
                let _ = slint::quit_event_loop();
                std::process::exit(0);
            }
        }
    });
}

fn save(window: &slint::Window, folder: &std::path::Path, name: &str) {
    match window.take_snapshot() {
        Ok(buffer) => {
            let path = folder.join(format!("{name}.png"));
            let result = image::save_buffer(
                &path,
                buffer.as_bytes(),
                buffer.width(),
                buffer.height(),
                image::ColorType::Rgba8,
            );
            eprintln!("snapshot {name}: {}x{} {result:?}", buffer.width(), buffer.height());
        }
        Err(error) => eprintln!("snapshot {name}: {error}"),
    }
}
