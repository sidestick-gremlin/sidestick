//! A device's calibration (DESIGN.md "The doctor" point 9, step 4; EDGE_CASES H1, H2, H10–H12): fixed once, on the
//! device, for every profile. Per axis, **where its live travel starts and ends on each side**: the rest band (a
//! vendor's jump folded in: the first value after it is the new 0 %) and the ends, plus a noise filter the user may
//! take. Applied to the readings **before everything else** (stacks, zones, conditions, merges): from there on,
//! [`crate::travel::Travel`] is the calibrated travel.
//!
//! Everything here is on the device's raw scale, -1 … 1 (DirectInput's range, normalized), never in `Travel`.
//!
//! - [`AxisCalibration`]: what's stored per axis in `bindings.toml`, and its map ([`AxisCalibration::map`]).
//! - [`Calibrator`]: one device's calibration while On, with each axis's noise filter state.
//! - [`analyze`]: the capture's four moves → [`Findings`]; [`Findings::suggest`] → an [`AxisCalibration`].

use std::collections::BTreeMap;
use std::fmt;
use std::time::Duration;

use crate::axis::{AxisRange, AxisSetup};
use crate::input::Axis;

/// How an axis behaves when let go (H10): we guess, the user tells us when we're wrong.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AxisKind {
    /// Springs back to the middle: a stick. A rest band in the middle, each side scaled on its own.
    Centered,
    /// Springs back to its low end (`high: false`) or its high end: a toe brake, a trigger, most levers. A rest band
    /// at that end.
    SpringsToEnd { high: bool },
    /// Stays where it's left: a throttle without a spring, a rotary. Ends only, unless the user adds a rest zone (a
    /// detent): flat at the value its middle has on the straight line, each side straight from there; a zone over the
    /// travel's middle reads exactly as a stick's center. No zone is stored as a zero-wide band at the low end.
    Free,
}

/// Where an axis rests, by its calibration: its kind and its rest zone together ([`AxisCalibration::rest`]). What every
/// mapping of it follows ([`crate::axis_rest`], DESIGN.md "Engine states: Off / On", EDGE_CASES E8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Rest {
    Middle,
    Low,
    High,
}

impl Rest {
    /// A new mapping's setup: at rest, 0 %. Resting in the middle: centered. At an end: one-sided, turned round at the high one.
    pub fn setup(self) -> AxisSetup {
        AxisSetup {
            range: match self {
                Self::Middle => AxisRange::Centered,
                Self::Low | Self::High => AxisRange::OneSided,
            },
            invert: self == Self::High,
            ..AxisSetup::default()
        }
    }
}

/// Where a device's axes rest. One not calibrated, skipped or ignored isn't in it: a new mapping of it starts centered.
pub type Rests = BTreeMap<Axis, Rest>;

/// Where each calibrated axis rests.
pub fn rests(calibration: &DeviceCalibration) -> Rests {
    (calibration.iter())
        .filter_map(|(&axis, state)| match state {
            AxisSetupState::Calibrated(c) => Some((axis, c.rest())),
            AxisSetupState::Skipped | AxisSetupState::Ignored => None,
        })
        .collect()
}

/// One axis's calibration (raw scale, -1 … 1). Built only through [`AxisCalibration::new`], so its points are in
/// order and the map never divides by zero.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AxisCalibration {
    kind: AxisKind,
    low: f64,
    high: f64,
    band: (f64, f64),
    filter: f64,
}

/// Why a calibration can't be built (a hand-edited `bindings.toml`).
#[derive(Debug, Clone, PartialEq)]
pub enum CalibrationError {
    /// The ends aren't in -1 … 1 with low under high, or not far enough apart.
    Ends,
    /// The rest band isn't inside the ends as its kind needs.
    Band,
    /// The noise filter is negative or too big to be one.
    Filter,
}

impl fmt::Display for CalibrationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Ends => "its ends must be in -1 … 1, the low one under the high one",
            Self::Band => {
                "its rest band must sit inside its ends, leaving travel on each live side"
            }
            Self::Filter => "its noise filter must be between 0 and 0.2",
        })
    }
}

impl std::error::Error for CalibrationError {}

/// The least live travel a side keeps (raw): 2 % of the axis.
const MIN_LIVE: f64 = 0.04;
/// What [`AxisCalibration::new`] lets a check fall short by: `bindings.toml` rounds each value to 1e-4 on its own (up
/// to 5e-5 each way), so a band fitted to exactly [`MIN_LIVE`] can come back 1e-4 short, plus float error (else a
/// pulled-in zone is refused at the next launch).
const SLACK: f64 = 2e-4;
/// A default rest zone's half width, a share of the travel: ±3 %, wide enough to grab both
/// handles in the zoom, narrow enough to drag onto a detent.
const DEFAULT_ZONE: f64 = 0.03;
/// A measured rest zone with no width at all gets this much, a share of the travel: 1 %, so its
/// handles never sit on one spot. A narrow one that was really measured keeps its width.
pub const MIN_ZONE: f64 = 0.01;

