//! Keyboard access through a low-level keyboard hook (no permission needed on Windows):
//! - holding Ctrl+V longer than the hold time opens the history window; a shorter Ctrl+V
//!   still pastes, on key-up (the macOS hold-⌘V behaviour, `START-HERE.md` §3);
//! - the optional key shortcut from Settings › Shortcuts;
//! - pressing Ctrl+V for automatic paste.
use std::{
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use windows::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP,
            SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
            VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VkKeyScanW,
        },
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG,
            PostThreadMessageW, SetTimer, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP,
            WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP, WM_TIMER,
        },
    },
};

const KEY_V: u32 = 0x56;
/// Marks FeatherClip's own synthetic key events, so the hook lets them through.
const OWN_EVENT: usize = 0x4643_4C50; // "FCLP"
/// An unassigned virtual key: pressed after a swallowed Win+key so the Start menu stays shut.
const VK_NONE: u16 = 0xE8;
const WM_PASTE_NOW: u32 = WM_APP + 1;
const WM_MASK_WIN: u32 = WM_APP + 2;
/// Lets a held-back Win key-up go, after a dummy key (`wparam` = the Win key).
const WM_RELEASE_WIN: u32 = WM_APP + 3;
/// Opens the history from the hook thread's loop: the hook callback itself must return at
/// once, or Windows skips it for the next keys (a Win key-up got lost that way).
const WM_OPEN_NOW: u32 = WM_APP + 4;

/// [win, ctrl, alt, shift] as bits 0–3.
pub const WIN: u8 = 1;
pub const CTRL: u8 = 2;
pub const ALT: u8 = 4;
pub const SHIFT: u8 = 8;

/// A key shortcut as the hook matches it: virtual key and modifier bits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub key: u32,
    pub modifiers: u8,
}

#[derive(Default)]
struct Hold {
    /// The key of the key shortcut is down (its repeats and key-up are swallowed too, so
    /// Windows never sees Win+V).
    combo_key: Option<u32>,
    pressed: bool,
    opened: bool,
    generation: u64,
}

struct Shared {
    hold_enabled: AtomicBool,
    hold_ms: AtomicU64,
    combo: Mutex<Option<Combo>>,
    hold: Mutex<Hold>,
    thread: AtomicU32,
    /// Win+V opened the history during this press of the Win key.
    win_combo: AtomicBool,
    /// Win+V was pressed: the history opens once V (or Win) is up.
    open_on_release: AtomicBool,
    open_history: Box<dyn Fn() + Send + Sync>,
}

static SHARED: OnceLock<Arc<Shared>> = OnceLock::new();

#[derive(Clone)]
pub struct Keyboard {
    shared: Arc<Shared>,
}

impl Keyboard {
    /// Starts the hook on a thread of its own; `open_history` runs on that thread.
    pub fn start(hold_enabled: bool, hold_ms: u64, open_history: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            hold_enabled: AtomicBool::new(hold_enabled),
            hold_ms: AtomicU64::new(hold_ms),
            combo: Mutex::new(None),
            hold: Mutex::new(Hold::default()),
            thread: AtomicU32::new(0),
            win_combo: AtomicBool::new(false),
            open_on_release: AtomicBool::new(false),
            open_history: Box::new(open_history),
        });
        let _ = SHARED.set(shared.clone());
        thread::spawn(run_hook);
        Self { shared }
    }

    pub fn set_combo(&self, combo: Option<Combo>) {
        *self.shared.combo.lock().unwrap_or_else(|error| error.into_inner()) = combo;
    }
}

