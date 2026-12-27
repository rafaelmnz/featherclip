//! Keyboard zones of the history window, driven headless through the real Slint UI:
//! typing and Up/Shift+Tab work on the search text, Down/Tab and Left/Right on the clips.

use crate::{HistoryRow, HistoryWindow};
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};
use slint::platform::{Key, Platform, WindowAdapter, WindowEvent};
use slint::{ComponentHandle, Model, ModelRc, SharedString, VecModel};
use std::cell::RefCell;
use std::rc::Rc;

struct Headless;

thread_local! { static RENDER: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) }; }

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        RENDER.with(|last| *last.borrow_mut() = Some(window.clone()));
        Ok(window)
    }
}

fn row(id: i32, text: &str) -> HistoryRow {
    HistoryRow {
        id,
        kind: "text".into(),
        title: text.into(),
        detail: text.into(),
        pinned: false,
        age: "".into(),
        dimensions: "".into(),
        metadata: "".into(),
        preview: slint::Image::default(),
        fingerprint: "".into(),
        link_title: "".into(),
        link_description: "".into(),
    }
}

fn press(ui: &HistoryWindow, text: SharedString) {
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
}

fn key(ui: &HistoryWindow, key: Key) {
    press(ui, key.into());
}

#[test]
fn search_and_clips_have_their_own_keys() {
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    ui.set_items(ModelRc::new(VecModel::from((1..=6).map(|id| row(id, "clip")).collect::<Vec<_>>())));
    let searched = Rc::new(RefCell::new(String::new()));
    let pasted = Rc::new(RefCell::new(Vec::new()));
    let (s, p) = (searched.clone(), pasted.clone());
    ui.on_search(move |text| *s.borrow_mut() = text.to_string());
    ui.on_paste(move |id| p.borrow_mut().push(id));
    ui.show().unwrap();
    ui.invoke_focus_search();

    // Clips first: Right and Left move between cards, Home and End jump.
    key(&ui, Key::RightArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 2);
    key(&ui, Key::LeftArrow);
    assert_eq!(ui.get_selected_index(), 1);
    key(&ui, Key::End);
    assert_eq!(ui.get_selected_index(), 5);
    key(&ui, Key::Home);
    assert_eq!(ui.get_selected_index(), 0);

    // Typing goes to the search; Left/Right then edit the text instead of moving cards,
    // however long the pause.
    for letter in ["a", "c"] {
        press(&ui, letter.into());
    }
    key(&ui, Key::LeftArrow);
    press(&ui, "b".into());
    assert_eq!(*searched.borrow(), "abc");
    assert_eq!(ui.get_selected_index(), 0);
    key(&ui, Key::Home);
    press(&ui, "x".into());
    assert_eq!(*searched.borrow(), "xabc");

    // Down (or Tab) moves to the clips, Up (or Shift+Tab) back into the search, caret at the end.
    key(&ui, Key::DownArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 1);
    key(&ui, Key::UpArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 1);
    // A new search starts again from the first clip.
    press(&ui, "d".into());
    assert_eq!(*searched.borrow(), "xabcd");
    assert_eq!(ui.get_selected_index(), 0);
    key(&ui, Key::Tab);
    key(&ui, Key::RightArrow);
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 2);
    key(&ui, Key::Backtab);
    key(&ui, Key::LeftArrow);
    assert_eq!(ui.get_selected_index(), 2);

    // Return pastes the selected clip once, from either zone.
    key(&ui, Key::Return);
    assert_eq!(*pasted.borrow(), [3]);

    // Escape clears the search first and leaves the clips selected.
    key(&ui, Key::Escape);
    assert_eq!(*searched.borrow(), "");
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 1);
}

