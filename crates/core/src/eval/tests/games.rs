//! Game devices (IDEAS.md "Game readers: the shape", M15): a dropout of the add-on's heartbeat is a stick's (D15,
//! the 9 s grace), "game closed" is gone at once; either way the game's own news, never a stick's red flag.

use super::*;
use crate::eval::{GameGone, GameGoneWhy, StepGate};

/// A fake game: gear deployed lights the stick's LED 1; gear retracted toggles LED 2; hull under 25 % (a zone) lights
/// LED 4. The stick's trigger holds vJoy button 3 while the gear is deployed. A game input sends nothing to the game: its
/// stacks and its zones' only show.
const PROFILE: &str = r#"
format = 1

[profile]
name = "Game"

[[stack]]
from = { game = "fake", state = "gear", is = "deployed" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:1", color = "green" }

[[stack]]
from = { game = "fake", state = "gear", is = "retracted" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:2", color = "green" }
toggle = true

[[stack]]
from = { game = "fake", value = "hull" }
[[stack.action]]
zone = { id = "z1", name = "Hull low", in = [0, 25], range = "one-sided" }

[[stack]]
from = { zone = "z1" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:4", color = "green" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 3 }
when = [{ game = "fake", state = "gear", is = "deployed" }]
"#;

fn fake() -> DeviceId {
    DeviceId::game("fake")
}

/// The game's telemetry: the gear down or up, the hull in % (0 … 100, one-sided: -1 … 1).
fn game(gear_down: bool, hull: f64) -> [(InputRef, InputValue); 3] {
    let at = |control| InputRef {
        device: fake(),
        control,
    };
    [
        (at(Control::Button(1)), InputValue::Button(gear_down)),
        (at(Control::Button(2)), InputValue::Button(!gear_down)),
        (at(Control::Value(1)), InputValue::Axis(hull / 50.0 - 1.0)),
    ]
}

/// The stick, its trigger held or not, and the game's telemetry when it's fed.
fn inputs(trigger: bool, telemetry: Option<(bool, f64)>) -> InputState {
    let mut s = state(&[b(1, trigger)]);
    if let Some((down, hull)) = telemetry {
        s.extend(game(down, hull));
    }
    s
}

/// Button 3: vJoy; the others: the stick's LED of that number lit.
fn on(out: &Outputs, n: u16) -> bool {
    if n == 3 {
        return out.buttons[&vbutton(1, 3)];
    }
    let led = crate::led::DeviceLed {
        device: device(1),
        led: format!("onboard:{n}").parse().unwrap(),
    };
    out.leds.get(&led).is_some_and(Option::is_some)
}

fn parse() -> Profile {
    crate::config::parse_profile(PROFILE).unwrap()
}

#[test]
fn a_game_device_reads_like_any_device() {
    let p = parse();
    let mut e = Evaluator::default();
    let out = e.step(&p, &inputs(true, Some((true, 80.0))), ms(0));
    assert!(on(&out, 1), "a state's value is a button");
    assert!(on(&out, 3), "a condition reads it");
    assert!(!on(&out, 4), "hull at 80 %: not low");
    // A held trigger keeps what its press started: released, then pressed again, it reads the gear up.
    e.step(&p, &inputs(false, Some((true, 80.0))), ms(5));
    let out = e.step(&p, &inputs(true, Some((false, 10.0))), ms(10));
    assert!(!on(&out, 1) && !on(&out, 3));
    assert!(on(&out, 2), "gear retracted toggles");
    assert!(on(&out, 4), "a value is an axis: its zone");
}

#[test]
fn a_game_device_is_never_a_profile_device() {
    let p = parse();
    assert!(
        !p.devices().contains(&fake()),
        "no missing notice, no bindings"
    );
    assert!(
        !p.members().contains(&fake()),
        "no card of a stick, no pre-map"
    );
    assert_eq!(p.devices().len(), 1, "the stick");
}

#[test]
fn a_game_never_seen_isnt_missing() {
    let p = parse();
    let mut e = Evaluator::default();
    // Switched On with the game closed: the normal case.
    let out = e.step(&p, &inputs(true, None), ms(0));
    assert!(!on(&out, 3), "the condition reads off");
    e.step(&p, &inputs(true, None), ms(20_000));
    assert!(e.take_game_gone().is_empty());
    assert!(e.take_gone().is_empty());
    assert_eq!(e.next_change(ms(20_000)), None, "no grace to wait for");
}

#[test]
fn the_heartbeat_lost_is_a_dropout_then_the_games_own_news() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(true, Some((true, 80.0))), ms(0));
    // The gear retracted toggles LED 2 on, then the gear comes down again.
    e.step(&p, &inputs(true, Some((false, 80.0))), ms(10));
    assert!(on(
        &e.step(&p, &inputs(true, Some((true, 80.0))), ms(20)),
        2
    ));
    // The add-on's heartbeat lost: the reader stops feeding (D15, M15).
    let out = e.step(&p, &inputs(true, None), ms(100));
    assert!(on(&out, 1), "an LED keeps what it showed while away (D15)");
    assert_eq!(e.next_change(ms(100)), Some(ms(100) + GRACE));
    e.step(&p, &inputs(true, None), ms(9099));
    assert!(e.take_game_gone().is_empty(), "within the grace");
    // Back within it: the toggle kept (D15).
    assert!(on(
        &e.step(&p, &inputs(true, Some((true, 80.0))), ms(5000)),
        2
    ));
    e.step(&p, &inputs(true, None), ms(6000));
    e.step(&p, &inputs(true, None), ms(6000) + GRACE);
    assert_eq!(
        e.take_game_gone(),
        [GameGone {
            device: fake(),
            why: GameGoneWhy::Silent
        }]
    );
    assert!(e.take_gone().is_empty(), "never a stick's red flag");
    // Back after: afresh, the toggle off.
    assert!(!on(
        &e.step(&p, &inputs(true, Some((true, 80.0))), ms(20_000)),
        2
    ));
}

#[test]
fn game_closed_is_gone_at_once() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(false, Some((true, 10.0))), ms(0));
    assert!(on(
        &e.step(&p, &inputs(false, Some((false, 10.0))), ms(10)),
        2
    ));
    e.game_closed(fake());
    assert!(e.take_game_gone().is_empty(), "at the next step");
    // The reader no longer feeds it, from that wake (the caller's part).
    let out = e.step(&p, &inputs(false, None), ms(20));
    assert_eq!(
        e.take_game_gone(),
        [GameGone {
            device: fake(),
            why: GameGoneWhy::Closed
        }]
    );
    assert!(
        !on(&out, 2) && !on(&out, 4),
        "the toggle let go, the zone off"
    );
    assert_eq!(e.next_change(ms(20)), None, "no grace: gone, not away");
    assert!(
        !on(&e.step(&p, &inputs(true, None), ms(25)), 3),
        "a condition reading it reads off"
    );
    e.step(&p, &inputs(false, None), ms(20) + GRACE);
    assert!(e.take_game_gone().is_empty(), "said once");
    assert!(e.take_gone().is_empty());
    // The game started again: afresh, as a stick plugged in again (M11): the toggle starts off.
    assert!(!on(
        &e.step(&p, &inputs(false, Some((false, 10.0))), ms(30_000)),
        2
    ));
}

