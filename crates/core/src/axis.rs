//! Axis setup: smoothing, deadzones, response curve, invert and output limit. This is the body of an axis
//! preset (DESIGN.md "Axis presets").
//!
//! Order, on a value normalized to -1.0 ..= 1.0 (EDGE_CASES O2):
//! 1. deadzones, on the physical axis (what the hand feels: "the last 3 % of the stroke do nothing"),
//! 2. response curve,
//! 3. invert,
//! 4. output limit.
//!
//! Smoothing comes before all of them, on the raw input, in the evaluator (it needs time: [`Smoother`]).
//!
//! Two kinds of axis ([`AxisRange`], EDGE_CASES O4): centered ones (a stick: rest in the middle) and one-sided
//! ones (a brake lever: rest at one stop). A one-sided axis is worked on as 0.0 ..= 1.0, so it has no center
//! deadzone and its curve is soft near the rest position, not in the middle of the stroke.
//!
//! Every step maps the range onto itself, and the constructors refuse settings that couldn't, so a setup
//! that exists is always valid.

use std::fmt;
use std::time::Duration;

/// Why an axis setting was refused.
#[derive(Debug, Clone, PartialEq)]
pub enum AxisSetupError {
    /// A deadzone width outside 0.0 ..= 1.0, or a center plus an end leaving nothing of the stroke.
    Deadzone {
        low_end: f64,
        center: (f64, f64),
        high_end: f64,
    },
    /// Expo amount outside 0.0 ..= 1.0.
    Expo(f64),
    /// Fewer than two curve points.
    TooFewPoints(usize),
    /// A curve point outside -1.0 ..= 1.0.
    PointOutOfRange { x: f64, y: f64 },
    /// Curve points not strictly increasing in x.
    PointsNotIncreasing,
    /// An output limit outside 0 (excluded) ..= 1.
    Limit(f64),
}

impl fmt::Display for AxisSetupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Deadzone {
                low_end,
                center,
                high_end,
            } => write!(
                f,
                "invalid deadzones (low end {low_end}, center {} to {}, high end {high_end}): ends in 0..1, \
                 the center band from low to high, and some stroke left on each side",
                center.0, center.1
            ),
            Self::Expo(k) => write!(f, "expo amount {k} must be in 0..1"),
            Self::TooFewPoints(n) => write!(f, "a curve needs at least 2 points, got {n}"),
            Self::PointOutOfRange { x, y } => write!(f, "curve point ({x}, {y}) is outside -1..1"),
            Self::PointsNotIncreasing => {
                write!(f, "curve points must be sorted by x, with no duplicates")
            }
            Self::Limit(l) => write!(f, "output limit {l} must be above 0 and at most 1"),
        }
    }
}

impl std::error::Error for AxisSetupError {}

/// Deadzones as fractions of the half-stroke: a center of 0.05 ignores the 5 % around the middle, a high end
/// of 0.03 makes the last 3 % before the positive stop already read full. What's left is rescaled, so the
/// output still covers the full range with no jump.
///
/// The center deadzone is a band, `center_low ..= center_high`, read as 0: around the middle by default, but
/// it can sit off-center (a stick that rests a bit off, a band wider on one side). A band of width 0 off the
/// middle just moves the center.
///
/// On a one-sided axis the ends are fractions of the whole stroke (the low end is the rest deadzone, e.g. a
/// brake lever's slack) and the center is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Deadzone {
    low_end: f64,
    center_low: f64,
    center_high: f64,
    high_end: f64,
}

impl Deadzone {
    /// A center band of `center` on each side of the middle.
    pub fn new(low_end: f64, center: f64, high_end: f64) -> Result<Self, AxisSetupError> {
        if !(0.0..1.0).contains(&center) {
            return Err(AxisSetupError::Deadzone {
                low_end,
                center: (-center, center),
                high_end,
            });
        }
        Self::with_band(low_end, (-center, center), high_end)
    }