fn run_hook() {
    let Some(shared) = SHARED.get() else { return };
    shared.thread.store(unsafe { GetCurrentThreadId() }, Ordering::Relaxed);
    // SAFETY: the callback matches HOOKPROC; the hook lives as long as this thread.
    let install = || unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(callback), None, 0) };
    let mut hook = match install() {
        Ok(hook) => hook,
        Err(error) => {
            crate::debug!("keyboard hook failed: {error:?}");
            return;
        }
    };
    // Windows calls the newest keyboard hook first and drops one that was ever too slow
    // without telling it, after which Win+V reaches Windows' own clipboard history again.
    // Installing the hook afresh every few seconds keeps FeatherClip first and alive.
    unsafe { SetTimer(None, 0, 5_000, None) };
    let mut message = MSG::default();
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.as_bool() {
        match message.message {
            WM_TIMER if message.hwnd.is_invalid() => {
                if let Ok(fresh) = install() {
                    let _ = unsafe { UnhookWindowsHookEx(hook) };
                    hook = fresh;
                }
            }
            WM_PASTE_NOW => post_control_v(),
            WM_MASK_WIN => send_keys(&[(VK_NONE, false), (VK_NONE, true)]),
            WM_OPEN_NOW => (shared.open_history)(),
            WM_RELEASE_WIN => {
                send_keys(&[(VK_NONE, false), (VK_NONE, true), (message.wParam.0 as u16, true)]);
                if shared.open_on_release.swap(false, Ordering::Relaxed) {
                    crate::debug!("hook: Win released, opening the history");
                    (shared.open_history)();
                }
            }
            _ => unsafe {
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            },
        }
    }
}

fn pressed(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetAsyncKeyState(i32::from(key.0)) }) < 0
}

fn modifiers() -> u8 {
    let mut bits = 0;
    if pressed(VK_LWIN) || pressed(VK_RWIN) {
        bits |= WIN;
    }
    if pressed(VK_LCONTROL) || pressed(VK_RCONTROL) {
        bits |= CTRL;
    }
    if pressed(VK_LMENU) || pressed(VK_RMENU) {
        bits |= ALT;
    }
    if pressed(VK_LSHIFT) || pressed(VK_RSHIFT) {
        bits |= SHIFT;
    }
    bits
}

fn is_modifier(key: u32) -> bool {
    [VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL, VK_CONTROL, VK_LMENU, VK_RMENU, VK_MENU, VK_LSHIFT, VK_RSHIFT, VK_SHIFT]
        .iter()
        .any(|modifier| u32::from(modifier.0) == key)
}

unsafe extern "system" fn callback(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let pass = || unsafe { CallNextHookEx(Some(HHOOK::default()), code, wparam, lparam) };
    let Some(shared) = SHARED.get() else { return pass() };
    if code < 0 {
        return pass();
    }
    // SAFETY: for WH_KEYBOARD_LL, lparam points at a KBDLLHOOKSTRUCT.
    let event = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
    if event.flags.contains(LLKHF_INJECTED) && event.dwExtraInfo == OWN_EVENT {
        return pass();
    }
    let kind = match wparam.0 as u32 {
        WM_KEYDOWN | WM_SYSKEYDOWN => Event::Down,
        WM_KEYUP | WM_SYSKEYUP => Event::Up,
        _ => return pass(),
    };
    let key = event.vkCode;
    // The Win key comes up after Win+V opened the history: hold it back and send a dummy key
    // first, so Windows doesn't take the lone Win press for a Start menu tap.
    let win_key = key == u32::from(VK_LWIN.0) || key == u32::from(VK_RWIN.0);
    if win_key {
        crate::debug!("hook {kind:?} win (combo pending {})", shared.win_combo.load(Ordering::Relaxed));
        if kind == Event::Down && !shared.open_on_release.load(Ordering::Relaxed) {
            // A new press: a key-up missed earlier must not hold this one back.
            shared.win_combo.store(false, Ordering::Relaxed);
        }
    }
    if win_key && kind == Event::Up && shared.win_combo.swap(false, Ordering::Relaxed) {
        let thread = shared.thread.load(Ordering::Relaxed);
        let _ = unsafe { PostThreadMessageW(thread, WM_RELEASE_WIN, WPARAM(key as usize), LPARAM(0)) };
        return LRESULT(1);
    }
    if is_modifier(key) {
        if kind == Event::Up && [VK_LCONTROL, VK_RCONTROL, VK_CONTROL].iter().any(|control| u32::from(control.0) == key) {
            decide(shared, Event::ControlUp, key, 0, Instant::now());
        }
        return pass();
    }
    let modifiers = modifiers();
    let decision = decide(shared, kind, key, modifiers, Instant::now());
    if key == KEY_V {
        crate::debug!("hook {kind:?} key {key:#x} modifiers {modifiers:#x} -> {decision:?}");
    }
    let post = |message| {
        let thread = shared.thread.load(Ordering::Relaxed);
        let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) };
    };
    match decision {
        Decision::Pass => return pass(),
        // V of Win+V came up (Win still held): open now.
        Decision::Swallow if kind == Event::Up && shared.open_on_release.swap(false, Ordering::Relaxed) => {
            crate::debug!("hook: V released, opening the history");
            post(WM_OPEN_NOW);
        }
        Decision::Swallow => {}
        Decision::Open => {
            if modifiers & WIN != 0 {
                // Opened when V comes up (or Win, if it is let go first), like a click.
                shared.win_combo.store(true, Ordering::Relaxed);
                shared.open_on_release.store(true, Ordering::Relaxed);
                post(WM_MASK_WIN);
            } else {
                post(WM_OPEN_NOW);
            }
        }
        // Sent from the hook thread's loop, once this callback has returned.
        Decision::Paste => post(WM_PASTE_NOW),
    }
    LRESULT(1)
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    Down,
    Up,
    ControlUp,
}

