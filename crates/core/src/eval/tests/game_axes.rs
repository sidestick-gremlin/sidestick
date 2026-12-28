//! Game axes (output to the game, its axes): a level, as a vJoy axis's, through the same curve, the last live action
//! winning (C10), eased on a change of driver (C2), back to the rest its add-on declares when nothing drives it (K11),
//! also after a profile switch.

use std::collections::BTreeMap;

use super::*;
use crate::game::command::GameAxis;

/// Axis x: the throttle, inverted; axis y: the ailerons, and the rudder while button 1 holds mode m2 (where y's stack
/// is another); axis z: vJoy 1 Z, as before.
const PROFILE: &str = r#"
format = 1

[profile]
name = "Axes"
start_mode = "m1"

[[game]]
name = "fake"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Taxi"
parent = "m1"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle" }
invert = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
to = { game = "fake", game_axis = "ailerons" }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
to = { game = "fake", game_axis = "rudder" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "z" }
[[stack.action]]
to = { vjoy = 1, axis = "z" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { temporary = "m2" }
"#;

fn parse(text: &str) -> Profile {
    crate::config::parse_profile(text).unwrap()
}

fn inputs(xv: f64, yv: f64, button: bool) -> InputState {
    [
        x(xv),
        (input(1, Control::Axis(Axis::Y)), InputValue::Axis(yv)),
        (input(1, Control::Axis(Axis::Z)), InputValue::Axis(0.0)),
        b(1, button),
    ]
    .into_iter()
    .collect()
}

/// Each game axis's value at a step, by name.
fn values(e: &Evaluator, out: &Outputs) -> BTreeMap<String, f64> {
    assert_eq!(out.game_axes.len(), e.game_axes().len());
    (e.game_axes().iter().zip(&out.game_axes))
        .map(|(a, v)| (a.name.clone(), *v))
        .collect()
}

fn axis(name: &str) -> GameAxis {
    GameAxis::new("fake", name).unwrap()
}

/// The throttle rests at idle (its add-on says -1), the others in the middle.
fn rests() -> BTreeMap<GameAxis, f64> {
    [(axis("throttle"), -1.0)].into_iter().collect()
}

#[test]
fn a_game_axis_is_a_level_through_its_setup() {
    let p = parse(PROFILE);
    let mut e = Evaluator::default();
    let out = e.step(&p, &inputs(0.5, -0.25, false), ms(0));
    let v = values(&e, &out);
    assert_eq!(v["throttle"], -0.5, "inverted");
    assert_eq!(v["ailerons"], -0.25);
    assert_eq!(v["rudder"], 0.0, "not in charge: at its rest");
    assert_eq!(out.axes.len(), 1, "vJoy 1 Z alone in vJoy's axes");
    assert_eq!(e.axis_rests().len(), 1, "no game axis among vJoy's rests");
    // The same again: the same level (the writer sends only a change).
    let again = e.step(&p, &inputs(0.5, -0.25, false), ms(10));
    assert_eq!(again.game_axes, out.game_axes);
}

/// The add-on away (P22: its axes still driven, its `[[game]]` line gone): no game axis at all, nothing sent, vJoy's
/// axis as before; added back, they drive again.
#[test]
fn an_add_on_away_drives_no_game_axis() {
    let away = parse(&PROFILE.replace("[[game]]\nname = \"fake\"\n", ""));
    let mut e = Evaluator::default();
    let out = e.step(&away, &inputs(0.5, -0.25, false), ms(0));
    assert!(e.game_axes().is_empty(), "no place, no rest");
    assert!(out.game_axes.is_empty(), "nothing sent");
    assert_eq!(out.axes.len(), 1, "vJoy 1 Z as before");
    let out = e.step(&away, &inputs(-0.5, 0.25, true), ms(10));
    assert!(out.game_axes.is_empty());
    let back = parse(PROFILE);
    let mut e = Evaluator::default();
    let out = e.step(&back, &inputs(0.5, -0.25, false), ms(0));
    assert_eq!(values(&e, &out)["ailerons"], -0.25, "added back");
}

/// A mode change hands y over from the ailerons to the rudder: the ailerons, driven by nothing there, are kept (M20); the rudder,
/// never driven before, isn't sent until then and starts at y at once, not from its rest. Back: the ailerons ease to y from
/// where they were, the rudder is kept.
#[test]
fn a_mode_change_keeps_a_game_axis_and_starts_the_other_at_its_lever() {
    let p = parse(PROFILE);
    let mut e = Evaluator::default();
    let before = sent(&mut e, &p, &inputs(0.0, 0.8, false), 0);
    assert_eq!(before, only([("throttle", 0.0), ("ailerons", 0.8)]));
    // The modes change during that step: the stacks in charge from the next.
    e.step(&p, &inputs(0.0, 0.8, true), ms(10));
    for t in [20, 95, 170, 5000] {
        let v = sent(&mut e, &p, &inputs(0.0, 0.8, true), t);
        let want = [("throttle", 0.0), ("ailerons", 0.8), ("rudder", 0.8)];
        assert_eq!(v, only(want), "{t}");
    }
    e.step(&p, &inputs(0.0, -0.4, false), ms(5010));
    let mid = sent(&mut e, &p, &inputs(0.0, -0.4, false), 5095);
    assert!(mid["ailerons"] > -0.4 && mid["ailerons"] <= 0.8, "{mid:?}");
    let end = sent(&mut e, &p, &inputs(0.0, -0.4, false), 5400);
    assert_eq!(end["ailerons"], -0.4);
    assert_eq!(end["rudder"], 0.8, "kept where its lever left it");
}

/// A mixture mapped only in a mode that isn't active at Switch on is left alone, never sent at
/// 0 %, which stops the engine; a profile switched to later the same, one an earlier profile let go of included.
#[test]
fn a_game_axis_is_sent_only_once_driven() {
    let p = parse(PROFILE);
    let other = parse(&PROFILE.replace("game_axis = \"rudder\"", "game_axis = \"flaps\""));
    let mut e = Evaluator::default();
    let i = inputs(0.0, 0.5, false);
    assert!(!sent(&mut e, &p, &i, 0).contains_key("rudder"));
    assert!(!sent(&mut e, &p, &i, 1000).contains_key("rudder"));
    // Driven, then let go by another profile: eased to its rest as before.
    e.step(&p, &inputs(0.0, 0.5, true), ms(1010));
    assert_eq!(
        sent(&mut e, &p, &inputs(0.0, 0.5, true), 1020)["rudder"],
        0.5
    );
    e.new_profile();
    assert_eq!(
        sent(&mut e, &other, &i, 2000)["rudder"],
        0.5,
        "from where it is"
    );
    let v = sent(&mut e, &other, &i, 2400);
    assert_eq!(v["rudder"], 0.0);
    assert!(!v.contains_key("flaps"), "its mode never entered");
    // Back to the first one: the game may have moved it since, it's not told its rest again.
    e.new_profile();
    assert!(!sent(&mut e, &p, &i, 3000).contains_key("rudder"));
    e.step(&p, &inputs(0.0, 0.5, true), ms(3010));
    assert_eq!(
        sent(&mut e, &p, &inputs(0.0, 0.5, true), 3020)["rudder"],
        0.5
    );
}

/// The rest is the add-on's (K11): the throttle at idle when nothing drives it, after a switch to a profile that
/// doesn't drive it; its place in the list never changes.
#[test]
fn an_axis_left_behind_goes_to_its_declared_rest() {
    let p = parse(PROFILE);
    let other = parse(
        r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Other"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { game = "fake", game_axis = "flaps" }
"#,
    );
    let mut e = Evaluator::default();
    e.set_game_rests(rests());
    e.step(&p, &inputs(-1.0, 0.0, false), ms(0));
    assert_eq!(
        at(&mut e, &p, &inputs(-1.0, 0.0, false), ms(10))["throttle"],
        1.0
    );
    e.new_profile();
    e.step(&other, &inputs(-1.0, 0.0, false), ms(20));
    let end = at(&mut e, &other, &inputs(-1.0, 0.0, false), ms(20) + HANDOVER);
    assert_eq!(end["throttle"], -1.0, "at idle, as its add-on says");
    assert_eq!(end["ailerons"], 0.0);
    assert_eq!(end["flaps"], -1.0, "the new profile's");
    let names: Vec<&str> = e.game_axes().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(e.game_axes_driven(), [false, false, false, true]);
    assert_eq!(
        names,
        ["throttle", "ailerons", "rudder", "flaps"],
        "kept, in order"
    );
}

/// Rests said after a game axis was known apply to it too (the add-ons are read at Switch on, the engine may run
/// before).
#[test]
fn rests_said_late_apply() {
    let p = parse(PROFILE);
    let mut e = Evaluator::default();
    e.step(&p, &inputs(0.0, 0.0, false), ms(0));
    e.set_game_rests(rests());
    e.new_profile();
    let empty = parse("format = 1\n\n[profile]\nname = \"Empty\"\n");
    e.step(&empty, &InputState::default(), ms(10));
    let end = at(&mut e, &empty, &InputState::default(), ms(10) + HANDOVER);
    assert_eq!(end["throttle"], -1.0);
}

/// Two actions on one game axis: the last live one wins (C10), as on a vJoy axis.
#[test]
fn the_last_live_action_wins() {
    let p = parse(
        r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Two"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle" }
"#,
    );
    let mut e = Evaluator::default();
    let v = at(&mut e, &p, &inputs(0.3, 0.6, false), ms(0));
    assert_eq!(v["throttle"], 0.6);
    assert_eq!(e.game_axes().len(), 1, "one place for both");
}