    /// A center band anywhere: `low ..= high`, both in -1 … 1.
    pub fn with_band(
        low_end: f64,
        (low, high): (f64, f64),
        high_end: f64,
    ) -> Result<Self, AxisSetupError> {
        let end = |w: f64| (0.0..1.0).contains(&w);
        // Each side keeps some stroke between the band and its end deadzone.
        // A band written `nan` is refused as the other settings are: every compare is false for it.
        if !(end(low_end) && end(high_end))
            || !low.is_finite()
            || !high.is_finite()
            || low > high
            || low <= -1.0 + low_end
            || high >= 1.0 - high_end
            || low_end + high_end >= 1.0
        {
            return Err(AxisSetupError::Deadzone {
                low_end,
                center: (low, high),
                high_end,
            });
        }
        Ok(Self {
            low_end,
            center_low: low,
            center_high: high,
            high_end,
        })
    }

    pub fn low_end(&self) -> f64 {
        self.low_end
    }

    /// The center band, `(low, high)`.
    pub fn center_band(&self) -> (f64, f64) {
        (self.center_low, self.center_high)
    }

    /// The width on each side of the middle, when the band is around it; None for an off-center band.
    pub fn center(&self) -> Option<f64> {
        (self.center_low == -self.center_high).then_some(self.center_high)
    }

    pub fn high_end(&self) -> f64 {
        self.high_end
    }

    pub fn apply(&self, value: f64) -> f64 {
        let v = value.clamp(-1.0, 1.0);
        if v > self.center_high {
            ((v - self.center_high) / (1.0 - self.high_end - self.center_high)).min(1.0)
        } else if v < self.center_low {
            ((v - self.center_low) / (self.center_low + 1.0 - self.low_end)).max(-1.0)
        } else {
            0.0
        }
    }

    /// For a one-sided axis, on 0.0 ..= 1.0.
    pub fn apply_one_sided(&self, value: f64) -> f64 {
        let usable = 1.0 - self.low_end - self.high_end;
        ((value.clamp(0.0, 1.0) - self.low_end) / usable).clamp(0.0, 1.0)
    }
}

/// Where an axis rests (EDGE_CASES O4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AxisRange {
    /// Rest in the middle, e.g. a stick or a rudder: -1 … 0 … 1.
    #[default]
    Centered,
    /// Rest at the low stop, e.g. a brake lever or a throttle: 0 … 1. The device still reports its full
    /// range; we read the low stop as 0. A lever resting at the high stop: set `invert`, and its rest
    /// deadzone is the high end (deadzones are on the physical axis, O2).
    OneSided,
}

/// The response curve, applied after the deadzones.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Curve {
    #[default]
    Linear,
    /// Classic RC "expo": softer around the center, same end points. 0 = linear, 1 = cubic.
    Expo(f64),
    /// A smooth curve through user-placed points (monotone cubic, so it never overshoots between points).
    Points(Spline),
}

impl Curve {
    pub fn expo(amount: f64) -> Result<Self, AxisSetupError> {
        if !(0.0..=1.0).contains(&amount) {
            return Err(AxisSetupError::Expo(amount));
        }
        Ok(Self::Expo(amount))
    }

    pub fn points(points: &[(f64, f64)]) -> Result<Self, AxisSetupError> {
        Spline::new(points).map(Self::Points)
    }

    pub fn apply(&self, value: f64) -> f64 {
        let v = value.clamp(-1.0, 1.0);
        match self {
            Self::Linear => v,
            Self::Expo(k) => (1.0 - k) * v + k * v * v * v,
            Self::Points(spline) => spline.eval(v),
        }
    }
}

/// Monotone cubic Hermite spline (Fritsch–Butland tangents) through the curve points. Tangents are computed
/// once here, so evaluating it on the hot path is a search plus a few multiplications.
///
/// Its **softness**: how round it is between the points, 0.0 (straight lines from point to
/// point) ..= 1.0 (the smooth curve, the default). A blend of the two, so it still goes through every point and
/// never overshoots.
#[derive(Debug, Clone, PartialEq)]
pub struct Spline {
    xs: Vec<f64>,
    ys: Vec<f64>,
    tangents: Vec<f64>,
    softness: f64,
    /// The editor keeps its center point on the center line: only a guide for the editor,
    /// saved with the curve so Ctrl+Z covers it; the engine ignores it. On by default.
    center_locked: bool,
}

/// A softness outside 0 ..= 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BadSoftness(pub f64);

impl fmt::Display for BadSoftness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "softness {} must be in 0..1", self.0)
    }
}

