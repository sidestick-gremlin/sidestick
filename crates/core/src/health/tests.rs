use super::*;

const TICK: Duration = Duration::from_millis(2);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// A WarBRD-like device: X, Y, Rx, Ry, all watched; Ry filtered or not.
fn warbrd(filter: bool) -> SpikeWatch {
    SpikeWatch::new(
        [
            (Axis::X, false),
            (Axis::Y, false),
            (Axis::Rx, false),
            (Axis::Ry, filter),
        ],
        TICK,
    )
}

fn report(x: f64, y: f64, rx: f64, ry: f64) -> [(Axis, f64); 4] {
    [(Axis::X, x), (Axis::Y, y), (Axis::Rx, rx), (Axis::Ry, ry)]
}

fn ry(w: &SpikeWatch) -> SpikeCounts {
    w.counts().find(|&(a, _)| a == Axis::Ry).unwrap().1
}

#[test]
fn the_definition() {
    assert!(is_jump(0.0, -1.0, 0.0));
    assert!(is_jump(0.0, 0.6, 0.049));
    assert!(!is_jump(0.0, 0.59, 0.0), "under 30 % of the travel");
    assert!(!is_jump(0.0, -1.0, 0.05), "the other axes moved: a flick");
    assert!(came_back(0.0, 0.2) && came_back(0.0, -0.2));
    assert!(!came_back(0.0, 0.21));
}

#[test]
fn the_tick() {
    assert_eq!(tick_of(Some(500)), ms(2));
    assert_eq!(tick_of(Some(125)), ms(8));
    assert_eq!(tick_of(None), FALLBACK_TICK);
    assert_eq!(tick_of(Some(0)), FALLBACK_TICK);
}

/// A WarBRD after its firmware update (raw HID): one report at exactly an end, back at center
/// the next, the other axes still.
#[test]
fn a_spike_is_caught_and_its_return_is_not_one_more() {
    let mut w = warbrd(false);
    w.report(ms(0), &report(0.008, 0.007, 0.011, 0.0));
    w.report(ms(2), &report(0.008, 0.007, 0.011, -1.0));
    assert_eq!(w.pass(Axis::Ry, -1.0), -1.0, "watched only: it passes");
    w.report(ms(4), &report(0.008, 0.007, 0.011, 0.011));
    w.report(ms(6), &report(0.008, 0.007, 0.011, 0.0));
    assert_eq!(
        ry(&w),
        SpikeCounts {
            caught: 1,
            at_end: 1,
            ..Default::default()
        }
    );
}

#[test]
fn a_move_that_stays_never_counts() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    // A switch mapped as an axis: one jump, and it stays.
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    assert_eq!(w.pass(Axis::Ry, 1.0), 0.0, "held until the next report");
    w.report(ms(4), &report(0.0, 0.0, 0.01, 1.0));
    assert_eq!(w.pass(Axis::Ry, 1.0), 1.0, "confirmed: it passes");
    w.report(ms(6), &report(0.0, 0.0, 0.0, 1.0));
    assert_eq!(ry(&w), SpikeCounts::default());
    assert_eq!(w.deadline(), None);
}

#[test]
fn a_flick_is_not_a_spike() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    // The mini-stick's other axis swings with it (seen through DirectInput, several reports in one reading).
    w.report(ms(2), &report(0.0, 0.0, 0.12, 0.8));
    assert_eq!(w.pass(Axis::Ry, 0.8), 0.8, "never held: not a spike");
    w.report(ms(4), &report(0.0, 0.0, -0.05, 0.05));
    assert_eq!(ry(&w), SpikeCounts::default());
}

#[test]
fn a_spike_during_a_manoeuvre_still_counts() {
    let mut w = warbrd(false);
    w.report(ms(0), &report(0.30, -0.20, 0.0, 0.0));
    // The main stick in hard use: 1.6 % of the travel between two reports at most (recorded).
    w.report(ms(2), &report(0.33, -0.22, 0.0, 1.0));
    w.report(ms(4), &report(0.36, -0.24, 0.0, 0.0));
    assert_eq!(ry(&w).caught, 1);
}

