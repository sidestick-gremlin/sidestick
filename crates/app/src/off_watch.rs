//! The watchers while Off: a window slow while Off needs numbers to look at, and `run`'s minute `watch` lines are
//! written only while On. Once a minute while the engine is Off: the window's redraw delay, the GPU's use (whole, ours)
//! and our CPU, in the session log: the one `run` left, else one started for it. The window's drawing and GPU priority
//! as they change, as while On. While On, `run` writes its own lines: this one starts afresh at each Off.

use std::time::{Duration, Instant};

use sidestick_gui::model::EngineSide;

use crate::gpu_watch::GpuWatch;
use crate::session_log;
use crate::stats::Cpu;

/// How often a line is written.
const EVERY: Duration = Duration::from_secs(60);

pub struct OffWatch {
    /// Started at the first look while Off, dropped while On (`run` has its own).
    watching: Option<(GpuWatch, Cpu, Instant)>,
}

impl OffWatch {
    pub fn new() -> Self {
        Self { watching: None }
    }

    /// Called on each turn of the controller: `on` while the engine runs.
    pub fn look(&mut self, engine: &EngineSide, on: bool) {
        if on {
            self.watching = None;
            return;
        }
        let (gpu, cpu, since) = self.watching.get_or_insert_with(|| {
            session_log::ensure();
            // The window's redraws counted afresh from now; how it draws, said again in this log.
            let _ = engine.watch().take();
            if let Some(news) = engine.watch().news(true) {
                session_log::quiet(&format!("gui (Off): {news}"));
            }
            (GpuWatch::start(), Cpu::new(), Instant::now())
        });
        if let Some(change) = engine.watch().news(false) {
            session_log::quiet(&format!("gui (Off): {change}"));
        }
        // The frame trace (SIDESTICK_FRAME_TRACE, the starving's tests), Off too: its lines since the last look.
        for line in engine.watch().trace.take() {
            session_log::quiet(&format!("gui (Off): {line}"));
        }
        if since.elapsed() < EVERY {
            return;
        }
        let window = engine
            .watch()
            .take()
            .map(|r| format!("window {}", r.text()));
        let parts: Vec<String> = (window.into_iter())
            .chain(gpu.take_text())
            .chain(std::iter::once(format!("CPU {:.1} %", cpu.percent())))
            .collect();
        session_log::quiet(&format!("watch (last minute, Off): {}", parts.join(", ")));
        *since = Instant::now();
    }
}