impl Spline {
    pub fn new(points: &[(f64, f64)]) -> Result<Self, AxisSetupError> {
        if points.len() < 2 {
            return Err(AxisSetupError::TooFewPoints(points.len()));
        }
        for &(x, y) in points {
            if !((-1.0..=1.0).contains(&x) && (-1.0..=1.0).contains(&y)) {
                return Err(AxisSetupError::PointOutOfRange { x, y });
            }
        }
        if points.windows(2).any(|w| w[1].0 <= w[0].0) {
            return Err(AxisSetupError::PointsNotIncreasing);
        }

        let xs: Vec<f64> = points.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = points.iter().map(|p| p.1).collect();
        let n = xs.len();
        let h: Vec<f64> = xs.windows(2).map(|w| w[1] - w[0]).collect();
        let secants: Vec<f64> = (0..n - 1).map(|k| (ys[k + 1] - ys[k]) / h[k]).collect();

        let mut tangents = vec![0.0; n];
        tangents[0] = secants[0];
        tangents[n - 1] = secants[n - 2];
        for k in 1..n - 1 {
            let (d0, d1) = (secants[k - 1], secants[k]);
            // Flat or a change of direction: a flat tangent keeps the curve from overshooting.
            if d0 * d1 > 0.0 {
                let (h0, h1) = (h[k - 1], h[k]);
                tangents[k] = 3.0 * (h0 + h1) / ((2.0 * h1 + h0) / d0 + (h1 + 2.0 * h0) / d1);
            }
        }
        Ok(Self {
            xs,
            ys,
            tangents,
            softness: 1.0,
            center_locked: true,
        })
    }

    /// The same points, this round between them (0 ..= 1).
    pub fn with_softness(mut self, softness: f64) -> Result<Self, BadSoftness> {
        if !(0.0..=1.0).contains(&softness) {
            return Err(BadSoftness(softness));
        }
        self.softness = softness;
        Ok(self)
    }

    pub fn softness(&self) -> f64 {
        self.softness
    }

    /// The same curve with its center lock on or off (only a guide for the editor).
    pub fn with_center_lock(mut self, locked: bool) -> Self {
        self.center_locked = locked;
        self
    }

    pub fn center_locked(&self) -> bool {
        self.center_locked
    }

    /// The points the curve goes through.
    pub fn points(&self) -> impl Iterator<Item = (f64, f64)> + '_ {
        self.xs.iter().copied().zip(self.ys.iter().copied())
    }

    fn eval(&self, x: f64) -> f64 {
        let n = self.xs.len();
        // Outside the first / last point: hold the end value.
        if x <= self.xs[0] {
            return self.ys[0];
        }
        if x >= self.xs[n - 1] {
            return self.ys[n - 1];
        }
        let k = self.xs.partition_point(|&xk| xk <= x) - 1;
        let h = self.xs[k + 1] - self.xs[k];
        let t = (x - self.xs[k]) / h;
        let (t2, t3) = (t * t, t * t * t);
        let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
        let h10 = t3 - 2.0 * t2 + t;
        let h01 = -2.0 * t3 + 3.0 * t2;
        let h11 = t3 - t2;
        let round = h00 * self.ys[k]
            + h10 * h * self.tangents[k]
            + h01 * self.ys[k + 1]
            + h11 * h * self.tangents[k + 1];
        let straight = self.ys[k] + t * (self.ys[k + 1] - self.ys[k]);
        let y = straight + self.softness * (round - straight);
        y.clamp(-1.0, 1.0)
    }
}

/// How far the output may go on each side, as a fraction of the full range: 0.8 = full stick gives 80 %
/// (a cap, the stroke is scaled, not cut). On the output's sides, after invert. 1.0 by default.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limit {
    low: f64,
    high: f64,
}

impl Default for Limit {
    fn default() -> Self {
        Self {
            low: 1.0,
            high: 1.0,
        }
    }
}

impl Limit {
    pub fn new(low: f64, high: f64) -> Result<Self, AxisSetupError> {
        for l in [low, high] {
            if !(l > 0.0 && l <= 1.0) {
                return Err(AxisSetupError::Limit(l));
            }
        }
        Ok(Self { low, high })
    }

    pub fn low(&self) -> f64 {
        self.low
    }

    pub fn high(&self) -> f64 {
        self.high
    }
}

