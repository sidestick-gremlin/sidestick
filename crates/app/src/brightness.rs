//! The cockpit's brightness, as this app holds it (DESIGN.md "Brightness"): one level for the whole process, beside the
//! engine, so the title bar's slider moves it while Off too and `run` has it. An action or the slider changes it; the
//! Loupedeck's thread and the LED thread read it as they send. Kept in `settings.toml`, written once the hand stops, by the
//! device map's thread (never the engine's).

use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sidestick_core::bindings::Bindings;
use sidestick_core::brightness::Level;

/// The hand stopped: nothing moved for this long.
const SETTLED: Duration = Duration::from_secs(1);

static LEVEL: AtomicU8 = AtomicU8::new(10);
static UNSAVED: Mutex<Unsaved> = Mutex::new(Unsaved {
    moved: None,
    said: false,
});

/// What the settings file doesn't have yet.
struct Unsaved {
    /// When the level last moved, until it's saved.
    moved: Option<Instant>,
    /// A save failed and the session log says so: once, until one works.
    said: bool,
}

pub fn get() -> Level {
    Level::from(LEVEL.load(Ordering::Relaxed))
}

/// At the app's start: where it was left. Settings that don't read: full, their mistake said by whoever needs them.
pub fn start() {
    let level = crate::notify::load_settings().map_or(Level::FULL, |s| s.lights.brightness);
    LEVEL.store(level.get(), Ordering::Relaxed);
    sidestick_input::loupedeck::hub::set_brightness(level);
}

/// Steps asked for by the actions, up positive.
pub fn step(steps: i32) {
    // From where it is at this moment: a slider dragged meanwhile and a button never undo each other.
    let moved = |n: u8| Level::from(n).moved(steps).get();
    let old = LEVEL.update(Ordering::Relaxed, Ordering::Relaxed, moved);
    changed(old);
}

/// The slider.
pub fn set(level: Level) {
    changed(LEVEL.swap(level.get(), Ordering::Relaxed));
}

fn changed(old: u8) {
    let level = get();
    if old != level.get() {
        lock(&UNSAVED).moved = Some(Instant::now());
        sidestick_input::loupedeck::hub::set_brightness(level);
    }
}

fn lock(unsaved: &Mutex<Unsaved>) -> std::sync::MutexGuard<'_, Unsaved> {
    unsaved.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Saves the level once the hand stopped; `now`: whatever, the app ends.
pub fn save(now: bool) {
    let write = || {
        let level = get();
        crate::gui::edit_settings(|doc| crate::gui::set_brightness(doc, level))
    };
    if let Some(e) = save_with(&UNSAVED, now, Instant::now(), write) {
        crate::session_log::note(&format!("the brightness wasn't saved: {e}"));
    }
}

/// The save itself, at this moment. A failed one is tried again a second later. Returns what to say of it, the first time.
fn save_with(
    unsaved: &Mutex<Unsaved>,
    now: bool,
    at: Instant,
    write: impl FnOnce() -> Result<(), String>,
) -> Option<String> {
    // The lock let go before the file is written: a step never waits for the disk.
    let settled = |moved: &mut Instant| now || at.saturating_duration_since(*moved) >= SETTLED;
    lock(unsaved).moved.take_if(settled)?;
    let wrote = write();
    let mut unsaved = lock(unsaved);
    match wrote {
        Ok(()) => {
            unsaved.said = false;
            None
        }
        Err(e) => {
            // Moved again meanwhile: that moment stays.
            unsaved.moved.get_or_insert(at);
            (!std::mem::replace(&mut unsaved.said, true)).then_some(e)
        }
    }
}

/// A device on this PC can follow it (point 11): no sun and no action to add without one.
pub fn offered(bindings: &Bindings) -> bool {
    (bindings.devices.iter()).any(|b| {
        !b.not_used
            && sidestick_output::brand::follows_brightness(b.fingerprint.vid, b.fingerprint.pid)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FAILS: fn() -> Result<(), String> = || Err("the disk is full".to_string());
    const WORKS: fn() -> Result<(), String> = || Ok(());

    fn moved(at: Instant) -> Mutex<Unsaved> {
        Mutex::new(Unsaved {
            moved: Some(at),
            said: false,
        })
    }

    #[test]
    fn a_save_that_fails_is_tried_again_and_said_once() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let unsaved = moved(start);
        let never = || panic!("not yet");
        assert_eq!(save_with(&unsaved, false, at(900), never), None);
        let said = save_with(&unsaved, false, at(1000), FAILS);
        assert_eq!(said.as_deref(), Some("the disk is full"));
        // A second later, not at each look; nothing more in the log.
        assert_eq!(save_with(&unsaved, false, at(1050), never), None);
        let mut tried = false;
        let again = || {
            tried = true;
            FAILS()
        };
        assert_eq!(save_with(&unsaved, false, at(2000), again), None);
        assert!(tried);
        // The app ends: at once. Saved, nothing's left.
        let mut tried = false;
        let last = || {
            tried = true;
            WORKS()
        };
        assert_eq!(save_with(&unsaved, true, at(2050), last), None);
        assert!(tried);
        assert_eq!(save_with(&unsaved, true, at(9000), never), None);
        // It fails again another day: said again.
        lock(&unsaved).moved = Some(at(9000));
        assert!(save_with(&unsaved, false, at(10_000), FAILS).is_some());
    }

    #[test]
    fn moved_while_a_save_fails_the_hand_is_waited_for() {
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let unsaved = moved(start);
        let slow = || {
            lock(&unsaved).moved = Some(at(1400));
            FAILS()
        };
        assert!(save_with(&unsaved, false, at(1000), slow).is_some());
        assert_eq!(lock(&unsaved).moved, Some(at(1400)));
    }
}
