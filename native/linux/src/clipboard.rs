use featherclip_desktop::images::{decode_image, image_clip};
use crate::{
    history::{Clip, Kind, MAX_IMAGE_BYTES, MAX_TEXT_BYTES, RUSTDESK_FORMAT, Source},
    paste_input::PasteTarget,
    shortcuts::Binding,
};
use arboard::{Clipboard, ImageData, SetExtLinux as _};
use std::{
    cell::Cell,
    os::unix::ffi::OsStringExt,
    path::PathBuf,
    process::Command,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, SyncSender, TrySendError},
    },
    thread,
    time::{Duration, Instant},
};
use x11rb::{
    CURRENT_TIME,
    connection::Connection,
    protocol::{
        Event,
        xfixes::{ConnectionExt as _, SelectionEventMask},
        xproto::{Atom, AtomEnum, ConnectionExt as _, CreateWindowAux, Window, WindowClass},
    },
    rust_connection::RustConnection,
};

pub type EventMessage = featherclip_desktop::EventMessage<Binding>;

enum Action {
    Capture,
    Copy(Clip),
    Cut(i32, Clip),
    CopyQuietly(Clip),
    /// Clears the clipboard if it holds one of these texts (expired private text).
    ClearIfHolding(Vec<String>),
    Insert {
        clip: Clip,
        target: Option<PasteTarget>,
        record: bool,
    },
    SetPasteAccess(bool),
    StartPolling,
    /// GNOME Shell integration: a file manager came to the front (or left it).
    FileManagerFocused(bool),
}

/// An image FeatherClip put on the clipboard as a named file (plus PNG data, except while
/// a file manager is in front: GNOME Files saves offered PNG data as "Pasted image.png").
struct ImageOffer {
    png: Vec<u8>,
    name: String,
    with_png: bool,
    /// Set while this offer owns the clipboard.
    live: Arc<AtomicBool>,
    /// Re-offered for a focus change: the same image, not a new copy to record.
    repeat: bool,
}

#[derive(Default)]
struct ImageOffers {
    current: Option<ImageOffer>,
    file_manager_focused: bool,
    bus: Option<crate::bus::Connection>,
    watching: bool,
}

impl ImageOffers {
    fn offer(&mut self, png: Vec<u8>, name: String, with_png: bool, repeat: bool) -> crate::history::Result<()> {
        let live = crate::drag::offer_image_with_file(png.clone(), &name, with_png)?;
        self.current = Some(ImageOffer { png, name, with_png, live, repeat });
        self.watch(true);
        Ok(())
    }

    /// A copied image: file plus PNG, or the file only while a file manager is in front.
    fn copy(&mut self, png: Vec<u8>, name: String) -> crate::history::Result<()> {
        let with_png = !self.file_manager_focused;
        self.offer(png, name, with_png, false)
    }

    fn is_live(&self) -> bool {
        self.current.as_ref().is_some_and(|offer| offer.live.load(Ordering::SeqCst))
    }

    /// Whether the clipboard holds our re-offer of an image already in the history.
    fn owns_repeat(&self) -> bool {
        self.is_live() && self.current.as_ref().is_some_and(|offer| offer.repeat)
    }

    fn focus_changed(&mut self, file_manager: bool) {
        self.file_manager_focused = file_manager;
        if !self.is_live() {
            self.current = None;
            self.watch(false);
            return;
        }
        let Some(offer) = self.current.take() else { return };
        if offer.with_png != file_manager {
            self.current = Some(offer);
            return;
        }
        let ImageOffer { png, name, .. } = offer;
        if self.offer(png, name, !file_manager, true).is_err() {
            self.current = None;
        }
    }

    fn watch(&mut self, enable: bool) {
        if self.watching == enable {
            return;
        }
        if self.bus.is_none() {
            self.bus = crate::bus::session(Some(Duration::from_millis(700))).ok();
        }
        let Some(bus) = &self.bus else { return };
        // An older integration cannot report focus; then nothing changes.
        self.watching = crate::gnome::watch_focus(bus, enable) && enable;
        if !enable {
            self.file_manager_focused = false;
        }
    }
}