/// An axis's smoothing: off unless asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Smoothing {
    #[default]
    Off,
    /// This PC's default ([`crate::times`]).
    Default,
    Own(Duration),
}

impl Smoothing {
    /// Its length; zero when off.
    pub fn length(self, times: &crate::times::Times) -> Duration {
        match self {
            Self::Off => Duration::ZERO,
            Self::Default => times.get(crate::times::TimeOf::Smoothing),
            Self::Own(d) => d,
        }
    }
}

/// Everything applied to one axis on its way to an output.
///
/// Order: smoothing (on the raw input, in the evaluator: it needs time), deadzones, curve (per side if
/// `curve_low` is set), invert, output limit.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AxisSetup {
    pub range: AxisRange,
    pub deadzone: Deadzone,
    /// The curve, or the high side's when `curve_low` is set.
    pub curve: Curve,
    /// The low side's curve when it differs from the high side's (centered axes, linear or expo).
    pub curve_low: Option<Curve>,
    pub invert: bool,
    pub limit: Limit,
    /// Smooths the input over about this long (a filter against jitter, adds that much lag).
    pub smoothing: Smoothing,
}

impl AxisSetup {
    /// Nothing drawn on its Range: no curve, no deadzone, no limit. It then gives the same whatever its Range, which only
    /// says where it rests and how it's shown.
    pub fn is_plain(&self) -> bool {
        self.deadzone == Deadzone::default()
            && self.curve == Curve::Linear
            && self.curve_low.is_none()
            && self.limit == Limit::default()
    }

    /// Input and output both on -1.0 ..= 1.0, the full range of the device and of the vJoy axis. A one-sided
    /// axis at rest gives -1.0, the low stop of the vJoy axis.
    pub fn apply(&self, value: f64) -> f64 {
        match self.range {
            AxisRange::Centered => {
                let d = self.deadzone.apply(value);
                let curve = match &self.curve_low {
                    Some(low) if d < 0.0 => low,
                    _ => &self.curve,
                };
                let v = curve.apply(d);
                let v = if self.invert { -v } else { v };
                if v < 0.0 {
                    v * self.limit.low
                } else {
                    v * self.limit.high
                }
            }
            AxisRange::OneSided => self.apply_travel((value.clamp(-1.0, 1.0) + 1.0) / 2.0),
        }
    }

    /// How far the output can go, its limit's ends: `part` for a part of an axis, one-sided whatever `range` says (T1).
    pub fn ends(&self, part: bool) -> (f64, f64) {
        match self.range {
            AxisRange::Centered if !part => (-self.limit.low, self.limit.high),
            _ => (-1.0, 2.0 * self.limit.high - 1.0),
        }
    }

    /// The one-sided path, from the travel (0.0 at rest ..= 1.0 at full): for a one-sided axis, and for a
    /// part of an axis (a split, T1), whatever `range` says about the whole axis.
    pub fn apply_travel(&self, travel: f64) -> f64 {
        let v = self
            .curve
            .apply(self.deadzone.apply_one_sided(travel))
            .clamp(0.0, 1.0);
        let v = if self.invert { 1.0 - v } else { v };
        2.0 * v * self.limit.high - 1.0
    }
}

/// How close a smoother must be to its input to count as caught up.
const SETTLED: f64 = 1e-4;

/// The memory of smoothing for one axis: an exponential filter with a time constant.
#[derive(Debug, Clone, Copy)]
pub struct Smoother {
    value: f64,
    raw: f64,
    at: Duration,
}

impl Smoother {
    /// Starts on the first value, with no lag.
    pub fn new(raw: f64, now: Duration) -> Self {
        Self {
            value: raw,
            raw,
            at: now,
        }
    }

    /// The smoothed value at `now`, the input being `raw`.
    pub fn step(&mut self, raw: f64, now: Duration, smoothing: Duration) -> f64 {
        let dt = now.saturating_sub(self.at).as_secs_f64();
        let a = 1.0 - (-dt / smoothing.as_secs_f64().max(1e-6)).exp();
        self.value += (raw - self.value) * a;
        // Caught up: exactly on its input, so a settled smoother no longer creeps (by less than 1e-4, a few vJoy
        // counts at most) and the step skip can keep its value.
        if (raw - self.value).abs() < SETTLED {
            self.value = raw;
        }
        self.raw = raw;
        self.at = now;
        self.value
    }

