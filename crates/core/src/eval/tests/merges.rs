//! Split axes (parts, T1) and merged axes (T2, T3, T4).

use super::*;

/// Device 1: a stick (X, centered) split in two one-sided vJoy axes; device 2 and 3: a toe brake each
/// (Z, one-sided, read only by the merge), merged into the rudder (vJoy 1 Z) with a zone at its right end.
const PROFILE: &str = r#"
format = 1

[profile]
name = "Merge and split"

[[merge]]
id = "mg1"
name = "Rudder"
from = [
  { device = "00000000-0000-0000-0000-000000000002", axis = "z" },
  { device = "00000000-0000-0000-0000-000000000003", axis = "z" },
]
how = "center-split"
range = "one-sided"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "rx" }
part = [50, 100]

[[stack.action]]
to = { vjoy = 1, axis = "ry" }
part = [0, 50]
invert = true
deadzone = { high_end = 0.1 }

[[stack]]
from = { merge = "mg1" }

[[stack.action]]
to = { vjoy = 1, axis = "z" }

[[stack.action]]
zone = { id = "z2", name = "Hard right", in = [95, 100] }

[[stack]]
from = { zone = "z2" }

[[stack.action]]
to = { vjoy = 1, button = 1 }
"#;

fn axis(dev: u128, a: Axis, v: f64) -> (InputRef, InputValue) {
    (input(dev, Control::Axis(a)), InputValue::Axis(v))
}

/// A one-sided brake at `t` of its travel (0 … 1).
fn brake(dev: u128, t: f64) -> (InputRef, InputValue) {
    axis(dev, Axis::Z, 2.0 * t - 1.0)
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

#[test]
fn a_split_stick_drives_two_one_sided_axes() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let rx = vaxis(1, Axis::Rx);
    let ry = vaxis(1, Axis::Ry);
    let at = |v: f64| evaluate(&p, &state(&[axis(1, Axis::X, v)]));
    let out = at(0.0);
    assert_eq!((out.axes[&rx], out.axes[&ry]), (-1.0, -1.0), "both at rest");
    let out = at(0.5);
    assert!(close(out.axes[&rx], 0.0), "half way right: half of rx");
    assert_eq!(out.axes[&ry], -1.0, "the other half stays at rest");
    let out = at(-1.0);
    assert_eq!((out.axes[&rx], out.axes[&ry]), (-1.0, 1.0));
    // Its own deadzone, in device space (before invert): the 10 % of the left half next to the middle reads
    // nothing.
    assert_eq!(at(-0.05).axes[&ry], -1.0);
    // Offline: at rest, the low end (a one-sided output).
    let out = evaluate(&p, &state(&[brake(2, 0.0)]));
    assert_eq!((out.axes[&rx], out.axes[&ry]), (-1.0, -1.0));
}

/// T7: a part rests at its low end whatever the axis's reading, and `invert` turns it. The same stick halves,
/// read centered or one-sided, give the game the same values (a view setting never changes the output).
#[test]
fn a_part_rests_at_its_low_end_whatever_the_reading() {
    let half = |range: &str, invert: bool| {
        let text = format!(
            "format = 1\n[profile]\nname = \"T7\"\n[[stack]]\n\
             from = {{ device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }}\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"rx\" }}\nrange = \"{range}\"\n\
             part = [0, 50]\ninvert = {invert}\n"
        );
        let p = crate::config::parse_profile(&text).unwrap();
        move |v: f64| evaluate(&p, &state(&[axis(1, Axis::X, v)])).axes[&vaxis(1, Axis::Rx)]
    };
    for range in ["centered", "one-sided"] {
        let plain = half(range, false);
        assert_eq!(plain(-1.0), -1.0, "{range}: rests at the low stop");
        assert_eq!(plain(0.0), 1.0, "{range}: full at the middle");
        assert!(close(plain(-0.5), 0.0), "{range}: half way");
        let turned = half(range, true);
        assert_eq!(turned(0.0), -1.0, "{range}: inverted, rests at the middle");
        assert_eq!(turned(-1.0), 1.0, "{range}: inverted, full at the low stop");
    }
}

