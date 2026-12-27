//! Pressing the paste shortcut only once the app it is meant for is really in front (macOS
//! and Windows; on Linux the X11 and GNOME Shell paths check for themselves).
use std::{
    cell::Cell,
    time::{Duration, Instant},
};

/// How often the front app and the held keys are looked at.
const CHECK: Duration = Duration::from_millis(10);
/// How long the app must have been in front, so its text field has the keyboard again.
const SETTLE: Duration = Duration::from_millis(40);
/// After this long nothing is pressed; the clip stays on the clipboard.
const LIMIT: Duration = Duration::from_secs(1);

#[derive(Debug, PartialEq)]
enum Step {
    Wait,
    Press,
    GiveUp,
}

struct Wait {
    started: Instant,
    ready_since: Option<Instant>,
}

impl Wait {
    fn new(now: Instant) -> Self {
        Self { started: now, ready_since: None }
    }

    /// `blocked`: a modifier is held that would turn the paste shortcut into another one.
    fn step(&mut self, now: Instant, in_front: bool, blocked: bool) -> Step {
        if in_front && !blocked {
            let since = *self.ready_since.get_or_insert(now);
            return if now - since >= SETTLE { Step::Press } else { Step::Wait };
        }
        self.ready_since = None;
        if now - self.started >= LIMIT { Step::GiveUp } else { Step::Wait }
    }
}

thread_local! {
    /// The newest paste: an older one still waiting stops, so nothing is pasted twice.
    static LATEST: Cell<u64> = const { Cell::new(0) };
}

/// Stops a paste that is still waiting: the person went on to something else.
pub fn cancel() {
    LATEST.set(LATEST.get() + 1);
}

/// Runs `press` once `in_front` holds and `blocked` doesn't, or `give_up` when that takes
/// too long. Checks from timers, so the interface keeps running; call it on the UI thread.
pub fn when_in_front(
    in_front: impl Fn() -> bool + 'static,
    blocked: impl Fn() -> bool + 'static,
    press: impl FnOnce() + 'static,
    give_up: impl FnOnce() + 'static,
) {
    let id = LATEST.get() + 1;
    LATEST.set(id);
    check(id, Wait::new(Instant::now()), in_front, blocked, press, give_up);
}

fn check(
    id: u64,
    mut wait: Wait,
    in_front: impl Fn() -> bool + 'static,
    blocked: impl Fn() -> bool + 'static,
    press: impl FnOnce() + 'static,
    give_up: impl FnOnce() + 'static,
) {
    if LATEST.get() != id {
        return;
    }
    match wait.step(Instant::now(), in_front(), blocked()) {
        Step::Press => press(),
        Step::GiveUp => give_up(),
        Step::Wait => slint::Timer::single_shot(CHECK, move || check(id, wait, in_front, blocked, press, give_up)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, milliseconds: u64) -> Instant {
        start + Duration::from_millis(milliseconds)
    }

    #[test]
    fn presses_once_the_app_has_settled_in_front() {
        let start = Instant::now();
        let mut wait = Wait::new(start);
        assert_eq!(wait.step(start, false, false), Step::Wait);
        assert_eq!(wait.step(at(start, 200), true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 230), true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 240), true, false), Step::Press);
    }

    #[test]
    fn losing_the_front_starts_the_settling_again() {
        let start = Instant::now();
        let mut wait = Wait::new(start);
        assert_eq!(wait.step(start, true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 30), false, false), Step::Wait);
        assert_eq!(wait.step(at(start, 50), true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 80), true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 90), true, false), Step::Press);
    }

    #[test]
    fn waits_for_held_modifiers() {
        let start = Instant::now();
        let mut wait = Wait::new(start);
        assert_eq!(wait.step(at(start, 500), true, true), Step::Wait);
        assert_eq!(wait.step(at(start, 600), true, false), Step::Wait);
        assert_eq!(wait.step(at(start, 640), true, false), Step::Press);
    }

    #[test]
    fn gives_up_after_a_second_without_pressing() {
        let start = Instant::now();
        let mut wait = Wait::new(start);
        assert_eq!(wait.step(at(start, 999), false, false), Step::Wait);
        assert_eq!(wait.step(at(start, 1000), false, false), Step::GiveUp);
        let mut held = Wait::new(start);
        assert_eq!(held.step(at(start, 1000), true, true), Step::GiveUp);
        // In front just in time: it may still settle.
        let mut late = Wait::new(start);
        assert_eq!(late.step(at(start, 990), true, false), Step::Wait);
        assert_eq!(late.step(at(start, 1030), true, false), Step::Press);
    }
}
