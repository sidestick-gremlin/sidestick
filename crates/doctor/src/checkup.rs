//! The checkup (DESIGN.md "The missing helpers' planning pass", "The checkup is the deep probes"): what only it
//! measures, too slow for the light check, and each unit's baselines for live health to compare with later (H8, H11).
//!
//! Split with the calibration: **the calibration measures each unit** (its capture already has hands off, then moves;
//! the finder reads the device being calibrated every millisecond for it and feeds a [`Recorder`]), **the checkup is
//! hands-free**: DirectInput's timing and vJoy's write and read-back. Both land in the unit's [`Baseline`].
//! - Hands off (the capture's first move): each axis's **noise at rest**, half the spread of its readings, its spikes
//!   left out by the watch's own definition ([`rest_noises`]; DESIGN.md "Live health", point 11), no trim by share:
//!   the calibration's own measure (`Findings::noise`), so one spike (the WarBRD's `ry`) doesn't make it a coin flip.
//! - The moves after it: the **report rate**, the most changes seen in any [`WINDOW`], per second ([`report_rate`]): a
//!   poll can't see more changes than the device sends, so the busiest window is the closest to its rate.
//! - All moves: **whether it signals its data** (D14): the share of its changes that came with its event set. A device
//!   that signals sees almost all of them with it (a report landing between the event's read and the poll is the rare
//!   miss); one that doesn't, none. Judged from [`ENOUGH_CHANGES`] changes on.
//! - The checkup: **DirectInput's timing** (its start, the device list, each device's open and poll) and **vJoy's
//!   write and read-back** (with the user's OK): a value written to each free vJoy device, read back through
//!   DirectInput as a game would.
//!
//! The readings right after a device opens are dropped ([`SETTLE`]): its values can all be zero until its first report
//! (D10), a jump that would read as noise and as a change.

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::bindings::Unit;
// An axis spreading wider than this during hands off, its spikes left out, was touched: its noise isn't measured
// (raw). The calibration's own bar (point 11: one for both).
use sidestick_core::calibration::TOUCHED;
use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::output::VJoyId;

use crate::problem::{Finding, Level, Problem};

/// The checkup's hands off: as long as the calibration's (its first move), by itself.
pub const HANDS_OFF: Duration = Duration::from_secs(3);
/// The readings dropped after a device opens (D10).
pub const SETTLE: Duration = Duration::from_millis(300);
/// The report rate's window.
pub const WINDOW: Duration = Duration::from_millis(250);
/// How far an axis must leave where it rested for the device to count as moved (raw, -1 … 1: 5 % of the travel).
pub const MOVED: f64 = 0.1;
/// Changes needed to say whether a device signals its data.
pub const ENOUGH_CHANGES: u32 = 40;
/// A rate this close to the reads' own (or above) is capped by them: "at least".
const CAPPED: f64 = 0.9;
/// Below this share of its changes with its event set, a device doesn't signal (D14).
const SIGNALS: f64 = 0.25;

/// A report rate below this is slow: "try another USB port". 125 Hz itself is fine, the slowest rate most sticks use
/// (a drop from a device's own baseline is the real sign, for live health).
pub const SLOW_HZ: u32 = 125;
/// The device list or a device's open taking longer than this is slow (a ghost device or a driver).
pub const SLOW_LIST_MS: f64 = 1000.0;
/// vJoy's read-back waits this long at most (ms).
pub const READ_BACK_MOST_MS: f64 = 500.0;

/// Common report rates: a measured rate a little under one of them is that one (a poll every millisecond misses a few).
const RATES: [u32; 9] = [60, 100, 125, 250, 500, 1000, 2000, 4000, 8000];

/// Which part of the calibration's capture a reading belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    /// Its first move, "Hands off".
    HandsOff,
    /// Its other moves.
    Move,
}

/// One device's readings as they come.
#[derive(Debug, Clone, Default)]
pub struct Recorder {
    /// Hands off: each poll's time and every axis's reading (the spikes are left out by the device's axes together).
    rest_at: Vec<Duration>,
    rest: BTreeMap<Axis, Vec<f64>>,
    /// Where each axis sat at the end of hands off (or its first reading in a move).
    rested_at: BTreeMap<Axis, f64>,
    /// When each change was seen during the moves.
    moving: Vec<Duration>,
    moved: bool,
    changes: u32,
    signaled: u32,
    /// Reads during the moves, and when the first and last were: the poll's own rate, which caps the rate measured.
    move_polls: u32,
    move_span: Option<(Duration, Duration)>,
}

