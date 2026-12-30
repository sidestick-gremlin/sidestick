//! LED actions: what each LED shows (DESIGN.md "LED control").

use super::*;
use crate::led::{Color, DeviceLed, LedState};
use crate::times::Period;

const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 255, 0);
const BLUE: Color = Color::rgb(0, 0, 255);

fn led(n: u8) -> DeviceLed {
    DeviceLed {
        device: device(2),
        led: format!("onboard:{n}").parse().unwrap(),
    }
}

fn leds_profile() -> Profile {
    // Button 1: LED 1 red while held (baseline when not), LED 2 blue while held, green when not.
    // Button 2: LED 2 red while held: either holds it, the last held wins.
    // Button 3: LED 3 toggles red.
    crate::config::parse_profile(
        r#"format = 1
[profile]
name = "LEDs"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "red" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "blue", off = "green" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "red" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:3", color = "red" }
toggle = true
"#,
    )
    .unwrap()
}

#[test]
fn leds_follow_their_buttons_and_fall_back_when_released() {
    let p = leds_profile();
    let mut e = Evaluator::default();
    let mut at = |t: u64, b1: bool, b2: bool, b3: bool| {
        e.step(&p, &state(&[b(1, b1), b(2, b2), b(3, b3)]), ms(t))
    };
    let solid = |c| Some(LedState::Solid(c));

    let out = at(0, false, false, false);
    assert_eq!(out.leds[&led(1)], None, "released, no `off`: the baseline");
    assert_eq!(out.leds[&led(2)], solid(GREEN), "its `off` color");
    assert_eq!(out.leds[&led(3)], None);

    let out = at(10, true, false, false);
    assert_eq!(out.leds[&led(1)], solid(RED));
    assert_eq!(out.leds[&led(2)], solid(BLUE));

    let out = at(20, true, true, false);
    assert_eq!(
        out.leds[&led(2)],
        solid(RED),
        "both hold it: the last one wins"
    );

    let out = at(30, false, true, false);
    assert_eq!(
        out.leds[&led(2)],
        solid(RED),
        "held by button 2: button 1's `off` doesn't replace it"
    );

    // A toggle stays on after its release, off on the next press.
    at(40, false, false, true);
    assert_eq!(at(50, false, false, false).leds[&led(3)], solid(RED));
    at(60, false, false, true);
    assert_eq!(at(70, false, false, false).leds[&led(3)], None);
}

#[test]
fn a_brief_dropout_keeps_the_leds_and_a_gone_button_lets_them_fall_back() {
    let p = leds_profile();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, true)]), ms(0));
    // A brief dropout (D15): the LEDs keep what they showed, as the state is kept.
    let out = e.step(&p, &state(&[]), ms(100));
    assert_eq!(out.leds[&led(1)], Some(LedState::Solid(RED)));
    assert_eq!(out.leds[&led(2)], Some(LedState::Solid(BLUE)));
    assert_eq!(out.leds[&led(3)], None);
    // Gone, past the grace: its buttons count as released, so LED 2 shows its `off` color.
    let out = e.step(&p, &state(&[]), ms(100) + GRACE + ms(100));
    assert_eq!(out.leds[&led(1)], None);
    assert_eq!(out.leds[&led(2)], Some(LedState::Solid(GREEN)));
}

#[test]
fn a_blinking_led_is_one_state_the_led_thread_times() {
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Blink"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "red" }
blink_ms = 400
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, true)]), ms(0));
    assert_eq!(
        out.leds[&led(1)],
        Some(LedState::Blink {
            color: RED,
            period: Period::Own(ms(400)),
            between: None
        })
    );
    assert_eq!(e.next_change(ms(0)), None, "no step needed for the blink");
}

#[test]
fn leds_with_nothing_to_fall_back_to_are_warned_about() {
    use crate::bindings::{Bindings, Fingerprint};
    let p = leds_profile();
    let mut bindings = Bindings::default();
    bindings.add(
        "Throttle".into(),
        Fingerprint {
            vid: 0x3344,
            pid: 0x0196,
            name: "VPC VMAX Prime Throttle".into(),
            serial: None,
            interface: None,
            path: None,
            axes: vec![],
            buttons: 0,
            hats: 0,
        },
    );
    // The profile's LEDs are on device 2: give the binding that ID.
    bindings.devices[0].id = device(2);
    let warnings = p.led_warnings(&bindings);
    assert_eq!(warnings.len(), 2, "{warnings:?}");
    assert!(
        warnings[0].contains("LED onboard:1 of Throttle"),
        "{warnings:?}"
    );
    assert!(
        warnings[1].contains("onboard:3"),
        "LED 2 has an `off` color"
    );
    bindings.devices[0].leds.insert(led(1).led, GREEN);
    bindings.devices[0].leds.insert(led(3).led, BLUE);
    assert!(p.led_warnings(&bindings).is_empty());
}

const PURPLE: Color = Color::rgb(128, 0, 255);
const YELLOW: Color = Color::rgb(255, 255, 0);
const WHITE: Color = Color::rgb(255, 255, 255);
const CYAN: Color = Color::rgb(0, 255, 255);

#[test]
fn modes_paint_the_leds_no_live_button_claims() {
    // Button 1 is the gear (LED 2 red held, yellow released), live in every mode. Missile paints the panel purple, LED 2
    // included: the gear keeps its LED. Button 4 has a stack of its own in Missile, without `off`: there its LED shows
    // Missile's paint unless held.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Modes and LEDs"
start_mode = "m1"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3", color = "white" }]

[[mode]]
id = "m1"
name = "Combat"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "green" }]