#[test]
fn scrolling_moves_the_strip_and_keeps_the_selection_on_screen() {
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    // Cards are 262 px, 276 px apart: four are entirely visible in 1400 px.
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    let mut rows: Vec<HistoryRow> = (1..=40).map(|id| row(id, "clip")).collect();
    rows[0].pinned = true;
    rows[1].pinned = true;
    ui.set_pinned_count(2);
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    let loads = Rc::new(RefCell::new(0));
    let count = loads.clone();
    ui.on_load_more(move || *count.borrow_mut() += 1);
    ui.show().unwrap();
    ui.invoke_focus_search();

    // Half a clip twice is one clip; the selection only moves when it would leave the screen.
    ui.invoke_scroll_history(0.5, false);
    ui.invoke_scroll_history(0.5, false);
    assert_eq!((ui.get_first_visible(), ui.get_selected_index()), (0, 1));
    ui.invoke_scroll_history(9., false);
    assert_eq!((ui.get_first_visible(), ui.get_selected_index()), (9, 10));
    // Back up: the last clip clear of the strip's margin is selected.
    ui.invoke_scroll_history(-7., false);
    assert_eq!(ui.get_selected_index(), 6);
    // Arrow keys go on from there.
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 7);

    // Notches add up while the strip still glides.
    ui.invoke_scroll_history(-100., false);
    assert_eq!((ui.get_first_visible(), ui.get_selected_index()), (0, 0));
    ui.invoke_scroll_history(5., true);
    ui.invoke_scroll_history(5., true);
    assert_eq!(ui.get_selected_index(), 10);
    std::thread::sleep(std::time::Duration::from_millis(200));
    slint::platform::update_timers_and_animations();
    assert_eq!(ui.get_first_visible(), 9);

    // The next page is asked for before the end; without one, the end selects the last clip.
    assert_eq!(*loads.borrow(), 0);
    ui.set_can_load_more(true);
    ui.invoke_scroll_history(22., false);
    assert_eq!(*loads.borrow(), 1);
    ui.set_can_load_more(false);
    ui.invoke_scroll_history(100., false);
    assert_eq!(ui.get_selected_index(), 39);

    // With every clip on screen, scrolling moves the selection.
    ui.set_pinned_count(0);
    ui.set_items(ModelRc::new(VecModel::from((1..=4).map(|id| row(id, "clip")).collect::<Vec<_>>())));
    slint::platform::update_timers_and_animations();
    ui.invoke_scroll_history(-100., false);
    assert_eq!(ui.get_selected_index(), 0);
    ui.invoke_scroll_history(2.5, true);
    assert_eq!(ui.get_selected_index(), 2);
    ui.invoke_scroll_history(0.5, true);
    assert_eq!(ui.get_selected_index(), 3);
}

#[test]
fn holding_delete_removes_clip_after_clip_but_not_pinned_ones() {
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    let mut rows: Vec<HistoryRow> = (1..=5).map(|id| row(id, "clip")).collect();
    rows[0].pinned = true;
    let model = Rc::new(VecModel::from(rows));
    ui.set_items(ModelRc::from(model.clone()));
    let weak = ui.as_weak();
    ui.on_unpinned_from(move |start| {
        let items = weak.upgrade().unwrap().get_items();
        (start.max(0) as usize..items.row_count()).find(|&i| !items.row_data(i).unwrap().pinned).map_or(-1, |i| i as i32)
    });
    let removed = Rc::new(RefCell::new(Vec::new()));
    let (m, r) = (model.clone(), removed.clone());
    ui.on_remove_item(move |id, _| {
        r.borrow_mut().push(id);
        if let Some(index) = (0..m.row_count()).find(|&i| m.row_data(i).unwrap().id == id) {
            m.remove(index);
        }
    });
    ui.show().unwrap();
    ui.invoke_focus_search();
    let delete: SharedString = Key::Delete.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: delete.clone() });
    for _ in 0..10 {
        ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: delete.clone() });
    }
    ui.window().dispatch_event(WindowEvent::KeyReleased { text: delete });
    // The first press deletes the selected (pinned) clip; holding steps over nothing pinned
    // here, so the rest go one by one. Add a second pinned clip to check the skip.
    assert_eq!(*removed.borrow(), [1, 2, 3, 4, 5]);

    let mut rows: Vec<HistoryRow> = (10..=13).map(|id| row(id, "clip")).collect();
    rows[1].pinned = true;
    model.set_vec(rows);
    removed.borrow_mut().clear();
    let backspace: SharedString = Key::Backspace.into();
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: backspace.clone() });
    for _ in 0..10 {
        ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: backspace.clone() });
    }
    assert_eq!(*removed.borrow(), [10, 12, 13]);
    assert_eq!(model.row_count(), 1);
    assert!(model.row_data(0).unwrap().pinned);
}