impl Recorder {
    /// A reading: `at`, since the device opened (the first [`SETTLE`] are dropped); `changed`, any value differs from
    /// the last reading (axes, buttons or hats); `signaled`, the device's event was set before this read.
    pub fn feed(
        &mut self,
        step: Step,
        at: Duration,
        axes: &[(Axis, f64)],
        changed: bool,
        signaled: bool,
    ) {
        if at < SETTLE {
            return;
        }
        if changed {
            self.changes += 1;
            self.signaled += u32::from(signaled);
        }
        match step {
            Step::HandsOff => {
                self.rest_at.push(at);
                for &(a, v) in axes {
                    self.rest.entry(a).or_default().push(v);
                    self.rested_at.insert(a, v);
                }
            }
            Step::Move => {
                self.move_polls += 1;
                let span = self.move_span.get_or_insert((at, at));
                span.0 = span.0.min(at);
                span.1 = span.1.max(at);
                for &(a, v) in axes {
                    let from = *self.rested_at.entry(a).or_insert(v);
                    if (v - from).abs() >= MOVED {
                        self.moved = true;
                    }
                }
                if changed {
                    self.moving.push(at);
                }
            }
        }
    }

    /// For the session log: its changes, how many came signaled, how many while moving and the busiest window's rate
    /// before it's rounded (the poll rate caps it).
    pub fn summary(&self) -> String {
        format!(
            "{} changes ({} signaled), {} while moving, busiest {:.0}/s, reads {:.0}/s",
            self.changes,
            self.signaled,
            self.moving.len(),
            busiest(&self.moving),
            self.poll_rate().unwrap_or(0.0)
        )
    }

    /// How often it was read during the moves (per second).
    fn poll_rate(&self) -> Option<f64> {
        let (from, to) = self.move_span?;
        let s = (to - from).as_secs_f64();
        (s > 0.0).then(|| f64::from(self.move_polls) / s)
    }

    /// Fed nothing worth keeping (a setup reopened on its results).
    pub fn is_empty(&self) -> bool {
        self.rest.is_empty() && self.moving.is_empty() && self.changes == 0
    }

    pub fn finish(&self) -> Measured {
        let noise = rest_noises(&self.rest_at, &self.rest);
        let rate = match self.moved {
            true => report_rate(&self.moving),
            false => None,
        };
        // As fast as it was read, or nearly: the device may be faster still (with reads at
        // about 650 a second, a 1000 Hz stick would read 650).
        let hz = busiest(&self.moving);
        let at_least = rate.is_some() && self.poll_rate().is_some_and(|p| hz >= p * CAPPED);
        let rate = match at_least {
            true => Some(((hz / 10.0).floor() * 10.0) as u32),
            false => rate,
        };
        let signals = (self.changes >= ENOUGH_CHANGES)
            .then(|| f64::from(self.signaled) / f64::from(self.changes) >= SIGNALS);
        Measured {
            rate,
            rate_at_least: at_least,
            signals,
            noise,
        }
    }
}

/// What a calibration's readings gave. `None`: not measured (not moved, too few changes).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Measured {
    pub rate: Option<u32>,
    /// The rate is what the reads could see: the device is at least that fast.
    pub rate_at_least: bool,
    pub signals: Option<bool>,
    /// Per axis measured: half its robust spread at rest (raw, -1 … 1). An axis touched during hands off is left out.
    pub noise: BTreeMap<Axis, f64>,
}

/// Each axis's noise at rest ([`rest_noise`]), its spikes left out first by the watch's own definition, the axes
/// together (`sidestick_core::health::spike_readings`; DESIGN.md "Live health", point 11).
pub fn rest_noises(times: &[Duration], rest: &BTreeMap<Axis, Vec<f64>>) -> BTreeMap<Axis, f64> {
    let columns: Vec<&[f64]> = rest.values().map(Vec::as_slice).collect();
    let out = sidestick_core::health::spike_readings(times, &columns);
    (rest.iter().zip(out))
        .filter_map(|((&a, r), left_out)| {
            let kept: Vec<f64> = match left_out.len() == r.len() {
                true => r
                    .iter()
                    .zip(left_out)
                    .filter(|(_, l)| !l)
                    .map(|(v, _)| *v)
                    .collect(),
                false => r.clone(),
            };
            Some((a, rest_noise(&kept)?))
        })
        .collect()
}

