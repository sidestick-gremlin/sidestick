use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A stream at 1 kHz from these values, one per millisecond, starting at `from`.
fn stream(from: u64, values: impl IntoIterator<Item = f64>) -> Vec<Sample> {
    (from..).zip(values).map(|(t, v)| (ms(t), v)).collect()
}

/// `n` readings at `v`, shaken by ±`noise` (a fixed saw, so tests don't depend on randomness).
fn still(v: f64, noise: f64, n: usize) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| v + noise * [-1.0, 0.0, 1.0, 0.0][i % 4])
}

/// A slow straight move from `a` to `b` in `n` readings.
fn ramp(a: f64, b: f64, n: usize) -> impl Iterator<Item = f64> {
    (0..n).map(move |i| a + (b - a) * i as f64 / (n - 1) as f64)
}

fn centered(band: (f64, f64)) -> AxisCalibration {
    AxisCalibration::new(AxisKind::Centered, (-1.0, 1.0), band, 0.0).unwrap()
}

fn centered_with(ends: (f64, f64), band: (f64, f64)) -> AxisCalibration {
    AxisCalibration::new(AxisKind::Centered, ends, band, 0.0).unwrap()
}

#[test]
fn a_centered_axis_is_flat_in_its_band_then_straight_to_each_end() {
    let c = centered((-0.1, 0.2));
    assert_eq!(c.map(-0.1), 0.0);
    assert_eq!(c.map(0.0), 0.0);
    assert_eq!(c.map(0.2), 0.0);
    assert!(
        (c.map(-0.55) - -0.5).abs() < 1e-12,
        "each side scaled on its own"
    );
    assert!((c.map(0.6) - 0.5).abs() < 1e-12);
    assert_eq!(c.map(-1.0), -1.0);
    assert_eq!(c.map(1.0), 1.0);
}

#[test]
fn ends_not_reached_read_as_full_travel_past_them() {
    let c = AxisCalibration::new(AxisKind::Centered, (-0.9, 0.94), (0.0, 0.0), 0.0).unwrap();
    assert_eq!(c.map(0.94), 1.0);
    assert_eq!(c.map(0.99), 1.0, "past the measured end it holds");
    assert_eq!(c.map(-0.9), -1.0);
    assert!((c.map(0.47) - 0.5).abs() < 1e-12);
}

#[test]
fn an_axis_springing_to_an_end_rests_at_that_end() {
    let low = AxisCalibration::new(
        AxisKind::SpringsToEnd { high: false },
        (-1.0, 1.0),
        (0.5, -0.96),
        0.0,
    )
    .unwrap();
    assert_eq!(low.band(), (-1.0, -0.96), "its band starts at its end");
    assert_eq!(low.map(-0.98), -1.0);
    assert!(
        (low.map(0.02) - 0.0).abs() < 1e-12,
        "halfway along its live travel"
    );
    assert_eq!(low.map(1.0), 1.0);
    let high = AxisCalibration::new(
        AxisKind::SpringsToEnd { high: true },
        (-1.0, 1.0),
        (0.9, 0.0),
        0.0,
    )
    .unwrap();
    assert_eq!(high.map(0.95), 1.0);
    assert_eq!(high.map(-1.0), -1.0);
}

#[test]
fn a_free_axis_without_a_detent_is_a_straight_line() {
    for band in [(0.0, 0.0), (0.5, 0.0)] {
        let c = AxisCalibration::new(AxisKind::Free, (-0.96, 0.96), band, 0.0).unwrap();
        assert_eq!(c.band(), (-0.96, -0.96));
        assert!(!c.has_zone());
        assert_eq!(c.map(0.0), 0.0);
        assert_eq!(c.map(0.96), 1.0);
        assert_eq!(c.map(-0.96), -1.0);
        assert_eq!(c.map(0.48), 0.5);
    }
    assert!(!AxisCalibration::identity().has_zone());
}

