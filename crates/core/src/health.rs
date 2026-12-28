//! Live health, its first case: spikes (DESIGN.md "Live health, its first case"; EDGE_CASES H17, H18). An axis that
//! sends **one reading far off and straight back** (a WarBRD `ry`, a Hall-effect grip's firmware): watched
//! for free on every report of a calibrated device, counted per axis, and, on the user's yes ("Filter spikes"),
//! held one report so the rest of the engine never sees it.
//!
//! Everything here is on the device's raw scale, -1 … 1, **ahead of the calibration** (its noise filter would hold a
//! spike's return as noise; zones and conditions read clean values).
//!
//! - [`is_jump`], [`came_back`]: **the one definition** of a spike, shared by the watch, the filter and the
//!   calibration's hands off (point 11: one place to tune).
//! - [`SpikeWatch`]: one device's watch and filter while On.
//! - [`tick_of`]: a device's tick (H18) from its calibration's report rate: how long a held jump may wait.

use std::time::Duration;

use crate::input::Axis;

/// A spike's jump: 30 % of the travel or more in one reading (raw: 0.6 on -1 … 1). No hand does that: a hard flick of a
/// mini-stick moves 11 % at most between two reports (raw HID).
pub const JUMP: f64 = 0.6;
/// The reading after it back within 10 % of where it started (raw: 0.2).
pub const BACK: f64 = 0.2;
/// "The device's other axes stayed still in that report" (point 1, a flick is not a spike): none of them moved more
/// than 2.5 % of the travel (raw: 0.05). From recordings of a real stick: under a spike the other axes moved
/// 0.6 % at most, a bump included; a main stick in hard use 1.6 % at most between two reports, so a spike during a
/// maneuver still counts; a flick moves the stick's other axis up to 11 %.
pub const STILL: f64 = 0.05;
/// The tick of a device whose calibration didn't measure its rate: the slowest common one, 125 Hz.
pub const FALLBACK_TICK: Duration = Duration::from_millis(8);
/// A held jump waits for the device's next report this many ticks at most (point 4).
pub const TICKS_HELD: u32 = 2;
/// ... plus this, for the engine to wake and read it (one of the WarBRD's 15 spikes came back
/// 4.002 ms after its jump, two ticks and 2 µs: it got through).
pub const HOLD_MARGIN: Duration = Duration::from_millis(1);

/// Whether going from `before` to `now` on one axis, the device's other axes moving `others` at most in that same
/// report, is a spike's jump (point 1).
pub fn is_jump(before: f64, now: f64, others: f64) -> bool {
    (now - before).abs() >= JUMP && others < STILL
}

/// Whether the reading after a jump, `now`, is back where the jump started, `before`.
pub fn came_back(before: f64, now: f64) -> bool {
    (now - before).abs() <= BACK
}

/// A spike seen by a poll faster than the device's reports shows the same reading a few times before it's back: a run
/// of the same reading this long at most, from the jump to the reading back, is still one spike (the watch's hold,
/// [`TICKS_HELD`] ticks of the slowest device plus [`HOLD_MARGIN`], rounded up). Longer is something held: a hand.
pub const RUN_MOST: Duration = Duration::from_millis(20);

/// The calibration's and the checkup's hands off (DESIGN.md "Live health", point 11): which readings are a spike,
/// by the watch's own definition ([`is_jump`] with the device's other axes still, [`came_back`]), so they're left out
/// and every other reading counts (no trim by share). `times`: each poll's; `columns`: each axis's reading at each
/// poll (every axis read at every poll, the same length as `times`; one that isn't is looked at alone). A run of the
/// same reading after the jump (a report polled again) is part of the spike while it's back within [`RUN_MOST`].
/// Returns, per column, which readings to leave out.
pub fn spike_readings(times: &[Duration], columns: &[&[f64]]) -> Vec<Vec<bool>> {
    let aligned = |c: &[f64]| c.len() == times.len();
    (columns.iter().enumerate())
        .map(|(k, col)| {
            let mut out = vec![false; col.len()];
            if !aligned(col) {
                return out;
            }
            // How far the device's other axes moved into poll `i`.
            let others = |i: usize| {
                (columns.iter().enumerate())
                    .filter(|&(j, c)| j != k && aligned(c))
                    .map(|(_, c)| (c[i] - c[i - 1]).abs())
                    .fold(0.0, f64::max)
            };
            let mut i = 1;
            while i < col.len() {
                let (before, now) = (col[i - 1], col[i]);
                if !is_jump(before, now, others(i)) {
                    i += 1;
                    continue;
                }
                let mut back = i + 1;
                while back < col.len() && col[back] == now && times[back] - times[i] <= RUN_MOST {
                    back += 1;
                }
                if back < col.len()
                    && times[back] - times[i] <= RUN_MOST
                    && came_back(before, col[back])
                {
                    out[i..back].iter_mut().for_each(|o| *o = true);
                    // The reading back is a jump from the spike: not one of its own.
                    i = back + 1;
                } else {
                    i += 1;
                }
            }
            out
        })
        .collect()
}

