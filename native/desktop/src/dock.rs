//! History window input shared by every desktop platform: wheel and touchpad scrolling of
//! the clip strip (Settings › Appearance › scroll sensitivity) and the click that engages the
//! search field. Placement, sliding and dismissal stay with each platform.
use crate::HistoryWindow;
use slint::winit_030::{
    EventResult,
    winit::{
        event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
        keyboard::{Key, KeyCode, ModifiersState, PhysicalKey},
    },
};
use std::time::{Duration, Instant};

/// Whether exactly the key for "paste with a number" is held: Ctrl, or ⌘ on macOS. Ctrl+Alt
/// is AltGr on Windows, which types characters.
fn number_key_held(held: ModifiersState) -> bool {
    held == if cfg!(target_os = "macos") { ModifiersState::SUPER } else { ModifiersState::CONTROL }
}

/// 1–9 from the row of number keys, also on layouts where they type something else unshifted,
/// or from the number pad when it types digits.
fn number_key(key: PhysicalKey, typed: &Key) -> Option<i32> {
    let PhysicalKey::Code(code) = key else { return None };
    let pad = [
        KeyCode::Numpad1, KeyCode::Numpad2, KeyCode::Numpad3, KeyCode::Numpad4, KeyCode::Numpad5,
        KeyCode::Numpad6, KeyCode::Numpad7, KeyCode::Numpad8, KeyCode::Numpad9,
    ];
    if let Some(index) = pad.iter().position(|digit| *digit == code) {
        return matches!(typed, Key::Character(_)).then_some(index as i32 + 1);
    }
    let keys = [
        KeyCode::Digit1, KeyCode::Digit2, KeyCode::Digit3, KeyCode::Digit4, KeyCode::Digit5,
        KeyCode::Digit6, KeyCode::Digit7, KeyCode::Digit8, KeyCode::Digit9,
    ];
    keys.iter().position(|digit| *digit == code).map(|index| index as i32 + 1)
}

/// A number key went down, repeats or was let go. False when it has nothing to do with pasting.
fn number_event(ui: &HistoryWindow, number: i32, state: ElementState, repeat: bool) -> bool {
    let held = ui.get_held_number();
    match state {
        ElementState::Pressed if repeat || number == held => held > 0 || ui.get_number_keys(),
        ElementState::Pressed => {
            if !ui.get_number_keys() {
                return false;
            }
            ui.invoke_hold_number(number);
            true
        }
        ElementState::Released if number == held => {
            ui.invoke_release_number();
            true
        }
        ElementState::Released => false,
    }
}

/// Per-window input state; feed every winit event of the history window to [`HistoryInput::handle`].
#[derive(Default)]
pub struct HistoryInput {
    cursor: Option<(f32, f32)>,
    scroll: HistoryScroll,
}

impl HistoryInput {
    /// Forget a half-finished scroll gesture (the window lost focus).
    pub fn reset_scroll(&mut self) {
        self.scroll = HistoryScroll::default();
    }