/// A throttle's detent: flat at the value its middle has on the line, each side straight from
/// there, no step; in the middle it reads as a centered axis does.
#[test]
fn a_free_axis_with_a_detent_is_flat_there_without_a_step() {
    let mid = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (-0.02, 0.02), 0.0).unwrap();
    let stick = centered((-0.02, 0.02));
    assert!(mid.has_zone());
    for raw in [-1.0, -0.5, -0.02, -0.01, 0.0, 0.015, 0.02, 0.3, 1.0] {
        assert!((mid.map(raw) - stick.map(raw)).abs() < 1e-12, "{raw}");
    }
    // Off center: flat at 0.4 (the line's value at 0.4), continuous at both edges, ends kept.
    let off = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (0.35, 0.45), 0.0).unwrap();
    assert!((off.map(0.4) - 0.4).abs() < 1e-12);
    assert!((off.map(0.35) - 0.4).abs() < 1e-12 && (off.map(0.45) - 0.4).abs() < 1e-12);
    assert!((off.map(0.3499999) - 0.4).abs() < 1e-5 && (off.map(0.4500001) - 0.4).abs() < 1e-5);
    assert_eq!((off.map(-1.0), off.map(1.0)), (-1.0, 1.0));
    // Over the middle but not centered on it (a slider, 2026-11-30: 47.7 % to 50.8 %, ends ±0.9975):
    // exactly 0 inside, as a stick's center, not its own middle's -1.6 %; each side straight to its end.
    let (band, ends) = ((-0.0468, 0.0152), (-0.9975, 0.9975));
    let slider = AxisCalibration::new(AxisKind::Free, ends, band, 0.0).unwrap();
    let stick = centered_with(ends, band);
    for raw in [-0.9975, -0.5, -0.0468, -0.02, 0.0, 0.0152, 0.4, 0.9975] {
        assert!((slider.map(raw) - stick.map(raw)).abs() < 1e-12, "{raw}");
    }
    assert_eq!(slider.map(-0.02), 0.0);
    assert_eq!((slider.map(-0.9975), slider.map(0.9975)), (-1.0, 1.0));
    // A detent leaving no live travel on a side is refused, like a stick's band.
    assert_eq!(
        AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (0.0, 0.99), 0.0),
        Err(CalibrationError::Band)
    );
}

/// Changing the kind gives that kind's default zone, never one from another kind's data, and never zero wide (a throttle
/// switched to "springs to the center" got both handles on one spot).
#[test]
fn another_kind_gets_its_default_zone_never_a_zero_wide_one() {
    let throttle = Findings {
        kind: AxisKind::Free,
        rest: (0.6, 0.6),
        noise: 0.0,
        ends: (-1.0, 1.0),
        jump: (None, None),
        held_center: false,
    };
    assert_eq!(throttle.suggested_band(AxisKind::Free), (-1.0, -1.0));
    let (lo, hi) = throttle.suggested_band(AxisKind::Centered);
    assert!(
        (lo + 0.06).abs() < 1e-12 && (hi - 0.06).abs() < 1e-12,
        "{lo} {hi}"
    );
    let c = throttle.suggest(&Choices {
        kind: Some(AxisKind::Centered),
        ..Choices::all()
    });
    assert_eq!(c.kind(), AxisKind::Centered);
    assert!(c.band().1 - c.band().0 > 0.1, "{:?}", c.band());
    assert_eq!(
        throttle.suggested_band(AxisKind::SpringsToEnd { high: true }),
        (0.88, 1.0)
    );
    // The capture's own kind, measured with no width at all: still apart.
    let still = Findings {
        kind: AxisKind::Centered,
        rest: (0.0, 0.0),
        ..throttle
    };
    let (lo, hi) = still.suggested_band(AxisKind::Centered);
    assert!(hi - lo >= MIN_ZONE * 2.0 - 1e-12, "{lo} {hi}");
    // A narrow zone that was really measured keeps its width (a precise stick).
    let precise = Findings {
        rest: (0.0, 0.002),
        ..still
    };
    let (lo, hi) = precise.suggested_band(AxisKind::Centered);
    assert!((hi - lo - 0.003).abs() < 1e-12, "{lo} {hi}");
    assert_eq!(detent_zone((-1.0, 1.0)), (-0.06, 0.06));
}

#[test]
fn a_calibration_that_cant_work_is_refused() {
    let new = |ends, band, filter| AxisCalibration::new(AxisKind::Centered, ends, band, filter);
    assert_eq!(
        new((0.5, -0.5), (0.0, 0.0), 0.0),
        Err(CalibrationError::Ends)
    );
    assert_eq!(
        new((-1.2, 1.0), (0.0, 0.0), 0.0),
        Err(CalibrationError::Ends)
    );
    assert_eq!(
        new((-1.0, 1.0), (0.2, 0.1), 0.0),
        Err(CalibrationError::Band)
    );
    assert_eq!(
        new((-1.0, 1.0), (-0.99, 0.0), 0.0),
        Err(CalibrationError::Band),
        "no live travel left"
    );
    assert_eq!(
        new((-1.0, 1.0), (0.0, 0.0), -0.1),
        Err(CalibrationError::Filter)
    );
    assert_eq!(
        new((-1.0, 1.0), (0.0, 0.0), 0.5),
        Err(CalibrationError::Filter)
    );
}

#[test]
fn the_noise_filter_ignores_changes_smaller_than_the_noise() {
    let cal = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (0.0, 0.0), 0.05).unwrap();
    let mut device = DeviceCalibration::new();
    device.insert(Axis::Rz, AxisSetupState::Calibrated(cal));
    device.insert(Axis::X, AxisSetupState::Skipped);
    let mut c = Calibrator::new(&device);
    assert!(!c.is_empty());
    let first = c.apply(Axis::Rz, 0.10);
    assert!((first - 0.10).abs() < 1e-12);
    assert_eq!(c.apply(Axis::Rz, 0.14), first, "under the filter: kept");
    assert_eq!(c.apply(Axis::Rz, 0.06), first);
    assert!(
        (c.apply(Axis::Rz, 0.16) - 0.16).abs() < 1e-12,
        "past it: through"
    );
    assert_eq!(
        c.apply(Axis::X, 0.33),
        0.33,
        "a skipped axis passes as it is"
    );
    assert_eq!(c.apply(Axis::Y, -0.2), -0.2, "and one not calibrated");
    assert!(Calibrator::new(&DeviceCalibration::new()).is_empty());
}