#[derive(Clone)]
pub struct ClipboardService {
    sender: SyncSender<Action>,
}

impl ClipboardService {
    /// Watches the clipboard of every app (always on) and performs clipboard actions.
    pub fn start(emit: impl Fn(EventMessage) + Send + Sync + 'static) -> Self {
        let (sender, receiver) = mpsc::sync_channel(8);
        let emit = Arc::new(emit);
        let wayland_session = std::env::var_os("WAYLAND_DISPLAY").is_some();
        let gnome_session = crate::gnome::is_session();
        let allow_paste_portal =
            crate::paste_input::portal_available(wayland_session, gnome_session);
        let observer = x11rb::connect(None).ok().and_then(|(connection, screen)| {
            configure_x11(&connection, screen).ok().map(|()| connection)
        });
        // XFixes reports every owner change, including Wayland copies that
        // XWayland mirrors. Keep a slow, backing-off safety poll on Wayland
        // instead of re-reading the whole clipboard every 900 ms.
        let has_observer = observer.is_some();
        let mut use_polling = !has_observer || wayland_session;
        if let Some(connection) = observer {
            let commands = sender.clone();
            thread::spawn(move || {
                while let Ok(event) = connection.wait_for_event() {
                    if matches!(event, Event::XfixesSelectionNotify(_))
                        && commands.send(Action::Capture).is_err()
                    {
                        return;
                    }
                }
                let _ = commands.send(Action::StartPolling);
            });
        }

        thread::spawn(move || {
            let Ok(mut clipboard) = Clipboard::new() else {
                emit(EventMessage::Status(
                    "Clipboard is unavailable in this session".into(),
                ));
                return;
            };
            let mut capture = CaptureState::default();
            let mut first = true;
            let x11 = X11Selection::connect();
            let mut paste_input = crate::paste_input::PasteInput::default();
            let mut schedule = PollSchedule::new(has_observer);
            let mut images = ImageOffers::default();
            loop {
                let next = if use_polling {
                    receiver.recv_timeout(schedule.interval())
                } else {
                    receiver.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };
                let (action, polled) = match next {
                    Ok(action) => (action, false),
                    Err(RecvTimeoutError::Timeout) => (Action::Capture, true),
                    Err(RecvTimeoutError::Disconnected) => break,
                };
                if !polled {
                    // Any explicit event or user action means activity: poll promptly again.
                    schedule.reset();
                }
                match action {
                    Action::StartPolling => {
                        use_polling = true;
                        schedule = PollSchedule::new(false);
                    }
                    // Our own re-offer of an image that is already in the history.
                    Action::Capture if images.owns_repeat() => {}
                    Action::FileManagerFocused(focused) => images.focus_changed(focused),
                    Action::Capture => {
                        // What was there before FeatherClip started is not a new copy: a clip
                        // the history already has (perhaps from RustDesk) stays as it is.
                        let unmarked = if first && use_polling { Source::Handoff } else { Source::Here };
                        first = false;
                        let captured = read_clipboard(
                            &mut clipboard,
                            &mut capture,
                            x11.as_ref(),
                            wayland_session,
                            unmarked,
                        );
                        let changed = matches!(captured, Ok(Some(_)));
                        if polled {
                            schedule.record(changed);
                        }
                        if let Ok(Some(clip)) = captured {
                            emit(EventMessage::Captured(clip));
                        }
                    }
                    Action::Cut(id, clip) => {
                        let fingerprint = *clip.fingerprint().as_bytes();
                        match set_quietly(&mut clipboard, clip, &mut capture) {
                            Ok(()) => emit(EventMessage::Cut(id, fingerprint)),
                            Err(error) => emit(EventMessage::Status(error.to_string())),
                        }
                    }
                    Action::Copy(clip) if clip.kind == Kind::Image && clip.image.is_some() => {
                        // The image also as a named file, for file managers.
                        let name = clip.image_file_name(crate::history::now_seconds());
                        let png = clip.image.clone().unwrap_or_default();
                        let message = images
                            .copy(png, name)
                            .or_else(|_| set_clipboard(&mut clipboard, clip, false).map(|_| ()))
                            .map(|()| {
                                capture.copied_in_app();
                                "Copied to clipboard".to_owned()
                            })
                            .unwrap_or_else(|error| error.to_string());
                        emit(EventMessage::Status(message));
                    }
                    Action::Copy(clip) => {
                        let message = set_clipboard(&mut clipboard, clip, false)
                            .map(|_| {
                                capture.copied_in_app();
                                "Copied to clipboard".to_owned()
                            })
                            .unwrap_or_else(|error| error.to_string());
                        emit(EventMessage::Status(message));
                    }
                    Action::CopyQuietly(clip) => {
                        if let Err(error) = set_quietly(&mut clipboard, clip, &mut capture) {
                            emit(EventMessage::Status(error.to_string()));
                        }
                    }
                    Action::ClearIfHolding(texts) => {
                        if clipboard.get_text().is_ok_and(|text| texts.contains(&text)) {
                            let _ = clipboard.clear();
                        }
                    }
                    Action::Insert {
                        clip,
                        target,
                        record,
                    } => {
                        let had_access = paste_input.has_wayland_access();
                        let written = if clip.kind == Kind::Image && clip.image.is_some() {
                            // Pasted or dropped images also carry their file name (file managers).
                            let name = clip.image_file_name(crate::history::now_seconds());
                            let png = clip.image.clone().unwrap_or_default();
                            // A file manager gets the named file only: offered image data makes
                            // Files save it as "Pasted image.png" instead.
                            let file_only = matches!(&target, Some(PasteTarget::Gnome(window)) if window.is_file_manager());
                            images
                                .offer(png, name, !file_only, !record)
                                .or_else(|_| {
                                    if record {
                                        set_clipboard(&mut clipboard, clip, false).map(|_| ())
                                    } else {
                                        set_quietly(&mut clipboard, clip, &mut capture)
                                    }
                                })
                        } else if record {
                            set_clipboard(&mut clipboard, clip, false).map(|_| {
                                capture.copied_in_app();
                            })
                        } else {
                            set_quietly(&mut clipboard, clip, &mut capture)
                        };
                        let message = match written {
                            Ok(()) => match paste_input.insert(target, allow_paste_portal) {
                                Ok(true) => "Pasted into the focused application".into(),
                                Ok(false) => {
                                    "Copied to clipboard. Use your app's paste shortcut.".into()
                                }
                                Err(error) => {
                                    format!("Copied to clipboard. Automatic paste: {error}")
                                }
                            },
                            Err(error) => error.to_string(),
                        };
                        if had_access && !paste_input.has_wayland_access() {
                            emit(EventMessage::PasteAccess {
                                enabled: false,
                                message,
                            });
                        } else {
                            emit(EventMessage::Status(message));
                        }
                    }
                    Action::SetPasteAccess(enabled) if allow_paste_portal => {
                        let message = match paste_input.set_wayland_access(enabled) {
                            Ok(()) if enabled => {
                                "Wayland automatic paste enabled for this session".into()
                            }
                            Ok(()) => "Wayland automatic paste disabled".into(),
                            Err(error) => error.to_string(),
                        };
                        emit(EventMessage::PasteAccess {
                            enabled: paste_input.has_wayland_access(),
                            message,
                        });
                    }
                    _ => {}
                }
            }
        });
        Self { sender }
    }

