//! The history window on Windows: a borderless, always-on-top window across the bottom of
//! the work area (above the taskbar) of the monitor with the pointer, sliding up from the
//! taskbar (the window moves; `reveal` stays at 1) (`DESIGN.md` §6).
use crate::win;
use featherclip_desktop::{HistoryWindow, dock::HistoryInput};
use slint::{
    CloseRequestResponse, ComponentHandle, PhysicalPosition, PhysicalSize, Timer, TimerMode,
    winit_030::{
        CustomApplicationHandler, EventResult, WinitWindowAccessor,
        winit::{
            event::{StartCause, WindowEvent},
            event_loop::{ActiveEventLoop, DeviceEvents},
            platform::windows::{CornerPreference, WindowAttributesExtWindows},
            window::WindowLevel,
        },
    },
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Gdi::{CombineRgn, CreateRectRgn, CreateRoundRectRgn, DeleteObject, RGN_AND, SetWindowRgn},
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        WindowsAndMessaging::{
            GetForegroundWindow, GetWindowThreadProcessId, HWND_TOPMOST, SWP_NOACTIVATE, SetWindowPos,
        },
    },
};

const ANIMATION_DURATION: Duration = Duration::from_millis(190);
const FRAME_INTERVAL: Duration = Duration::from_millis(8);
/// The history card's top corners (logical pixels, as in `featherclip.slint`).
const CORNER_RADIUS: f32 = 28.;

#[derive(Clone, Copy)]
enum WindowRole {
    Main,
    History,
}

#[derive(Default)]
struct State {
    open: bool,
    focused: bool,
    /// When the history last closed because another app (or the tray) took the focus.
    lost_focus_at: Option<Instant>,
    after_close: Option<Box<dyn FnOnce()>>,
}

#[derive(Clone, Copy)]
struct Placement {
    work: RECT,
    width: i32,
    height: i32,
    radius: i32,
}

pub struct HistoryDock {
    creating: Rc<Cell<WindowRole>>,
    /// The window that was in front when the history opened: paste goes there.
    previous: Cell<Option<isize>>,
    state: RefCell<State>,
    timer: Timer,
    /// While open: closes the history when another app comes to the front (a click outside,
    /// the taskbar, Alt+Tab), and asks for the focus again until Windows grants it.
    watch: Timer,
    placement: Cell<Option<Placement>>,
}

impl HistoryDock {
    /// Chooses the winit backend; call before any window exists.
    pub fn new() -> Result<Rc<Self>, slint::PlatformError> {
        let creating = Rc::new(Cell::new(WindowRole::Main));
        let role = creating.clone();
        slint::BackendSelector::new()
            .backend_name("winit".into())
            .with_winit_window_attributes_hook(move |attributes| match role.get() {
                WindowRole::Main => attributes,
                WindowRole::History => attributes
                    .with_decorations(false)
                    .with_resizable(false)
                    .with_window_level(WindowLevel::AlwaysOnTop)
                    .with_skip_taskbar(true)
                    .with_undecorated_shadow(false)
                    .with_corner_preference(CornerPreference::DoNotRound)
                    .with_visible(false),
            })
            .with_winit_custom_application_handler(NoRawInput)
            .select()?;
        Ok(Rc::new(Self {
            creating,
            previous: Cell::new(None),
            state: RefCell::default(),
            timer: Timer::default(),
            watch: Timer::default(),
            placement: Cell::new(None),
        }))
    }

    pub fn create_window(&self) -> Result<HistoryWindow, slint::PlatformError> {
        self.creating.set(WindowRole::History);
        let result = HistoryWindow::new();
        if let Ok(ui) = &result {
            let _ = ui.window();
        }
        self.creating.set(WindowRole::Main);
        result
    }

    /// The window to paste into, once.
    pub fn take_previous(&self) -> Option<HWND> {
        self.previous.take().map(|window| HWND(window as *mut _))
    }

