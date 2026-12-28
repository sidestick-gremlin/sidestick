//! Value commands (IDEAS.md "Value commands: the planning pass"): "Set to" and "Step" are edges, "Hold at" a level with its
//! number, the last pressed winning; a step held down repeats; a value with no number sends nothing.

use super::*;
use crate::game::addon::AddonFile;
use crate::game::value::StepAct;

const ADDON: &str = r#"
format = 10
signature = "fake"
game = "Fake"
reads = "1"
exe = "f.exe"

[[command]]
key = "gear"
name = "Gear"

[[value_command]]
key = "flaps"
event = "FLAPS_SET"
unit = "%"
range = [0, 100]
does = [{ set = 0 }]
same = ["AXIS_FLAPS_SET"]

[[value_command]]
key = "brake"
event = "BRAKE_SET"
unit = "%"
range = [0, 100]
does = [{ hold = 100 }, { set = 100 }]

[[value_command]]
key = "heading"
event = "HEADING_SET"
unit = "°"
range = [0, 359]
round = true
does = [{ step = 5 }, { set = 0 }]
"#;

/// A profile with one button per line of `actions` (button 1 the first), and `rest` after.
fn profile(actions: &[&str], rest: &str) -> Profile {
    let file = AddonFile::parse(ADDON).unwrap();
    let mut text =
        String::from("format = 1\n\n[[game]]\nname = \"fake\"\n\n[profile]\nname = \"V\"\n");
    text += rest;
    for (i, a) in actions.iter().enumerate() {
        text += &format!(
            "\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = {} }}\n[[stack.action]]\n{a}\n",
            i + 1
        );
    }
    crate::config::parse_profile_seeded(&text, &[file.seed()]).unwrap()
}

fn value(name: &str, does: &str) -> String {
    format!("to = {{ game = \"fake\", name = \"{name}\", {does} }}")
}

/// A switch resting on (inverted) steps once each time it comes on; an axis in a zone steps on until it leaves (K15:
/// a small stick as a trim rocker), never for being there at the start.
#[test]
fn a_step_repeats_in_a_zone_not_on_an_inverted_button() {
    let p = profile(
        &[&format!(
            "{}\ninvert = true",
            value("HEADING_SET", "step = 5")
        )],
        "",
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), none());
    assert_eq!(step(&mut e, &p, &[], 20), ["step heading 5"]);
    assert_eq!(e.next_change(Duration::from_millis(20)), None);
    assert_eq!(step(&mut e, &p, &[], 5000), none());

    let from = "from = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }";
    let zone = format!(
        "\n[[stack]]\n{from}\n[[stack.action]]\nzone = {{ id = \"z1\", name = \"High\", in = [80, 100] }}\n\n\
         [[stack]]\nfrom = {{ zone = \"z1\" }}\n[[stack.action]]\n{}\n",
        value("HEADING_SET", "step = 5")
    );
    let p = profile(&[&value("FLAPS_SET", "set = 1")], &zone);
    let x = p
        .stacks
        .iter()
        .find(|s| matches!(s.input.control, crate::input::Control::Axis(_)));
    let x = x.unwrap().input;
    let at = |v: f64| InputState::from([(x, InputValue::Axis(v))]);
    let mut e = Evaluator::default();
    let one = ["step heading 5"];
    assert_eq!(said(&mut e, &p, &at(1.0), 0), none(), "there at the start");
    assert_eq!(said(&mut e, &p, &at(1.0), 5000), none());
    said(&mut e, &p, &at(0.0), 5010);
    assert_eq!(said(&mut e, &p, &at(1.0), 5020), one);
    assert_eq!(said(&mut e, &p, &at(1.0), 5419), none(), "the pause");
    assert_eq!(said(&mut e, &p, &at(1.0), 5420), one);
    assert_eq!(said(&mut e, &p, &at(0.9), 5520), one, "anywhere in it");
    assert_eq!(said(&mut e, &p, &at(0.0), 5620), none(), "left");
    assert_eq!(e.next_change(Duration::from_millis(5620)), None);
}