#[test]
fn the_filter_drops_a_spike() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.01));
    w.report(ms(2), &report(0.0, 0.0, 0.0, -1.0));
    assert_eq!(w.pass(Axis::Ry, -1.0), 0.01, "held where it was");
    assert_eq!(w.pass(Axis::Rx, 0.0), 0.0, "the other axes pass");
    assert_eq!(w.deadline(), Some(ms(2) + TICK * 2 + HOLD_MARGIN));
    w.report(ms(4), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(w.pass(Axis::Ry, 0.0), 0.0);
    assert_eq!(w.deadline(), None);
    assert_eq!(
        ry(&w),
        SpikeCounts {
            caught: 1,
            dropped: 1,
            at_end: 1,
            ..Default::default()
        }
    );
}

/// A report on the deadline itself still drops the spike: the wake's report comes before [`SpikeWatch::expire`].
#[test]
fn a_report_on_the_deadline_still_drops_it() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    w.report(ms(7), &report(0.0, 0.0, 0.0, 0.0));
    w.expire(ms(7));
    assert_eq!(ry(&w).dropped, 1);
    assert_eq!(ry(&w).got_through, 0);
}

/// A real jump the device then holds (no next report) reads its new value on the deadline's wake itself, not one wake (up
/// to 20 ms) later.
#[test]
fn a_held_jump_with_no_report_passes_on_the_deadlines_wake() {
    let mut w = warbrd(true);
    w.at_wake(ms(0), Some(&report(0.0, 0.0, 0.0, 0.0)));
    w.at_wake(ms(2), Some(&report(0.0, 0.0, 0.0, 0.9)));
    assert_eq!(w.pass(Axis::Ry, 0.9), 0.0, "held");
    let deadline = w.deadline().unwrap();
    w.at_wake(deadline - ms(1), None);
    assert_eq!(w.pass(Axis::Ry, 0.9), 0.0, "not yet");
    // The deadline's wake, the device silent: what goes to the engine this wake is the new value.
    w.at_wake(deadline, None);
    assert_eq!(w.pass(Axis::Ry, 0.9), 0.9);
    assert_eq!(w.deadline(), None);
}

/// The same entry, a report on the deadline bringing it back: still dropped, never "got through".
#[test]
fn at_the_wake_a_report_on_the_deadline_still_drops_it() {
    let mut w = warbrd(true);
    w.at_wake(ms(0), Some(&report(0.0, 0.0, 0.0, 0.0)));
    w.at_wake(ms(2), Some(&report(0.0, 0.0, 0.0, 1.0)));
    let deadline = w.deadline().unwrap();
    w.at_wake(deadline, Some(&report(0.0, 0.0, 0.0, 0.0)));
    assert_eq!(w.pass(Axis::Ry, 0.0), 0.0);
    assert_eq!(ry(&w).dropped, 1);
    assert_eq!(ry(&w).got_through, 0);
}

#[test]
fn past_its_deadline_a_held_jump_passes_and_its_return_got_through() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    w.expire(ms(6));
    assert_eq!(w.pass(Axis::Ry, 1.0), 0.0, "not yet");
    w.expire(ms(7));
    assert_eq!(
        w.pass(Axis::Ry, 1.0),
        1.0,
        "the device was silent: it passes"
    );
    assert_eq!(w.deadline(), None);
    // The return, late: a spike that read through.
    w.report(ms(9), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(
        ry(&w),
        SpikeCounts {
            caught: 1,
            got_through: 1,
            at_end: 1,
            ..Default::default()
        }
    );
    // And the return isn't a spike of its own.
    w.report(ms(11), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(ry(&w).caught, 1);
}

#[test]
fn past_its_deadline_a_real_move_just_passed() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 0.9));
    w.expire(ms(10));
    w.report(ms(500), &report(0.0, 0.0, 0.0, 0.9));
    assert_eq!(ry(&w), SpikeCounts::default());
}

#[test]
fn a_watched_only_jump_never_has_a_deadline() {
    let mut w = warbrd(false);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    assert_eq!(w.deadline(), None);
    w.expire(ms(100));
    w.report(ms(102), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(ry(&w).caught, 1);
}

#[test]
fn the_first_report_has_nothing_to_compare_with() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 1.0));
    assert_eq!(w.pass(Axis::Ry, 1.0), 1.0);
    w.report(ms(2), &report(0.0, 0.0, 0.0, 0.0));
    assert!(
        w.deadline().is_some(),
        "from there on it is judged: this jump is held"
    );
}

