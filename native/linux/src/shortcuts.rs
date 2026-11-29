use crate::{clipboard::EventMessage, history::Result};
use slint::platform::Key;
use std::{
    sync::{Arc, Mutex, mpsc},
    thread,
};
use x11rb::{
    connection::Connection,
    protocol::{
        Event,
        xproto::{ConnectionExt, GrabMode, ModMask},
    },
    rust_connection::RustConnection,
};

pub const DEFAULT: &str = "<Super>v";

#[derive(Clone, PartialEq, Eq)]
pub struct Binding {
    key: String,
    modifiers: [bool; 4],
}

const MODIFIERS: [(&str, &str, &str, ModMask); 4] = [
    ("Super", "Super", "LOGO", ModMask::M4),
    ("Control", "Ctrl", "CTRL", ModMask::CONTROL),
    ("Alt", "Alt", "ALT", ModMask::M1),
    ("Shift", "Shift", "SHIFT", ModMask::SHIFT),
];

const NAMED_KEYS: &[(Key, &str, u32)] = &[
    (Key::Space, "space", 0x20),
    (Key::Tab, "Tab", 0xff09),
    (Key::Return, "Return", 0xff0d),
    (Key::Home, "Home", 0xff50),
    (Key::LeftArrow, "Left", 0xff51),
    (Key::UpArrow, "Up", 0xff52),
    (Key::RightArrow, "Right", 0xff53),
    (Key::DownArrow, "Down", 0xff54),
    (Key::PageUp, "Page_Up", 0xff55),
    (Key::PageDown, "Page_Down", 0xff56),
    (Key::End, "End", 0xff57),
    (Key::Insert, "Insert", 0xff63),
    (Key::Delete, "Delete", 0xffff),
];

const PUNCTUATION: &[(char, &str)] = &[
    (',', "comma"),
    ('.', "period"),
    ('/', "slash"),
    (';', "semicolon"),
    ('-', "minus"),
    ('=', "equal"),
    ('[', "bracketleft"),
    (']', "bracketright"),
];

const FUNCTION_KEYS: &[Key] = &[
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
];

impl Binding {
    pub fn saved(value: Option<&str>) -> Option<Self> {
        match value {
            Some("") => None,
            Some(value) => Self::parse(value).or_else(|| Some(Self::default_history())),
            None => Some(Self::default_history()),
        }
    }

    pub fn default_history() -> Self {
        Self::parse(DEFAULT).expect("default shortcut is valid")
    }

    pub fn capture(text: &str, modifiers: [bool; 4]) -> Option<Self> {
        let mut characters = text.chars();
        let character = characters.next()?;
        if characters.next().is_some() || !modifiers[..3].contains(&true) {
            return None;
        }
        let key = if character.is_ascii_alphanumeric() {
            character.to_ascii_lowercase().to_string()
        } else if let Some((_, name)) = PUNCTUATION.iter().find(|(key, _)| *key == character) {
            name.to_string()
        } else if let Some((_, name, _)) = NAMED_KEYS
            .iter()
            .find(|(key, _, _)| char::from(*key) == character)
        {
            name.to_string()
        } else {
            let index = FUNCTION_KEYS
                .iter()
                .position(|key| char::from(*key) == character)?;
            format!("F{}", index + 1)
        };
        Some(Self { key, modifiers })
    }

    pub fn parse(mut value: &str) -> Option<Self> {
        let mut modifiers = [false; 4];
        while let Some(rest) = value.strip_prefix('<') {
            let (part, tail) = rest.split_once('>')?;
            match part.to_ascii_lowercase().as_str() {
                "super" | "mod4" | "meta" => modifiers[0] = true,
                "ctrl" | "control" | "primary" => modifiers[1] = true,
                "alt" | "mod1" => modifiers[2] = true,
                "shift" => modifiers[3] = true,
                _ => return None,
            }
            value = tail;
        }
        let binding = Self {
            key: if value.len() == 1 {
                value.to_ascii_lowercase()
            } else {
                value.to_owned()
            },
            modifiers,
        };
        (modifiers[..3].contains(&true) && binding.keysym().is_some()).then_some(binding)
    }

    pub fn accelerator(&self) -> String {
        let mut name = String::new();
        for (&enabled, (gtk, _, _, _)) in self.modifiers.iter().zip(MODIFIERS) {
            if enabled {
                name.push_str(&format!("<{gtk}>"));
            }
        }
        name.push_str(&self.key);
        name
    }

