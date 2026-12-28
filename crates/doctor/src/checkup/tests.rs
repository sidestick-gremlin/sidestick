use super::*;
use crate::checkup_file;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn us(n: u64) -> Duration {
    Duration::from_micros(n)
}

fn dev(n: u128) -> DeviceId {
    DeviceId(uuid::Uuid::from_u128(n))
}

/// A device reporting every `every` µs, polled every 1 ms (the finder while it captures): what a poll sees changed.
fn polled(every: u64, for_ms: u64) -> Vec<Duration> {
    let mut seen = Vec::new();
    let mut last_report = None;
    for t in (0..for_ms * 1000).step_by(1000) {
        let report = t / every;
        if last_report != Some(report) {
            seen.push(us(t));
            last_report = Some(report);
        }
    }
    seen
}

#[test]
fn the_rate_is_the_busiest_window_snapped_to_a_common_rate() {
    assert_eq!(report_rate(&polled(8000, 2000)), Some(125));
    assert_eq!(report_rate(&polled(4000, 2000)), Some(250));
    assert_eq!(report_rate(&polled(2000, 2000)), Some(500));
    // A 1 ms poll sees a 1000 Hz device change at every poll: 1000.
    assert_eq!(report_rate(&polled(1000, 2000)), Some(1000));
}

#[test]
fn pauses_in_the_moves_dont_lower_the_rate() {
    // Moving 300 ms, still 700 ms, moving again: the busiest window is a moving one.
    let mut changes: Vec<Duration> = polled(2000, 300);
    changes.extend(polled(2000, 300).into_iter().map(|t| t + ms(1000)));
    assert_eq!(report_rate(&changes), Some(500));
}

#[test]
fn too_few_changes_measure_no_rate() {
    assert_eq!(report_rate(&[ms(1), ms(2), ms(3)]), None);
    // A slow trickle (an axis barely moved): fewer than 20 a second in its busiest window.
    let trickle: Vec<Duration> = (0..30).map(|k| ms(k * 100)).collect();
    assert_eq!(report_rate(&trickle), None);
}

#[test]
fn an_odd_rate_is_rounded_not_snapped() {
    // 180 Hz: no common rate within reach.
    let changes: Vec<Duration> = (0..400).map(|k| us(k * 5556)).collect();
    assert_eq!(report_rate(&changes), Some(180));
}

#[test]
fn rest_noise_is_half_the_whole_spread_its_spikes_left_out() {
    // Every 0.5 ms (the measure's pace), X still, Ry shaking ±0.001 with its lone outer steps: they count (no trim by
    // share, point 11 (a)).
    let times: Vec<Duration> = (0..3000).map(|k| us(k * 500)).collect();
    let mut ry: Vec<f64> = (0..3000)
        .map(|k| if k % 2 == 0 { 0.001 } else { -0.001 })
        .collect();
    ry[100] = 0.002;
    let x = vec![0.0; 3000];
    let rest = |ry: &Vec<f64>| BTreeMap::from([(Axis::X, x.clone()), (Axis::Ry, ry.clone())]);
    assert!((rest_noises(&times, &rest(&ry))[&Axis::Ry] - 0.0015).abs() < 1e-9);
    // The WarBRD's Ry since its flash (H17): one report (2 ms, four polls) at an end, back: left out.
    ry[100] = 0.001;
    ry[1500..1504].fill(1.0);
    let n = rest_noises(&times, &rest(&ry));
    assert!((n[&Axis::Ry] - 0.001).abs() < 1e-9, "{n:?}");
    assert_eq!(n[&Axis::X], 0.0);
}