[[mode]]
id = "m2"
name = "Missile"
parent = "m1"
leds = [
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "purple" },
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "purple" },
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "purple" },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "red", off = "yellow" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { toggle = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "blue", off = "cyan" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
mode = "m2"
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "red" }
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let mut at = |t: u64, b1: bool, b3: bool, b4: bool| {
        e.step(&p, &state(&[b(1, b1), b(3, b3), b(4, b4)]), ms(t))
    };
    let solid = |c| Some(LedState::Solid(c));

    // Combat: its green, the gear's yellow, the profile's white, button 4's cyan.
    let out = at(0, false, false, false);
    assert_eq!(out.leds[&led(1)], solid(GREEN));
    assert_eq!(out.leds[&led(2)], solid(YELLOW));
    assert_eq!(out.leds[&led(3)], solid(WHITE));
    assert_eq!(out.leds[&led(5)], solid(CYAN));

    // Missile on: purple, but not on the gear's LED; the profile's white still shows (inherited).
    at(10, false, true, false);
    let out = at(20, false, false, false);
    assert_eq!(out.leds[&led(1)], solid(PURPLE));
    assert_eq!(out.leds[&led(2)], solid(YELLOW), "the gear keeps its LED");
    assert_eq!(out.leds[&led(3)], solid(WHITE));
    assert_eq!(
        out.leds[&led(5)],
        solid(PURPLE),
        "Missile's own stack, no `off`: the paint"
    );
    // Held buttons show their color in Missile too.
    let out = at(30, true, false, true);
    assert_eq!(out.leds[&led(2)], solid(RED));
    assert_eq!(out.leds[&led(5)], solid(RED), "Missile's own stack");

    // Missile off: Combat's colors are back.
    at(40, false, true, false);
    let out = at(50, false, false, false);
    assert_eq!(out.leds[&led(1)], solid(GREEN));
    assert_eq!(out.leds[&led(5)], solid(CYAN));
}

#[test]
fn an_off_color_counts_only_while_its_stack_is_live() {
    // Button 4's Missile stack has `off = "cyan"`: outside Missile it isn't live, so it paints nothing.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Off only when live"

[[mode]]
id = "m2"
name = "Missile"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
mode = "m2"
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "red", off = "cyan" }
"#,
    )
    .unwrap();
    let out = Evaluator::default().step(&p, &state(&[b(4, false)]), ms(0));
    assert_eq!(out.leds[&led(5)], None, "the baseline, not Missile's `off`");
}

#[test]
fn no_warning_for_an_led_its_mode_paints() {
    // Button 4's stack is in Missile, without `off`, but Missile paints its LED: covered, no G6 warning.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Painted"

[[mode]]
id = "m2"
name = "Missile"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "purple" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { toggle = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
mode = "m2"
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:5", color = "red" }
"#,
    )
    .unwrap();
    assert!(p.led_warnings(&Default::default()).is_empty());
}

#[test]
fn a_gear_toggle_plays_its_sequences_and_a_start_shows_where_off_ends() {
    // The landing gear (DESIGN.md "LED sequences"): button 1 toggles; on: "Gear down" (blink red, then
    // green), off: "Gear up" (blink red, then off).
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Gear"

[[led_sequence]]
name = "Gear down"
steps = [{ color = "red", blink_ms = 300, ms = 4000 }, { color = "green" }]

[[led_sequence]]
name = "Gear up"
steps = [{ color = "red", blink_ms = 300, ms = 4000 }, { color = "off" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", sequence = "Gear down", off_sequence = "Gear up" }
toggle = true
"#,
    )
    .unwrap();
    let name = |state: &Option<LedState>| match state {
        Some(LedState::Sequence(s)) => s.name.clone(),
        other => format!("{other:?}"),
    };
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, false)]), ms(0));
    assert_eq!(
        out.leds[&led(1)],
        Some(LedState::Solid(Color::OFF)),
        "never pressed: Gear up's last step, not the sequence"
    );
    e.step(&p, &state(&[b(1, true)]), ms(10));
    let out = e.step(&p, &state(&[b(1, false)]), ms(20));
    assert_eq!(name(&out.leds[&led(1)]), "Gear down");
    e.step(&p, &state(&[b(1, true)]), ms(30));
    let out = e.step(&p, &state(&[b(1, false)]), ms(40));
    assert_eq!(name(&out.leds[&led(1)]), "Gear up", "now it plays");
}

