//! Game commands (IDEAS.md "Output to the game", the review's points 2 and 3): an event on an action's output
//! edges, never merged, never sent on an edge nobody made.

use super::*;
use crate::game::command::GameSend;

/// Button 1: two actions sending `gear` (never merged); button 2: `flaps`, on and off; button 3: `lights`, a toggle;
/// button 4: `pulse` with a 100 ms pulse on the press. In mode m2 (held by button 6), button 5: `missile`, on and off.
/// Button 7: `inverted`, on and off; 8: `short` on a short press; 9: `long` on a long one.
const PROFILE: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Commands"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Combat"
parent = "m1"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { game = "fake", command = "gear" }
[[stack.action]]
to = { game = "fake", command = "gear" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { game = "fake", command = "flaps" }
send = "on-and-off"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { game = "fake", command = "lights" }
toggle = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
to = { game = "fake", command = "pulse" }
send = "on-and-off"
pulse = "press"
pulse_ms = 100

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
to = { game = "fake", command = "missile" }
send = "on-and-off"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 6 }
[[stack.action]]
switch = { temporary = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 7 }
[[stack.action]]
to = { game = "fake", command = "inverted" }
send = "on-and-off"
invert = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 8 }
[[stack.action]]
to = { game = "fake", command = "short" }
press = "short"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 9 }
[[stack.action]]
to = { game = "fake", command = "long" }
press = "long"
"#;

fn parse() -> Profile {
    crate::config::parse_profile(PROFILE).unwrap()
}

/// Buttons 1 to 6, these held.
fn held(down: &[u16]) -> InputState {
    (1..=9).map(|n| b(n, down.contains(&n))).collect()
}

/// What went out at a step, by name: `name` on, `-name` off.
fn sent(e: &Evaluator, out: &Outputs) -> Vec<String> {
    out.game
        .iter()
        .map(|GameSend { command, on, .. }| {
            let name = &e.commands()[*command as usize].name;
            if *on {
                name.clone()
            } else {
                format!("-{name}")
            }
        })
        .collect()
}

fn step(e: &mut Evaluator, p: &Profile, down: &[u16], t: u64) -> Vec<String> {
    let out = e.step(p, &held(down), ms(t));
    sent(e, &out)
}

#[test]
fn each_command_once_in_the_table() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    let names: Vec<&str> = e.commands().iter().map(|c| c.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "gear", "flaps", "lights", "pulse", "missile", "inverted", "short", "long"
        ]
    );
}

/// The add-on removed from the profile (P22, its `[[game]]` line gone) while its buttons still send to it: away, a
/// press sends nothing; added back, the same press sends again, nothing to redo.
#[test]
fn an_add_on_away_is_sent_nothing() {
    let away =
        crate::config::parse_profile(&PROFILE.replace("[[game]]\nname = \"fake\"\n", "")).unwrap();
    assert_eq!(
        away.addons_away(),
        [crate::input::DeviceId::game("fake")].into_iter().collect()
    );
    let mut e = Evaluator::default();
    step(&mut e, &away, &[], 0);
    assert!(
        step(&mut e, &away, &[1], 10).is_empty(),
        "away: nothing sent"
    );
    assert!(step(&mut e, &away, &[2], 20).is_empty());
    assert!(step(&mut e, &away, &[], 30).is_empty(), "nor its release");
    let back = parse();
    let mut e = Evaluator::default();
    step(&mut e, &back, &[], 0);
    assert_eq!(
        step(&mut e, &back, &[1], 10),
        ["gear", "gear"],
        "added back"
    );
}

/// A press sends on the "on"; two actions sending one command send twice (an event, never merged); "on and off"
/// sends the release too.
#[test]
fn a_press_sends_an_event_per_action() {
    let p = parse();
    let mut e = Evaluator::default();
    assert!(step(&mut e, &p, &[], 0).is_empty());
    assert_eq!(step(&mut e, &p, &[1], 10), ["gear", "gear"]);
    assert!(step(&mut e, &p, &[1], 20).is_empty(), "held: nothing more");
    assert!(step(&mut e, &p, &[], 30).is_empty(), "on only");
    assert_eq!(step(&mut e, &p, &[2], 40), ["flaps"]);
    assert_eq!(step(&mut e, &p, &[], 50), ["-flaps"]);
}

