//! Smoothing.

use super::*;

#[test]
fn smoothing_eases_an_axis_and_asks_to_be_stepped_until_it_settles() {
    let setup = AxisSetup {
        smoothing: crate::axis::Smoothing::Own(ms(30)),
        ..AxisSetup::default()
    };
    let p = profile(vec![axis_stack(1, Axis::X, setup, vaxis(1, Axis::X))]);
    let mut e = Evaluator::default();
    let x_at = |e: &mut Evaluator, t: u64, v: f64| {
        e.step(&p, &state(&[x(v)]), ms(t)).axes[&vaxis(1, Axis::X)]
    };
    assert_eq!(x_at(&mut e, 0, 0.0), 0.0);
    assert_eq!(e.next_change(ms(0)), None, "settled");
    let v = x_at(&mut e, 30, 1.0);
    assert!((v - 0.632).abs() < 0.001, "{v}");
    assert_eq!(e.next_change(ms(30)), Some(ms(35)), "still easing");
    assert!(x_at(&mut e, 500, 1.0) > 0.9999);
    assert_eq!(e.next_change(ms(500)), None);
}

#[test]
fn an_axis_follows_at_once_right_after_the_start() {
    let p = profile(vec![axis_stack(
        1,
        Axis::X,
        AxisSetup::default(),
        vaxis(1, Axis::X),
    )]);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[x(0.0)]), ms(0));
    // Within the first 150 ms there's no handover to ease: no lag.
    assert_eq!(
        e.step(&p, &state(&[x(1.0)]), ms(30)).axes[&vaxis(1, Axis::X)],
        1.0
    );
}

#[test]
fn an_axis_the_next_profile_doesnt_drive_eases_back_to_its_rest() {
    // A brake or throttle to its low end, a stick to the middle, eased.
    let brake = AxisSetup {
        range: AxisRange::OneSided,
        ..AxisSetup::default()
    };
    let old = profile(vec![
        axis_stack(1, Axis::X, brake, vaxis(1, Axis::X)),
        axis_stack(1, Axis::Y, AxisSetup::default(), vaxis(1, Axis::Y)),
    ]);
    let new = profile(vec![]);
    let mut e = Evaluator::default();
    let y = (input(1, Control::Axis(Axis::Y)), InputValue::Axis(0.8));
    let held = state(&[x(1.0), y]);
    let before = e.step(&old, &held, ms(0));
    assert!(before.axes[&vaxis(1, Axis::Y)] > 0.7);
    e.new_profile();
    let start = e.step(&new, &held, ms(10));
    let (bx, by) = (
        before.axes[&vaxis(1, Axis::X)],
        before.axes[&vaxis(1, Axis::Y)],
    );
    assert_eq!(start.axes[&vaxis(1, Axis::X)], bx, "no jump at the switch");
    assert_eq!(start.axes[&vaxis(1, Axis::Y)], by);
    assert!(e.next_change(ms(10)).is_some(), "stepped while it eases");
    let half = e.step(&new, &held, ms(85)).axes[&vaxis(1, Axis::X)];
    assert!(half < bx && half > -1.0, "{half}");
    let rested = e.step(&new, &held, ms(400));
    assert_eq!(
        rested.axes[&vaxis(1, Axis::X)],
        -1.0,
        "a one-sided axis rests at its low end"
    );
    assert_eq!(
        rested.axes[&vaxis(1, Axis::Y)],
        0.0,
        "a centered one in the middle"
    );
    e.step(&new, &held, ms(410));
    assert_eq!(e.next_change(ms(410)), None, "settled");
    // Off and the fail-safe put them there too.
    let rests = e.axis_rests();
    assert_eq!(rests[&vaxis(1, Axis::X)], -1.0);
    assert_eq!(rests[&vaxis(1, Axis::Y)], 0.0);
}
