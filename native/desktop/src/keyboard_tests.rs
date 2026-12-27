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
fn holding_delete_asks_for_a_pinned_clip_and_steps_over_the_others() {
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
    // The selected clip is pinned: the first press asks, and holding neither answers nor
    // deletes anything behind the question.
    assert!(ui.get_confirm_open());
    assert!(removed.borrow().is_empty());
    key(&ui, Key::Escape);
    assert!(!ui.get_confirm_open());
    assert!(removed.borrow().is_empty());
    // Asked again, typing and arrows go nowhere, and Return deletes it.
    key(&ui, Key::Delete);
    press(&ui, "a".into());
    key(&ui, Key::RightArrow);
    assert_eq!(ui.get_selected_index(), 0);
    assert!(removed.borrow().is_empty());
    key(&ui, Key::Return);
    assert!(!ui.get_confirm_open());
    assert_eq!(*removed.borrow(), [1]);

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

/// Deleting marked clips asks only when a pinned one is among them. Renders the question
/// when FEATHERCLIP_RENDER_DIR is set.
#[test]
fn deleting_marked_clips_asks_when_one_is_pinned() {
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    let mut rows: Vec<HistoryRow> = (1..=5).map(|id| row(id, "clip")).collect();
    rows[0].pinned = true;
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    ui.set_pinned_count(1);
    let removed = Rc::new(RefCell::new(Vec::new()));
    let r = removed.clone();
    ui.on_remove_item(move |id, selection| r.borrow_mut().push((id, selection)));
    ui.show().unwrap();
    ui.invoke_focus_search();
    ui.set_marks(ModelRc::new(VecModel::from(vec![false, true, true, false, false])));
    ui.set_marked_count(2);
    key(&ui, Key::Delete);
    assert!(!ui.get_confirm_open());
    assert_eq!(*removed.borrow(), [(1, true)]);
    ui.set_marks(ModelRc::new(VecModel::from(vec![true, true, true, false, false])));
    ui.set_marked_count(3);
    ui.set_marked_pinned_count(1);
    key(&ui, Key::Delete);
    assert!(ui.get_confirm_open());
    assert_eq!(removed.borrow().len(), 1);
    if let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") {
        let dir = std::path::PathBuf::from(dir);
        save_render(1400, 354, &dir.join("confirm-selection.png"));
        ui.window().set_size(slint::PhysicalSize::new(1400, 290));
        ui.global::<crate::Palette>().set_dark(true);
        save_render(1400, 290, &dir.join("confirm-selection-dark-290.png"));
    }
    key(&ui, Key::Return);
    assert_eq!(*removed.borrow(), [(1, true), (1, true)]);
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