/// What goes out at this step (`put flaps 33`), then what's held (`brake@60`).
fn step(e: &mut Evaluator, p: &Profile, down: &[u16], ms: u64) -> Vec<String> {
    let device = p.stacks[0].input.device;
    let inputs: InputState = (1..=9)
        .map(|b| {
            let input = InputRef {
                device,
                control: crate::input::Control::Button(b),
            };
            (input, InputValue::Button(down.contains(&b)))
        })
        .collect();
    said(e, p, &inputs, ms)
}

fn said(e: &mut Evaluator, p: &Profile, inputs: &InputState, ms: u64) -> Vec<String> {
    let out = e.step(p, inputs, Duration::from_millis(ms));
    let name = |c: u32| e.commands()[c as usize].name.clone();
    let sent = out.game.iter().map(|s| match s.act {
        StepAct::Send => format!("send {}", name(s.command)),
        StepAct::Set(to) => format!("put {} {to}", name(s.command)),
        StepAct::Step { by, wrap } => {
            format!(
                "step {} {by}{}",
                name(s.command),
                if wrap { " wrap" } else { "" }
            )
        }
    });
    let held = (out.game_held.iter()).map(|(c, at)| {
        format!(
            "{}@{}",
            name(*c),
            at.map_or("-".into(), |h| match h.then {
                Some(then) => format!("{} then {then}", h.at),
                None => h.at.to_string(),
            })
        )
    });
    sent.chain(held).collect()
}

fn none() -> Vec<String> {
    Vec::new()
}

#[test]
fn a_set_goes_once_on_its_press_or_its_release() {
    let p = profile(
        &[
            &value("FLAPS_SET", "set = 33"),
            &format!(
                "{}\nsend = \"on-release\"",
                value("axis_flaps_set", "set = 150")
            ),
            &value("HEADING_SET", "set = 360"),
        ],
        "",
    );
    let mut e = Evaluator::default();
    assert_eq!(step(&mut e, &p, &[], 0), none());
    assert_eq!(step(&mut e, &p, &[1], 10), ["put flaps 33"]);
    assert_eq!(step(&mut e, &p, &[1], 5000), none(), "held: once");
    assert_eq!(step(&mut e, &p, &[2], 5010), none());
    assert_eq!(
        step(&mut e, &p, &[], 5020),
        ["put flaps 100"],
        "clamped, by a twin's name"
    );
    assert_eq!(
        step(&mut e, &p, &[3], 5030),
        ["put heading 0"],
        "gone round"
    );
    assert_eq!(e.commands().len(), 2, "the flaps' two names are one");
}

#[test]
fn a_press_found_at_the_start_sets_steps_and_holds_nothing() {
    let p = profile(
        &[
            &value("FLAPS_SET", "set = 33"),
            &value("HEADING_SET", "step = 5"),
            &value("BRAKE_SET", "hold = 60"),
        ],
        "",
    );
    let mut e = Evaluator::default();
    assert_eq!(step(&mut e, &p, &[1, 2, 3], 0), none());
    assert_eq!(step(&mut e, &p, &[1, 2, 3], 5000), none(), "nor later");
    assert_eq!(e.next_change(Duration::from_secs(5)), None);
}

#[test]
fn a_step_held_repeats_after_a_pause_and_a_late_wake_steps_once() {
    let p = profile(&[&value("HEADING_SET", "step = -5, wrap = true")], "");
    let ms = Duration::from_millis;
    let one = ["step heading -5 wrap"];
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), one);
    assert_eq!(e.next_change(ms(10)), Some(ms(410)), "a short pause");
    assert_eq!(step(&mut e, &p, &[1], 409), none());
    assert_eq!(step(&mut e, &p, &[1], 410), one);
    assert_eq!(e.next_change(ms(410)), Some(ms(510)), "then 10 a second");
    assert_eq!(step(&mut e, &p, &[1], 2000), one, "never a burst");
    assert_eq!(e.next_change(ms(2000)), Some(ms(2100)));
    assert_eq!(step(&mut e, &p, &[], 2050), none());
    assert_eq!(e.next_change(ms(2050)), None, "let go: no more wakes");
}

