//! An axis kept at a mode change (DESIGN.md "Nothing drives it", M20): one rule for every axis output,
//! entering a mode or leaving it. Off, a profile switch, a lost device and a condition ease it to neutral as before.

use super::*;

/// A corkscrew: x is the roll (vJoy X), the strafe (vJoy Y) while button 1 holds m2; button 2's m3 leaves x alone
/// but has no throttle; z is the throttle (one-sided, vJoy Z) in m1 only, y the pitch while button 3 is held (vJoy RX).
const PROFILE: &str = r#"
format = 1

[profile]
name = "Corkscrew"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Strafe"
parent = "m1"

[[mode]]
id = "m3"
name = "Menu"

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "z" }
[[stack.action]]
to = { vjoy = 1, axis = "z" }
range = "one-sided"

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
to = { vjoy = 1, axis = "rx" }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 3 }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { temporary = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
switch = { hard = "m3" }
"#;

fn profile() -> Profile {
    crate::config::parse_profile(PROFILE).unwrap()
}

fn stick(xv: f64, zv: f64, down: &[u16]) -> InputState {
    let axes = [
        x(xv),
        (input(1, Control::Axis(Axis::Y)), InputValue::Axis(0.5)),
        (input(1, Control::Axis(Axis::Z)), InputValue::Axis(zv)),
    ];
    (axes.into_iter())
        .chain((1..=3).map(|n| b(n, down.contains(&n))))
        .collect()
}

/// vJoy 1's roll, strafe, throttle and pitch at a step.
fn step(e: &mut Evaluator, p: &Profile, i: &InputState, t: u64) -> [f64; 4] {
    let out = e.step(p, i, ms(t));
    [Axis::X, Axis::Y, Axis::Z, Axis::Rx].map(|a| {
        let v = out.axes.get(&vaxis(1, a)).copied().unwrap_or(f64::NAN);
        (v * 1e6).round() / 1e6
    })
}

/// The held mode adds the strafe to the roll; let go, the strafe is kept too (one rule), until it's driven again.
#[test]
fn a_corkscrew_goes_on_through_a_held_mode() {
    let p = profile();
    let mut e = Evaluator::default();
    assert_eq!(
        step(&mut e, &p, &stick(0.4, 0.8, &[]), 0),
        [0.4, 0.0, 0.8, 0.0]
    );
    step(&mut e, &p, &stick(0.4, 0.8, &[1]), 10);
    step(&mut e, &p, &stick(0.4, 0.8, &[1]), 20);
    let mid = step(&mut e, &p, &stick(0.4, 0.8, &[1]), 95);
    assert!(
        mid[1] > 0.0 && mid[1] < 0.4,
        "a vJoy axis eases in, as before: {mid:?}"
    );
    for t in [200, 9000] {
        let v = step(&mut e, &p, &stick(-0.7, 0.8, &[1]), t);
        assert_eq!(v, [0.4, -0.7, 0.8, 0.0], "the roll goes on");
    }
    assert_eq!(e.next_change(ms(9000)), None, "kept, nothing eases");
    // Let go: the roll follows the stick again, eased; the strafe stays.
    step(&mut e, &p, &stick(-0.7, 0.8, &[]), 9010);
    let mid = step(&mut e, &p, &stick(-0.7, 0.8, &[]), 9085);
    assert!(mid[0] < 0.4 && mid[0] > -0.7, "{mid:?}");
    assert_eq!(
        step(&mut e, &p, &stick(0.0, 0.8, &[]), 9400),
        [0.0, -0.7, 0.8, 0.0]
    );
    // The way to stop it (M20): the mode again, the stick centered.
    step(&mut e, &p, &stick(0.0, 0.8, &[1]), 9500);
    step(&mut e, &p, &stick(0.0, 0.8, &[1]), 9510);
    assert_eq!(step(&mut e, &p, &stick(0.0, 0.8, &[1]), 9700)[1], 0.0);
}

/// A mode with neither: both kept whatever their shape; a second change keeps them still, one left halfway through its ease
/// goes on to where its lever was.
#[test]
fn every_axis_is_kept_alike_through_several_changes() {
    let p = profile();
    let mut e = Evaluator::default();
    step(&mut e, &p, &stick(0.4, 0.8, &[]), 0);
    // The strafe barely begun, then the mode without it.
    step(&mut e, &p, &stick(0.4, 0.8, &[1]), 10);
    step(&mut e, &p, &stick(0.4, 0.8, &[1]), 20);
    step(&mut e, &p, &stick(0.4, 0.8, &[]), 30);
    step(&mut e, &p, &stick(0.4, 0.8, &[2]), 40);
    let v = step(&mut e, &p, &stick(-1.0, -1.0, &[]), 600);
    assert_eq!(
        v,
        [0.4, 0.4, 0.8, 0.0],
        "the stick and the throttle moved since"
    );
    assert_eq!(step(&mut e, &p, &stick(-1.0, -1.0, &[]), 9000), v);
}

/// A condition turning false eases to neutral, as before (C9); in a mode left while it held, the axis is kept.
#[test]
fn a_condition_still_eases_to_neutral() {
    let p = profile();
    let mut e = Evaluator::default();
    step(&mut e, &p, &stick(0.0, 0.0, &[3]), 0);
    step(&mut e, &p, &stick(0.0, 0.0, &[]), 10);
    step(&mut e, &p, &stick(0.0, 0.0, &[]), 20);
    assert_eq!(step(&mut e, &p, &stick(0.0, 0.0, &[]), 400)[3], 0.0);
    step(&mut e, &p, &stick(0.0, 0.0, &[3]), 500);
    step(&mut e, &p, &stick(0.0, 0.0, &[3]), 900);
    step(&mut e, &p, &stick(0.0, 0.0, &[3, 2]), 1000);
    step(&mut e, &p, &stick(0.0, 0.0, &[2]), 1010);
    assert_eq!(
        step(&mut e, &p, &stick(0.0, 0.0, &[2]), 1400)[3],
        0.5,
        "kept"
    );
}

/// Back in the mode that drove it, its condition decides again (M20): turned false meanwhile, the axis eases
/// to neutral, as if that mode had never been left; still true, it follows its lever.
#[test]
fn back_in_its_mode_a_condition_turned_false_eases_to_neutral() {
    let roll = "[[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n";
    let when = "when = [{ device = \"00000000-0000-0000-0000-000000000001\", button = 3 }]\n";
    let text = PROFILE.replacen(roll, &format!("{roll}{when}"), 1);
    let p = crate::config::parse_profile(&text).unwrap();
    for held in [false, true] {
        let mut e = Evaluator::default();
        let down = |mode: bool, held: bool| -> Vec<u16> {
            ([(1, mode), (3, held)].iter())
                .filter(|b| b.1)
                .map(|b| b.0)
                .collect()
        };
        assert_eq!(step(&mut e, &p, &stick(0.4, 0.0, &[3]), 0)[0], 0.4);
        step(&mut e, &p, &stick(0.4, 0.0, &[1, 3]), 10);
        step(&mut e, &p, &stick(0.4, 0.0, &[1, 3]), 20);
        // Let go in the other mode: still kept there.
        step(&mut e, &p, &stick(0.4, 0.0, &down(true, held)), 400);
        let away = step(&mut e, &p, &stick(-0.2, 0.0, &down(true, held)), 900);
        assert_eq!(away[0], 0.4, "kept while its mode is away");
        let back = stick(-0.2, 0.0, &down(false, held));
        step(&mut e, &p, &back, 1000);
        step(&mut e, &p, &back, 1010);
        let mid = step(&mut e, &p, &back, 1085)[0];
        assert!(mid < 0.4 && mid > -0.2, "eased, never a jump: {mid}");
        let end = step(&mut e, &p, &back, 1400);
        assert_eq!(end[0], if held { -0.2 } else { 0.0 });
        assert_eq!(e.next_change(ms(1400)), None, "settled");
    }
}

/// The device gone eases what it drove to neutral, as before, kept or not: nothing stays on with its stick unplugged.
#[test]
fn a_lost_device_still_eases_to_neutral() {
    let p = profile();
    let gone = InputState::new();
    for kept in [false, true] {
        let mut e = Evaluator::default();
        step(&mut e, &p, &stick(0.4, 0.8, &[]), 0);
        if kept {
            step(&mut e, &p, &stick(0.4, 0.8, &[2]), 10);
            step(&mut e, &p, &stick(-0.2, 0.1, &[]), 20);
            assert_eq!(step(&mut e, &p, &stick(-0.2, 0.1, &[]), 500)[0], 0.4);
        }
        let first = step(&mut e, &p, &gone, 1000);
        assert_eq!((first[0], first[2]), (0.4, 0.8), "eased, no jump ({kept})");
        assert!(e.next_change(ms(1000)).is_some());
        let v = step(&mut e, &p, &gone, 1400);
        assert_eq!((v[0], v[2]), (0.0, -1.0), "{kept}");
    }
}

/// A profile switch eases a kept axis to its rest; a live edit elsewhere keeps it, one deleting its stack lets it go.
#[test]
fn a_profile_switch_and_an_edit() {
    let p = profile();
    let kept = || {
        let mut e = Evaluator::default();
        step(&mut e, &p, &stick(0.4, 0.8, &[]), 0);
        step(&mut e, &p, &stick(0.4, 0.8, &[1]), 10);
        assert_eq!(step(&mut e, &p, &stick(0.4, 0.8, &[1]), 400)[0], 0.4);
        e
    };
    let i = stick(0.4, 0.8, &[1]);
    let empty =
        crate::config::parse_profile("format = 1\n\n[profile]\nname = \"Empty\"\n").unwrap();
    let mut e = kept();
    e.new_profile();
    assert_eq!(step(&mut e, &empty, &i, 1000)[0], 0.4, "from where it is");
    assert_eq!(step(&mut e, &empty, &i, 1400)[0], 0.0);
    // The pitch's stack gone, its places shifted: the roll stays.
    let mut edited = p.clone();
    edited.stacks.remove(3);
    edited.stacks.swap(0, 2);
    let mut e = kept();
    e.edit_profile(&p, &edited);
    step(&mut e, &edited, &i, 1000);
    assert_eq!(step(&mut e, &edited, &i, 1400)[0], 0.4);
    // The roll's own.
    let mut edited = p.clone();
    edited.stacks.remove(0);
    let mut e = kept();
    e.edit_profile(&p, &edited);
    assert_eq!(step(&mut e, &edited, &i, 1000)[0], 0.4);
    assert_eq!(step(&mut e, &edited, &i, 1400)[0], 0.0);
}
