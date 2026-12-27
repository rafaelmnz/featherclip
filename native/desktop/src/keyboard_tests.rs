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

pub(crate) fn headless() {
    let _ = slint::platform::set_platform(Box::new(Headless));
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

/// Ctrl (⌘ on macOS) + 1…9 pastes that clip of the list from the search field and the cards;
/// plain digits are typed; the badges follow the held key.
#[test]
fn the_modifier_with_a_number_pastes_that_clip() {
    use crate::dock::HistoryInput;
    use slint::winit_030::winit::{event::{Modifiers, WindowEvent as Winit}, keyboard::ModifiersState};
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    let (width, height) = (2600u32, 354u32);
    ui.window().set_size(slint::PhysicalSize::new(width, height));
    let mut rows: Vec<HistoryRow> = (1..=11).map(|id| row(id * 10, "Meeting notes")).collect();
    rows[0].pinned = true;
    ui.set_pinned_count(1);
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    let searched = Rc::new(RefCell::new(String::new()));
    let pasted = Rc::new(RefCell::new(Vec::new()));
    let (s, p) = (searched.clone(), pasted.clone());
    ui.on_search(move |text| *s.borrow_mut() = text.to_string());
    ui.on_paste(move |id| p.borrow_mut().push(id));
    ui.show().unwrap();
    ui.invoke_focus_search();
    let hold = |text: SharedString| ui.window().dispatch_event(WindowEvent::KeyPressed { text });
    let release = |text: SharedString| ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    let taken = || std::mem::take(&mut *pasted.borrow_mut());

    // From the cards; 0 and numbers past the end do nothing.
    hold(Key::Control.into());
    press(&ui, "1".into());
    press(&ui, "9".into());
    press(&ui, "0".into());
    assert_eq!(taken(), [10, 90]);
    // Pasted when the number is let go, not while it is held, from the cards and the search field.
    for id in [20, 20] {
        hold("2".into());
        for _ in 0..3 {
            ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: "2".into() });
        }
        assert_eq!(taken(), Vec::<i32>::new());
        release("2".into());
        assert_eq!(taken(), [id]);
    }
    // Escape while it is held: nothing is pasted, and the window stays.
    hold("2".into());
    key(&ui, Key::Escape);
    release("2".into());
    assert_eq!(taken(), Vec::<i32>::new());
    // A repeat of a number held from before pastes nothing, and Shift or Alt make another shortcut.
    ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: "2".into() });
    for extra in [Key::Shift, Key::Alt] {
        hold(extra.into());
        press(&ui, "2".into());
        release(extra.into());
    }
    assert_eq!(taken(), Vec::<i32>::new());
    release(Key::Control.into());
    assert_eq!(*searched.borrow(), "");

    // Plain digits are typed; with the key held they paste from the search field too.
    press(&ui, "4".into());
    assert_eq!(*searched.borrow(), "4");
    ui.set_items(ModelRc::new(VecModel::from(vec![row(7, "4 a"), row(8, "4 b")])));
    hold(Key::Control.into());
    press(&ui, "2".into());
    press(&ui, "3".into());
    release(Key::Control.into());
    assert_eq!(taken(), [8], "the second of the two results");
    assert_eq!(*searched.borrow(), "4");
    press(&ui, "2".into());
    assert_eq!(*searched.borrow(), "42");

    // Not while a menu is open or in the pickers.
    hold(Key::Control.into());
    ui.set_menu_open(true);
    press(&ui, "1".into());
    ui.set_menu_open(false);
    ui.invoke_show_panel(1);
    press(&ui, "1".into());
    release(Key::Control.into());
    assert_eq!(taken(), Vec::<i32>::new());
    ui.invoke_focus_search();

    // The badges: there while exactly that key is held in the open window, gone on its
    // release, on focus loss and when the window is closed.
    let mut input = HistoryInput::default();
    let mut send = |event: Winit, open: bool| {
        input.handle(&ui, ui.window(), &event, open);
        ui.get_number_keys()
    };
    let paste_key = if cfg!(target_os = "macos") { ModifiersState::SUPER } else { ModifiersState::CONTROL };
    let changed = |state: ModifiersState| Winit::ModifiersChanged(Modifiers::from(state));
    assert!(send(changed(paste_key), true));
    assert!(!send(changed(paste_key | ModifiersState::SHIFT), true));
    assert!(send(changed(paste_key), true));
    assert!(!send(changed(ModifiersState::empty()), true));
    assert!(send(changed(paste_key), true));
    assert!(!send(Winit::Focused(false), true));
    assert!(!send(changed(paste_key), false));

    let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") else { return };
    let mut rows: Vec<HistoryRow> = (1..=11).map(|id| row(id, "Meeting notes for Thursday")).collect();
    rows[0].pinned = true;
    for (row, kind) in rows.iter_mut().skip(1).zip(["link", "html", "image", "file"]) {
        row.kind = kind.into();
    }
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    ui.set_number_keys(true);
    for dark in [false, true] {
        ui.global::<crate::Palette>().set_dark(dark);
        let name = if dark { "numbers-dark.png" } else { "numbers-light.png" };
        save_render(width, height, &std::path::Path::new(&dir).join(name));
    }
}

