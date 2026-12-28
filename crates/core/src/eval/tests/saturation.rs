//! Saturation (DESIGN.md "Saturation"): when it applies, eased as any other driver of the axis.

use super::*;
use crate::eval::StepGate;
use crate::saturation::Saturation;
use crate::stack_edit::{StackAt, StackEdit};

/// Device 1's X on vJoy 1 X with a saturation (50 %) moved by device 2's Z, and a stronger one while device 1's button 1 is
/// held; its zone at 80 % presses vJoy button 1.
const PROFILE: &str = r#"
format = 1
[profile]
name = "t"
next_id = 9

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
saturation = { vjoy = 1, axis = "x" }
max = 50
by = { device = "00000000-0000-0000-0000-000000000002", axis = "z" }
[[stack.action]]
saturation = { vjoy = 1, axis = "x" }
max = 75
by = { device = "00000000-0000-0000-0000-000000000002", axis = "z" }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 1 }]
[[stack.action]]
to = { vjoy = 1, axis = "x" }
[[stack.action]]
zone = { id = "z3", name = "High", in = [80, 100] }

[[stack]]
from = { zone = "z3" }
[[stack.action]]
to = { vjoy = 1, button = 1 }
"#;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

struct Rig {
    p: Profile,
    e: Evaluator,
    stick: Option<f64>,
    knob: Option<f64>,
    held: bool,
}

impl Rig {
    fn new() -> Self {
        Rig {
            p: crate::config::parse_profile(PROFILE).unwrap(),
            e: Evaluator::default(),
            stick: Some(0.4),
            knob: Some(0.0),
            held: false,
        }
    }

    fn inputs(&self) -> InputState {
        let mut inputs = InputState::new();
        if let Some(v) = self.stick {
            inputs.insert(input(1, Control::Axis(Axis::X)), InputValue::Axis(v));
            let b = InputValue::Button(self.held);
            inputs.insert(input(1, Control::Button(1)), b);
        }
        if let Some(v) = self.knob {
            inputs.insert(input(2, Control::Axis(Axis::Z)), InputValue::Axis(v));
        }
        inputs
    }

    fn step(&mut self, at: u64) -> Outputs {
        let inputs = self.inputs();
        self.e.step(&self.p, &inputs, ms(at))
    }

    /// Where vJoy X is, in tenths of a %.
    fn at(&mut self, at: u64) -> i64 {
        (self.step(at).axes[&vaxis(1, Axis::X)] * 1000.0).round() as i64
    }
}

#[test]
fn the_axis_follows_the_knob_with_the_stick_still() {
    let mut r = Rig::new();
    assert_eq!(r.at(0), 400, "in its middle: the curve alone");
    r.knob = Some(1.0);
    assert_eq!(r.at(1), 800, "full at half the stroke, at once");
    r.knob = Some(-1.0);
    assert_eq!(r.at(2), 200);
    // Its zone reads the lever, not what the saturation makes of it.
    r.knob = Some(1.0);
    r.stick = Some(0.55);
    let out = r.step(3);
    assert_eq!(out.axes[&vaxis(1, Axis::X)], 1.0);
    assert!(!out.buttons[&vbutton(1, 1)]);
    r.stick = Some(0.65);
    assert!(r.step(4).buttons[&vbutton(1, 1)], "80 % of the travel");
}

#[test]
fn the_last_one_at_work_wins_eased() {
    let mut r = Rig::new();
    r.knob = Some(-1.0);
    assert_eq!(r.at(0), 200);
    r.held = true;
    assert_eq!(r.at(10), 200, "from where it is");
    let mid = r.at(10 + HANDOVER.as_millis() as u64 / 2);
    assert!((101..200).contains(&mid), "{mid}");
    assert_eq!(r.at(200), 100, "75 % down");
    r.held = false;
    r.at(300);
    assert_eq!(r.at(500), 200);
    // The curve it sits under disabled, nothing drives; enabled again, it's back.
    let at = StackAt {
        mode: Default::default(),
        input: input(1, Control::Axis(Axis::X)),
        block: 0,
    };
    for (on, wanted, now) in [(false, 0, 1000), (true, 200, 2000)] {
        let old = r.p.clone();
        r.p.edit_stack(at, StackEdit::Enable(2, on)).unwrap();
        r.e.edit_profile(&old, &r.p);
        r.at(now);
        assert_eq!(r.at(now + 200), wanted);
    }
}