/// Half the whole spread of an axis's readings at rest, its spikes already left out (no trim by share: point 11 (a),
/// the calibration's own measure). `None`: too few readings, or it was touched.
pub fn rest_noise(readings: &[f64]) -> Option<f64> {
    if readings.len() < 50 {
        return None;
    }
    let lo = readings.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = readings.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    (hi - lo <= TOUCHED).then_some((hi - lo) / 2.0)
}

/// The report rate from when each change was seen while moving: the most changes in any [`WINDOW`], per second,
/// as the common rate it most likely is. `None`: too few changes to say.
pub fn report_rate(changes: &[Duration]) -> Option<u32> {
    if changes.len() < 20 {
        return None;
    }
    let hz = busiest(changes);
    (hz >= 20.0).then(|| snap(hz))
}

/// The most changes in any [`WINDOW`], per second. Sorted first: times out of order never panic.
fn busiest(changes: &[Duration]) -> f64 {
    let mut t = changes.to_vec();
    t.sort();
    let mut most = 0usize;
    let mut first = 0usize;
    for last in 0..t.len() {
        while t[last] - t[first] >= WINDOW {
            first += 1;
        }
        most = most.max(last - first + 1);
    }
    most as f64 / WINDOW.as_secs_f64()
}

/// A measured rate → the common rate it most likely is: the first one it is within 80 to 105 % of (a poll misses some,
/// never adds), else rounded to 10.
fn snap(hz: f64) -> u32 {
    RATES
        .iter()
        .copied()
        .find(|&r| hz <= f64::from(r) * 1.05 && hz >= f64::from(r) * 0.8)
        .unwrap_or_else(|| ((hz / 10.0).round() * 10.0) as u32)
}