/// A kind's rest zone without the capture's data for it: springs to the center, around the travel's middle; to an end, at
/// that end; a free axis, none. Each [`DEFAULT_ZONE`] wide on a side.
pub fn default_zone(kind: AxisKind, (low, high): (f64, f64)) -> (f64, f64) {
    let w = DEFAULT_ZONE * (high - low);
    match kind {
        AxisKind::Free => (low, low),
        AxisKind::Centered => detent_zone((low, high)),
        AxisKind::SpringsToEnd { high: false } => (low, low + 2.0 * w),
        AxisKind::SpringsToEnd { high: true } => (high - 2.0 * w, high),
    }
}

/// "Add a rest zone" on a free axis (a detent): a default zone around the travel's middle, to drag
/// onto the detent.
pub fn detent_zone((low, high): (f64, f64)) -> (f64, f64) {
    let (mid, w) = ((low + high) / 2.0, DEFAULT_ZONE * (high - low));
    (mid - w, mid + w)
}
/// A free axis's rest zone whose middle is this close to the travel's (a share of it) is a center: a real detent is seldom
/// at 50 % exactly.
const NEAR_MIDDLE: f64 = 0.1;
/// The biggest noise filter (raw): a spread of 10 % of the axis. Past that, the axis is broken, not noisy.
const MAX_FILTER: f64 = 0.2;

/// A stick's reading: 0 inside the rest band `(lo, hi)`, each side straight from its edge to its end (`ends`).
fn centered(raw: f64, (lo, hi): (f64, f64), (low, high): (f64, f64)) -> f64 {
    if raw < lo {
        -(lo - raw) / (lo - low)
    } else if raw > hi {
        (raw - hi) / (high - hi)
    } else {
        0.0
    }
}

impl AxisCalibration {
    /// `band`: the rest band, (low edge, high edge). Centered: inside the ends, live travel on both sides.
    /// Springing to its low end: `band.0 == low`; to its high end: `band.1 == high`. Free: ignored, kept as
    /// `(low, low)`. `filter`: changes up to this are ignored (0: off): the noise's whole spread at rest.
    pub fn new(
        kind: AxisKind,
        (low, high): (f64, f64),
        band: (f64, f64),
        filter: f64,
    ) -> Result<Self, CalibrationError> {
        if !(-1.0..=1.0).contains(&low)
            || !(-1.0..=1.0).contains(&high)
            || high - low < 4.0 * MIN_LIVE - SLACK
        {
            return Err(CalibrationError::Ends);
        }
        if !(0.0..=MAX_FILTER).contains(&filter) {
            return Err(CalibrationError::Filter);
        }
        let band = match kind {
            // No zone (none given, or zero wide): the low end, as stored before free axes could have one.
            AxisKind::Free if band.0 >= band.1 => (low, low),
            AxisKind::Free | AxisKind::Centered => band,
            AxisKind::SpringsToEnd { high: false } => (low, band.1),
            AxisKind::SpringsToEnd { high: true } => (band.0, high),
        };
        let live = MIN_LIVE - SLACK;
        let ok = match kind {
            AxisKind::Free if band.0 >= band.1 => true,
            AxisKind::Free | AxisKind::Centered => {
                band.0 <= band.1 && band.0 - low >= live && high - band.1 >= live
            }
            AxisKind::SpringsToEnd { high: false } => band.1 >= low && high - band.1 >= live,
            AxisKind::SpringsToEnd { high: true } => band.0 <= high && band.0 - low >= live,
        };
        if !ok {
            return Err(CalibrationError::Band);
        }
        Ok(Self {
            kind,
            low,
            high,
            band,
            filter,
        })
    }

    /// No change: the device as it reads, a free axis over its whole travel.
    pub fn identity() -> Self {
        Self {
            kind: AxisKind::Free,
            low: -1.0,
            high: 1.0,
            band: (-1.0, -1.0),
            filter: 0.0,
        }
    }

    pub fn kind(&self) -> AxisKind {
        self.kind
    }

    pub fn ends(&self) -> (f64, f64) {
        (self.low, self.high)
    }

    pub fn band(&self) -> (f64, f64) {
        self.band
    }

    /// It has a rest zone: always, unless it's a free axis without a detent.
    pub fn has_zone(&self) -> bool {
        self.kind != AxisKind::Free || self.band.0 < self.band.1
    }

    pub fn filter(&self) -> f64 {
        self.filter
    }

    /// Where it rests, by its kind and its rest zone. A spring says it. An axis that stays where it's left rests where its
    /// zone is, when that's the middle or the high end (a throttle whose idle reads high); without one, or with a
    /// notch on the way (an afterburner's), at its low end.
    pub fn rest(&self) -> Rest {
        let (lo, hi) = self.band;
        let middle = (self.low + self.high) / 2.0;
        match self.kind {
            AxisKind::Centered => Rest::Middle,
            AxisKind::SpringsToEnd { high: true } => Rest::High,
            AxisKind::SpringsToEnd { high: false } => Rest::Low,
            AxisKind::Free if !self.has_zone() => Rest::Low,
            AxisKind::Free => {
                let off = ((lo + hi) / 2.0 - middle).abs() / (self.high - self.low);
                if (lo..=hi).contains(&middle) || off <= NEAR_MIDDLE {
                    Rest::Middle
                } else if self.high - hi <= MIN_LIVE + SLACK {
                    // As close to the end as a zone may go (H16).
                    Rest::High
                } else {
                    Rest::Low
                }
            }
        }
    }

