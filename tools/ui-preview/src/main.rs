use slint::{
    ComponentHandle, Model, ModelRc, PhysicalSize, SharedString, VecModel,
    platform::{
        Platform, WindowAdapter,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    },
};
use std::{cell::RefCell, rc::Rc};

slint::include_modules!();

struct Headless;
impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        LAST.with(|last| *last.borrow_mut() = Some(window.clone()));
        Ok(window)
    }
}

thread_local! { static LAST: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) }; }

/// SCALE=2 renders at twice the pixel density (for the README).
fn scale() -> f32 {
    std::env::var("SCALE").ok().and_then(|scale| scale.parse().ok()).unwrap_or(1.0)
}

fn render(window: &slint::Window, name: &str, width: u32, height: u32) {
    let adapter = LAST.with(|last| last.borrow().clone()).expect("window adapter");
    let factor = scale();
    window.dispatch_event(slint::platform::WindowEvent::ScaleFactorChanged { scale_factor: factor });
    let (width, height) = ((width as f32 * factor) as u32, (height as f32 * factor) as u32);
    window.set_size(PhysicalSize::new(width, height));
    window.show().unwrap();
    slint::platform::update_timers_and_animations();
    let mut pixels = vec![slint::Rgb8Pixel::default(); (width * height) as usize];
    adapter.draw_if_needed(|renderer| {
        renderer.render(&mut pixels, width as usize);
    });
    let bytes: Vec<u8> = pixels.iter().flat_map(|p| [p.r, p.g, p.b]).collect();
    let out = std::env::var("OUT").unwrap_or_else(|_| "/out".into());
    image::save_buffer(format!("{out}/{name}.png"), &bytes, width, height, image::ColorType::Rgb8).unwrap();
    window.hide().unwrap();
}

fn gradient(width: u32, height: u32, a: [u8; 3], b: [u8; 3]) -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(width, height);
    for (i, pixel) in buffer.make_mut_slice().iter_mut().enumerate() {
        let t = (i as u32 % width) as f32 / width as f32;
        let mix = |x: u8, y: u8| (x as f32 * (1.0 - t) + y as f32 * t) as u8;
        *pixel = slint::Rgba8Pixel::new(mix(a[0], b[0]), mix(a[1], b[1]), mix(a[2], b[2]), 255);
    }
    slint::Image::from_rgba8(buffer)
}

fn qr_like() -> slint::Image {
    let mut buffer = slint::SharedPixelBuffer::<slint::Rgba8Pixel>::new(41, 41);
    let mut seed = 0x2545F491u32;
    for pixel in buffer.make_mut_slice() {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let dark = (seed >> 24) & 1 == 1;
        *pixel = if dark { slint::Rgba8Pixel::new(0, 0, 0, 255) } else { slint::Rgba8Pixel::new(255, 255, 255, 255) };
    }
    slint::Image::from_rgba8(buffer)
}