    /// A wake whose step was skipped (nothing changed): the clock moves on as a step would, so the next move
    /// eases from this wake, not from the last step (the step skip). Only if the last wake moved it (`at == last`):
    /// a smoother a step doesn't reach (its device in a brief dropout) keeps its clock.
    pub fn idle(&mut self, last: Duration, now: Duration) {
        if self.at == last {
            self.at = now;
        }
    }

    /// Whether it caught up with its input (nothing left to ease).
    pub fn settled(&self) -> bool {
        (self.value - self.raw).abs() < SETTLED
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPS: f64 = 1e-9;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < EPS
    }

    fn samples() -> impl Iterator<Item = f64> {
        (-1000..=1000).map(|i| f64::from(i) / 1000.0)
    }

    #[test]
    fn default_setup_is_identity() {
        let setup = AxisSetup::default();
        for v in samples() {
            assert!(close(setup.apply(v), v));
        }
    }

    #[test]
    fn input_outside_range_is_clamped() {
        let setup = AxisSetup::default();
        assert_eq!(setup.apply(1.5), 1.0);
        assert_eq!(setup.apply(-7.0), -1.0);
    }

    #[test]
    fn center_deadzone_zeroes_the_middle_and_rescales() {
        let dz = Deadzone::new(0.0, 0.1, 0.0).unwrap();
        assert_eq!(dz.apply(0.05), 0.0);
        assert_eq!(dz.apply(-0.1), 0.0);
        assert!(close(dz.apply(0.55), 0.5));
        assert!(close(dz.apply(-0.55), -0.5));
        assert!(close(dz.apply(1.0), 1.0));
    }

    #[test]
    fn end_deadzones_reach_full_early_and_are_independent() {
        let dz = Deadzone::new(0.2, 0.0, 0.1).unwrap();
        assert!(close(dz.apply(0.9), 1.0));
        assert!(close(dz.apply(0.95), 1.0));
        assert!(close(dz.apply(0.45), 0.5));
        assert!(close(dz.apply(-0.8), -1.0));
        assert!(close(dz.apply(-0.4), -0.5));
    }

    #[test]
    fn deadzones_never_jump() {
        let dz = Deadzone::new(0.05, 0.1, 0.03).unwrap();
        let mut prev = dz.apply(-1.0);
        for v in samples().skip(1) {
            let out = dz.apply(v);
            assert!(out >= prev, "not monotone at {v}");
            assert!(out - prev < 0.01, "jump at {v}: {prev} -> {out}");
            prev = out;
        }
    }

    #[test]
    fn invalid_deadzones_are_refused() {
        assert!(Deadzone::new(-0.1, 0.0, 0.0).is_err());
        assert!(Deadzone::new(0.0, 1.0, 0.0).is_err());
        assert!(Deadzone::new(0.0, 0.6, 0.4).is_err());
        assert!(Deadzone::new(0.5, 0.49, 0.0).is_ok());
    }

    #[test]
    fn expo_keeps_end_points_and_center_and_softens_the_middle() {
        let curve = Curve::expo(0.5).unwrap();
        assert!(close(curve.apply(1.0), 1.0));
        assert!(close(curve.apply(-1.0), -1.0));
        assert!(close(curve.apply(0.0), 0.0));
        assert!(curve.apply(0.5) < 0.5);
        assert!(close(curve.apply(-0.3), -curve.apply(0.3)));
        assert!(Curve::expo(1.2).is_err());
    }

    #[test]
    fn spline_goes_through_its_points() {
        let points = [
            (-1.0, -1.0),
            (-0.3, -0.1),
            (0.0, 0.0),
            (0.4, 0.2),
            (1.0, 1.0),
        ];
        let curve = Curve::points(&points).unwrap();
        for (x, y) in points {
            assert!(close(curve.apply(x), y), "at {x}");
        }
    }

    #[test]
    fn spline_is_monotone_and_never_overshoots() {
        // A steep step: a plain cubic spline would overshoot around it.
        let curve = Curve::points(&[(-1.0, -1.0), (-0.1, -0.05), (0.1, 0.9), (1.0, 1.0)]).unwrap();
        let mut prev = curve.apply(-1.0);
        for v in samples().skip(1) {
            let out = curve.apply(v);
            assert!(out >= prev - EPS, "not monotone at {v}");
            assert!((-1.0..=1.0).contains(&out));
            prev = out;
        }
    }