    pub fn cut(&self, id: i32, clip: Clip) -> Result<(), &'static str> {
        self.send(Action::Cut(id, clip))
    }

    pub fn copy(&self, clip: Clip) -> Result<(), &'static str> {
        self.send(Action::Copy(clip))
    }

    pub fn copy_quietly(&self, clip: Clip) -> Result<(), &'static str> {
        self.send(Action::CopyQuietly(clip))
    }

    pub fn clear_if_holding(&self, texts: Vec<String>) {
        let _ = self.send(Action::ClearIfHolding(texts));
    }

    pub fn insert(
        &self,
        clip: Clip,
        target: Option<PasteTarget>,
        record: bool,
    ) -> Result<(), &'static str> {
        self.send(Action::Insert {
            clip,
            target,
            record,
        })
    }

    /// From the GNOME Shell integration while an image we copied is on the clipboard.
    pub fn file_manager_focused(&self, focused: bool) {
        let _ = self.send(Action::FileManagerFocused(focused));
    }

    pub fn set_wayland_paste_access(&self, enabled: bool) -> Result<(), &'static str> {
        self.send(Action::SetPasteAccess(enabled))
    }

    fn send(&self, action: Action) -> Result<(), &'static str> {
        self.sender.try_send(action).map_err(|error| match error {
            TrySendError::Full(_) => "The clipboard is busy",
            TrySendError::Disconnected(_) => "Clipboard is unavailable in this session",
        })
    }
}