    /// Handles pointer events; `Some` when the event must not reach Slint's default handling.
    pub fn handle(
        &mut self,
        ui: &HistoryWindow,
        window: &slint::Window,
        event: &WindowEvent,
        open: bool,
    ) -> Option<EventResult> {
        let cursor = self.cursor;
        match event {
            WindowEvent::CursorMoved { position, .. } => {
                self.cursor = Some((position.x as f32, position.y as f32));
            }
            WindowEvent::CursorLeft { .. } => self.cursor = None,
            WindowEvent::ModifiersChanged(modifiers) => {
                ui.set_number_keys(open && number_key_held(modifiers.state()));
            }
            WindowEvent::Focused(false) => ui.invoke_forget_number(),
            // While it closes nothing more is chosen: a second paste would overtake the first.
            WindowEvent::KeyboardInput { event, .. } if !open && event.state == ElementState::Pressed => {
                return Some(EventResult::PreventDefault);
            }
            WindowEvent::KeyboardInput { event, is_synthetic: false, .. }
                if open && (ui.get_held_number() > 0 || ui.get_number_keys() && ui.get_showing_clips()) =>
            {
                let number = number_key(event.physical_key, &event.logical_key)?;
                if number_event(ui, number, event.state, event.repeat) {
                    return Some(EventResult::PreventDefault);
                }
            }
            WindowEvent::MouseWheel { delta, .. }
                if open
                    && ui.get_showing_clips()
                    && !ui.get_menu_open()
                    && !ui.get_entry_menu_open()
                    && !ui.get_confirm_open()
                    && cursor.is_none_or(|(_, y)| {
                        (ui.get_cards_top()..ui.get_cards_bottom()).contains(&(y / window.scale_factor()))
                    }) =>
            {
                if let Some((clips, glide)) =
                    self.scroll.advance(*delta, window.scale_factor(), ui.get_scroll_sensitivity(), Instant::now())
                {
                    ui.invoke_scroll_history(clips, glide);
                }
                return Some(EventResult::PreventDefault);
            }
            WindowEvent::MouseInput { state: ElementState::Pressed, button: MouseButton::Left, .. }
                if cursor.is_some_and(|(x, y)| {
                    let scale = window.scale_factor();
                    let (x, y) = (x / scale, y / scale);
                    let left = ui.get_search_x();
                    x >= left && x < left + ui.get_search_width() && (12. ..58.).contains(&y)
                }) =>
            {
                ui.invoke_engage_search();
            }
            _ => {}
        }
        None
    }
}

/// Touchpad travel (logical pixels) that passes one clip at 100 % sensitivity.
const PIXELS_PER_CLIP: f64 = 72.;
/// Clips passed by one slow wheel notch at 100 % sensitivity.
const CLIPS_PER_NOTCH: f64 = 2.;
/// Clips passed by a touchpad motion that winit reports as one line: 10 pixels under
/// X11/XWayland, about as far as a wheel notch on Windows.
const CLIPS_PER_TOUCHPAD_LINE: f64 =
    if cfg!(target_os = "linux") { 10. / PIXELS_PER_CLIP } else { CLIPS_PER_NOTCH };
/// Notches closer together than this pass more clips, up to twice as many.
const FAST_NOTCH: Duration = Duration::from_millis(100);
/// Input after a longer pause starts a new gesture.
const GESTURE_PAUSE: Duration = Duration::from_millis(180);
/// The most clips one event may pass, so a very fast spin can still be followed.
const MAX_CLIPS: f64 = 8.;

/// Turns wheel and touchpad motion into a distance along the clip strip.
#[derive(Default)]
struct HistoryScroll {
    last_notch: Option<(Instant, f64)>,
    last_touch: Option<Instant>,
    /// Linux: the last step that only a high-resolution wheel makes.
    last_fine: Option<Instant>,
    /// Recent touchpad travel along each axis, and the one the gesture follows.
    travel: (f64, f64),
    sideways: bool,
}