#[test]
fn fully_calibrated_needs_every_axis_and_skipped_ones_keep_it_yellow() {
    let mut d = DeviceCalibration::new();
    d.insert(Axis::X, AxisSetupState::Calibrated(centered((0.0, 0.0))));
    assert!(!fully_calibrated(&d, &[Axis::X, Axis::Y]));
    d.insert(Axis::Y, AxisSetupState::Skipped);
    assert!(!fully_calibrated(&d, &[Axis::X, Axis::Y]));
    d.insert(Axis::Y, AxisSetupState::Calibrated(centered((0.0, 0.0))));
    assert!(fully_calibrated(&d, &[Axis::X, Axis::Y]));
}

/// A stick resting a bit off center, from the left at -0.03 and from the right at 0.02, noise ±0.002.
fn off_center_stick() -> Capture {
    let mut let_go = Vec::new();
    let mut t = 0;
    let mut push = |values: Vec<f64>| {
        let n = values.len() as u64;
        let_go.extend(stream(t, values));
        t += n;
    };
    push(still(0.0, 0.002, 300).collect());
    for _ in 0..3 {
        push(
            ramp(0.0, -0.9, 80)
                .chain(ramp(-0.9, -0.03, 20))
                .chain(still(-0.03, 0.002, 300))
                .collect(),
        );
        push(
            ramp(-0.03, 0.9, 80)
                .chain(ramp(0.9, 0.02, 20))
                .chain(still(0.02, 0.002, 300))
                .collect(),
        );
    }
    Capture {
        rest: stream(0, still(0.0, 0.002, 3000)),
        limits: stream(
            0,
            ramp(-1.0, 1.0, 400)
                .chain(ramp(1.0, -1.0, 400))
                .chain(ramp(-1.0, 1.0, 400)),
        ),
        let_go,
        slow: stream(0, ramp(-0.2, 0.2, 2000).chain(ramp(0.2, -0.2, 2000))),
    }
}

#[test]
fn an_off_center_stick_gets_a_band_from_where_it_settles_on_each_side() {
    let f = analyze(&off_center_stick()).unwrap();
    assert_eq!(f.kind, AxisKind::Centered);
    assert!(
        (f.rest.0 - -0.03).abs() < 0.003 && (f.rest.1 - 0.02).abs() < 0.003,
        "{:?}",
        f.rest
    );
    assert!((f.noise - 0.002).abs() < 1e-9);
    assert!(!f.noisy());
    assert_eq!(f.jump, (None, None), "slow moves cover the center");
    assert_eq!(f.short(), (false, false));
    let (a, z) = f.suggested_band(AxisKind::Centered);
    // The measured band (rest ± noise) widened by a quarter of itself on each side.
    let (lo, hi) = (f.rest.0 - f.noise, f.rest.1 + f.noise);
    assert!(
        (a - (lo - (hi - lo) / 4.0)).abs() < 1e-12 && (z - (hi + (hi - lo) / 4.0)).abs() < 1e-12
    );
    let c = f.suggest(&Choices::all());
    assert_eq!(c.kind(), AxisKind::Centered);
    assert_eq!(c.map(-0.03), 0.0);
    assert_eq!(c.map(0.02), 0.0);
}

#[test]
fn a_vendor_deadzone_is_found_and_folded_in() {
    // The device reads 0 inside ±0.08, then jumps: values between never show.
    let dz = |v: f64| if v.abs() < 0.08 { 0.0 } else { v };
    let mut cap = off_center_stick();
    for s in [&mut cap.let_go, &mut cap.slow, &mut cap.rest] {
        for x in s.iter_mut() {
            x.1 = dz(x.1);
        }
    }
    let f = analyze(&cap).unwrap();
    assert_eq!(f.kind, AxisKind::Centered);
    let (lo, hi) = f.jump;
    assert!(
        lo.is_some_and(|v| (v - -0.08).abs() < 0.001),
        "{:?}",
        f.jump
    );
    assert!(hi.is_some_and(|v| (v - 0.08).abs() < 0.001), "{:?}", f.jump);
    let c = f.suggest(&Choices::all());
    assert_eq!(
        c.map(hi.unwrap()),
        0.0,
        "the first value after the jump is the new 0 %"
    );
    assert!(c.map(0.5) > 0.4, "then a straight line to the end");
    let left = f.suggest(&Choices {
        jump: false,
        ..Choices::all()
    });
    assert!(left.band().1 < 0.08, "left alone: only the rest band");
}

