//! The live numbers of `run`: how long the profile logic takes per update ("thinking"), how long from the start of an
//! update to vJoy ("update → vJoy"; DirectInput's wake-up delay before it isn't in it, software can't see it), and the
//! CPU the app uses. Budget: thinking under 0.5 ms, update → vJoy under 2 ms, a few % of one core.
//!
//! Since the step skip (DESIGN.md "The step skip"), "thinking" counts every update, the skipped ones too (a compare,
//! ~3 µs): its average falls while the devices rest. The skipped share is shown beside it (`skip N %`).
//!
//! Plus the LED writes, timed on the LED thread (one write per board, ~3 ms, never on the input path): shown
//! only in a period that had some.
//!
//! Cheap by design: two or three clock readings per update (~30 ns each) and an average and a worst value per
//! period, no history kept. The session log gets them every minute; `run --stats` shows them on screen too.

use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::FILETIME;
use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};

/// An average and a worst duration, over a period.
#[derive(Debug, Default, Clone, Copy)]
pub struct Timing {
    count: u32,
    total: Duration,
    worst: Duration,
}

impl Timing {
    pub fn add(&mut self, took: Duration) {
        self.count += 1;
        self.total += took;
        self.worst = self.worst.max(took);
    }

    /// The average in ms, `None` when nothing was measured.
    pub fn average_ms(&self) -> Option<f64> {
        (self.count > 0).then(|| (self.total / self.count).as_secs_f64() * 1000.0)
    }

    /// `0.03 ms (worst 0.11)`, or `-` when nothing was measured.
    fn text(&self) -> String {
        if self.count == 0 {
            return "-".to_string();
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        format!(
            "{:.2} ms (worst {:.2})",
            ms(self.total / self.count),
            ms(self.worst)
        )
    }

    /// `0.03 (0.11) ms`: average (worst).
    fn short_text(&self) -> String {
        if self.count == 0 {
            return "-".to_string();
        }
        let ms = |d: Duration| d.as_secs_f64() * 1000.0;
        format!(
            "{:.2} ({:.2}) ms",
            ms(self.total / self.count),
            ms(self.worst)
        )
    }
}

/// The CPU the app used since the last reading, in % of one core.
#[derive(Debug)]
pub struct Cpu {
    since: Instant,
    used: Duration,
}

impl Cpu {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            used: cpu_used(),
        }
    }

    pub fn percent(&mut self) -> f64 {
        let (now, used) = (Instant::now(), cpu_used());
        let wall = now.duration_since(self.since).as_secs_f64();
        let percent = if wall > 0.0 {
            used.saturating_sub(self.used).as_secs_f64() / wall * 100.0
        } else {
            0.0
        };
        (self.since, self.used) = (now, used);
        percent
    }
}

/// The numbers of one period: the minute for the session log, the half second of the status line.
#[derive(Debug)]
pub struct Period {
    pub thinking: Timing,
    pub update_to_vjoy: Timing,
    pub led_writes: Timing,
    /// Press to find while On (App states, part 5): its time per update, only while the GUI asks.
    pub finding: Timing,
    /// The live output window (DESIGN.md "Live output display"): handing over what vJoy holds, only while open.
    pub live: Timing,
    /// The live views (DESIGN.md "GUI", point 8): handing over the axes and zones, only while the device view asks.
    pub views: Timing,
    /// The game telemetry: from a game's news to the step that read it, only while an add-on talks.
    pub game: Timing,
    /// Game commands sent and dropped (output to the game).
    pub commands: (u64, u64),
    /// Game axis values written to the add-ons (output to the game, its axes): only a change, never more than the add-ons
    /// take.
    pub axis_values: u64,
    /// The most macro runs standing at a wait on the game at once (IDEAS.md "The waits on the game"): a stuck one shows.
    pub waiting: usize,
    /// The step skip: updates whose step ran, and those whose step was skipped (nothing changed).
    stepped: u64,
    skipped: u64,
    cpu: Cpu,
}

impl Period {
    pub fn new() -> Self {
        Self {
            thinking: Timing::default(),
            update_to_vjoy: Timing::default(),
            led_writes: Timing::default(),
            finding: Timing::default(),
            live: Timing::default(),
            views: Timing::default(),
            game: Timing::default(),
            commands: (0, 0),
            axis_values: 0,
            waiting: 0,
            stepped: 0,
            skipped: 0,
            cpu: Cpu::new(),
        }
    }

    /// An update: its step ran, or was skipped.
    pub fn step(&mut self, stepped: bool) {
        if stepped {
            self.stepped += 1;
        } else {
            self.skipped += 1;
        }
    }

    /// `, 3400 of 4600 steps skipped`, when any was.
    fn skip_text(&self) -> String {
        if self.skipped == 0 {
            return String::new();
        }
        format!(
            ", {} of {} steps skipped",
            self.skipped,
            self.stepped + self.skipped
        )
    }

    /// `thinking 0.03 ms (worst 0.11), update → vJoy 0.25 ms (worst 1.20), CPU 1.8 %`, and a new period starts.
    pub fn take_text(&mut self) -> String {
        let mut text = text(&self.thinking, &self.update_to_vjoy, self.cpu.percent());
        text += &self.skip_text();
        if self.led_writes.count > 0 {
            text += &format!(
                ", LED writes {} × {}",
                self.led_writes.count,
                self.led_writes.text()
            );
        }
        if self.finding.count > 0 {
            text += &format!(", press to find {}", self.finding.text());
        }
        if self.live.count > 0 {
            text += &format!(", live output {}", self.live.text());
        }
        if self.views.count > 0 {
            text += &format!(", live views {}", self.views.text());
        }
        if self.waiting > 0 {
            let s = if self.waiting == 1 { "" } else { "s" };
            text += &format!(", up to {} macro{s} waiting on the game", self.waiting);
        }
        self.restart();
        text
    }

