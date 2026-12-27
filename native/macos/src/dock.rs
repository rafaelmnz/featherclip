//! The history window on macOS: a borderless, always-on-top panel across the bottom of the
//! screen with the pointer, sliding up from the bottom edge (the window moves; `reveal` stays at 1) (`DESIGN.md` §6).
use crate::appkit;
use objc2::rc::Retained;
use objc2_app_kit::{NSRunningApplication, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect};
use featherclip_desktop::{HistoryWindow, dock::HistoryInput};
use slint::{
    CloseRequestResponse, ComponentHandle, LogicalPosition, LogicalSize, Timer, TimerMode,
    winit_030::{
        EventResult, WinitWindowAccessor,
        winit::{
            event::WindowEvent,
            platform::macos::WindowAttributesExtMacOS,
            window::WindowLevel,
        },
    },
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};

const ANIMATION_DURATION: Duration = Duration::from_millis(190);
/// About one display refresh at 120 Hz.
const FRAME_INTERVAL: Duration = Duration::from_millis(8);

#[derive(Clone, Copy)]
enum WindowRole {
    Main,
    History,
}

#[derive(Default)]
struct State {
    open: bool,
    focused: bool,
    /// When the history last closed because another app (or the menu bar) took the focus.
    lost_focus_at: Option<Instant>,
    after_close: Option<Box<dyn FnOnce()>>,
}

pub struct HistoryDock {
    creating: Rc<Cell<WindowRole>>,
    /// The app that was in front when the history window opened: paste goes there.
    previous: RefCell<Option<Retained<NSRunningApplication>>>,
    state: RefCell<State>,
    timer: Timer,
    /// Where the open window sits (AppKit coordinates), to slide back from.
    shown: Cell<Option<NSRect>>,
    /// The window was just shown (or hidden): start the slide from outside the screen.
    fresh: Cell<bool>,
}

impl HistoryDock {
    /// Chooses the winit backend with the macOS window frames; call before any window exists.
    pub fn new() -> Result<Rc<Self>, slint::PlatformError> {
        let creating = Rc::new(Cell::new(WindowRole::Main));
        let role = creating.clone();
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .with_winit_window_attributes_hook(move |attributes| match role.get() {
                // Traffic lights on the sidebar: no title bar strip (`DESIGN.md` §6).
                WindowRole::Main => attributes
                    .with_titlebar_transparent(true)
                    .with_fullsize_content_view(true)
                    .with_title_hidden(true),
                WindowRole::History => attributes
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_window_level(WindowLevel::AlwaysOnTop)
                    .with_has_shadow(false)
                    .with_transparent(true),
            })
            .select()?;
        Ok(Rc::new(Self {
            creating,
            previous: RefCell::default(),
            state: RefCell::default(),
            timer: Timer::default(),
            shown: Cell::new(None),
            fresh: Cell::new(true),
        }))
    }

    pub fn create_window(&self) -> Result<HistoryWindow, slint::PlatformError> {
        self.creating.set(WindowRole::History);
        let result = HistoryWindow::new();
        if let Ok(ui) = &result {
            // Slint runs the attributes hook when it initializes its adapter.
            let _ = ui.window();
        }
        self.creating.set(WindowRole::Main);
        result
    }

    /// The app to paste into, once.
    pub fn take_previous(&self) -> Option<Retained<NSRunningApplication>> {
        self.previous.take()
    }

    pub fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    /// Whether the history is open or closed a moment ago by losing the focus: a click on
    /// the menu bar icon takes the focus first, and that click is meant to close it.
    pub fn open_or_just_closed(&self) -> bool {
        let state = self.state.borrow();
        state.open || state.lost_focus_at.is_some_and(|at| at.elapsed() < std::time::Duration::from_millis(500))
    }

    pub fn toggle(self: &Rc<Self>, ui: &HistoryWindow, height: f32) -> Result<(), slint::PlatformError> {
        let open = !self.state.borrow().open;
        self.set_open(ui, open, height)
    }

    pub fn dismiss(self: &Rc<Self>, ui: &HistoryWindow) {
        let _ = self.set_open(ui, false, 0.);
    }

    pub fn close_then(self: &Rc<Self>, ui: &HistoryWindow, action: Box<dyn FnOnce()>) {
        if self.state.borrow().open {
            self.state.borrow_mut().after_close = Some(action);
            self.dismiss(ui);
        }
    }

    fn set_open(self: &Rc<Self>, ui: &HistoryWindow, open: bool, height: f32) -> Result<(), slint::PlatformError> {
        let mut state = self.state.borrow_mut();
        crate::debug!("dock set_open {open} (open {}, visible {})", state.open, ui.window().is_visible());
        if open == state.open {
            return Ok(());
        }
        if open {
            state.after_close.take();
        }
        // Showing and focusing the window can deliver window events right away (for example
        // when the history is opened from the menu bar icon), and their handlers read the
        // state: no borrow may be held across it.
        state.open = open;
        if open && !ui.window().is_visible() {
            state.focused = false;
            drop(state);
            let front = NSWorkspace::sharedWorkspace().frontmostApplication();
            if let Some(front) = front.filter(|app| app.processIdentifier() != std::process::id() as i32) {
                self.previous.replace(Some(front));
            }
            self.fresh.set(true);
            let area = appkit::pointer_screen_area();
            let width = area.map_or(920., |area| area.width as f32);
            ui.window().set_size(LogicalSize::new(width, height));
            if let Some(area) = area {
                ui.window().set_position(LogicalPosition::new(
                    area.x as f32,
                    (area.y + area.height) as f32 - height,
                ));
            }
            ui.show()?;
        } else {
            drop(state);
        }
        if !open {
            ui.set_menu_open(false);
            ui.set_entry_menu_open(false);
            ui.set_confirm_open(false);
            ui.invoke_forget_number();
        }
        ui.set_reveal(1.);
        self.timer.stop();
        self.slide(ui, open, 0);
        Ok(())
    }

