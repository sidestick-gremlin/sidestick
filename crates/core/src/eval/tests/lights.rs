//! A condition's light (DESIGN.md "A condition's light", EDGE_CASES C17): lit while the condition holds and what
//! carries it runs, read from a file.

use super::*;
use crate::led::{Color, DeviceLed, LedState};

const GREEN: Color = Color::rgb(0, 255, 0);
const RED: Color = Color::rgb(255, 0, 0);

fn led(n: u8) -> DeviceLed {
    DeviceLed {
        device: device(2),
        led: format!("onboard:{n}").parse().unwrap(),
    }
}

const DEV: &str = "00000000-0000-0000-0000-000000000001";
const LEDS: &str = "00000000-0000-0000-0000-000000000002";

fn parse(text: &str) -> Profile {
    crate::config::parse_profile(&format!(
        "format = 1\n[profile]\nname = \"Lights\"\n{}",
        text.replace("DEV", DEV).replace("LEDS", LEDS)
    ))
    .unwrap()
}

/// The precision curve on X while button 2 or 3 is held, LED 1 green meanwhile; button 5's stack
/// runs only while button 6 is held, its own condition (button 7) lighting LED 2; button 8's action is disabled, its
/// condition (button 9) would light LED 3.
fn precision() -> Profile {
    parse(
        r#"
[[stack]]
from = { device = "DEV", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
curve = { points = [[-1.0, -0.5], [1.0, 0.5]] }
when_any = [{ device = "DEV", button = 2 }, { device = "DEV", button = 3 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]

[[stack]]
from = { device = "DEV", button = 5 }
when = [{ device = "DEV", button = 6 }]
[[stack.action]]
to = { vjoy = 1, button = 5 }
when = [{ device = "DEV", button = 7 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:2" }], color = "red" }]

[[stack]]
from = { device = "DEV", button = 8 }
[[stack.action]]
to = { vjoy = 1, button = 8 }
enabled = false
when = [{ device = "DEV", button = 9 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:3" }], color = "red" }]
"#,
    )
}

fn buttons(pressed: &[u16]) -> InputState {
    let mut s: Vec<_> = (1..=9).map(|n| b(n, pressed.contains(&n))).collect();
    s.push(x(0.5));
    state(&s)
}

#[test]
fn a_light_shows_while_its_condition_holds_and_none_without_one() {
    let p = precision();
    let mut e = Evaluator::default();
    let solid = |c| Some(LedState::Solid(c));
    let out = e.step(&p, &buttons(&[]), ms(0));
    assert_eq!(out.leds[&led(1)], None, "false: what's under");
    let out = e.step(&p, &buttons(&[3]), ms(10));
    assert_eq!(out.leds[&led(1)], solid(GREEN), "any of them held");
    let out = e.step(&p, &buttons(&[2, 3]), ms(20));
    assert_eq!(out.leds[&led(1)], solid(GREEN));
    let out = e.step(&p, &buttons(&[]), ms(30));
    assert_eq!(out.leds[&led(1)], None, "false again: back to what's under");
}

#[test]
fn a_true_condition_in_a_false_container_lights_nothing() {
    // C17: its stack's own condition false, its action disabled.
    let p = precision();
    let mut e = Evaluator::default();
    let out = e.step(&p, &buttons(&[7, 9]), ms(0));
    assert_eq!(
        out.leds[&led(2)],
        None,
        "button 6 not held: its stack doesn't run"
    );
    assert_eq!(out.leds[&led(3)], None, "a disabled action: no light");
    let out = e.step(&p, &buttons(&[6, 7, 9]), ms(10));
    assert_eq!(out.leds[&led(2)], Some(LedState::Solid(RED)));
    assert_eq!(out.leds[&led(3)], None);
}

#[test]
fn a_stack_lights_only_in_its_mode() {
    let p = parse(
        r#"
[[mode]]
id = "m1"
name = "Missiles"

[[stack]]
from = { device = "DEV", button = 1 }
[[stack.action]]
switch = { toggle = "m1" }

[[stack]]
from = { device = "DEV", button = 5 }
mode = "m1"
when = [{ device = "DEV", button = 2 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]
[[stack.action]]
to = { vjoy = 1, button = 5 }
"#,
    );
    let mut e = Evaluator::default();
    let out = e.step(&p, &buttons(&[2]), ms(0));
    assert_eq!(out.leds[&led(1)], None, "Missiles not on: no light (C17)");
    e.step(&p, &buttons(&[1, 2]), ms(10));
    let out = e.step(&p, &buttons(&[2]), ms(20));
    assert_eq!(
        out.leds[&led(1)],
        Some(LedState::Solid(GREEN)),
        "in Missiles"
    );
}

/// A light that blinks for 400 ms, then stays green.
fn blinking() -> Profile {
    parse(
        r#"
[[stack]]
from = { device = "DEV", button = 5 }
when = [{ device = "DEV", button = 6 }]
[[stack.action]]
to = { vjoy = 1, button = 5 }
when = [{ device = "DEV", button = 2 }]
light = [
  { targets = [{ device = "LEDS", led = "onboard:1" }], color = "red", blink = "fast" },
  { wait_ms = 400 },
  { targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" },
]
"#,
    )
}

#[test]
fn turning_true_plays_its_list_and_a_start_shows_its_end() {
    let p = blinking();
    let solid = |c| Some(LedState::Solid(c));
    // Blink then green: one sequence, played by the LED thread (as an LED action's list).
    let plays = |s: &Option<LedState>| matches!(s, Some(LedState::Sequence(_)));

    // Turned true while it runs: the list from the start.
    let mut e = Evaluator::default();
    e.step(&p, &buttons(&[6]), ms(0));
    let out = e.step(&p, &buttons(&[6, 2]), ms(10));
    assert!(
        plays(&out.leds[&led(1)]),
        "plays from the start: {:?}",
        out.leds
    );
    assert_eq!(
        out.led_start(led(1)),
        Some(ms(10)),
        "from when it turned true"
    );

    // True at the first step: its end at once.
    let mut e = Evaluator::default();
    let out = e.step(&p, &buttons(&[6, 2]), ms(0));
    assert_eq!(out.leds[&led(1)], solid(GREEN), "a start: no blink first");

    // True while its stack didn't run, then the stack runs: a start too.
    let mut e = Evaluator::default();
    e.step(&p, &buttons(&[2]), ms(0));
    let out = e.step(&p, &buttons(&[6, 2]), ms(10));
    assert_eq!(
        out.leds[&led(1)],
        solid(GREEN),
        "its container started while true"
    );
}

#[test]
fn a_light_beats_what_is_under_and_the_last_holder_wins() {
    // A mode's color under it; a held button's LED action after it on the same LED wins.
    // The profile's own colors sit in its `[profile]` table: written out here, not through `parse`.
    let p = crate::config::parse_profile(
        &r#"format = 1
[profile]
name = "Lights"
leds = [{ device = "LEDS", led = "onboard:1", color = "blue" }]

[[stack]]
from = { device = "DEV", button = 5 }
[[stack.action]]
to = { vjoy = 1, button = 5 }
when = [{ device = "DEV", button = 2 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]

[[stack]]
from = { device = "DEV", button = 3 }
[[stack.action]]
to = { device = "LEDS", led = "onboard:1", color = "red" }
"#
        .replace("DEV", DEV)
        .replace("LEDS", LEDS),
    )
    .unwrap();
    let mut e = Evaluator::default();
    let solid = |c| Some(LedState::Solid(c));
    let out = e.step(&p, &buttons(&[]), ms(0));
    assert_eq!(
        out.leds[&led(1)],
        solid(Color::rgb(0, 0, 255)),
        "the profile's color"
    );
    let out = e.step(&p, &buttons(&[2]), ms(10));
    assert_eq!(out.leds[&led(1)], solid(GREEN), "over the profile's color");
    let out = e.step(&p, &buttons(&[2, 3]), ms(20));
    assert_eq!(
        out.leds[&led(1)],
        solid(RED),
        "a held LED action later in the profile wins"
    );
}

#[test]
fn a_shared_conditions_light_shows_while_any_linked_action_runs() {
    let p = parse(
        r#"
[[shared_condition]]
id = "c1"
when_any = [{ device = "DEV", button = 2 }]
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]

[[stack]]
from = { device = "DEV", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
shared_condition = "c1"

[[stack]]
from = { device = "DEV", axis = "y" }
[[stack.action]]
to = { vjoy = 1, axis = "y" }
[[stack.action]]
to = { vjoy = 1, axis = "y" }
shared_condition = "c1"
enabled = false
"#,
    );
    assert_eq!(
        p.stacks[0].actions[1].when.light.len(),
        1,
        "the copy carries it"
    );
    let mut e = Evaluator::default();
    let out = e.step(&p, &buttons(&[2]), ms(0));
    assert_eq!(
        out.leds[&led(1)],
        Some(LedState::Solid(GREEN)),
        "X runs, Y doesn't"
    );
}

#[test]
fn a_light_round_trips_and_needs_a_condition() {
    let p = precision();
    let text = crate::config::write_profile(&p);
    assert!(text.contains("light = [\n"), "{text}");
    assert_eq!(crate::config::parse_profile(&text).unwrap(), p);

    let refused = |body: &str| {
        crate::config::parse_profile(&format!(
            "format = 1\n[profile]\nname = \"x\"\n{}",
            body.replace("DEV", DEV).replace("LEDS", LEDS)
        ))
        .unwrap_err()
        .to_string()
    };
    let e = refused(
        r#"
[[stack]]
from = { device = "DEV", button = 5 }
[[stack.action]]
to = { vjoy = 1, button = 5 }
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]
"#,
    );
    assert!(e.contains("needs `when` or `when_any`"), "{e}");
    let e = refused(
        r#"
[[shared_condition]]
id = "c1"
when = [{ device = "DEV", button = 2 }]

[[stack]]
from = { device = "DEV", axis = "x" }
[[stack.action]]
to = { vjoy = 1, axis = "x" }
shared_condition = "c1"
light = [{ targets = [{ device = "LEDS", led = "onboard:1" }], color = "green" }]
"#,
    );
    assert!(e.contains("never both"), "{e}");
}

#[test]
fn removing_the_last_condition_takes_the_light() {
    let mut p = precision();
    let at = p.stack_at(1).unwrap();
    p.edit_stack(
        at,
        crate::stack_edit::StackEdit::When {
            action: Some(0),
            when: Conditions {
                light: p.stacks[1].actions[0].when.light.clone(),
                ..Default::default()
            },
        },
    )
    .unwrap();
    assert!(!p.stacks[1].actions[0].when.has_light());
}
