//! Keyboard access through an event tap (needs Accessibility permission):
//! - holding ⌘V longer than the hold time opens the history window; a shorter ⌘V still pastes,
//!   on key-up (owner decision, `START-HERE.md` §3);
//! - the optional key shortcut from Settings › Shortcuts;
//! - pressing ⌘V for automatic paste.
use objc2_app_kit::{NSEvent, NSEventModifierFlags};
use objc2_core_foundation::{CFMachPort, CFRetained, CFRunLoop, kCFRunLoopCommonModes};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventMask, CGEventTapLocation, CGEventTapOptions,
    CGEventTapPlacement, CGEventTapProxy, CGEventType, CGKeyCode,
};
use objc2_foundation::{NSDictionary, NSNumber, NSString};
use std::{
    ffi::c_void,
    ptr::{self, NonNull},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicPtr, AtomicU64, Ordering},
    },
    thread,
    time::Duration,
};

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> bool;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> bool;
    static kAXTrustedCheckOptionPrompt: *const c_void;
}

/// Whether FeatherClip may read and post keyboard events (Privacy & Security › Accessibility).
pub fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() }
}

/// Asks macOS to show its Accessibility prompt for FeatherClip (once per app signature).
pub fn request_trust() -> bool {
    // SAFETY: kAXTrustedCheckOptionPrompt is a CFString constant, toll-free bridged to NSString.
    let key: &NSString = unsafe { &*kAXTrustedCheckOptionPrompt.cast::<NSString>() };
    let options = NSDictionary::from_slices(&[key], &[&*NSNumber::new_bool(true)]);
    unsafe { AXIsProcessTrustedWithOptions((&*options as *const NSDictionary<NSString, NSNumber>).cast()) }
}

const KEY_V: CGKeyCode = 9;
/// Marks FeatherClip's own synthetic key events, so the tap lets them through.
const OWN_EVENT: i64 = 0x4643_4C50; // "FCLP"
const MODIFIERS: u64 = CGEventFlags::MaskCommand.bits()
    | CGEventFlags::MaskControl.bits()
    | CGEventFlags::MaskAlternate.bits()
    | CGEventFlags::MaskShift.bits();

/// A key shortcut as the tap matches it: virtual key code and modifier flags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Combo {
    pub key: CGKeyCode,
    pub flags: u64,
}

#[derive(Default)]
struct Hold {
    pressed: bool,
    opened: bool,
    generation: u64,
    /// The last ⌘V key-down: repeats come every few dozen milliseconds.
    last_down: Option<std::time::Instant>,
}

/// A key-down this soon after the previous one, with no key-up between, is a repeat. Remote
/// input (RustDesk, Screen Sharing) sends repeats without the autorepeat flag.
const REPEAT_GAP: Duration = Duration::from_millis(750);

struct Shared {
    hold_enabled: AtomicBool,
    hold_ms: AtomicU64,
    combo: Mutex<Option<Combo>>,
    hold: Mutex<Hold>,
    tap: AtomicPtr<CFMachPort>,
    open_history: Box<dyn Fn() + Send + Sync>,
}

#[derive(Clone)]
pub struct Keyboard {
    shared: Arc<Shared>,
}

impl Keyboard {
    /// Starts the tap on a thread of its own; until Accessibility is granted it retries every
    /// two seconds. `open_history` runs on that thread.
    pub fn start(hold_enabled: bool, hold_ms: u64, open_history: impl Fn() + Send + Sync + 'static) -> Self {
        let shared = Arc::new(Shared {
            hold_enabled: AtomicBool::new(hold_enabled),
            hold_ms: AtomicU64::new(hold_ms),
            combo: Mutex::new(None),
            hold: Mutex::new(Hold::default()),
            tap: AtomicPtr::new(ptr::null_mut()),
            open_history: Box::new(open_history),
        });
        let tap_shared = shared.clone();
        thread::spawn(move || run_tap(tap_shared));
        Self { shared }
    }

    pub fn set_hold(&self, enabled: bool, milliseconds: u64) {
        self.shared.hold_enabled.store(enabled, Ordering::Relaxed);
        self.shared.hold_ms.store(milliseconds, Ordering::Relaxed);
    }

    pub fn set_combo(&self, combo: Option<Combo>) {
        *self.shared.combo.lock().unwrap_or_else(|error| error.into_inner()) = combo;
    }
}