/// A toggle sends when it turns on; a pulse on and off by itself, its end with no press.
#[test]
fn every_button_behavior_applies() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[3], 10), ["lights"]);
    assert!(step(&mut e, &p, &[], 20).is_empty());
    assert!(
        step(&mut e, &p, &[3], 30).is_empty(),
        "toggled off: on only"
    );
    assert_eq!(step(&mut e, &p, &[4], 40), ["pulse"]);
    assert!(step(&mut e, &p, &[4], 60).is_empty());
    assert_eq!(step(&mut e, &p, &[4], 150), ["-pulse"], "the pulse's end");
}

/// Edges nobody made send nothing: buttons held at the first step, a device back held, a new profile.
#[test]
fn a_start_sends_nothing() {
    let p = parse();
    let mut e = Evaluator::default();
    assert!(
        step(&mut e, &p, &[1, 2, 3], 0).is_empty(),
        "held at the first step"
    );
    // The device gone, then back with its buttons held.
    let out = e.step(&p, &InputState::new(), ms(10));
    assert!(sent(&e, &out).is_empty(), "gone: no -flaps");
    assert!(step(&mut e, &p, &[1, 2], 20_000).is_empty(), "back held");
    // A new profile with the buttons held.
    e.new_profile();
    assert!(
        step(&mut e, &p, &[1, 2], 20_010).is_empty(),
        "a new profile"
    );
    assert_eq!(step(&mut e, &p, &[], 20_020), ["-flaps"], "a real release");
}

/// A mode entered with its button held sends nothing (C1); its stack out of effect, a change there sends nothing
/// when it's back.
#[test]
fn a_mode_change_sends_nothing() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    step(&mut e, &p, &[5], 10);
    assert!(step(&mut e, &p, &[5, 6], 20).is_empty(), "entered held");
    step(&mut e, &p, &[6], 30);
    assert_eq!(
        step(&mut e, &p, &[5, 6], 40),
        ["missile"],
        "a real press in the mode"
    );
    assert!(step(&mut e, &p, &[5], 50).is_empty(), "the mode left");
    assert_eq!(
        step(&mut e, &p, &[], 60),
        ["-missile"],
        "the off of an on that went out follows it, the mode left meanwhile"
    );
    assert!(step(&mut e, &p, &[6], 70).is_empty(), "back in the mode");
}

/// Inverted: on at the first step (released), nothing sent; a real press is its "off", a release its "on". A short
/// press sends on its release, a long one once held long enough.
#[test]
fn invert_and_presses() {
    let p = parse();
    let mut e = Evaluator::default();
    assert!(
        step(&mut e, &p, &[], 0).is_empty(),
        "inverted, on at the start"
    );
    assert_eq!(step(&mut e, &p, &[7], 10), ["-inverted"]);
    assert_eq!(step(&mut e, &p, &[], 20), ["inverted"]);
    step(&mut e, &p, &[8], 30);
    assert_eq!(
        step(&mut e, &p, &[], 60),
        ["short"],
        "a short press: on its release"
    );
    step(&mut e, &p, &[9], 100);
    let mut long = Vec::new();
    for t in (110..2000).step_by(10) {
        long.extend(step(&mut e, &p, &[9], t));
    }
    assert_eq!(long, ["long"], "once, held long enough");
}