    /// A raw reading → the calibrated one (-1 … 1): flat inside the rest band (its middle for a centered axis, its
    /// end for one springing to an end), then a straight line to the measured end (H2), past which it holds.
    pub fn map(&self, raw: f64) -> f64 {
        let (lo, hi) = self.band;
        let line = |raw: f64| -1.0 + 2.0 * (raw - self.low) / (self.high - self.low);
        let v = match self.kind {
            AxisKind::Free if lo >= hi => line(raw),
            // A detent over the travel's middle reads exactly as a stick's center (a zone of 47.7 %
            // to 50.8 % read -1.6 %, its own middle's value, while left in it).
            AxisKind::Free
                if lo <= (self.low + self.high) / 2.0 && (self.low + self.high) / 2.0 <= hi =>
            {
                centered(raw, (lo, hi), (self.low, self.high))
            }
            // A detent elsewhere: flat at the value its middle has on the line, each side straight from there to its
            // end (no step).
            AxisKind::Free => {
                let m = line((lo + hi) / 2.0);
                if raw < lo {
                    -1.0 + (m + 1.0) * (raw - self.low) / (lo - self.low)
                } else if raw > hi {
                    m + (1.0 - m) * (raw - hi) / (self.high - hi)
                } else {
                    m
                }
            }
            AxisKind::Centered => centered(raw, (lo, hi), (self.low, self.high)),
            AxisKind::SpringsToEnd { high: false } => {
                if raw <= hi {
                    -1.0
                } else {
                    -1.0 + 2.0 * (raw - hi) / (self.high - hi)
                }
            }
            AxisKind::SpringsToEnd { high: true } => {
                if raw >= lo {
                    1.0
                } else {
                    1.0 - 2.0 * (lo - raw) / (lo - self.low)
                }
            }
        };
        v.clamp(-1.0, 1.0)
    }
}

/// An axis's setup state on its device (`bindings.toml`): calibrated, skipped or ignored by the user. An axis listed
/// in none isn't calibrated yet ("not measured" after a Stop): the device's card shows yellow (point 9, step 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AxisSetupState {
    Calibrated(AxisCalibration),
    /// The user's "Skip this axis": done as far as the setup goes, yet the card stays yellow as a reminder.
    Skipped,
    /// The user's "Ignore this axis" (H25: a dead sensor, an axis never used): no yellow from it, no health check on
    /// it; its readings pass raw, as an axis not calibrated.
    Ignored,
}

/// Every calibrated, skipped or ignored axis of a device.
pub type DeviceCalibration = BTreeMap<Axis, AxisSetupState>;

/// Whether every one of `axes` (the device's, from its fingerprint) has been calibrated or ignored (skipped ones
/// don't count: they keep the card yellow; ignored ones do, H25).
pub fn fully_calibrated(calibration: &DeviceCalibration, axes: &[Axis]) -> bool {
    axes.iter().all(|a| {
        matches!(
            calibration.get(a),
            Some(AxisSetupState::Calibrated(_) | AxisSetupState::Ignored)
        )
    })
}

/// One device's calibration while On: each calibrated axis's map and its noise filter's state. Built at Switch on
/// (and when the device comes back), so the filters start afresh. Setup is Off only (H13): it never changes while On.
#[derive(Debug, Clone, Default)]
pub struct Calibrator {
    axes: [Option<Slot>; 8],
}

#[derive(Debug, Clone)]
struct Slot {
    cal: AxisCalibration,
    /// The last reading let through by the noise filter.
    kept: Option<f64>,
}

impl Calibrator {
    pub fn new(calibration: &DeviceCalibration) -> Self {
        let mut axes: [Option<Slot>; 8] = Default::default();
        for (&axis, state) in calibration {
            if let AxisSetupState::Calibrated(cal) = state {
                axes[index(axis)] = Some(Slot {
                    cal: *cal,
                    kept: None,
                });
            }
        }
        Self { axes }
    }

    /// Whether any axis is calibrated: a device with none costs nothing per update.
    pub fn is_empty(&self) -> bool {
        self.axes.iter().all(Option::is_none)
    }