#[test]
fn a_baseline_measured_with_the_old_trim_against_the_new_rule() {
    // Before point 11 the noise left 2 % out at each end. A throttle's X (60 s rest): ±0.0068 both
    // ways, quiet. The WarBRD's Rx: ±0.0062 trimmed, ±0.0126 whole, past the floor and twice: yellow once, until
    // it's calibrated again (DESIGN.md "Live health" point 11, as built).
    let baseline = |x: f64, rx: f64| Baseline {
        noise: BTreeMap::from([(Axis::X, x), (Axis::Rx, rx)]),
        ..Baseline::default()
    };
    let now = Measured {
        noise: BTreeMap::from([(Axis::X, 0.0068), (Axis::Rx, 0.0126)]),
        ..Measured::default()
    };
    let drift = baseline(0.00679, 0.0062).compare(&now);
    assert!(
        matches!(drift[..], [Drift::Noisier { axis: Axis::Rx, .. }]),
        "{drift:?}"
    );
    // Calibrated again: its new baseline is the new rule's, quiet.
    assert!(baseline(0.0068, 0.0126).compare(&now).is_empty());
}

#[test]
fn a_touched_axis_or_too_few_readings_measure_no_noise() {
    let touched: Vec<f64> = (0..1000).map(|k| k as f64 / 1000.0).collect();
    assert_eq!(rest_noise(&touched), None);
    assert_eq!(rest_noise(&[0.0; 10]), None);
}

/// A calibration's capture: hands off for 3 s then moves for 4 s, read every ms, a device reporting at 500 Hz while
/// moving. `signals`: its event set with each change.
fn capture(signals: bool) -> Recorder {
    let mut r = Recorder::default();
    for t in 0..3000u64 {
        let v = if t % 3 == 0 { 0.002 } else { 0.0 };
        r.feed(
            Step::HandsOff,
            ms(t),
            &[(Axis::X, v), (Axis::Y, 0.0)],
            t % 3 == 0,
            signals,
        );
    }
    for t in 3000..7000u64 {
        let changed = t % 2 == 0;
        let v = ((t - 3000) as f64 / 4000.0).min(1.0);
        r.feed(
            Step::Move,
            ms(t),
            &[(Axis::X, v), (Axis::Y, 0.0)],
            changed,
            signals,
        );
    }
    r
}

#[test]
fn a_capture_measures_noise_rate_and_signals() {
    let m = capture(true).finish();
    assert_eq!(m.rate, Some(500));
    assert_eq!(m.signals, Some(true));
    assert!((m.noise[&Axis::X] - 0.001).abs() < 1e-9);
    assert_eq!(m.noise[&Axis::Y], 0.0);
    assert_eq!(capture(false).finish().signals, Some(false));
}

#[test]
fn readings_right_after_opening_are_dropped() {
    // D10: zero until the first report, then the stick's value: no change counted, no noise from the jump.
    let mut r = Recorder::default();
    r.feed(Step::HandsOff, ms(10), &[(Axis::X, 0.0)], false, false);
    r.feed(Step::HandsOff, ms(20), &[(Axis::X, 0.5)], true, false);
    assert!(r.is_empty());
}

#[test]
fn a_device_not_moved_has_no_rate() {
    let mut r = Recorder::default();
    for t in 300..5000u64 {
        let step = if t < 3000 { Step::HandsOff } else { Step::Move };
        r.feed(
            step,
            ms(t),
            &[(Axis::X, 0.001 * (t % 2) as f64)],
            true,
            true,
        );
    }
    let m = r.finish();
    assert_eq!(m.rate, None);
    // It changed enough to say it signals, though (its noise).
    assert_eq!(m.signals, Some(true));
}

#[test]
fn a_device_that_signals_some_of_its_changes_still_signals() {
    // A report landing between the event's read and the poll: missed now and then.
    let mut r = Recorder::default();
    for t in 300..1300u64 {
        r.feed(Step::Move, ms(t), &[], true, t % 10 != 0);
    }
    assert_eq!(r.finish().signals, Some(true));
}