/// A checkup's results: what the report carries ("The last checkup") and its findings come from.
#[derive(Debug, Clone, PartialEq)]
pub struct Results {
    /// When it ran, local time ("2026-11-25 22:10").
    pub at: String,
    /// The app's version.
    pub version: String,
    /// DirectInput's start (ms).
    pub start_ms: f64,
    /// The device list (ms).
    pub list_ms: f64,
    pub devices: Vec<DeviceResult>,
    pub vjoy: Vec<VjoyResult>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DeviceResult {
    pub id: DeviceId,
    /// Its name then (the report's, a device since unbound included).
    pub name: String,
    pub open_ms: f64,
    /// One poll, on average (µs).
    pub poll_us: f64,
    /// Its noise at rest during the checkup's hands off, per axis (as [`Measured::noise`]; an axis touched: left out).
    pub noise: BTreeMap<Axis, f64>,
}

impl DeviceResult {
    /// How its noise now compares with its baseline: twice as noisy or more is yellow. A calibration newer
    /// than the checkup is the new reference: nothing said until the next checkup. `at`: the checkup's time.
    pub fn drift(&self, at: &str, baseline: &Baseline) -> Vec<Finding> {
        if baseline.calibrated.as_deref().is_none_or(|c| c > at) {
            return Vec::new();
        }
        let now = Measured {
            noise: self.noise.clone(),
            ..Measured::default()
        };
        (baseline.compare(&now).into_iter())
            .filter_map(|d| match d {
                Drift::Noisier { axis, times } => Some(Finding {
                    level: Level::Yellow,
                    problem: Problem::Noisier {
                        device: self.id,
                        axis,
                        tenths: (times * 10.0).round() as u32,
                    },
                }),
                _ => None,
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct VjoyResult {
    pub device: VJoyId,
    pub read_back: ReadBack,
    /// What DirectInput read, before and after each value written, per vJoy reader (English, for the report), when
    /// it didn't pass on target: so a report says which it was.
    pub values: Option<String>,
}

/// Read back on target: within this of what was written (raw, -1 … 1).
pub const READ_BACK_CLOSE: f64 = 0.02;
/// Read back as moved: this share of the step at least, either way (a Windows
/// calibration can turn an axis round).
pub const READ_BACK_MOVED: f64 = 0.5;

/// What a reader shows after a value was written, from where it was before.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reading {
    /// Not moved (or not enough).
    Still,
    /// Moved by most of the step, either way, off the value written: rescaled or turned round on its way (a calibration
    /// in Windows).
    Moved,
    /// On the value written.
    OnTarget,
}

/// Whether a reader went from `before` to `now` after `target` was written: on target, moved by most of the step
/// (either way), or not. A step too small to see (the reader on the target already) is never "moved".
pub fn reading(before: f64, now: f64, target: f64) -> Reading {
    let step = target - before;
    if step.abs() < READ_BACK_CLOSE {
        return Reading::Still;
    }
    let went = (now - before).abs();
    if went < READ_BACK_MOVED * step.abs() {
        Reading::Still
    } else if (now - target).abs() < READ_BACK_CLOSE {
        Reading::OnTarget
    } else {
        Reading::Moved
    }
}

/// vJoy's write and read-back, per vJoy device.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReadBack {
    /// Read back through DirectInput after this long (ms).
    Seen(f64),
    /// Read back moving after this long (ms), but off the values written, maybe turned round: a calibration in Windows
    /// rescales it on its way to games. Orange, with how to remove it.
    Rescaled(f64),
    /// Written, never read back: games won't see it either.
    NotSeen,
    /// Another program feeds it: skipped.
    Held,
    /// The user didn't tick it.
    NotAsked,
}

impl Results {
    /// The checkup's own findings, on the Checkup line.
    pub fn findings(&self) -> Vec<Finding> {
        let mut out = Vec::new();
        let slowest = (self.devices.iter().map(|d| d.open_ms)).fold(self.list_ms, f64::max);
        if slowest > SLOW_LIST_MS {
            out.push(Finding {
                level: Level::Gray,
                problem: Problem::SlowDeviceList {
                    ms: slowest.round() as u32,
                },
            });
        }
        for v in &self.vjoy {
            let problem = match v.read_back {
                ReadBack::NotSeen => Problem::VjoyNoReadBack { device: v.device },
                ReadBack::Rescaled(_) => Problem::VjoyCalibrated { device: v.device },
                _ => continue,
            };
            out.push(Finding {
                level: Level::Orange,
                problem,
            });
        }
        out
    }
}

/// Where a baseline is kept: with the unit, as its calibration is (H4: `Bindings::unit_of`, so a serial shared by a
/// model's every unit keys nothing), else with the place (a device without a serial: a swap can't be seen, H11).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum BaselineKey {
    Unit(Unit),
    Place(DeviceId),
}

/// One unit's baseline: from its newest calibration (rate, signals, noise) and its newest checkup (timing), for live
/// health to compare with later. A part never measured stays `None` (empty for the noise).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Baseline {
    /// When the calibration measured it.
    pub calibrated: Option<String>,
    pub rate: Option<u32>,
    /// The rate is what the reads could see: at least that fast.
    pub rate_at_least: bool,
    pub signals: Option<bool>,
    pub noise: BTreeMap<Axis, f64>,
    /// When the checkup timed it.
    pub checked: Option<String>,
    pub open_ms: Option<f64>,
    pub poll_us: Option<f64>,
}

impl Baseline {
    /// A calibration's measure over this baseline: a new calibration is the unit's new reference, all of it (an axis
    /// touched or not moved this time keeps nothing old: the device may have been changed since).
    pub fn calibrated(&mut self, at: &str, m: &Measured) {
        self.calibrated = Some(at.to_string());
        self.rate = m.rate;
        self.rate_at_least = m.rate_at_least;
        self.signals = m.signals;
        self.noise = m.noise.clone();
    }

    /// A checkup's timing over this baseline.
    pub fn checked(&mut self, at: &str, d: &DeviceResult) {
        self.checked = Some(at.to_string());
        self.open_ms = Some(d.open_ms);
        self.poll_us = Some(d.poll_us);
    }

    /// Its findings (on the Checkup line, whether the checkup ran or not: they come from the calibration).
    pub fn findings(&self, device: DeviceId) -> Vec<Finding> {
        let mut out = Vec::new();
        if let Some(hz) = self.rate.filter(|&hz| hz < SLOW_HZ && !self.rate_at_least) {
            out.push(Finding {
                level: Level::Yellow,
                problem: Problem::SlowReports { device, hz },
            });
        }
        if self.signals == Some(false) {
            out.push(Finding {
                level: Level::Gray,
                problem: Problem::NotSignaling { device },
            });
        }
        out
    }