#[test]
fn two_toe_brakes_make_a_rudder_and_a_zone_reads_it() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let z = vaxis(1, Axis::Z);
    let rudder = |l: f64, r: f64| evaluate(&p, &state(&[brake(2, l), brake(3, r)]));
    assert_eq!(rudder(0.0, 0.0).axes[&z], 0.0);
    assert_eq!(rudder(1.0, 0.0).axes[&z], -1.0, "left brake: full left");
    assert!(close(rudder(0.0, 0.4).axes[&z], 0.4));
    assert_eq!(rudder(0.7, 0.7).axes[&z], 0.0, "both at once cancel out");
    assert!(
        rudder(0.0, 0.95).buttons[&vbutton(1, 1)],
        "the zone at the right end"
    );
    // One brake offline: the other still steers (T4); both: neutral.
    assert!(close(evaluate(&p, &state(&[brake(3, 0.5)])).axes[&z], 0.5));
    assert_eq!(evaluate(&p, &state(&[axis(1, Axis::X, 0.0)])).axes[&z], 0.0);
}

#[test]
fn a_merge_follows_its_sources_through_a_brief_dropout() {
    let p = crate::config::parse_profile(PROFILE).unwrap();
    let mut e = Evaluator::default();
    let hard_right = |e: &mut Evaluator, t: u64, inputs: &[(InputRef, InputValue)]| {
        e.step(&p, &state(inputs), ms(t)).buttons[&vbutton(1, 1)]
    };
    assert!(hard_right(&mut e, 0, &[brake(2, 0.0), brake(3, 1.0)]));
    // Both brakes away for a moment: released, then back without a gone notice.
    assert!(!hard_right(&mut e, 10, &[]));
    assert!(hard_right(&mut e, 20, &[brake(2, 0.0), brake(3, 1.0)]));
    // The right brake gone for good: the merge works on the left one alone, and the device is reported.
    hard_right(&mut e, 30, &[brake(2, 0.0)]);
    hard_right(&mut e, 30 + GRACE.as_millis() as u64, &[brake(2, 0.0)]);
    assert_eq!(e.take_gone().len(), 1);
}

#[test]
fn a_part_of_a_one_sided_throttle_reads_its_travel() {
    // A throttle split at 50 %: the upper half is forward thrust, the lower half reverse (inverted, so the
    // further back, the more).
    let text = r#"
format = 1
[profile]
name = "Throttle"
[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "z" }
[[stack.action]]
to = { vjoy = 1, axis = "z" }
range = "one-sided"
part = [50, 100]
[[stack.action]]
to = { vjoy = 1, axis = "rz" }
range = "one-sided"
part = [0, 50]
invert = true
"#;
    let p = crate::config::parse_profile(text).unwrap();
    let at = |t: f64| evaluate(&p, &state(&[brake(1, t)]));
    let (fwd, rev) = (vaxis(1, Axis::Z), vaxis(1, Axis::Rz));
    let out = at(0.5);
    assert!(
        close(out.axes[&fwd], -1.0) && close(out.axes[&rev], -1.0),
        "both at rest at 50 %"
    );
    assert!(close(at(1.0).axes[&fwd], 1.0));
    assert!(
        close(at(0.0).axes[&rev], 1.0),
        "full reverse at the back stop"
    );
    assert!(close(at(0.25).axes[&rev], 0.0));
}

/// Two levers merged onto a game's throttle, nothing saying they rest low (T12: one parked at -62 % held the other until
/// +62 %, then a jump to high power).
const LEVERS: &str = r#"
format = 1

[profile]
name = "Levers"

[[game]]
name = "fake"

[[merge]]
id = "mg1"
name = "Both levers"
from = [
  { device = "00000000-0000-0000-0000-000000000002", axis = "z" },
  { device = "00000000-0000-0000-0000-000000000003", axis = "z" },
]
how = "max"

[[stack]]
from = { merge = "mg1" }

[[stack.action]]
to = { game = "fake", game_axis = "throttle" }
"#;

fn levers(text: &str, low: &[&str]) -> Profile {
    let mut p = crate::config::parse_profile(text).unwrap();
    p.games[0].low_axes = low.iter().map(ToString::to_string).collect();
    p
}