/// A live edit: a kept action held sends nothing again; one added while its button is held sends nothing.
#[test]
fn a_live_edit_sends_nothing_by_itself() {
    let old = parse();
    let mut new = old.clone();
    let gear = new.stacks[0].actions[0].clone();
    new.stacks[2].actions.push(gear.clone());
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0);
    assert_eq!(step(&mut e, &old, &[1], 10), ["gear", "gear"]);
    e.edit_profile(&old, &new);
    assert!(step(&mut e, &new, &[1], 20).is_empty(), "kept, held");
    step(&mut e, &new, &[1, 3], 30);
    e.edit_profile(&new, &new.clone());
    assert!(step(&mut e, &new, &[1, 3], 40).is_empty());
    let mut added = new.clone();
    added.stacks[1].actions.push(gear);
    step(&mut e, &new, &[1, 2, 3], 50);
    e.edit_profile(&new, &added);
    assert!(
        step(&mut e, &added, &[1, 2, 3], 60).is_empty(),
        "added while its button is held"
    );
    assert_eq!(step(&mut e, &added, &[1, 3], 70), ["-flaps"]);
}

/// "On release": nothing on the press, a send on the release, its mode left meanwhile too.
#[test]
fn on_release_sends_the_release_only() {
    let mut p = parse();
    if let ActionKind::Game { act, .. } = &mut p.stacks[1].actions[0].kind {
        *act = crate::game::value::Act::Send(crate::game::command::SendOn::OnRelease);
    }
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert!(
        step(&mut e, &p, &[2], 10).is_empty(),
        "nothing on the press"
    );
    assert_eq!(step(&mut e, &p, &[], 20), ["-flaps"]);
    assert!(step(&mut e, &p, &[2], 30).is_empty());
    assert_eq!(step(&mut e, &p, &[], 40), ["-flaps"]);
}

/// "On release", two more cases: its mode left during the press, the release still sends (as the
/// "off" of "on press and release"); held through the start (Switch on), its release sends too: a real release.
#[test]
fn on_release_after_a_mode_left_and_a_start() {
    let mut p = parse();
    for s in [1, 4] {
        if let ActionKind::Game { act, .. } = &mut p.stacks[s].actions[0].kind {
            *act = crate::game::value::Act::Send(crate::game::command::SendOn::OnRelease);
        }
    }
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    step(&mut e, &p, &[6], 10);
    assert!(
        step(&mut e, &p, &[5, 6], 20).is_empty(),
        "pressed in the mode"
    );
    assert!(step(&mut e, &p, &[5], 30).is_empty(), "the mode left");
    assert_eq!(
        step(&mut e, &p, &[], 40),
        ["-missile"],
        "its release still sends"
    );
    let mut e = Evaluator::default();
    assert!(step(&mut e, &p, &[2], 0).is_empty(), "held at the start");
    assert_eq!(step(&mut e, &p, &[], 10), ["-flaps"], "a real release");
}

/// A press right after a mode comes into effect sends (the step after the switch): its output was known meanwhile.
#[test]
fn a_press_right_after_a_mode_switch_sends() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    step(&mut e, &p, &[6], 10);
    assert_eq!(step(&mut e, &p, &[5, 6], 20), ["missile"]);
}

/// A command on a zone: sent once as the stick enters the zone, nothing while it stays or as it leaves (sent on press),
/// nothing when it's already in at the first step (no edge anybody made).
#[test]
fn a_zone_sends_its_command_on_entering() {
    let p = crate::config::parse_profile(
        r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Zone"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
zone = { id = "z1", name = "Top", in = [80, 100] }

[[stack]]
from = { zone = "z1" }
[[stack.action]]
to = { game = "fake", command = "gear" }
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let at = |e: &mut Evaluator, v: f64, t: u64| {
        let out = e.step(&p, &[x(v)].into_iter().collect(), ms(t));
        sent(e, &out)
    };
    assert!(
        at(&mut e, 0.9, 0).is_empty(),
        "already in at the first step"
    );
    assert!(at(&mut e, 0.0, 10).is_empty(), "leaving: nothing");
    assert_eq!(at(&mut e, 0.9, 20), ["gear"], "entering");
    assert!(at(&mut e, 0.95, 30).is_empty(), "staying");
    assert!(at(&mut e, 0.0, 40).is_empty(), "leaving");
    assert_eq!(at(&mut e, 0.9, 50), ["gear"], "again");
}