/// The add-on of a profile whose only game output is an axis is started once added (`Profile::addons`); sent to without
/// being added, it's away (P22: as a device).
#[test]
fn an_axis_only_profile_uses_its_add_on_once_added() {
    let fake = crate::input::DeviceId::game("fake");
    let p = parse(PROFILE);
    assert!(p.addons().contains(&fake));
    assert!(p.addons_away().is_empty());
    let p = parse(&PROFILE.replace("[[game]]\nname = \"fake\"\n", ""));
    assert!(!p.addons().contains(&fake));
    assert_eq!(p.addons_away(), [fake].into_iter().collect());
}

/// A step's game axes, by name.
fn at(e: &mut Evaluator, p: &Profile, state: &InputState, now: Duration) -> BTreeMap<String, f64> {
    let out = e.step(p, state, now);
    values(e, &out)
}

/// Rests said while a profile runs count as a touch (the step gate steps again), and an axis nothing drives goes there.
#[test]
fn rests_said_while_running_touch_the_engine() {
    let p = parse(PROFILE);
    let empty = parse("format = 1\n\n[profile]\nname = \"Empty\"\n");
    let mut e = Evaluator::default();
    e.step(&p, &inputs(0.0, 0.0, false), ms(0));
    e.new_profile();
    e.step(&empty, &InputState::default(), ms(10));
    at(&mut e, &empty, &InputState::default(), ms(10) + HANDOVER);
    let before = e.touched();
    e.set_game_rests(rests());
    assert!(e.touched() > before, "a touch");
    assert_eq!(e.game_rests(), [-1.0, 0.0, 0.0]);
    let v = at(&mut e, &empty, &InputState::default(), ms(20) + HANDOVER);
    assert_eq!(v["throttle"], -1.0);
}

