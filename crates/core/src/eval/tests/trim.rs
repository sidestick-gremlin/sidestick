//! Trim (DESIGN.md "Trim"): what the game gets with one, and what a Screen on its knob says.

use super::*;
use crate::eval::StepGate;
use crate::profile::ModeId;
use crate::screen::{DeviceScreen, Face, ScreenId};
use crate::stack_edit::{StackAt, StackEdit};

const HAND: &str = "device = \"00000000-0000-0000-0000-000000000001\"";
const KNOBS: &str = "device = \"00000000-0000-0000-0000-000000000002\"";

/// Device 1's X on vJoy 1 X, trimmed by device 2's Z (40 %), its value on device 2's key 9. `curve`: more of the X's own
/// action; `more`: more of its stack; `rest`: more of the profile.
fn profile_with(curve: &str, more: &str, rest: &str) -> Profile {
    let text = format!(
        r#"
format = 1
[profile]
name = "t"
next_id = 9

[[stack]]
from = {{ {HAND}, axis = "x" }}
[[stack.action]]
trim = {{ vjoy = 1, axis = "x" }}
max = 40
by = {{ {KNOBS}, axis = "z" }}
{more}
[[stack.action]]
to = {{ vjoy = 1, axis = "x" }}
{curve}

[[stack]]
from = {{ {KNOBS}, axis = "z" }}
[[stack.action]]
screen = {{ on = {{ {KNOBS}, button = 9 }}, value = "output", name = "Trim" }}
{rest}"#
    );
    let p = crate::config::parse_profile(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    p
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

struct Rig {
    p: Profile,
    e: Evaluator,
    stick: Option<f64>,
    knob: Option<f64>,
    /// Device 1's buttons held.
    held: Vec<u16>,
}

impl Rig {
    fn new(p: Profile) -> Self {
        Rig {
            p,
            e: Evaluator::default(),
            stick: Some(0.0),
            knob: Some(0.0),
            held: Vec::new(),
        }
    }

    fn inputs(&self) -> InputState {
        let mut inputs = InputState::new();
        if let Some(v) = self.stick {
            inputs.insert(input(1, Control::Axis(Axis::X)), InputValue::Axis(v));
            for n in 1..=3 {
                let b = InputValue::Button(self.held.contains(&n));
                inputs.insert(input(1, Control::Button(n)), b);
            }
        }
        if let Some(v) = self.knob {
            inputs.insert(input(2, Control::Axis(Axis::Z)), InputValue::Axis(v));
        }
        inputs
    }

    /// Where vJoy X is, in tenths of a %, and the knob's Screen: its number (None: a dash).
    fn at(&mut self, at: u64) -> (i64, Option<i64>) {
        let out = self.e.step(&self.p, &self.inputs(), ms(at));
        (
            (out.axes[&vaxis(1, Axis::X)] * 1000.0).round() as i64,
            said(&out),
        )
    }

    fn at_any(&mut self, at: u64) {
        self.e.step(&self.p, &self.inputs(), ms(at));
    }

    fn edit(&mut self, action: usize, on: bool) {
        let old = self.p.clone();
        let at = StackAt {
            mode: ModeId::DEFAULT,
            input: input(1, Control::Axis(Axis::X)),
            block: 0,
        };
        self.p
            .edit_stack(at, StackEdit::Enable(action, on))
            .unwrap();
        self.e.edit_profile(&old, &self.p);
    }
}

fn said(out: &Outputs) -> Option<i64> {
    let key = DeviceScreen {
        device: DeviceId(uuid::Uuid::from_u128(2)),
        screen: ScreenId::Button(9),
    };
    match &out.screens[&key].as_ref().expect("something shows").face {
        Face::Value { number, widest, .. } => {
            assert_eq!(*widest, (-40, 40), "sized for the maximum");
            *number
        }
        Face::Text(t) => panic!("{t}"),
    }
}

/// The same amount wherever the stick is, its deadzone and its soft center still there; cut at the ends. At Switch on it's
/// there at once (T19).
#[test]
fn it_adds_the_same_everywhere_from_the_first_step() {
    let mut r = Rig::new(profile_with(
        "deadzone = { center = 0.1 }\ncurve = { expo = 0.5 }",
        "",
        "",
    ));
    r.knob = Some(0.3);
    assert_eq!(r.at(0), (120, Some(12)), "at once");
    r.stick = Some(0.05);
    assert_eq!(r.at(1), (120, Some(12)), "in the deadzone");
    r.stick = Some(-1.0);
    assert_eq!(r.at(2), (-880, Some(12)));
    r.stick = Some(1.0);
    assert_eq!(r.at(3), (1000, Some(12)));
    r.knob = Some(-0.3);
    assert_eq!(r.at(4), (880, Some(-12)), "with the knob, no ease");
    r.knob = Some(0.0);
    assert_eq!(r.at(5), (1000, Some(0)));
}

/// Neither a softer stick nor a limit shrinks it, and the limit is never passed.
#[test]
fn a_saturation_and_a_limit_leave_it_whole() {
    let soft = format!(
        "[[stack.action]]\nsaturation = {{ vjoy = 1, axis = \"x\" }}\nmax = 50\nby = {{ {KNOBS}, axis = \"z\" }}"
    );
    let mut r = Rig::new(profile_with("", &soft, ""));
    (r.stick, r.knob) = (Some(0.8), Some(-1.0));
    assert_eq!(r.at(0), (0, Some(-40)), "0.8 made 0.4, then 40 % off");
    let mut r = Rig::new(profile_with("limit = 0.8", "", ""));
    r.knob = Some(0.3);
    assert_eq!(r.at(0), (120, Some(12)));
    r.stick = Some(0.5);
    assert_eq!(r.at(1), (520, Some(12)));
    r.stick = Some(1.0);
    assert_eq!(r.at(2), (800, Some(12)));
    r.stick = Some(-1.0);
    assert_eq!(r.at(3), (-680, Some(12)));
}

/// On an axis that reads from 0 to 100 %, a % is half as much of the full range; never below its rest.
#[test]
fn a_throttle_is_trimmed_in_its_own_percent() {
    let mut r = Rig::new(profile_with("range = \"one-sided\"", "", ""));
    r.stick = Some(-1.0);
    assert_eq!(r.at(0), (-1000, Some(0)), "idle, the knob in its middle");
    r.knob = Some(0.25);
    assert_eq!(r.at(1), (-800, Some(10)), "10 % of the way");
    r.knob = Some(-1.0);
    assert_eq!(r.at(2), (-1000, Some(-40)), "never below idle");
    r.stick = Some(0.0);
    assert_eq!(r.at(3), (-800, Some(-40)), "50 % less 40");
}

/// Its condition turning, its knob back: eased (C2). Its knob briefly away changes nothing, gone the curve is alone. The axis's own
/// device gone: at its rest, no trim.
#[test]
fn it_eases_in_and_out_as_a_saturation() {
    let when = format!("when = [{{ {HAND}, button = 1, not = true }}]");
    let grace = GRACE.as_millis() as u64;
    let mut r = Rig::new(profile_with("", &when, ""));
    r.knob = Some(1.0);
    assert_eq!(r.at(0), (400, Some(40)));
    r.held = vec![1];
    assert_eq!(
        r.at(10),
        (400, Some(0)),
        "from where it is, nothing added any more"
    );
    let mid = r.at(10 + HANDOVER.as_millis() as u64 / 2).0;
    assert!((1..400).contains(&mid), "{mid}");
    assert_eq!(r.at(300), (0, Some(0)));
    r.held.clear();
    r.at(310);
    assert_eq!(r.at(600), (400, Some(40)));
    // The Screen's own device away with it: it keeps what it showed.
    r.knob = None;
    assert_eq!(r.at(700), (400, Some(40)));
    r.at(700 + grace);
    assert_eq!(r.at(1000 + grace), (0, None), "gone: the curve alone");
    r.knob = Some(1.0);
    assert_eq!(r.at(20_000).0, 0);
    assert_eq!(r.at(20_300), (400, Some(40)));
    r.stick = None;
    r.at(30_000);
    assert_eq!(r.at(30_300), (0, Some(0)));
}

/// The Screen says what the output has in it: nothing with no curve driving it, or with another input driving it.
#[test]
fn the_screen_says_what_the_output_has_in_it() {
    let other = format!(
        "\n[[stack]]\nfrom = {{ {KNOBS}, axis = \"y\" }}\nwhen = [{{ {HAND}, button = 1 }}]\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n"
    );
    let mut r = Rig::new(profile_with("", "", &other));
    r.knob = Some(0.5);
    let mut at = |held: &[u16], at: u64| {
        r.held = held.to_vec();
        let mut inputs = r.inputs();
        inputs.insert(input(2, Control::Axis(Axis::Y)), InputValue::Axis(0.7));
        said(&r.e.step(&r.p, &inputs, ms(at)))
    };
    assert_eq!(at(&[], 0), Some(20));
    assert_eq!(at(&[1], 10), Some(0), "the other one drives it");
    assert_eq!(at(&[], 20), Some(20));
    let mut r = Rig::new(profile_with("", "", ""));
    r.knob = Some(0.5);
    r.at(0);
    r.edit(1, false);
    assert_eq!(r.at(10).1, Some(0), "its curve off");
    r.edit(1, true);
    assert_eq!(r.at(20).1, Some(20));
}

/// An axis a mode change left where it was (M20) still has its trim in it, and the number says so, whatever the knob does; through
/// an edit too.
#[test]
fn a_kept_axis_keeps_its_trim_and_its_number() {
    let text = format!(
        r#"
[[mode]]
id = "m6"
name = "Flight"

[[stack]]
from = {{ {HAND}, button = 1 }}
[[stack.action]]
switch = {{ temporary = "m6" }}
"#
    );
    let mut p = profile_with("", "", &text);
    // The stick's stack in the mode only: nothing drives the axis outside of it.
    p.stacks[0].mode = ModeId(1);
    let mut r = Rig::new(p);
    (r.stick, r.knob, r.held) = (Some(0.5), Some(0.5), vec![1]);
    r.at(0);
    r.at(10);
    assert_eq!(r.at(500), (700, Some(20)));
    r.held.clear();
    r.at(510);
    r.at(520);
    r.knob = Some(-1.0);
    assert_eq!(r.at(1000), (700, Some(20)), "kept");
    let old = r.p.clone();
    r.p.name = "renamed".into();
    r.e.edit_profile(&old, &r.p);
    assert_eq!(r.at(1100), (700, Some(20)), "through an edit");
    r.held = vec![1];
    r.at(1200);
    r.at(1210);
    assert_eq!(r.at(1700), (100, Some(-40)), "driven again");
}

/// Where the knob is, and a knob with an output of its own, as without a trim.
#[test]
fn a_screen_on_where_it_is_or_on_an_output_is_as_before() {
    let number = |p: Profile| {
        let mut r = Rig::new(p);
        r.knob = Some(0.5);
        let out = r.e.step(&r.p, &r.inputs(), ms(0));
        match out.screens.values().next() {
            Some(Some(s)) => match &s.face {
                Face::Value { number, widest, .. } => (*number, *widest),
                Face::Text(t) => panic!("{t}"),
            },
            _ => panic!("nothing shows"),
        }
    };
    let text = crate::config::write_profile(&profile_with("", "", ""));
    let read = |t: &str| crate::config::parse_profile(t).unwrap();
    let raw = text.replace("value = \"output\"", "value = \"input\"");
    assert_eq!(number(read(&raw)), (Some(50), (-100, 100)));
    let own = text + "\n[[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\nlimit = 0.5\n";
    assert_eq!(number(read(&own)), (Some(25), (-100, 100)));
}

/// The step skip: the knob is an input like any other.
#[test]
fn the_step_skip_sees_the_knob() {
    let mut r = Rig::new(profile_with("", "", ""));
    let mut gate = StepGate::default();
    let mut go = |r: &mut Rig, at: u64| {
        let mut inputs = r.inputs();
        let stepped = gate.step(&mut r.e, &r.p, &mut inputs, ms(at), true);
        let (_, out) = gate.parts().unwrap();
        (
            stepped,
            (out.axes[&vaxis(1, Axis::X)] * 1000.0).round() as i64,
        )
    };
    go(&mut r, 0);
    go(&mut r, 5);
    assert_eq!(go(&mut r, 10), (false, 0));
    r.knob = Some(1.0);
    assert_eq!(go(&mut r, 20), (true, 400));
    assert_eq!(go(&mut r, 30), (false, 400));
}

/// On a knob's clicks the number has the decimals for each to show, with no margin: the same as the live output's, click after click.
/// Whole clicks have none.
#[test]
fn each_click_of_a_knob_shows_and_the_output_says_the_same() {
    // 40 % at most.
    for (clicks, decimals, first) in [(80, 0, -1), (128, 1, -6), (100, 1, -8), (400, 1, -2)] {
        let text = crate::config::write_profile(&profile_with("", "", "")).replace(
            &format!("{{ {KNOBS}, axis = \"z\" }}"),
            "{ stepped_axis = \"sa5\" }",
        ) + &format!(
            "\n[[stepped_axis]]\nid = \"sa5\"\nname = \"Trim\"\nup = {{ {HAND}, button = 2 }}\ndown = {{ {HAND}, button = 3 }}\nclicks = {clicks}\n"
        );
        let p = crate::config::parse_profile(&text).unwrap();
        assert_eq!(
            p.axis_decimals(&vaxis(1, Axis::X).into()),
            decimals,
            "{clicks}"
        );
        let mut r = Rig::new(p);
        let mut before = None;
        // Down ten clicks, then up.
        for i in 0..30u64 {
            r.held = vec![if i < 11 { 3 } else { 2 }];
            if i == 0 {
                r.held.clear();
            }
            let out = r.e.step(&r.p, &r.inputs(), ms(20 * i));
            let shown = out.screens.values().flatten().next().map(|s| &s.face);
            let Some(Face::Value {
                number: Some(n),
                decimals: d,
                widest,
                ..
            }) = shown
            else {
                panic!("{shown:?}");
            };
            let ten = 10f64.powi(decimals.into());
            assert_eq!(*d, decimals);
            assert_eq!(*widest, (-40 * ten as i64, 40 * ten as i64));
            let output = (out.axes[&vaxis(1, Axis::X)] * 100.0 * ten).round() as i64;
            assert_eq!(*n, output, "{clicks} clicks, {i}");
            assert_ne!(
                before,
                Some(*n),
                "{clicks} clicks, {i}: a click that shows nothing"
            );
            if i == 1 {
                assert_eq!(*n, first);
            }
            before = Some(*n);
            r.held.clear();
            r.at_any(20 * i + 10);
        }
    }
}