impl HistoryScroll {
    /// The clips to pass (fractions too, positive towards older ones), and whether to glide
    /// there: a wheel jumps from notch to notch, a touchpad is already continuous.
    fn advance(
        &mut self,
        delta: MouseScrollDelta,
        scale: f32,
        sensitivity: i32,
        now: Instant,
    ) -> Option<(f32, bool)> {
        let (x, y, pixels) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y), false),
            MouseScrollDelta::PixelDelta(position) => (position.x, position.y, true),
        };
        if !x.is_finite() || !y.is_finite() || (x == 0. && y == 0.) {
            return None;
        }
        let touching = self.last_touch.is_some_and(|last| now.duration_since(last) <= GESTURE_PAUSE);
        // Linux and Windows report touchpads in lines too. A wheel moves by whole notches, or
        // by even parts of one (high-resolution wheels); a touchpad by arbitrary amounts.
        let even = |lines: f64| (lines * 8. - (lines * 8.).round()).abs() < 0.001;
        let wheel = !pixels && (cfg!(target_os = "macos")
                || self.fine_wheel(x + y, touching, now)
                || (!touching && even(x) && even(y)));
        let (clips, glide) = if wheel {
            self.last_touch = None;
            (self.wheel(if y.abs() >= x.abs() { y } else { x }, now), true)
        } else {
            let clips_per_unit =
                if pixels { 1. / f64::from(scale) / PIXELS_PER_CLIP } else { CLIPS_PER_TOUCHPAD_LINE };
            (self.touchpad(x, y, touching, now)? * clips_per_unit, false)
        };
        let clips = clips * f64::from(sensitivity) / 100.;
        Some((-clips.clamp(-MAX_CLIPS, MAX_CLIPS) as f32, glide))
    }

    /// Whether `lines` is a step of a high-resolution wheel that isn't an eighth of a notch
    /// (1/15, for example). Such wheels count in 120ths of a notch. Under X11/XWayland a
    /// touchpad moves by 256ths of a pixel, ten pixels a line: it meets every third of those
    /// 120ths, but never the others. So every third counts only right after one of the others,
    /// and within what looks like a touchpad gesture it takes two of the others in a row (a
    /// touchpad on a real X server reports any amount, so now and then one of them).
    /// (Windows reports touchpads in 120ths too, but moves as far for them as for a wheel.)
    fn fine_wheel(&mut self, lines: f64, touching: bool, now: Instant) -> bool {
        let parts = (lines * 120.).round();
        let last = self.last_fine.take();
        if !cfg!(target_os = "linux") || (lines * 120. - parts).abs() > 0.004 {
            return false;
        }
        let running = last.is_some_and(|last| now.duration_since(last) <= GESTURE_PAUSE);
        if parts % 3. == 0. && (touching || !running) {
            return false;
        }
        self.last_fine = Some(now);
        running || !touching
    }

    fn wheel(&mut self, lines: f64, now: Instant) -> f64 {
        let previous = self.last_notch.replace((now, lines));
        if cfg!(target_os = "macos") {
            // macOS reports a slow notch as a tenth of a line and speeds up fast ones itself.
            return lines.signum() * lines.abs().max(1.) * CLIPS_PER_NOTCH;
        }
        let boost = match previous {
            Some((last, before)) if lines.abs() >= 1. && before * lines > 0. => {
                let gap = now.duration_since(last).as_secs_f64().max(0.001);
                (FAST_NOTCH.as_secs_f64() / gap).clamp(1., 2.)
            }
            _ => 1.,
        };
        lines * CLIPS_PER_NOTCH * boost
    }

    /// The motion along the gesture's axis. It keeps that axis unless the other one clearly
    /// takes over, so a sideways swipe isn't disturbed by the fingers drifting up or down,
    /// also where each axis arrives in an event of its own (X11).
    fn touchpad(&mut self, x: f64, y: f64, touching: bool, now: Instant) -> Option<f64> {
        self.last_touch = Some(now);
        if !touching {
            self.travel = (0., 0.);
        }
        self.travel = (self.travel.0 / 2. + x.abs(), self.travel.1 / 2. + y.abs());
        let bias = match (touching, self.sideways) {
            (false, _) => 1.,
            (true, true) => 2.,
            (true, false) => 0.5,
        };
        self.sideways = self.travel.0 * bias > self.travel.1;
        let amount = if self.sideways { x } else { y };
        (amount != 0.).then_some(amount)
    }
}