fn results() -> Results {
    Results {
        at: "2026-11-25 22:10".into(),
        version: "0.1.0".into(),
        start_ms: 12.5,
        list_ms: 40.0,
        devices: vec![DeviceResult {
            id: dev(1),
            name: "VPC Stick".into(),
            open_ms: 30.0,
            poll_us: 45.0,
            noise: BTreeMap::new(),
        }],
        vjoy: vec![
            VjoyResult {
                device: VJoyId(1),
                read_back: ReadBack::Seen(1.5),
                values: None,
            },
            VjoyResult {
                device: VJoyId(2),
                read_back: ReadBack::Held,
                values: None,
            },
        ],
    }
}

#[test]
fn a_healthy_checkup_finds_nothing() {
    assert!(results().findings().is_empty());
}

#[test]
fn a_vjoy_device_not_read_back_is_orange_and_a_slow_list_a_note() {
    let mut r = results();
    r.vjoy[0].read_back = ReadBack::NotSeen;
    r.devices[0].open_ms = 1800.0;
    let f = r.findings();
    assert_eq!(
        f,
        vec![
            Finding {
                level: Level::Gray,
                problem: Problem::SlowDeviceList { ms: 1800 }
            },
            Finding {
                level: Level::Orange,
                problem: Problem::VjoyNoReadBack { device: VJoyId(1) }
            },
        ]
    );
    // Rescaled (a calibration in Windows): orange too, its own finding.
    r.vjoy[0].read_back = ReadBack::Rescaled(1.5);
    let found = r.findings();
    assert_eq!(found.len(), 2);
    assert_eq!(
        found[1],
        Finding {
            level: Level::Orange,
            problem: Problem::VjoyCalibrated { device: VJoyId(1) }
        }
    );
    // Held or not asked: skipped, nothing said.
    r.vjoy[0].read_back = ReadBack::NotAsked;
    assert_eq!(r.findings().len(), 1);
}

#[test]
fn a_slow_or_silent_device_is_said_from_its_baseline() {
    let mut b = Baseline::default();
    b.calibrated(
        "2026-11-25",
        &Measured {
            rate: Some(100),
            rate_at_least: false,
            signals: Some(false),
            noise: BTreeMap::new(),
        },
    );
    let f = b.findings(dev(1));
    assert_eq!(f[0].level, Level::Yellow);
    assert_eq!(
        f[0].problem,
        Problem::SlowReports {
            device: dev(1),
            hz: 100
        }
    );
    assert_eq!(f[1].level, Level::Gray);
    // 125 Hz itself is fine: yellow only below it.
    b.rate = Some(125);
    assert!(
        !b.findings(dev(1))
            .iter()
            .any(|f| matches!(f.problem, Problem::SlowReports { .. }))
    );
    b.rate = Some(250);
    b.signals = Some(true);
    assert!(b.findings(dev(1)).is_empty());
    // Not measured: nothing said (gray in the dialog, never a finding).
    assert!(Baseline::default().findings(dev(1)).is_empty());
}

#[test]
fn a_calibration_replaces_the_measure_and_a_checkup_the_timing() {
    let mut k = Kept::default();
    let key = BaselineKey::Unit(Unit {
        vid: 0x3344,
        serial: "FF00".into(),
    });
    k.calibrated(
        key.clone(),
        "2026-11-20",
        &Measured {
            rate: Some(500),
            rate_at_least: false,
            signals: Some(true),
            noise: [(Axis::X, 0.001)].into(),
        },
    );
    k.record(results(), |_| Some(key.clone()));
    let b = &k.baselines[&key];
    assert_eq!((b.rate, b.poll_us), (Some(500), Some(45.0)));
    assert_eq!(b.checked.as_deref(), Some("2026-11-25 22:10"));
    // A new calibration: its measure is the reference, all of it (no rate this time: none kept).
    k.calibrated(key.clone(), "2026-11-26", &Measured::default());
    let b = &k.baselines[&key];
    assert_eq!((b.rate, b.poll_us), (None, Some(45.0)));
    assert!(b.noise.is_empty());
}