/// A live edit moving x from the throttle to the flaps: the throttle eases to its rest, the flaps to x; the places
/// stay.
#[test]
fn a_live_edit_moves_a_game_axis() {
    let p = parse(PROFILE);
    let edited = parse(&PROFILE.replace("game_axis = \"throttle\"", "game_axis = \"flaps\""));
    let mut e = Evaluator::default();
    e.set_game_rests(rests());
    at(&mut e, &p, &inputs(-1.0, 0.0, false), ms(0));
    e.edit_profile(&p, &edited);
    at(&mut e, &edited, &inputs(-1.0, 0.0, false), ms(10));
    let v = at(
        &mut e,
        &edited,
        &inputs(-1.0, 0.0, false),
        ms(10) + HANDOVER,
    );
    assert_eq!((v["throttle"], v["flaps"]), (-1.0, 1.0));
    let names: Vec<&str> = e.game_axes().iter().map(|a| a.name.as_str()).collect();
    assert_eq!(names, ["throttle", "ailerons", "rudder", "flaps"]);
}

/// A game axis numbered but never driven (a live edit adding it, the next one taking it out before any step) goes out at
/// its rest, never at 0 (half throttle).
#[test]
fn an_axis_never_driven_is_at_its_rest() {
    let empty = parse("format = 1\n\n[profile]\nname = \"Empty\"\n");
    let with = parse(PROFILE);
    let mut e = Evaluator::default();
    e.set_game_rests(rests());
    e.step(&empty, &InputState::default(), ms(0));
    e.edit_profile(&empty, &with);
    e.edit_profile(&with, &empty);
    let v = at(&mut e, &empty, &InputState::default(), ms(10));
    assert_eq!(v["throttle"], -1.0, "{v:?}");
}

/// The general throttle on x in mode m1, an engine's own on x and y while button 1 holds m2 (K16).
const THROTTLES: &str = r#"
format = 1

[profile]
name = "Throttles"
start_mode = "m1"

[[game]]
name = "fake"

[[mode]]
id = "m1"
name = "General"

[[mode]]
id = "m2"
name = "Each"