    /// One axis's reading → what the rest of the engine reads. An axis not calibrated passes as it is.
    pub fn apply(&mut self, axis: Axis, raw: f64) -> f64 {
        let Some(slot) = &mut self.axes[index(axis)] else {
            return raw;
        };
        let raw = match slot.kept {
            // A change no bigger than the measured noise is ignored (point 9, step 4: only if the user took it). Up to
            // and including the filter: a reading at one end of the noise after one kept at the other end is the
            // whole spread away.
            Some(kept) if (raw - kept).abs() <= slot.cal.filter => kept,
            _ => {
                slot.kept = Some(raw);
                raw
            }
        };
        slot.cal.map(raw)
    }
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

// --- The capture's analysis ---

/// A reading taken during the capture: when (any clock that only goes forward) and the raw value.
pub type Sample = (Duration, f64);

/// One axis's readings during the capture's four moves (point 9, step 4). A move stopped early or never made is
/// empty.
#[derive(Debug, Clone, Default)]
pub struct Capture {
    /// (1) Hands off: where it rests, and its noise.
    pub rest: Vec<Sample>,
    /// (2) Every axis to its limits.
    pub limits: Vec<Sample>,
    /// (3) Pushed and let go a few times from each side: where it settles, and whether it comes back (H10).
    pub let_go: Vec<Sample>,
    /// (4) Slow moves around the rest zone: the jump check.
    pub slow: Vec<Sample>,
}

/// What the capture found on one axis, before the user's choices.
#[derive(Debug, Clone, PartialEq)]
pub struct Findings {
    /// Our guess (H10): the user tells us when we're wrong.
    pub kind: AxisKind,
    /// Where it rests: (lowest, highest) settling point. For a free axis, where it was during "hands off".
    pub rest: (f64, f64),
    /// How much it shakes at rest: half its spread during "hands off" (raw), so it reads `rest ± noise`. The noise
    /// filter is the whole spread, [`Findings::filter`].
    pub noise: f64,
    /// Where its ends really are, as held (a lone spike past them doesn't count).
    pub ends: (f64, f64),
    /// A jump on each side of the rest (a vendor's deadzone): (low side's far edge, high side's far edge), the
    /// first values seen past the gap. None on a side without one.
    pub jump: (Option<f64>, Option<f64>),
    /// The vendor's app holds it at its exact center (a deadzone that rescales from the center, as VPC software
    /// does: no gap in the values, a plateau at exactly 0). Reported only, with the advice to set it to 0 there: our
    /// rest zone is measured and applied on top all the same.
    pub held_center: bool,
}

/// An axis that moved less than this (raw: 10 % of its travel) during "to the limits" wasn't measured.
const MOVED: f64 = 0.2;
/// Past this much noise (raw: 0.5 % of travel), the axis is "noisy" and the filter is suggested.
pub const NOISY: f64 = 0.01;
/// An end this far inside -1 … 1 (raw: 1 % of travel) is "not reached".
const SHORT: f64 = 0.02;
/// A gap near the rest at least this wide (raw: 2 % of travel) is a jump.
const JUMP: f64 = 0.04;
/// A jump counts only if the stick went past it this many times (a fast sweep can skip values: point 9, step 4).
const CROSSINGS: usize = 3;
/// A settle: the value staying within this of where it stopped (raw, on top of the noise) ...
const STILL: f64 = 0.01;
/// ... for at least this long.
const SETTLE: Duration = Duration::from_millis(150);
/// A push: this far away from the rest (raw: 10 % of travel).
const PUSH: f64 = 0.2;
/// The share of a capture's readings at exactly the center past which the vendor's app holds it there.
const HELD_CENTER: f64 = 0.1;
/// An end is the value held by at least this many readings.
const HELD: usize = 3;
/// While the axis moves, a vendor's deadzone holds exactly 0 this many times more often than any other value near
/// the center at least (an MT-50CM3 with VPC's deadzones: 8 to 60 times; clean, 0.2 at most).
const PLATEAU: usize = 4;
/// "Near the center", for [`plateau`] (raw: 5 % of travel each side).
const NEAR_CENTER: f64 = 0.1;
/// A stick fine enough for a vendor's plateau: at least this many distinct values near the center while it moves
/// (8 bits give 26 there).
const FINE: usize = 40;

/// Exactly 0 held while the axis moves (moves 2 and 4), far more than any other value near it: a plateau, the
/// vendor's deadzone. Not a coarse stick resting on its center step (a DualSense, 2026-11-20: 256 steps, one
/// of them exactly 0, as frequent as its neighbors while moving).
fn plateau(limits: &[Sample], slow: &[Sample]) -> bool {
    let mut counts: std::collections::HashMap<u64, usize> = std::collections::HashMap::new();
    let mut zeros = 0;
    for &(_, v) in limits.iter().chain(slow) {
        if v == 0.0 {
            zeros += 1;
        } else if v.abs() < NEAR_CENTER {
            *counts.entry(v.to_bits()).or_default() += 1;
        }
    }
    let most = counts.values().copied().max().unwrap_or(0);
    // A coarse stick has too few steps near the center for a vendor to rescale from: its 0 is just a step, however
    // long it stays there (the DualSense held still while the other stick moved: 26 values near the center; VPC's
    // sticks 161 to 2 600).
    let fine = counts.len() + 1 >= FINE;
    fine && zeros > 0 && zeros >= PLATEAU * most.max(1)
}

/// Not one reading changed in the whole capture, which went on to its let-gos (H25, a dead Z sensor): "a
/// dead sensor?" on the results, never ignored for the user. A capture stopped before (2) ended says nothing.
pub fn dead(c: &Capture) -> bool {
    let mut all = (c.rest.iter())
        .chain(&c.limits)
        .chain(&c.let_go)
        .chain(&c.slow)
        .map(|&(_, v)| v);
    let Some(first) = all.next() else {
        return false;
    };
    !c.let_go.is_empty() && all.all(|v| v == first)
}

/// The capture → what we found, or None when the axis didn't move enough to be measured ("not measured").
pub fn analyze(c: &Capture) -> Option<Findings> {
    let values = |s: &[Sample]| s.iter().map(|&(_, v)| v).collect::<Vec<_>>();
    let limits = values(&c.limits);
    let (lo_seen, hi_seen) = min_max(&limits)?;
    if hi_seen - lo_seen < MOVED {
        return None;
    }
    // Its spikes already left out ([`rest_without_spikes`], the device's axes together); touched, it measured
    // nothing (point 11: never a touch saved as the rest or the noise).
    let rest_values = values(&c.rest);
    let rest_held = min_max(&rest_values).filter(|&(lo, hi)| hi - lo <= TOUCHED);
    let (noise, rest_mid) = match rest_held {
        Some((lo, hi)) => ((hi - lo) / 2.0, median(&rest_values)),
        None => (0.0, median(&values(&c.let_go)).max(-1.0)),
    };
    let ends = held_ends(&limits, noise);
    // Where it stopped after each push, and whether it came back (H10): free until a spring is seen.
    let back: Vec<f64> = (settles(&c.let_go, noise).iter())
        .filter(|s| rebound(s, rest_mid))
        .map(|s| s.at)
        .collect();
    let springs = back.len() >= REBOUNDS;
    let near_middle = rest_mid.abs() < 0.5;
    let kind = match (springs, near_middle) {
        (false, _) => AxisKind::Free,
        (true, true) => AxisKind::Centered,
        (true, false) => AxisKind::SpringsToEnd {
            high: rest_mid > 0.0,
        },
    };
    let mut points: Vec<f64> = back;
    points.extend(rest_held.map(|(a, b)| [a, b]).into_iter().flatten());
    if points.is_empty() {
        points.push(rest_mid);
    }
    let rest = min_max(&points).unwrap_or((rest_mid, rest_mid));
    let mut crossing = c.let_go.clone();
    crossing.extend_from_slice(&c.slow);
    let jump = match kind {
        AxisKind::Free => (None, None),
        AxisKind::Centered => jumps(&values(&crossing), rest, noise),
        AxisKind::SpringsToEnd { high: false } => (None, jumps(&values(&crossing), rest, noise).1),
        AxisKind::SpringsToEnd { high: true } => (jumps(&values(&crossing), rest, noise).0, None),
    };
    // A centered axis that reads exactly its center in a good share of the capture: no sensor stays that still,
    // the vendor's deadzone does (an MT-50CM3, 2026-11-20: 16 000 to 70 000 readings at exactly 0).
    let held_center = kind == AxisKind::Centered && {
        let all = c.rest.len() + c.limits.len() + c.let_go.len() + c.slow.len();
        let zeros = [&c.rest, &c.limits, &c.let_go, &c.slow]
            .iter()
            .flat_map(|s| s.iter())
            .filter(|&&(_, v)| v == 0.0)
            .count();
        all > 0 && zeros as f64 >= HELD_CENTER * all as f64 && plateau(&c.limits, &c.slow)
    };
    Some(Findings {
        kind,
        rest,
        noise,
        ends,
        jump,
        held_center,
    })
}

impl Findings {
    pub fn noisy(&self) -> bool {
        self.noise > NOISY
    }