/// A toggle left on or a click steps once: only a button held down repeats.
#[test]
fn only_a_held_button_repeats_a_step() {
    for how in ["toggle = true", "pulse = \"press\"", "press = \"short\""] {
        let p = profile(
            &[&format!("{}\n{how}", value("HEADING_SET", "step = 5"))],
            "",
        );
        let mut e = Evaluator::default();
        step(&mut e, &p, &[], 0);
        let mut n = step(&mut e, &p, &[1], 10).len();
        n += step(&mut e, &p, &[], 60).len();
        for t in 1..30 {
            n += step(&mut e, &p, &[], 60 + t * 100).len();
        }
        assert_eq!(n, 1, "{how}");
    }
}

#[test]
fn a_dropout_ends_a_held_step_and_a_hold() {
    let p = profile(
        &[
            &value("HEADING_SET", "step = 5"),
            &value("BRAKE_SET", "hold = 60"),
        ],
        "",
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(
        step(&mut e, &p, &[1, 2], 10),
        ["step heading 5", "brake@60"]
    );
    let gone = InputState::new();
    for t in [20, 500, 900] {
        assert_eq!(said(&mut e, &p, &gone, t), none(), "{t}");
    }
    assert_eq!(
        step(&mut e, &p, &[1, 2], 1000),
        none(),
        "back: a new press first"
    );
    assert_eq!(step(&mut e, &p, &[1, 2], 3000), none());
    step(&mut e, &p, &[], 3010);
    assert_eq!(
        step(&mut e, &p, &[1, 2], 3020),
        ["step heading 5", "brake@60"]
    );
}

#[test]
fn two_buttons_on_one_value_the_last_pressed_wins() {
    let p = profile(
        &[
            &value("BRAKE_SET", "hold = 50"),
            &value("BRAKE_SET", "hold = 100"),
            &value("BRAKE_SET", "set = 20"),
        ],
        "",
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[2], 10), ["brake@100"]);
    assert_eq!(
        step(&mut e, &p, &[1, 2], 20),
        ["brake@50"],
        "whichever is first in the profile"
    );
    assert_eq!(
        step(&mut e, &p, &[2], 30),
        ["brake@100"],
        "the other takes back"
    );
    assert_eq!(
        step(&mut e, &p, &[2, 3], 40),
        ["brake@100"],
        "a set on a held value is dropped"
    );
    assert_eq!(step(&mut e, &p, &[], 50), none());
    assert_eq!(step(&mut e, &p, &[3], 60), ["put brake 20"]);
}

/// A live edit of the number under a held button changes it, never lets go.
#[test]
fn a_number_edited_while_held() {
    let at = |n: u8| profile(&[&value("BRAKE_SET", &format!("hold = {n}"))], "");
    let (old, new) = (at(60), at(80));
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0);
    assert_eq!(step(&mut e, &old, &[1], 10), ["brake@60"]);
    e.edit_profile(&old, &new);
    assert_eq!(step(&mut e, &new, &[1], 20), ["brake@80"]);
    assert_eq!(step(&mut e, &new, &[], 30), none());
}