fn configure_x11(
    connection: &impl Connection,
    screen: usize,
) -> Result<(), Box<dyn std::error::Error>> {
    let root = connection.setup().roots[screen].root;
    connection.xfixes_query_version(5, 0)?.reply()?;
    let clipboard = connection.intern_atom(false, b"CLIPBOARD")?.reply()?.atom;
    connection
        .xfixes_select_selection_input(
            root,
            clipboard,
            SelectionEventMask::SET_SELECTION_OWNER
                | SelectionEventMask::SELECTION_WINDOW_DESTROY
                | SelectionEventMask::SELECTION_CLIENT_CLOSE,
        )?
        .check()?;

    connection.flush()?;
    Ok(())
}

// arboard offers this standard Linux clipboard manager hint on quiet writes.
const HISTORY_EXCLUSION_HINT: &str = "x-kde-passwordManagerHint";

struct X11Selection {
    connection: RustConnection,
    root: Window,
    clipboard: Atom,
    targets: Atom,
    result: Atom,
    exclusion_hint: Atom,
    rustdesk: Atom,
}

/// What the app that owns the clipboard says about its content.
#[derive(Clone, Copy, Default)]
struct Offer {
    /// `x-kde-passwordManagerHint`, which password managers (KeePassXC, KDE Wallet,
    /// Bitwarden, …) and FeatherClip's own quiet writes use to ask clipboard managers not
    /// to keep the content.
    excluded: bool,
    /// Copied on the other computer of a RustDesk session.
    remote_desktop: bool,
}

impl X11Selection {
    fn connect() -> Option<Self> {
        let (connection, screen) = x11rb::connect(None).ok()?;
        let root = connection.setup().roots[screen].root;
        let atom = |name: &[u8]| Some(connection.intern_atom(false, name).ok()?.reply().ok()?.atom);
        Some(Self {
            root,
            clipboard: atom(b"CLIPBOARD")?,
            targets: atom(b"TARGETS")?,
            result: atom(b"FEATHERCLIP_CLIPBOARD_TARGETS")?,
            exclusion_hint: atom(HISTORY_EXCLUSION_HINT.as_bytes())?,
            rustdesk: atom(RUSTDESK_FORMAT.as_bytes())?,
            connection,
        })
    }

    /// `None` when the owner did not answer in time (asked twice, the second time with
    /// more patience).
    fn offer(&self) -> Option<Offer> {
        self.ask_offer(Duration::from_millis(150))
            .or_else(|| self.ask_offer(Duration::from_millis(500)))
    }

