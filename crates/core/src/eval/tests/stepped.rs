//! Stepped axes (DESIGN.md "Encoder to axis", EDGE_CASES T6).

use super::*;
use crate::eval::StepGate;
use crate::stepped::{SteppedSpec, stepped_input};

/// Device 1: buttons 1 (up), 2 (down) and 3 (reset) step a trim on vJoy 1 X, with a zone at its top on vJoy button 1;
/// button 2 has a stack of its own, vJoy button 2. Button 5 holds the Ground mode, where the trim is off.
const PROFILE: &str = r#"
format = 1
[profile]
name = "t"
next_id = 9

[[mode]]
id = "m1"
name = "Ground"

[[stepped_axis]]
id = "sa2"
name = "Trim"
up = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
down = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
reset = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
clicks = 20
modes = { m1 = false }

[[stack]]
from = { stepped_axis = "sa2" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
[[stack.action]]
zone = { id = "z3", name = "High", in = [15, 100] }

[[stack]]
from = { zone = "z3" }
[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
switch = { temporary = "m1" }
"#;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The engine, its device's buttons and its knob's counts.
struct Rig {
    p: Profile,
    e: Evaluator,
    held: Vec<u16>,
    /// Button, clicks so far, the one playing.
    counts: Vec<(u16, u32, u32)>,
    here: bool,
}

impl Rig {
    fn new() -> Self {
        Rig {
            p: crate::config::parse_profile(PROFILE).unwrap(),
            e: Evaluator::default(),
            held: Vec::new(),
            counts: Vec::new(),
            here: true,
        }
    }

    fn inputs(&self) -> InputState {
        if !self.here {
            return InputState::new();
        }
        let buttons = (1..=5).map(|n| {
            let b = InputValue::Button(self.held.contains(&n));
            (input(1, Control::Button(n)), b)
        });
        let counts = self.counts.iter().map(|&(n, total, played)| {
            let c = InputValue::Clicks { total, played };
            (input(1, Control::Clicks(n)), c)
        });
        buttons.chain(counts).collect()
    }

    fn step(&mut self, at: u64) -> Outputs {
        let inputs = self.inputs();
        self.e.step(&self.p, &inputs, ms(at))
    }

    /// Where the trim is, on vJoy, in %.
    fn at(&mut self, at: u64) -> i64 {
        (self.step(at).axes[&vaxis(1, Axis::X)] * 100.0).round() as i64
    }

    fn hold(&mut self, buttons: &[u16]) -> &mut Self {
        self.held = buttons.to_vec();
        self
    }
}

#[test]
fn presses_step_it_and_reset_puts_it_back() {
    let mut r = Rig::new();
    assert_eq!(r.at(0), 0, "the middle at Switch on");
    assert_eq!(r.hold(&[1]).at(10), 10);
    assert_eq!(r.hold(&[]).at(20), 10);
    assert_eq!(r.hold(&[1]).at(30), 20);
    assert!(r.step(40).buttons[&vbutton(1, 1)], "its zone");
    assert_eq!(r.hold(&[2]).at(50), 10);
    assert!(
        !r.step(60).buttons[&vbutton(1, 2)],
        "its button's own stack doesn't run"
    );
    assert_eq!(r.hold(&[3]).at(70), 0);
    assert_eq!(r.at(5000), 0, "a reset held resets once");
}

#[test]
fn a_button_found_held_at_a_start_is_no_press() {
    let mut r = Rig::new();
    assert_eq!(r.hold(&[1]).at(0), 0);
    assert_eq!(r.at(5000), 0);
    assert_eq!(r.e.next_change(ms(5000)), None);
}

#[test]
fn held_it_goes_on_to_the_end_after_a_pause() {
    let mut r = Rig::new();
    r.at(0);
    r.hold(&[1]);
    assert_eq!(r.at(100), 10);
    let first = ms(100) + STEP_PAUSE;
    assert_eq!(r.e.next_change(ms(100)), Some(first), "its own wake");
    let mut now = first;
    for n in 2..=10 {
        assert_eq!(r.at(now.as_millis() as u64), n * 10);
        now = r.e.next_change(now).unwrap();
    }
    assert_eq!(now, first + STEP_EVERY * 9);
    assert_eq!(r.at(now.as_millis() as u64), 100, "it stops at the end");
    // A late wake steps once.
    r.hold(&[]).at(3000);
    r.hold(&[2]).at(3100);
    assert_eq!(r.at(9000), 80);
    assert_eq!(r.hold(&[]).at(9100), 80);
    assert_eq!(r.e.next_change(ms(9100)), None, "let go: no wake left");
}

#[test]
fn a_mode_that_turns_it_off_keeps_the_value_and_gives_the_buttons_back() {
    let mut r = Rig::new();
    r.at(0);
    r.hold(&[1]).at(10);
    r.hold(&[5, 1]).step(20);
    let out = r.step(30);
    assert_eq!(
        out.axes[&vaxis(1, Axis::X)],
        0.1,
        "kept by its output too (M20)"
    );
    assert_eq!(
        r.e.stepped_values().collect::<Vec<_>>(),
        [(stepped_input(0), 0.1)]
    );
    // Still held: no more steps, and no wake for them.
    assert_eq!(r.e.next_change(ms(30)), None);
    r.hold(&[5]).step(40);
    assert!(
        r.hold(&[5, 2]).step(50).buttons[&vbutton(1, 2)],
        "a plain button"
    );
    r.hold(&[2]).step(60);
    assert_eq!(r.at(70), 10, "back on, held: not a press");
    r.hold(&[]).step(80);
    r.hold(&[2]).at(90);
    assert_eq!(r.at(300), 0, "eased, as any axis a mode gives back");
}

#[test]
fn a_short_dropout_doesnt_move_it_and_gone_it_goes_back() {
    let mut r = Rig::new();
    r.at(0);
    r.hold(&[1]).at(10);
    r.hold(&[]).at(20);
    r.hold(&[1]).at(30);
    r.here = false;
    let out = r.step(100);
    assert_eq!(
        out.axes[&vaxis(1, Axis::X)],
        0.2,
        "its output too, unlike D4"
    );
    assert!(out.buttons[&vbutton(1, 1)], "its zone too");
    assert_eq!(r.e.next_change(ms(100)), Some(ms(100) + GRACE));
    // Back, its button still held: no press.
    r.here = true;
    assert_eq!(r.at(3000), 20);
    assert_eq!(r.at(3500), 20);
    r.here = false;
    assert_eq!(r.at(4000), 20);
    let out = r.step(4000 + GRACE.as_millis() as u64);
    assert!(!out.buttons[&vbutton(1, 1)]);
    assert_eq!(r.at(14_000), 0, "gone: eased to the middle");
    r.here = true;
    assert_eq!(r.hold(&[]).at(20_000), 0);
}

#[test]
fn on_two_devices_its_gone_when_both_are() {
    let mut p = crate::config::parse_profile(PROFILE).unwrap();
    p.stepped[0].down.device = input(2, Control::Button(1)).device;
    let mut e = Evaluator::default();
    let one = |down| (input(1, Control::Button(1)), InputValue::Button(down));
    let two = (input(2, Control::Button(2)), InputValue::Button(false));
    let x = vaxis(1, Axis::X);
    e.step(&p, &state(&[one(false), two]), ms(0));
    e.step(&p, &state(&[one(true), two]), ms(10));
    // The first gone for good: the second still moves it.
    assert_eq!(e.step(&p, &state(&[two]), ms(20)).axes[&x], 0.1);
    assert_eq!(e.step(&p, &state(&[two]), ms(20_000)).axes[&x], 0.1);
    e.step(&p, &InputState::new(), ms(20_010));
    e.step(&p, &InputState::new(), ms(40_000));
    assert_eq!(e.step(&p, &InputState::new(), ms(41_000)).axes[&x], 0.0);
    assert_eq!(e.stepped_values().count(), 0, "missing, as any axis gone");
    let back = e.step(&p, &state(&[one(false)]), ms(42_000));
    assert_eq!(back.axes[&x], 0.0);
    assert_eq!(e.stepped_values().map(|v| v.1).collect::<Vec<_>>(), [0.0]);
}

#[test]
fn a_knobs_clicks_are_counted_not_read_from_its_presses() {
    let mut r = Rig::new();
    r.counts = vec![(1, 700, 700), (2, 300, 300)];
    assert_eq!(r.at(0), 0, "the first count is where it starts");
    // Five clicks at once, the first one playing.
    r.counts[0] = (1, 705, 701);
    assert_eq!(r.hold(&[1]).at(10), 50);
    assert_eq!(r.e.next_change(ms(10)), None, "a knob isn't held");
    // The others play one after the other: counted already.
    for (n, at) in (702..=705).zip(1..) {
        r.counts[0].2 = n;
        r.hold(&[]).at(at * 100);
        assert_eq!(r.hold(&[1]).at(at * 100 + 50), 50);
    }
    // Two back in one go, a third up in the same step.
    r.counts = vec![(1, 706, 705), (2, 302, 301)];
    assert_eq!(r.hold(&[2]).at(1000), 40);
    // Unplugged, turned, back: another start.
    r.here = false;
    assert_eq!(r.hold(&[]).at(2000), 40);
    r.here = true;
    r.counts = vec![(1, 720, 720), (2, 302, 302)];
    assert_eq!(r.at(3000), 40);
    // A count started anew without the engine seeing it go: no jump.
    r.counts = vec![(1, 0, 0), (2, 0, 0)];
    assert_eq!(r.at(3010), 40);
    r.counts[0].0 = 1;
    r.counts[0].1 = 1;
    assert_eq!(r.at(3020), 50);
}

/// The presses still waiting when a mode turns it off don't play there; a click made there does.
#[test]
fn the_presses_waiting_when_a_mode_turns_it_off_dont_play() {
    let mut r = Rig::new();
    r.counts = vec![(1, 0, 0), (2, 0, 0)];
    r.at(0);
    r.counts[1] = (2, 3, 1);
    assert_eq!(r.hold(&[2]).at(10), -30);
    r.hold(&[2, 5]).step(20);
    let own = vbutton(1, 2);
    assert!(!r.step(30).buttons[&own]);
    for played in 2..=3 {
        r.hold(&[5]).step(played * 100);
        r.counts[1].2 = played as u32;
        assert!(!r.hold(&[2, 5]).step(played * 100 + 50).buttons[&own]);
    }
    r.hold(&[5]).step(400);
    r.counts[1] = (2, 4, 4);
    assert!(
        r.hold(&[2, 5]).step(450).buttons[&own],
        "a click made there"
    );
    // And it moved nothing.
    r.hold(&[]).step(500);
    assert_eq!(r.at(510), -30);
}

#[test]
fn a_live_edit_keeps_where_it_is() {
    let mut r = Rig::new();
    r.at(0);
    r.hold(&[1]).at(10);
    let old = r.p.clone();
    // Another one before it, a finer step, a new name, "down" on another button.
    let spec = SteppedSpec {
        name: "Fine".into(),
        up: old.stepped[0].up,
        down: input(1, Control::Button(4)),
        reset: None,
        clicks: 200,
    };
    r.p.edit_stepped(0, spec).unwrap();
    r.e.edit_profile(&old, &r.p);
    // The new button, found held: no press.
    assert_eq!(r.hold(&[1, 4]).at(20), 10);
    // "Up" still held: it goes on, at the new step, from its pause.
    assert_eq!(r.at(410), 11);
    r.hold(&[]).at(430);
    assert_eq!(r.hold(&[4]).at(440), 10);
    // Deleted: its output lets go.
    let old = r.p.clone();
    r.p.delete_stepped(0).unwrap();
    r.e.edit_profile(&old, &r.p);
    r.hold(&[]).step(450);
    assert_eq!(r.e.stepped_values().count(), 0);
}

#[test]
fn a_new_profile_puts_it_back_in_the_middle() {
    let mut r = Rig::new();
    r.at(0);
    r.hold(&[1]).at(10);
    r.e.new_profile();
    r.step(20);
    assert_eq!(r.at(1000), 0);
    assert_eq!(r.e.next_change(ms(1000)), None);
}

/// A trimmed stick: still trimmed once the knob is off in a mode.
#[test]
fn it_trims_a_stick() {
    let mut r = Rig::new();
    let stick = input(2, Control::Axis(Axis::Y));
    let mut stack = axis_stack(2, Axis::Y, AxisSetup::default(), vaxis(1, Axis::Y));
    let mut trim = crate::trim::Trim::new(vaxis(1, Axis::Y).into());
    (trim.max, trim.by) = (50, Some(stepped_input(0)));
    (stack.actions).push(Action::new(ActionKind::Trim(trim)));
    r.p.stacks.push(stack);
    let go = |r: &mut Rig, held: &[u16], at| {
        let mut inputs = r.hold(held).inputs();
        inputs.insert(stick, InputValue::Axis(0.5));
        r.e.step(&r.p, &inputs, ms(at)).axes[&vaxis(1, Axis::Y)]
    };
    assert_eq!(go(&mut r, &[], 0), 0.5);
    assert!((go(&mut r, &[1], 10) - 0.55).abs() < 1e-9);
    go(&mut r, &[5], 20);
    assert!((go(&mut r, &[5], 1000) - 0.55).abs() < 1e-9);
}

/// The step skip: a click is a new input, a held button's next step its wake; nothing else steps the engine.
#[test]
fn the_step_skip_sees_every_step() {
    let mut r = Rig::new();
    let mut gate = StepGate::default();
    let mut go = |r: &mut Rig, at: u64| {
        let mut inputs = r.inputs();
        let stepped = gate.step(&mut r.e, &r.p, &mut inputs, ms(at), true);
        let (_, out) = gate.parts().unwrap();
        (
            stepped,
            (out.axes[&vaxis(1, Axis::X)] * 100.0).round() as i64,
        )
    };
    go(&mut r, 0);
    go(&mut r, 5);
    assert_eq!(go(&mut r, 10), (false, 0));
    r.hold(&[1]);
    assert_eq!(go(&mut r, 20), (true, 10));
    assert_eq!(go(&mut r, 400), (false, 10));
    assert_eq!(go(&mut r, 420), (true, 20));
    assert_eq!(go(&mut r, 500), (false, 20));
    assert_eq!(go(&mut r, 520), (true, 30));
}

/// Its axis gone (deleted, or a profile that has none) with a click just counted: the button plays its own stack again.
#[test]
fn a_button_plays_again_once_its_axis_is_gone() {
    let own = vbutton(1, 2);
    let counted = || {
        let mut r = Rig::new();
        r.counts = vec![(1, 0, 0), (2, 0, 0)];
        r.at(0);
        r.counts[1] = (2, 1, 1);
        assert!(!r.hold(&[2]).step(10).buttons[&own], "counted by its axis");
        r
    };
    let click = |r: &mut Rig| {
        r.hold(&[]).step(1000);
        r.counts[1] = (2, 2, 2);
        r.hold(&[2]).step(1010).buttons[&own]
    };
    let mut r = counted();
    let old = r.p.clone();
    r.p.delete_stepped(0).unwrap();
    r.e.edit_profile(&old, &r.p);
    assert!(click(&mut r), "deleted while On");
    let mut r = counted();
    r.p.delete_stepped(0).unwrap();
    r.e.new_profile();
    assert!(click(&mut r), "another profile, without one");
}