/// A device's tick (H18): the shortest gap between two of its reports. A Virpil reports on change, so it has no fixed
/// interval, but while moving every report changes something: its calibration's report rate (the busiest window,
/// while moving) is one report per tick. None (calibrated before the rate was measured, or too few changes):
/// [`FALLBACK_TICK`].
pub fn tick_of(rate_hz: Option<u32>) -> Duration {
    match rate_hz {
        Some(hz) if hz > 0 => Duration::from_secs(1) / hz,
        _ => FALLBACK_TICK,
    }
}

/// One axis's spikes this session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SpikeCounts {
    /// Every spike seen, filtered or not.
    pub caught: u32,
    /// Of them, dropped by the filter: the engine never saw them.
    pub dropped: u32,
    /// Of them, let through by the filter at its deadline (the device sent nothing in time) and only then seen to be
    /// a spike: "a treated issue still reads through" (point 10).
    pub got_through: u32,
    /// Of them, the jump reached exactly an end (-1 or 1): the shape seen on a WarBRD, noted to learn from
    /// (point 1: the definition stays general).
    pub at_end: u32,
}

/// A jump waiting for the device's next report.
#[derive(Debug, Clone, Copy)]
struct Pending {
    axis: usize,
    from: f64,
    to: f64,
    /// Filtered: the engine keeps reading `from` until it's settled.
    held: bool,
    /// When a held jump passes if no report came (`now` + [`TICKS_HELD`] ticks + [`HOLD_MARGIN`]).
    deadline: Duration,
}

/// One device's spike watch and filter while On (built at Switch on and when the device comes back, as its
/// [`crate::calibration::Calibrator`]). Call [`SpikeWatch::at_wake`] at each wake of the engine with the device's
/// **new report** if it sent one (not a repeat: the engine wakes for any device), then read each axis through
/// [`SpikeWatch::pass`].
///
/// Cost: a compare per watched axis per report; the other axes are looked at only once a jump shows up.
#[derive(Debug, Clone)]
pub struct SpikeWatch {
    watched: [bool; 8],
    filtered: [bool; 8],
    hold_for: Duration,
    /// Every axis's reading in the device's last report (all of them: "the other axes stayed still").
    last: [Option<f64>; 8],
    pending: Option<Pending>,
    /// A held jump let through at its deadline: (axis, where it started), settled by the next report.
    late: Option<(usize, f64)>,
    counts: [SpikeCounts; 8],
    /// Every spike caught on any axis: how a caller sees, for the price of one compare, that a count changed.
    caught: u32,
}

impl SpikeWatch {
    /// `axes`: the watched axes (a calibrated device's calibrated ones), each with whether
    /// "Filter spikes" is on for it. `tick`: the device's ([`tick_of`]).
    pub fn new(axes: impl IntoIterator<Item = (Axis, bool)>, tick: Duration) -> Self {
        let (mut watched, mut filtered) = ([false; 8], [false; 8]);
        for (axis, filter) in axes {
            watched[index(axis)] = true;
            filtered[index(axis)] = filter;
        }
        Self {
            watched,
            filtered,
            hold_for: tick * TICKS_HELD + HOLD_MARGIN,
            last: [None; 8],
            pending: None,
            late: None,
            counts: [SpikeCounts::default(); 8],
            caught: 0,
        }
    }

    /// Whether no axis is watched: such a device costs nothing.
    pub fn is_empty(&self) -> bool {
        !self.watched.contains(&true)
    }