#[test]
fn a_sequence_doesnt_play_again_after_a_brief_dropout() {
    // A VPC save of the stick: the gear's LED on the throttle shows the same state all along, so the LED
    // thread doesn't start the sequence again.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Gear"

[[led_sequence]]
name = "Gear down"
steps = [{ color = "red", blink_ms = 300, ms = 3000 }, { color = "green" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", sequence = "Gear down", off = "off" }
toggle = true
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    e.step(&p, &state(&[b(1, true)]), ms(10));
    let before = e.step(&p, &state(&[b(1, false)]), ms(20)).leds[&led(1)].clone();
    assert!(matches!(before, Some(LedState::Sequence(_))));
    let during = e.step(&p, &state(&[]), ms(500)).leds[&led(1)].clone();
    assert_eq!(during, before, "kept while the stick is away");
    let after = e.step(&p, &state(&[b(1, false)]), ms(900)).leds[&led(1)].clone();
    assert_eq!(after, before, "back: the same state, nothing to replay");
}

/// Groups (DESIGN.md "The LED canvas", point 5; EDGE_CASES G7): a group sets each of its LEDs, an LED's own
/// setting beats its group's in a mode's colors; between actions a pressed one first, then own beats group.
fn groups_profile() -> Profile {
    // Group "Panel": LEDs 1, 2, 3. Button 1: the group red while held. Button 2: LED 2 blue while held, green
    // when not (its own action: released, it beats the group only while the group isn't held). Default paints the group white and
    // LED 3 cyan; Combat (toggled by button 3) paints the group purple only.
    crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Groups"
leds = [
  { device = "00000000-0000-0000-0000-000000000002", group = "g1", color = "white" },
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:3", color = "cyan" },
]

[[mode]]
id = "m2"
name = "Combat"
leds = [{ device = "00000000-0000-0000-0000-000000000002", group = "g1", color = "purple" }]

[[led_group]]
id = "g1"
name = "Panel"
device = "00000000-0000-0000-0000-000000000002"
leds = ["onboard:1", "onboard:2", "onboard:3"]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", group = "g1", color = "red" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "blue", off = "green" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { toggle = "m2" }
"#,
    )
    .unwrap()
}

#[test]
fn pressed_first_then_an_leds_own_setting_beats_its_groups() {
    let p = groups_profile();
    let mut e = Evaluator::default();
    let mut at = |t: u64, b1: bool, b2: bool, b3: bool| {
        e.step(&p, &state(&[b(1, b1), b(2, b2), b(3, b3)]), ms(t))
    };
    let solid = |c| Some(LedState::Solid(c));
    let white = Color::rgb(255, 255, 255);
    let cyan = Color::rgb(0, 255, 255);
    let purple = Color::rgb(128, 0, 255);

    let out = at(0, false, false, false);
    assert_eq!(out.leds[&led(1)], solid(white), "the group's color");
    assert_eq!(out.leds[&led(2)], solid(GREEN), "its own action's `off`");
    assert_eq!(out.leds[&led(3)], solid(cyan), "its own color in Default");

    let out = at(10, true, false, false);
    assert_eq!(out.leds[&led(1)], solid(RED), "the group's action");
    assert_eq!(
        out.leds[&led(3)],
        solid(RED),
        "an action over a mode's color"
    );
    assert_eq!(
        out.leds[&led(2)],
        solid(RED),
        "the group held beats its own action released (G7: pressed first)"
    );

    let out = at(20, true, true, false);
    assert_eq!(out.leds[&led(2)], solid(BLUE));
    assert_eq!(out.leds[&led(1)], solid(RED));

    // Combat paints the group: the first mode in the order that sets an LED wins, its group or itself.
    at(30, false, false, true);
    let out = at(40, false, false, false);
    assert_eq!(out.leds[&led(1)], solid(purple));
    assert_eq!(
        out.leds[&led(3)],
        solid(purple),
        "Combat sets it (through its group): Default's own cyan is under it"
    );
    assert_eq!(
        out.leds[&led(2)],
        solid(GREEN),
        "a live button keeps its LED"
    );
}

#[test]
fn a_profile_with_zones_paints_the_new_modes_colors() {
    // With a zone, the zones worked out the stacks in charge after a mode change and the modes' colors stayed as they
    // were at the start.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Zones and LED modes"
start_mode = "m2"

[[mode]]
id = "m2"
name = "Flight"

[[mode]]
id = "m1"
name = "Combat"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "green" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
zone = { id = "z5", name = "Low", in = [0, 10] }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { hard = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
switch = { hard = "m2" }
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let mut at =
        |t: u64, b1: bool, b2: bool| e.step(&p, &state(&[x(0.5), b(1, b1), b(2, b2)]), ms(t));
    assert_eq!(
        at(0, false, false).leds[&led(1)],
        None,
        "Flight paints nothing"
    );
    at(10, true, false);
    let out = at(20, false, false);
    assert_eq!(
        out.leds[&led(1)],
        Some(LedState::Solid(GREEN)),
        "Combat's green"
    );
    at(30, false, true);
    assert_eq!(at(40, false, false).leds[&led(1)], None, "back to Flight");
}

/// DESIGN.md "The LED canvas", point 14: an LED action takes a list of LEDs and groups, on several
/// devices; one look and one `off` for the list, the ranks per LED (G7), one clock for the list (G14).
fn list_profile() -> Profile {
    // Group "Panel": LEDs 1, 2 of device 2. Button 1: the list [group Panel, device 3's LED 1, device 2's LED 2]
    // blinking red (200 ms), blue when not. Button 2: LED 2 white while held.
    crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Lists"

[[led_group]]
id = "g1"
name = "Panel"
device = "00000000-0000-0000-0000-000000000002"
leds = ["onboard:1", "onboard:2"]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { targets = [
  { device = "00000000-0000-0000-0000-000000000002", group = "g1" },
  { device = "00000000-0000-0000-0000-000000000003", led = "onboard:1" },
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2" },
], color = "red", off = "blue" }
blink_ms = 200

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "white" }
"#,
    )
    .unwrap()
}

fn other_device_led() -> DeviceLed {
    DeviceLed {
        device: device(3),
        led: "onboard:1".parse().unwrap(),
    }
}

#[test]
fn an_led_action_sets_every_led_of_its_list_on_several_devices() {
    let p = list_profile();
    let mut e = Evaluator::default();
    let blink = LedState::Blink {
        color: RED,
        period: Period::Own(Duration::from_millis(200)),
        between: None,
    };

    let out = e.step(&p, &state(&[b(1, false), b(2, false)]), ms(0));
    for l in [led(1), led(2), other_device_led()] {
        assert_eq!(
            out.leds[&l],
            Some(LedState::Solid(BLUE)),
            "the list's `off`"
        );
    }
    let out = e.step(&p, &state(&[b(1, true), b(2, false)]), ms(10));
    for l in [led(1), led(2), other_device_led()] {
        assert_eq!(out.leds[&l], Some(blink.clone()), "one look for the list");
        assert_eq!(out.led_start(l).unwrap(), ms(10), "one clock");
    }
}

#[test]
fn an_led_covered_for_a_while_rejoins_its_list_in_step() {
    let p = list_profile();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, true), b(2, false)]), ms(0));
    // LED 2's own action pressed beats the list (the list sets LED 2 on its own too: own held, the same rank, the
    // last wins, and button 2's stack comes after).
    let out = e.step(&p, &state(&[b(1, true), b(2, true)]), ms(150));
    assert_eq!(
        out.leds[&led(2)],
        Some(LedState::Solid(Color::rgb(255, 255, 255)))
    );
    assert_eq!(out.led_start(led(2)).unwrap(), ms(150));
    // Back to the list: counted from when the list's look started, as LED 1 (G14).
    let out = e.step(&p, &state(&[b(1, true), b(2, false)]), ms(370));
    assert_eq!(out.led_start(led(2)).unwrap(), ms(0));
    assert_eq!(out.led_start(led(1)).unwrap(), ms(0));
    // Released: the list's `off` is a new look, its own start.
    let out = e.step(&p, &state(&[b(1, false), b(2, false)]), ms(400));
    assert_eq!(out.led_start(other_device_led()).unwrap(), ms(400));
}