/// Nothing without its number, nor a number where none is taken: no line, a finding naming the place.
#[test]
fn what_cannot_play_sends_nothing_and_is_found() {
    use crate::game::value::ValueProblem::{NoNumber, NotOffered, TakesNone};
    let bare = "to = { game = \"fake\", name = \"FLAPS_SET\" }";
    let rest = "\n[[macro]]\nname = \"M\"\nsteps = [{ game = \"fake\", name = \"AXIS_FLAPS_SET\" }, { game = \"fake\", command = \"gear\" }]\n";
    let p = profile(
        &[
            bare,
            "to = { game = \"fake\", command = \"flaps\" }",
            &value("BRAKE_SET", "step = 5"),
            "to = { game = \"fake\", command = \"gear\", set = 1 }",
            &value("NOBODY_KNOWS", "set = 1"),
            "to = { macro = \"M\" }",
            "to = { game = \"fake\", command = \"gear\" }",
        ],
        rest,
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1, 2, 3, 4, 5], 10), none());
    assert_eq!(step(&mut e, &p, &[], 20), none());
    let mut all = step(&mut e, &p, &[6], 30);
    for t in 1..10 {
        all.extend(step(&mut e, &p, &[], 30 + t * 50));
    }
    assert_eq!(all, ["send gear"], "the macro's other step still goes");
    assert_eq!(
        p.value_problems(),
        [
            (0, 0, NoNumber),
            (1, 0, NoNumber),
            (2, 0, NotOffered),
            (3, 0, TakesNone),
            (4, 0, TakesNone),
            (5, 0, NoNumber),
        ]
    );
}