#[test]
fn a_jump_needs_the_stick_to_cross_it_several_times() {
    // A single fast sweep skipping values isn't a jump.
    let values: Vec<f64> = still(0.0, 0.0, 300).chain([0.1, 0.5, 0.9]).collect();
    assert_eq!(jumps(&values, (0.0, 0.0), 0.0), (None, None));
}

#[test]
fn a_lone_spike_past_the_end_doesnt_count() {
    let mut cap = off_center_stick();
    cap.limits = stream(0, ramp(-0.9, 0.9, 400).chain(ramp(0.9, -0.9, 400)));
    cap.limits.push((ms(900), 1.0));
    let f = analyze(&cap).unwrap();
    assert!((f.ends.1 - (0.9 - f.noise)).abs() < 1e-9, "{:?}", f.ends);
    assert_eq!(f.short(), (true, true));
    let c = f.suggest(&Choices::all());
    assert_eq!(c.map(0.9), 1.0, "full deflection reads 100 %");
    let whole = f.suggest(&Choices {
        ends: false,
        ..Choices::all()
    });
    assert!(whole.map(0.9) < 1.0, "left alone: the whole travel");
}

#[test]
fn an_axis_not_moved_isnt_measured() {
    let mut cap = off_center_stick();
    cap.limits = stream(0, still(0.0, 0.002, 1000));
    assert_eq!(analyze(&cap), None);
    cap.limits.clear();
    assert_eq!(analyze(&cap), None);
}

#[test]
fn a_noisy_axis_gets_the_filter_only_if_taken() {
    let mut cap = off_center_stick();
    cap.rest = stream(0, still(0.0, 0.03, 3000));
    let f = analyze(&cap).unwrap();
    assert!(f.noisy());
    assert!(
        (f.suggest(&Choices::all()).filter() - 0.06).abs() < 1e-9,
        "the whole spread"
    );
    let left = f.suggest(&Choices {
        filter: false,
        ..Choices::all()
    });
    assert_eq!(left.filter(), 0.0);
}

/// A filter of half the spread would let the jitter go on between the two extremes.
#[test]
fn the_noise_filter_takes_a_noisy_rest_down_to_one_value() {
    let mut cap = off_center_stick();
    cap.rest = stream(0, still(0.3, 0.03, 3000));
    let f = analyze(&cap).unwrap();
    let mut device = DeviceCalibration::new();
    device.insert(
        Axis::X,
        AxisSetupState::Calibrated(
            AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), (0.0, 0.0), f.filter()).unwrap(),
        ),
    );
    let mut c = Calibrator::new(&device);
    // Started at the low extreme, then the whole saw, many times over.
    let out: Vec<f64> = std::iter::once(0.27)
        .chain(still(0.3, 0.03, 400))
        .map(|v| c.apply(Axis::X, v))
        .collect();
    assert!(
        out.iter().all(|&v| v == out[0]),
        "one value out: {:?}",
        &out[..8]
    );
}

#[test]
fn with_the_filter_a_dragged_band_keeps_the_rest_and_the_filter() {
    let mut cap = off_center_stick();
    cap.rest = stream(0, still(0.0, 0.03, 3000));
    let f = analyze(&cap).unwrap();
    let narrow = Choices {
        band: Some((-0.01, 0.01)),
        ..Choices::all()
    };
    let c = f.suggest(&narrow);
    let filter = c.filter();
    assert!(c.band().0 <= f.rest.0 - filter && c.band().1 >= f.rest.1 + filter);
    // Without the filter, the drag is the user's.
    let c = f.suggest(&Choices {
        filter: false,
        ..narrow
    });
    assert_eq!(c.band(), (-0.01, 0.01));
}

#[test]
fn a_lever_springing_to_its_low_end() {
    let rest = -0.98;
    let mut let_go = stream(0, still(rest, 0.001, 300));
    for k in 0..4 {
        let t = 300 + k * 500;
        let_go.extend(stream(
            t,
            ramp(rest, 0.8, 80)
                .chain(ramp(0.8, rest, 20))
                .chain(still(rest, 0.001, 300)),
        ));
    }
    let cap = Capture {
        rest: stream(0, still(rest, 0.001, 2000)),
        limits: stream(0, ramp(-1.0, 1.0, 400).chain(ramp(1.0, -1.0, 400))),
        let_go,
        slow: Vec::new(),
    };
    let f = analyze(&cap).unwrap();
    assert_eq!(f.kind, AxisKind::SpringsToEnd { high: false });
    let c = f.suggest(&Choices::all());
    assert_eq!(c.map(rest), -1.0);
    assert!(c.map(0.5) > 0.4);
}