#[test]
fn a_device_not_bound_keeps_no_baseline() {
    let mut k = Kept::default();
    k.record(results(), |_| None);
    assert!(k.baselines.is_empty());
    assert!(k.last.is_some());
}

#[test]
fn drift_from_the_baseline() {
    let mut b = Baseline::default();
    b.calibrated(
        "then",
        &Measured {
            rate: Some(1000),
            rate_at_least: false,
            signals: Some(true),
            noise: [(Axis::X, 0.005), (Axis::Y, 0.0)].into(),
        },
    );
    let now = Measured {
        rate: Some(500),
        rate_at_least: false,
        signals: Some(false),
        noise: [(Axis::X, 0.0125), (Axis::Y, 0.0001)].into(),
    };
    let d = b.compare(&now);
    assert!(d.contains(&Drift::SlowerReports { was: 1000, is: 500 }));
    assert!(d.contains(&Drift::StoppedSignaling));
    assert!(d.iter().any(
        |x| matches!(x, Drift::Noisier { axis: Axis::X, times } if (*times - 2.5).abs() < 1e-9)
    ));
    // Y's noise is under the floor: not compared.
    assert!(
        !d.iter()
            .any(|x| matches!(x, Drift::Noisier { axis: Axis::Y, .. }))
    );
    assert!(b.compare(&Measured::default()).is_empty());
}

#[test]
fn the_file_reads_back_what_it_wrote() {
    let mut k = Kept::default();
    k.calibrated(
        BaselineKey::Unit(Unit {
            vid: 0x3344,
            serial: "FF00".into(),
        }),
        "2026-11-20",
        &Measured {
            rate: Some(500),
            rate_at_least: false,
            signals: Some(true),
            noise: [(Axis::X, 0.001), (Axis::Slider0, 0.0)].into(),
        },
    );
    let mut r = results();
    r.devices[0].noise = [(Axis::Rz, 0.0012)].into();
    // A rescaled vJoy with what it read goes through the file too.
    r.vjoy[1].read_back = ReadBack::Rescaled(2.25);
    r.vjoy[1].values = Some("2 readers: +0.60: before [0.000, 0.000], after [0.000, 0.450]".into());
    k.record(r, |id| Some(BaselineKey::Place(id)));
    if let Some(b) = k.baselines.values_mut().next() {
        b.rate_at_least = true;
    }
    let text = checkup_file::write(&k);
    assert_eq!(checkup_file::parse(&text).unwrap(), k);
    assert!(text.contains("format = 1"));
}

#[test]
fn a_bad_file_is_refused_whole() {
    assert!(checkup_file::parse("format = 2").is_err());
    assert!(checkup_file::parse("format = 1\n[[baseline]]\nat = \"x\"").is_err());
    assert!(
        checkup_file::parse("format = 1\n[[baseline]]\ndevice = \"nope\"").is_err(),
        "a bad device ID"
    );
    assert_eq!(checkup_file::parse("format = 1").unwrap(), Kept::default());
}

#[test]
fn times_out_of_order_never_panic() {
    let mut changes = polled(2000, 1000);
    changes.swap(10, 400);
    changes.reverse();
    assert_eq!(report_rate(&changes), Some(500));
}

/// Moves read every `read` µs from a device reporting every `every` µs.
fn moves(every: u64, read: u64, for_ms: u64) -> Recorder {
    let mut r = Recorder::default();
    let mut last_report = None;
    for t in (1_000_000..1_000_000 + for_ms * 1000).step_by(read as usize) {
        let report = t / every;
        let changed = last_report.is_some_and(|l| l != report);
        last_report = Some(report);
        let v = ((t - 1_000_000) as f64 / (for_ms * 1000) as f64).min(1.0);
        r.feed(Step::Move, us(t), &[(Axis::X, v)], changed, true);
    }
    r
}