    /// The noise filter suggested: the noise's whole spread (twice [`Findings::noise`]), so a reading anywhere in
    /// it after one kept anywhere in it is ignored (half of it let the jitter through).
    pub fn filter(&self) -> f64 {
        (2.0 * self.noise).min(MAX_FILTER)
    }

    pub fn has_jump(&self) -> bool {
        self.jump.0.is_some() || self.jump.1.is_some()
    }

    /// An end not reached: the low one, the high one.
    pub fn short(&self) -> (bool, bool) {
        (self.ends.0 > -1.0 + SHORT, self.ends.1 < 1.0 - SHORT)
    }

    /// The rest band we suggest for `kind` (the user's, or our guess). For the kind the capture found: where it
    /// settled, widened by its noise, plus the margin, a quarter of the measured band on each side (tuned in testing).
    /// For another kind: that kind's default ([`default_zone`]), never a zone made from another kind's data (a throttle
    /// switched to "springs to the center" got a zero-wide zone where it was left). Never zero wide ([`MIN_ZONE`]). A
    /// free axis: no zone.
    pub fn suggested_band(&self, kind: AxisKind) -> (f64, f64) {
        if kind != self.kind {
            return default_zone(kind, self.ends);
        }
        let (lo, hi) = (self.rest.0 - self.noise, self.rest.1 + self.noise);
        let min = MIN_ZONE * (self.ends.1 - self.ends.0);
        match kind {
            AxisKind::Free => (self.ends.0, self.ends.0),
            AxisKind::Centered => {
                let m = (hi - lo) / 4.0;
                let (lo, hi) = (lo - m, hi + m);
                match hi - lo <= f64::EPSILON {
                    true => ((lo + hi - min) / 2.0, (lo + hi + min) / 2.0),
                    false => (lo, hi),
                }
            }
            AxisKind::SpringsToEnd { high: false } => {
                let hi = hi + (hi - self.ends.0) / 4.0;
                match hi - self.ends.0 <= f64::EPSILON {
                    true => (self.ends.0, self.ends.0 + min),
                    false => (self.ends.0, hi),
                }
            }
            AxisKind::SpringsToEnd { high: true } => {
                let lo = lo - (self.ends.1 - lo) / 4.0;
                match self.ends.1 - lo <= f64::EPSILON {
                    true => (self.ends.1 - min, self.ends.1),
                    false => (lo, self.ends.1),
                }
            }
        }
    }