    /// How `now` differs from this baseline, worth saying (for live health, later: "Rudder X: twice as noisy as a month
    /// ago"). Nothing when either didn't measure it.
    pub fn compare(&self, now: &Measured) -> Vec<Drift> {
        let mut out = Vec::new();
        if let (Some(was), Some(is)) = (self.rate, now.rate)
            && !now.rate_at_least
            && is * 2 <= was
        {
            out.push(Drift::SlowerReports { was, is });
        }
        if self.signals == Some(true) && now.signals == Some(false) {
            out.push(Drift::StoppedSignaling);
        }
        for (axis, &was) in &self.noise {
            if let Some(&is) = now.noise.get(axis)
                && is >= NOISE_FLOOR
                && is >= was.max(NOISE_FLOOR / 2.0) * 2.0
            {
                out.push(Drift::Noisier {
                    axis: *axis,
                    times: is / was.max(NOISE_FLOOR / 2.0),
                });
            }
        }
        out
    }
}

/// Below this, noise at rest says nothing, however much it grew: the calibration's own "noisy" mark (raw 0.01, ±0.5 % of the
/// travel, where it suggests its noise filter). A WarBRD's Slider 1 from 10 steps to 20 read
/// as "2.0× more", yet 0.14 % is negligible, doubled or not.
pub const NOISE_FLOOR: f64 = sidestick_core::calibration::NOISY;

/// A unit changed since its baseline.
#[derive(Debug, Clone, PartialEq)]
pub enum Drift {
    /// Half its rate or less.
    SlowerReports {
        was: u32,
        is: u32,
    },
    StoppedSignaling,
    /// Twice as noisy at rest or more.
    Noisier {
        axis: Axis,
        times: f64,
    },
}

/// Moves what's kept under `Place` with the hardware: `takes` maps each role to the hardware it reads now, a permutation of
/// the twins. What a piece of hardware had goes to its new role; a role whose hardware had nothing ends with nothing.
/// Applied as one permutation, never as swaps in a row. A key under `Unit` never moves (a serial: no twins).
pub fn permute_places<V>(map: &mut BTreeMap<BaselineKey, V>, takes: &BTreeMap<DeviceId, DeviceId>) {
    let mut taken: BTreeMap<DeviceId, V> = BTreeMap::new();
    for &h in takes.values() {
        if let Some(v) = map.remove(&BaselineKey::Place(h)) {
            taken.insert(h, v);
        }
    }
    for &r in takes.keys() {
        map.remove(&BaselineKey::Place(r));
    }
    for (&r, h) in takes {
        if let Some(v) = taken.remove(h) {
            map.insert(BaselineKey::Place(r), v);
        }
    }
}

/// What's kept under `from` goes under `to`: the same device, confirmed by the user, its serial or vendor ID changed ("Which
/// device is this?"). Something under `to` already stays.
pub fn move_key<V>(map: &mut BTreeMap<BaselineKey, V>, from: &BaselineKey, to: &BaselineKey) {
    if from != to
        && !map.contains_key(to)
        && let Some(v) = map.remove(from)
    {
        map.insert(to.clone(), v);
    }
}

/// The checkup's file (`%APPDATA%\SideStick\checkup.toml`): the last results and each unit's baseline.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Kept {
    pub last: Option<Results>,
    pub baselines: BTreeMap<BaselineKey, Baseline>,
}

impl Kept {
    /// A checkup ended: its results are the last, and each device it timed updates its unit's baseline. `key`: where a
    /// device's baseline goes (`None`: the device isn't bound, none kept).
    pub fn record(&mut self, results: Results, key: impl Fn(DeviceId) -> Option<BaselineKey>) {
        for d in &results.devices {
            if let Some(k) = key(d.id) {
                self.baselines.entry(k).or_default().checked(&results.at, d);
            }
        }
        self.last = Some(results);
    }

    /// A calibration was saved with what its capture measured: the unit's new reference.
    pub fn calibrated(&mut self, key: BaselineKey, at: &str, m: &Measured) {
        self.baselines.entry(key).or_default().calibrated(at, m);
    }

    /// Twins told apart ("Tell them apart", the swap rule): each role takes the baseline its hardware had under `Place`, and
    /// the last checkup's numbers follow the hardware too. `takes`: role → the hardware it reads now
    /// (`sidestick_core::tell_apart::Plan::takes`).
    pub fn permute_places(&mut self, takes: &BTreeMap<DeviceId, DeviceId>) {
        permute_places(&mut self.baselines, takes);
        let back: BTreeMap<DeviceId, DeviceId> = takes.iter().map(|(&r, &h)| (h, r)).collect();
        for d in self.last.iter_mut().flat_map(|l| &mut l.devices) {
            if let Some(&role) = back.get(&d.id) {
                d.id = role;
            }
        }
    }
}

#[cfg(test)]
mod tests;