#[test]
fn a_mode_color_has_no_start_of_its_own() {
    let p = groups_profile();
    let out =
        Evaluator::default().step(&p, &state(&[b(1, false), b(2, false), b(3, false)]), ms(0));
    assert!(out.leds[&led(1)].is_some(), "Default paints it");
    assert!(
        out.led_start(led(1)).is_none(),
        "the LED thread counts it from its change"
    );
}

#[test]
fn a_group_missing_from_a_list_leaves_the_rest_lit() {
    // G15: the list names a device group this PC doesn't have (g9) and an LED: the LED still lights.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "G15"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { targets = [
  { device = "00000000-0000-0000-0000-000000000002", group = "g9" },
  { device = "00000000-0000-0000-0000-000000000002", led = "onboard:4" },
], color = "red" }
"#,
    )
    .unwrap();
    let out = Evaluator::default().step(&p, &state(&[b(1, true)]), ms(0));
    assert_eq!(out.leds[&led(4)], Some(LedState::Solid(RED)));
    let found = crate::go::gone_groups(&p, &[device(2)]);
    assert_eq!(
        found.stacks.len(),
        1,
        "the finding names the action's place (G11)"
    );
}

/// DESIGN.md "The LED canvas", point 16: an LED action is a small macro for LEDs, lines with
/// their own targets, waits, and a toggle's "Press again" list.
fn steps_profile(toggle: bool) -> Profile {
    // Group Weapons: LEDs 1, 2. Gear: LED 3; Fire: LED 1 (in Weapons). Button 1: Weapons red, Fire white, Gear red;
    // wait 1 s; the same again and LED 4 yellow; wait 3 s; Gear green, Weapons green, Fire white, LED 4 yellow. Every
    // line lasts until the next wait: what should last is written again after each wait, and the
    // same look back to back is one (Weapons red 4 s, Fire white all along). With the toggle, "Press again": Gear
    // blinking red, wait 4 s, Gear off. The default mode paints LED 4 blue.
    let again = if toggle {
        r#"toggle = true
leds_off = [
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }], color = "red", blink = "fast" },
  { wait_ms = 4000 },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }], color = "off" },
]"#
    } else {
        ""
    };
    crate::config::parse_profile(&format!(
        r#"format = 1
[profile]
name = "Steps"
leds = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:4", color = "blue" }}]

[[led_group]]
id = "g1"
name = "Weapons"
device = "00000000-0000-0000-0000-000000000002"
leds = ["onboard:1", "onboard:2"]

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 1 }}
[[stack.action]]
leds = [
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", group = "g1" }}], color = "red" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }}], color = "white" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }}], color = "red" }},
  {{ wait_ms = 1000 }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", group = "g1" }}], color = "red" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }}], color = "white" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }}], color = "red" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:4" }}], color = "yellow" }},
  {{ wait_ms = 3000 }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }}], color = "green" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", group = "g1" }}], color = "green" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }}], color = "white" }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:4" }}], color = "yellow" }},
]
{again}
"#
    ))
    .unwrap()
}

#[test]
fn an_led_actions_lines_play_per_led() {
    let p = steps_profile(false);
    let mut e = Evaluator::default();
    let white = Color::rgb(255, 255, 255);
    let blue = Color::rgb(0, 0, 255);
    let solid = |c| Some(LedState::Solid(c));
    // Released first: a press found held at the start would show the list's end (DESIGN.md point 16).
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let out = e.step(&p, &state(&[b(1, true)]), ms(100));
    assert_eq!(
        out.leds[&led(1)],
        solid(white),
        "Fire's own line beats Weapons'"
    );
    let Some(LedState::Sequence(weapons)) = &out.leds[&led(2)] else {
        panic!("Weapons' other LED: red, then green");
    };
    assert_eq!(
        weapons
            .steps
            .iter()
            .map(|s| (s.show.clone(), s.length))
            .collect::<Vec<_>>(),
        [
            (LedState::Solid(RED), Some(Duration::from_secs(4))),
            (LedState::Solid(GREEN), None)
        ]
    );
    let Some(LedState::Sequence(gear)) = &out.leds[&led(3)] else {
        panic!("the gear: a sequence");
    };
    assert_eq!(gear.steps.len(), 2);
    assert_eq!(gear.steps[0].length, Some(Duration::from_secs(4)));
    assert_eq!(gear.steps[1].show, LedState::Solid(GREEN));
    assert_eq!(out.led_start(led(3)), Some(ms(100)), "from the press");
    // LED 4, named after the wait: what's under until then, and the engine wakes for it.
    assert_eq!(out.leds[&led(4)], solid(blue), "the mode's color");
    assert_eq!(e.next_change(ms(100)), Some(ms(1100)));
    let out = e.step(&p, &state(&[b(1, true)]), ms(1100));
    assert_eq!(out.leds[&led(4)], solid(Color::rgb(255, 255, 0)));
    assert_eq!(out.led_start(led(4)), Some(ms(1100)));
    assert_eq!(
        out.leds[&led(1)],
        solid(white),
        "still white: its own line, for the whole action"
    );
    // Released: what's under.
    let out = e.step(&p, &state(&[b(1, false)]), ms(1200));
    assert_eq!(out.leds[&led(3)], None);
    assert_eq!(out.leds[&led(4)], solid(blue));
}