    pub fn label(&self) -> String {
        let mut parts = self
            .modifiers
            .iter()
            .zip(MODIFIERS)
            .filter_map(|(&enabled, (_, label, _, _))| enabled.then_some(label.to_owned()))
            .collect::<Vec<_>>();
        parts.push(match self.key.as_str() {
            "space" => "Space".into(),
            "Return" => "Enter".into(),
            key if key.len() == 1 => key.to_ascii_uppercase(),
            key => PUNCTUATION
                .iter()
                .find(|(_, name)| *name == key)
                .map_or_else(|| key.replace('_', " "), |(symbol, _)| symbol.to_string()),
        });
        parts.join(" + ")
    }

    pub fn portal_trigger(&self) -> String {
        let mut parts = self
            .modifiers
            .iter()
            .zip(MODIFIERS)
            .filter_map(|(&enabled, (_, _, name, _))| enabled.then_some(name))
            .collect::<Vec<_>>();
        parts.push(&self.key);
        parts.join("+")
    }

    fn keysym(&self) -> Option<u32> {
        if let [key] = self.key.as_bytes() {
            return key.is_ascii_alphanumeric().then_some(u32::from(*key));
        }
        if let Some(number) = self
            .key
            .strip_prefix('F')
            .and_then(|key| key.parse::<u32>().ok())
            && (1..=FUNCTION_KEYS.len() as u32).contains(&number)
        {
            return Some(0xffbd + number);
        }
        PUNCTUATION
            .iter()
            .find(|(_, name)| *name == self.key)
            .map(|(symbol, _)| u32::from(*symbol))
            .or_else(|| {
                NAMED_KEYS
                    .iter()
                    .find_map(|(_, name, code)| (*name == self.key).then_some(*code))
            })
    }

    fn x11_modifiers(&self) -> ModMask {
        self.modifiers.iter().zip(MODIFIERS).fold(
            0u16.into(),
            |mask, (&enabled, (_, _, _, modifier))| {
                if enabled { mask | modifier } else { mask }
            },
        )
    }
}

pub struct Service(mpsc::SyncSender<Option<Binding>>);

impl Service {
    pub fn start(
        saved: Option<Binding>,
        emit: impl Fn(EventMessage) + Send + Sync + 'static,
    ) -> Self {
        let (requests, queue) = mpsc::sync_channel::<Option<Binding>>(1);
        let emit = Arc::new(emit);
        thread::spawn(move || {
            if crate::gnome::is_session() {
                let result = (|| match (saved.as_ref(), crate::gnome::history_binding()?) {
                    (None, _) => crate::gnome::clear_history_shortcut(),
                    (Some(binding), None) if *binding != Binding::default_history() => {
                        crate::gnome::set_history_shortcut(binding)
                    }
                    _ => crate::gnome::register_history_shortcut(),
                })();
                if let Err(error) = result {
                    emit(EventMessage::Status(format!("History shortcut: {error}")));
                }
                if let Ok(Some(binding)) = crate::gnome::history_binding() {
                    emit(EventMessage::ShortcutReady(binding));
                }
                for binding in queue {
                    let result = match binding.as_ref() {
                        Some(binding) => crate::gnome::set_history_shortcut(binding),
                        None => crate::gnome::clear_history_shortcut(),
                    }
                    .map(|()| (binding, false))
                    .map_err(|error| error.to_string());
                    emit(EventMessage::ShortcutChanged(result));
                }
            } else if std::env::var_os("WAYLAND_DISPLAY").is_some() {
                let mut stop = saved.map(|binding| {
                    let activated = emit.clone();
                    crate::desktop::start_wayland_shortcut(binding, move |event| activated(event))
                });
                for binding in queue {
                    if let Some(stop) = stop.take() {
                        let _ = stop.try_send(());
                    }
                    let needs_restart = binding.is_some();
                    emit(EventMessage::ShortcutChanged(Ok((binding, needs_restart))));
                }
            } else {
                let x11 = X11::start(emit.clone());
                if let Err(error) =
                    x11.as_ref()
                        .map_err(|error| error.to_string())
                        .and_then(|backend| {
                            backend
                                .set(saved.as_ref())
                                .map_err(|error| error.to_string())
                        })
                {
                    emit(EventMessage::Status(format!("History shortcut: {error}")));
                }
                for binding in queue {
                    let result = x11
                        .as_ref()
                        .map_err(|error| error.to_string())
                        .and_then(|backend| {
                            backend
                                .set(binding.as_ref())
                                .map_err(|error| error.to_string())
                        })
                        .map(|()| (binding, false));
                    emit(EventMessage::ShortcutChanged(result));
                }
            }
        });
        Self(requests)
    }