#[derive(Debug, PartialEq)]
enum Decision {
    Pass,
    Swallow,
    Open,
    Paste,
}

fn decide(shared: &Shared, kind: Event, key: u32, modifiers: u8, _now: Instant) -> Decision {
    let mut hold = shared.hold.lock().unwrap_or_else(|error| error.into_inner());
    match kind {
        Event::Down => {
            let combo = *shared.combo.lock().unwrap_or_else(|error| error.into_inner());
            if combo == Some(Combo { key, modifiers }) {
                // Held keys repeat: open once per press.
                return if hold.combo_key.replace(key) == Some(key) { Decision::Swallow } else { Decision::Open };
            }
            if hold.combo_key == Some(key) {
                return Decision::Swallow;
            }
            let control_v = key == KEY_V && modifiers == CTRL;
            if !control_v || !shared.hold_enabled.load(Ordering::Relaxed) {
                return Decision::Pass;
            }
            // Windows repeats the key-down while V is held: keep the first hold running.
            if hold.pressed {
                return Decision::Swallow;
            }
            hold.pressed = true;
            hold.opened = false;
            hold.generation += 1;
            let generation = hold.generation;
            let delay = Duration::from_millis(shared.hold_ms.load(Ordering::Relaxed));
            if let Some(shared) = SHARED.get().filter(|global| std::ptr::eq(&***global, shared)).cloned() {
                thread::spawn(move || {
                    thread::sleep(delay);
                    let mut hold = shared.hold.lock().unwrap_or_else(|error| error.into_inner());
                    if hold.pressed && !hold.opened && hold.generation == generation {
                        hold.opened = true;
                        drop(hold);
                        (shared.open_history)();
                    }
                });
            }
            Decision::Swallow
        }
        Event::Up if hold.combo_key == Some(key) => {
            hold.combo_key = None;
            Decision::Swallow
        }
        Event::Up if key == KEY_V && hold.pressed => {
            hold.pressed = false;
            hold.generation += 1;
            if hold.opened { Decision::Swallow } else { Decision::Paste }
        }
        Event::ControlUp if hold.pressed && !hold.opened => {
            // Ctrl let go before the hold time: this is a paste, made when V comes up.
            hold.generation += 1;
            Decision::Pass
        }
        _ => Decision::Pass,
    }
}