    /// The same for the status line, short: `think 0.03 (0.11) ms, update → vJoy 0.25 (1.20) ms, CPU 1.8 %`.
    pub fn take_short_text(&mut self) -> String {
        let mut text = short_text(&self.thinking, &self.update_to_vjoy, self.cpu.percent());
        if self.skipped > 0 {
            let total = self.stepped + self.skipped;
            text += &format!(", skip {:.0} %", self.skipped as f64 / total as f64 * 100.0);
        }
        if self.led_writes.count > 0 {
            text += &format!(", LED {}", self.led_writes.short_text());
        }
        if self.finding.count > 0 {
            text += &format!(", find {}", self.finding.short_text());
        }
        if self.live.count > 0 {
            text += &format!(", live {}", self.live.short_text());
        }
        if self.views.count > 0 {
            text += &format!(", views {}", self.views.short_text());
        }
        if self.game.count > 0 {
            text += &format!(", game {}", self.game.short_text());
        }
        if self.commands != (0, 0) {
            let (sent, dropped) = self.commands;
            text += &format!(", commands {sent} sent, {dropped} dropped");
        }
        if self.axis_values > 0 {
            text += &format!(", axes {} sent", self.axis_values);
        }
        if self.waiting > 0 {
            text += &format!(", waiting {}", self.waiting);
        }
        self.restart();
        text
    }

    /// For the GUI: the average thinking time and the CPU since the last take, and a new period starts.
    pub fn take_numbers(&mut self) -> (Option<f64>, f64) {
        let numbers = (self.thinking.average_ms(), self.cpu.percent());
        self.restart();
        numbers
    }

    fn restart(&mut self) {
        self.thinking = Timing::default();
        self.update_to_vjoy = Timing::default();
        self.led_writes = Timing::default();
        self.finding = Timing::default();
        self.live = Timing::default();
        self.views = Timing::default();
        self.game = Timing::default();
        self.commands = (0, 0);
        self.axis_values = 0;
        self.waiting = 0;
        self.stepped = 0;
        self.skipped = 0;
    }
}

fn short_text(thinking: &Timing, update_to_vjoy: &Timing, cpu: f64) -> String {
    format!(
        "think {}, update → vJoy {}, CPU {cpu:.1} %",
        thinking.short_text(),
        update_to_vjoy.short_text()
    )
}

fn text(thinking: &Timing, update_to_vjoy: &Timing, cpu: f64) -> String {
    format!(
        "thinking {}, update → vJoy {}, CPU {cpu:.1} %",
        thinking.text(),
        update_to_vjoy.text()
    )
}

/// The app's memory in MB: its working set (Task Manager's details, "Working set"). 0 if Windows doesn't say.
pub fn memory_mb() -> f64 {
    let mut counters = PROCESS_MEMORY_COUNTERS {
        cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32,
        ..Default::default()
    };
    let ok = unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut counters, counters.cb) };
    if ok == 0 {
        return 0.0;
    }
    counters.WorkingSetSize as f64 / (1024.0 * 1024.0)
}

/// The CPU time (user and kernel) this process used so far.
fn cpu_used() -> Duration {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    let ok = unsafe {
        GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    if ok == 0 {
        return Duration::ZERO;
    }
    // 100 ns units.
    let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
    Duration::from_nanos((ticks(kernel) + ticks(user)) * 100)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_timing_says_its_average_and_worst() {
        let mut t = Timing::default();
        assert_eq!(t.text(), "-");
        t.add(Duration::from_micros(20));
        t.add(Duration::from_micros(40));
        t.add(Duration::from_micros(120));
        assert_eq!(t.text(), "0.06 ms (worst 0.12)");
    }

    #[test]
    fn the_text_has_every_number() {
        let mut thinking = Timing::default();
        thinking.add(Duration::from_micros(30));
        assert_eq!(
            text(&thinking, &Timing::default(), 1.84),
            "thinking 0.03 ms (worst 0.03), update → vJoy -, CPU 1.8 %"
        );
        assert_eq!(
            short_text(&thinking, &Timing::default(), 1.84),
            "think 0.03 (0.03) ms, update → vJoy -, CPU 1.8 %"
        );
    }

    #[test]
    fn cpu_is_measured() {
        let mut cpu = Cpu::new();
        // Burn a little CPU: the reading must see some, and stay a sane number.
        let start = Instant::now();
        let mut x = 0u64;
        while start.elapsed() < Duration::from_millis(50) {
            x = std::hint::black_box(x.wrapping_add(1));
        }
        let percent = cpu.percent();
        assert!(percent > 0.0 && percent < 1000.0, "{percent}");
    }

    #[test]
    fn macros_waiting_on_the_game_show_and_go_with_the_period() {
        let mut p = Period::new();
        assert!(!p.take_text().contains("waiting"), "none: nothing said");
        p.waiting = 2;
        assert!(
            p.take_text()
                .ends_with(", up to 2 macros waiting on the game")
        );
        assert!(!p.take_short_text().contains("waiting"), "a new period");
        p.waiting = 1;
        assert!(p.take_short_text().ends_with(", waiting 1"));
    }
}