/// After scrolling, 1 is the first clip entirely on screen, in the badges and for the keys. The
/// clip is fixed when the number goes down.
#[test]
fn numbers_count_from_the_first_clip_on_screen() {
    headless();
    let ui = HistoryWindow::new().unwrap();
    // Cards are 262 px, 276 px apart; the divider after the pinned ones adds 14 px.
    let (width, height) = (1400u32, 354u32);
    ui.window().set_size(slint::PhysicalSize::new(width, height));
    let rows = || (1..=40).map(|id| HistoryRow { pinned: id <= 2, ..row(id, "clip") }).collect::<Vec<_>>();
    ui.set_pinned_count(2);
    ui.set_items(ModelRc::new(VecModel::from(rows())));
    let pasted = Rc::new(RefCell::new(Vec::new()));
    let sink = pasted.clone();
    ui.on_paste(move |id| sink.borrow_mut().push(id));
    ui.show().unwrap();
    ui.invoke_focus_search();
    let number = |digit: &str| {
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: Key::Control.into() });
        press(&ui, digit.into());
        ui.window().dispatch_event(WindowEvent::KeyReleased { text: Key::Control.into() });
        std::mem::take(&mut *pasted.borrow_mut())
    };
    assert_eq!((number("1"), number("5")), (vec![1], vec![5]), "not scrolled: from the start of the list");
    assert_eq!((number("6"), number("9")), (vec![], vec![]), "the sixth clip is cut off");
    // Whole clips, then part of one: the clip cut off on the left has no number.
    ui.invoke_scroll_history(1., false);
    assert_eq!((number("1"), number("2")), (vec![2], vec![3]), "across the divider");
    ui.invoke_scroll_history(4., false);
    assert_eq!((number("1"), number("5"), number("6")), (vec![6], vec![10], vec![]));
    ui.invoke_scroll_history(0.5, false);
    assert_eq!((number("1"), number("4"), number("5")), (vec![7], vec![10], vec![]), "cut off on both sides");
    if let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") {
        ui.set_number_keys(true);
        for dark in [false, true] {
            ui.global::<crate::Palette>().set_dark(dark);
            let name = if dark { "numbers-scrolled-dark.png" } else { "numbers-scrolled-light.png" };
            save_render(width, height, &std::path::Path::new(&dir).join(name));
        }
        ui.set_number_keys(false);
    }
    // At the end fewer than nine are left: the others paste nothing.
    ui.invoke_scroll_history(100., false);
    assert_eq!((number("1"), number("5"), number("6"), number("9")), (vec![36], vec![40], vec![], vec![]));

    // While the strip glides, the numbers follow what is on screen, not where it is heading.
    ui.invoke_scroll_history(-100., false);
    slint::platform::update_timers_and_animations();
    ui.invoke_scroll_history(10., true);
    assert_eq!(number("1"), [1], "nothing has moved yet");
    ui.invoke_hold_number(1);
    std::thread::sleep(std::time::Duration::from_millis(200));
    slint::platform::update_timers_and_animations();
    ui.invoke_release_number();
    assert_eq!(std::mem::take(&mut *pasted.borrow_mut()), [1], "fixed when the number went down");
    assert_eq!(number("1"), [11]);

    // Fewer results that all fit: from the first one again.
    ui.set_pinned_count(0);
    ui.set_items(ModelRc::new(VecModel::from(vec![row(70, "a"), row(80, "b")])));
    slint::platform::update_timers_and_animations();
    assert_eq!((number("1"), number("2"), number("3")), (vec![70], vec![80], vec![]));
    // More results than fit, scrolled: from the first on screen.
    ui.set_items(ModelRc::new(VecModel::from((101..=120).map(|id| row(id, "found")).collect::<Vec<_>>())));
    slint::platform::update_timers_and_animations();
    ui.invoke_scroll_history(3., false);
    assert_eq!(number("2"), [105]);
    ui.set_items(ModelRc::new(VecModel::from(Vec::<HistoryRow>::new())));
    slint::platform::update_timers_and_animations();
    assert_eq!(number("1"), Vec::<i32>::new());
}