    /// The calibration from these findings and the user's choices, made valid: a band that would leave no live
    /// travel is pulled in, ends too close together fall back to the whole travel.
    pub fn suggest(&self, choices: &Choices) -> AxisCalibration {
        let kind = choices.kind.unwrap_or(self.kind);
        // Ends too close together to be a real axis's travel: the whole travel.
        let ends = if choices.ends && self.ends.1 - self.ends.0 >= 0.5 {
            self.ends
        } else {
            (-1.0, 1.0)
        };
        let mut band = choices.band.unwrap_or_else(|| self.suggested_band(kind));
        // The capture's own data (the jump, where it rests) shapes the zone only for the kind it found,
        // and a free axis's zone is the user's detent alone.
        let own = kind == self.kind && kind != AxisKind::Free;
        // The jump folded in (point 9, step 4): the first value after it is the new 0 %.
        if own && choices.jump {
            if let Some(j) = self.jump.0 {
                band.0 = band.0.min(j);
            }
            if let Some(j) = self.jump.1 {
                band.1 = band.1.max(j);
            }
        }
        let filter = if choices.filter { self.filter() } else { 0.0 };
        // With the filter, the band covers at least the rest ± the filter: the value kept at rest can sit up to the
        // filter away from where it rests, and one kept just past a narrower band would leave the output off 0. A dragged
        // edge stops there.
        if own && filter > 0.0 {
            band = (band.0.min(band.1), band.0.max(band.1));
            band.0 = band.0.min(self.rest.0 - filter);
            band.1 = band.1.max(self.rest.1 + filter);
        }
        let band = fit_band(kind, ends, band);
        AxisCalibration::new(kind, ends, band, filter)
            .or_else(|_| {
                AxisCalibration::new(kind, (-1.0, 1.0), fit_band(kind, (-1.0, 1.0), band), filter)
            })
            .unwrap_or_else(|_| AxisCalibration::identity())
    }
}

/// What the user applies of the findings (the results' "Apply" / "Leave it", "this one rests at one end", the band's
/// edges dragged). [`Choices::all`] is "Apply all suggestions".
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Choices {
    /// The user's kind, over our guess.
    pub kind: Option<AxisKind>,
    /// The band's edges as dragged, over our suggestion.
    pub band: Option<(f64, f64)>,
    pub jump: bool,
    pub filter: bool,
    pub ends: bool,
}

impl Choices {
    pub fn all() -> Self {
        Self {
            kind: None,
            band: None,
            jump: true,
            filter: true,
            ends: true,
        }
    }
}

/// A band pulled inside `ends`, keeping [`MIN_LIVE`] of travel on each live side.
/// Never panics: ends too close for any band give a band the calibration then refuses (and [`Findings::suggest`]
/// falls back), never a `clamp` with its bounds crossed (the window crashed at the results). A band that came in with
/// width never comes out zero wide: one past the low limit keeps its width there (else a detent in the last 2 % at the
/// low end is crushed to nothing, gone mid-drag).
fn fit_band(kind: AxisKind, (low, high): (f64, f64), (a, b): (f64, f64)) -> (f64, f64) {
    let (a, b) = (a.min(b), a.max(b));
    match kind {
        AxisKind::Free if a >= b => (low, low),
        AxisKind::Free | AxisKind::Centered => {
            let width = b - a;
            let a = between(a, low + MIN_LIVE, high - 2.0 * MIN_LIVE);
            let fitted = between(b, a, high - MIN_LIVE);
            let b = if fitted <= a && width > 0.0 {
                (a + width).min(high - MIN_LIVE)
            } else {
                fitted
            };
            (a, b)
        }
        AxisKind::SpringsToEnd { high: false } => (low, between(b, low, high - MIN_LIVE)),
        AxisKind::SpringsToEnd { high: true } => (between(a, low + MIN_LIVE, high), high),
    }
}

/// The zone `band` moved by `d` as a whole (the setup's zone dragged), its width kept: it stops where a live side would
/// keep less than [`MIN_LIVE`], instead of being squeezed at the limit.
pub fn move_zone(
    kind: AxisKind,
    (low, high): (f64, f64),
    (l0, h0): (f64, f64),
    d: f64,
) -> (f64, f64) {
    let (min, max) = match kind {
        AxisKind::Free | AxisKind::Centered => (low + MIN_LIVE, high - MIN_LIVE),
        AxisKind::SpringsToEnd { high: false } => (low, high - MIN_LIVE),
        AxisKind::SpringsToEnd { high: true } => (low + MIN_LIVE, high),
    };
    // A zone already past a limit (its ends changed) never jumps at the grab: it just goes no further out.
    let d = between(d, (min - l0).min(0.0), (max - h0).max(0.0));
    (l0 + d, h0 + d)
}

/// `v` brought between `lo` and `hi`; their middle when they cross (no panic, unlike `f64::clamp`), NaN to `lo`.
fn between(v: f64, lo: f64, hi: f64) -> f64 {
    if lo > hi {
        (lo + hi) / 2.0
    } else if v.is_nan() {
        lo
    } else {
        v.clamp(lo, hi)
    }
}

/// An axis whose readings spread wider than this during hands off, its spikes left out, was touched (raw: 5 % of the
/// travel): it measured nothing, and hands off is asked again (DESIGN.md "Live health", point 11). The checkup's bar
/// too (`sidestick_doctor::checkup`): one bar for both.
pub const TOUCHED: f64 = 0.1;

/// The device's hands off, each axis's readings, its spikes left out by the watch's own definition
/// ([`crate::health::spike_readings`], point 11): no trim by share, every other reading counts. The axes are read
/// together at each poll (one clock), so "the other axes stayed still" reads them; an axis whose times don't match
/// the first one's is looked at alone.
pub fn rest_without_spikes(rests: &BTreeMap<Axis, Vec<Sample>>) -> BTreeMap<Axis, Vec<Sample>> {
    let Some(first) = rests.values().next() else {
        return BTreeMap::new();
    };
    let times: Vec<Duration> = first.iter().map(|s| s.0).collect();
    let columns: Vec<Vec<f64>> = (rests.values())
        .map(|s| match s.iter().map(|x| x.0).eq(times.iter().copied()) {
            true => s.iter().map(|x| x.1).collect(),
            // Not on the same polls: alone (its own times, no other axis).
            false => Vec::new(),
        })
        .collect();
    let refs: Vec<&[f64]> = columns.iter().map(Vec::as_slice).collect();
    let out = crate::health::spike_readings(&times, &refs);
    (rests.iter().zip(out))
        .map(|((&axis, samples), left_out)| {
            let kept: Vec<Sample> = match left_out.len() == samples.len() {
                true => (samples.iter().zip(left_out))
                    .filter(|(_, l)| !l)
                    .map(|(s, _)| *s)
                    .collect(),
                false => {
                    let t: Vec<Duration> = samples.iter().map(|s| s.0).collect();
                    let v: Vec<f64> = samples.iter().map(|s| s.1).collect();
                    let l = crate::health::spike_readings(&t, &[&v]).remove(0);
                    (samples.iter().zip(l))
                        .filter(|(_, l)| !l)
                        .map(|(s, _)| *s)
                        .collect()
                }
            };
            (axis, kept)
        })
        .collect()
}

/// The axes touched during hands off ([`TOUCHED`]), their spikes already left out.
pub fn touched(rests: &BTreeMap<Axis, Vec<Sample>>) -> Vec<Axis> {
    (rests.iter())
        .filter(|(_, s)| {
            let v: Vec<f64> = s.iter().map(|x| x.1).collect();
            min_max(&v).is_some_and(|(lo, hi)| hi - lo > TOUCHED)
        })
        .map(|(&a, _)| a)
        .collect()
}

fn min_max(v: &[f64]) -> Option<(f64, f64)> {
    let mut it = v.iter().copied();
    let first = it.next()?;
    Some(it.fold((first, first), |(a, b), x| (a.min(x), b.max(x))))
}

fn median(v: &[f64]) -> f64 {
    if v.is_empty() {
        return 0.0;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    s[s.len() / 2]
}

/// The ends as held: the value at least [`HELD`] readings reach (a lone spike doesn't count), brought in by the
/// noise so that a full deflection reliably reads 100 % (point 9, step 4: saturate a touch inside).
///
/// The low end is kept at or under 0 and the high one at or over 0: an axis whose whole travel sits on one side of
/// the center (a lever wired to half its range, rare) loses the travel between the center and its near end (known, left
/// as it is).
fn held_ends(limits: &[f64], noise: f64) -> (f64, f64) {
    let mut s = limits.to_vec();
    s.sort_by(f64::total_cmp);
    let k = HELD.min(s.len()) - 1;
    let lo = (s[k] + noise).clamp(-1.0, 0.0);
    let hi = (s[s.len() - 1 - k] - noise).clamp(0.0, 1.0);
    (lo, hi)
}

/// A settle in the "let go" move: where the value stayed still for 150 ms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Settle {
    /// Where it stayed (the run's mean).
    pub at: f64,
    /// A push (a move of 10 % of the travel or more) came before it since the previous settle: a let-go.
    pub after_push: bool,
    /// It came down to here (else up): the farthest it went since the previous settle is above `at`. The side it was
    /// let go from, taken against where it lands, so a hold at the stop before the let-go (a settle of its own) can't
    /// turn it round.
    pub from_above: bool,
}

/// A spring is seen after this many rebounds (H10): nobody pushes and lets go a throttle, and one hand bringing it back
/// can't fake two.
pub const REBOUNDS: usize = 2;

/// A rebound (H10): a let-go (a push of 10 % of the travel or more, then a stop) back near the hands-off spot
/// `rest_mid` (within 5 % of the travel). The one rule for [`analyze`]'s guess and the device's setup's counters.
pub fn rebound(s: &Settle, rest_mid: f64) -> bool {
    s.after_push && (s.at - rest_mid).abs() <= PUSH / 2.0
}

/// The settles in the "let go" move, in order: the device's setup counts the let-gos on each side with it while the
/// user moves; [`analyze`] reads them for the kind and the rest band.
pub fn let_go_settles(samples: &[Sample], noise: f64) -> Vec<Settle> {
    settles(samples, noise)
}

fn settles(samples: &[Sample], noise: f64) -> Vec<Settle> {
    let mut s = Settles::new(noise);
    for &sample in samples {
        s.push(sample);
    }
    s.found
}

/// The settles found so far, one reading at a time: the device's setup keeps one per axis while the user moves, so
/// a frame never walks the whole move again. [`let_go_settles`] is the same, at once.
#[derive(Debug, Clone)]
pub struct Settles {
    tol: f64,
    /// The still run's first reading, and the sum and count of its readings since.
    start: Option<Sample>,
    sum: f64,
    n: usize,
    counted: bool,
    last_settle: Option<f64>,
    far: bool,
    /// The lowest and highest it went since the last settle: which side it came from.
    low: f64,
    high: f64,
    found: Vec<Settle>,
}

impl Settles {
    pub fn new(noise: f64) -> Self {
        Self {
            tol: STILL + 2.0 * noise,
            start: None,
            sum: 0.0,
            n: 0,
            counted: false,
            last_settle: None,
            far: false,
            low: f64::INFINITY,
            high: f64::NEG_INFINITY,
            found: Vec::new(),
        }
    }

