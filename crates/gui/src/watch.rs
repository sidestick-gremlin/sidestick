//! The window's own watchers (always on while SideStick is On):
//! how late the window draws once something asked it to (its lag behind the game), only while it has
//! the focus, and one-off lines about how it draws (the adapter, GPU or CPU, the GPU priority's answer). The GUI
//! writes them, the app takes them for the session log.
//!
//! Lock-free where the engine touches it: its wake-ups come from its own thread, the redraws are counted with
//! atomics. The one-off lines take a lock, a handful of times per session, never from the engine.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// No redraw asked for yet.
const NONE: u64 = u64::MAX;

#[derive(Debug)]
pub struct Watch {
    base: Instant,
    /// One of our windows had the focus at the last redraw.
    focused: AtomicBool,
    /// The earliest moment a redraw was due and hasn't happened yet, in nanoseconds since `base`.
    due: AtomicU64,
    draws: AtomicU64,
    total_us: AtomicU64,
    worst_us: AtomicU64,
    /// How it draws (the adapter, GPU or CPU), set once the window is open.
    drawing: Mutex<String>,
    /// Its GPU priority as Windows last answered.
    priority: Mutex<String>,
    /// One of the two changed since the last look.
    changed: AtomicBool,
    /// The frame trace (`SIDESTICK_FRAME_TRACE`): each window's frames, 250 ms at a time.
    pub trace: std::sync::Arc<crate::frame_trace::FrameTrace>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            base: Instant::now(),
            focused: AtomicBool::new(false),
            due: AtomicU64::new(NONE),
            draws: AtomicU64::new(0),
            total_us: AtomicU64::new(0),
            worst_us: AtomicU64::new(0),
            drawing: Mutex::new(String::new()),
            priority: Mutex::new(String::new()),
            changed: AtomicBool::new(false),
            trace: Default::default(),
        }
    }
}

/// The redraws of a period, while one of our windows had the focus.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Redraws {
    pub draws: u64,
    /// From the moment a redraw was due (woken by the engine, or its own next look) to the frame starting.
    pub average_ms: f64,
    pub worst_ms: f64,
}

impl Redraws {
    /// For the session log's minute line: `redraw delay 3.1 ms (worst 48.0 ms, 240 redraws)`.
    pub fn text(&self) -> String {
        format!(
            "redraw delay {:.1} ms (worst {:.1} ms, {} redraws)",
            self.average_ms, self.worst_ms, self.draws
        )
    }
}

impl Watch {
    fn nanos(&self, at: Instant) -> u64 {
        u64::try_from(at.saturating_duration_since(self.base).as_nanos()).unwrap_or(NONE - 1)
    }

    /// A redraw is due now (the engine woke the window up).
    pub fn woke(&self) {
        self.due_at(Instant::now());
    }

    /// The window asked to be redrawn after `after` (its own next look).
    pub fn due_after(&self, after: Duration) {
        self.due_at(Instant::now() + after);
    }

    /// A frame starts; `focused`: one of our windows has the focus.
    pub fn drawn(&self, focused: bool) {
        self.drawn_at(Instant::now(), focused);
    }

    fn due_at(&self, at: Instant) {
        // Out of focus, the window may wait as it likes (behind the game, in the tray): not counted.
        if self.focused.load(Relaxed) {
            self.due.fetch_min(self.nanos(at), Relaxed);
        }
    }

    fn drawn_at(&self, now: Instant, focused: bool) {
        let was = self.focused.swap(focused, Relaxed);
        let due = self.due.swap(NONE, Relaxed);
        if !(was && focused) || due == NONE {
            return;
        }
        let late_us = self.nanos(now).saturating_sub(due) / 1000;
        self.draws.fetch_add(1, Relaxed);
        self.total_us.fetch_add(late_us, Relaxed);
        self.worst_us.fetch_max(late_us, Relaxed);
    }

    /// The redraws since the last take, then counted afresh. None: no redraw with the focus.
    pub fn take(&self) -> Option<Redraws> {
        let draws = self.draws.swap(0, Relaxed);
        let total = self.total_us.swap(0, Relaxed);
        let worst = self.worst_us.swap(0, Relaxed);
        (draws > 0).then_some(Redraws {
            draws,
            average_ms: total as f64 / draws as f64 / 1000.0,
            worst_ms: worst as f64 / 1000.0,
        })
    }

    /// How the window draws (once, when it opens).
    pub fn set_drawing(&self, line: String) {
        if let Ok(mut d) = self.drawing.lock() {
            *d = line;
        }
        self.changed.store(true, Relaxed);
    }

    /// Its GPU priority, as Windows answered.
    pub fn set_priority(&self, line: String) {
        if let Ok(mut p) = self.priority.lock() {
            *p = line;
        }
        self.changed.store(true, Relaxed);
    }

    /// How the window draws and its GPU priority (`drawing: …; gpu priority: …`), for the session log: when
    /// `always` (its first lines: the log starts with Switch on, long after the window opened) or when either
    /// changed since the last look; None when there's nothing (yet) to say.
    pub fn news(&self, always: bool) -> Option<String> {
        let changed = self.changed.swap(false, Relaxed);
        let get = |m: &Mutex<String>| m.lock().map(|s| s.clone()).unwrap_or_default();
        let parts: Vec<String> = [get(&self.drawing), get(&self.priority)]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect();
        ((always || changed) && !parts.is_empty()).then(|| parts.join("; "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn counts_how_late_a_frame_starts_while_focused() {
        let w = Watch::default();
        let t = w.base;
        w.drawn_at(t, true);
        w.due_at(t + ms(10));
        w.drawn_at(t + ms(14), true);
        w.due_at(t + ms(20));
        w.due_at(t + ms(18)); // the earliest wins
        w.drawn_at(t + ms(38), true);
        let r = w.take().unwrap();
        assert_eq!(r.draws, 2);
        assert!((r.average_ms - 12.0).abs() < 0.01);
        assert!((r.worst_ms - 20.0).abs() < 0.01);
        assert_eq!(w.take(), None, "counted afresh");
    }

    #[test]
    fn early_frames_count_as_on_time() {
        let w = Watch::default();
        let t = w.base;
        w.drawn_at(t, true);
        w.due_at(t + ms(250));
        w.drawn_at(t + ms(5), true);
        assert_eq!(w.take().unwrap().worst_ms, 0.0);
    }

    #[test]
    fn out_of_focus_waits_are_not_counted() {
        let w = Watch::default();
        let t = w.base;
        w.drawn_at(t, false);
        w.due_at(t + ms(1));
        w.drawn_at(t + ms(5000), true); // focus back: nothing was due while away
        assert_eq!(w.take(), None);
        w.due_at(t + ms(5001));
        w.drawn_at(t + ms(9000), false); // lost the focus meanwhile
        assert_eq!(w.take(), None);
    }

    #[test]
    fn the_priority_is_said_once_per_change() {
        let w = Watch::default();
        w.set_drawing("drawing: WARP".into());
        w.set_priority("gpu priority: high".into());
        assert_eq!(
            w.news(true).as_deref(),
            Some("drawing: WARP; gpu priority: high")
        );
        assert_eq!(w.news(false), None, "already said");
        w.set_priority("gpu priority: normal".into());
        assert_eq!(
            w.news(false).as_deref(),
            Some("drawing: WARP; gpu priority: normal")
        );
        assert_eq!(w.news(false), None);
        assert_eq!(Watch::default().news(true), None, "the window not open yet");
    }
}