    fn ask_offer(&self, wait: Duration) -> Option<Offer> {
        let window = self.connection.generate_id().ok()?;
        self.connection
            .create_window(
                0,
                window,
                self.root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_ONLY,
                0,
                &CreateWindowAux::default(),
            )
            .ok()?;
        let offer = self.request_offer(window, wait);
        let _ = self.connection.destroy_window(window);
        let _ = self.connection.flush();
        offer
    }

    fn request_offer(&self, window: Window, wait: Duration) -> Option<Offer> {
        self.connection
            .convert_selection(
                window,
                self.clipboard,
                self.targets,
                self.result,
                CURRENT_TIME,
            )
            .ok()?;
        self.connection.flush().ok()?;
        let deadline = Instant::now() + wait;
        while Instant::now() < deadline {
            match self.connection.poll_for_event().ok()? {
                Some(Event::SelectionNotify(event)) if event.requestor == window => {
                    if event.property != self.result {
                        return None;
                    }
                    let reply = self
                        .connection
                        .get_property(true, window, self.result, AtomEnum::ATOM, 0, 128)
                        .ok()?
                        .reply()
                        .ok()?;
                    let targets: Vec<Atom> = reply.value32()?.collect();
                    return Some(Offer {
                        excluded: targets.contains(&self.exclusion_hint),
                        remote_desktop: targets.contains(&self.rustdesk),
                    });
                }
                Some(_) => {}
                None => thread::sleep(Duration::from_millis(2)),
            }
        }
        None
    }
}

#[derive(Default)]
struct CaptureState {
    last: Option<blake3::Hash>,
    quiet: bool,
    /// The last content, when it came through a RustDesk session. Kept while the clipboard is
    /// empty: when RustDesk quits, GNOME offers its content again, without the mark.
    brought: Option<blake3::Hash>,
}

impl CaptureState {
    /// Where newly observed content comes from, given what its offer says.
    fn origin(&mut self, content: blake3::Hash, offered: Source) -> Source {
        if offered == Source::RemoteDesktop {
            self.brought = Some(content);
        } else if self.brought != Some(content) {
            self.brought = None;
        }
        if self.brought.is_some() { Source::RemoteDesktop } else { offered }
    }

    /// The person copied a clip in FeatherClip: record it when it is seen on the clipboard,
    /// also if it was there already from a quiet write or a RustDesk session.
    fn copied_in_app(&mut self) {
        if self.quiet || self.brought.is_some() {
            *self = Self::default();
        }
    }

    /// Whether to record this clipboard content: `Some(private)`, or `None` to skip it.
    /// New content offered with the password-manager hint is recorded as private text;
    /// FeatherClip's own quiet writes (which carry the same hint) are skipped.
    fn observe(
        &mut self,
        content: blake3::Hash,
        exclusion_hint: impl FnOnce() -> Option<bool>,
    ) -> Option<bool> {
        let repeated = self.last == Some(content);
        if repeated && !self.quiet {
            return None;
        }
        if repeated {
            // Still our quiet write, unless an app copied the same content without the
            // hint. Keep it suppressed if the source cannot answer.
            self.quiet = exclusion_hint().unwrap_or(true);
            return (!self.quiet).then_some(false);
        }
        self.last = Some(content);
        self.quiet = false;
        // Fail closed: when the owner can't say whether it is a password, keep it as
        // private text (hidden, not synced unless allowed, removed after a while)
        // rather than as ordinary history.
        Some(exclusion_hint() != Some(false))
    }
}

/// Where content comes from, given the marks on its offer. An owner that doesn't answer could
/// be a RustDesk session, so its content stays on this device; an answer without the mark is
/// an ordinary copy.
fn offered_source(offer: Option<Offer>, unmarked: Source) -> Source {
    match offer {
        Some(Offer { remote_desktop: false, .. }) => unmarked,
        _ => Source::RemoteDesktop,
    }
}