/// The numbers shown on the clips right now: circles in the primary colour, counted along a line
/// above their digits (the pin's circle is smaller).
fn badges(ui: &HistoryWindow, width: u32, height: u32) -> usize {
    use slint::platform::software_renderer::PremultipliedRgbaColor;
    ui.set_number_keys(true);
    let mut buffer = vec![PremultipliedRgbaColor::default(); (width * height) as usize];
    let window = RENDER.with(|w| w.borrow().clone()).unwrap();
    window.request_redraw();
    window.draw_if_needed(|renderer| { renderer.render(&mut buffer, width as usize); });
    ui.set_number_keys(false);
    let primary = ui.global::<crate::Palette>().get_primary();
    let line = &buffer[(87 * width) as usize..(88 * width) as usize];
    line.split(|p| (p.red, p.green, p.blue) != (primary.red(), primary.green(), primary.blue()))
        .filter(|run| run.len() >= 21)
        .count()
}

/// As many numbers as clips that fit: they follow the window's width, and a number without a clip
/// does nothing, also when it is held.
#[test]
fn only_clips_entirely_on_screen_have_a_number() {
    headless();
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1920, 354));
    let rows: Vec<HistoryRow> = (1..=30).map(|id| HistoryRow { pinned: id == 1, ..row(id, "Meeting notes") }).collect();
    ui.set_pinned_count(1);
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    let (pasted, searched) = (Rc::new(RefCell::new(Vec::new())), Rc::new(RefCell::new(0)));
    let dismissed = Rc::new(RefCell::new(0));
    let (p, s, d) = (pasted.clone(), searched.clone(), dismissed.clone());
    ui.on_paste(move |id| p.borrow_mut().push(id));
    ui.on_search(move |_| *s.borrow_mut() += 1);
    ui.on_dismiss(move || *d.borrow_mut() += 1);
    ui.show().unwrap();
    ui.invoke_focus_search();
    let send = |event: WindowEvent| ui.window().dispatch_event(event);
    let working = || {
        send(WindowEvent::KeyPressed { text: Key::Control.into() });
        for digit in 1..=9 {
            press(&ui, digit.to_string().as_str().into());
        }
        send(WindowEvent::KeyReleased { text: Key::Control.into() });
        std::mem::take(&mut *pasted.borrow_mut())
    };
    // Cards are 262 px, 276 px apart, the first one at 18 px, and 14 px more after the pinned one.
    // A clip that ends exactly at the edge counts; one pixel less and it doesn't.
    for (width, count) in [(1920, 6), (1950, 7), (1949, 6), (2502, 9), (3840, 9), (600, 2), (280, 1)] {
        ui.window().set_size(slint::PhysicalSize::new(width, 354));
        slint::platform::update_timers_and_animations();
        assert_eq!(working(), (1..=count).collect::<Vec<i32>>(), "{width} px wide");
        assert_eq!(badges(&ui, width, 354), count as usize, "badges, {width} px wide");
    }
    // Lower windows have smaller cards, so more of them fit (208 px, 222 px apart).
    ui.window().set_size(slint::PhysicalSize::new(1949, 300));
    slint::platform::update_timers_and_animations();
    assert_eq!((working(), badges(&ui, 1949, 300)), ((1..=8).collect(), 8));
    // The display's scale doesn't change what fits.
    send(WindowEvent::ScaleFactorChanged { scale_factor: 1.5 });
    for (width, count) in [(2925, 7), (2922, 6)] {
        ui.window().set_size(slint::PhysicalSize::new(width, 531));
        slint::platform::update_timers_and_animations();
        assert_eq!(working(), (1..=count).collect::<Vec<i32>>(), "{width} px wide at 150%");
    }
    send(WindowEvent::ScaleFactorChanged { scale_factor: 1. });
    // The right edge among pinned clips, before the divider's gap.
    ui.window().set_size(slint::PhysicalSize::new(1936, 354));
    ui.set_pinned_count(8);
    slint::platform::update_timers_and_animations();
    assert_eq!((working(), badges(&ui, 1936, 354)), ((1..=7).collect(), 7));
    ui.set_pinned_count(1);
    // Too narrow for a whole clip: 1 is the one that shows most.
    ui.window().set_size(slint::PhysicalSize::new(240, 354));
    slint::platform::update_timers_and_animations();
    assert_eq!(working(), [1]);
    ui.invoke_scroll_history(2.25, false);
    assert_eq!(working(), [3]);
    ui.invoke_scroll_history(0.5, false);
    assert_eq!(working(), [4]);
    ui.invoke_scroll_history(-100., false);

    // Pressed while a number with a clip is held, one without a clip cancels it: pasting would
    // close the history with a key still down, and its repeats would reach the app behind.
    ui.window().set_size(slint::PhysicalSize::new(1920, 354));
    slint::platform::update_timers_and_animations();
    send(WindowEvent::KeyPressed { text: Key::Control.into() });
    send(WindowEvent::KeyPressed { text: "2".into() });
    press(&ui, "9".into());
    send(WindowEvent::KeyReleased { text: "2".into() });
    send(WindowEvent::KeyReleased { text: Key::Control.into() });
    assert_eq!(pasted.take(), Vec::<i32>::new());

    // A number without a clip, held, on both ways the keys arrive; also when Ctrl goes first.
    ui.window().set_size(slint::PhysicalSize::new(1920, 354));
    slint::platform::update_timers_and_animations();
    for control_first in [false, true] {
        send(WindowEvent::KeyPressed { text: Key::Control.into() });
        send(WindowEvent::KeyPressed { text: "9".into() });
        if control_first { send(WindowEvent::KeyReleased { text: Key::Control.into() }); }
        for _ in 0..3 {
            send(WindowEvent::KeyPressRepeated { text: "9".into() });
        }
        send(WindowEvent::KeyReleased { text: "9".into() });
        if !control_first { send(WindowEvent::KeyReleased { text: Key::Control.into() }); }
    }
    let many = ui.get_items();
    for rows in [vec![], vec![HistoryRow { pinned: true, ..row(1, "only") }]] {
        let count = rows.len();
        ui.set_pinned_count(count as i32);
        ui.set_items(ModelRc::new(VecModel::from(rows)));
        slint::platform::update_timers_and_animations();
        assert_eq!((working().len(), badges(&ui, 1920, 354)), (count, count));
    }
    ui.set_pinned_count(1);
    ui.set_items(many);
    slint::platform::update_timers_and_animations();
    ui.set_number_keys(true);
    ui.invoke_hold_number(7);
    // More room while it is held doesn't give it a clip.
    ui.window().set_size(slint::PhysicalSize::new(2600, 354));
    slint::platform::update_timers_and_animations();
    ui.invoke_release_number();
    ui.set_number_keys(false);
    assert_eq!((pasted.take(), searched.take(), dismissed.take()), (vec![], 0, 0));

    let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") else { return };
    ui.window().set_size(slint::PhysicalSize::new(1920, 354));
    ui.set_number_keys(true);
    for dark in [false, true] {
        ui.global::<crate::Palette>().set_dark(dark);
        let name = if dark { "numbers-1920-dark.png" } else { "numbers-1920-light.png" };
        save_render(1920, 354, &std::path::Path::new(&dir).join(name));
    }
}