#[test]
fn game_closed_during_a_dropout_ends_it_with_one_piece_of_news() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(false, Some((true, 80.0))), ms(0));
    e.step(&p, &inputs(false, None), ms(10));
    assert!(e.next_change(ms(10)).is_some(), "the grace's wake");
    e.game_closed(fake());
    e.step(&p, &inputs(false, None), ms(20));
    assert_eq!(e.next_change(ms(20)), None, "the grace's wake gone with it");
    e.step(&p, &inputs(false, None), ms(20) + GRACE);
    assert_eq!(e.take_game_gone().len(), 1, "closed, not silent too");
}

#[test]
fn game_closed_lets_go_of_what_it_held() {
    let p = parse();
    let run = |close: bool| {
        let mut e = Evaluator::default();
        // A toggle on (LED 2), from the game: kept through a dropout, let go by the closing.
        e.step(&p, &inputs(false, Some((true, 80.0))), ms(0));
        assert!(on(
            &e.step(&p, &inputs(false, Some((false, 80.0))), ms(5)),
            2
        ));
        e.step(&p, &inputs(false, None), ms(10));
        if close {
            e.game_closed(fake());
        }
        on(&e.step(&p, &inputs(false, Some((false, 80.0))), ms(20)), 2)
    };
    assert!(run(false), "back from a dropout: kept (D15)");
    assert!(!run(true), "back after the game closed: afresh");
}

