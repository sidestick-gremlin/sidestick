//! File → model: axis and button setups, presses.

use std::time::Duration;

use super::{FileAction, FileCenter, FileCurve, FileLimit, FilePress, FilePulse, FileRange};
use crate::axis::{AxisRange, AxisSetup, Curve, Deadzone, Limit, Smoothing};
use crate::button::{ButtonSetup, Press, Pulse, PulseOn};

/// `range`, `deadzone`, `curve` (one, or per side), `invert`, `limit`, `smoothing` (+ `smoothing_ms`, advanced:
/// left out, this PC's default).
pub(super) fn axis_setup(file: &FileAction) -> Result<AxisSetup, String> {
    let range = match file.range {
        Some(FileRange::OneSided) => AxisRange::OneSided,
        Some(FileRange::Centered) | None => AxisRange::Centered,
    };
    let one_sided = range == AxisRange::OneSided;
    let dz = file.deadzone.unwrap_or_default();
    let band = match dz.center {
        FileCenter::Width(w) => (-w, w),
        FileCenter::Band([low, high]) => (low, high),
    };
    if one_sided && band != (0.0, 0.0) {
        return Err("a one-sided axis (brake lever, throttle) has no center deadzone".into());
    }
    let deadzone = match dz.center {
        FileCenter::Width(w) => Deadzone::new(dz.low_end, w, dz.high_end),
        FileCenter::Band(_) => Deadzone::with_band(dz.low_end, band, dz.high_end),
    }
    .map_err(|e| e.to_string())?;
    let (curve, curve_low) = match &file.curve {
        None => (Curve::Linear, None),
        Some(FileCurve::Sides { low, high }) => {
            if one_sided {
                return Err("a one-sided axis has one side: a single curve".into());
            }
            if matches!(**low, FileCurve::Points(..)) || matches!(**high, FileCurve::Points(..)) {
                return Err(
                    "a curve through points already covers both sides: use it alone, not per side"
                        .into(),
                );
            }
            (curve(high)?, Some(curve(low)?))
        }
        Some(c) => (curve(c)?, None),
    };
    let limit = match file.limit {
        None => Ok(Limit::default()),
        Some(FileLimit::Both(l)) => Limit::new(l, l),
        Some(FileLimit::Sides { low, high }) => {
            if one_sided {
                return Err("a one-sided axis has one side: `limit = 0.8`".into());
            }
            Limit::new(low.unwrap_or(1.0), high.unwrap_or(1.0))
        }
    }
    .map_err(|e| e.to_string())?;
    let smoothing = match (file.smoothing, file.smoothing_ms) {
        (None | Some(false), Some(_)) => {
            return Err("`smoothing_ms` needs `smoothing = true`".into());
        }
        (None | Some(false), None) => Smoothing::Off,
        (Some(true), None) => Smoothing::Default,
        (Some(true), Some(ms @ 1..=MAX_SMOOTHING_MS)) => Smoothing::Own(Duration::from_millis(ms)),
        (Some(true), Some(_)) => {
            return Err(format!("`smoothing_ms` goes from 1 to {MAX_SMOOTHING_MS}"));
        }
    };
    Ok(AxisSetup {
        range,
        deadzone,
        curve,
        curve_low,
        invert: file.invert.unwrap_or(false),
        limit,
        smoothing,
    })
}

/// More smoothing than this is lag, not smoothing: 1 s.
pub(super) const MAX_SMOOTHING_MS: u64 = 1000;

pub(super) fn curve(file: &FileCurve) -> Result<Curve, String> {
    match file {
        FileCurve::Linear => Ok(Curve::Linear),
        FileCurve::Expo(k) => Curve::expo(*k).map_err(|e| e.to_string()),
        FileCurve::Points(p, softness, lock) => {
            let points: Vec<(f64, f64)> = p.iter().map(|&[x, y]| (x, y)).collect();
            let spline = crate::axis::Spline::new(&points).map_err(|e| e.to_string())?;
            let spline = spline
                .with_softness(softness.unwrap_or(1.0))
                .map_err(|e| e.to_string())?;
            Ok(Curve::Points(spline.with_center_lock(lock.unwrap_or(true))))
        }
        FileCurve::Sides { .. } => Err("a curve per side can't be nested".into()),
    }
}

/// `invert`, `pulse = "press" | "release" | "both"` and `pulse_ms` (advanced: left out, this PC's default button press).
pub(super) fn button_setup(file: &FileAction, press: Press) -> Result<ButtonSetup, String> {
    let pulse = match (file.pulse, file.pulse_ms) {
        (None, Some(_)) => {
            return Err("`pulse_ms` needs `pulse` (\"press\", \"release\" or \"both\")".into());
        }
        (None, None) => None,
        (Some(on), ms) => {
            let length = match ms {
                None => None,
                Some(ms @ 1..=MAX_PULSE_MS) => Some(Duration::from_millis(ms)),
                Some(_) => return Err(format!("`pulse_ms` goes from 1 to {MAX_PULSE_MS}")),
            };
            let on = match on {
                FilePulse::Press => PulseOn::Press,
                FilePulse::Release => PulseOn::Release,
                FilePulse::Both => PulseOn::Both,
            };
            Some(Pulse { on, length })
        }
    };
    let toggle = file.toggle.unwrap_or(false);
    if toggle && pulse.is_some() {
        return Err("a toggle holds its output: no pulse".into());
    }
    if matches!(press, Press::Short(_)) && pulse.is_some() {
        return Err("a short press is already a click (on its release): no pulse".into());
    }
    Ok(ButtonSetup {
        invert: file.invert.unwrap_or(false),
        pulse,
        toggle,
    })
}

/// `press = "short" | "long"` and `press_ms` (advanced: left out, this PC's default long press).
pub(super) fn press(file: &FileAction) -> Result<Press, String> {
    let threshold = match file.press_ms {
        None => None,
        Some(_) if file.press.is_none() => {
            return Err("`press_ms` needs `press` (\"short\" or \"long\")".into());
        }
        Some(ms @ 1..=MAX_PULSE_MS) => Some(Duration::from_millis(ms)),
        Some(_) => return Err(format!("`press_ms` goes from 1 to {MAX_PULSE_MS}")),
    };
    Ok(match file.press {
        None => Press::Any,
        Some(FilePress::Short) => Press::Short(threshold),
        Some(FilePress::Long) => Press::Long(threshold),
    })
}

/// A pulse longer than this is a hold: 10 s.
pub(super) const MAX_PULSE_MS: u64 = 10_000;