    #[test]
    fn spline_holds_end_values_outside_its_points() {
        let curve = Curve::points(&[(-0.5, -0.8), (0.5, 0.8)]).unwrap();
        assert!(close(curve.apply(-1.0), -0.8));
        assert!(close(curve.apply(0.9), 0.8));
    }

    #[test]
    fn softness_goes_from_straight_lines_to_the_round_curve_through_the_same_points() {
        let pts = [(-1.0, -1.0), (0.0, 0.0), (0.5, 0.2), (1.0, 1.0)];
        let round = Spline::new(&pts).unwrap();
        assert_eq!(round.softness(), 1.0);
        let straight = round.clone().with_softness(0.0).unwrap();
        let half = round.clone().with_softness(0.5).unwrap();
        // Through every point, whatever the softness.
        for (x, y) in pts {
            for s in [&round, &straight, &half] {
                assert!(close(s.eval(x), y));
            }
        }
        // Straight: a line between two points; half: halfway between straight and round.
        assert!(close(straight.eval(0.25), 0.1));
        assert!(close(
            half.eval(0.25),
            (straight.eval(0.25) + round.eval(0.25)) / 2.0
        ));
        assert_eq!(round.with_softness(1.5), Err(BadSoftness(1.5)));
    }

    #[test]
    fn invalid_splines_are_refused() {
        assert_eq!(
            Spline::new(&[(0.0, 0.0)]),
            Err(AxisSetupError::TooFewPoints(1))
        );
        assert_eq!(
            Spline::new(&[(0.0, 0.0), (0.0, 1.0)]),
            Err(AxisSetupError::PointsNotIncreasing)
        );
        assert!(matches!(
            Spline::new(&[(0.0, 0.0), (1.5, 1.0)]),
            Err(AxisSetupError::PointOutOfRange { .. })
        ));
    }

    fn one_sided(deadzone: Deadzone, curve: Curve, invert: bool) -> AxisSetup {
        AxisSetup {
            range: AxisRange::OneSided,
            deadzone,
            curve,
            invert,
            ..AxisSetup::default()
        }
    }

    #[test]
    fn one_sided_axis_keeps_the_full_range() {
        let setup = one_sided(Deadzone::default(), Curve::Linear, false);
        assert!(close(setup.apply(-1.0), -1.0));
        assert!(close(setup.apply(0.0), 0.0));
        assert!(close(setup.apply(1.0), 1.0));
    }

    #[test]
    fn one_sided_rest_deadzone_covers_the_slack_and_center_is_ignored() {
        // 10 % of slack at rest, 5 % at full, and a center that must not matter.
        let setup = one_sided(Deadzone::new(0.1, 0.3, 0.05).unwrap(), Curve::Linear, false);
        assert!(close(setup.apply(-1.0), -1.0));
        assert!(close(setup.apply(-0.8), -1.0)); // travel 0.1: still in the slack
        assert!(close(setup.apply(0.9), 1.0)); // travel 0.95: already full
        // travel 0.525 → (0.525 - 0.1) / 0.85 = 0.5 → output 0
        assert!(close(setup.apply(0.05), 0.0));
    }

    #[test]
    fn one_sided_curve_is_soft_near_rest() {
        let setup = one_sided(Deadzone::default(), Curve::expo(1.0).unwrap(), false);
        // travel 0.5 → cubic 0.125 → output -0.75: far below the middle, unlike a centered axis.
        assert!(close(setup.apply(0.0), -0.75));
        assert!(close(setup.apply(1.0), 1.0));
    }

    #[test]
    fn one_sided_lever_resting_at_the_high_stop_is_inverted() {
        let setup = one_sided(Deadzone::new(0.0, 0.0, 0.1).unwrap(), Curve::Linear, true);
        assert!(close(setup.apply(1.0), -1.0)); // at rest
        assert!(close(setup.apply(0.85), -1.0)); // in the rest slack
        assert!(close(setup.apply(-1.0), 1.0)); // fully pulled
    }