fn send_keys(keys: &[(u16, bool)]) {
    let inputs: Vec<INPUT> = keys
        .iter()
        .map(|&(key, up)| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(key),
                    wScan: 0,
                    dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                    time: 0,
                    dwExtraInfo: OWN_EVENT,
                },
            },
        })
        .collect();
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Whether a modifier is held that would turn Ctrl+V into another shortcut.
pub fn other_modifier_held() -> bool {
    modifiers() & !CTRL != 0
}

/// Presses Ctrl+V in the app in front (Ctrl is added only when it is not already held).
pub fn post_control_v() {
    let control = pressed(VK_CONTROL);
    let mut keys = Vec::new();
    // Other modifiers still held would turn Ctrl+V into another shortcut.
    for modifier in [VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN] {
        if pressed(modifier) {
            keys.push((modifier.0, true));
        }
    }
    if !control {
        keys.push((VK_CONTROL.0, false));
    }
    keys.push((KEY_V as u16, false));
    keys.push((KEY_V as u16, true));
    if !control {
        keys.push((VK_CONTROL.0, true));
    }
    send_keys(&keys);
}

/// The virtual key of a letter, digit or punctuation key on the current layout.
pub fn virtual_key(key: char) -> Option<u32> {
    if key.is_ascii_alphanumeric() {
        return Some(u32::from(key.to_ascii_uppercase()));
    }
    let mut units = [0u16; 2];
    if key.encode_utf16(&mut units).len() != 1 {
        return None;
    }
    let scan = unsafe { VkKeyScanW(units[0]) };
    (scan != -1).then_some(u32::from(scan as u16 & 0xff))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            hold_enabled: AtomicBool::new(true),
            hold_ms: AtomicU64::new(10_000),
            combo: Mutex::new(Some(Combo { key: KEY_V, modifiers: CTRL | ALT })),
            hold: Mutex::new(Hold::default()),
            thread: AtomicU32::new(0),
            win_combo: AtomicBool::new(false),
            open_on_release: AtomicBool::new(false),
            open_history: Box::new(|| {}),
        })
    }

    #[test]
    fn a_quick_control_v_pastes_on_key_up() {
        let shared = shared();
        let now = Instant::now();
        assert_eq!(decide(&shared, Event::Down, KEY_V, CTRL, now), Decision::Swallow);
        assert_eq!(decide(&shared, Event::Down, KEY_V, CTRL, now), Decision::Swallow);
        assert_eq!(decide(&shared, Event::Up, KEY_V, CTRL, now), Decision::Paste);
        assert_eq!(decide(&shared, Event::Down, 0x43, CTRL, now), Decision::Pass);
        assert_eq!(decide(&shared, Event::Down, KEY_V, 0, now), Decision::Pass);
        assert_eq!(decide(&shared, Event::Up, KEY_V, 0, now), Decision::Pass);
    }

    #[test]
    fn a_held_control_v_opens_once_and_swallows_the_key_up() {
        let shared = shared();
        decide(&shared, Event::Down, KEY_V, CTRL, Instant::now());
        shared.hold.lock().unwrap().opened = true; // the timer fired
        assert_eq!(decide(&shared, Event::Up, KEY_V, CTRL, Instant::now()), Decision::Swallow);
    }

    #[test]
    fn the_key_shortcut_opens_and_hold_can_be_switched_off() {
        let shared = shared();
        assert_eq!(decide(&shared, Event::Down, KEY_V, CTRL | ALT, Instant::now()), Decision::Open);
        assert_eq!(decide(&shared, Event::Down, KEY_V, CTRL | ALT, Instant::now()), Decision::Swallow);
        assert_eq!(decide(&shared, Event::Up, KEY_V, CTRL | ALT, Instant::now()), Decision::Swallow);
        shared.hold_enabled.store(false, Ordering::Relaxed);
        assert_eq!(decide(&shared, Event::Down, KEY_V, CTRL, Instant::now()), Decision::Pass);
    }
}