#[test]
fn a_toggles_press_again_list_plays_on_the_second_press() {
    let p = steps_profile(true);
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, false)]), ms(0));
    assert_eq!(
        out.leds[&led(3)],
        Some(LedState::Solid(Color::OFF)),
        "before the first press: Press again's last line (a start doesn't play \"gear going up\")"
    );
    e.step(&p, &state(&[b(1, true)]), ms(10));
    let out = e.step(&p, &state(&[b(1, false)]), ms(20));
    assert!(
        matches!(&out.leds[&led(3)], Some(LedState::Sequence(s)) if s.steps[1].show == LedState::Solid(GREEN)),
        "toggled on: the first list, after the release too"
    );
    e.step(&p, &state(&[b(1, true)]), ms(5000));
    let out = e.step(&p, &state(&[b(1, false)]), ms(5010));
    let Some(LedState::Sequence(up)) = &out.leds[&led(3)] else {
        panic!("Press again: blink red 4 s, then off");
    };
    assert_eq!(up.steps[1].show, LedState::Solid(Color::OFF));
    assert_eq!(
        out.led_start(led(3)),
        Some(ms(5000)),
        "from the second press"
    );
    assert_eq!(
        out.leds[&led(1)],
        None,
        "Fire isn't in Press again's list: what's under"
    );
}

#[test]
fn a_blinks_second_half_is_what_is_under() {
    // Default paints LED 1 blue. Button 1: LED 1 blinking white (no second-half color). Button 2: group Panel
    // (LEDs 1, 2) red.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Under"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "blue" }]

[[led_group]]
id = "g1"
name = "Panel"
device = "00000000-0000-0000-0000-000000000002"
leds = ["onboard:1", "onboard:2"]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
leds = [{ targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "white", blink = "fast" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", group = "g1", color = "red" }
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, true), b(2, false)]), ms(0));
    assert_eq!(out.led_under, [(led(1), BLUE)], "the mode's color");
    let out = e.step(&p, &state(&[b(1, true), b(2, true)]), ms(10));
    assert_eq!(
        out.led_under,
        [(led(1), RED)],
        "a weaker action over the mode"
    );
    let out = e.step(&p, &state(&[b(1, false), b(2, true)]), ms(20));
    assert!(out.led_under.is_empty(), "nothing blinks");
}

#[test]
fn what_is_under_a_blink_is_the_weaker_looks_color_now_not_its_first() {
    // A throttle's two zones on one LED: button 1 plays red blinking, then green, and keeps it; button 2 then blinks
    // white with no second-half color. Its dark half showed red for good (button 1's first step), not the green button 1
    // shows now.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Under now"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
on_press = true
leds = [
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "red", blink = "fast" },
  { wait_ms = 1000 },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "green" },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
leds = [{ targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "white", blink = "fast" }]
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false), b(2, false)]), ms(0));
    e.step(&p, &state(&[b(1, true), b(2, false)]), ms(100));
    let out = e.step(&p, &state(&[b(1, false), b(2, true)]), ms(300));
    assert_eq!(
        out.led_under,
        [(led(1), RED)],
        "button 1 still blinking red"
    );
    let out = e.step(&p, &state(&[b(1, false), b(2, true)]), ms(2000));
    assert_eq!(out.led_under, [(led(1), GREEN)], "button 1 shows green now");
}

#[test]
fn on_each_press_the_list_plays_to_its_end_and_stays_until_the_next_press() {
    // Without "Press again", a press plays the list, not only while held.
    let text = crate::config::write_profile(&steps_profile(false)).replace(
        "[[stack.action]]\nleds",
        "[[stack.action]]\non_press = true\nleds",
    );
    let p = crate::config::parse_profile(&text).unwrap();
    assert!(
        crate::config::write_profile(&p).contains("on_press = true"),
        "written back"
    );
    let mut e = Evaluator::default();
    assert_eq!(
        e.step(&p, &state(&[b(1, false)]), ms(0)).leds.get(&led(3)),
        Some(&None),
        "nothing before the first press"
    );
    e.step(&p, &state(&[b(1, true)]), ms(100));
    let out = e.step(&p, &state(&[b(1, false)]), ms(200));
    assert!(
        matches!(out.leds[&led(3)], Some(LedState::Sequence(_))),
        "released: still playing"
    );
    assert_eq!(out.led_start(led(3)), Some(ms(100)));
    let out = e.step(&p, &state(&[b(1, false)]), ms(9000));
    assert!(out.leds[&led(3)].is_some(), "its last look stays");
    // The next press plays it again from the start.
    let out = e.step(&p, &state(&[b(1, true)]), ms(9100));
    assert_eq!(out.led_start(led(3)), Some(ms(9100)));
}

#[test]
fn on_each_press_in_a_mode_left_and_entered_again_shows_its_last_look_without_a_replay() {
    // Button 1's "On each press" list lives in Missile only. Played to its end there, then Missile left and entered
    // again: green all along, never red again.
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "On each press over modes"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"
leds = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3", color = "blue" }]

[[mode]]
id = "m2"
name = "Missile"
parent = "m1"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { toggle = "m2" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
mode = "m2"
[[stack.action]]
on_press = true
leds = [
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }], color = "red" },
  { wait_ms = 1000 },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }], color = "green" },
]
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let mut at = |t: u64, b1: bool, b3: bool| e.step(&p, &state(&[b(1, b1), b(3, b3)]), ms(t));
    let solid = |c| Some(LedState::Solid(c));
    assert_eq!(at(0, false, false).leds[&led(3)], solid(BLUE), "Combat");
    // Missile on, button 1 pressed: its sequence (red, then green after 1 s), timed from the press by the LED thread.
    at(10, false, true);
    at(20, false, false);
    at(100, true, false);
    let played = at(1500, false, false);
    assert!(matches!(played.leds[&led(3)], Some(LedState::Sequence(_))));
    assert_eq!(played.led_start(led(3)), Some(ms(100)));
    // Missile left: its last look stays for good, Combat's blue doesn't show (DESIGN.md).
    at(2000, false, true);
    let left = at(2010, false, false);
    assert_eq!(
        left.leds[&led(3)],
        played.leds[&led(3)],
        "not Combat's blue"
    );
    assert_eq!(left.led_start(led(3)), Some(ms(100)));
    // Missile again: the same sequence from the same press, so past its end (green) at once; not started over.
    at(3000, false, true);
    let out = at(3010, false, false);
    assert_eq!(out.leds[&led(3)], played.leds[&led(3)]);
    assert_eq!(out.led_start(led(3)), Some(ms(100)), "no replay");
}