#[test]
fn a_throttle_left_where_it_is_is_free() {
    // Parked mid-travel: pushed up it stays up, pushed down it stays down (H10).
    let mut let_go = stream(0, still(0.1, 0.001, 300));
    let_go.extend(stream(
        300,
        ramp(0.1, 0.7, 100).chain(still(0.7, 0.001, 300)),
    ));
    let_go.extend(stream(
        700,
        ramp(0.7, -0.6, 150).chain(still(-0.6, 0.001, 300)),
    ));
    let_go.extend(stream(
        1150,
        ramp(-0.6, 0.6, 150).chain(still(0.6, 0.001, 300)),
    ));
    let cap = Capture {
        rest: stream(0, still(0.1, 0.001, 2000)),
        limits: stream(0, ramp(-1.0, 1.0, 400).chain(ramp(1.0, -1.0, 400))),
        let_go,
        slow: Vec::new(),
    };
    let f = analyze(&cap).unwrap();
    assert_eq!(f.kind, AxisKind::Free);
    let c = f.suggest(&Choices::all());
    assert_eq!(c.kind(), AxisKind::Free);
    assert!((c.map(0.0)).abs() < 0.01);
}

#[test]
fn without_let_go_it_stays_where_left() {
    // Free until a spring is seen (H10): a guess from where it rests would make throttles, left anywhere, springs.
    let mut cap = off_center_stick();
    cap.let_go.clear();
    assert_eq!(analyze(&cap).unwrap().kind, AxisKind::Free);
    cap.rest = stream(0, still(0.97, 0.001, 2000));
    assert_eq!(analyze(&cap).unwrap().kind, AxisKind::Free);
}

#[test]
fn a_spring_needs_two_rebounds() {
    // A throttle parked at 0.1, pushed up, then brought back by hand once: one rebound, still free. A second: a spring.
    let rest = 0.1;
    let push_back = |t: u64| {
        stream(
            t,
            ramp(rest, 0.7, 100)
                .chain(still(0.7, 0.001, 300))
                .chain(ramp(0.7, rest, 100))
                .chain(still(rest, 0.001, 300)),
        )
    };
    let mut let_go = stream(0, still(rest, 0.001, 300));
    let_go.extend(push_back(300));
    let cap = |let_go: Vec<Sample>| Capture {
        rest: stream(0, still(rest, 0.001, 2000)),
        limits: stream(0, ramp(-1.0, 1.0, 400).chain(ramp(1.0, -1.0, 400))),
        let_go,
        slow: Vec::new(),
    };
    assert_eq!(analyze(&cap(let_go.clone())).unwrap().kind, AxisKind::Free);
    let_go.extend(push_back(1100));
    assert_eq!(analyze(&cap(let_go)).unwrap().kind, AxisKind::Centered);
}

#[test]
fn a_rebound_is_a_let_go_back_near_the_rest() {
    let back = Settle {
        at: 0.05,
        after_push: true,
        from_above: true,
    };
    assert!(rebound(&back, 0.0));
    assert!(
        !rebound(&Settle { at: 0.15, ..back }, 0.0),
        "left elsewhere"
    );
    assert!(
        !rebound(
            &Settle {
                after_push: false,
                ..back
            },
            0.0
        ),
        "no push before it"
    );
}

#[test]
fn the_users_kind_and_dragged_band_win_and_stay_valid() {
    let f = analyze(&off_center_stick()).unwrap();
    let c = f.suggest(&Choices {
        kind: Some(AxisKind::SpringsToEnd { high: false }),
        ..Choices::all()
    });
    assert_eq!(c.kind(), AxisKind::SpringsToEnd { high: false });
    let dragged = f.suggest(&Choices {
        band: Some((0.3, -0.2)),
        ..Choices::all()
    });
    assert_eq!(dragged.band(), (-0.2, 0.3), "edges put in order");
    // A band dragged over an end still leaves live travel.
    let wide = f.suggest(&Choices {
        band: Some((-2.0, 2.0)),
        ..Choices::all()
    });
    assert!(wide.map(1.0) == 1.0 && wide.map(-1.0) == -1.0);
}

#[test]
fn let_gos_are_counted_with_their_side() {
    let cap = off_center_stick();
    let s = let_go_settles(&cap.let_go, 0.002);
    let pushed: Vec<_> = s.iter().filter(|s| s.after_push).collect();
    assert_eq!(pushed.len(), 6, "{s:?}");
    assert_eq!(pushed.iter().filter(|s| s.from_above).count(), 3);
    assert!(!s[0].after_push, "the first stillness is no let-go");
}

#[test]
fn a_let_go_held_at_the_stop_counts_on_its_own_side() {
    // Pushed to the stop, held there 150 ms or more (a settle of its own), then let go. The side is taken against where
    // it lands, so the hold at the stop can't turn it round.
    let rest = 0.0;
    let held = |to: f64| {
        ramp(rest, to, 100)
            .chain(still(to, 0.001, 300))
            .chain(ramp(to, rest, 50))
            .chain(still(rest, 0.001, 300))
    };
    // A spring's overshoot: let go from the top, past the rest, then back.
    let overshoot = ramp(rest, 0.8, 100)
        .chain(ramp(0.8, -0.04, 40))
        .chain(ramp(-0.04, rest, 10))
        .chain(still(rest, 0.001, 300));
    let moves = still(rest, 0.001, 300)
        .chain(held(1.0))
        .chain(held(-1.0))
        .chain(held(1.0))
        .chain(overshoot);
    let s = let_go_settles(&stream(0, moves), 0.002);
    let rebounds: Vec<_> = s.iter().filter(|s| rebound(s, rest)).collect();
    assert_eq!(rebounds.len(), 4, "{s:?}");
    let above: Vec<_> = rebounds.iter().map(|s| s.from_above).collect();
    assert_eq!(above, [true, false, true, true], "{s:?}");
}