    /// The window itself slides (moved a step per frame, which does not redraw it) instead
    /// of Slint redrawing a moving card at each frame: a full-width window at Retina scale is
    /// too large to redraw smoothly with the software renderer.
    fn slide(self: &Rc<Self>, ui: &HistoryWindow, open: bool, attempt: u32) {
        let Some(window) = appkit::ns_window(ui.window()) else {
            // Slint creates the native window on a later turn of the event loop: wait for it
            // (with the content in place, so nothing is lost if it never comes).
            if attempt < 50 {
                let dock = Rc::downgrade(self);
                let view = ui.as_weak();
                self.timer.start(TimerMode::SingleShot, Duration::from_millis(4), move || {
                    if let (Some(dock), Some(ui)) = (dock.upgrade(), view.upgrade())
                        && dock.is_open() == open
                    {
                        dock.slide(&ui, open, attempt + 1);
                    }
                });
            }
            return;
        };
        if open {
            appkit::make_panel(ui.window());
        }
        let shown = if open {
            let shown = window.frame();
            self.shown.set(Some(shown));
            shown
        } else {
            self.shown.get().unwrap_or_else(|| window.frame())
        };
        let hidden = appkit::slid_out_frame(shown);
        if open && window.alphaValue() < 0.01 || open && self.fresh.replace(false) {
            window.setFrame_display(hidden.0, false);
            window.setAlphaValue(hidden.1);
        }
        let (frame, alpha) = if open { (shown, 1.) } else { hidden };
        if open {
            ui.window().with_winit_window(|native| native.focus_window());
            ui.invoke_focus_search();
        }
        // Moves the window a step on each tick (moving a window does not redraw it).
        let from = (window.frame(), window.alphaValue());
        let distance = (frame.origin.y - from.0.origin.y).abs() / shown.size.height.max(1.);
        let duration = ANIMATION_DURATION.mul_f64(distance.clamp(0.25, 1.)).max(Duration::from_millis(60));
        let start = Instant::now();
        let dock = Rc::downgrade(self);
        let view = ui.as_weak();
        self.timer.start(TimerMode::Repeated, FRAME_INTERVAL, move || {
            let (Some(dock), Some(ui)) = (dock.upgrade(), view.upgrade()) else {
                return;
            };
            let progress = (start.elapsed().as_secs_f64() / duration.as_secs_f64()).min(1.);
            let eased = if open { 1. - (1. - progress).powi(3) } else { progress.powi(3) };
            let y = from.0.origin.y + (frame.origin.y - from.0.origin.y) * eased;
            window.setFrameOrigin(NSPoint::new(frame.origin.x, y));
            window.setAlphaValue(from.1 + (alpha - from.1) * eased);
            if progress < 1. {
                return;
            }
            dock.timer.stop();
            if open {
                // Ask again once the window has arrived: AppKit can drop a focus request made
                // while the app is still being activated and the window is moving.
                ui.window().with_winit_window(|native| native.focus_window());
                ui.invoke_focus_search();
                return;
            }
            let action = dock.state.borrow_mut().after_close.take();
            let _ = ui.hide();
            dock.fresh.set(true);
            // FeatherClip spends most of its life hidden: release the cards and previews.
            ui.set_items(Default::default());
            ui.invoke_closed();
            appkit::release_when_hidden(ui.as_weak());
            if let Some(action) = action {
                action();
            }
        });
    }

    /// Scrolling, search clicks, and closing on Escape, on the close button or when another
    /// app takes the focus.
    pub fn connect(self: &Rc<Self>, ui: &HistoryWindow) {
        let dock = Rc::downgrade(self);
        let history = ui.as_weak();
        let mut input = HistoryInput::default();
        ui.window().on_winit_window_event(move |window, event| {
            let (Some(dock), Some(ui)) = (dock.upgrade(), history.upgrade()) else {
                return EventResult::Propagate;
            };
            if let Some(result) = input.handle(&ui, window, event, dock.is_open()) {
                return result;
            }
            if let WindowEvent::Focused(focused) = event {
                crate::debug!("dock focused {focused}");
                if !focused {
                    input.reset_scroll();
                }
                let mut state = dock.state.borrow_mut();
                let dismiss = !focused && state.focused && state.open;
                let arrived = *focused && !state.focused && state.open;
                state.focused = *focused;
                if dismiss {
                    state.lost_focus_at = Some(Instant::now());
                }
                drop(state);
                if dismiss {
                    dock.dismiss(&ui);
                }
                if arrived {
                    // The first time the window shows, Slint sets its initial focus after
                    // `focus_search`: put the keyboard on the search field once it has the focus.
                    ui.invoke_focus_search();
                }
            }
            EventResult::Propagate
        });
        let dock = Rc::downgrade(self);
        let view = ui.as_weak();
        let dismiss = move || {
            if let (Some(dock), Some(ui)) = (dock.upgrade(), view.upgrade()) {
                dock.dismiss(&ui);
            }
        };
        ui.on_dismiss(dismiss.clone());
        ui.window().on_close_requested(move || {
            dismiss();
            CloseRequestResponse::KeepWindowShown
        });
    }
}