#[test]
fn a_game_never_seen_closing_says_nothing() {
    let p = parse();
    let mut e = Evaluator::default();
    e.game_closed(fake());
    e.step(&p, &inputs(false, None), ms(0));
    e.game_closed(fake());
    assert!(e.take_game_gone().is_empty());
}

#[test]
fn game_closed_steps_again_through_the_step_skip() {
    let p = parse();
    let mut e = Evaluator::default();
    let mut gate = StepGate::default();
    let fresh = || inputs(false, Some((false, 10.0)));
    assert!(gate.step(&mut e, &p, &mut fresh(), ms(1), true));
    // The first step set the start mode up after its zones were read: they show on the next (M18).
    assert!(
        gate.step(&mut e, &p, &mut fresh(), ms(2), true),
        "the start mode's zones"
    );
    assert!(!gate.step(&mut e, &p, &mut fresh(), ms(3), true), "skipped");
    e.game_closed(fake());
    // Even with its inputs still there (the reader a step late), the step runs: no kept outputs from before.
    assert!(gate.step(&mut e, &p, &mut fresh(), ms(4), true), "touched");
}

/// The caller's contract, pinned: its inputs fed one step after the closing bring the game back afresh, then their
/// stop is a dropout like any (its grace, then silent). The app's reader stops feeding in the closing's own wake.
#[test]
fn a_stale_feed_after_closing_brings_the_game_back_then_a_dropout() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(false, Some((true, 80.0))), ms(0));
    e.game_closed(fake());
    e.step(&p, &inputs(false, Some((true, 80.0))), ms(10));
    assert_eq!(e.take_game_gone().len(), 1, "closed");
    e.step(&p, &inputs(false, None), ms(20));
    assert_eq!(
        e.next_change(ms(20)),
        Some(ms(20) + GRACE),
        "away, not gone"
    );
    e.step(&p, &inputs(false, None), ms(20) + GRACE);
    assert_eq!(
        e.take_game_gone(),
        [GameGone {
            device: fake(),
            why: GameGoneWhy::Silent
        }]
    );
}

/// Live edit matches a game's stacks by name, not by number: the gear's two stacks swapped in
/// the file renumber its states, and the toggle "gear retracted" started stays on.
#[test]
fn a_live_edit_keeps_a_game_stack_by_its_name() {
    let p = parse();
    let swapped = PROFILE.replacen(
        "from = { game = \"fake\", state = \"gear\", is = \"deployed\" }\n[[stack.action]]\nto = { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:1\", color = \"green\" }\n\n[[stack]]\nfrom = { game = \"fake\", state = \"gear\", is = \"retracted\" }\n[[stack.action]]\nto = { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:2\", color = \"green\" }\ntoggle = true",
        "from = { game = \"fake\", state = \"gear\", is = \"retracted\" }\n[[stack.action]]\nto = { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:2\", color = \"green\" }\ntoggle = true\n\n[[stack]]\nfrom = { game = \"fake\", state = \"gear\", is = \"deployed\" }\n[[stack.action]]\nto = { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:1\", color = \"green\" }",
        1,
    );
    let q = crate::config::parse_profile(&swapped).unwrap();
    let retracted = |p: &Profile| {
        p.games[0]
            .input_of(&crate::game::GameInput::State {
                state: "gear",
                is: "retracted",
            })
            .unwrap()
    };
    assert_ne!(retracted(&p), retracted(&q), "renumbered");
    let mut e = Evaluator::default();
    // The gear up toggles LED 2 on; down again, it stays on.
    e.step(&p, &inputs(false, Some((true, 80.0))), ms(0));
    let out = e.step(&p, &inputs(false, Some((false, 80.0))), ms(10));
    assert!(on(&out, 2));
    e.edit_profile(&p, &q);
    // The new numbering: deployed is state 2 now, retracted 1.
    let mut s = state(&[b(1, false)]);
    let at = |control| InputRef {
        device: fake(),
        control,
    };
    s.extend([
        (at(Control::Button(1)), InputValue::Button(false)),
        (at(Control::Button(2)), InputValue::Button(true)),
        (at(Control::Value(1)), InputValue::Axis(0.6)),
    ]);
    let out = e.step(&q, &s, ms(20));
    assert!(on(&out, 2), "the toggle kept through the renumbering");
    assert!(on(&out, 1), "gear deployed, by its new number");
}