#[test]
fn a_toe_brake_held_pressed_fills_from_above() {
    // Rests at its low end, pressed fully and held a moment, then let go: every let-go from above.
    let press = || {
        ramp(-1.0, 1.0, 100)
            .chain(still(1.0, 0.001, 200))
            .chain(ramp(1.0, -1.0, 50))
            .chain(still(-1.0, 0.001, 300))
    };
    let moves = still(-1.0, 0.001, 300).chain(press()).chain(press());
    let s = let_go_settles(&stream(0, moves), 0.002);
    let rebounds: Vec<_> = s.iter().filter(|s| rebound(s, -1.0)).collect();
    assert_eq!(rebounds.len(), 2, "{s:?}");
    assert!(rebounds.iter().all(|s| s.from_above), "{s:?}");
}

#[test]
fn ends_too_close_never_panic() {
    // `clamp` would panic with min 0.04 and max -0.08, from ends that met at the middle.
    for kind in [
        AxisKind::Centered,
        AxisKind::SpringsToEnd { high: false },
        AxisKind::SpringsToEnd { high: true },
        AxisKind::Free,
    ] {
        let f = Findings {
            kind,
            rest: (0.0, 0.0),
            noise: 0.0,
            ends: (0.0, 0.0),
            jump: (None, None),
            held_center: false,
        };
        let c = f.suggest(&Choices::all());
        assert_eq!(c.ends(), (-1.0, 1.0), "{kind:?}: the whole travel");
        assert!(!fit_band(kind, (0.0, 0.0), (0.3, -0.3)).0.is_nan());
    }
}

#[test]
fn a_detent_at_either_end_keeps_its_width() {
    // A detent in the low end's last 2 % was crushed to zero wide (gone mid-drag) while the high end kept it.
    let ends = (-1.0, 1.0);
    for kind in [AxisKind::Free, AxisKind::Centered] {
        let (a, b) = fit_band(kind, ends, (-0.995, -0.975));
        assert!(b - a > 0.019, "{kind:?} low end: {a} {b}");
        let (a, b) = fit_band(kind, ends, (0.975, 0.995));
        assert!(b - a > 0.019, "{kind:?} high end: {a} {b}");
        // An edge dragged past the limit still clamps on its own.
        assert_eq!(fit_band(kind, ends, (-0.99, 0.2)), (-0.96, 0.2));
    }
    // Through the setup's suggestion: a free axis's detent at the bottom is still a detent.
    let f = Findings {
        kind: AxisKind::Free,
        rest: (0.0, 0.0),
        noise: 0.0,
        ends,
        jump: (None, None),
        held_center: false,
    };
    let c = f.suggest(&Choices {
        band: Some((-0.999, -0.97)),
        ..Choices::all()
    });
    assert!(c.has_zone(), "{:?}", c.band());
}

#[test]
fn a_zone_dragged_whole_stops_at_the_limit_with_its_width() {
    let ends = (-1.0, 1.0);
    for kind in [AxisKind::Free, AxisKind::Centered] {
        let (l, h) = move_zone(kind, ends, (-0.1, -0.06), -5.0);
        assert!(
            (l + 0.96).abs() < 1e-12 && (h - l - 0.04).abs() < 1e-12,
            "{l} {h}"
        );
        let (l, h) = move_zone(kind, ends, (0.06, 0.1), 5.0);
        assert!(
            (h - 0.96).abs() < 1e-12 && (h - l - 0.04).abs() < 1e-12,
            "{l} {h}"
        );
        assert!(near(move_zone(kind, ends, (-0.1, 0.1), 0.25), (0.15, 0.35)));
    }
    // One already past a limit (its ends changed) doesn't jump at the grab, and goes no further out.
    assert!(near(
        move_zone(AxisKind::Free, ends, (-0.99, -0.9), 0.0),
        (-0.99, -0.9)
    ));
    assert!(near(
        move_zone(AxisKind::Free, ends, (-0.99, -0.9), -0.5),
        (-0.99, -0.9)
    ));
    // Springing to an end: its end side may sit at the end.
    let k = AxisKind::SpringsToEnd { high: false };
    assert!(near(move_zone(k, ends, (-0.9, -0.8), -1.0), (-1.0, -0.9)));
}

fn near((a, b): (f64, f64), (x, y): (f64, f64)) -> bool {
    (a - x).abs() < 1e-12 && (b - y).abs() < 1e-12
}

