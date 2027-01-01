//! A saturation's and a trim's own screen (DESIGN.md "A built-in screen"): the real amount, as long as its stack runs.

use super::*;
use crate::led::Color;
use crate::screen::{DeviceScreen, Face, ScreenId};

const HAND: &str = "device = \"00000000-0000-0000-0000-000000000001\"";
const KNOBS: &str = "device = \"00000000-0000-0000-0000-000000000002\"";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Device 1's X and Y on vJoy 1, each with these modifiers, then more of the profile.
fn profile(x: &str, y: &str, rest: &str) -> Profile {
    let stack = |axis: &str, more: &str| {
        format!(
            "\n[[stack]]\nfrom = {{ {HAND}, axis = \"{axis}\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"{axis}\" }}\n{more}"
        )
    };
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nnext_id = 9\n{}{}\n{rest}",
        stack("x", x),
        stack("y", y)
    );
    let p = crate::config::parse_profile(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    p
}

/// `[[stack.action]]` of a saturation or a trim on `axis`, moved by device 2's Z, on device 2's `key`.
fn modifier(kind: &str, axis: &str, more: &str, key: u16) -> String {
    format!(
        "[[stack.action]]\n{kind} = {{ vjoy = 1, axis = \"{axis}\" }}\nby = {{ {KNOBS}, axis = \"z\" }}\nscreen = {{ on = {{ {KNOBS}, button = {key} }}, name = \"Strength\" }}\n{more}\n"
    )
}

struct Rig {
    p: Profile,
    e: Evaluator,
    stick: bool,
    knob: Option<f64>,
    held: Vec<u16>,
}

impl Rig {
    fn new(p: Profile) -> Self {
        Rig {
            p,
            e: Evaluator::default(),
            stick: true,
            knob: Some(0.4),
            held: Vec::new(),
        }
    }

    fn step(&mut self, at: u64) -> Outputs {
        let mut inputs = InputState::new();
        if self.stick {
            for axis in [Axis::X, Axis::Y] {
                inputs.insert(input(1, Control::Axis(axis)), InputValue::Axis(0.0));
            }
            for n in 1..=4 {
                let b = InputValue::Button(self.held.contains(&n));
                inputs.insert(input(1, Control::Button(n)), b);
            }
        }
        if let Some(v) = self.knob {
            inputs.insert(input(2, Control::Axis(Axis::Z)), InputValue::Axis(v));
        }
        self.e.step(&self.p, &inputs, ms(at))
    }

    fn at(&mut self, at: u64, key: u16) -> Option<i64> {
        said(&self.step(at), key)
    }
}

fn on(key: u16) -> DeviceScreen {
    DeviceScreen {
        device: DeviceId(uuid::Uuid::from_u128(2)),
        screen: ScreenId::Button(key),
    }
}

/// The amount a key says. None: nothing of the user's there, its number.
fn said(out: &Outputs, key: u16) -> Option<i64> {
    let show = out.screens[&on(key)].as_ref()?;
    let Face::Value {
        name,
        unit,
        number,
        plus: true,
        ..
    } = &show.face
    else {
        panic!("{show:?}");
    };
    assert_eq!((&**name, &**unit), ("Strength", "%"));
    Some(number.expect("never a dash"))
}

/// Signed, the knob's place times the maximum, for both kinds. 0 while its condition doesn't hold, its knob or its axis gone; turned
/// off or its stack out, the key has its number again.
#[test]
fn it_says_the_real_amount_as_long_as_its_stack_runs() {
    for kind in ["saturation", "trim"] {
        let more = format!("max = 30\nwhen = [{{ {HAND}, button = 1, not = true }}]");
        let text = modifier(kind, "x", &more, 12);
        let mut r = Rig::new(profile(&text, "", ""));
        assert_eq!(r.at(0, 12), Some(12), "{kind}");
        r.knob = Some(-1.0);
        assert_eq!(r.at(10, 12), Some(-30));
        r.held = vec![1];
        assert_eq!(r.at(20, 12), Some(0), "{kind}: its condition off");
        r.held.clear();
        assert_eq!(r.at(30, 12), Some(-30));
        // Briefly away, as it was; gone, nothing is in the output.
        r.knob = None;
        assert_eq!(r.at(40, 12), Some(-30));
        assert_eq!(r.at(40 + GRACE.as_millis() as u64, 12), Some(0));
        r.knob = Some(1.0);
        assert_eq!(r.at(20_000, 12), Some(30));
        r.stick = false;
        assert_eq!(r.at(20_010, 12), Some(30));
        r.at(40_000, 12);
        assert_eq!(r.at(40_010, 12), Some(0), "{kind}: its axis gone");
        let mut off = Rig::new(r.p.clone());
        off.p.stacks[0].actions[1].enabled = false;
        assert_eq!(off.at(0, 12), None, "{kind}: turned off");
    }
}

/// With nothing that moves it, or no curve driving its output: 0.
#[test]
fn it_is_0_with_nothing_in_the_output() {
    let text = modifier("trim", "x", "max = 30", 12);
    let by = format!("by = {{ {KNOBS}, axis = \"z\" }}\n");
    let mut r = Rig::new(profile(&text.replace(&by, ""), "", ""));
    assert_eq!(r.at(0, 12), Some(0));
    let mut r = Rig::new(profile(&text, "", ""));
    r.p.stacks[0].actions[0].enabled = false;
    assert_eq!(r.at(0, 12), Some(0));
}