    pub fn push(&mut self, (t, v): Sample) {
        if let Some(s) = self.last_settle
            && (v - s).abs() >= PUSH
        {
            self.far = true;
        }
        (self.low, self.high) = (self.low.min(v), self.high.max(v));
        // Moved from where the run started: a new run starts here.
        let Some((t0, _)) = self.start.filter(|&(_, v0)| (v - v0).abs() <= self.tol) else {
            self.start = Some((t, v));
            (self.sum, self.n, self.counted) = (v, 1, false);
            return;
        };
        self.sum += v;
        self.n += 1;
        if !self.counted && t.saturating_sub(t0) >= SETTLE {
            self.counted = true;
            let mean = self.sum / self.n as f64;
            self.found.push(Settle {
                at: mean,
                after_push: self.last_settle.is_some() && self.far,
                from_above: self.high - mean > mean - self.low,
            });
            self.last_settle = Some(mean);
            self.far = false;
            (self.low, self.high) = (mean, mean);
        }
    }

    pub fn found(&self) -> &[Settle] {
        &self.found
    }
}

/// How many times the value went out of the rest (1.5 % of the travel past `rest`, widened by the noise) and came back
/// near it (within 1 %) or crossed it to the other side: the "around the rest" move's progress, each pass a chance for
/// the jump check to see the center. Near, not into the hands-off spot: a stick lands a hair elsewhere each time
/// (else a mini-stick's passes never count).
pub fn rest_passes(samples: &[Sample], rest: (f64, f64), noise: f64) -> usize {
    let mut p = RestPasses::new(rest, noise);
    for &(_, v) in samples {
        p.push(v);
    }
    p.passes()
}

/// [`rest_passes`] one reading at a time (the device's setup keeps one per axis while the user moves).
#[derive(Debug, Clone)]
pub struct RestPasses {
    mid: f64,
    out: f64,
    near: f64,
    passes: usize,
    /// The side it went out on (+1 above, -1 below), while it's out.
    away: Option<f64>,
}

impl RestPasses {
    pub fn new(rest: (f64, f64), noise: f64) -> Self {
        let half = (rest.1 - rest.0) / 2.0 + noise;
        Self {
            mid: (rest.0 + rest.1) / 2.0,
            out: half + 0.03,
            near: half + 0.02,
            passes: 0,
            away: None,
        }
    }