#[test]
fn a_press_held_at_the_start_shows_its_lists_end_and_the_next_press_plays_it() {
    // DESIGN.md point 16, "An input already pressed at a start": the gear lever already down at
    // Switch on shows green at once, no "blink red 4 s" first. "While held".
    let p = steps_profile(false);
    let mut e = Evaluator::default();
    let solid = |c| Some(LedState::Solid(c));
    let out = e.step(&p, &state(&[b(1, true)]), ms(0));
    assert_eq!(
        out.leds[&led(3)],
        solid(GREEN),
        "the gear: its last look, no blink"
    );
    assert_eq!(out.leds[&led(2)], solid(GREEN), "Weapons too");
    assert_eq!(
        out.leds[&led(4)],
        solid(Color::rgb(255, 255, 0)),
        "an LED named after a wait: at once too"
    );
    assert_eq!(e.next_change(ms(0)), None, "nothing to wake for");
    // Still held later: still the end, never replayed.
    let out = e.step(&p, &state(&[b(1, true)]), ms(2000));
    assert_eq!(out.leds[&led(3)], solid(GREEN));
    // Released, then a real press: the whole list.
    e.step(&p, &state(&[b(1, false)]), ms(3000));
    let out = e.step(&p, &state(&[b(1, true)]), ms(3100));
    assert!(
        matches!(out.leds[&led(3)], Some(LedState::Sequence(_))),
        "played in full"
    );
    assert_eq!(out.led_start(led(3)), Some(ms(3100)));
}

#[test]
fn on_each_press_held_at_the_start_latches_on_its_end() {
    // Today nothing showed until a real press: now the gear lever already down shows green, kept after the release
    // as "On each press" does, and the next press plays the list.
    let text = crate::config::write_profile(&steps_profile(false)).replace(
        "[[stack.action]]\nleds",
        "[[stack.action]]\non_press = true\nleds",
    );
    let p = crate::config::parse_profile(&text).unwrap();
    let mut e = Evaluator::default();
    let solid = |c| Some(LedState::Solid(c));
    assert_eq!(
        e.step(&p, &state(&[b(1, true)]), ms(0)).leds[&led(3)],
        solid(GREEN)
    );
    assert_eq!(
        e.step(&p, &state(&[b(1, false)]), ms(500)).leds[&led(3)],
        solid(GREEN),
        "released: its last look stays"
    );
    let out = e.step(&p, &state(&[b(1, true)]), ms(1000));
    assert!(matches!(out.leds[&led(3)], Some(LedState::Sequence(_))));
    assert_eq!(
        out.led_start(led(3)),
        Some(ms(1000)),
        "the next press plays it"
    );
}

#[test]
fn a_toggle_held_at_the_start_isnt_counted_as_its_vjoy_toggle_isnt() {
    // A toggle follows its vJoy toggle on the same button: a start isn't a press for it, so "Press again"'s end
    // shows (the gear up, off); the first real press is "Press".
    let p = steps_profile(true);
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, true)]), ms(0));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(Color::OFF)));
    e.step(&p, &state(&[b(1, false)]), ms(100));
    let out = e.step(&p, &state(&[b(1, true)]), ms(200));
    assert!(
        matches!(&out.leds[&led(3)], Some(LedState::Sequence(s)) if s.steps[1].show == LedState::Solid(GREEN)),
        "the first real press: Press"
    );
}

#[test]
fn a_profile_switch_is_a_start_too() {
    // The game in front switches the profile while the lever is down: its end, no replay.
    let p = steps_profile(false);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    e.step(&p, &state(&[b(1, true)]), ms(100));
    e.new_profile();
    let out = e.step(&p, &state(&[b(1, true)]), ms(6000));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(GREEN)));
}

#[test]
fn a_toggle_on_its_device_back_while_held_is_unchanged() {
    // A toggle doesn't count a start (DESIGN.md point 16), so an on toggle whose device comes back with its button held
    // keeps playing its "Press" list, not cut to its end (a gear blink cut short). Today a return within the grace (D15)
    // isn't a start, and one after it resets the toggle: a guard for later.
    let p = steps_profile(true);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let out = e.step(&p, &state(&[b(1, true)]), ms(100));
    assert!(
        matches!(out.leds[&led(3)], Some(LedState::Sequence(_))),
        "on: Press plays"
    );
    // The device goes, and comes back with the button held, mid-blink.
    e.step(&p, &state(&[]), ms(200));
    let out = e.step(&p, &state(&[b(1, true)]), ms(1000));
    assert!(
        matches!(&out.leds[&led(3)], Some(LedState::Sequence(s)) if s.steps[1].show == LedState::Solid(GREEN)),
        "still its Press list, not its end: {:?}",
        out.leds[&led(3)]
    );
}

#[test]
fn a_device_back_after_it_was_gone_is_a_start_too() {
    // Its inputs come back pressed: not a press (D17), so the lever down shows its end.
    let p = steps_profile(false);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    e.step(&p, &state(&[]), ms(100));
    e.step(&p, &state(&[]), ms(10_000));
    let out = e.step(&p, &state(&[b(1, true)]), ms(12_000));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(GREEN)));
}