/// No number pastes behind the question about a pinned clip, not even one held from before.
#[test]
fn numbers_do_nothing_behind_a_question() {
    headless();
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    let mut rows: Vec<HistoryRow> = (1..=5).map(|id| row(id, "clip")).collect();
    rows[0].pinned = true;
    ui.set_pinned_count(1);
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    let pasted = Rc::new(RefCell::new(Vec::new()));
    let sink = pasted.clone();
    ui.on_paste(move |id| sink.borrow_mut().push(id));
    ui.show().unwrap();
    ui.invoke_focus_search();
    let hold = |text: SharedString| ui.window().dispatch_event(WindowEvent::KeyPressed { text });
    let release = |text: SharedString| ui.window().dispatch_event(WindowEvent::KeyReleased { text });

    key(&ui, Key::Delete);
    assert!(ui.get_confirm_open());
    hold(Key::Control.into());
    press(&ui, "2".into());
    ui.set_number_keys(true); // the path the desktop's own key events take
    ui.invoke_hold_number(2);
    ui.invoke_release_number();
    assert!(ui.get_confirm_open());
    key(&ui, Key::Escape);
    // Held when the question opens: letting go pastes nothing, before or after it closes.
    hold("2".into());
    ui.set_number_keys(false);
    key(&ui, Key::Delete);
    assert!(ui.get_confirm_open());
    key(&ui, Key::Escape);
    assert!(!ui.get_confirm_open());
    release("2".into());
    assert!(pasted.borrow().is_empty());
    press(&ui, "2".into());
    release(Key::Control.into());
    assert_eq!(*pasted.borrow(), [2]);
}