    pub fn set(&self, binding: Option<Binding>) -> std::result::Result<(), &'static str> {
        self.0
            .try_send(binding)
            .map_err(|_| "The shortcut service is busy. Try again.")
    }
}

struct X11 {
    connection: Arc<RustConnection>,
    root: u32,
    current: Arc<Mutex<Option<(u8, ModMask)>>>,
}

fn lock_masks() -> [ModMask; 4] {
    [
        0u16.into(),
        ModMask::LOCK,
        ModMask::M2,
        ModMask::LOCK | ModMask::M2,
    ]
}

impl X11 {
    fn start(emit: Arc<impl Fn(EventMessage) + Send + Sync + 'static>) -> Result<Self> {
        let (connection, screen) = x11rb::connect(None)?;
        let root = connection.setup().roots[screen].root;
        let connection = Arc::new(connection);
        let current: Arc<Mutex<Option<(u8, ModMask)>>> = Arc::new(Mutex::new(None));
        let source = connection.clone();
        let active = current.clone();
        thread::spawn(move || {
            let mut last_release = None;
            while let Ok(event) = source.wait_for_event() {
                match event {
                    Event::KeyRelease(key) => last_release = Some((key.detail, key.time)),
                    Event::KeyPress(key) => {
                        if last_release.take() == Some((key.detail, key.time)) {
                            continue;
                        }
                        if active.lock().unwrap().is_some_and(|(detail, modifiers)| {
                            key.detail == detail
                                && u16::from(key.state)
                                    & 0xff
                                    & !u16::from(ModMask::LOCK | ModMask::M2)
                                    == u16::from(modifiers)
                        }) {
                            emit(EventMessage::History);
                        }
                    }
                    _ => {}
                }
            }
        });
        Ok(Self {
            connection,
            root,
            current,
        })
    }

    fn set(&self, binding: Option<&Binding>) -> Result<()> {
        let Some(binding) = binding else {
            if let Some((key, modifiers)) = self.current.lock().unwrap().take() {
                for lock in lock_masks() {
                    self.connection
                        .ungrab_key(key, self.root, modifiers | lock)?
                        .check()?;
                }
            }
            return Ok(());
        };
        let minimum = self.connection.setup().min_keycode;
        let count = self.connection.setup().max_keycode - minimum + 1;
        let mapping = self
            .connection
            .get_keyboard_mapping(minimum, count)?
            .reply()?;
        let keysym = binding.keysym().ok_or("Unknown shortcut key")?;
        let key = mapping
            .keysyms
            .chunks_exact(mapping.keysyms_per_keycode.into())
            .position(|group| group.contains(&keysym))
            .ok_or("This key is unavailable on the current keyboard")?;
        let key = minimum + key as u8;
        let modifiers = binding.x11_modifiers();
        let mut current = self.current.lock().unwrap();
        if *current == Some((key, modifiers)) {
            return Ok(());
        }
        let locks = lock_masks();
        for (index, lock) in locks.into_iter().enumerate() {
            let result = self
                .connection
                .grab_key(
                    false,
                    self.root,
                    modifiers | lock,
                    key,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map_err(|error| error.to_string())
                .and_then(|cookie| cookie.check().map_err(|error| error.to_string()));
            if result.is_err() {
                for lock in &locks[..index] {
                    let _ = self
                        .connection
                        .ungrab_key(key, self.root, modifiers | *lock);
                }
                let _ = self.connection.flush();
                return Err("This combination is already in use or unavailable".into());
            }
        }
        if let Some((old_key, old_modifiers)) = current.replace((key, modifiers)) {
            for lock in locks {
                self.connection
                    .ungrab_key(old_key, self.root, old_modifiers | lock)?;
            }
        }
        self.connection.flush()?;
        Ok(())
    }
}