/// The pixels of one history card (rounded corners) and where in it the pointer grabbed it,
/// for the drag image.
pub fn card_snapshot(
    window: &slint::Window,
    crate::DragGeometry {
        x,
        y,
        width,
        height,
        grab_x,
        grab_y,
    }: crate::DragGeometry,
) -> crate::history::Result<(slint::SharedPixelBuffer<slint::Rgba8Pixel>, [f32; 2])> {
    let snapshot = window.take_snapshot()?;
    let scale = window.scale_factor();
    let x0 = (x * scale).round() as u32;
    let y0 = (y * scale).round() as u32;
    let x1 = (((x + width) * scale).round() as u32).min(snapshot.width());
    let y1 = (((y + height) * scale).round() as u32).min(snapshot.height());
    if x0 >= x1 || y0 >= y1 {
        return Err("The history card is outside the visible area".into());
    }
    let mut card = slint::SharedPixelBuffer::new(x1 - x0, y1 - y0);
    let width = (x1 - x0) as usize;
    let height = (y1 - y0) as usize;
    // Use the visible crop as the reference for cards that are partially scrolled out of view.
    let grab_fraction = [
        (((x + grab_x) * scale - x0 as f32) / width as f32).clamp(0., 1.),
        (((y + grab_y) * scale - y0 as f32) / height as f32).clamp(0., 1.),
    ];
    let radius = (20. * scale).min((width.min(height) as f32) / 2.);
    for (row, target) in (y0..y1).zip(card.make_mut_slice().chunks_exact_mut(width)) {
        let start = row as usize * snapshot.width() as usize + x0 as usize;
        target.copy_from_slice(&snapshot.as_slice()[start..start + width]);
        let y = (row - y0) as usize;
        let corner_y = (radius - (y.min(height - 1 - y) as f32 + 0.5)).max(0.);
        if corner_y > 0. {
            for (x, pixel) in target.iter_mut().enumerate() {
                let corner_x = (radius - (x.min(width - 1 - x) as f32 + 0.5)).max(0.);
                if corner_x > 0. {
                    let coverage = (radius + 0.5 - corner_x.hypot(corner_y)).clamp(0., 1.);
                    pixel.a = (f32::from(pixel.a) * coverage).round() as u8;
                }
            }
        }
    }
    Ok((card, grab_fraction))
}


#[cfg(test)]
mod tests {
    use super::*;
    use slint::winit_030::winit::dpi::PhysicalPosition as WinitPosition;

    fn pixels(x: f64, y: f64) -> MouseScrollDelta {
        MouseScrollDelta::PixelDelta(WinitPosition::new(x, y))
    }