    pub fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    /// Whether the history is open or closed a moment ago by losing the focus: a click on
    /// the tray icon takes the focus first, and that click is meant to close it.
    pub fn open_or_just_closed(&self) -> bool {
        let state = self.state.borrow();
        state.open || state.lost_focus_at.is_some_and(|at| at.elapsed() < Duration::from_millis(500))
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
        } else {
            action();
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
        state.open = open;
        if open && !ui.window().is_visible() {
            state.focused = false;
            drop(state);
            let front = unsafe { GetForegroundWindow() };
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
            if !front.is_invalid() && process != std::process::id() {
                self.previous.set(Some(front.0 as isize));
            }
            let placement = placement(height);
            self.placement.set(placement);
            if let Some(placement) = placement {
                // Move to the pointer's monitor first, so a change of scale between monitors
                // has happened before the size (in that monitor's pixels) is set. Start below
                // the work area; `slide` brings it up.
                ui.window().set_position(PhysicalPosition::new(placement.work.left, placement.work.bottom));
                ui.window().set_size(PhysicalSize::new(placement.width as u32, placement.height as u32));
            }
            ui.show()?;
            self.start_watch(ui);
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

    /// The window itself slides (moved a step per frame, which does not redraw it), clipped
    /// at the top of the taskbar, instead of Slint redrawing a moving card at each frame.
    fn slide(self: &Rc<Self>, ui: &HistoryWindow, open: bool, attempt: u32) {
        let (Some(window), Some(placement)) = (win::hwnd(ui.window()), self.placement.get()) else {
            // winit creates the native window on a later turn of the event loop: wait for it.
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
        let shown = placement.work.bottom - placement.height;
        let hidden = placement.work.bottom;
        let from = current_top(window).unwrap_or(if open { hidden } else { shown });
        let to = if open { shown } else { hidden };
        if open {
            strip_frame(window);
            move_to(window, placement, from);
            win::force_foreground(window);
            ui.invoke_focus_search();
        }
        let distance = f64::from((to - from).abs()) / f64::from(placement.height.max(1));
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
            let y = from + (f64::from(to - from) * eased).round() as i32;
            move_to(window, placement, y);
            if progress < 1. {
                return;
            }
            dock.timer.stop();
            if open {
                // Ask again once the window has arrived.
                win::force_foreground(window);
                ui.invoke_focus_search();
                return;
            }
            let action = dock.state.borrow_mut().after_close.take();
            dock.watch.stop();
            let _ = ui.hide();
            // FeatherClip spends most of its life hidden: release the cards and previews.
            ui.set_items(Default::default());
            if let Some(action) = action {
                action();
            }
        });
    }

    fn start_watch(self: &Rc<Self>, ui: &HistoryWindow) {
        let dock = Rc::downgrade(self);
        let view = ui.as_weak();
        let opened = Instant::now();
        let mut was_front = false;
        let mut last_ask = opened;
        let previous = self.previous.get();
        self.watch.start(TimerMode::Repeated, Duration::from_millis(100), move || {
            let (Some(dock), Some(ui)) = (dock.upgrade(), view.upgrade()) else { return };
            if !dock.is_open() {
                dock.watch.stop();
                return;
            }
            let Some(window) = win::hwnd(ui.window()) else { return };
            let front = unsafe { GetForegroundWindow() };
            if opened.elapsed() < Duration::from_secs(3) {
                let win_down = unsafe { windows::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState(0x5B) } < 0;
                crate::debug!("watch: front {:?} ours {:?} taskbar {} win down {win_down}", front.0, window.0, win::is_taskbar(front));
            }
            if front == window {
                was_front = true;
                return;
            }
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(front, Some(&mut process)) };
            if process == std::process::id() {
                // FeatherClip's own menus, dialogs and main window.
                return;
            }
            if was_front {
                crate::debug!("dock: another app came to the front");
                dock.state.borrow_mut().lost_focus_at = Some(Instant::now());
                dock.dismiss(&ui);
            } else if previous == Some(front.0 as isize) || win::is_taskbar(front) {
                // Not in front yet: the app it opened over (or the taskbar, which an
                // auto-hiding taskbar brings up at the Win key) still is. Ask again.
                if last_ask.elapsed() > Duration::from_millis(250) && opened.elapsed() < Duration::from_secs(3) {
                    last_ask = Instant::now();
                    win::force_foreground(window);
                    ui.invoke_focus_search();
                }
            } else if opened.elapsed() > Duration::from_millis(300) {
                // Something else took over (the Start menu, another app): don't fight it.
                crate::debug!("dock: something else came to the front before the history");
                dock.state.borrow_mut().lost_focus_at = Some(Instant::now());
                dock.dismiss(&ui);
            }
        });
    }

    /// Scrolling, search clicks, and closing on Escape, on Alt+F4 or when another app takes
    /// the focus.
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
                // A focus change inside the window (its frame being rebuilt) is not a click
                // outside: only close when another window really is in front.
                let front = unsafe { GetForegroundWindow() };
                let still_front = win::hwnd(ui.window()).is_some_and(|ours| ours == front);
                let dismiss = !focused && state.focused && state.open && !still_front;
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

/// winit registers FeatherClip for raw keyboard and mouse input when its event loop starts.
/// While a window of a process with that registration is in front, Windows calls no
/// low-level keyboard hook at all (FeatherClip's own included), so a second Win+V reached the
/// focused history (typing "v" in the search) instead of closing it. Slint reads no raw
/// input (device events), so the registration is dropped as soon as the loop runs.
struct NoRawInput;

impl CustomApplicationHandler for NoRawInput {
    fn new_events(&mut self, event_loop: &ActiveEventLoop, cause: StartCause) -> EventResult {
        if cause == StartCause::Init {
            event_loop.listen_device_events(DeviceEvents::Never);
        }
        EventResult::Propagate
    }
}

/// Size and corner radius of the history window on the monitor with the pointer.
fn placement(height: f32) -> Option<Placement> {
    // The whole monitor: the history covers the taskbar while it is open.
    let work = win::pointer_monitor_area()?;
    let scale = monitor_scale(work);
    Some(Placement {
        work,
        width: work.right - work.left,
        height: (height * scale).round() as i32,
        radius: (CORNER_RADIUS * scale).round() as i32,
    })
}

fn monitor_scale(work: RECT) -> f32 {
    use windows::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint},
    };
    let monitor = unsafe { MonitorFromPoint(POINT { x: work.left + 1, y: work.top + 1 }, MONITOR_DEFAULTTONEAREST) };
    let (mut x, mut y) = (96u32, 96u32);
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) };
    x as f32 / 96.
}

