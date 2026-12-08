//! Track a clipboard drag without grabbing the pointer from the destination.
use crate::{
    gnome,
    history::{Clip, Kind, Result},
    paste_input::PasteTarget,
};
use slint::{PhysicalPosition, PhysicalSize};
use std::{
    collections::HashMap,
    sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME, NONE,
    connection::Connection,
    protocol::{
        Event,
        xinput::{self, ConnectionExt as _},
        xproto::{
            Atom, AtomEnum, ChangeWindowAttributesAux, ClientMessageEvent, ConnectionExt as _,
            CreateWindowAux, EventMask, KeyButMask, PropMode, Property, SELECTION_NOTIFY_EVENT,
            SelectionNotifyEvent, SelectionRequestEvent, Window, WindowClass,
        },
    },
    rust_connection::RustConnection,
    wrapper::ConnectionExt as _,
};

const CHUNK: usize = 64 * 1024;
const DROP_TIMEOUT: Duration = Duration::from_secs(4);

x11rb::atom_manager! {
    Atoms: AtomsCookie {
        XdndSelection, XdndAware, XdndProxy, XdndTypeList, XdndEnter, XdndPosition,
        XdndStatus, XdndLeave, XdndDrop, XdndFinished, XdndActionCopy,
        TARGETS, INCR, UTF8_STRING,
        Text: b"text/plain",
        Utf8: b"text/plain;charset=utf-8",
        Png: b"image/png",
        Uri: b"text/uri-list",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Target {
    window: Window,
    recipient: Window,
    version: u32,
}

struct Source {
    conn: RustConnection,
    root: Window,
    window: Window,
    atoms: Atoms,
    data: Vec<(Atom, Vec<u8>)>,
    incr: HashMap<(Window, Atom), (usize, usize)>,
    _image_directory: Option<tempfile::TempDir>,
}

pub struct Origin {
    pub source: Window,
    pub dock: Area,
    pub gnome: Option<crate::bus::Connection>,
}

pub struct Area {
    position: PhysicalPosition,
    size: PhysicalSize,
}

impl Area {
    pub fn new(position: PhysicalPosition, size: PhysicalSize) -> Self {
        Self { position, size }
    }

    fn contains(&self, (x, y): (i32, i32)) -> bool {
        let dx = x - self.position.x;
        let dy = y - self.position.y;
        dx >= 0 && dy >= 0 && (dx as u32) < self.size.width && (dy as u32) < self.size.height
    }
}

#[derive(Clone, Copy)]
pub struct X11Drop {
    pub window: Window,
    pub point: (i32, i32),
}

struct EscapeWatch {
    connection: RustConnection,
    keycode: u32,
}

impl EscapeWatch {
    fn new() -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let setup = connection.setup();
        let root = setup.roots[screen].root;
        let minimum = setup.min_keycode;
        let mapping = connection
            .get_keyboard_mapping(minimum, setup.max_keycode - minimum + 1)?
            .reply()?;
        let index = mapping
            .keysyms
            .chunks_exact(mapping.keysyms_per_keycode.into())
            .position(|symbols| symbols.contains(&0xff1b))
            .ok_or("Escape is not in the keyboard map")?;
        connection.xinput_xi_query_version(2, 0)?.reply()?;
        connection
            .xinput_xi_select_events(
                root,
                &[xinput::EventMask {
                    deviceid: 1, // All master devices.
                    mask: vec![xinput::XIEventMask::RAW_KEY_PRESS],
                }],
            )?
            .check()?;
        Ok(Self {
            connection,
            keycode: u32::from(minimum) + index as u32,
        })
    }

    fn pressed(&self) -> bool {
        while let Ok(Some(event)) = self.connection.poll_for_event() {
            if matches!(event, Event::XinputRawKeyPress(key) if key.detail == self.keycode) {
                return true;
            }
        }
        false
    }
}

pub fn run(
    clip: Clip,
    origin: Origin,
    cancelled: &AtomicBool,
    moved: impl Fn((i32, i32), bool),
) -> Result<Option<(Clip, PasteTarget)>> {
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    let escape = EscapeWatch::new().ok();
    let escaped = || escape.as_ref().is_some_and(EscapeWatch::pressed);
    let gnome = origin.gnome.as_ref().and_then(gnome::DragPointer::new);
    if gnome.is_none() && std::env::var_os("WAYLAND_DISPLAY").is_some() {
        // Other Wayland compositors can still receive their normal XDND drop.
        Source::new(clip)?.drag(origin.source, &origin.dock, cancelled, &escaped, &moved)?;
        return Ok(None);
    }

    let screen = connection.get_geometry(root)?.reply()?;
    let mut outside = false;
    let mut last_position = None;
    while !cancelled.load(Ordering::Relaxed) && !escaped() {
        let (point, pressed, x11_target, stage_point) = match &gnome {
            Some(pointer) => {
                let Some(gnome::DragPosition {
                    x,
                    y,
                    width,
                    height,
                    pressed,
                }) = pointer.position()?
                else {
                    return Ok(None);
                };
                (
                    (
                        x * i32::from(screen.width) / width,
                        y * i32::from(screen.height) / height,
                    ),
                    pressed,
                    NONE,
                    Some((x, y)),
                )
            }
            None => {
                let pointer = connection.query_pointer(root)?.reply()?;
                (
                    (i32::from(pointer.root_x), i32::from(pointer.root_y)),
                    u16::from(pointer.mask) & u16::from(KeyButMask::BUTTON1) != 0,
                    pointer.child,
                    None,
                )
            }
        };
        outside |= !origin.dock.contains(point);
        if last_position != Some(point) {
            moved(point, outside);
            last_position = Some(point);
        }
        if !pressed {
            if !outside || escaped() || cancelled.load(Ordering::Relaxed) {
                return Ok(None);
            }
            let target = if let (Some(pointer), Some(point)) = (&gnome, stage_point) {
                pointer.target(point)?.map(PasteTarget::Gnome)
            } else if x11_target != NONE && x11_target != origin.source {
                Some(PasteTarget::X11Drop(X11Drop {
                    window: x11_target,
                    point,
                }))
            } else {
                None
            };
            return Ok(target.map(|target| (clip, target)));
        }
        thread::sleep(Duration::from_millis(16));
    }
    Ok(None)
}

impl Source {
    fn new(clip: Clip) -> Result<Self> {
        let (conn, screen) = x11rb::connect(None)?;
        let root = conn.setup().roots[screen].root;
        let atoms = Atoms::new(&conn)?.reply()?;
        let window = conn.generate_id()?;
        conn.create_window(
            0,
            window,
            root,
            0,
            0,
            1,
            1,
            0,
            WindowClass::INPUT_ONLY,
            0,
            &CreateWindowAux::new(),
        )?
        .check()?;

        let mut image_directory = None;
        let mut data = match clip.kind {
            // Images drop as a named PNG file only. Offering the PNG data as well made file
            // managers save the data instead, as "Pasted image.png"; apps take files too.
            Kind::Image => {
                let png = clip.image.as_deref().ok_or("Missing clipboard image")?;
                let (directory, path) = drag_file(&clip.image_file_name(crate::history::now_seconds()), png)?;
                image_directory = Some(directory);
                let uri = url::Url::from_file_path(&path).map_err(|_| "Invalid file path")?;
                vec![(atoms.Uri, format!("{uri}\r\n").into_bytes())]
            }
            // A synced clip's kind comes from the other device: only a single web address
            // goes into the URI list.
            Kind::Link if Kind::for_text(&clip.body) == Kind::Link => {
                vec![(atoms.Uri, format!("{}\r\n", clip.body.trim()).into_bytes())]
            }
            Kind::Link => Vec::new(),
            Kind::Text | Kind::Html => Vec::new(),
            // A file clip drops as the saved file (only once it has fully arrived).
            Kind::File => {
                let path = clip.file.as_ref().filter(|file| file.ready).and_then(|file| file.path.clone()).ok_or("This file is not on this device yet")?;
                let uri = url::Url::from_file_path(&path).map_err(|_| "Invalid file path")?;
                vec![(atoms.Uri, format!("{uri}\r\n").into_bytes())]
            }
        };
        if clip.kind != Kind::Image {
            data.extend(
                [atoms.UTF8_STRING, atoms.Utf8, atoms.Text]
                    .map(|format| (format, clip.body.as_bytes().to_vec())),
            );
        }
        let types: Vec<_> = data.iter().map(|(atom, _)| *atom).collect();
        conn.change_property32(
            PropMode::REPLACE,
            window,
            atoms.XdndTypeList,
            AtomEnum::ATOM,
            &types,
        )?
        .check()?;
        conn.set_selection_owner(window, atoms.XdndSelection, CURRENT_TIME)?
            .check()?;
        Ok(Self {
            conn,
            root,
            window,
            atoms,
            data,
            incr: HashMap::new(),
            _image_directory: image_directory,
        })
    }

    fn message(&self, target: Target, message: Atom, rest: [u32; 4]) -> Result<()> {
        let [a, b, c, d] = rest;
        self.conn.send_event(
            false,
            target.recipient,
            EventMask::NO_EVENT,
            ClientMessageEvent::new(32, target.window, message, [self.window, a, b, c, d]),
        )?;
        Ok(())
    }

    fn property(&self, window: Window, property: Atom, kind: AtomEnum) -> Option<u32> {
        self.conn
            .get_property(false, window, property, kind, 0, 1)
            .ok()?
            .reply()
            .ok()?
            .value32()?
            .next()
    }

    fn target_at(&self, mut window: Window, dock: Window) -> Option<Target> {
        if window == dock {
            return None;
        }
        let mut target = None;
        while window != NONE {
            if let Some(version) = self.property(window, self.atoms.XdndAware, AtomEnum::ATOM) {
                let recipient = self
                    .property(window, self.atoms.XdndProxy, AtomEnum::WINDOW)
                    .filter(|proxy| {
                        self.property(*proxy, self.atoms.XdndProxy, AtomEnum::WINDOW)
                            == Some(*proxy)
                    })
                    .unwrap_or(window);
                target = Some(Target {
                    window,
                    recipient,
                    version: version.min(5),
                });
            }
            window = self.conn.query_pointer(window).ok()?.reply().ok()?.child;
        }
        target
    }

    fn drag(
        &mut self,
        dock: Window,
        bounds: &Area,
        cancelled: &AtomicBool,
        escaped: &impl Fn() -> bool,
        moved: &impl Fn((i32, i32), bool),
    ) -> Result<bool> {
        let mut target = None;
        let mut accepted = false;
        let mut drop_sent = None;
        let mut last_pos = None;
        let mut release = None;
        let mut outside = false;
        while !cancelled.load(Ordering::Relaxed) && !escaped() {
            while let Some(event) = self.conn.poll_for_event()? {
                match event {
                    Event::ClientMessage(msg) if msg.format == 32 => {
                        let fields = msg.data.as_data32();
                        if target.is_some_and(|target: Target| {
                            target.window == fields[0] || target.recipient == fields[0]
                        }) {
                            if msg.type_ == self.atoms.XdndStatus {
                                accepted = fields[1] & 1 != 0;
                            } else if msg.type_ == self.atoms.XdndFinished && drop_sent.is_some() {
                                return Ok(fields[1] & 1 != 0
                                    || target.is_some_and(|target| target.version < 5));
                            }
                        }
                    }
                    Event::SelectionRequest(event) => self.selection(event)?,
                    Event::PropertyNotify(event) if event.state == Property::DELETE => {
                        self.advance(event.window, event.atom)?;
                    }
                    Event::SelectionClear(event) if event.selection == self.atoms.XdndSelection => {
                        return Ok(false);
                    }
                    _ => {}
                }
            }
            if let Some(sent) = drop_sent {
                if Instant::now().duration_since(sent) >= DROP_TIMEOUT {
                    return Ok(false);
                }
            } else {
                let p = self.conn.query_pointer(self.root)?.reply()?;
                let coordinates = (p.root_x, p.root_y, p.child);
                if last_pos != Some(coordinates) {
                    last_pos = Some(coordinates);
                    let point = (i32::from(p.root_x), i32::from(p.root_y));
                    outside |= !bounds.contains(point);
                    moved(point, outside);
                    let next = self.target_at(p.child, dock);
                    if next != target {
                        if let Some(old) = target {
                            self.message(old, self.atoms.XdndLeave, [0; 4])?;
                        }
                        accepted = false;
                        target = next;
                        if let Some(new) = target {
                            let mut types = [0; 3];
                            for (ty, (atom, _)) in types.iter_mut().zip(&self.data) {
                                *ty = *atom;
                            }
                            let flags = (new.version << 24) | u32::from(self.data.len() > 3);
                            self.message(
                                new,
                                self.atoms.XdndEnter,
                                [flags, types[0], types[1], types[2]],
                            )?;
                        }
                    }
                    if let Some(target) = target {
                        let xy = (u32::from(p.root_x as u16) << 16) | u32::from(p.root_y as u16);
                        self.message(
                            target,
                            self.atoms.XdndPosition,
                            [0, xy, CURRENT_TIME, self.atoms.XdndActionCopy],
                        )?;
                    }
                }
                if u16::from(p.mask) & u16::from(KeyButMask::BUTTON1) == 0 {
                    let released = *release.get_or_insert_with(Instant::now);
                    if let Some(target) = target {
                        if accepted {
                            self.message(target, self.atoms.XdndDrop, [0, CURRENT_TIME, 0, 0])?;
                            drop_sent = Some(Instant::now());
                        } else if released.elapsed() >= Duration::from_millis(95) {
                            break;
                        }
                    } else if released.elapsed() >= Duration::from_millis(150) {
                        // XWayland may already be negotiating with a native destination.
                        break;
                    }
                }
            }
            self.conn.flush()?;
            thread::sleep(Duration::from_millis(12));
        }
        if let Some(target) = target
            && drop_sent.is_none()
        {
            self.message(target, self.atoms.XdndLeave, [0; 4])?;
            self.conn.flush()?;
        }
        Ok(false)
    }

    fn selection(&mut self, event: SelectionRequestEvent) -> Result<()> {
        let mut property = if event.property == NONE {
            event.target
        } else {
            event.property
        };
        if event.target == self.atoms.TARGETS {
            let types: Vec<_> = std::iter::once(self.atoms.TARGETS)
                .chain(self.data.iter().map(|(atom, _)| *atom))
                .collect();
            self.conn.change_property32(
                PropMode::REPLACE,
                event.requestor,
                property,
                AtomEnum::ATOM,
                &types,
            )?;
        } else if let Some(index) = self.data.iter().position(|(atom, _)| *atom == event.target) {
            let (_, bytes) = &self.data[index];
            if bytes.len() > CHUNK {
                self.conn.change_window_attributes(
                    event.requestor,
                    &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
                )?;
                self.conn.change_property32(
                    PropMode::REPLACE,
                    event.requestor,
                    property,
                    self.atoms.INCR,
                    &[bytes.len() as u32],
                )?;
                self.incr.insert((event.requestor, property), (index, 0));
            } else {
                self.conn.change_property8(
                    PropMode::REPLACE,
                    event.requestor,
                    property,
                    event.target,
                    bytes,
                )?;
            }
        } else {
            property = NONE;
        }
        self.conn.send_event(
            false,
            event.requestor,
            EventMask::NO_EVENT,
            SelectionNotifyEvent {
                response_type: SELECTION_NOTIFY_EVENT,
                sequence: 0,
                time: event.time,
                requestor: event.requestor,
                selection: event.selection,
                target: event.target,
                property,
            },
        )?;
        Ok(())
    }

    fn advance(&mut self, requestor: Window, property: Atom) -> Result<()> {
        if let Some((index, start)) = self.incr.remove(&(requestor, property)) {
            let (kind, bytes) = &self.data[index];
            let end = (start + CHUNK).min(bytes.len());
            self.conn.change_property8(
                PropMode::REPLACE,
                requestor,
                property,
                *kind,
                &bytes[start..end],
            )?;
            if start < end {
                self.incr.insert((requestor, property), (index, end));
            }
        }
        Ok(())
    }
}

/// Puts an image on the clipboard as a file with its proper name ("Screenshot <date>
/// <time>.png" or the original file name) and, with `with_png`, as PNG data for other
/// apps. File managers get the file only: GNOME Files saves offered PNG data as
/// "Pasted image.png" even when a file is offered too. Serves the clipboard until another
/// app takes it over.
/// The returned flag stays set while this offer owns the clipboard.
pub fn offer_image_with_file(png: Vec<u8>, name: &str, with_png: bool) -> Result<Arc<AtomicBool>> {
    let (directory, path) = drag_file(name, &png)?;
    let uri = url::Url::from_file_path(&path).map_err(|_| "Invalid file path")?;
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let atoms = Atoms::new(&conn)?.reply()?;
    let clipboard = conn.intern_atom(false, b"CLIPBOARD")?.reply()?.atom;
    let gnome_files = conn.intern_atom(false, b"x-special/gnome-copied-files")?.reply()?.atom;
    let window = conn.generate_id()?;
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?
        .check()?;
    let mut data = vec![
        (gnome_files, format!("copy\n{uri}").into_bytes()),
        (atoms.Uri, format!("{uri}\r\n").into_bytes()),
    ];
    if with_png {
        data.push((atoms.Png, png));
    }
    conn.set_selection_owner(window, clipboard, CURRENT_TIME)?.check()?;
    if conn.get_selection_owner(clipboard)?.reply()?.owner != window {
        return Err("Could not take the clipboard".into());
    }
    conn.flush()?;
    let mut source = Source { conn, root, window, atoms, data, incr: HashMap::new(), _image_directory: Some(directory) };
    let live = Arc::new(AtomicBool::new(true));
    let serving = live.clone();
    thread::Builder::new().name("clipboard-image-file".into()).spawn(move || {
        while let Ok(event) = source.conn.wait_for_event() {
            let result = match event {
                Event::SelectionRequest(request) if request.selection == clipboard => source.selection(request),
                Event::PropertyNotify(notify) if notify.state == Property::DELETE => {
                    source.advance(notify.window, notify.atom)
                }
                Event::SelectionClear(_) => break,
                _ => Ok(()),
            };
            if result.is_err() || source.conn.flush().is_err() {
                break;
            }
        }
        serving.store(false, Ordering::SeqCst);
        let _ = source.conn.destroy_window(source.window);
        let _ = source.conn.flush();
    })?;
    Ok(live)
}

/// Keep a private named file for as long as the selection owner serves its URI.
fn drag_file(name: &str, data: &[u8]) -> Result<(tempfile::TempDir, std::path::PathBuf)> {
    use std::{io::Write as _, os::unix::fs::{OpenOptionsExt, PermissionsExt}};
    if !crate::files::valid_name(name) { return Err("Invalid image name".into()); }
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(std::path::PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(std::env::temp_dir);
    let directory = tempfile::Builder::new().prefix("featherclip-drag-")
        .permissions(std::fs::Permissions::from_mode(0o700)).tempdir_in(base)?;
    let path = directory.path().join(name);
    std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600)
        .open(&path)?.write_all(data)?;
    Ok((directory, path))
}