/// LEDs 3 and 4 blue (the profile's), button 1's LED action from `lines` (each a TOML inline table, LED n as
/// `L(n)`).
fn blink_profile(lines: &[&str]) -> Profile {
    let dev = "00000000-0000-0000-0000-000000000002";
    let lines: Vec<String> = (lines.iter())
        .map(|l| {
            let mut l = l.to_string();
            for n in 3..=4 {
                l = l.replace(
                    &format!("L({n})"),
                    &format!("{{ device = \"{dev}\", led = \"onboard:{n}\" }}"),
                );
            }
            format!("  {l},\n")
        })
        .collect();
    crate::config::parse_profile(&format!(
        "format = 1\n[profile]\nname = \"Blink\"\nleds = [\n  {{ device = \"{dev}\", led = \"onboard:3\", color = \"blue\" }},\n  \
         {{ device = \"{dev}\", led = \"onboard:4\", color = \"blue\" }},\n]\n\n[[stack]]\n\
         from = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n[[stack.action]]\nleds = [\n{}]\n",
        lines.concat()
    ))
    .unwrap()
}

fn blinking(show: &Option<LedState>) -> bool {
    matches!(show, Some(LedState::Blink { color, .. }) if *color == RED)
}

#[test]
fn a_blink_ends_with_the_wait_after_it_then_what_is_under_shows() {
    // "Gear + Light: blink red; wait 4 s; Gear green": the light must not blink forever.
    let p = blink_profile(&[
        r#"{ targets = [L(3), L(4)], color = "red", blink = "fast" }"#,
        "{ wait_ms = 4000 }",
        r#"{ targets = [L(3)], color = "green" }"#,
    ]);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let out = e.step(&p, &state(&[b(1, true)]), ms(100));
    // The gear: blink then green, one sequence (the green line at the wait's end takes over).
    assert!(
        matches!(&out.leds[&led(3)], Some(LedState::Sequence(s)) if blinking(&Some(s.steps[0].show.clone()))
            && s.steps[0].length == Some(Duration::from_secs(4))),
        "{:?}",
        out.leds[&led(3)]
    );
    assert!(blinking(&out.leds[&led(4)]), "{:?}", out.leds[&led(4)]);
    assert_eq!(
        e.next_change(ms(100)),
        Some(ms(4100)),
        "woken at the wait's end"
    );
    let out = e.step(&p, &state(&[b(1, true)]), ms(4100));
    assert_eq!(
        out.led_start(led(3)),
        Some(ms(100)),
        "the gear: its sequence plays on into green"
    );
    assert_eq!(
        out.leds[&led(4)],
        Some(LedState::Solid(BLUE)),
        "the light: what's under, the profile's color"
    );
}

#[test]
fn a_blink_with_no_wait_after_it_keeps_blinking() {
    let p = blink_profile(&[r#"{ targets = [L(3)], color = "red", blink = "fast" }"#]);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    e.step(&p, &state(&[b(1, true)]), ms(100));
    let out = e.step(&p, &state(&[b(1, true)]), ms(60_000));
    assert!(blinking(&out.leds[&led(3)]), "{:?}", out.leds[&led(3)]);
}

#[test]
fn after_a_blinks_end_a_later_line_shows_in_its_time() {
    // Blink, wait 1 s (its end), wait 2 s, green: under from 1 s to 3 s, then green.
    let p = blink_profile(&[
        r#"{ targets = [L(3)], color = "red", blink = "fast" }"#,
        "{ wait_ms = 1000 }",
        "{ wait_ms = 2000 }",
        r#"{ targets = [L(3)], color = "green" }"#,
    ]);
    let mut e = Evaluator::default();
    e.step(&p, &state(&[b(1, false)]), ms(0));
    let out = e.step(&p, &state(&[b(1, true)]), ms(0));
    assert!(blinking(&out.leds[&led(3)]));
    let out = e.step(&p, &state(&[b(1, true)]), ms(1500));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(BLUE)));
    let out = e.step(&p, &state(&[b(1, true)]), ms(3000));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(GREEN)));
}

#[test]
fn held_at_the_start_a_blink_that_ends_shows_what_is_under() {
    // A start shows the list's end at once (point 16): a blink over by then is not shown.
    let p = blink_profile(&[
        r#"{ targets = [L(3), L(4)], color = "red", blink = "fast" }"#,
        "{ wait_ms = 4000 }",
        r#"{ targets = [L(3)], color = "green" }"#,
    ]);
    let mut e = Evaluator::default();
    let out = e.step(&p, &state(&[b(1, true)]), ms(0));
    assert_eq!(out.leds[&led(3)], Some(LedState::Solid(GREEN)));
    assert_eq!(out.leds[&led(4)], Some(LedState::Solid(BLUE)));
}