/// Renders the emoji picker with the pointer resting on a character, for a visual check of
/// the name tooltip: `FEATHERCLIP_RENDER=<file.png> cargo test -p featherclip-desktop hover`.
#[test]
fn hover_shows_the_character_name() {
    use slint::platform::software_renderer::Rgb565Pixel;
    let Some(out) = std::env::var_os("FEATHERCLIP_RENDER") else { return };
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    let (width, height) = (1400u32, 354u32);
    ui.window().set_size(slint::PhysicalSize::new(width, height));
    crate::characters::connect(&ui, |_| Vec::new(), |_| Some(SharedString::new()));
    ui.show().unwrap();
    ui.invoke_show_panel(1);
    let point = slint::LogicalPosition::new(400.0, 150.0);
    ui.window().dispatch_event(WindowEvent::PointerMoved { position: point });
    std::thread::sleep(std::time::Duration::from_millis(500));
    slint::platform::update_timers_and_animations();
    let mut buffer = vec![Rgb565Pixel::default(); (width * height) as usize];
    let window = RENDER.with(|w| w.borrow().clone()).unwrap();
    window.draw_if_needed(|renderer| { renderer.render(&mut buffer, width as usize); });
    let rgb: Vec<u8> = buffer.iter().flat_map(|p| { let v = p.0; [((v >> 11) << 3) as u8, (((v >> 5) & 63) << 2) as u8, ((v & 31) << 3) as u8] }).collect();
    image::save_buffer(out, &rgb, width, height, image::ExtendedColorType::Rgb8).unwrap();
}

fn save_render(width: u32, height: u32, path: &std::path::Path) {
    use slint::platform::software_renderer::Rgb565Pixel;
    slint::platform::update_timers_and_animations();
    let mut buffer = vec![Rgb565Pixel::default(); (width * height) as usize];
    let window = RENDER.with(|w| w.borrow().clone()).unwrap();
    window.request_redraw();
    window.draw_if_needed(|renderer| { renderer.render(&mut buffer, width as usize); });
    let rgb: Vec<u8> = buffer.iter().flat_map(|p| { let v = p.0; [((v >> 11) << 3) as u8, (((v >> 5) & 63) << 2) as u8, ((v & 31) << 3) as u8] }).collect();
    image::save_buffer(path, &rgb, width, height, image::ExtendedColorType::Rgb8).unwrap();
}

/// Typing a code in Join a device: the boxes show only valid characters, at most eight.
/// Renders the pairing screens when FEATHERCLIP_RENDER_DIR is set.
#[test]
fn pairing_code_screens() {
    use crate::{FeatherClip, Screen};
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = FeatherClip::new().unwrap();
    let (width, height) = (960u32, 760u32);
    ui.window().set_size(slint::PhysicalSize::new(width, height));
    let weak = ui.as_weak();
    ui.on_code_typed(move |text| {
        let ui = weak.unwrap();
        let code = featherclip_core::devices::typed_code(&text);
        let chars: Vec<SharedString> = code.chars().map(|c| c.to_string().into()).collect();
        ui.set_join_code_chars(ModelRc::new(VecModel::from(chars)));
        if code != text.as_str() {
            ui.set_join_code(code.into());
        }
    });
    let joined = Rc::new(RefCell::new(None));
    let sink = joined.clone();
    ui.on_join_device(move |code| *sink.borrow_mut() = Some(code.to_string()));
    ui.set_devices_available(true);
    ui.set_screen(Screen::AddDevice);
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    for character in "ab-c d1o4zz".chars() {
        let text = SharedString::from(character.to_string());
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    }
    assert_eq!(ui.get_join_code(), "ABCD104Z");
    assert_eq!(ui.get_join_code_chars().row_count(), 8);
    key_on(&ui, Key::Backspace);
    assert_eq!(ui.get_join_code(), "ABCD104");
    key_on(&ui, Key::Return);
    assert_eq!(*joined.borrow(), None, "seven characters are not a code");
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: "x".into() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text: "x".into() });
    key_on(&ui, Key::Return);
    assert_eq!(joined.borrow().as_deref(), Some("ABCD104X"));

    let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") else { return };
    let dir = std::path::PathBuf::from(dir);
    save_render(width, height, &dir.join("join.png"));
    ui.set_screen(Screen::Pairing);
    let code = "7KQ2M9XD";
    ui.set_pairing_qr(crate::app::pairing_qr(&format!("featherclip:pair?v=4&c={code}&a=192.168.1.20&p=24940")));
    let chars: Vec<SharedString> = code.chars().map(|c| c.to_string().into()).collect();
    ui.set_shown_code(ModelRc::new(VecModel::from(chars)));
    ui.set_code_seconds(30);
    save_render(width, height, &dir.join("pairing.png"));
    ui.set_code_seconds(0);
    save_render(width, height, &dir.join("pairing-expired.png"));
    ui.set_code_seconds(18);
    ui.set_allow_name("Office laptop".into());
    save_render(width, height, &dir.join("allow.png"));
}

fn key_on(ui: &crate::FeatherClip, key: Key) {
    let text = SharedString::from(key);
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
}