[[mode]]
id = "m3"
name = "Unused"

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle" }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle1" }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
[[stack.action]]
to = { game = "fake", game_axis = "throttle2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { temporary = "m2" }
"#;

fn throttles() -> Evaluator {
    let mut e = Evaluator::default();
    let names = ["throttle", "throttle1", "throttle2"];
    e.set_game_rests(names.map(|n| (axis(n), -1.0)).into_iter().collect());
    e.set_game_shared(vec![
        (axis("throttle"), axis("throttle1")),
        (axis("throttle"), axis("throttle2")),
    ]);
    e
}

/// The game axes a step sends, by name: those giving way left out.
fn sent(e: &mut Evaluator, p: &Profile, i: &InputState, at: u64) -> BTreeMap<String, f64> {
    let out = e.step(p, i, ms(at));
    (e.game_axes().iter().zip(&out.game_axes).enumerate())
        .filter(|(place, _)| !out.game_yields.contains(&(*place as u32)))
        .map(|(_, (a, v))| (a.name.clone(), (*v * 1e6).round() / 1e6))
        .collect()
}

fn only<const N: usize>(list: [(&str, f64); N]) -> BTreeMap<String, f64> {
    list.map(|(n, v)| (n.to_string(), v)).into_iter().collect()
}

/// The levers at 80 %, a mode each: at Switch on the engines' own aren't sent; at each change the ones that leave are never
/// sent on their way to idle, the ones that take over start where the engines are, never at idle.
#[test]
fn the_throttles_of_two_modes_keep_the_engines_up() {
    let p = parse(THROTTLES);
    let mut e = throttles();
    let (one, each) = (inputs(0.6, 0.6, false), inputs(0.6, 0.6, true));
    assert_eq!(sent(&mut e, &p, &one, 0), only([("throttle", 0.6)]));
    for round in 0..2u64 {
        // The modes change during the press's step: the stacks in charge from the next.
        e.step(&p, &each, ms(1000 * (2 * round + 1) - 1));
        for after in [0, 40, 80, 150, 300] {
            let t = 1000 * (2 * round + 1) + after;
            let two = only([("throttle1", 0.6), ("throttle2", 0.6)]);
            assert_eq!(sent(&mut e, &p, &each, t), two, "{t}");
        }
        e.step(&p, &one, ms(1000 * (2 * round + 2) - 1));
        for after in [0, 40, 80, 150, 300] {
            let t = 1000 * (2 * round + 2) + after;
            assert_eq!(sent(&mut e, &p, &one, t), only([("throttle", 0.6)]), "{t}");
        }
    }
    // A lever elsewhere: eased from where the engine is.
    let apart = inputs(0.6, 0.0, true);
    e.step(&p, &each, ms(8999));
    let first = sent(&mut e, &p, &apart, 9000);
    assert_eq!(first, only([("throttle1", 0.6), ("throttle2", 0.6)]));
    let end = sent(&mut e, &p, &apart, 9200);
    assert_eq!(end, only([("throttle1", 0.6), ("throttle2", 0.0)]));
}

/// A profile switch, both ways, and a live edit: the same. Nobody takes over (an empty profile): to idle,
/// as before, the ones that gave way still not sent.
#[test]
fn the_throttles_over_a_switch_an_edit_and_nobody() {
    let general = parse(&THROTTLES.replace("mode = \"m2\"\nfrom", "mode = \"m3\"\nfrom"));
    let own = parse(
        &(THROTTLES.replace("mode = \"m1\"\nfrom", "mode = \"m3\"\nfrom"))
            .replace("mode = \"m2\"\nfrom", "mode = \"m1\"\nfrom"),
    );
    let i = inputs(0.6, 0.6, false);
    let (one, two) = (
        only([("throttle", 0.6)]),
        only([("throttle1", 0.6), ("throttle2", 0.6)]),
    );
    for edit in [false, true] {
        let mut e = throttles();
        assert_eq!(sent(&mut e, &general, &i, 0), one);
        let mut t = 0;
        for (from, to, want) in [(&general, &own, &two), (&own, &general, &one)] {
            match edit {
                true => e.edit_profile(from, to),
                false => e.new_profile(),
            }
            t += 1000;
            for after in [0, 60, 200] {
                assert_eq!(
                    &sent(&mut e, to, &i, t + after),
                    want,
                    "edit {edit}, {t} + {after}"
                );
            }
        }
    }
    // The general one gave way, then the engines' own leave with nobody after them.
    let empty = parse("format = 1\n\n[profile]\nname = \"Empty\"\n");
    let mut e = throttles();
    sent(&mut e, &general, &i, 0);
    for (p, t) in [(&own, 1000), (&empty, 2000)] {
        e.new_profile();
        assert_eq!(sent(&mut e, p, &i, t), two, "from where they are");
    }
    let idle = only([("throttle1", -1.0), ("throttle2", -1.0)]);
    assert_eq!(sent(&mut e, &empty, &i, 2200), idle);
}
