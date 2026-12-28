//! Zones.

use super::*;

/// Device 1 X (centered): the "Afterburner" zone from 80 % shown, 90 % of the travel (60 % shown, 80 % of the
/// travel, in Combat, toggled by button 1). The zone holds vJoy
/// 1 button 1 and clicks button 2; button 2 → vJoy button 3 only while in the zone.
const ZONES: &str = r#"
format = 1

[profile]
name = "Zones"

[[mode]]
id = "m1"
name = "Combat"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }

[[stack.action]]
zone = { id = "z2", name = "Afterburner", in = [90, 100] }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
mode = "m1"

[[stack.action]]
zone = { id = "z2", name = "Afterburner", in = [80, 100] }

[[stack]]
from = { zone = "z2" }

[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 2 }
pulse = "press"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }

[[stack.action]]
switch = { toggle = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
when = [{ zone = "z2" }]

[[stack.action]]
to = { vjoy = 1, button = 3 }
"#;

/// vJoy 1 buttons 1, 2 and 3, with X at `v` (None: the device offline) and buttons 1 and 2.
fn zone_step(
    e: &mut Evaluator,
    p: &Profile,
    t: u64,
    v: Option<f64>,
    b1: bool,
    b2: bool,
) -> [bool; 3] {
    let inputs = match v {
        Some(v) => state(&[x(v), b(1, b1), b(2, b2)]),
        None => InputState::new(),
    };
    let out = e.step(p, &inputs, ms(t));
    [1, 2, 3].map(|n| out.buttons[&vbutton(1, n)])
}

#[test]
fn a_zone_is_a_button_held_while_the_axis_is_in_it() {
    let p = crate::config::parse_profile(ZONES).unwrap();
    let mut e = Evaluator::default();
    assert_eq!(
        zone_step(&mut e, &p, 0, Some(0.5), false, false),
        [false, false, false]
    );
    assert_eq!(
        zone_step(&mut e, &p, 10, Some(0.85), false, false),
        [true, true, false],
        "in: held, and a click"
    );
    assert!(
        zone_step(&mut e, &p, 20, Some(0.79), false, false)[0],
        "hysteresis on the edge"
    );
    assert_eq!(
        zone_step(&mut e, &p, 200, Some(0.77), false, false),
        [false, false, false],
        "out"
    );
    assert_eq!(
        zone_step(&mut e, &p, 210, Some(0.9), false, true),
        [true, true, true],
        "a condition on the zone"
    );
    assert_eq!(
        zone_step(&mut e, &p, 400, None, false, false),
        [false, false, false],
        "offline: released"
    );
}

#[test]
fn an_axis_already_in_its_zone_at_the_start_holds_it_without_a_click() {
    let p = crate::config::parse_profile(ZONES).unwrap();
    let mut e = Evaluator::default();
    assert_eq!(
        zone_step(&mut e, &p, 0, Some(0.9), false, false),
        [true, false, false]
    );
}

#[test]
fn a_zone_follows_its_axis_stack_into_a_mode_copy() {
    let p = crate::config::parse_profile(ZONES).unwrap();
    let mut e = Evaluator::default();
    zone_step(&mut e, &p, 0, Some(0.7), false, false);
    assert!(
        !zone_step(&mut e, &p, 10, Some(0.7), false, false)[0],
        "70 %: out in Default"
    );
    zone_step(&mut e, &p, 20, Some(0.7), true, false);
    assert!(
        zone_step(&mut e, &p, 30, Some(0.7), false, false)[0],
        "in Combat the zone starts at 60 %"
    );
}

#[test]
fn on_a_one_sided_axis_zones_and_conditions_count_from_rest() {
    // X is one-sided (its action says so): 0 % at rest (-1), 100 % at full (+1). The last 20 % of travel
    // is raw 0.6 … 1.0. Y has only a zone, which says it's one-sided itself.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "One-sided"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
range = "one-sided"
[[stack.action]]
zone = { id = "z3", name = "Top", in = [80, 100] }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
zone = { id = "z4", name = "Low", in = [0, 10], range = "one-sided" }

[[stack]]
from = { zone = "z3" }
[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
from = { zone = "z4" }
[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
when = [{ zone = "z3" }]
[[stack.action]]
to = { vjoy = 1, button = 3 }
"#,
    )
    .unwrap();
    let y = |v: f64| (input(1, Control::Axis(Axis::Y)), InputValue::Axis(v));
    let mut e = Evaluator::default();
    let at = |e: &mut Evaluator, t: u64, xv: f64, yv: f64| {
        let out = e.step(&p, &state(&[x(xv), y(yv), b(1, t > 0)]), ms(t));
        [1, 2, 3].map(|n| out.buttons[&vbutton(1, n)])
    };
    assert_eq!(
        at(&mut e, 0, 0.5, 0.0),
        [false, false, false],
        "75 % of travel, y at 50 %"
    );
    assert_eq!(
        at(&mut e, 10, 0.65, -0.85),
        [true, true, true],
        "x 82.5 %, y 7.5 %"
    );
    assert_eq!(p.one_sided_axes().len(), 2);
}

#[test]
fn a_lever_resting_at_the_high_stop_counts_from_there() {
    // One-sided and inverted (O4): it rests at raw +1, so 0 % is +1 and 100 % is -1.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Rest high"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
range = "one-sided"
invert = true
[[stack.action]]
zone = { id = "z5", name = "Pulled", in = [0, 20] }

[[stack]]
from = { zone = "z5" }
[[stack.action]]
to = { vjoy = 1, button = 1 }
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let pulled = |e: &mut Evaluator, t: u64, v: f64| {
        e.step(&p, &state(&[x(v)]), ms(t)).buttons[&vbutton(1, 1)]
    };
    assert!(!pulled(&mut e, 0, 1.0), "at rest");
    assert!(!pulled(&mut e, 10, 0.7), "15 % of travel");
    assert!(pulled(&mut e, 20, -0.7), "85 % of travel");
    // Stored from the low stop (device space): shown 80 … 100 % from rest, 0 … 20 % of the travel.
    let (low, high) =
        crate::travel::raw_range(crate::travel::Travel(0.0), crate::travel::Travel(20.0));
    assert!(
        (low + 1.0).abs() < 1e-9 && (high + 0.6).abs() < 1e-9,
        "{low} {high}"
    );
}

#[test]
fn a_zone_kept_through_a_brief_dropout_clicks_nothing_on_return() {
    let p = crate::config::parse_profile(ZONES).unwrap();
    let mut e = Evaluator::default();
    zone_step(&mut e, &p, 0, Some(0.0), false, false);
    assert_eq!(
        zone_step(&mut e, &p, 10, Some(0.9), false, false),
        [true, true, false]
    );
    zone_step(&mut e, &p, 200, Some(0.9), false, false);
    assert_eq!(
        zone_step(&mut e, &p, 210, None, false, false),
        [false; 3],
        "offline: released"
    );
    // Back in the zone: held again, but no new click (D16, D17).
    assert_eq!(
        zone_step(&mut e, &p, 300, Some(0.9), false, false),
        [true, false, false]
    );
    // Gone, then back in the zone: held (M11), still no click.
    zone_step(&mut e, &p, 400, None, false, false);
    zone_step(&mut e, &p, 9400, None, false, false);
    assert_eq!(e.take_gone().len(), 1);
    assert_eq!(
        zone_step(&mut e, &p, 9500, Some(0.9), false, false),
        [true, false, false]
    );
}

/// Z9: the throttle (device 1 X) has a master arm on its stack (button 1 held); its "Afterburner" zone (80-100 %)
/// holds vJoy 1 button 1. A second zone, "Boost" (90-100 %), has a condition of its own (button 2 held) and
/// holds vJoy 1 button 2. A third, "Reheat" on device 1 Y, opens only while "Afterburner" is in (a gate reading a
/// zone) and holds vJoy 1 button 3.
const GATED: &str = r#"
format = 1

[profile]
name = "Gated zones"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 1 }]

