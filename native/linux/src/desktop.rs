use crate::{bus, drag, paste_input::PasteTarget};
use slint::{
    CloseRequestResponse, ComponentHandle, Image, LogicalSize, PhysicalPosition, PhysicalSize,
    Timer, TimerMode, Window,
    winit_030::{
        CustomApplicationHandler, EventResult, WinitWindowAccessor,
        winit::{
            event::WindowEvent,
            event_loop::ActiveEventLoop,
            platform::x11::{EventLoopBuilderExtX11, WindowAttributesExtX11, WindowType},
            raw_window_handle::{
                HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle,
            },
            window::{Window as NativeWindow, WindowId},
        },
    },
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    collections::HashSet,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{
        Event,
        randr::ConnectionExt as _,
        xinput::{self, ConnectionExt as _},
        xproto::{
            AtomEnum, BUTTON_PRESS_EVENT, BUTTON_RELEASE_EVENT, ConfigureWindowAux,
            ConnectionExt as _, InputFocus, KeyButMask, StackMode, Window as X11Window,
        },
        xtest::ConnectionExt as _,
    },
    rust_connection::RustConnection,
};

const ANIMATION_DURATION: Duration = Duration::from_millis(190);
const FRAME_INTERVAL: Duration = Duration::from_millis(16);
// Outside-click detection does not need frame-rate polling; 50 ms is not noticeable.
const CLICK_POLL_INTERVAL: Duration = Duration::from_millis(50);
const BUS_NAME: &str = "io.github.featherclip.Native";
const BUS_PATH: &str = "/io/github/featherclip/Native";

#[derive(Default)]
struct X11Cursor {
    initialized: HashSet<WindowId>,
}

impl CustomApplicationHandler for X11Cursor {
    fn window_event(
        &mut self,
        _event_loop: &ActiveEventLoop,
        id: WindowId,
        window: Option<&NativeWindow>,
        _slint_window: Option<&Window>,
        event: &WindowEvent,
    ) -> EventResult {
        if matches!(event, WindowEvent::Destroyed) {
            self.initialized.remove(&id);
        } else if let Some(window) = window
            && self.initialized.insert(id)
        {
            // A new X11 window inherits its parent's cursor. Winit only sets the
            // default cursor after the named icon changes. Apply the selected icon
            // now so the first hover uses the desktop cursor as well.
            window.set_cursor_visible(false);
            window.set_cursor_visible(true);
        }
        EventResult::Propagate
    }
}

#[derive(Clone, Copy)]
struct Dock {
    x: i32,
    bottom: i32,
    width: u32,
    height: u32,
}

impl Dock {
    fn position(self, reveal: f32) -> PhysicalPosition {
        PhysicalPosition::new(
            self.x,
            self.bottom - (self.height as f32 * reveal).round() as i32,
        )
    }
}

#[derive(Clone, Copy)]
struct MonitorBounds {
    x: i32,
    bottom: i32,
    width: u32,
    height: u32,
}

impl MonitorBounds {
    /// The history window docked to the bottom edge. With fractional scaling (1.5 on the
    /// Book4 Edge) a window whose top or height is not a whole number of logical pixels is
    /// rounded by the compositor and can end a pixel above the screen edge, showing the
    /// desktop below it. Sizes are therefore whole logical pixels, and the window reaches a
    /// little past the bottom edge (its panel is taller than the window anyway).
    fn dock(self, scale: f32, height: f32) -> Dock {
        let overlap = snap_to_logical((scale.ceil() as u32).max(1), scale);
        let visible = snap_to_logical(((height * scale).round() as u32).clamp(1, self.height), scale);
        Dock {
            x: self.x,
            bottom: self.bottom + overlap as i32,
            width: self.width,
            height: visible + overlap,
        }
    }
}

/// The smallest size of at least `pixels` that is a whole number of logical pixels.
fn snap_to_logical(pixels: u32, scale: f32) -> u32 {
    if scale <= 0. {
        return pixels;
    }
    (pixels..pixels + 8)
        .find(|candidate| {
            let logical = *candidate as f32 / scale;
            (logical - logical.round()).abs() < 0.01
        })
        .unwrap_or(pixels)
}