    #[test]
    fn number_keys_need_only_the_paste_modifier() {
        let (paste, other) = if cfg!(target_os = "macos") {
            (ModifiersState::SUPER, ModifiersState::CONTROL)
        } else {
            (ModifiersState::CONTROL, ModifiersState::SUPER)
        };
        assert!(number_key_held(paste));
        assert!(!number_key_held(ModifiersState::empty()));
        for extra in [other, ModifiersState::ALT, ModifiersState::SHIFT] {
            assert!(!number_key_held(paste | extra));
        }
        let typed = Key::Character("&".into());
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::Digit1), &typed), Some(1));
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::Digit9), &typed), Some(9));
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::Digit0), &typed), None);
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::KeyA), &typed), None);
        // The number pad, but not as End, arrows and so on (Num Lock off).
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::Numpad1), &typed), Some(1));
        let end = Key::Named(slint::winit_030::winit::keyboard::NamedKey::End);
        assert_eq!(number_key(PhysicalKey::Code(KeyCode::Numpad1), &end), None);
    }

    #[test]
    fn a_held_number_pastes_once_when_let_go() {
        use ElementState::{Pressed, Released};
        use slint::ComponentHandle;
        use std::{cell::RefCell, rc::Rc};
        crate::keyboard_tests::headless();
        let ui = HistoryWindow::new().unwrap();
        ui.window().set_size(slint::PhysicalSize::new(1400, 354));
        let rows = [10, 20].map(|id| crate::HistoryRow { id, ..Default::default() });
        ui.set_items(slint::ModelRc::new(slint::VecModel::from(rows.to_vec())));
        let pasted = Rc::new(RefCell::new(Vec::new()));
        let sink = pasted.clone();
        ui.on_paste(move |id| sink.borrow_mut().push(id));
        assert!(!number_event(&ui, 2, Pressed, false), "no modifier: a typed digit");
        ui.set_number_keys(true);
        assert!(number_event(&ui, 2, Pressed, false));
        // Held for long, also after Ctrl is let go: nothing is pasted or typed yet.
        assert!(number_event(&ui, 2, Pressed, true));
        ui.set_number_keys(false);
        assert!(number_event(&ui, 2, Pressed, true));
        assert!(pasted.borrow().is_empty());
        // A clip that arrives meanwhile doesn't change which one is pasted.
        ui.set_items(slint::ModelRc::new(slint::VecModel::from(vec![rows[1].clone(), rows[0].clone()])));
        assert!(number_event(&ui, 2, Released, false));
        assert!(!number_event(&ui, 2, Released, false));
        assert_eq!(*pasted.borrow(), [20]);
        // A number without a clip is held too, so it isn't typed; pressed again by a repeat that
        // isn't marked as one (remote desktops), it changes nothing.
        ui.set_number_keys(true);
        assert!(number_event(&ui, 7, Pressed, false));
        ui.set_number_keys(false);
        assert!(number_event(&ui, 7, Pressed, false));
        assert!(number_event(&ui, 7, Released, false));
        assert_eq!(pasted.borrow().len(), 1);
        // Closed or out of focus before the key is let go: no paste.
        ui.set_number_keys(true);
        number_event(&ui, 1, Pressed, false);
        ui.invoke_forget_number();
        assert!(!number_event(&ui, 1, Released, false));
        assert_eq!(pasted.borrow().len(), 1);
        let _ = ui.window();
    }

    #[test]
    fn touchpad_motion_is_proportional() {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        assert_eq!(scroll.advance(pixels(0., -36.), 1., 100, start), Some((0.5, false)));
        // Events in quick succession all count, and a longer swipe passes more clips.
        let next = start + Duration::from_millis(8);
        assert_eq!(scroll.advance(pixels(0., -288.), 1., 100, next), Some((4., false)));
        assert_eq!(scroll.advance(pixels(0., 144.), 2., 100, next), Some((-1., false)));
        assert_eq!(scroll.advance(pixels(0., -36.), 1., 180, next), Some((0.9, false)));
        assert_eq!(scroll.advance(pixels(0., 0.), 1., 100, next), None);
    }

    #[test]
    fn sideways_swipe_ignores_vertical_drift() {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        assert_eq!(scroll.advance(pixels(-72., 10.), 1., 100, start), Some((1., false)));
        let next = start + Duration::from_millis(8);
        assert_eq!(scroll.advance(pixels(-36., 50.), 1., 100, next), Some((0.5, false)));
        assert_eq!(scroll.advance(pixels(-10., -72.), 1., 100, next), Some((1., false)));
    }

    #[test]
    fn wheel_passes_several_clips_per_notch() {
        let start = Instant::now();
        let down = MouseScrollDelta::LineDelta(0., -1.);
        let mut scroll = HistoryScroll::default();
        assert_eq!(scroll.advance(down, 1., 100, start), Some((2., true)));
        // A slow second notch is the same; a fast one goes further, except on macOS, which
        // already reports more lines for it.
        let slow = start + Duration::from_millis(150);
        assert_eq!(scroll.advance(down, 1., 100, slow), Some((2., true)));
        let fast = if cfg!(target_os = "macos") { 2. } else { 4. };
        assert_eq!(
            scroll.advance(down, 1., 100, slow + Duration::from_millis(40)),
            Some((fast, true))
        );
        let spin = MouseScrollDelta::LineDelta(0., 40.);
        assert_eq!(scroll.advance(spin, 1., 100, slow), Some((-8., true)));
    }

    #[test]
    fn high_resolution_wheel_parts_add_up_to_a_notch() {
        let mut scroll = HistoryScroll::default();
        let part = MouseScrollDelta::LineDelta(0., -0.25);
        let expected = if cfg!(target_os = "macos") { 2. } else { 0.5 };
        let start = Instant::now();
        for step in 0..4 {
            let now = start + Duration::from_millis(step * 10);
            assert_eq!(scroll.advance(part, 1., 100, now), Some((expected, true)));
        }
    }

    #[test]
    #[cfg(target_os = "linux")]
    fn fine_wheel_steps_add_up_and_touchpads_stay_touchpads() {
        let start = Instant::now();
        // In 120ths of a notch, one event every 10 ms: one notch, however it is divided.
        for steps in [vec![8; 15], vec![5; 24], vec![8, 24, 40, 48], vec![64, 24, 32], vec![1; 120]] {
            let mut scroll = HistoryScroll::default();
            let mut total = 0.;
            for (index, step) in steps.iter().enumerate() {
                let delta = MouseScrollDelta::LineDelta(0., -(*step as f32) / 120.);
                let (clips, glide) =
                    scroll.advance(delta, 1., 100, start + Duration::from_millis(10 * index as u64)).unwrap();
                assert!(glide, "{steps:?}");
                total += clips;
            }
            assert!((total - 2.).abs() < 0.001, "{steps:?}: {total}");
        }
        // A spin that starts with a step a touchpad could make is a wheel two steps later.
        let mut scroll = HistoryScroll::default();
        let glides: Vec<bool> = [24, 8, 8, 24, 8]
            .into_iter()
            .enumerate()
            .map(|(index, step)| {
                let delta = MouseScrollDelta::LineDelta(0., -(step as f32) / 120.);
                scroll.advance(delta, 1., 100, start + Duration::from_millis(10 * index as u64)).unwrap().1
            })
            .collect();
        assert_eq!(glides, [false, false, true, true, true]);
        // One odd amount within a swipe doesn't make it a wheel.
        let mut scroll = HistoryScroll::default();
        for (index, lines) in [0.31, 8. / 120., 0.29, 0.2].into_iter().enumerate() {
            let now = start + Duration::from_millis(8 * index as u64);
            assert!(!scroll.advance(MouseScrollDelta::LineDelta(0., lines), 1., 100, now).unwrap().1);
        }
        // Every distance a touchpad can report, in 256ths of a pixel, except eighths of a line.
        for part in (1..=256 * 40).filter(|part| part % 320 != 0) {
            let delta = MouseScrollDelta::LineDelta(0., -(part as f32) / 2560.);
            let (_, glide) = HistoryScroll::default().advance(delta, 1., 100, start).unwrap();
            assert!(!glide, "{part}/256 px");
        }
    }

    /// Clips passed by touchpad motion in lines, one event every 8 ms.
    #[cfg(not(target_os = "macos"))]
    fn swipe(events: &[(f32, f32)]) -> f64 {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        let mut total = 0.;
        for (index, (x, y)) in events.iter().enumerate() {
            let now = start + Duration::from_millis(8 * index as u64);
            if let Some((clips, glide)) =
                scroll.advance(MouseScrollDelta::LineDelta(*x, *y), 1., 100, now)
            {
                assert!(!glide);
                total += f64::from(clips);
            }
        }
        total / CLIPS_PER_TOUCHPAD_LINE
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn touchpad_reported_in_lines_is_not_a_wheel() {
        // Neither whole lines in the middle of a swipe nor fast ones count as notches.
        assert!((swipe(&[(0., -0.33), (0., -1.), (0., -2.), (0., -2.47)]) - 5.8).abs() < 0.001);
        #[cfg(target_os = "linux")]
        assert!((CLIPS_PER_TOUCHPAD_LINE * 7.2 - 1.).abs() < 0.001);
    }

    #[test]
    #[cfg(not(target_os = "macos"))]
    fn drift_in_separate_events_is_ignored() {
        let events: Vec<_> = (0..10).flat_map(|_| [(-0.61, 0.), (0., 0.46)]).collect();
        assert!((swipe(&events) - 6.1).abs() < 0.001);
    }

    #[test]
    fn wheel_can_change_axis_at_once() {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        assert_eq!(scroll.advance(MouseScrollDelta::LineDelta(0., -1.), 1., 100, start), Some((2., true)));
        let next = start + Duration::from_millis(120);
        assert_eq!(scroll.advance(MouseScrollDelta::LineDelta(-1., 0.), 1., 100, next), Some((2., true)));
    }
}