#[test]
fn a_dropout_forgets_what_was_waiting() {
    let mut w = warbrd(true);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    w.reset();
    assert_eq!(w.pass(Axis::Ry, 1.0), 1.0);
    assert_eq!(w.deadline(), None);
    // Back with the axis elsewhere: nothing to compare with.
    w.report(ms(900), &report(0.0, 0.0, 0.0, 1.0));
    w.report(ms(902), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(ry(&w), SpikeCounts::default());
}

#[test]
fn an_axis_not_watched_is_never_held_nor_counted() {
    let mut w = SpikeWatch::new([(Axis::X, true)], TICK);
    w.report(ms(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(ms(2), &report(0.0, 0.0, 0.0, 1.0));
    assert_eq!(w.pass(Axis::Ry, 1.0), 1.0);
    w.report(ms(4), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(w.counts().count(), 1, "only X is listed");
    assert!(SpikeWatch::new([], TICK).is_empty());
}

/// A burst like a recorded one (15 in 40 s, each back after one or two ticks), filtered: every one dropped,
/// none got through, the engine never reads an end.
#[test]
fn a_burst_is_dropped_whole() {
    let mut w = warbrd(true);
    let mut t = 0;
    w.report(ms(t), &report(0.0, 0.0, 0.0, 0.0));
    for n in 0..15 {
        t += 2;
        let end = if n % 2 == 0 { -1.0 } else { 1.0 };
        w.report(ms(t), &report(0.0, 0.0, 0.0, end));
        assert_eq!(w.pass(Axis::Ry, end), 0.0);
        // Two of the recorded 15 came back after two ticks (4 ms), on the deadline.
        t += if n % 7 == 0 { 4 } else { 2 };
        w.report(ms(t), &report(0.0, 0.0, 0.0, 0.0));
        w.expire(ms(t));
        for _ in 0..100 {
            t += 2;
            w.report(ms(t), &report(0.0, 0.0, 0.0, 0.0));
        }
    }
    assert_eq!(w.caught(), 15);
    assert_eq!(
        ry(&w),
        SpikeCounts {
            caught: 15,
            dropped: 15,
            at_end: 15,
            got_through: 0,
        }
    );
}

/// The one of the recorded 15 that came back 4.002 ms after its jump (two ticks and 2 µs): dropped, thanks to the
/// margin.
#[test]
fn just_past_two_ticks_is_still_dropped() {
    let mut w = warbrd(true);
    let us = Duration::from_micros;
    w.report(us(0), &report(0.0, 0.0, 0.0, 0.0));
    w.report(us(2_000), &report(0.0, 0.0, 0.0, -1.0));
    w.expire(us(6_001));
    w.report(us(6_002), &report(0.0, 0.0, 0.0, 0.0));
    assert_eq!(ry(&w).dropped, 1);
    assert_eq!(ry(&w).got_through, 0);
}

/// The finder's pace while Off (H20): every read is a report, the next one up to 20 ms later, well past the hold's
/// deadline with no wake between. A spike's return read then is still dropped; a jump that stays passes at that read.
#[test]
fn at_the_finders_pace_a_return_past_the_deadline_still_drops_it() {
    let mut w = SpikeWatch::new([(Axis::Ry, true)], TICK);
    w.at_wake(ms(0), Some(&report(0.0, 0.0, 0.0, 0.0)));
    w.at_wake(ms(20), Some(&report(0.0, 0.0, 0.0, -1.0)));
    assert_eq!(w.pass(Axis::Ry, -1.0), 0.0, "held");
    w.at_wake(ms(40), Some(&report(0.0, 0.0, 0.0, 0.0)));
    assert_eq!(w.pass(Axis::Ry, 0.0), 0.0);
    assert_eq!(ry(&w).dropped, 1);
    assert_eq!(ry(&w).got_through, 0);
    // A real jump: held one read, then it passes.
    w.at_wake(ms(60), Some(&report(0.0, 0.0, 0.0, 0.9)));
    assert_eq!(w.pass(Axis::Ry, 0.9), 0.0);
    w.at_wake(ms(80), Some(&report(0.0, 0.0, 0.0, 0.9)));
    assert_eq!(w.pass(Axis::Ry, 0.9), 0.9);
}

/// Polls every `step_us`, Ry at `ry(i)`, X at `x(i)`.
fn polls(
    n: usize,
    step_us: u64,
    x: impl Fn(usize) -> f64,
    ry: impl Fn(usize) -> f64,
) -> (Vec<Duration>, Vec<f64>, Vec<f64>) {
    let times = (0..n)
        .map(|i| Duration::from_micros(i as u64 * step_us))
        .collect();
    ((times), (0..n).map(x).collect(), (0..n).map(ry).collect())
}

#[test]
fn a_spike_polled_fast_is_left_out_whole_its_return_kept() {
    // The WarBRD's shape since its flash (H17): one report (2 ms) at an end, back at center; polled every 0.5 ms, so
    // the same reading four times.
    let (t, x, ry) = polls(
        100,
        500,
        |_| 0.001,
        |i| if (40..44).contains(&i) { 1.0 } else { 0.0 },
    );
    let out = spike_readings(&t, &[&x, &ry]);
    let left: Vec<usize> = (0..100).filter(|&i| out[1][i]).collect();
    assert_eq!(left, vec![40, 41, 42, 43]);
    assert!(!out[0].contains(&true), "X never");
}

#[test]
fn a_spike_polled_slow_is_one_reading() {
    // The calibration's capture, every 8 ms: the spike in one reading.
    let (t, x, ry) = polls(50, 8000, |_| 0.0, |i| if i == 20 { -1.0 } else { 0.01 });
    let out = spike_readings(&t, &[&x, &ry]);
    assert_eq!((0..50).filter(|&i| out[1][i]).collect::<Vec<_>>(), vec![20]);
}

#[test]
fn not_spikes_a_flick_a_hand_held_and_the_old_tail() {
    // A flick: the other axis moves too.
    let (t, x, ry) = polls(
        50,
        8000,
        |i| if i == 20 { 0.2 } else { 0.0 },
        |i| if i == 20 { 1.0 } else { 0.0 },
    );
    assert!(!spike_readings(&t, &[&x, &ry])[1].contains(&true));
    // Held at the end longer than a run (a hand, or a switch mapped as an axis): counted.
    let (t, x, ry) = polls(
        200,
        500,
        |_| 0.0,
        |i| if (40..100).contains(&i) { 1.0 } else { 0.0 },
    );
    assert!(!spike_readings(&t, &[&x, &ry])[1].contains(&true));
    // Never back: a real move.
    let (t, x, ry) = polls(50, 8000, |_| 0.0, |i| if i >= 20 { 1.0 } else { 0.0 });
    assert!(!spike_readings(&t, &[&x, &ry])[1].contains(&true));
    // The shape before the flash, as DirectInput saw it in the capture of 2026-11-27 13:14: 0.021 → 0.184 → 0.043,
    // a 16 % jump, under the definition's 30 % (left open, H17: a touch for the calibration).
    let vals = [0.021, 0.021, 0.184, 0.043, 0.032, 0.032];
    let t: Vec<Duration> = (0..6).map(|i| ms(8 * i)).collect();
    let x = [0.0; 6];
    assert!(!spike_readings(&t, &[&x, &vals])[1].contains(&true));
}

#[test]
fn two_spikes_back_to_back_and_a_column_not_aligned() {
    let (t, x, ry) = polls(
        60,
        8000,
        |_| 0.0,
        |i| if i == 20 || i == 22 { 1.0 } else { 0.0 },
    );
    let out = spike_readings(&t, &[&x, &ry]);
    assert_eq!(
        (0..60).filter(|&i| out[1][i]).collect::<Vec<_>>(),
        vec![20, 22]
    );
    // A column shorter than the polls: looked at alone, nothing left out.
    let short = [0.0, 1.0];
    assert_eq!(spike_readings(&t, &[&short]), vec![vec![false, false]]);
}