/// A game number (IDEAS.md "The MSFS add-on, its first step", point 6): "Fast" above 250 knots lights LED 5, a margin of
/// 5 (on at 250, off below 245); "Slow" at most 60 knots, the add-on's default margin; "Metric" typed in km/h.
const NUMBERS: &str = r#"
format = 1

[profile]
name = "Numbers"

[[stack]]
from = { game = "fake", number = "airspeed" }
[[stack.action]]
zone = { id = "z1", name = "Fast", at_least = 250, unit = "knots", margin = 5 }
[[stack.action]]
zone = { id = "z2", name = "Slow", at_most = 60, unit = "knots" }
[[stack.action]]
zone = { id = "z3", name = "Metric", at_least = 0, unit = "km-h" }

[[stack]]
from = { zone = "z1" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:5", color = "green" }

[[stack]]
from = { zone = "z2" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:6", color = "green" }

[[stack]]
from = { zone = "z3" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:7", color = "green" }
"#;

fn airspeed(knots: f64) -> InputState {
    let mut s = state(&[b(1, false)]);
    s.insert(
        InputRef {
            device: fake(),
            control: Control::Number(1),
        },
        InputValue::Number(knots),
    );
    s
}

/// Seeded as the engine loads it: the add-on's list says airspeed is in knots, its zones' default margin 10.
fn numbers() -> Profile {
    let mut seed = crate::game::GameInputs::new("fake");
    seed.number("airspeed");
    seed.numbers[0].unit = Some("knots".into());
    seed.numbers[0].margin = Some(10.0);
    crate::config::parse_profile_seeded(NUMBERS, &[seed]).unwrap()
}

#[test]
fn a_number_zone_reads_in_its_unit_with_its_margin() {
    let p = numbers();
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let mut e = Evaluator::default();
    let mut t = 0;
    let mut at = |knots: f64| {
        t += 10;
        e.step(&p, &airspeed(knots), ms(t))
    };
    assert!(!on(&at(249.0), 5));
    assert!(on(&at(250.0), 5), "on at 250");
    assert!(on(&at(246.0), 5), "held inside its margin of 5");
    assert!(!on(&at(244.0), 5), "off below 245");
    assert!(!on(&at(248.0), 5), "back on only at 250");
    assert!(on(&at(1000.0), 5), "no high end");
    // "Slow": the add-on's default margin, 10.
    assert!(on(&at(60.0), 6));
    assert!(on(&at(69.0), 6), "the default margin");
    assert!(!on(&at(71.0), 6));
    // Typed in km/h, the add-on says knots: never on.
    assert!(!on(&at(100.0), 7));
}

#[test]
fn a_number_zone_without_the_add_ons_list_has_no_margin() {
    let p = crate::config::parse_profile(NUMBERS).unwrap();
    let mut e = Evaluator::default();
    assert!(on(&e.step(&p, &airspeed(60.0), ms(0)), 6));
    assert!(
        !on(&e.step(&p, &airspeed(61.0), ms(10)), 6),
        "margin 0 unknown"
    );
    assert!(
        on(&e.step(&p, &airspeed(100.0), ms(20)), 7),
        "no unit known: read as typed"
    );
}

/// The margins and Z13's wrong unit are worked out at prepare: a live edit taking the add-on's
/// unit ("Use km/h") or typing a range is read from the next step; a zone with no range yet is never on.
#[test]
fn a_live_edit_of_a_number_zone_is_read_at_once() {
    use crate::profile::NumberRange;
    use crate::stack_edit::StackEdit;
    let old = numbers();
    let mut e = Evaluator::default();
    assert!(
        !on(&e.step(&old, &airspeed(100.0), ms(0)), 7),
        "typed in km/h"
    );
    let mut new = old.clone();
    let at = new.stack_at(0).unwrap();
    new.edit_stack(
        at,
        StackEdit::ZoneUnit {
            action: 2,
            unit: "knots".into(),
        },
    )
    .unwrap();
    e.edit_profile(&old, &new);
    assert!(
        on(&e.step(&new, &airspeed(100.0), ms(10)), 7),
        "its unit taken"
    );
    // No range yet: never on, whatever the number.
    let old = new.clone();
    new.edit_stack(
        at,
        StackEdit::NumberRange {
            action: 2,
            range: NumberRange::EMPTY,
        },
    )
    .unwrap();
    e.edit_profile(&old, &new);
    assert!(
        !on(&e.step(&new, &airspeed(100.0), ms(20)), 7),
        "no range yet"
    );
}
