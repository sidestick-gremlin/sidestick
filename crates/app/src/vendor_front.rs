//! D25's watcher (DESIGN.md "The doctor" point 9, step 2): one foreground watcher for the app's life, On and Off, any
//! profile, recording when a maker's program that restarts its devices (VPC_JOY_SETUP.exe) is in front; the doctor's
//! dropout count reads it (`sidestick_doctor::vendor_front`, the pure part). Its own thread: a hook on front changes and
//! a 250 ms recheck, nothing on the input path.

use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Mutex, Once};
use std::time::{Duration, Instant};

use sidestick_core::brand::{Brand, Role, whose};
use sidestick_doctor::vendor_front::{Excuse, FrontHistory};
use sidestick_game_detect::windows::Watcher;

use crate::session_log;

static HISTORY: Mutex<Option<FrontHistory>> = Mutex::new(None);
static STARTED: Once = Once::new();

fn history<T>(f: impl FnOnce(&mut FrontHistory) -> T) -> T {
    let mut h = HISTORY
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    f(h.get_or_insert_with(FrontHistory::default))
}

/// Starts the watcher, once per process (the window and `run` both call it). Not started (a test, a command that
/// doesn't watch devices): every dropout counts, as before D25.
pub fn start() {
    STARTED.call_once(|| {
        let spawned = std::thread::Builder::new()
            .name("maker app watch".into())
            .spawn(watch);
        if let Err(e) = spawned {
            session_log::quiet(&format!(
                "vendor front: not started ({e}): every dropout counts"
            ));
        }
    });
}

/// The watcher's loop: restarted after a crash, a little later each time (1 s, then up to a minute), what was in
/// front forgotten meanwhile (it fails towards counting).
fn watch() {
    let mut wait = Duration::from_secs(1);
    loop {
        let mut watcher = Watcher::start();
        let started = Instant::now();
        loop {
            match watcher.changes.recv_timeout(Duration::from_secs(1)) {
                Ok(program) => {
                    let brand =
                        program.and_then(|p| whose(&p.name, Role::RestartsDevice).map(|b| (b, p)));
                    let came =
                        history(|h| h.front(brand.as_ref().map(|(b, _)| *b), Instant::now()));
                    if let Some((_, p)) = brand.filter(|_| came) {
                        session_log::quiet(&format!("vendor front: {} in front", p.name));
                    }
                }
                Err(RecvTimeoutError::Timeout) if !watcher.crashed() => {}
                Err(_) => break,
            }
        }
        history(|h| h.lost(Instant::now()));
        session_log::quiet(&format!(
            "vendor front: the watcher stopped, again in {} s",
            wait.as_secs()
        ));
        drop(watcher);
        std::thread::sleep(wait);
        // Long enough running: the next crash starts again from 1 s.
        wait = if started.elapsed() > Duration::from_secs(60) {
            Duration::from_secs(1)
        } else {
            (wait * 2).min(Duration::from_secs(60))
        };
    }
}

/// A device with that vendor ID left at `left`: whether its maker's restarting program was in front then. None: a
/// maker with no such program (nothing to excuse, it counts).
pub fn excuse(vid: u16, left: Instant) -> Option<(Brand, Excuse)> {
    let brand = Brand::of(vid)?;
    brand.programs_with(Role::RestartsDevice).next()?;
    Some((brand, history(|h| h.excuse(brand, left))))
}

/// Tests: what was in front, as the watcher would have recorded it.
#[cfg(test)]
pub fn seed(brand: Option<Brand>, at: Instant) {
    history(|h| h.front(brand, at));
}

/// Tests: what [`seed`] recorded, forgotten when this goes (a test's end, a panic too), so no later test's dropout is
/// excused by it.
#[cfg(test)]
pub struct Seeded;

#[cfg(test)]
impl Drop for Seeded {
    fn drop(&mut self) {
        *HISTORY
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = None;
    }
}
