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
                    && !ui.get_confirm_open()
                    && cursor.is_none_or(|(_, y)| {
                        (ui.get_cards_top()..ui.get_cards_bottom()).contains(&(y / window.scale_factor()))
                    }) =>
            {
                if let Some(direction) =
                    self.scroll.step(*delta, window.scale_factor(), ui.get_scroll_sensitivity(), Instant::now())
                {
                    ui.invoke_scroll_history(direction);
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

#[derive(Default)]
struct HistoryScroll {
    accumulated: f64,
    last_input: Option<Instant>,
    last_step: Option<(Instant, i32)>,
}

impl HistoryScroll {
    fn step(
        &mut self,
        delta: MouseScrollDelta,
        scale: f32,
        sensitivity: i32,
        now: Instant,
    ) -> Option<i32> {
        let sensitivity = f64::from(sensitivity) / 100.;
        let (x, y) = match delta {
            MouseScrollDelta::LineDelta(x, y) => (f64::from(x), f64::from(y)),
            MouseScrollDelta::PixelDelta(position) => {
                let pixels_per_clip = 72. * f64::from(scale) / sensitivity;
                (position.x / pixels_per_clip, position.y / pixels_per_clip)
            }
        };
        let amount = if y.abs() >= x.abs() { y } else { x };
        if amount == 0. || !amount.is_finite() {
            return None;
        }
        let direction = if amount < 0. { 1 } else { -1 };
        if self
            .last_input
            .replace(now)
            .is_some_and(|last| now.duration_since(last) > Duration::from_millis(180))
            || self.accumulated * amount < 0.
        {
            self.accumulated = 0.;
        }
        if self.last_step.is_some_and(|(last, previous)| {
            previous == direction
                && now.duration_since(last) < Duration::from_secs_f64(0.06 / sensitivity)
        }) {
            return None;
        }
        self.accumulated += amount;
        if self.accumulated.abs() < 1. {
            return None;
        }
        self.accumulated = 0.;
        self.last_step = Some((now, direction));
        Some(direction)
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
    use crate::{SCROLL_SENSITIVITY_DEFAULT, SCROLL_SENSITIVITY_MAX, SCROLL_SENSITIVITY_MIN};
    use slint::winit_030::winit::dpi::PhysicalPosition as WinitPosition;

    #[test]
    fn history_scroll_steps_once_and_filters_bursts() {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        let down = MouseScrollDelta::LineDelta(0., -3.);
        assert_eq!(scroll.step(down, 1., 100, start), Some(1));
        assert_eq!(
            scroll.step(down, 1., 100, start + Duration::from_millis(12)),
            None
        );
        assert_eq!(
            scroll.step(down, 1., 100, start + Duration::from_millis(75)),
            Some(1)
        );
        let left = MouseScrollDelta::LineDelta(1., 0.);
        assert_eq!(
            scroll.step(left, 1., 100, start + Duration::from_millis(80)),
            Some(-1)
        );
    }

    #[test]
    fn history_scroll_sensitivity_changes_touchpad_distance_and_wheel_repeat() {
        let start = Instant::now();
        let touchpad = MouseScrollDelta::PixelDelta(WinitPosition::new(0., -65.));
        let mut normal = HistoryScroll::default();
        let mut faster = HistoryScroll::default();
        assert_eq!(normal.step(touchpad, 1., 100, start), None);
        assert_eq!(
            faster.step(touchpad, 1., SCROLL_SENSITIVITY_DEFAULT, start),
            Some(1)
        );
        let down = MouseScrollDelta::LineDelta(0., -3.);
        let mut slow = HistoryScroll::default();
        let mut fast = HistoryScroll::default();
        assert_eq!(slow.step(down, 1., SCROLL_SENSITIVITY_MIN, start), Some(1));
        assert_eq!(fast.step(down, 1., SCROLL_SENSITIVITY_MAX, start), Some(1));
        let next = start + Duration::from_millis(50);
        assert_eq!(slow.step(down, 1., SCROLL_SENSITIVITY_MIN, next), None);
        assert_eq!(fast.step(down, 1., SCROLL_SENSITIVITY_MAX, next), Some(1));
    }

    #[test]
    fn history_scroll_accumulates_scaled_pixel_motion() {
        let start = Instant::now();
        let mut scroll = HistoryScroll::default();
        let motion = MouseScrollDelta::PixelDelta(WinitPosition::new(0., -72.));
        assert_eq!(scroll.step(motion, 2., 100, start), None);
        assert_eq!(
            scroll.step(motion, 2., 100, start + Duration::from_millis(200)),
            None
        );
        assert_eq!(
            scroll.step(motion, 2., 100, start + Duration::from_millis(215)),
            Some(1)
        );
    }
}
