//! The Windows side: the foreground watcher, the launchers' libraries, the process helpers they need, and
//! [`watch_games`] for an app that only wants game entered / left.

pub mod foreground;
pub mod library;
pub mod process;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

pub use foreground::{Watcher, visible_programs};
pub use library::Launchers;

use crate::{ForegroundSource, GameEvent, GameEvents};

/// How soon a second crash of the watcher stops [`watch_games`] (the same rule as SideStick' `run`).
const RESTART_WINDOW: Duration = Duration::from_secs(60);

/// Calls `on_event` on a thread of its own each time one of the games (exe patterns, [`crate::exe`]) comes to the
/// front or leaves it, until dropped. A crashed watcher is started again once; a second crash within a minute ends
/// it with [`GameEvent::WatcherStopped`] (a watcher that always crashes would fill the host's crash files).
pub fn watch_games<F>(patterns: Vec<String>, mut on_event: F) -> GameWatch
where
    F: FnMut(GameEvent) + Send + 'static,
{
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let handle = thread::Builder::new()
        .name("game events".into())
        .spawn(move || {
            let mut events = GameEvents::new(patterns);
            let mut watcher = Watcher::start();
            let mut last_crash = None;
            while !stopped.load(Ordering::Relaxed) {
                for front in watcher.take_changes() {
                    for event in events.front(front.as_ref()) {
                        on_event(event);
                    }
                }
                if watcher.crashed() {
                    for event in events.front(None) {
                        on_event(event);
                    }
                    if !may_restart(&mut last_crash, Instant::now()) {
                        on_event(GameEvent::WatcherStopped);
                        return;
                    }
                    watcher = Watcher::start();
                }
                thread::sleep(Duration::from_millis(50));
            }
        })
        .ok();
    GameWatch { stop, handle }
}

/// After a crash at `now`: whether to start the watcher again (no other crash within [`RESTART_WINDOW`]).
fn may_restart(last_crash: &mut Option<Instant>, now: Instant) -> bool {
    if last_crash.is_some_and(|t| now.duration_since(t) < RESTART_WINDOW) {
        return false;
    }
    *last_crash = Some(now);
    true
}

/// Stops [`watch_games`] when dropped.
#[derive(Debug)]
pub struct GameWatch {
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl Drop for GameWatch {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_watcher_is_restarted_once_a_minute_at_most() {
        let start = Instant::now();
        let mut last = None;
        assert!(may_restart(&mut last, start));
        assert!(!may_restart(&mut last, start + Duration::from_secs(30)));
        // Stopped by then in `watch_games`; the rule itself starts over after a quiet minute.
        let mut last = Some(start);
        assert!(may_restart(&mut last, start + RESTART_WINDOW));
    }
}