#[test]
fn passes_count_each_trip_out_of_the_rest_and_back() {
    let values: Vec<f64> = still(0.0, 0.0, 10)
        .chain(ramp(0.0, 0.2, 20))
        .chain(ramp(0.2, 0.0, 20))
        .chain(ramp(0.0, -0.2, 20))
        .chain(ramp(-0.2, 0.0, 20))
        .chain(ramp(0.0, 0.02, 5))
        .chain(ramp(0.02, 0.0, 5))
        .collect();
    assert_eq!(
        rest_passes(&stream(0, values), (0.0, 0.0), 0.0),
        2,
        "a nudge inside the margin isn't a pass"
    );
}

#[test]
fn a_center_held_exactly_is_the_vendors_deadzone() {
    // As VPC software does: exactly 0 inside its deadzone, then on from the center, no gap.
    let held = |v: f64| {
        if v.abs() < 0.05 {
            0.0
        } else {
            v - 0.05 * v.signum()
        }
    };
    let mut real = off_center_stick();
    for s in [
        &mut real.rest,
        &mut real.let_go,
        &mut real.slow,
        &mut real.limits,
    ] {
        for x in s.iter_mut() {
            x.1 += 0.0007;
        }
    }
    assert!(
        !analyze(&real).unwrap().held_center,
        "a real sensor's rest isn't exactly 0"
    );
    let mut cap = off_center_stick();
    for s in [
        &mut cap.rest,
        &mut cap.let_go,
        &mut cap.slow,
        &mut cap.limits,
    ] {
        for x in s.iter_mut() {
            x.1 = held(x.1);
        }
    }
    let f = analyze(&cap).unwrap();
    assert!(f.held_center);
    assert!(!f.has_jump(), "no gap: nothing to close");
    assert_eq!(
        f.suggest(&Choices::all()).map(0.0),
        0.0,
        "our rest zone applies on top all the same"
    );
}

#[test]
fn a_coarse_stick_resting_on_its_center_step_is_not_a_vendor_deadzone() {
    // A gamepad's 256 steps, one of them exactly 0 (a DualSense): it rests there, so 0 is
    // frequent, but while it moves 0 is a step like its neighbors, not a plateau.
    let coarse = |v: f64| (v * 127.5).round() / 127.5;
    let mut cap = off_center_stick();
    for s in [
        &mut cap.rest,
        &mut cap.let_go,
        &mut cap.slow,
        &mut cap.limits,
    ] {
        for x in s.iter_mut() {
            x.1 = coarse(x.1 - 0.02);
        }
    }
    // Resting on the center step: at exactly 0 for the whole hands off.
    for x in cap.rest.iter_mut() {
        x.1 = 0.0;
    }
    let f = analyze(&cap).unwrap();
    assert!(!f.held_center, "{f:?}");
    // Held still at its center through much of the moves too (the other stick moved meanwhile, round 3): still a
    // coarse stick's step, not a plateau.
    for s in [&mut cap.limits, &mut cap.slow] {
        let n = s.len();
        for x in s.iter_mut().take(n * 2 / 3) {
            x.1 = 0.0;
        }
    }
    let f = analyze(&cap).unwrap();
    assert!(!f.held_center, "held still: {f:?}");
}

#[test]
fn a_pass_counts_back_near_the_rest_or_through_it() {
    // Back a hair beside where it rested (a mini-stick), then straight through to the other side.
    let values: Vec<f64> = still(0.0, 0.0, 10)
        .chain(ramp(0.0, 0.2, 20))
        .chain(ramp(0.2, 0.012, 20))
        .chain(ramp(0.012, -0.2, 20))
        .chain(ramp(-0.2, 0.2, 2))
        .collect();
    assert_eq!(
        rest_passes(&stream(0, values), (0.0, 0.0), 0.0),
        2,
        "back near, then through"
    );
}

#[test]
fn a_spike_during_hands_off_makes_neither_the_noise_nor_the_rest_zone() {
    // Every millisecond: ±0.002 at rest, one reading at an end in the middle (the WarBRD's Ry since its
    // flash, H17), Y still: left out by the watch's definition, so the noise and the rest are the calm ones.
    let mut c = off_center_stick();
    let calm = analyze(&c).unwrap();
    let mut rest: Vec<f64> = still(0.0, 0.002, 1500).collect();
    rest.push(1.0);
    rest.extend(still(0.0, 0.002, 1499));
    let y: Vec<f64> = vec![0.0; 3000];
    let rests = BTreeMap::from([(Axis::Ry, stream(0, rest)), (Axis::Y, stream(0, y))]);
    let clean = rest_without_spikes(&rests);
    assert_eq!(clean[&Axis::Ry].len(), 2999, "the spike alone");
    assert!(touched(&clean).is_empty());
    c.rest = clean[&Axis::Ry].clone();
    let f = analyze(&c).unwrap();
    assert!((f.noise - 0.002).abs() < 1e-9, "{}", f.noise);
    assert_eq!(f.rest, calm.rest);
    assert!(!f.noisy());
}