#[test]
fn its_device_briefly_away_changes_nothing_and_gone_the_curve_is_alone() {
    let grace = GRACE.as_millis() as u64;
    let mut r = Rig::new();
    r.knob = Some(-1.0);
    assert_eq!(r.at(0), 200);
    r.knob = None;
    assert_eq!(r.at(100), 200);
    r.stick = Some(0.8);
    assert_eq!(r.at(200), 400, "as it was, the stick still followed");
    assert_eq!(r.at(100 + grace), 400, "gone: from where it is");
    assert_eq!(r.at(1000 + grace), 800, "the curve alone");
    // Back: eased in again.
    r.knob = Some(-1.0);
    assert_eq!(r.at(20_000), 800);
    assert_eq!(r.at(20_500), 400);
}

/// A knob not read yet at Switch on: the curve alone, then eased in, never a jump.
#[test]
fn a_knob_read_late_eases_in() {
    let mut r = Rig::new();
    r.knob = None;
    assert_eq!(r.at(0), 400);
    r.knob = Some(1.0);
    assert_eq!(r.at(100), 400);
    assert_eq!(r.at(400), 800);
}

#[test]
fn a_live_edit_moves_its_maximum_at_once_and_eases_another_knob() {
    let mut r = Rig::new();
    r.knob = Some(-1.0);
    r.at(0);
    assert_eq!(r.at(500), 200);
    let edit = |r: &mut Rig, change: &dyn Fn(&mut Saturation)| {
        let old = r.p.clone();
        for a in r.p.stacks.iter_mut().flat_map(|s| &mut s.actions) {
            if let ActionKind::Saturation(s) = &mut a.kind {
                change(s);
            }
        }
        r.e.edit_profile(&old, &r.p);
    };
    edit(&mut r, &|s| s.max = 25);
    assert_eq!(r.at(501), 300, "as the slider drags");
    // Briefly away through an edit: still as it was.
    r.knob = None;
    r.at(510);
    edit(&mut r, &|s| s.max = 50);
    assert_eq!(r.at(520), 200);
    r.knob = Some(-1.0);
    r.at(530);
    edit(&mut r, &|s| s.by = None);
    assert_eq!(r.at(600), 200, "from where it is");
    assert_eq!(r.at(900), 400);
}

/// Moved by a stepped axis: off in a mode, it keeps its value and still counts.
#[test]
fn a_stepped_axis_moves_it_even_where_its_off() {
    let mut r = Rig::new();
    let text = PROFILE.replace(
        "{ device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }",
        "{ stepped_axis = \"sa5\" }",
    ) + r#"
[[mode]]
id = "m6"
name = "Ground"

[[stepped_axis]]
id = "sa5"
name = "Strength"
up = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
down = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
clicks = 10
modes = { m6 = false }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
switch = { temporary = "m6" }
"#;
    r.p = crate::config::parse_profile(&text).unwrap();
    let x = vaxis(1, Axis::X);
    let mut go = |held: &[u16], at| {
        let mut inputs = r.inputs();
        for n in 1..=5 {
            let b = InputValue::Button(held.contains(&n));
            inputs.insert(input(1, Control::Button(n)), b);
        }
        (r.e.step(&r.p, &inputs, ms(at)).axes[&x] * 1000.0).round() as i64
    };
    assert_eq!(go(&[], 0), 400);
    // A click down: 20 % of the way, so 10 % less.
    assert_eq!(go(&[3], 10), 360);
    go(&[5], 20);
    go(&[5], 30);
    assert_eq!(go(&[5], 1000), 360, "Ground, the knob off there");
}

/// The step skip: the knob is an input like any other, its device gone a wake.
#[test]
fn the_step_skip_sees_the_knob() {
    let mut r = Rig::new();
    let mut gate = StepGate::default();
    let mut go = |r: &mut Rig, at: u64| {
        let mut inputs = r.inputs();
        let stepped = gate.step(&mut r.e, &r.p, &mut inputs, ms(at), true);
        let (_, out) = gate.parts().unwrap();
        let x = (out.axes[&vaxis(1, Axis::X)] * 1000.0).round() as i64;
        (stepped, x)
    };
    go(&mut r, 0);
    go(&mut r, 5);
    assert_eq!(go(&mut r, 10), (false, 400));
    r.knob = Some(1.0);
    assert_eq!(go(&mut r, 20), (true, 800));
    assert_eq!(go(&mut r, 30), (false, 800));
    r.knob = None;
    assert_eq!(go(&mut r, 40), (true, 800));
    assert_eq!(go(&mut r, 50), (false, 800));
    let gone = 40 + GRACE.as_millis() as u64;
    assert!(go(&mut r, gone).0);
    assert_eq!(go(&mut r, gone + 500), (true, 400));
}
