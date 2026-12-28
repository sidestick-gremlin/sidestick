//! The checkup dialog's words (DESIGN.md "The checkup is the deep probes"): one line per device (its baseline, from
//! its calibration), per vJoy device (the write and read-back) and for Windows' device list, each with its level's
//! color. Pure, tested anywhere; the dialog (`checkup_dialog.rs`) draws them.

use sidestick_core::level::Level;
use sidestick_doctor::checkup::{
    Baseline, DeviceResult, ReadBack, Results, SLOW_HZ, SLOW_LIST_MS, VjoyResult,
};

use crate::i18n::Words;

/// A line and its color: green fine, gray not measured or skipped, yellow / orange a finding.
pub type Line = (String, Level);

/// A device's line: its rate, whether it signals and its noise at rest from its calibration, its noise now from the
/// last checkup's hands off (`now`, with that checkup's time), or "not measured yet" (gray: a state not known yet is
/// gray).
pub fn device(w: &Words, baseline: Option<&Baseline>, now: Option<(&DeviceResult, &str)>) -> Line {
    let Some(b) = baseline.filter(|b| b.calibrated.is_some()) else {
        return (w.get("checkup.device.not_measured", &[]), Level::Gray);
    };
    let mut parts = Vec::new();
    let mut level = Level::Green;
    match (b.rate, b.rate_at_least) {
        (Some(hz), true) => parts.push(w.get(
            "checkup.device.rate_at_least",
            &[("hz", &w.number(f64::from(hz), 0))],
        )),
        (Some(hz), false) => {
            parts.push(w.get(
                "checkup.device.rate",
                &[("hz", &w.number(f64::from(hz), 0))],
            ));
            if hz < SLOW_HZ {
                level = Level::Yellow;
            }
        }
        (None, _) => parts.push(w.get("checkup.device.rate_unknown", &[])),
    }
    if b.signals == Some(false) {
        parts.push(w.get("checkup.device.no_signals", &[]));
    }
    // The axis a finding is about, named (the noisiest one beside a Slider 1 finding would read backwards); else
    // the noisiest at its calibration. As a share of the travel (raw noise is half the spread on -1 … 1:
    // × 50 = % of the travel), at its calibration and now.
    let pct = |n: f64| w.number(n * 50.0, 2);
    let drifted = now.and_then(|(d, at)| {
        (d.drift(at, b).into_iter()).find_map(|f| match f.problem {
            sidestick_core::setup::Problem::Noisier { axis, .. } => Some(axis),
            _ => None,
        })
    });
    let shown = match drifted {
        Some(axis) => b.noise.get_key_value(&axis),
        None => (b.noise.iter()).max_by(|x, y| x.1.total_cmp(y.1)),
    };
    if let Some((axis, n)) = shown {
        let mut said = w.get("checkup.device.noise", &[("pct", &pct(*n))]);
        if drifted.is_some() {
            said = w.labeled(&crate::describe::axis(w, *axis), &said);
            level = Level::Yellow;
        }
        parts.push(said);
        if let Some((d, _)) = now
            && let Some(is) = d.noise.get(axis)
        {
            parts.push(w.get("checkup.device.noise_now", &[("pct", &pct(*is))]));
        }
    }
    (parts.join(" · "), level)
}

/// A vJoy device's line.
pub fn vjoy(w: &Words, v: &VjoyResult) -> Line {
    let n = v.device.0.to_string();
    match v.read_back {
        ReadBack::Seen(ms) => (
            w.get("checkup.vjoy.seen", &[("n", &n), ("ms", &w.number(ms, 1))]),
            Level::Green,
        ),
        // Rescaled on its way (a calibration in Windows): orange, the doctor's card says how to remove it.
        ReadBack::Rescaled(_) => (w.get("checkup.vjoy.rescaled", &[("n", &n)]), Level::Orange),
        ReadBack::NotSeen => (w.get("checkup.vjoy.not_seen", &[("n", &n)]), Level::Orange),
        ReadBack::Held => (w.get("checkup.vjoy.held", &[("n", &n)]), Level::Gray),
        ReadBack::NotAsked => (w.get("checkup.vjoy.not_asked", &[("n", &n)]), Level::Gray),
    }
}