/// The bin of a paired device asks first; Cancel is the default.
#[test]
fn forgetting_a_device_asks_first() {
    use crate::{FeatherClip, PeerRow, Screen};
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = FeatherClip::new().unwrap();
    let (width, height) = (720u32, 720u32);
    ui.window().set_size(slint::PhysicalSize::new(width, height));
    let peer = |id: &str, name: &str| PeerRow {
        id: id.into(), name: name.into(), endpoint: "".into(), online: true, status: "Online".into(), icon: "laptop".into(),
    };
    ui.set_paired_devices(ModelRc::new(VecModel::from(vec![peer("a", "Office laptop"), peer("b", "Tablet")])));
    ui.set_devices_available(true);
    let forgotten = Rc::new(RefCell::new(Vec::new()));
    let sink = forgotten.clone();
    ui.on_forget_device(move |id| sink.borrow_mut().push(id.to_string()));
    ui.show().unwrap();
    slint::platform::update_timers_and_animations();
    let click = |x: f32, y: f32| {
        let position = slint::LogicalPosition::new(x, y);
        let button = slint::platform::PointerEventButton::Left;
        ui.window().dispatch_event(WindowEvent::PointerMoved { position });
        ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
        slint::platform::update_timers_and_animations();
    };
    // The first device's bin (found from the top, so the test doesn't depend on the layout).
    let mut y = 150.;
    while ui.get_forget_id().is_empty() && y < 700. {
        click(675., y);
        y += 10.;
    }
    assert_eq!((ui.get_forget_id().as_str(), ui.get_forget_name().as_str()), ("a", "Office laptop"));
    assert!(forgotten.borrow().is_empty());
    if let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") {
        for dark in [false, true] {
            ui.global::<crate::Palette>().set_dark(dark);
            let name = if dark { "forget-dark.png" } else { "forget-light.png" };
            save_render(width, height, &std::path::Path::new(&dir).join(name));
        }
    }
    for cancel in [Key::Escape, Key::Return] {
        ui.set_forget_id("a".into());
        slint::platform::update_timers_and_animations();
        let text = SharedString::from(cancel);
        ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
        assert_eq!(ui.get_forget_id(), "a", "a key held since before doesn't answer");
        // Held, with repeats of both kinds: nothing else happens.
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        assert_eq!(ui.get_forget_id(), "");
        slint::platform::update_timers_and_animations();
        ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        assert_eq!((ui.get_forget_id().as_str(), ui.get_screen()), ("", Screen::Devices));
    }
    ui.set_forget_id("a".into());
    slint::platform::update_timers_and_animations();
    click(400., 330.); // on the card
    assert_eq!(ui.get_forget_id(), "a");
    click(20., 700.); // outside it
    assert_eq!(ui.get_forget_id(), "");
    assert!(forgotten.borrow().is_empty());
    // Allowing a device: a held key answers once.
    let commands = Rc::new(RefCell::new(Vec::new()));
    let sink = commands.clone();
    ui.on_command(move |command| sink.borrow_mut().push(command.to_string()));
    ui.set_allow_name("Office laptop".into());
    slint::platform::update_timers_and_animations();
    let text = SharedString::from(Key::Return);
    ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
    assert!(commands.borrow().is_empty());
    for _ in 0..3 {
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    }
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    key_on(&ui, Key::Escape);
    assert_eq!(*commands.borrow(), ["allow", "deny"]);
    ui.set_allow_name("".into());
    // Typing a code: a held Return tries it once, also after the try has failed.
    let joins = Rc::new(RefCell::new(0));
    let sink = joins.clone();
    ui.on_join_device(move |_| *sink.borrow_mut() += 1);
    ui.set_screen(Screen::AddDevice);
    ui.set_join_code("ABCD2345".into());
    ui.set_join_code_chars(ModelRc::new(VecModel::from(vec![SharedString::from("A"); 8])));
    slint::platform::update_timers_and_animations();
    let text = SharedString::from(Key::Return);
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
    ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
    assert_eq!(*joins.borrow(), 1);
    ui.window().dispatch_event(WindowEvent::KeyReleased { text });
    key_on(&ui, Key::Return);
    assert_eq!(*joins.borrow(), 2);
    ui.set_screen(Screen::Devices);
    slint::platform::update_timers_and_animations();
    // The same red button elsewhere: Settings › Storage › Delete unpinned.
    if let Some(dir) = std::env::var_os("FEATHERCLIP_RENDER_DIR") {
        ui.set_screen(Screen::Storage);
        slint::platform::update_timers_and_animations();
        ui.set_confirm_clear(true);
        for dark in [false, true] {
            ui.global::<crate::Palette>().set_dark(dark);
            let name = if dark { "delete-unpinned-dark.png" } else { "delete-unpinned-light.png" };
            save_render(width, height, &std::path::Path::new(&dir).join(name));
        }
        ui.set_confirm_clear(false);
        ui.set_screen(Screen::Devices);
        slint::platform::update_timers_and_animations();
    }
    // Leaving the page drops the question.
    ui.set_forget_id("a".into());
    ui.set_screen(Screen::Pairing);
    slint::platform::update_timers_and_animations();
    assert_eq!(ui.get_forget_id(), "");
    ui.set_screen(Screen::Devices);
    slint::platform::update_timers_and_animations();
    assert!(forgotten.borrow().is_empty());
    // Forget (the right-hand button) does it.
    ui.set_forget_id("b".into());
    slint::platform::update_timers_and_animations();
    click(480., 425.);
    assert_eq!(*forgotten.borrow(), ["b"]);
    assert_eq!(ui.get_forget_id(), "");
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
    ui.invoke_scroll_history(2.5, false);
    assert_eq!(ui.get_selected_index(), 2);
    ui.invoke_scroll_history(0.5, false);
    assert_eq!(ui.get_selected_index(), 3);
    // A wheel notch is one clip here at any sensitivity, also a fast one or one that arrives
    // in parts.
    for sensitivity in [60, 100, 115, 180] {
        ui.set_scroll_sensitivity(sensitivity);
        let notch = 2. * sensitivity as f32 / 100.;
        ui.invoke_scroll_history(-notch, true);
        assert_eq!(ui.get_selected_index(), 2, "{sensitivity} %");
        ui.invoke_scroll_history(-2. * notch, true);
        assert_eq!(ui.get_selected_index(), 1, "{sensitivity} %");
        for index in 2..=3 {
            for _ in 0..15 {
                ui.invoke_scroll_history(notch / 15., true);
            }
            assert_eq!(ui.get_selected_index(), index, "{sensitivity} %");
        }
    }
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
    // The note about a saved file is about the marked clip, not the selected one.
    ui.set_marked_count(1);
    for file in [true, false] {
        ui.set_marked_file(file);
        key(&ui, Key::Delete);
        assert_eq!(ui.get_confirm_file(), file);
        key(&ui, Key::Escape);
    }
}