#[test]
fn no_trim_by_share_and_a_touch_measures_nothing() {
    // A healthy axis's outer readings (a sensor's lone steps) count: its noise is its whole spread (point 11 (a)).
    let mut rest: Vec<f64> = vec![0.0; 1000];
    rest[10] = 0.004;
    rest[900] = -0.004;
    let rests = BTreeMap::from([(Axis::X, stream(0, rest))]);
    let clean = rest_without_spikes(&rests);
    assert_eq!(clean[&Axis::X].len(), 1000);
    // A hand: 0.3 over a few readings (no spike's one-reading jump), held: touched, and analyze keeps none of it.
    let hand: Vec<f64> = (0..1000)
        .map(|i| if (400..600).contains(&i) { 0.3 } else { 0.0 })
        .collect();
    let rests = BTreeMap::from([(Axis::X, stream(0, hand.clone()))]);
    assert_eq!(touched(&rest_without_spikes(&rests)), vec![Axis::X]);
    let mut c = off_center_stick();
    let calm = analyze(&c).unwrap();
    c.rest = stream(0, hand);
    let f = analyze(&c).unwrap();
    assert_eq!(f.noise, 0.0, "a touch is never the noise");
    assert_ne!(f.rest.1, 0.3);
    assert!(calm.noise > 0.0);
}

#[test]
fn a_dead_axis_never_changes_by_one_count() {
    // A panel's dead Z (H25): the same reading through every move.
    let flat = |n: usize| stream(0, std::iter::repeat_n(0.25, n));
    let cap = Capture {
        rest: flat(300),
        limits: flat(500),
        let_go: flat(500),
        slow: flat(300),
    };
    assert!(dead(&cap));
    assert!(analyze(&cap).is_none(), "not measured either");
    // One count off, anywhere: alive.
    let mut alive = cap.clone();
    alive.slow[10].1 = 0.25 + 1.0 / 32768.0;
    assert!(!dead(&alive));
    // Stopped before its let-gos: says nothing.
    let stopped = Capture {
        let_go: Vec::new(),
        slow: Vec::new(),
        ..cap
    };
    assert!(!dead(&stopped));
    assert!(!dead(&Capture::default()));
    // A real stick isn't dead.
    assert!(!dead(&off_center_stick()));
}

/// Where an axis rests, by its kind and its rest zone together, and what a new mapping of it starts with.
#[test]
fn the_kind_and_the_rest_zone_say_where_an_axis_rests() {
    use crate::axis::AxisRange::{Centered, OneSided};
    let rest = |kind, ends, band| (AxisCalibration::new(kind, ends, band, 0.0).unwrap()).rest();
    let whole = (-1.0, 1.0);
    let free = |band| rest(AxisKind::Free, whole, band);
    let end = |high, band| rest(AxisKind::SpringsToEnd { high }, whole, band);

    assert_eq!(rest(AxisKind::Centered, whole, (-0.05, 0.05)), Rest::Middle);
    assert_eq!(end(false, (-1.0, -0.9)), Rest::Low);
    assert_eq!(end(true, (0.9, 1.0)), Rest::High);

    // Stays where left: its zone decides. None, a throttle: low.
    assert_eq!(free((-1.0, -1.0)), Rest::Low);
    // "Add a rest zone" as it lands, and one dragged onto a notch a little off the middle.
    assert_eq!(free(detent_zone(whole)), Rest::Middle);
    assert_eq!(free((-0.14, -0.06)), Rest::Middle);
    // An afterburner's notch: not where it rests.
    assert_eq!(free((0.6, 0.7)), Rest::Low);
    // At either end, as far as a zone goes (H16): there.
    assert_eq!(free((-0.96, -0.9)), Rest::Low);
    assert_eq!(free((0.9, 0.96)), Rest::High);
    // The middle is the measured travel's.
    let short = (-1.0, 0.2);
    assert_eq!(rest(AxisKind::Free, short, (-0.45, -0.35)), Rest::Middle);

    let starts = [Rest::Middle, Rest::Low, Rest::High].map(|r| (r.setup().range, r.setup().invert));
    assert_eq!(
        starts,
        [(Centered, false), (OneSided, false), (OneSided, true)]
    );
    // At rest, each sends its low end or its middle: 0 %.
    assert_eq!(Rest::Middle.setup().apply(0.0), 0.0);
    assert_eq!(Rest::Low.setup().apply(-1.0), -1.0);
    assert_eq!(Rest::High.setup().apply(1.0), -1.0);
}

#[test]
fn an_axis_not_calibrated_says_nothing_of_its_rest() {
    let mut d = DeviceCalibration::new();
    d.insert(Axis::X, AxisSetupState::Skipped);
    d.insert(Axis::Y, AxisSetupState::Ignored);
    d.insert(
        Axis::Z,
        AxisSetupState::Calibrated(AxisCalibration::identity()),
    );
    assert_eq!(rests(&d), [(Axis::Z, Rest::Low)].into());
}