fn run_tap(shared: Arc<Shared>) {
    let mask: CGEventMask = (1 << CGEventType::KeyDown.0) | (1 << CGEventType::KeyUp.0) | (1 << CGEventType::FlagsChanged.0);
    let tap = loop {
        // SAFETY: the callback matches CGEventTapCallBack and `shared` outlives the tap (the
        // Arc is leaked into it; the tap lives as long as the app).
        let tap = unsafe {
            CGEvent::tap_create(
                CGEventTapLocation::SessionEventTap,
                CGEventTapPlacement::HeadInsertEventTap,
                CGEventTapOptions::Default,
                mask,
                Some(callback),
                Arc::into_raw(shared.clone()) as *mut c_void,
            )
        };
        match tap {
            Some(tap) => break tap,
            None => {
                // SAFETY: balances the Arc::into_raw above when no tap took it.
                unsafe { drop(Arc::from_raw(Arc::as_ptr(&shared))) };
                thread::sleep(Duration::from_secs(2));
            }
        }
    };
    shared.tap.store(CFRetained::as_ptr(&tap).as_ptr(), Ordering::Relaxed);
    let Some(source) = CFMachPort::new_run_loop_source(None, Some(&tap), 0) else {
        return;
    };
    let Some(run_loop) = CFRunLoop::current() else {
        return;
    };
    run_loop.add_source(Some(&source), unsafe { kCFRunLoopCommonModes });
    CGEvent::tap_enable(&tap, true);
    CFRunLoop::run();
}

unsafe extern "C-unwind" fn callback(
    _proxy: CGEventTapProxy,
    kind: CGEventType,
    event: NonNull<CGEvent>,
    user_info: *mut c_void,
) -> *mut CGEvent {
    // SAFETY: user_info is the leaked Arc<Shared> from run_tap. ManuallyDrop keeps that
    // reference: the tap still owns it after this call.
    let shared = std::mem::ManuallyDrop::new(unsafe { Arc::from_raw(user_info as *const Shared) });
    let pass = event.as_ptr();
    if kind == CGEventType::TapDisabledByTimeout || kind == CGEventType::TapDisabledByUserInput {
        let tap = shared.tap.load(Ordering::Relaxed);
        if let Some(tap) = unsafe { tap.as_ref() } {
            CGEvent::tap_enable(tap, true);
        }
        return pass;
    }
    let event_ref = unsafe { event.as_ref() };
    if CGEvent::integer_value_field(Some(event_ref), CGEventField::EventSourceUserData) == OWN_EVENT {
        return pass;
    }
    let key = CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventKeycode) as CGKeyCode;
    let flags = CGEvent::flags(Some(event_ref)).bits() & MODIFIERS;
    let repeat = CGEvent::integer_value_field(Some(event_ref), CGEventField::KeyboardEventAutorepeat) != 0;
    let decision = decide(&shared, kind, key, flags, repeat);
    if key == KEY_V || kind == CGEventType::FlagsChanged {
        crate::debug!("tap type {} key {key} flags {flags:#x} repeat {repeat} -> {decision:?}", kind.0);
    }
    let swallow = match decision {
        Decision::Pass => false,
        Decision::Swallow => true,
        Decision::Open => {
            (shared.open_history)();
            true
        }
        Decision::Paste => {
            post_command_v();
            true
        }
    };
    if swallow { ptr::null_mut() } else { pass }
}

#[derive(Debug, PartialEq)]
enum Decision {
    Pass,
    Swallow,
    Open,
    Paste,
}

fn decide(shared: &Arc<Shared>, kind: CGEventType, key: CGKeyCode, flags: u64, repeat: bool) -> Decision {
    let mut hold = shared.hold.lock().unwrap_or_else(|error| error.into_inner());
    if kind == CGEventType::KeyDown {
        let combo = *shared.combo.lock().unwrap_or_else(|error| error.into_inner());
        if combo == Some(Combo { key, flags }) {
            return if repeat { Decision::Swallow } else { Decision::Open };
        }
        let command_v = key == KEY_V && flags == CGEventFlags::MaskCommand.bits();
        if !command_v || !shared.hold_enabled.load(Ordering::Relaxed) {
            return Decision::Pass;
        }
        let now = std::time::Instant::now();
        let recent = hold.last_down.replace(now).is_some_and(|last| now - last < REPEAT_GAP);
        if hold.pressed && (repeat || recent) {
            return Decision::Swallow;
        }
        if repeat {
            return Decision::Pass;
        }
        hold.pressed = true;
        hold.opened = false;
        hold.generation += 1;
        let generation = hold.generation;
        let delay = Duration::from_millis(shared.hold_ms.load(Ordering::Relaxed));
        let shared = Arc::clone(shared);
        thread::spawn(move || {
            thread::sleep(delay);
            let mut hold = shared.hold.lock().unwrap_or_else(|error| error.into_inner());
            crate::debug!("hold timer: pressed {} opened {} generation {} of {}", hold.pressed, hold.opened, generation, hold.generation);
            if hold.pressed && !hold.opened && hold.generation == generation {
                hold.opened = true;
                drop(hold);
                (shared.open_history)();
            }
        });
        return Decision::Swallow;
    }
    if kind == CGEventType::KeyUp && key == KEY_V && hold.pressed {
        hold.pressed = false;
        hold.last_down = None;
        hold.generation += 1;
        return if hold.opened { Decision::Swallow } else { Decision::Paste };
    }
    if kind == CGEventType::FlagsChanged && hold.pressed && !hold.opened && flags & CGEventFlags::MaskCommand.bits() == 0 {
        // ⌘ let go before the hold time: this is a paste, made when V comes up.
        hold.generation += 1;
    }
    Decision::Pass
}

