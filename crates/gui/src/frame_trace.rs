//! The frame trace, for the main window starving while the live output gets input: with `SIDESTICK_FRAME_TRACE` set,
//! every frame of each window is timed on the UI thread both windows share, and every [`BUCKET`] one line sums them up
//! for the session log:
//!
//! `frames 250 ms: main 3 (ui 2.1 ms, after 14.0 ms) · live 21 (ui 30.4 ms, after 201.3 ms) · idle 2.2 ms`
//!
//! - **ui**: inside our own drawing code for that window (the frame's work);
//! - **after**: from the end of that window's drawing to the thread's next frame, any window: eframe painting it and
//!   presenting it (`get_current_texture`, the present's wait under the game's GPU load), plus any idle time, which
//!   can't be told apart from here. While the thread is busy every millisecond (starving), it's the present;
//! - **idle**: the gaps longer than [`IDLE`] (the thread waiting for events), left out of "after".
//!
//! Off (the default), one relaxed load per frame. Pure: tested anywhere; the app takes the lines.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// One line per this long.
pub const BUCKET: Duration = Duration::from_millis(250);
/// A gap after a frame longer than this is the thread waiting for events, not drawing: counted as idle.
pub const IDLE: Duration = Duration::from_millis(100);
/// The most lines kept for the app to take (it takes them twice a second).
const MOST: usize = 64;

/// Which window a frame is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Window {
    Main,
    Live,
}

impl Window {
    fn index(self) -> usize {
        match self {
            Self::Main => 0,
            Self::Live => 1,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq)]
struct Counts {
    frames: u32,
    ui: Duration,
    after: Duration,
}

#[derive(Debug, Default)]
struct State {
    bucket_start: Option<Instant>,
    /// The frames drawing now, innermost last: its window and start. More than one when a window is drawn inside
    /// another's frame (the live output, an immediate viewport): the outer's `ui` then
    /// includes the inner's.
    current: Vec<(Window, Instant)>,
    /// The last frame that ended: its window and end, until the next frame starts.
    ended: Option<(Window, Instant)>,
    counts: [Counts; 2],
    /// Per window, what asked for its frames (egui's repaint causes, `file:line`), and how many times.
    causes: [std::collections::BTreeMap<String, u32>; 2],
    idle: Duration,
    lines: Vec<String>,
}

impl State {
    fn start(&mut self, w: Window, now: Instant) {
        if let Some((prev, end)) = self.ended.take() {
            let gap = now.saturating_duration_since(end);
            match gap > IDLE {
                true => self.idle += gap,
                false => self.counts[prev.index()].after += gap,
            }
        }
        let start = *self.bucket_start.get_or_insert(now);
        if now.saturating_duration_since(start) >= BUCKET {
            self.close(now.saturating_duration_since(start));
            self.bucket_start = Some(now);
        }
        self.counts[w.index()].frames += 1;
        self.current.push((w, now));
    }

    fn end(&mut self, now: Instant) {
        if let Some((w, start)) = self.current.pop() {
            self.counts[w.index()].ui += now.saturating_duration_since(start);
            self.ended = Some((w, now));
        }
    }

    fn close(&mut self, length: Duration) {
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        let part = |name: &str, c: &Counts| {
            format!(
                "{name} {} (ui {:.1} ms, after {:.1} ms)",
                c.frames,
                ms(c.ui),
                ms(c.after)
            )
        };
        let mut line = format!(
            "frames {:.0} ms: {} · {} · idle {:.1} ms",
            ms(length),
            part("main", &self.counts[0]),
            part("live", &self.counts[1]),
            ms(self.idle)
        );
        for (name, causes) in ["main", "live"].iter().zip(&self.causes) {
            if !causes.is_empty() {
                let list: Vec<String> = causes.iter().map(|(c, n)| format!("{c} ×{n}")).collect();
                line.push_str(&format!(" · {name} asked by {}", list.join(", ")));
            }
        }
        if self.lines.len() < MOST {
            self.lines.push(line);
        }
        self.counts = Default::default();
        self.causes = Default::default();
        self.idle = Duration::ZERO;
    }
}

/// The trace, shared by the windows (one UI thread) and read by the app.
#[derive(Debug)]
pub struct FrameTrace {
    on: AtomicBool,
    state: Mutex<State>,
}

impl Default for FrameTrace {
    /// On when `SIDESTICK_FRAME_TRACE` is set (any value).
    fn default() -> Self {
        Self::new(std::env::var_os("SIDESTICK_FRAME_TRACE").is_some())
    }
}

impl FrameTrace {
    pub fn new(on: bool) -> Self {
        Self {
            on: AtomicBool::new(on),
            state: Mutex::new(State::default()),
        }
    }