/// Button 1's LED action lives in Missile only (`on_press`: "On each press", else "While held"): red, wait 1 s, green.
/// Button 3 toggles Missile; Combat paints LED 3 blue.
fn missile_profile(on_press: bool) -> Profile {
    crate::config::parse_profile(&format!(
        r#"format = 1
[profile]
name = "Mode entered while held"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Combat"
leds = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3", color = "blue" }}]

[[mode]]
id = "m2"
name = "Missile"
parent = "m1"

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 3 }}
[[stack.action]]
switch = {{ toggle = "m2" }}

[[stack]]
from = {{ device = "00000000-0000-0000-0000-000000000001", button = 1 }}
mode = "m2"
[[stack.action]]
on_press = {on_press}
leds = [
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }}], color = "red" }},
  {{ wait_ms = 1000 }},
  {{ targets = [{{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:3" }}], color = "green" }},
]
"#
    ))
    .unwrap()
}

#[test]
fn a_mode_entered_while_the_input_is_held_shows_its_lists_end_at_once() {
    // A Master Arm LED stayed dark while its switch was on; playing the list would replay a
    // press at each mode change. A start: the list's end at once (DESIGN.md "An input already pressed at a start").
    for on_press in [false, true] {
        let p = missile_profile(on_press);
        let mut e = Evaluator::default();
        let mut at = |t: u64, b1: bool, b3: bool| e.step(&p, &state(&[b(1, b1), b(3, b3)]), ms(t));
        let solid = |c| Some(LedState::Solid(c));
        assert_eq!(at(0, false, false).leds[&led(3)], solid(BLUE), "Combat");
        // The switch on in Combat (nothing there for button 1), then Missile entered.
        at(100, true, false);
        at(200, true, true);
        let out = at(210, true, false);
        assert_eq!(
            out.leds[&led(3)],
            solid(GREEN),
            "on_press {on_press}: its end at once, no red first"
        );
        // Released, then a real press: the whole list.
        at(300, false, false);
        let out = at(400, true, false);
        assert!(
            matches!(out.leds[&led(3)], Some(LedState::Sequence(_))),
            "on_press {on_press}: played in full"
        );
        assert_eq!(out.led_start(led(3)), Some(ms(400)));
    }
}

/// The game beats a press (G7): a state that's on, a zone its value is in. Through a group too; once off, its `off` gives way to
/// any press.
#[test]
fn what_the_game_says_beats_a_press() {
    use crate::game::GameInput;
    let on_stick = |button: u16, led: &str, color: &str| {
        format!(
            "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = {button} }}\n[[stack.action]]\n\
             to = {{ device = \"00000000-0000-0000-0000-000000000002\", led = \"{led}\", color = \"{color}\" }}\n"
        )
    };
    // The game's first in the file, so the order alone would let the press win.
    let p = crate::config::parse_profile(
        &(r#"format = 1
[profile]
name = "Gear"
[[game]]
name = "fake"
[[led_group]]
id = "g1"
name = "Gear"
device = "00000000-0000-0000-0000-000000000002"
leds = ["onboard:1"]
[[stack]]
from = { game = "fake", state = "gear", is = "down" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", group = "g1", color = "green", off = "red" }
[[stack]]
from = { game = "fake", value = "fuel" }
[[stack.action]]
zone = { id = "z2", name = "Low", in = [0, 20], range = "one-sided" }
[[stack]]
from = { zone = "z2" }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:2", color = "red" }
"#
        .to_string()
            + &on_stick(1, "onboard:1", "blue")
            + &on_stick(2, "onboard:2", "blue")),
    )
    .unwrap();
    let fake = p.games.iter().find(|g| g.signature == "fake").unwrap();
    let gear = GameInput::State {
        state: "gear",
        is: "down",
    };
    let gear = fake.input_of(&gear).unwrap();
    let fuel = p.stacks[1].input;
    let mut e = Evaluator::default();
    let mut at = |t: u64, down: bool, low: bool, pressed: bool| {
        let mut s = state(&[b(1, pressed), b(2, pressed)]);
        s.insert(gear, InputValue::Button(down));
        s.insert(fuel, InputValue::Axis(if low { -1.0 } else { 1.0 }));
        let out = e.step(&p, &s, ms(t));
        [1, 2].map(|n| out.leds[&led(n)].clone())
    };
    let solid = |c| Some(LedState::Solid(c));
    assert_eq!(at(0, true, true, true), [solid(GREEN), solid(RED)]);
    assert_eq!(at(10, false, false, true), [solid(BLUE), solid(BLUE)]);
    assert_eq!(at(20, false, false, false), [solid(RED), None]);
}

/// Only while the game says it (G7): a look "On each press" kept once the game's input is off is a press's, so any press
/// shows over it, and the game's other state beats it whatever the order in the file.
#[test]
fn a_look_kept_after_the_games_state_gives_way_to_a_press() {
    use crate::game::GameInput;
    let gear_led = |is: &str, color: &str| {
        format!(
            "[[stack]]\nfrom = {{ game = \"fake\", state = \"gear\", is = \"{is}\" }}\n[[stack.action]]\non_press = true\n\
             to = {{ device = \"00000000-0000-0000-0000-000000000002\", led = \"onboard:1\", color = \"{color}\" }}\n"
        )
    };
    let button = r#"[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000002", led = "onboard:1", color = "blue" }
"#;
    let head = "format = 1\n[profile]\nname = \"Gear\"\n[[game]]\nname = \"fake\"\n";
    let p = crate::config::parse_profile(
        &(head.to_string() + &gear_led("down", "green") + &gear_led("up", "red") + button),
    )
    .unwrap();
    let fake = p.games.iter().find(|g| g.signature == "fake").unwrap();
    let is = |is| (fake.input_of(&GameInput::State { state: "gear", is })).unwrap();
    let (down, up) = (is("down"), is("up"));
    let mut e = Evaluator::default();
    // `gear`: down, up, or neither (moving); None: the game's device briefly away.
    let mut at = |t: u64, gear: Option<(bool, bool)>, pressed: bool| {
        let mut s = state(&[b(1, pressed)]);
        if let Some((d, u)) = gear {
            s.insert(down, InputValue::Button(d));
            s.insert(up, InputValue::Button(u));
        }
        e.step(&p, &s, ms(t)).leds[&led(1)].clone()
    };
    let solid = |c| Some(LedState::Solid(c));
    let (is_down, is_up, moving) = (
        Some((true, false)),
        Some((false, true)),
        Some((false, false)),
    );
    assert_eq!(at(0, moving, false), None);
    assert_eq!(
        at(10, is_down, true),
        solid(GREEN),
        "the game beats the press"
    );
    assert_eq!(
        at(20, None, true),
        solid(GREEN),
        "and briefly away, as it was"
    );
    assert_eq!(at(30, is_down, true), solid(GREEN));
    assert_eq!(
        at(40, moving, true),
        solid(BLUE),
        "the state off: the press shows"
    );
    assert_eq!(at(50, None, true), solid(BLUE), "briefly away too");
    assert_eq!(
        at(60, moving, false),
        solid(GREEN),
        "let go: the kept look again"
    );
    assert_eq!(at(70, is_up, true), solid(RED));
    assert_eq!(at(80, moving, false), solid(RED));
    assert_eq!(
        at(90, is_down, false),
        solid(GREEN),
        "what the game says now, not the last in the file"
    );
}