/// A preset's axes show on one key: 0 only when none has it in now. Two presets on one knob: each its own amount.
#[test]
fn a_presets_axes_say_one_number() {
    let of = |axis: &str, button: u16| {
        let more = format!(
            "saturation_preset = \"Strength\"\nwhen = [{{ {HAND}, button = {button}, not = true }}]"
        );
        modifier("saturation", axis, &more, 12)
    };
    let mut r = Rig::new(profile(&of("x", 1), &of("y", 2), ""));
    assert!(r.p.screen_clashes().is_empty());
    for (held, wanted) in [
        (&[][..], 12),
        (&[1], 12),
        (&[2], 12),
        (&[1, 2], 0),
        (&[], 12),
    ] {
        r.held = held.to_vec();
        for t in 0..2 {
            assert_eq!(r.at(10 + t, 12), Some(wanted), "{held:?}");
        }
    }
    // One turned off: the other's still there.
    r.p.stacks[1].actions[1].enabled = false;
    let mut r = Rig::new(r.p);
    assert_eq!(r.at(0, 12), Some(12));
    let two = profile(
        &modifier("saturation", "x", "max = 30", 12),
        &modifier("saturation", "y", "max = 60", 13),
        "",
    );
    let mut r = Rig::new(two);
    let out = r.step(0);
    assert_eq!((said(&out, 12), said(&out, 13)), (Some(12), Some(24)));
}

/// On a knob's clicks the number has the decimals for each to show.
#[test]
fn each_click_shows() {
    for kind in ["saturation", "trim"] {
        let text = modifier(kind, "x", "max = 30", 12).replace(
            &format!("by = {{ {KNOBS}, axis = \"z\" }}"),
            "by = { stepped_axis = \"sa5\" }",
        );
        let knob = format!(
            "[[stepped_axis]]\nid = \"sa5\"\nname = \"Knob\"\nup = {{ {HAND}, button = 2 }}\ndown = {{ {HAND}, button = 3 }}\nclicks = 100\n"
        );
        let mut r = Rig::new(profile(&text, "", &knob));
        r.at(0, 12);
        r.held = vec![2];
        let out = r.step(20);
        let Some(Face::Value {
            number,
            decimals,
            widest,
            ..
        }) = out.screens[&on(12)].as_ref().map(|s| &s.face)
        else {
            panic!("{kind}");
        };
        assert_eq!((*number, *decimals), (Some(6), 1), "{kind}");
        assert_eq!(*widest, (-300, 300));
    }
}

/// Its light is its key's, as any Screen's, and the top mode's wins: a mode with its own stack for the axis has its own.
#[test]
fn its_light_and_the_top_mode_are_as_any_screens() {
    let lit = |color: &str, max: u8| {
        modifier("trim", "x", &format!("max = {max}"), 12).replace(
            "name = \"Strength\"",
            &format!(
                "name = \"Strength\", leds = [{{ targets = [{{ this_key = true }}], color = \"{color}\" }}]"
            ),
        )
    };
    let rest = format!(
        "[[mode]]\nid = \"m6\"\nname = \"Landing\"\n[[stack]]\nfrom = {{ {HAND}, button = 1 }}\n[[stack.action]]\nswitch = {{ temporary = \"m6\" }}\n[[stack]]\nmode = \"m6\"\nfrom = {{ {HAND}, axis = \"x\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n{}",
        lit("red", 50)
    );
    let mut r = Rig::new(profile(&lit("green", 30), "", &rest));
    let led = on(12).light().unwrap();
    let color = |out: &Outputs| match out.leds.get(&led) {
        Some(Some(crate::led::LedState::Solid(c))) => Some(*c),
        _ => None,
    };
    let out = r.step(0);
    assert_eq!(said(&out, 12), Some(12));
    assert_eq!(color(&out), Some("green".parse::<Color>().unwrap()));
    r.held = vec![1];
    r.step(10);
    let out = r.step(20);
    assert_eq!(said(&out, 12), Some(20));
    assert_eq!(color(&out), Some("red".parse::<Color>().unwrap()));
}

/// An edit keeps it there: no blank, no other number in between.
#[test]
fn an_edit_keeps_it() {
    let mut r = Rig::new(profile(&modifier("trim", "x", "max = 30", 12), "", ""));
    r.at(0, 12);
    let old = r.p.clone();
    let crate::profile::ActionKind::Trim(t) = &mut r.p.stacks[0].actions[1].kind else {
        panic!();
    };
    t.max = 50;
    r.e.edit_profile(&old, &r.p);
    assert_eq!(r.at(10, 12), Some(20));
}

/// Its gauge goes from minus its maximum to plus its maximum, zero in the middle, with the look it was given.
#[test]
fn an_amounts_gauge_goes_as_far_as_its_maximum() {
    for kind in ["saturation", "trim"] {
        let more = modifier(kind, "x", "max = 20", 12).replace("name =", "look = \"ring\", name =");
        let out = Rig::new(profile(&more, "", "")).step(0);
        let Some(Face::Value { look, scale, .. }) = out.screens[&on(12)].as_ref().map(|s| &s.face)
        else {
            panic!("{kind}: an amount");
        };
        assert_eq!(*look, crate::screen::ValueLook::Ring);
        assert_eq!(*scale, crate::screen::Scale::of((-20, 20)), "{kind}");
    }
}