fn color(rgb: u32) -> slint::Color {
    slint::Color::from_rgb_u8((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

// Same accent colours as native/linux/src/screens.rs.
const BLUE: u32 = 0x1a73e8;
const PURPLE: u32 = 0x8430ce;
const GREEN: u32 = 0x1e8e3e;
const AMBER: u32 = 0xe37400;
const ROSE: u32 = 0xd93025;

fn row(label: &str, description: &str, icon: &str, tint: u32, action: RowAction) -> SettingRow {
    SettingRow {
        label: label.into(), description: description.into(), icon: icon.into(),
        tint: color(tint), action, target: Screen::Devices,
        key: "".into(), checked: false, trailing: "".into(), number: 0, minimum: 0, maximum: 100,
        step: 1, unit: "".into(), choices: ModelRc::default(),
    }
}

fn group(title: &str, rows: Vec<SettingRow>) -> SettingGroup {
    SettingGroup { title: title.into(), rows: ModelRc::new(VecModel::from(rows)) }
}

fn settings_groups() -> ModelRc<SettingGroup> {
    let mut startup = row("Launch at startup", "Start in the background at login", "rocket", ROSE, RowAction::Toggle);
    startup.checked = true;
    let mut sound = row("Sound when a clip arrives", "Not while Do Not Disturb is on", "notifications", GREEN, RowAction::Toggle);
    sound.checked = true;
    let mut internet = row("Sync over the internet", "Through public relays when devices are on different networks; clips stay end-to-end encrypted", "link", BLUE, RowAction::Toggle);
    internet.checked = true;
    let mut picker = row("Notification sound", "Pick a sound and hear it", "notifications", GREEN, RowAction::Open);
    picker.trailing = "Low duet".into();
    let mut port = row("Port", "Used for encrypted sync", "devices", PURPLE, RowAction::Open);
    port.trailing = "24940".into();
    ModelRc::new(VecModel::from(vec![
        group("General", vec![
            row("Appearance", "Theme and search window", "palette", PURPLE, RowAction::Open),
            {
                let mut shortcuts = row("Shortcuts", "Show or hide the search window", "keyboard", BLUE, RowAction::Open);
                shortcuts.trailing = "Super+V".into();
                shortcuts
            },
            startup,
        ]),
        group("Clipboard", vec![
            row("Storage", "Statistics, size limits, automatic cleanup", "storage", AMBER, RowAction::Open),
            row("Files", "Save folder, size limit, synced files", "folder", BLUE, RowAction::Open),
        ]),
        group("Passwords and other private text", vec![
            row("Sync private text", "Text that password managers and apps mark as private. Off: it stays on this device", "shield", GREEN, RowAction::Toggle),
            {
                let mut keep = row("Keep private text for", "Then it is removed from the history and the clipboard", "shield", PURPLE, RowAction::Choice);
                keep.choices = ModelRc::new(VecModel::from(["1 min", "5 min", "1 hour", "1 day", "Always"].map(SharedString::from).to_vec()));
                keep
            },
        ]),
        group("Sync", vec![sound, picker, internet, port]),
    ]))
}

fn appearance_groups() -> ModelRc<SettingGroup> {
    let mut theme = row("Theme", "", "palette", PURPLE, RowAction::Choice);
    theme.choices = ModelRc::new(VecModel::from(vec![SharedString::from("Light"), "System".into(), "Dark".into()]));
    theme.number = 1;
    let mut height = row("Window height", "", "search", BLUE, RowAction::Slider);
    height.number = 354; height.minimum = 290; height.maximum = 460; height.unit = " px".into();
    let mut scroll = row("Scroll sensitivity", "", "up", BLUE, RowAction::Slider);
    scroll.number = 115; scroll.minimum = 60; scroll.maximum = 180; scroll.step = 5; scroll.unit = "%".into();
    let mut recents = row("Show most recent emoji and symbols", "A row of the characters you picked last, first in Emoji and Symbols", "emoji", BLUE, RowAction::Toggle);
    recents.checked = true;
    ModelRc::new(VecModel::from(vec![group("", vec![theme]), group("Search window", vec![height, scroll, recents])]))
}

/// Settings › Notification sound (same rows as native/desktop/src/screens.rs, from core/src/sound.rs).
fn sounds_groups() -> ModelRc<SettingGroup> {
    let sounds = [
        ("Low duet", "Two low notes, rising"),
        ("Pop", "One low, round note"),
        ("Wood tap", "A short marimba-like knock"),
        ("Bubble", "A quick upward glide"),
        ("Felt bell", "One muted bell note"),
        ("Whisper tick", "A tiny soft click"),
        ("Classic chime", "The original two bright notes"),
    ];
    let rows = sounds.iter().enumerate().map(|(index, (name, description))| {
        let mut sound = row(name, description, "", BLUE, RowAction::Radio);
        sound.checked = index == 0;
        sound
    }).collect();
    ModelRc::new(VecModel::from(vec![group("Tap a sound to hear it", rows)]))
}

fn history_rows() -> ModelRc<HistoryRow> {
    let base = |id, kind: &str, detail: &str, metadata: &str, age: &str| HistoryRow {
        id, kind: kind.into(), title: detail.into(), detail: detail.into(), pinned: false,
        age: age.into(), dimensions: "".into(), metadata: metadata.into(),
        preview: slint::Image::default(), fingerprint: "".into(),
        link_title: "".into(), link_description: "".into(),
    };
    let mut pinned = base(5, "text", "Studio wifi for guests: Feather-Guest\nPassphrase is on the fridge.", "56 characters", "3 days ago");
    pinned.pinned = true;
    let mut image = base(2, "image", "", "1.2 MB", "4 minutes ago");
    image.preview = gradient(320, 200, [0x4f, 0x6d, 0xf5], [0xf0, 0x8a, 0x5d]);
    image.dimensions = "2560 × 1440".into();
    let mut link = base(3, "link", "https://m3.material.io/blog/building-with-m3-expressive", "", "Just now");
    link.preview = gradient(320, 200, [0x1f, 0x2a, 0x44], [0x7b, 0xc8, 0xa4]);
    link.link_title = "Material 3 Expressive".into();
    link.link_description = "m3.material.io".into();
    let file = base(8, "file", "Fold7-review-notes.pdf", "PDF · 4.2 MB", "8 minutes ago");
    ModelRc::new(VecModel::from(vec![
        pinned,
        link,
        file,
        image,
        base(4, "html", "<section>\n  <h1>Hello</h1>\n  <p>Quiet by default.</p>\n</section>", "94 characters", "1 hour ago"),
        base(1, "text", "cargo build --release --locked && cargo test --release --locked", "63 characters", "2 hours ago"),
    ]))
}

fn peer(id: &str, name: &str, status: &str, icon: &str, online: bool) -> PeerRow {
    PeerRow { id: id.into(), name: name.into(), endpoint: "".into(), online, status: status.into(), icon: icon.into() }
}

fn main_window(dark: bool, screen: Screen, name: &str, heading: &str) {
    let ui = FeatherClip::new().unwrap();
    ui.global::<Palette>().set_dark(dark);
    ui.set_font_family(FONT.into());
    ui.set_screen(screen);
    ui.set_heading(heading.into());
    ui.set_device_name("Mac Studio".into());
    ui.set_platform_name("macOS · Apple silicon".into());
    ui.set_paired_devices(ModelRc::new(VecModel::from(vec![
        peer("a", "Book4 Edge", "Linux · online", "laptop", true),
        peer("b", "Fold 7", "Android · online", "phone", true),
        peer("c", "Surface Laptop", "Windows · offline", "windows", false),
    ])));
    ui.set_devices_available(true);
    ui.set_devices_open(matches!(screen, Screen::Devices | Screen::Device | Screen::AddDevice | Screen::Pairing));
    ui.set_settings_open(matches!(screen, Screen::Settings | Screen::Appearance | Screen::Storage | Screen::Sounds));
    ui.set_can_go_back(matches!(screen, Screen::Appearance | Screen::Storage | Screen::Sounds));
    ui.set_pairing_qr(qr_like());
    ui.set_shown_code(ModelRc::new(VecModel::from("7KQ2M9XD".chars().map(|c| SharedString::from(c.to_string())).collect::<Vec<_>>())));
    ui.set_code_seconds(24);
    match screen {
        Screen::Settings => ui.set_groups(settings_groups()),
        Screen::Appearance => ui.set_groups(appearance_groups()),
        Screen::Sounds => ui.set_groups(sounds_groups()),
        _ => {}
    }
    ui.set_storage_stats(ModelRc::new(VecModel::from(vec![
        StatsRow { label: "All".into(), icon: "storage".into(), tint: color(BLUE), count: "1,204".into(), size: "212.4 MiB".into() },
        StatsRow { label: "Text".into(), icon: "text".into(), tint: color(BLUE), count: "1,011".into(), size: "3.1 MiB".into() },
        StatsRow { label: "Image".into(), icon: "image".into(), tint: color(ROSE), count: "42".into(), size: "208.9 MiB".into() },
    ])));
    let lang = |code: &str, name: &str, available: bool| OcrLanguageRow { code: code.into(), name: name.into(), available };
    ui.set_ocr_languages(ModelRc::new(VecModel::from(vec![lang("por", "Portuguese", true), lang("spa", "Spanish", false)])));
    ui.set_active_ocr_languages(ModelRc::new(VecModel::from(vec![lang("eng", "English", true)])));
    ui.set_releases(ModelRc::new(VecModel::from(vec![ChangelogRelease {
        version: "0.9.2".into(),
        changes: ModelRc::new(VecModel::from(vec![SharedString::from("Notification sound picker with seven sounds."), "Smoother slide on Linux.".into()])),
    }])));
    // SIZE=WIDTHxHEIGHT renders at another window size (for example the minimum one).
    let (width, height) = std::env::var("SIZE").ok()
        .and_then(|size| { let (w, h) = size.split_once('x')?; Some((w.parse().ok()?, h.parse().ok()?)) })
        .unwrap_or((720, 720));
    render(ui.window(), name, width, height);
}

fn dock(dark: bool, name: &str, menu: bool) {
    let ui = HistoryWindow::new().unwrap();
    ui.global::<Palette>().set_dark(dark);
    ui.set_font_family(FONT.into());
    ui.set_items(history_rows());
    ui.set_pinned_count(1);
    if menu { ui.set_menu_open(true); }
    render(ui.window(), name, 1400, 354);
    let _ = ui.get_items().row_count();
}

/// The desktop UI font (native/linux/src/screens.rs FONT_FAMILY).
const FONT: &str = "Liberation Sans";

/// Liberation Sans, as the desktop app bundles it, so the renders match on any host.
fn register_fonts() {
    use slint::fontique_012::fontique;
    let mut collection = slint::fontique_012::shared_collection();
    for font in [
        &include_bytes!("../../../native/desktop/fonts/LiberationSans-Regular.ttf")[..],
        &include_bytes!("../../../native/desktop/fonts/LiberationSans-Bold.ttf")[..],
    ] {
        collection.register_fonts(fontique::Blob::new(std::sync::Arc::new(font)), None);
    }
}

fn main() {
    slint::platform::set_platform(Box::new(Headless)).unwrap();
    register_fonts();
    for dark in [false, true] {
        let tag = if dark { "dark" } else { "light" };
        main_window(dark, Screen::Devices, &format!("devices-{tag}"), "Devices");
        main_window(dark, Screen::Pairing, &format!("pairing-{tag}"), "Pairing");
        main_window(dark, Screen::AddDevice, &format!("join-{tag}"), "Devices");
        main_window(dark, Screen::Settings, &format!("settings-{tag}"), "Settings");
        main_window(dark, Screen::Appearance, &format!("appearance-{tag}"), "Appearance");
        main_window(dark, Screen::Sounds, &format!("sounds-{tag}"), "Notification sound");
        main_window(dark, Screen::Storage, &format!("storage-{tag}"), "Storage");
        main_window(dark, Screen::Ocr, &format!("ocr-{tag}"), "OCR");
        main_window(dark, Screen::About, &format!("about-{tag}"), "About");
        main_window(dark, Screen::Changelog, &format!("changelog-{tag}"), "Change log");
        dock(dark, &format!("history-{tag}"), false);
    }
    dock(false, "history-add-menu-light", true);
}
