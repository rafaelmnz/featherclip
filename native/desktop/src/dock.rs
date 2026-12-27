//! History window input shared by every desktop platform: wheel and touchpad scrolling of
//! the clip strip (Settings › Appearance › scroll sensitivity) and the click that engages the
//! search field. Placement, sliding and dismissal stay with each platform.
use crate::HistoryWindow;
use slint::winit_030::{
    EventResult,
    winit::event::{ElementState, MouseButton, MouseScrollDelta, WindowEvent},
};
use std::time::{Duration, Instant};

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
            WindowEvent::MouseWheel { delta, .. }
                if open
                    && ui.get_showing_clips()
                    && !ui.get_menu_open()
                    && !ui.get_entry_menu_open()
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
/// Notches closer together than this pass more clips, up to twice as many.
const FAST_NOTCH: Duration = Duration::from_millis(100);
/// The most clips one event may pass, so a very fast spin can still be followed.
const MAX_CLIPS: f64 = 8.;

/// Turns wheel and touchpad motion into a distance along the clip strip.
#[derive(Default)]
struct HistoryScroll {
    last_input: Option<(Instant, f64)>,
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
        let previous = self
            .last_input
            .filter(|(last, _)| now.duration_since(*last) <= Duration::from_millis(180));
        // A gesture keeps its axis unless the other one clearly takes over, so a sideways
        // swipe isn't disturbed by the finger drifting up or down.
        let bias = match previous {
            None => 1.,
            Some(_) if self.sideways => 2.,
            Some(_) => 0.5,
        };
        self.sideways = x.abs() * bias > y.abs();
        let amount = if self.sideways { x } else { y };
        if amount == 0. {
            return None;
        }
        self.last_input = Some((now, amount));
        let sensitivity = f64::from(sensitivity) / 100.;
        if pixels {
            let clips = amount / f64::from(scale) / PIXELS_PER_CLIP * sensitivity;
            return Some((-clips.clamp(-MAX_CLIPS, MAX_CLIPS) as f32, false));
        }
        // macOS reports a slow notch as a tenth of a line and speeds up fast ones itself.
        // Elsewhere less than a line is a touchpad or a free-spinning wheel.
        let (lines, notch) = if cfg!(target_os = "macos") {
            (amount.signum() * amount.abs().max(1.), true)
        } else {
            (amount, amount.abs() >= 1.)
        };
        let boost = match previous {
            Some((last, before)) if notch && !cfg!(target_os = "macos") && before * amount > 0. => {
                let gap = now.duration_since(last).as_secs_f64().max(0.001);
                (FAST_NOTCH.as_secs_f64() / gap).clamp(1., 2.)
            }
            _ => 1.,
        };
        let clips = lines * CLIPS_PER_NOTCH * boost * sensitivity;
        Some((-clips.clamp(-MAX_CLIPS, MAX_CLIPS) as f32, notch))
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
    fn part_of_a_line() {
        let mut scroll = HistoryScroll::default();
        let part = MouseScrollDelta::LineDelta(0., -0.25);
        let expected = if cfg!(target_os = "macos") { (2., true) } else { (0.5, false) };
        assert_eq!(scroll.advance(part, 1., 100, Instant::now()), Some(expected));
    }
}