#[test]
fn a_device_faster_than_the_reads_is_at_least_their_rate() {
    // On a real PC: reads about 650 a second. A 1000 Hz stick: at least 650, never "650 Hz".
    let m = moves(1000, 1540, 3000).finish();
    assert!(m.rate_at_least, "{m:?}");
    assert!((640..=650).contains(&m.rate.unwrap()), "{m:?}");
    // The rudder's 500 Hz under 650 reads: measured, not capped.
    let m = moves(2000, 1540, 3000).finish();
    assert_eq!((m.rate, m.rate_at_least), (Some(500), false));
}

#[test]
fn an_at_least_rate_is_never_slow() {
    let mut b = Baseline::default();
    b.calibrated(
        "then",
        &Measured {
            rate: Some(120),
            rate_at_least: true,
            ..Measured::default()
        },
    );
    assert!(b.findings(dev(1)).is_empty());
}

fn calibrated_noise(at: &str, noise: f64) -> Baseline {
    let mut b = Baseline::default();
    b.calibrated(
        at,
        &Measured {
            noise: [(Axis::X, noise), (Axis::Y, 0.001)].into(),
            ..Measured::default()
        },
    );
    b
}

fn timed(noise: BTreeMap<Axis, f64>) -> DeviceResult {
    DeviceResult {
        id: dev(1),
        name: "Rudder".into(),
        open_ms: 2.0,
        poll_us: 0.3,
        noise,
    }
}

#[test]
fn a_device_noisier_than_at_its_calibration_is_yellow() {
    let b = calibrated_noise("2026-11-20 10:00", 0.005);
    let d = timed([(Axis::X, 0.0125), (Axis::Y, 0.0011)].into());
    let f = d.drift("2026-11-25 22:00", &b);
    assert_eq!(
        f,
        vec![Finding {
            level: Level::Yellow,
            problem: Problem::Noisier {
                device: dev(1),
                axis: Axis::X,
                tenths: 25
            }
        }]
    );
    // Steady: nothing. Touched during hands off (no noise measured): nothing.
    assert!(
        timed([(Axis::X, 0.006)].into())
            .drift("2026-11-25 22:00", &b)
            .is_empty()
    );
    assert!(
        timed(BTreeMap::new())
            .drift("2026-11-25 22:00", &b)
            .is_empty()
    );
}

#[test]
fn a_calibration_newer_than_the_checkup_is_the_new_reference() {
    let b = calibrated_noise("2026-11-26 09:00", 0.001);
    let d = timed([(Axis::X, 0.02)].into());
    assert!(d.drift("2026-11-25 22:00", &b).is_empty());
    // Never calibrated: nothing to compare with.
    assert!(d.drift("2026-11-25 22:00", &Baseline::default()).is_empty());
}

#[test]
fn a_tiny_noise_doubling_says_nothing() {
    // A WarBRD's Slider 1, 10 steps at its calibration, 20 at the checkup: a non-issue.
    let mut b = Baseline::default();
    b.calibrated(
        "2026-11-25 22:35",
        &Measured {
            noise: [(Axis::Slider0, 0.00032)].into(),
            ..Measured::default()
        },
    );
    let d = timed([(Axis::Slider0, 0.00066)].into());
    assert!(d.drift("2026-11-25 22:36", &b).is_empty());
}