/// The marks on the current offer; `None` when its owner doesn't answer.
fn current_offer(wayland: bool, x11: Option<&X11Selection>) -> Option<Offer> {
    if wayland {
        use wl_clipboard_rs::paste::{ClipboardType, Seat, get_mime_types};
        if let Ok(types) = get_mime_types(ClipboardType::Regular, Seat::Unspecified) {
            return Some(Offer {
                excluded: types.contains(HISTORY_EXCLUSION_HINT),
                remote_desktop: types.contains(RUSTDESK_FORMAT),
            });
        }
    }
    // With no way to ask at all, nothing can be known: record it as before.
    match x11 {
        Some(x11) => x11.offer(),
        None => Some(Offer::default()),
    }
}

/// Polling cadence for sessions without reliable change notifications.
struct PollSchedule {
    base: Duration,
    max: Duration,
    current: Duration,
}

impl PollSchedule {
    fn new(has_observer: bool) -> Self {
        // With an XFixes observer the poll is only a safety net.
        let (base, max) = if has_observer {
            (Duration::from_secs(2), Duration::from_secs(10))
        } else {
            (Duration::from_millis(900), Duration::from_secs(4))
        };
        Self {
            base,
            max,
            current: base,
        }
    }

    fn interval(&self) -> Duration {
        self.current
    }

    fn reset(&mut self) {
        self.current = self.base;
    }

    fn record(&mut self, changed: bool) {
        self.current = if changed {
            self.base
        } else {
            self.current.mul_f32(1.5).min(self.max)
        };
    }
}

/// `unmarked`: where content comes from when nothing on it says so. GNOME offers the content
/// of an app that quit again, without RustDesk's mark, so the same content without the mark is
/// never taken for a new copy.
fn read_clipboard(
    clipboard: &mut Clipboard,
    capture: &mut CaptureState,
    x11: Option<&X11Selection>,
    wayland: bool,
    unmarked: Source,
) -> Result<Option<Clip>, String> {
    let text = clipboard.get_text().ok().filter(|text| !text.is_empty());
    let text = match text {
        Some(text) => Some(text),
        None => match clipboard.get().html() {
            Ok(html) if html.len() > MAX_TEXT_BYTES => {
                return Err("Clipboard HTML exceeds the 8 MiB limit".into());
            }
            Ok(html) => crate::clipboard_markup::visible_text(&html),
            Err(_) => None,
        },
    };
    let offer = || current_offer(wayland, x11);
    let source = Cell::new(unmarked);
    let exclusion_hint = || {
        let offer = offer();
        source.set(offered_source(offer, unmarked));
        offer.map(|offer| offer.excluded)
    };
    if let Some(text) = text {
        if text.len() > MAX_TEXT_BYTES {
            return Err("Clipboard text exceeds the 8 MiB limit".into());
        }
        let digest = clipboard_digest(Kind::Text, text.as_bytes());
        let changed = capture.observe(digest, exclusion_hint);
        return Ok(changed.map(|private| {
            let clip = if private { Clip::private_text(text, None) } else { Clip::text(text) };
            Clip { source: capture.origin(digest, source.get()), ..clip }
        }));
    }
    if let Ok(image) = clipboard.get_image() {
        if image.bytes.len() > MAX_IMAGE_BYTES || image.width == 0 || image.height == 0 {
            return Err("Clipboard image exceeds the 48 MiB limit".into());
        }
        // Images marked private are not kept. Password managers don't copy images, so
        // an owner that can't answer doesn't make an image private.
        let image_hint = || exclusion_hint().or(Some(false));
        let digest = clipboard_digest(Kind::Image, &image.bytes);
        if capture.observe(digest, image_hint) != Some(false) {
            return Ok(None);
        }
        return image_clip(image.width as u32, image.height as u32, &image.bytes, None)
            .map(|clip| Some(Clip { source: capture.origin(digest, source.get()), ..clip }))
            .map_err(|error| error.to_string());
    }
    // A temporary read failure must not make our quiet write eligible for recording.
    if !capture.quiet {
        capture.last = None;
    }
    Ok(None)
}