/// Windows' device list: the slowest of the list and the opens.
pub fn list(w: &Words, r: &Results) -> Line {
    let slowest = (r.devices.iter().map(|d| d.open_ms)).fold(r.list_ms, f64::max);
    let level = match slowest > SLOW_LIST_MS {
        true => Level::Gray,
        false => Level::Green,
    };
    (
        w.get("checkup.list", &[("ms", &w.number(slowest, 0))]),
        level,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::output::VJoyId;
    use sidestick_doctor::checkup::Measured;

    fn calibrated(rate: Option<u32>, signals: Option<bool>) -> Baseline {
        let mut b = Baseline::default();
        b.calibrated(
            "2026-11-25",
            &Measured {
                rate,
                rate_at_least: false,
                signals,
                noise: [(sidestick_core::input::Axis::X, 0.001)].into(),
            },
        );
        b
    }

    #[test]
    fn a_device_says_its_rate_and_noise_or_not_measured() {
        let w = Words::english();
        assert_eq!(
            device(&w, Some(&calibrated(Some(1000), Some(true))), None),
            ("1,000 Hz · noise at rest ±0.05 %".into(), Level::Green)
        );
        let (text, level) = device(&w, Some(&calibrated(Some(100), Some(false))), None);
        assert_eq!(level, Level::Yellow);
        assert!(text.starts_with("100 Hz · doesn't signal"), "{text}");
        // 125 Hz itself is fine.
        assert_eq!(
            device(&w, Some(&calibrated(Some(125), Some(true))), None).1,
            Level::Green
        );
        assert_eq!(device(&w, None, None).1, Level::Gray);
        // Timed by a checkup, never calibrated: not measured.
        assert_eq!(device(&w, Some(&Baseline::default()), None).1, Level::Gray);
    }

    #[test]
    fn a_device_says_its_noise_now_and_yellow_once_twice_as_noisy() {
        let w = Words::english();
        let b = calibrated(Some(1000), Some(true));
        let now = |n: f64| DeviceResult {
            id: sidestick_core::input::DeviceId(uuid::Uuid::from_u128(1)),
            name: "Rudder".into(),
            open_ms: 2.0,
            poll_us: 0.3,
            noise: [(sidestick_core::input::Axis::X, n)].into(),
        };
        let steady = now(0.0011);
        let (text, level) = device(&w, Some(&b), Some((&steady, "2026-11-26 10:00")));
        assert_eq!(text, "1,000 Hz · noise at rest ±0.05 % · now ±0.06 %");
        assert_eq!(level, Level::Green);
        let worse = now(0.012);
        assert_eq!(
            device(&w, Some(&b), Some((&worse, "2026-11-26 10:00"))).1,
            Level::Yellow
        );
        let mut fast = b.clone();
        fast.rate_at_least = true;
        assert!(
            device(&w, Some(&fast), None)
                .0
                .starts_with("at least 1,000 Hz")
        );
    }

    #[test]
    fn vjoy_lines_by_how_the_read_back_went() {
        let w = Words::english();
        let line = |read_back| {
            vjoy(
                &w,
                &VjoyResult {
                    device: VJoyId(2),
                    read_back,
                    values: None,
                },
            )
        };
        assert_eq!(
            line(ReadBack::Seen(1.24)).0,
            "vJoy 2 passes values on (1.2 ms)"
        );
        assert_eq!(line(ReadBack::NotSeen).1, Level::Orange);
        assert_eq!(line(ReadBack::Rescaled(1.0)).1, Level::Orange);
        assert_eq!(line(ReadBack::Held).1, Level::Gray);
        assert_eq!(line(ReadBack::NotAsked).1, Level::Gray);
    }
}