pub fn focus_x11_drop(drop: drag::X11Drop) -> crate::history::Result<X11Focus> {
    let desktop = X11Desktop::connect().ok_or("The X11 display is unavailable")?;
    let connection = &desktop.connection;
    let root = desktop.root;
    let pointer = connection.query_pointer(root)?.reply()?;
    let position = (i32::from(pointer.root_x), i32::from(pointer.root_y));
    if !pointer.same_screen
        || pointer.child != drop.window
        || position.0.abs_diff(drop.point.0) > 3
        || position.1.abs_diff(drop.point.1) > 3
        || u16::from(pointer.mask) & u16::from(KeyButMask::BUTTON1) != 0
    {
        return Err("The drop destination changed before it could be focused".into());
    }

    let window_type = connection
        .intern_atom(false, b"_NET_WM_WINDOW_TYPE")?
        .reply()?
        .atom;
    let desktop_type = connection
        .intern_atom(false, b"_NET_WM_WINDOW_TYPE_DESKTOP")?
        .reply()?
        .atom;
    let dock_type = connection
        .intern_atom(false, b"_NET_WM_WINDOW_TYPE_DOCK")?
        .reply()?
        .atom;
    if connection
        .get_property(false, drop.window, window_type, AtomEnum::ATOM, 0, 8)?
        .reply()?
        .value32()
        .is_some_and(|mut types| types.any(|kind| kind == desktop_type || kind == dock_type))
    {
        return Err("This area cannot receive pasted content".into());
    }

    let down = connection.xtest_fake_input(BUTTON_PRESS_EVENT, 1, 0, root, 0, 0, 0)?;
    let up = connection.xtest_fake_input(BUTTON_RELEASE_EVENT, 1, 0, root, 0, 0, 0)?;
    connection.flush()?;
    down.check()?;
    up.check()?;
    let deadline = Instant::now() + Duration::from_millis(250);
    loop {
        if let Some(target) = desktop
            .paste_target()
            .filter(|target| target.window == drop.window)
        {
            return Ok(target);
        }
        if Instant::now() >= deadline {
            return Err("The drop destination did not receive focus".into());
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

struct X11Desktop {
    connection: RustConnection,
    root: X11Window,
    width: u16,
    height: u16,
}

#[derive(Clone, Copy)]
pub struct X11Focus {
    input: X11Window,
    pub window: X11Window,
    pub terminal: bool,
}

pub fn top_level(
    connection: &impl Connection,
    root: X11Window,
    mut window: X11Window,
) -> Option<X11Window> {
    while window > 1 && window != root {
        let tree = connection.query_tree(window).ok()?.reply().ok()?;
        if tree.parent == root {
            return Some(window);
        }
        window = tree.parent;
    }
    None
}

impl X11Desktop {
    fn connect() -> Option<Self> {
        let (connection, index) = x11rb::connect(None).ok()?;
        if let Ok(version) = connection.xinput_xi_query_version(2, 0) {
            let _ = version.reply();
        }
        let root = &connection.setup().roots[index];
        Some(Self {
            root: root.root,
            width: root.width_in_pixels,
            height: root.height_in_pixels,
            connection,
        })
    }

    fn monitor(&self, target: Option<&PasteTarget>, stage: Option<[i32; 4]>) -> MonitorBounds {
        let dimensions = self
            .connection
            .get_geometry(self.root)
            .ok()
            .and_then(|query| query.reply().ok())
            .map(|reply| (reply.width, reply.height))
            .unwrap_or((self.width, self.height));
        let point = match target {
            Some(PasteTarget::X11(focus)) => self.window_center(focus.window),
            _ => stage.and_then(|[x, y, width, height]| {
                (width > 0 && height > 0).then(|| {
                    (
                        x * i32::from(dimensions.0) / width,
                        y * i32::from(dimensions.1) / height,
                    )
                })
            }),
        };
        let point = point.or_else(|| {
            self.connection
                .query_pointer(self.root)
                .ok()
                .and_then(|query| query.reply().ok())
                .map(|p| (i32::from(p.root_x), i32::from(p.root_y)))
        });
        let monitors = self
            .connection
            .randr_get_monitors(self.root, true)
            .ok()
            .and_then(|query| query.reply().ok());
        let monitor = monitors.as_ref().and_then(|reply| {
            let active = || {
                reply
                    .monitors
                    .iter()
                    .filter(|m| m.width > 0 && m.height > 0)
            };
            active()
                .find(|m| {
                    point.is_some_and(|(x, y)| {
                        let (left, top) = (i32::from(m.x), i32::from(m.y));
                        x >= left
                            && x < left + i32::from(m.width)
                            && y >= top
                            && y < top + i32::from(m.height)
                    })
                })
                .or_else(|| active().find(|m| m.primary))
                .or_else(|| active().next())
        });
        let (x, y, width, height) = monitor.map(|m| (m.x, m.y, m.width, m.height)).unwrap_or((
            0,
            0,
            dimensions.0,
            dimensions.1,
        ));
        MonitorBounds {
            x: i32::from(x),
            bottom: i32::from(y) + i32::from(height),
            width: u32::from(width),
            height: u32::from(height).max(1),
        }
    }

    fn window_center(&self, window: X11Window) -> Option<(i32, i32)> {
        let area = self.connection.get_geometry(window).ok()?.reply().ok()?;
        let position = self
            .connection
            .translate_coordinates(window, self.root, 0, 0)
            .ok()?
            .reply()
            .ok()?;
        position.same_screen.then(|| {
            (
                i32::from(position.dst_x) + i32::from(area.width) / 2,
                i32::from(position.dst_y) + i32::from(area.height) / 2,
            )
        })
    }

    fn watch_clicks(&self, enabled: bool) {
        let mask = if enabled {
            xinput::XIEventMask::RAW_BUTTON_PRESS
        } else {
            xinput::XIEventMask::from(0u32)
        };
        // XIAllMasterDevices, so the original pointer event still reaches its target.
        if let Ok(cookie) = self.connection.xinput_xi_select_events(
            self.root,
            &[xinput::EventMask {
                deviceid: 1,
                mask: vec![mask],
            }],
        ) {
            let _ = cookie.check();
        }
    }

    fn outside_click(&self, window: &Window) -> bool {
        let mut clicked = false;
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            clicked |= matches!(event, Event::XinputRawButtonPress(ref event) if event.detail <= 3);
        }
        if !clicked {
            return false;
        }
        let pointer = self
            .connection
            .query_pointer(self.root)
            .ok()
            .and_then(|cookie| cookie.reply().ok());
        let pos = window.position();
        let size = window.size();
        pointer.is_some_and(|p| {
            let x = i32::from(p.root_x) - pos.x;
            let y = i32::from(p.root_y) - pos.y;
            x < 0 || y < 0 || x >= size.width as i32 || y >= size.height as i32
        })
    }

    fn focus(&self) -> Option<X11Window> {
        self.connection
            .get_input_focus()
            .ok()?
            .reply()
            .ok()
            .map(|reply| reply.focus)
    }

    fn paste_target(&self) -> Option<X11Focus> {
        let input = self.focus()?;
        let window = top_level(&self.connection, self.root, input)?;
        if std::env::var_os("WAYLAND_DISPLAY").is_some() {
            // Mutter gives XWayland an off-screen override-redirect focus window
            // while a native Wayland surface has focus.
            let attributes = self
                .connection
                .get_window_attributes(window)
                .ok()?
                .reply()
                .ok()?;
            if attributes.override_redirect {
                return None;
            }
        }
        Some(X11Focus {
            input,
            window,
            terminal: self.is_terminal(input, window).unwrap_or(false),
        })
    }

    fn is_terminal(&self, mut input: X11Window, window: X11Window) -> Option<bool> {
        loop {
            let classes = self
                .connection
                .get_property(false, input, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 256)
                .ok()?
                .reply()
                .ok()?;
            if classes
                .value
                .split(|byte| *byte == 0)
                .any(|class| std::str::from_utf8(class).is_ok_and(crate::paste_input::is_terminal))
            {
                return Some(true);
            }
            if input == window {
                return Some(false);
            }
            input = self.connection.query_tree(input).ok()?.reply().ok()?.parent;
            if input <= 1 || input == self.root {
                return Some(false);
            }
        }
    }

    fn set_focus(&self, id: X11Window) {
        if let Ok(cookie) = self
            .connection
            .set_input_focus(InputFocus::PARENT, id, CURRENT_TIME)
        {
            let _ = cookie.check();
        }
    }

    fn raise(&self, id: X11Window) {
        if let Ok(cookie) = self
            .connection
            .configure_window(id, &ConfigureWindowAux::new().stack_mode(StackMode::ABOVE))
        {
            let _ = cookie.check();
        }
    }
}

pub struct HistoryDock {
    desktop: Option<X11Desktop>,
    session: OnceCell<bus::Connection>,
    creating: Rc<Cell<WindowRole>>,
    state: RefCell<SlideState>,
    timer: Timer,
    clicks: Timer,
    drag_timer: Timer,
}

type AfterClose = Box<dyn FnOnce(Option<PasteTarget>)>;

#[derive(Default)]
struct SlideState {
    open: bool,
    reveal: f32,
    dock: Option<Dock>,
    paste_target: Option<PasteTarget>,
    previous_x11_focus: Option<X11Focus>,
    monitor: Option<MonitorBounds>,
    height: f32,
    focused: bool,
    drag: Option<DragSession>,
    after_close: Option<AfterClose>,
    /// The GNOME Shell integration slides the dock: the window stays at its final place.
    shell_slide: bool,
}

#[derive(Clone, Copy)]
enum WindowRole {
    Normal,
    History,
    DragPreview,
}

struct DragSession {
    preview: crate::DragPreview,
    full_size: PhysicalSize,
    grab_fraction: [f32; 2],
    exit_started: Option<Instant>,
    ready: bool,
    point: Option<(i32, i32)>,
    history: slint::Weak<crate::HistoryWindow>,
    cancelled: Arc<AtomicBool>,
}

impl HistoryDock {
    pub fn new() -> Result<Rc<Self>, slint::PlatformError> {
        let desktop = X11Desktop::connect();
        let creating = Rc::new(Cell::new(WindowRole::Normal));
        let placement = creating.clone();
        let mut backend = slint::BackendSelector::new().backend_name("winit".into());
        if desktop.is_some() {
            // GNOME's regular Wayland windows cannot be positioned by clients.
            // Use its XWayland desktop for the movable windows and dock geometry.
            let mut builder = slint::winit_030::winit::event_loop::EventLoop::<
                slint::winit_030::SlintEvent,
            >::with_user_event();
            builder.with_x11();
            backend = backend.with_winit_event_loop_builder(builder);
            backend = backend.with_winit_custom_application_handler(X11Cursor::default());
        }
        backend
            .with_winit_window_attributes_hook(move |attrs| match placement.get() {
                WindowRole::History => attrs
                    .with_name("FeatherClipHistory", "featherclip-history")
                    .with_override_redirect(true)
                    .with_x11_window_type(vec![WindowType::PopupMenu]),
                WindowRole::DragPreview => attrs
                    .with_name("FeatherClipDragPreview", "featherclip-drag-preview")
                    .with_override_redirect(true)
                    .with_active(false)
                    .with_x11_window_type(vec![WindowType::Tooltip]),
                WindowRole::Normal => attrs,
            })
            .select()?;
        Ok(Rc::new(Self {
            desktop,
            session: OnceCell::new(),
            creating,
            state: RefCell::default(),
            timer: Timer::default(),
            clicks: Timer::default(),
            drag_timer: Timer::default(),
        }))
    }

    pub fn connect_session(&self, connection: &bus::Connection) {
        if std::env::var_os("WAYLAND_DISPLAY").is_some() && crate::gnome::is_session() {
            let _ = self.session.set(connection.clone());
        }
    }

    pub fn create_window(&self) -> Result<crate::HistoryWindow, slint::PlatformError> {
        if self.desktop.is_some() {
            self.creating.set(WindowRole::History);
        }
        let result = crate::HistoryWindow::new();
        if let Ok(ui) = &result {
            // Slint runs the attributes hook when it initializes its adapter.
            let _ = ui.window();
        }
        self.creating.set(WindowRole::Normal);
        result
    }

    pub fn toggle(
        self: &Rc<Self>,
        ui: &crate::HistoryWindow,
        height: f32,
    ) -> Result<(), slint::PlatformError> {
        self.cancel_drag();
        let open = !self.state.borrow().open;
        if open && !ui.window().is_visible() {
            self.state.borrow_mut().height = height;
        }
        self.set_open(ui, open)
    }

    pub fn is_open(&self) -> bool {
        self.state.borrow().open
    }

    pub fn dismiss(self: &Rc<Self>, ui: &crate::HistoryWindow) {
        self.cancel_drag();
        let _ = self.set_open(ui, false);
    }

    pub fn close_then(
        self: &Rc<Self>,
        ui: &crate::HistoryWindow,
        action: impl FnOnce(Option<PasteTarget>) + 'static,
    ) {
        if self.state.borrow().open {
            self.state.borrow_mut().after_close = Some(Box::new(action));
            self.dismiss(ui);
        }
    }

    pub fn can_begin_drag(&self) -> bool {
        let state = self.state.borrow();
        state.open && state.drag.is_none()
    }

    pub fn begin_drag(
        self: &Rc<Self>,
        ui: &crate::HistoryWindow,
        geometry: crate::DragGeometry,
    ) -> crate::history::Result<(drag::Origin, Arc<AtomicBool>)> {
        let source = window_id(ui.window()).ok_or("Dragging requires X11 or XWayland")?;
        let bounds = drag::Area::new(ui.window().position(), ui.window().size());
        let (pixels, grab_fraction) = featherclip_desktop::dock::card_snapshot(ui.window(), geometry)?;
        let full_size = PhysicalSize::new(pixels.width(), pixels.height());

        self.creating.set(WindowRole::DragPreview);
        let preview = crate::DragPreview::new().inspect(|preview| {
            let _ = preview.window();
        });
        self.creating.set(WindowRole::Normal);
        let preview = preview?;
        preview.set_card(Image::from_rgba8(pixels));
        preview.window().set_size(full_size);
        let cancelled = Arc::new(AtomicBool::new(false));
        let pending = cancelled.clone();
        let dock = Rc::downgrade(self);
        let history = ui.as_weak();
        let preview_ref = preview.as_weak();
        slint::spawn_local(async move {
            let Some(preview) = preview_ref.upgrade() else {
                return;
            };
            // The X11 window is created on the next event-loop iteration.
            // Leave it hidden until its input region has been cleared.
            let pass_through = preview
                .window()
                .winit_window()
                .await
                .is_ok_and(|window| window.set_cursor_hittest(false).is_ok());
            let Some(dock) = dock.upgrade() else { return };
            let mut state = dock.state.borrow_mut();
            let Some(session) = state
                .drag
                .as_mut()
                .filter(|session| Arc::ptr_eq(&session.cancelled, &pending))
            else {
                return;
            };
            session.ready = pass_through;
            if !pass_through || (session.point.is_some() && preview.show().is_err()) {
                drop(state);
                dock.cancel_drag();
                if let Some(history) = history.upgrade() {
                    history.set_notice("Could not show the click-through drag preview".into());
                }
            }
        })?;

        self.state.borrow_mut().drag = Some(DragSession {
            preview,
            full_size,
            grab_fraction,
            exit_started: None,
            ready: false,
            point: None,
            history: ui.as_weak(),
            cancelled: cancelled.clone(),
        });
        ui.set_dragging(true);
        Ok((
            drag::Origin {
                source,
                dock: bounds,
                gnome: self.session.get().cloned(),
            },
            cancelled,
        ))
    }

    pub fn drag_motion(self: &Rc<Self>, ui: &crate::HistoryWindow, x: i32, y: i32, outside: bool) {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.drag.as_mut() else {
            return;
        };
        let first_exit = outside && session.exit_started.is_none();
        session.point = Some((x, y));
        if first_exit {
            session.exit_started = Some(Instant::now());
            // Return keyboard focus to the previous X11 window while the dock slides away.
            if let (Some(previous), Some(desktop), Some(id)) = (
                state.previous_x11_focus.take(),
                &self.desktop,
                window_id(ui.window()),
            ) && std::env::var_os("WAYLAND_DISPLAY").is_none()
                && previous.input != id
                && desktop.focus() == Some(id)
            {
                desktop.set_focus(previous.input);
            }
        }
        drop(state);
        if first_exit {
            release_pointer_grab(ui.window());
            let _ = self.set_open(ui, false);
            let dock = Rc::downgrade(self);
            self.drag_timer
                .start(TimerMode::Repeated, FRAME_INTERVAL, move || {
                    if let Some(dock) = dock.upgrade()
                        && !dock.render_drag_preview()
                    {
                        dock.drag_timer.stop();
                    }
                });
        }
        self.render_drag_preview();
    }

    fn render_drag_preview(&self) -> bool {
        let mut state = self.state.borrow_mut();
        let Some(session) = state.drag.as_mut() else {
            return false;
        };
        let Some(point) = session.point else {
            return false;
        };
        let progress = session.exit_started.map_or(0., |start| {
            (start.elapsed().as_secs_f32() / ANIMATION_DURATION.as_secs_f32()).min(1.)
        });
        let eased = 1. - (1. - progress).powi(3);
        let scale = 1. - 0.25 * eased;
        let size = PhysicalSize::new(
            (session.full_size.width as f32 * scale).round().max(1.) as u32,
            (session.full_size.height as f32 * scale).round().max(1.) as u32,
        );
        let window = session.preview.window();
        if window.size() != size {
            window.set_size(size);
        }
        session.preview.set_card_opacity(0.76 - 0.20 * eased);
        window.set_position(drag_preview_position(point, size, session.grab_fraction));
        if session.ready && !window.is_visible() && session.preview.show().is_err() {
            drop(state);
            self.cancel_drag();
            return false;
        }
        session.exit_started.is_some() && progress < 1.
    }

    pub fn finish_drag(&self) {
        self.end_drag(false);
    }

    pub fn cancel_drag(&self) {
        self.end_drag(true);
    }

    fn end_drag(&self, cancel: bool) {
        self.drag_timer.stop();
        if let Some(session) = self.state.borrow_mut().drag.take() {
            if cancel {
                session.cancelled.store(true, Ordering::Relaxed);
            }
            if let Some(history) = session.history.upgrade() {
                history.set_dragging(false);
            }
            let _ = session.preview.hide();
        }
    }

    fn set_open(
        self: &Rc<Self>,
        ui: &crate::HistoryWindow,
        open: bool,
    ) -> Result<(), slint::PlatformError> {
        let mut state = self.state.borrow_mut();
        if open == state.open {
            return Ok(());
        }
        if open {
            state.after_close.take();
        }
        if open && !ui.window().is_visible() {
            let x11_focus = self.desktop.as_ref().and_then(X11Desktop::paste_target);
            let (target, stage) = match self.session.get().and_then(crate::gnome::capture_focus) {
                Some((focus, point)) => (Some(PasteTarget::Gnome(focus)), Some(point)),
                None => (x11_focus.map(PasteTarget::X11), None),
            };
            state.monitor = self
                .desktop
                .as_ref()
                .map(|desktop| desktop.monitor(target.as_ref(), stage));
            state.dock = None;
            state.shell_slide = false;
            state.focused = false;
            state.paste_target = target;
            state.previous_x11_focus = x11_focus;
            ui.set_reveal(0.);
            if let Some(monitor) = state.monitor {
                let dock = monitor.dock(ui.window().scale_factor(), state.height);
                ui.window()
                    .set_size(PhysicalSize::new(dock.width, dock.height));
                ui.window().set_position(dock.position(0.));
            } else {
                ui.window().set_size(LogicalSize::new(920., state.height));
            }
            ui.show()?;
            ui.invoke_focus_search();
        }
        if !open {
            self.clicks.stop();
            if let Some(desktop) = &self.desktop {
                desktop.watch_clicks(false);
            }
            ui.set_menu_open(false);
            ui.set_entry_menu_open(false);
            ui.set_confirm_open(false);
            ui.invoke_forget_number();
        }
        state.open = open;
        let from = state.reveal;
        let to = if open { 1. } else { 0. };
        let duration = ANIMATION_DURATION.mul_f32((to - from).abs().max(0.10));
        let start = Cell::new(Instant::now());
        // Turned around while the Shell slides it: the Shell carries on from where it is.
        if state.shell_slide && let Some(dock) = state.dock {
            let slid = self.session.get().is_some_and(|session| crate::gnome::slide_dock(session, open, duration));
            if !slid {
                state.shell_slide = false;
                ui.window().set_position(dock.position(from));
            }
        }
        drop(state);
        let animation = Rc::downgrade(self);
        let view = ui.as_weak();
        self.timer
            .start(TimerMode::Repeated, FRAME_INTERVAL, move || {
                let (Some(animation), Some(ui)) = (animation.upgrade(), view.upgrade()) else {
                    return;
                };
                let mut state = animation.state.borrow_mut();
                if open && let (Some(monitor), Some(desktop)) = (state.monitor, &animation.desktop)
                {
                    let Some(id) = window_id(ui.window()) else {
                        return;
                    };
                    let dock = monitor.dock(ui.window().scale_factor(), state.height);
                    let size = PhysicalSize::new(dock.width, dock.height);
                    if ui.window().size() != size {
                        ui.window().set_size(size);
                    }
                    // Smooth at any refresh rate: the Shell slides the window's picture, so
                    // the window goes straight to its final place (asked first, so the Shell
                    // already holds it below the screen edge when the move lands).
                    state.shell_slide = from == 0.
                        && animation
                            .session
                            .get()
                            .is_some_and(|session| crate::gnome::slide_dock(session, true, duration));
                    ui.window().set_position(dock.position(if state.shell_slide { 1. } else { from }));
                    ui.set_reveal(1.);
                    desktop.raise(id);
                    desktop.set_focus(id);
                    state.monitor = None;
                    state.dock = Some(dock);
                    start.set(Instant::now());
                }
                let progress =
                    (start.get().elapsed().as_secs_f32() / duration.as_secs_f32()).min(1.);
                let eased = if open {
                    1. - (1. - progress).powi(3)
                } else {
                    progress.powi(3)
                };
                let reveal = from + (to - from) * eased;
                state.reveal = reveal;
                if state.shell_slide {
                    // The Shell moves the picture; the window stays put.
                } else if let Some(dock) = state.dock {
                    ui.window().set_position(dock.position(reveal));
                } else {
                    ui.set_reveal(reveal);
                }
                if progress < 1. {
                    return;
                }
                animation.timer.stop();
                if open {
                    if let (Some(desktop), Some(id)) = (&animation.desktop, window_id(ui.window()))
                    {
                        desktop.set_focus(id);
                        state.focused |= desktop.focus() == Some(id);
                    }
                    animation.track_clicks(&ui);
                } else {
                    let target = state.paste_target.take();
                    if let (Some(desktop), Some(previous), Some(id)) = (
                        &animation.desktop,
                        state.previous_x11_focus.take(),
                        window_id(ui.window()),
                    ) && previous.input != id
                        && desktop.focus() == Some(id)
                    {
                        desktop.set_focus(previous.input);
                    }
                    let action = state.after_close.take();
                    drop(state);
                    let _ = ui.hide();
                    // FeatherClip spends most of its life hidden in the background.
                    // Release the card models and their decoded preview images.
                    ui.set_items(Default::default());
                    if let Some(action) = action {
                        action(target);
                    }
                }
            });
        Ok(())
    }

    fn track_clicks(self: &Rc<Self>, ui: &crate::HistoryWindow) {
        let Some(desktop) = &self.desktop else {
            return;
        };
        desktop.watch_clicks(true);
        let animation = Rc::downgrade(self);
        let view = ui.as_weak();
        self.clicks
            .start(TimerMode::Repeated, CLICK_POLL_INTERVAL, move || {
                if let (Some(animation), Some(ui)) = (animation.upgrade(), view.upgrade())
                    && let Some(desktop) = &animation.desktop
                    && desktop.outside_click(ui.window())
                    && animation.state.borrow().drag.is_none()
                {
                    animation.dismiss(&ui);
                }
            });
    }

    pub fn connect_dismiss(self: &Rc<Self>, ui: &crate::HistoryWindow) {
        let dock = Rc::downgrade(self);
        let history = ui.as_weak();
        let mut input = featherclip_desktop::dock::HistoryInput::default();
        ui.window().on_winit_window_event(move |window, event| {
            let (Some(dock), Some(ui)) = (dock.upgrade(), history.upgrade()) else {
                return EventResult::Propagate;
            };
            if let Some(result) = input.handle(&ui, window, event, dock.is_open()) {
                return result;
            }
            if let WindowEvent::Focused(focused) = event {
                // An X11 shortcut grab sends a focus event without changing input focus.
                if !focused
                    && let (Some(id), Some(desktop)) = (window_id(window), &dock.desktop)
                    && desktop.focus() == Some(id)
                {
                    return EventResult::Propagate;
                }
                if !focused {
                    input.reset_scroll();
                }
                let mut state = dock.state.borrow_mut();
                let dismiss = !focused && state.focused && state.open && state.drag.is_none();
                state.focused = *focused;
                drop(state);
                if dismiss {
                    dock.dismiss(&ui);
                }
            }
            EventResult::Propagate
        });

        let animation = Rc::downgrade(self);
        let view = ui.as_weak();
        let dismiss = move || {
            if let (Some(animation), Some(ui)) = (animation.upgrade(), view.upgrade()) {
                animation.dismiss(&ui);
            }
        };
        ui.on_dismiss(dismiss.clone());
        ui.window().on_close_requested(move || {
            dismiss();
            CloseRequestResponse::KeepWindowShown
        });
    }
}

fn drag_preview_position(
    (x, y): (i32, i32),
    size: PhysicalSize,
    [grab_x, grab_y]: [f32; 2],
) -> PhysicalPosition {
    // Permit negative or off-screen window coordinates to keep the grab point under the cursor.
    PhysicalPosition::new(
        x - (grab_x * size.width as f32).round() as i32,
        y - (grab_y * size.height as f32).round() as i32,
    )
}

fn release_pointer_grab(window: &Window) {
    window.with_winit_window(|native| {
        if let Ok(display) = native.display_handle()
            && let RawDisplayHandle::Xlib(handle) = display.as_raw()
            && let Some(display) = handle.display
            && let Ok(xlib) = x11_dl::xlib::Xlib::open()
        {
            // SAFETY: Winit lends a live Display on the event-loop thread. A
            // client can only release its own implicit X11 pointer grab.
            unsafe {
                (xlib.XUngrabPointer)(display.as_ptr().cast(), 0);
                (xlib.XFlush)(display.as_ptr().cast());
            }
        }
    });
}

fn window_id(window: &Window) -> Option<X11Window> {
    window
        .with_winit_window(|native| match native.window_handle().ok()?.as_raw() {
            RawWindowHandle::Xlib(handle) => u32::try_from(handle.window).ok(),
            RawWindowHandle::Xcb(handle) => Some(handle.window.get()),
            _ => None,
        })
        .flatten()
}

pub fn watch_theme(window: &Window, changed: impl Fn(bool) + 'static) {
    window.on_winit_window_event(move |_, event| {
        if let WindowEvent::ThemeChanged(theme) = event {
            changed(*theme == slint::winit_030::winit::window::Theme::Dark);
        }
        EventResult::Propagate
    });
}

pub fn focus_window(window: &Window) {
    window.with_winit_window(|native| native.focus_window());
}

pub fn start_wayland_shortcut(
    binding: crate::shortcuts::Binding,
    emit: impl Fn(crate::clipboard::EventMessage) + Send + 'static,
) -> async_channel::Sender<()> {
    let (stop, stopped) = async_channel::bounded(1);
    std::thread::spawn(move || {
        if let Err(error) = futures_lite::future::block_on(wayland_shortcut(
            &binding.portal_trigger(),
            &emit,
            stopped,
        )) {
            eprintln!("Global shortcut portal: {error}");
        }
    });
    stop
}

async fn wayland_shortcut(
    trigger: &str,
    emit: &impl Fn(crate::clipboard::EventMessage),
    stopped: async_channel::Receiver<()>,
) -> Result<(), ashpd::Error> {
    use ashpd::desktop::global_shortcuts::{GlobalShortcuts, NewShortcut};
    use futures_lite::{StreamExt, future::race};
    let portal = GlobalShortcuts::new().await?;
    let session = portal.create_session(Default::default()).await?;
    let activation = async {
        let shortcut = NewShortcut::new("featherclip-history", "Show clipboard history")
            .preferred_trigger(trigger);
        let mut activated = std::pin::pin!(portal.receive_activated().await?);
        portal
            .bind_shortcuts(&session, &[shortcut], None, Default::default())
            .await?
            .response()?;
        while let Some(event) = activated.next().await {
            if event.shortcut_id() == "featherclip-history" {
                emit(crate::clipboard::EventMessage::History);
            }
        }
        Ok(())
    };
    let result = race(activation, async {
        let _ = stopped.recv().await;
        Ok(())
    })
    .await;
    let _ = session.close().await;
    result
}

struct Commands {
    history: Box<dyn Fn() + Send + Sync>,
    main: Box<dyn Fn() + Send + Sync>,
    show_history: Box<dyn Fn() + Send + Sync>,
    file_manager_focused: Box<dyn Fn(bool) + Send + Sync>,
}

#[zbus::interface(name = "io.github.featherclip.Native")]
impl Commands {
    fn ping(&self) {}

    fn toggle_history(&self) {
        (self.history)();
    }

    fn open_main(&self) {
        (self.main)();
    }

    fn show_history(&self) {
        (self.show_history)();
    }

    /// From the GNOME Shell integration while FeatherClip offers a copied image.
    fn file_manager_focused(&self, focused: bool) {
        (self.file_manager_focused)(focused);
    }

    fn quit(&self) {
        let _ = slint::quit_event_loop();
    }
}

pub fn serve_commands(
    history: impl Fn() + Send + Sync + 'static,
    main: impl Fn() + Send + Sync + 'static,
    show_history: impl Fn() + Send + Sync + 'static,
    file_manager_focused: impl Fn(bool) + Send + Sync + 'static,
) -> zbus::Result<bus::Connection> {
    bus::serve(
        BUS_NAME,
        BUS_PATH,
        Commands {
            history: Box::new(history),
            main: Box::new(main),
            show_history: Box::new(show_history),
            file_manager_focused: Box::new(file_manager_focused),
        },
        Duration::from_millis(700),
    )
}

pub fn send_command(method: &str) -> bool {
    let Ok(connection) = bus::session(None) else {
        return false;
    };
    bus::Proxy::new(&connection, BUS_NAME, BUS_PATH, BUS_NAME)
        .and_then(|proxy| proxy.call::<_, ()>(method, &()))
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drag_preview_keeps_an_off_center_grab_as_it_shrinks() {
        let cursor = (700, 350);
        let grab = [0.25, 0.75];
        assert_eq!(
            drag_preview_position(cursor, PhysicalSize::new(240, 200), grab),
            PhysicalPosition::new(640, 200),
        );
        assert_eq!(
            drag_preview_position(cursor, PhysicalSize::new(180, 150), grab),
            PhysicalPosition::new(655, 237),
        );
    }

    #[test]
    fn drag_preview_can_extend_past_each_screen_edge() {
        let size = PhysicalSize::new(200, 160);
        let center = [0.5, 0.5];
        assert_eq!(
            drag_preview_position((0, 0), size, center),
            PhysicalPosition::new(-100, -80),
        );
        assert_eq!(
            drag_preview_position((1919, 1079), size, center),
            PhysicalPosition::new(1819, 999),
        );
    }

}