fn current_top(window: HWND) -> Option<i32> {
    let mut rect = RECT::default();
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(window, &mut rect) }.ok()?;
    Some(rect.top)
}

/// Moves the window's top edge to `y` and clips it at the work area's bottom (the taskbar),
/// with the card's rounded top corners.
/// winit keeps the caption and sizing styles on an undecorated window (hiding them through
/// WM_NCCALCSIZE) and puts them back each time it shows the window. With a window region set,
/// Windows then sometimes paints a classic title bar over the history ("FeatherClip Search"
/// across the top, leftovers after a focus change). A subclass keeps those styles off for
/// good and stops the frame from being painted, so nothing changes while the window shows.
fn strip_frame(window: HWND) {
    use windows::Win32::UI::{
        Shell::SetWindowSubclass,
        WindowsAndMessaging::{
            GWL_STYLE, GetWindowLongPtrW, SWP_FRAMECHANGED, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowLongPtrW,
        },
    };
    unsafe {
        // Installing it again for the same window only updates it.
        let _ = SetWindowSubclass(window, Some(frameless), FRAMELESS_ID, 0);
        let style = GetWindowLongPtrW(window, GWL_STYLE);
        let popup = without_frame(style as u32) as isize;
        if popup != style {
            crate::debug!("dock: frame styles {style:#x} -> {popup:#x}");
            SetWindowLongPtrW(window, GWL_STYLE, popup);
            let _ = SetWindowPos(window, None, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

const FRAMELESS_ID: usize = 0x4643;

fn without_frame(style: u32) -> u32 {
    use windows::Win32::UI::WindowsAndMessaging::{WS_CAPTION, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME};
    (style & !(WS_CAPTION | WS_THICKFRAME | WS_SYSMENU | WS_MINIMIZEBOX | WS_MAXIMIZEBOX).0) | WS_POPUP.0
}

unsafe extern "system" fn frameless(
    window: HWND,
    message: u32,
    wparam: windows::Win32::Foundation::WPARAM,
    lparam: windows::Win32::Foundation::LPARAM,
    _id: usize,
    _data: usize,
) -> windows::Win32::Foundation::LRESULT {
    use windows::Win32::{
        Foundation::{LPARAM, LRESULT},
        UI::{
            Shell::DefSubclassProc,
            WindowsAndMessaging::{GWL_STYLE, STYLESTRUCT, WM_NCACTIVATE, WM_NCPAINT, WM_STYLECHANGING},
        },
    };
    unsafe {
        match message {
            // Whoever sets the style (winit at show), the frame bits stay off.
            WM_STYLECHANGING if wparam.0 as i32 == GWL_STYLE.0 => {
                let change = &mut *(lparam.0 as *mut STYLESTRUCT);
                change.styleNew = without_frame(change.styleNew);
                DefSubclassProc(window, message, wparam, lparam)
            }
            // Activation changes repaint the frame; -1 tells Windows not to.
            WM_NCACTIVATE => DefSubclassProc(window, message, wparam, LPARAM(-1)),
            WM_NCPAINT => LRESULT(0),
            _ => DefSubclassProc(window, message, wparam, lparam),
        }
    }
}

fn move_to(window: HWND, placement: Placement, y: i32) {
    let visible = (placement.work.bottom - y).clamp(0, placement.height);
    unsafe {
        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            placement.work.left,
            y,
            placement.width,
            placement.height,
            // The size too: Windows rescales a window that lands on a monitor with another scale.
            SWP_NOACTIVATE,
        );
        let diameter = placement.radius * 2;
        let rounded = CreateRoundRectRgn(0, 0, placement.width + 1, placement.height + diameter, diameter, diameter);
        let clip = CreateRectRgn(0, 0, placement.width, visible);
        CombineRgn(Some(rounded), Some(rounded), Some(clip), RGN_AND);
        let _ = DeleteObject(clip.into());
        // The system owns the region from here on.
        SetWindowRgn(window, Some(rounded), true);
    }
}