fn clipboard_digest(kind: Kind, bytes: &[u8]) -> blake3::Hash {
    let mut hasher = blake3::Hasher::new();
    hasher.update(kind.key().as_bytes());
    hasher.update(bytes);
    hasher.finalize()
}

fn set_quietly(
    clipboard: &mut Clipboard,
    clip: Clip,
    capture: &mut CaptureState,
) -> crate::history::Result<()> {
    capture.last = set_clipboard(clipboard, clip, true)?;
    capture.quiet = true;
    Ok(())
}

fn set_clipboard(
    clipboard: &mut Clipboard,
    clip: Clip,
    quiet: bool,
) -> crate::history::Result<Option<blake3::Hash>> {
    let mut offer = clipboard.set();
    if quiet {
        offer = offer.exclude_from_history();
    }
    let digest = match clip.kind {
        Kind::Text | Kind::Link | Kind::Html => {
            let digest = quiet.then(|| clipboard_digest(Kind::Text, clip.body.as_bytes()));
            offer.text(clip.body)?;
            digest
        }
        Kind::Image => {
            let image = decode_image(clip.image.as_deref().ok_or("Missing clipboard image")?)?;
            let (width, height) = image.dimensions();
            let digest = quiet.then(|| clipboard_digest(Kind::Image, image.as_raw()));
            offer.image(ImageData {
                width: width as usize,
                height: height as usize,
                bytes: image.into_raw().into(),
            })?;
            digest
        }
        // Files are never put on the clipboard; they are opened from the history.
        Kind::File => return Err("Open file clips from the history".into()),
    };
    Ok(digest)
}