/// The game axis with the two sources at `a` and `b`, at a start: no ease.
fn driven(p: &Profile, a: Option<f64>, b: Option<f64>) -> f64 {
    let at = |dev, v: Option<f64>| v.map(|v| axis(dev, Axis::Z, v));
    let inputs: InputState = at(2, a).into_iter().chain(at(3, b)).collect();
    let mut e = Evaluator::default();
    let out = e.step(p, &inputs, ms(0));
    out.game_axes[0]
}

#[test]
fn levers_merged_onto_a_throttle_count_from_the_bottom() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    let p = levers(LEVERS, &["throttle"]);
    assert_eq!(p.merge_rest(0), Some(false));
    // One parked near idle, the other all the way up: followed as soon as it's the higher one, never a jump.
    for i in 0..=200 {
        let v = f64::from(i) / 100.0 - 1.0;
        near(driven(&p, Some(-0.62), Some(v)), v.max(-0.62));
        near(driven(&p, Some(v), Some(-0.62)), v.max(-0.62));
    }
    near(driven(&p, Some(0.4), None), 0.4);
    // The two added, from the bottom too.
    let sum = levers(&LEVERS.replace("\"max\"", "\"sum\""), &["throttle"]);
    near(driven(&sum, Some(-1.0), Some(-1.0)), -1.0);
    near(driven(&sum, Some(-0.5), Some(-0.5)), 0.0);
    // Levers that rest high, their action inverted: idle at the top, the lower one wins.
    let high = levers(&format!("{LEVERS}invert = true\n"), &["throttle"]);
    assert_eq!(high.merge_rest(0), Some(true));
    near(driven(&high, Some(1.0), Some(1.0)), -1.0);
    near(driven(&high, Some(0.62), Some(-0.3)), 0.3);
    near(driven(&high, Some(0.62), Some(0.9)), -0.62);
    // Two sticks on an axis that rests in the middle: from the middle, as before.
    let sticks = levers(LEVERS, &[]);
    assert_eq!(sticks.merge_rest(0), None);
    near(driven(&sticks, Some(-0.62), Some(0.5)), -0.62);
    near(driven(&sticks, Some(-0.62), Some(0.7)), 0.7);
}

/// What the profile says itself stands: the merge's own word, or both sources'; "one each way" is left alone.
#[test]
fn a_merge_that_says_how_it_reads_is_left_alone() {
    let own = levers(
        &format!("{LEVERS}invert = true\n")
            .replace("how = \"max\"", "how = \"max\"\nrange = \"one-sided\""),
        &["throttle"],
    );
    assert_eq!(own.merge_rest(0), Some(false));
    let split = levers(
        &LEVERS.replace("\"max\"", "\"center-split\""),
        &["throttle"],
    );
    assert_eq!(split.merge_rest(0), None);
    let source = |dev: u8| {
        format!(
            "\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-00000000000{dev}\", axis = \"z\" }}\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"{}\" }}\nrange = \"one-sided\"\n",
            if dev == 2 { "x" } else { "y" }
        )
    };
    let both = levers(
        &format!("{LEVERS}{}{}", source(2), source(3)),
        &["throttle"],
    );
    assert_eq!(both.merge_rest(0), None);
    // One of them only: the other follows the throttle.
    let one = levers(&format!("{LEVERS}{}", source(2)), &["throttle"]);
    assert_eq!(one.merge_rest(0), Some(false));
}

/// A knob made an axis, in the merge's second place: `LEVERS` with it instead of the second lever.
fn trimmed(how: &str, to: &str, lever: &str) -> Profile {
    let device = "00000000-0000-0000-0000-000000000009";
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nnext_id = 9\n\n\
         [[game]]\nname = \"fake\"\n\n[[stepped_axis]]\nid = \"sa2\"\nname = \"Trim\"\n\
         up = {{ device = \"{device}\", button = 1 }}\ndown = {{ device = \"{device}\", button = 2 }}\nclicks = 20\n\n\
         [[merge]]\nid = \"mg1\"\nname = \"Power\"\n\
         from = [{{ device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }}, {{ stepped_axis = \"sa2\" }}]\n\
         how = \"{how}\"\n\n[[stack]]\nfrom = {{ merge = \"mg1\" }}\n[[stack.action]]\n{to}\n{lever}"
    );
    levers(&text, &["throttle"])
}