    /// A new report from the device, at `now` (any clock that only goes forward): each axis's raw reading.
    fn report(&mut self, now: Duration, axes: &[(Axis, f64)]) {
        let mut settled = None;
        if let Some(p) = self.pending.take() {
            let v = value(axes, p.axis).unwrap_or(p.to);
            if came_back(p.from, v) {
                let c = &mut self.counts[p.axis];
                c.caught += 1;
                c.dropped += u32::from(p.held);
                c.at_end += u32::from(p.to.abs() >= 1.0);
                self.caught += 1;
                // Its return is a jump too: never a spike of its own.
                settled = Some(p.axis);
            }
            // Not back: a real move (or a switch mapped as an axis), confirmed: it passes from now on.
        }
        if let Some((axis, from)) = self.late.take() {
            let v = value(axes, axis).unwrap_or(from);
            if came_back(from, v) {
                let c = &mut self.counts[axis];
                c.caught += 1;
                c.got_through += 1;
                c.at_end += u32::from(self.last[axis].is_some_and(|to| to.abs() >= 1.0));
                self.caught += 1;
                settled = Some(axis);
            }
        }
        for &(axis, v) in axes {
            let i = index(axis);
            if !self.watched[i] || settled == Some(i) || self.pending.is_some() {
                continue;
            }
            let Some(before) = self.last[i] else { continue };
            if (v - before).abs() < JUMP {
                continue;
            }
            if is_jump(before, v, self.others_moved(axes, i)) {
                self.pending = Some(Pending {
                    axis: i,
                    from: before,
                    to: v,
                    held: self.filtered[i],
                    deadline: now + self.hold_for,
                });
            }
        }
        for &(axis, v) in axes {
            self.last[index(axis)] = Some(v);
        }
    }

    /// The biggest change of the device's axes other than `axis` in this report.
    fn others_moved(&self, axes: &[(Axis, f64)], axis: usize) -> f64 {
        axes.iter()
            .filter(|&&(a, _)| index(a) != axis)
            .filter_map(|&(a, v)| self.last[index(a)].map(|before| (v - before).abs()))
            .fold(0.0, f64::max)
    }

    /// What the engine reads for `axis`, its raw reading `raw`: where it was while its jump is held, else `raw`.
    pub fn pass(&self, axis: Axis, raw: f64) -> f64 {
        match self.pending {
            Some(p) if p.held && p.axis == index(axis) => p.from,
            _ => raw,
        }
    }

    /// When a held jump passes if the device sends nothing before: the engine wakes for it.
    pub fn deadline(&self) -> Option<Duration> {
        self.pending.filter(|p| p.held).map(|p| p.deadline)
    }

    /// The engine's one call per wake for this device, before its axes go through [`SpikeWatch::pass`]: its new report if
    /// it sent one, then the deadline. A report on the deadline itself still drops its spike; with none, a held jump past
    /// its deadline passes in this same wake, not one wake later.
    pub fn at_wake(&mut self, now: Duration, report: Option<&[(Axis, f64)]>) {
        if let Some(axes) = report {
            self.report(now, axes);
        }
        self.expire(now);
    }

    /// At `now`: a held jump past its deadline passes (the device sent nothing in time: confirmed by its silence). If
    /// the next report brings it back, it got through. After the wake's report ([`SpikeWatch::at_wake`]), so a report
    /// on the deadline itself still drops its spike.
    fn expire(&mut self, now: Duration) {
        if let Some(p) = self.pending
            && p.held
            && now >= p.deadline
        {
            self.pending = None;
            self.late = Some((p.axis, p.from));
        }
    }

    /// The device went away: what was waiting is forgotten (its next report starts afresh), the counts kept.
    pub fn reset(&mut self) {
        self.last = [None; 8];
        self.pending = None;
        self.late = None;
    }

    /// Every spike caught this session, on any axis.
    pub fn caught(&self) -> u32 {
        self.caught
    }

    /// Each watched axis's spikes this session.
    pub fn counts(&self) -> impl Iterator<Item = (Axis, SpikeCounts)> + '_ {
        Axis::ALL
            .into_iter()
            .filter(|&a| self.watched[index(a)])
            .map(|a| (a, self.counts[index(a)]))
    }
}

fn value(axes: &[(Axis, f64)], i: usize) -> Option<f64> {
    axes.iter().find(|&&(a, _)| index(a) == i).map(|&(_, v)| v)
}

fn index(axis: Axis) -> usize {
    match axis {
        Axis::X => 0,
        Axis::Y => 1,
        Axis::Z => 2,
        Axis::Rx => 3,
        Axis::Ry => 4,
        Axis::Rz => 5,
        Axis::Slider0 => 6,
        Axis::Slider1 => 7,
    }
}

#[cfg(test)]
mod tests;