/// Add file, several at once (or the synced-files folder in Settings when `folder` is
/// set): portal chooser, zenity fallback.
pub fn choose_path(folder: bool) -> crate::history::Result<Vec<PathBuf>> {
    use ashpd::desktop::{ResponseError, file_chooser::SelectedFiles};
    let title = if folder { "Folder for synced files" } else { "Add files to FeatherClip" };
    let selection = futures_lite::future::block_on(async {
        SelectedFiles::open_file()
            .title(title)
            .accept_label(if folder { "Use folder" } else { "Add" })
            .directory(folder)
            .multiple(!folder)
            .send()
            .await?
            .response()
    });
    match selection {
        Ok(selection) => {
            selection
                .uris()
                .iter()
                .map(|uri| {
                    url::Url::parse(uri.as_str())?
                        .to_file_path()
                        .map_err(|_| "Select files stored on this device".into())
                })
                .collect()
        }
        Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(Vec::new()),
        Err(portal_error) => {
            let mut command = Command::new("zenity");
            command.args(["--file-selection", &format!("--title={title}")]);
            if folder {
                command.arg("--directory");
            } else {
                command.args(["--multiple", "--separator=\n"]);
            }
            let selection = command
                .output()
                .map_err(|_| format!("Could not open a file picker: {portal_error}"))?;
            if selection.status.code() == Some(1) {
                return Ok(Vec::new());
            }
            if !selection.status.success() {
                return Err("Could not open a file picker".into());
            }
            Ok(selection
                .stdout
                .split(|&byte| byte == b'\n')
                .filter(|line| !line.is_empty())
                .map(|line| PathBuf::from(std::ffi::OsString::from_vec(line.to_vec())))
                .collect())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn polling_backs_off_while_idle_and_resets_on_change() {
        let mut schedule = PollSchedule::new(false);
        assert_eq!(schedule.interval(), Duration::from_millis(900));
        for _ in 0..20 {
            schedule.record(false);
        }
        assert_eq!(schedule.interval(), Duration::from_secs(4));
        schedule.record(true);
        assert_eq!(schedule.interval(), Duration::from_millis(900));
        let mut safety = PollSchedule::new(true);
        safety.record(false);
        assert!(safety.interval() > Duration::from_secs(2));
        safety.reset();
        assert_eq!(safety.interval(), Duration::from_secs(2));
    }

    #[test]
    fn an_external_copy_can_repeat_a_quiet_offer() {
        let full = clipboard_digest(Kind::Text, b"Text from a screenshot");
        let partial = clipboard_digest(Kind::Text, b"screenshot");
        let mut capture = CaptureState {
            last: Some(full),
            quiet: true,
            brought: None,
        };
        assert_eq!(capture.observe(full, || Some(true)), None);
        assert_eq!(capture.observe(full, || None), None);
        assert_eq!(capture.observe(full, || Some(false)), Some(false));
        assert_eq!(capture.observe(full, || panic!("the quiet offer was replaced")), None);

        let mut capture = CaptureState {
            last: Some(full),
            quiet: true,
            brought: None,
        };
        // New content whose owner can't answer is kept as private text (fail closed).
        assert_eq!(capture.observe(partial, || None), Some(true));
    }

    #[test]
    fn only_content_whose_owner_doesnt_answer_counts_as_rustdesks() {
        let marked = Offer { remote_desktop: true, ..Offer::default() };
        let password = Offer { excluded: true, ..Offer::default() };
        for unmarked in [Source::Here, Source::Handoff] {
            assert_eq!(offered_source(None, unmarked), Source::RemoteDesktop);
            assert_eq!(offered_source(Some(marked), unmarked), Source::RemoteDesktop);
            assert_eq!(offered_source(Some(Offer::default()), unmarked), unmarked);
            assert_eq!(offered_source(Some(password), unmarked), unmarked);
        }
        // Copied again from an app that does answer, after something else: an ordinary copy.
        let (content, other) = (clipboard_digest(Kind::Image, b"a"), clipboard_digest(Kind::Image, b"b"));
        let mut capture = CaptureState::default();
        assert_eq!(capture.origin(content, offered_source(None, Source::Here)), Source::RemoteDesktop);
        for digest in [other, content] {
            assert_eq!(capture.origin(digest, offered_source(Some(Offer::default()), Source::Here)), Source::Here);
        }
    }

    #[test]
    fn rustdesk_content_offered_again_without_its_mark_is_still_rustdesks() {
        let content = clipboard_digest(Kind::Text, b"brought over");
        let other = clipboard_digest(Kind::Text, b"something else");
        let mut capture = CaptureState::default();
        assert_eq!(capture.origin(content, Source::RemoteDesktop), Source::RemoteDesktop);
        // RustDesk quits: the clipboard is empty for a moment, then GNOME offers it again.
        capture.last = None;
        assert_eq!(capture.observe(content, || Some(false)), Some(false));
        assert_eq!(capture.origin(content, Source::Here), Source::RemoteDesktop);
        // Copy in FeatherClip's menu makes it this device's own.
        capture.copied_in_app();
        assert_eq!(capture.observe(content, || Some(false)), Some(false));
        assert_eq!(capture.origin(content, Source::Here), Source::Here);
        // So does copying it after something else.
        assert_eq!(capture.origin(content, Source::RemoteDesktop), Source::RemoteDesktop);
        assert_eq!(capture.origin(other, Source::Here), Source::Here);
        assert_eq!(capture.origin(content, Source::Here), Source::Here);
    }

    #[test]
    fn a_new_hinted_offer_is_recorded_once_as_private() {
        let content = clipboard_digest(Kind::Text, b"private text");
        let mut capture = CaptureState::default();
        assert_eq!(capture.observe(content, || Some(true)), Some(true));
        assert_eq!(capture.observe(content, || panic!("already recorded")), None);
        let other = clipboard_digest(Kind::Text, b"plain text");
        assert_eq!(capture.observe(other, || Some(false)), Some(false));
    }
}