/// Twins told apart: the baselines under `Place` and the last checkup's numbers follow the hardware, as one permutation
/// (three twins turning round); a role whose hardware had none ends with none; a unit's never moves.
#[test]
fn twins_told_apart_move_their_baselines_with_the_hardware() {
    let base = |rate| Baseline {
        rate: Some(rate),
        ..Baseline::default()
    };
    let unit = BaselineKey::Unit(Unit {
        vid: 1,
        serial: "S".into(),
    });
    let mut kept = Kept::default();
    kept.baselines
        .insert(BaselineKey::Place(dev(1)), base(1000));
    kept.baselines.insert(BaselineKey::Place(dev(2)), base(500));
    kept.baselines.insert(unit.clone(), base(250));
    kept.last = Some(Results {
        at: "now".into(),
        version: "0".into(),
        start_ms: 0.0,
        list_ms: 0.0,
        devices: [1, 3]
            .map(|n| DeviceResult {
                id: dev(n),
                name: n.to_string(),
                open_ms: 0.0,
                poll_us: 0.0,
                noise: BTreeMap::new(),
            })
            .into(),
        vjoy: Vec::new(),
    });
    // 1 → 2 → 3 → 1: role 2 reads hardware 1, role 3 hardware 2, role 1 hardware 3 (which had no baseline).
    let takes: BTreeMap<DeviceId, DeviceId> =
        [(dev(2), dev(1)), (dev(3), dev(2)), (dev(1), dev(3))].into();
    kept.permute_places(&takes);
    assert_eq!(kept.baselines[&BaselineKey::Place(dev(2))].rate, Some(1000));
    assert_eq!(kept.baselines[&BaselineKey::Place(dev(3))].rate, Some(500));
    assert!(
        !kept.baselines.contains_key(&BaselineKey::Place(dev(1))),
        "its hardware had none"
    );
    assert_eq!(kept.baselines[&unit].rate, Some(250));
    let ids: Vec<_> = kept
        .last
        .unwrap()
        .devices
        .iter()
        .map(|d| (d.name.clone(), d.id))
        .collect();
    assert_eq!(ids, [("1".into(), dev(2)), ("3".into(), dev(1))]);
}

#[test]
fn a_read_back_passes_on_movement() {
    use crate::checkup::{Reading, reading};
    // On target, from rest or from the other side.
    assert_eq!(reading(0.0, 0.6, 0.6), Reading::OnTarget);
    assert_eq!(reading(0.6, -0.595, -0.6), Reading::OnTarget);
    // Rescaled (a calibration in Windows): most of the step the right way, off target.
    assert_eq!(reading(0.0, 0.45, 0.6), Reading::Moved);
    assert_eq!(reading(0.45, -0.5, -0.6), Reading::Moved);
    assert_eq!(
        reading(0.0, 0.9, 0.6),
        Reading::Moved,
        "past the target counts too"
    );
    // The wrong way (a calibration that turned it round, as seen on a real PC's vJoy 2: -0.42 at rest, +0.60
    // written, -1.00 read): moved too.
    assert_eq!(reading(-0.42, -1.0, 0.6), Reading::Moved);
    assert_eq!(reading(0.0, -0.6, 0.6), Reading::Moved);
    // Not enough or not at all: still.
    assert_eq!(reading(0.0, 0.25, 0.6), Reading::Still);
    assert_eq!(reading(0.1, 0.1, 0.6), Reading::Still);
    // Already on the target: nothing to see.
    assert_eq!(reading(0.6, 0.6, 0.6), Reading::Still);
}

/// The same device under another key (its vendor ID or serial changed): what's kept follows it, and comes back with it; never
/// over what the other key has already.
#[test]
fn what_is_kept_follows_a_device_under_its_new_key() {
    let unit = |serial: &str| {
        BaselineKey::Unit(sidestick_core::bindings::Unit {
            vid: 1,
            serial: serial.into(),
        })
    };
    let mut map = BTreeMap::from([(unit("a"), 1)]);
    move_key(&mut map, &unit("a"), &unit("a"));
    assert_eq!(map, BTreeMap::from([(unit("a"), 1)]));
    move_key(&mut map, &unit("a"), &unit("b"));
    assert_eq!(map, BTreeMap::from([(unit("b"), 1)]));
    map.insert(unit("a"), 2);
    move_key(&mut map, &unit("b"), &unit("a"));
    assert_eq!(map, BTreeMap::from([(unit("a"), 2), (unit("b"), 1)]));
}