    pub fn push(&mut self, v: f64) {
        let d = v - self.mid;
        if d.abs() > self.out {
            // Out on the other side: it went through the rest.
            if self.away.is_some_and(|side| side != d.signum()) {
                self.passes += 1;
            }
            self.away = Some(d.signum());
        } else if self.away.is_some() && d.abs() <= self.near {
            self.away = None;
            self.passes += 1;
        }
    }

    pub fn passes(&self) -> usize {
        self.passes
    }
}

/// The jump check (point 9, step 4): on each side of the rest, the first value seen past it; a jump when that
/// gap is at least [`JUMP`] wide and the stick crossed it [`CROSSINGS`] times (values never seen there although it
/// passed many times).
fn jumps(values: &[f64], rest: (f64, f64), noise: f64) -> (Option<f64>, Option<f64>) {
    let (lo, hi) = (rest.0 - noise, rest.1 + noise);
    let first_above = values
        .iter()
        .copied()
        .filter(|&v| v > hi)
        .fold(f64::INFINITY, f64::min);
    let first_below = values
        .iter()
        .copied()
        .filter(|&v| v < lo)
        .fold(f64::NEG_INFINITY, f64::max);
    let crossed = |edge: f64, up: bool| {
        let mut n = 0;
        let mut inside = true;
        for &v in values {
            let past = if up { v >= edge } else { v <= edge };
            let home = if up { v <= hi } else { v >= lo };
            if inside && past {
                n += 1;
                inside = false;
            } else if home {
                inside = true;
            }
        }
        n
    };
    let high = (first_above.is_finite()
        && first_above - hi >= JUMP
        && crossed(first_above, true) >= CROSSINGS)
        .then_some(first_above);
    let low = (first_below.is_finite()
        && lo - first_below >= JUMP
        && crossed(first_below, false) >= CROSSINGS)
        .then_some(first_below);
    (low, high)
}

#[cfg(test)]
mod tests;