    #[test]
    fn deadzone_ends_must_leave_some_stroke() {
        assert!(Deadzone::new(0.6, 0.0, 0.4).is_err());
    }

    #[test]
    fn steps_run_deadzone_then_curve_then_invert() {
        let setup = AxisSetup {
            deadzone: Deadzone::new(0.0, 0.5, 0.0).unwrap(),
            curve: Curve::expo(1.0).unwrap(),
            invert: true,
            ..AxisSetup::default()
        };
        // 0.75 → deadzone 0.5 → cubic 0.125 → invert -0.125
        assert!(close(setup.apply(0.75), -0.125));
        assert_eq!(setup.apply(0.2), 0.0);
    }

    #[test]
    fn an_off_center_band_reads_as_the_middle_and_both_sides_keep_their_range() {
        // A stick resting at +0.05, with 0.03 of play each way.
        let dz = Deadzone::with_band(0.0, (0.02, 0.08), 0.0).unwrap();
        assert_eq!(dz.apply(0.05), 0.0);
        assert_eq!(dz.apply(0.02), 0.0);
        assert!(close(dz.apply(1.0), 1.0));
        assert!(close(dz.apply(-1.0), -1.0));
        assert!(close(dz.apply(0.54), 0.5)); // (0.54 - 0.08) / 0.92
        assert!(close(dz.apply(-0.49), -0.5)); // (-0.49 - 0.02) / 1.02
        assert_eq!(dz.center(), None);
        // Width 0 off the middle: only moves the center.
        let dz = Deadzone::with_band(0.0, (0.03, 0.03), 0.0).unwrap();
        assert_eq!(dz.apply(0.03), 0.0);
        assert!(dz.apply(0.031) > 0.0 && dz.apply(0.029) < 0.0);
        // A band must leave some stroke on each side.
        assert!(Deadzone::with_band(0.0, (0.1, -0.1), 0.0).is_err());
        // A band written `nan`.
        assert!(Deadzone::with_band(0.0, (f64::NAN, 0.1), 0.0).is_err());
        assert!(Deadzone::with_band(0.0, (0.5, f64::NAN), 0.0).is_err());
        assert!(Deadzone::with_band(0.0, (0.0, 0.95), 0.05).is_err());
    }

    #[test]
    fn a_curve_per_side() {
        let setup = AxisSetup {
            curve: Curve::Linear,
            curve_low: Some(Curve::expo(1.0).unwrap()),
            ..AxisSetup::default()
        };
        assert!(close(setup.apply(0.5), 0.5));
        assert!(close(setup.apply(-0.5), -0.125));
        assert!(close(setup.apply(-1.0), -1.0));
    }

    #[test]
    fn the_output_limit_scales_each_side_after_invert() {
        let setup = AxisSetup {
            limit: Limit::new(0.5, 0.8).unwrap(),
            ..AxisSetup::default()
        };
        assert!(close(setup.apply(1.0), 0.8));
        assert!(close(setup.apply(0.5), 0.4));
        assert!(close(setup.apply(-1.0), -0.5));
        let inverted = AxisSetup {
            invert: true,
            ..setup.clone()
        };
        assert!(close(inverted.apply(1.0), -0.5), "the output's low side");
        // One-sided: full lever gives 80 % of the vJoy axis.
        let lever = AxisSetup {
            range: AxisRange::OneSided,
            limit: Limit::new(0.8, 0.8).unwrap(),
            ..AxisSetup::default()
        };
        assert!(close(lever.apply(-1.0), -1.0));
        assert!(close(lever.apply(1.0), 0.6)); // 0.8 of the travel
        assert!(Limit::new(0.0, 1.0).is_err());
        assert!(Limit::new(1.0, 1.2).is_err());
    }

    #[test]
    fn smoothing_follows_the_input_with_its_time_constant() {
        let ms = Duration::from_millis;
        let mut s = Smoother::new(0.0, ms(0));
        // A jump to 1: after one time constant, ~63 % of the way.
        let v = s.step(1.0, ms(30), ms(30));
        assert!((v - 0.632).abs() < 0.001, "{v}");
        assert!(!s.settled());
        let v = s.step(1.0, ms(300), ms(30));
        assert!(v > 0.9999 && s.settled(), "{v}");
    }
}