#[test]
fn a_macros_steps_and_a_cycles_rows_set_and_step() {
    let steps = "[{ game = \"fake\", name = \"FLAPS_SET\", set = 33 }, { game = \"fake\", name = \"HEADING_SET\", step = 5 }]";
    let row =
        |n: u8| format!("{{ steps = [{{ game = \"fake\", name = \"FLAPS_SET\", set = {n} }}] }}");
    let p = profile(
        &[
            "to = { macro = \"M\" }",
            &format!("rows = [{}, {}]", row(0), row(50)),
        ],
        &format!("\n[[macro]]\nname = \"M\"\nsteps = {steps}\n"),
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    let mut all = step(&mut e, &p, &[1], 10);
    for t in 1..20 {
        all.extend(step(&mut e, &p, &[], 10 + t * 50));
    }
    assert_eq!(all, ["put flaps 33", "step heading 5"], "each once");
    let mut t = 2000;
    let mut press = || {
        let mut all = step(&mut e, &p, &[2], t);
        for _ in 0..8 {
            t += 50;
            all.extend(step(&mut e, &p, &[], t));
        }
        t += 50;
        all
    };
    assert_eq!(
        [press(), press(), press()].concat(),
        ["put flaps 0", "put flaps 50", "put flaps 0"]
    );
}

/// An axis by the value's event, its twin's or its key is one game axis, resting where the value does.
#[test]
fn an_axis_by_any_of_its_names_is_one() {
    use crate::profile::AxisTarget;
    let file = AddonFile::parse(ADDON).unwrap();
    let names = ["FLAPS_SET", "AXIS_FLAPS_SET", "flaps"];
    let mut text =
        String::from("format = 1\n\n[[game]]\nname = \"fake\"\n\n[profile]\nname = \"V\"\n");
    for (axis, name) in ["x", "y", "z"].iter().zip(names) {
        text += &format!(
            "\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", axis = \"{axis}\" }}\n[[stack.action]]\nto = {{ game = \"fake\", game_axis = \"{name}\" }}\n"
        );
    }
    let p = crate::config::parse_profile_seeded(&text, &[file.seed()]).unwrap();
    let mut e = Evaluator::default();
    e.step(&p, &InputState::new(), Duration::ZERO);
    assert_eq!(e.game_axes().len(), 1);
    assert_eq!(e.game_axes()[0].name, "flaps");
    let kept: Vec<&str> = (p.stacks.iter())
        .filter_map(|s| match &s.actions[0].kind {
            ActionKind::Axis {
                target: AxisTarget::Game(g),
                ..
            } => Some(g.name.as_str()),
            _ => None,
        })
        .collect();
    assert_eq!(kept, names, "the profile keeps what it says");
    assert_eq!(
        p.control_uses("fake", &file.control_id("FLAPS_SET")).len(),
        3
    );
}

/// With nobody touching the stick, every other way out of a zone ends its step too: its mode left, its axis's gate closed
/// (Z9), its device gone a moment (back in the zone: nothing until it enters again). A condition of the zone's own turning
/// false doesn't, as for a held button (C1).
#[test]
fn a_step_in_a_zone_ends_with_its_zone() {
    let device = "device = \"00000000-0000-0000-0000-000000000001\"";
    let when = |b: u8| format!("when = [{{ {device}, button = {b} }}]");
    // The axis's stack and the zone's: what's added to each.
    let made = |mode: &str, gate: &str, own: &str| {
        let rest = format!(
            "\n[[mode]]\nid = \"m2\"\nname = \"Trim\"\n\n\
             [[stack]]\nfrom = {{ {device}, axis = \"x\" }}\n{mode}{gate}\n[[stack.action]]\nzone = {{ id = \"z1\", name = \"High\", in = [80, 100] }}\n\n\
             [[stack]]\nfrom = {{ zone = \"z1\" }}\n{mode}{own}\n[[stack.action]]\n{}\n",
            value("HEADING_SET", "step = 5")
        );
        profile(&["switch = { temporary = \"m2\" }"], &rest)
    };
    let feed = |p: &Profile, x: f64, down: &[u16]| {
        let device = (p.stacks.iter())
            .find(|s| matches!(s.input.control, crate::input::Control::Axis(_)))
            .unwrap()
            .input;
        let mut all: InputState = (1..=3)
            .map(|b| {
                let input = InputRef {
                    control: crate::input::Control::Button(b),
                    ..device
                };
                (input, InputValue::Button(down.contains(&b)))
            })
            .collect();
        all.insert(device, InputValue::Axis(x));
        all
    };
    // Button 1 holds the mode, button 2 the gate or the condition; then it's let go, the axis still in the zone.
    let run = |p: &Profile, held: &[u16], after: &[u16]| {
        let mut e = Evaluator::default();
        said(&mut e, p, &feed(p, 0.0, &[]), 0);
        said(&mut e, p, &feed(p, 0.0, held), 10);
        said(&mut e, p, &feed(p, 0.0, held), 20);
        let mut steps = 0;
        for t in 0..10 {
            steps += said(&mut e, p, &feed(p, 1.0, held), 30 + t * 100).len();
        }
        assert!(steps > 3, "it repeats: {steps}");
        said(&mut e, p, &feed(p, 1.0, after), 1100);
        let mut late = 0;
        for t in 0..20 {
            late += said(&mut e, p, &feed(p, 1.0, after), 1200 + t * 100).len();
        }
        late
    };
    let mode = "mode = \"m2\"\n";
    assert_eq!(run(&made(mode, "", ""), &[1], &[]), 0, "its mode left");
    assert_eq!(
        run(&made("", &when(2), ""), &[2], &[]),
        0,
        "its gate closed"
    );
    assert!(
        run(&made("", "", &when(2)), &[2], &[]) > 10,
        "its own condition: as a button"
    );
    let p = made("", "", "");
    let mut e = Evaluator::default();
    said(&mut e, &p, &feed(&p, 0.0, &[]), 0);
    assert_eq!(said(&mut e, &p, &feed(&p, 1.0, &[]), 10).len(), 1);
    assert_eq!(said(&mut e, &p, &InputState::new(), 100), none());
    for t in 0..20 {
        assert_eq!(
            said(&mut e, &p, &feed(&p, 1.0, &[]), 1000 + t * 100),
            none(),
            "back in it"
        );
    }
    said(&mut e, &p, &feed(&p, 0.0, &[]), 3500);
    assert_eq!(
        said(&mut e, &p, &feed(&p, 1.0, &[]), 3600).len(),
        1,
        "entered again"
    );
}