[[stack.action]]
to = { vjoy = 1, axis = "x" }

[[stack.action]]
zone = { id = "z2", name = "Afterburner", in = [90, 100] }

[[stack.action]]
zone = { id = "z6", name = "Boost", in = [95, 100] }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 2 }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
when = [{ zone = "z2" }]

[[stack.action]]
zone = { id = "z7", name = "Reheat", in = [75, 100] }

[[stack]]
from = { zone = "z2" }

[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
from = { zone = "z6" }

[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { zone = "z7" }

[[stack.action]]
to = { vjoy = 1, button = 3 }
"#;

/// vJoy 1 buttons 1-3 with X at `v`, Y at `y`, the master arm and button 2.
fn gated_step(
    e: &mut Evaluator,
    p: &Profile,
    t: u64,
    v: f64,
    y: f64,
    arm: bool,
    b2: bool,
) -> [bool; 3] {
    let mut inputs = state(&[x(v), b(1, arm), b(2, b2)]);
    inputs.insert(input(1, Control::Axis(Axis::Y)), InputValue::Axis(y));
    let out = e.step(p, &inputs, ms(t));
    [1, 2, 3].map(|n| out.buttons[&vbutton(1, n)])
}

#[test]
fn a_master_arm_on_the_axis_turns_its_zones_off() {
    let p = crate::config::parse_profile(GATED).unwrap();
    let mut e = Evaluator::default();
    assert_eq!(
        gated_step(&mut e, &p, 0, 0.0, 0.0, false, false),
        [false; 3]
    );
    assert_eq!(
        gated_step(&mut e, &p, 10, 0.85, 0.0, false, false),
        [false; 3],
        "disarmed: the afterburner zone is out"
    );
    assert_eq!(
        gated_step(&mut e, &p, 20, 0.85, 0.0, true, false),
        [true, false, false],
        "armed: in"
    );
    assert_eq!(
        gated_step(&mut e, &p, 30, 0.85, 0.0, false, false),
        [false; 3],
        "disarmed while in: released"
    );
    // Armed again just under the edge: out, as the gate dropped the hysteresis (back in only fully inside).
    assert_eq!(
        gated_step(&mut e, &p, 40, 0.79, 0.0, true, false),
        [false; 3],
        "no hysteresis carried over the closed gate"
    );
    assert_eq!(
        gated_step(&mut e, &p, 50, 0.81, 0.0, true, false),
        [true, false, false]
    );
    assert!(
        gated_step(&mut e, &p, 60, 0.79, 0.0, true, false)[0],
        "hysteresis on the edge once in"
    );
}

#[test]
fn a_zone_obeys_its_own_conditions_and_its_axis_stack() {
    let p = crate::config::parse_profile(GATED).unwrap();
    let mut e = Evaluator::default();
    gated_step(&mut e, &p, 0, 0.0, 0.0, false, false);
    assert_eq!(
        gated_step(&mut e, &p, 10, 0.95, 0.0, true, false),
        [true, false, false],
        "boost's own condition closed"
    );
    assert_eq!(
        gated_step(&mut e, &p, 20, 0.95, 0.0, true, true),
        [true, true, false],
        "both open"
    );
    assert_eq!(
        gated_step(&mut e, &p, 30, 0.95, 0.0, false, true),
        [false; 3],
        "the stack's gate closes both levels (stack → zone, all \"and\")"
    );
}

#[test]
fn a_zone_gated_on_another_zone_follows_it_a_step_later() {
    let p = crate::config::parse_profile(GATED).unwrap();
    let mut e = Evaluator::default();
    gated_step(&mut e, &p, 0, 0.0, 0.9, true, false);
    // Afterburner goes in at this step; Reheat's gate reads it as it was (out).
    assert_eq!(
        gated_step(&mut e, &p, 10, 0.9, 0.9, true, false),
        [true, false, false]
    );
    assert_eq!(
        gated_step(&mut e, &p, 11, 0.9, 0.9, true, false),
        [true, false, true]
    );
    // Afterburner out: Reheat follows at the next step.
    assert_eq!(
        gated_step(&mut e, &p, 20, 0.5, 0.9, true, false),
        [false, false, true]
    );
    assert_eq!(
        gated_step(&mut e, &p, 21, 0.5, 0.9, true, false),
        [false; 3]
    );
}

#[test]
fn zones_on_names_the_zones_whose_button_is_on() {
    let p = crate::config::parse_profile(ZONES).unwrap();
    let mut e = Evaluator::default();
    zone_step(&mut e, &p, 0, Some(0.5), false, false);
    assert_eq!(e.zones_on().count(), 0);
    zone_step(&mut e, &p, 10, Some(0.95), false, false);
    assert_eq!(e.zones_on().collect::<Vec<_>>(), [0]);
    zone_step(&mut e, &p, 20, None, false, false);
    assert_eq!(e.zones_on().count(), 0, "offline: not on");
}

#[test]
fn in_zone_lets_go_only_past_the_margin() {
    let range = (0.6, 1.0);
    assert!(!in_zone(0.59, range, false), "not in yet");
    assert!(in_zone(0.6, range, false));
    assert!(in_zone(0.59, range, true), "was in: the margin holds it");
    assert!(
        !in_zone(0.6 - HYSTERESIS - 0.001, range, true),
        "past the margin"
    );
}