/// Whether a modifier is held that would turn ⌘V into another shortcut.
pub fn other_modifier_held() -> bool {
    let others = NSEventModifierFlags::Shift | NSEventModifierFlags::Option | NSEventModifierFlags::Control;
    NSEvent::modifierFlags_class().intersects(others)
}

/// Presses ⌘V in the frontmost app (needs Accessibility).
pub fn post_command_v() {
    for down in [true, false] {
        if let Some(event) = CGEvent::new_keyboard_event(None, KEY_V, down) {
            CGEvent::set_flags(Some(&event), CGEventFlags::MaskCommand);
            CGEvent::set_integer_value_field(Some(&event), CGEventField::EventSourceUserData, OWN_EVENT);
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
        }
    }
}

/// The virtual key code of a letter, digit or punctuation key on the ANSI layout.
pub fn key_code(key: char) -> Option<CGKeyCode> {
    const KEYS: &str = "asdfhgzxcv\0bqweryt123465=97-80]ou[ip\0lj'k;\\,/nm.";
    if let Some(index) = KEYS.find(key.to_ascii_lowercase()) {
        return Some(index as CGKeyCode);
    }
    (key == '`').then_some(50)
}

/// Modifier flags for [command, control, option, shift].
pub fn modifier_flags(modifiers: [bool; 4]) -> u64 {
    [CGEventFlags::MaskCommand, CGEventFlags::MaskControl, CGEventFlags::MaskAlternate, CGEventFlags::MaskShift]
        .into_iter()
        .zip(modifiers)
        .filter(|(_, on)| *on)
        .fold(0, |flags, (flag, _)| flags | flag.bits())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shared() -> Arc<Shared> {
        Arc::new(Shared {
            hold_enabled: AtomicBool::new(true),
            hold_ms: AtomicU64::new(10_000),
            combo: Mutex::new(Some(Combo { key: KEY_V, flags: modifier_flags([true, false, true, false]) })),
            hold: Mutex::new(Hold::default()),
            tap: AtomicPtr::new(ptr::null_mut()),
            open_history: Box::new(|| {}),
        })
    }

    const COMMAND: u64 = CGEventFlags::MaskCommand.bits();

    #[test]
    fn a_quick_command_v_pastes_on_key_up() {
        let shared = shared();
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, false), Decision::Swallow);
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, true), Decision::Swallow);
        assert_eq!(decide(&shared, CGEventType::KeyUp, KEY_V, COMMAND, false), Decision::Paste);
        // Other keys and plain V are untouched.
        assert_eq!(decide(&shared, CGEventType::KeyDown, 8, COMMAND, false), Decision::Pass);
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, 0, false), Decision::Pass);
        assert_eq!(decide(&shared, CGEventType::KeyUp, KEY_V, 0, false), Decision::Pass);
    }

    #[test]
    fn repeats_without_the_autorepeat_flag_keep_the_hold() {
        let shared = shared();
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, false), Decision::Swallow);
        let generation = shared.hold.lock().unwrap().generation;
        for _ in 0..5 {
            assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, false), Decision::Swallow);
        }
        assert_eq!(shared.hold.lock().unwrap().generation, generation, "the hold timer was restarted");
        assert_eq!(decide(&shared, CGEventType::KeyUp, KEY_V, COMMAND, false), Decision::Paste);
    }

    #[test]
    fn a_held_command_v_opens_once_and_swallows_the_key_up() {
        let shared = shared();
        decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, false);
        shared.hold.lock().unwrap().opened = true; // the timer fired
        assert_eq!(decide(&shared, CGEventType::KeyUp, KEY_V, COMMAND, false), Decision::Swallow);
    }

    #[test]
    fn the_key_shortcut_opens_and_hold_can_be_switched_off() {
        let shared = shared();
        let option_command = modifier_flags([true, false, true, false]);
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, option_command, false), Decision::Open);
        shared.hold_enabled.store(false, Ordering::Relaxed);
        assert_eq!(decide(&shared, CGEventType::KeyDown, KEY_V, COMMAND, false), Decision::Pass);
    }

    #[test]
    fn maps_keys_to_ansi_key_codes() {
        assert_eq!(key_code('a'), Some(0));
        assert_eq!(key_code('V'), Some(9));
        assert_eq!(key_code('1'), Some(18));
        assert_eq!(key_code('/'), Some(44));
        assert_eq!(key_code('`'), Some(50));
    }
}