/// The clip menu asks before cutting or deleting a pinned clip, with real clicks; the wheel
/// and the touchpad do nothing while the question is open.
#[test]
fn the_menu_asks_and_nothing_scrolls_behind_the_question() {
    use slint::platform::PointerEventButton as Button;
    use slint::winit_030::winit::event::{DeviceId, MouseScrollDelta, TouchPhase, WindowEvent as Input};
    let _ = slint::platform::set_platform(Box::new(Headless));
    let ui = HistoryWindow::new().unwrap();
    ui.window().set_size(slint::PhysicalSize::new(1400, 354));
    let mut rows: Vec<HistoryRow> = (1..=40).map(|id| row(id, "clip")).collect();
    rows[0].pinned = true;
    ui.set_items(ModelRc::new(VecModel::from(rows)));
    ui.set_pinned_count(1);
    let done = Rc::new(RefCell::new(Vec::new()));
    let (cut, removed) = (done.clone(), done.clone());
    ui.on_cut(move |id| cut.borrow_mut().push(("cut", id)));
    ui.on_remove_item(move |id, _| removed.borrow_mut().push(("delete", id)));
    ui.show().unwrap();
    ui.invoke_focus_search();
    let click = |x: f32, y: f32, button: Button| {
        let position = slint::LogicalPosition::new(x, y);
        ui.window().dispatch_event(WindowEvent::PointerMoved { position });
        ui.window().dispatch_event(WindowEvent::PointerPressed { position, button });
        ui.window().dispatch_event(WindowEvent::PointerReleased { position, button });
    };
    // Rows of the clip menu opened at (100, 200), which is moved up to fit the window.
    let menu = |row: f32| {
        click(100., 200., Button::Right);
        assert!(ui.get_entry_menu_open());
        click(180., 156. + 6. + 17. + row * 36.4, Button::Left);
        assert!(!ui.get_entry_menu_open());
    };
    let mut input = crate::dock::HistoryInput::default();
    let mut wheel = |ui: &HistoryWindow| {
        let delta = MouseScrollDelta::LineDelta(0., -3.);
        let event = Input::MouseWheel { device_id: DeviceId::dummy(), delta, phase: TouchPhase::Moved };
        let taken = input.handle(ui, ui.window(), &event, true).is_some();
        if !taken {
            let position = slint::LogicalPosition::new(300., 200.);
            ui.window().dispatch_event(WindowEvent::PointerScrolled { position, delta_x: 0., delta_y: -180. });
        }
        std::thread::sleep(std::time::Duration::from_millis(150));
        slint::platform::update_timers_and_animations();
        taken
    };
    let (cut_row, delete_row) = (1., 4.);

    menu(cut_row);
    assert!(ui.get_confirm_open());
    assert!(!wheel(&ui));
    assert_eq!((ui.get_first_visible(), ui.get_selected_index()), (0, 0));
    key(&ui, Key::Escape);
    assert!(!ui.get_confirm_open());
    menu(cut_row);
    click(30., 340., Button::Left); // outside the card
    assert!(!ui.get_confirm_open());
    assert!(done.borrow().is_empty());
    menu(cut_row);
    key(&ui, Key::Return);
    assert_eq!(*done.borrow(), [("cut", 1)]);
    menu(delete_row);
    assert!(ui.get_confirm_open());
    key(&ui, Key::Return);
    assert_eq!(*done.borrow(), [("cut", 1), ("delete", 1)]);

    // The key that answered stays down: whether its repeats are marked as such or arrive as
    // new presses (remote desktops), nothing reaches the history until it is pressed again.
    let pasted = Rc::new(RefCell::new(Vec::new()));
    let dismissed = Rc::new(RefCell::new(0));
    let (paste, dismiss) = (pasted.clone(), dismissed.clone());
    ui.on_paste(move |id| paste.borrow_mut().push(id));
    ui.on_dismiss(move || *dismiss.borrow_mut() += 1);
    for (row, answer) in [(cut_row, Key::Return), (delete_row, Key::Return), (cut_row, Key::Escape), (delete_row, Key::Escape)] {
        menu(row);
        let before = done.borrow().len();
        let text = SharedString::from(answer);
        ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
        assert!(ui.get_confirm_open());
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        assert!(!ui.get_confirm_open());
        for _ in 0..3 {
            ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: text.clone() });
            ui.window().dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
        }
        ui.window().dispatch_event(WindowEvent::KeyReleased { text });
        assert_eq!(done.borrow().len() - before, usize::from(answer == Key::Return));
        assert_eq!((pasted.borrow().len(), *dismissed.borrow()), (0, 0));
    }
    // Delete held while the question is answered with the mouse: no other clip goes.
    let delete = SharedString::from(Key::Delete);
    let before = done.borrow().len();
    for from_menu in [false, true] {
        if from_menu { menu(delete_row); }
        ui.window().dispatch_event(WindowEvent::KeyPressed { text: delete.clone() });
        assert!(ui.get_confirm_open());
        click(30., 340., Button::Left);
        for _ in 0..3 {
            ui.window().dispatch_event(WindowEvent::KeyPressRepeated { text: delete.clone() });
            ui.window().dispatch_event(WindowEvent::KeyPressed { text: delete.clone() });
        }
        ui.window().dispatch_event(WindowEvent::KeyReleased { text: delete.clone() });
        assert_eq!((ui.get_confirm_open(), done.borrow().len()), (false, before));
    }
    key(&ui, Key::Delete);
    assert!(ui.get_confirm_open(), "pressed again it works");
    key(&ui, Key::Escape);
    key(&ui, Key::Return);
    assert_eq!(*pasted.borrow(), [1]);
    key(&ui, Key::Escape);
    assert_eq!(*dismissed.borrow(), 1);

    // With the question gone the wheel works again.
    assert!(!ui.get_confirm_open());
    assert!(wheel(&ui));
    assert!(ui.get_first_visible() > 0);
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