    pub fn is_on(&self) -> bool {
        self.on.load(Relaxed)
    }

    /// A frame of `window` starts; it ends when the guard drops (at the end of its drawing code).
    pub fn frame(&self, window: Window) -> FrameGuard<'_> {
        if self.is_on()
            && let Ok(mut s) = self.state.lock()
        {
            s.start(window, Instant::now());
        }
        FrameGuard { trace: self }
    }

    /// What asked for this frame of `window` (egui's `repaint_causes`, read at the frame's start): counted until the
    /// bucket's line. None, an input or a first frame.
    pub fn causes(&self, window: Window, causes: impl IntoIterator<Item = String>) {
        if self.is_on()
            && let Ok(mut s) = self.state.lock()
        {
            for c in causes {
                *s.causes[window.index()].entry(c).or_insert(0) += 1;
            }
        }
    }

    fn end(&self) {
        if self.is_on()
            && let Ok(mut s) = self.state.lock()
        {
            s.end(Instant::now());
        }
    }

    /// The lines written since the last take, for the session log.
    pub fn take(&self) -> Vec<String> {
        if !self.is_on() {
            return Vec::new();
        }
        (self.state.lock().map(|mut s| std::mem::take(&mut s.lines))).unwrap_or_default()
    }
}

/// Ends its frame when dropped.
#[must_use]
#[derive(Debug)]
pub struct FrameGuard<'a> {
    trace: &'a FrameTrace,
}

impl Drop for FrameGuard<'_> {
    fn drop(&mut self) {
        self.trace.end();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    #[test]
    fn each_window_gets_its_frames_ui_and_after() {
        let mut s = State::default();
        let t = Instant::now();
        // main draws 2 ms, then 10 ms until live starts; live draws 5 ms, then 20 ms until main.
        s.start(Window::Main, t);
        s.end(t + ms(2));
        s.start(Window::Live, t + ms(12));
        s.end(t + ms(17));
        s.start(Window::Main, t + ms(37));
        s.end(t + ms(38));
        // A long gap: idle, not "after".
        s.start(Window::Live, t + ms(538));
        s.end(t + ms(539));
        assert_eq!(
            s.lines.len(),
            1,
            "the 250 ms bucket closed at the next frame"
        );
        assert_eq!(
            s.lines[0],
            "frames 538 ms: main 2 (ui 3.0 ms, after 10.0 ms) · live 1 (ui 5.0 ms, after 20.0 ms) · idle 500.0 ms"
        );
        assert_eq!(
            s.counts[1].frames, 1,
            "the new bucket starts with that frame"
        );
    }

    #[test]
    fn a_frame_inside_another_counts_for_both() {
        let mut s = State::default();
        let t = Instant::now();
        // The main frame from 0 to 10 ms, the live output's drawn inside it from 2 to 5 ms.
        s.start(Window::Main, t);
        s.start(Window::Live, t + ms(2));
        s.end(t + ms(5));
        s.end(t + ms(10));
        s.start(Window::Main, t + ms(300));
        assert_eq!(
            s.lines[0],
            "frames 300 ms: main 1 (ui 10.0 ms, after 0.0 ms) · live 1 (ui 3.0 ms, after 0.0 ms) · idle 290.0 ms"
        );
    }

    #[test]
    fn off_costs_nothing_and_says_nothing() {
        let trace = FrameTrace::new(false);
        drop(trace.frame(Window::Main));
        assert!(trace.take().is_empty());
        assert!(trace.state.lock().unwrap().bucket_start.is_none());
    }
}