/// The output with the lever at `v` and the knob turned `clicks` of 20 from its middle (None: its device away).
fn trimmed_at(p: &Profile, v: Option<f64>, clicks: Option<i32>) -> f64 {
    let mut e = Evaluator::default();
    let mut inputs: InputState = v.map(|v| axis(2, Axis::Z, v)).into_iter().collect();
    let knob = |inputs: &mut InputState, n: u16, down| {
        inputs.insert(input(9, Control::Button(n)), InputValue::Button(down));
    };
    if let Some(clicks) = clicks {
        let turn = if clicks < 0 { 2 } else { 1 };
        for n in [1, 2] {
            knob(&mut inputs, n, false);
        }
        for i in 0..clicks.unsigned_abs() as u64 {
            e.step(p, &inputs, ms(i * 20));
            knob(&mut inputs, turn, true);
            e.step(p, &inputs, ms(i * 20 + 10));
            knob(&mut inputs, turn, false);
        }
    }
    let out = e.step(p, &inputs, ms(10_000));
    match out.game_axes.first() {
        Some(v) => *v,
        None => out.axes[&vaxis(1, Axis::X)],
    }
}

/// T13: a knob in its middle adds nothing to a one-sided throttle, whichever way the profile says it rests.
#[test]
fn a_knob_trims_a_throttle_from_its_middle() {
    let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    let own = "\n[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }\n\
               [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\nrange = \"one-sided\"\n";
    let vjoy = "to = { vjoy = 1, axis = \"x\" }\nrange = \"one-sided\"\n";
    let game = "to = { game = \"fake\", game_axis = \"throttle\" }\n";
    for (to, lever) in [(vjoy, own), (game, ""), (game, own)] {
        for how in ["sum", "max"] {
            let p = trimmed(how, to, lever);
            // At idle, with the knob in its middle or its device not there: idle. Half way: half way.
            near(trimmed_at(&p, Some(-1.0), Some(0)), -1.0);
            near(trimmed_at(&p, Some(-1.0), None), -1.0);
            near(trimmed_at(&p, Some(0.0), Some(0)), 0.0);
            // Up from idle it adds, down it's idle still.
            near(trimmed_at(&p, Some(-1.0), Some(2)), -0.6);
            near(trimmed_at(&p, Some(-1.0), Some(-2)), -1.0);
            // The lever's device gone: the knob alone, from idle.
            near(trimmed_at(&p, None, Some(0)), -1.0);
            near(trimmed_at(&p, None, Some(2)), -0.6);
        }
        let p = trimmed("sum", to, lever);
        near(trimmed_at(&p, Some(0.0), Some(2)), 0.4);
        near(trimmed_at(&p, Some(0.0), Some(-2)), -0.4);
        near(trimmed_at(&p, Some(1.0), Some(2)), 1.0);
        near(trimmed_at(&p, Some(-0.9), Some(-2)), -1.0);
        // The one pushed furthest: the lever until the knob passes it.
        let p = trimmed("max", to, lever);
        near(trimmed_at(&p, Some(0.0), Some(2)), 0.0);
        near(trimmed_at(&p, Some(-0.8), Some(2)), -0.6);
    }
    // Levers that rest high, on an inverted action: idle at the top.
    let p = trimmed("sum", &format!("{game}invert = true\n"), "");
    near(trimmed_at(&p, Some(1.0), Some(0)), -1.0);
    near(trimmed_at(&p, Some(1.0), Some(2)), -0.6);
    near(trimmed_at(&p, Some(0.0), Some(-2)), -0.4);
    // A stick as before: both ways from its center.
    let p = trimmed("sum", "to = { vjoy = 1, axis = \"x\" }\n", "");
    near(trimmed_at(&p, Some(0.5), Some(0)), 0.5);
    near(trimmed_at(&p, Some(0.5), Some(-2)), 0.3);
    near(trimmed_at(&p, None, Some(2)), 0.2);
}
