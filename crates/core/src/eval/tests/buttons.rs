//! Button setup (inverted, pulse), short / long press, toggle; keyboard and mouse.

use super::*;

use crate::button::{ButtonSetup, Pulse, PulseOn};

/// Device 1 button 1 → vJoy 1 button 1, with this setup.
fn setup_profile(setup: ButtonSetup) -> Profile {
    let mut stack = button_stack(1, 1, vbutton(1, 1));
    stack.actions[0].kind = ActionKind::Button {
        setup,
        target: vbutton(1, 1),
    };
    profile(vec![stack])
}

fn pulse(on: PulseOn) -> ButtonSetup {
    ButtonSetup {
        invert: false,
        toggle: false,
        pulse: Some(Pulse { on, length: None }),
    }
}

/// vJoy 1 button 1 after a step at `t` ms with device 1 button 1 `pressed` (None: device offline).
fn at(e: &mut Evaluator, p: &Profile, t: u64, pressed: Option<bool>) -> bool {
    let inputs = match pressed {
        Some(v) => state(&[b(1, v)]),
        None => InputState::new(),
    };
    e.step(p, &inputs, ms(t)).buttons[&vbutton(1, 1)]
}

#[test]
fn an_inverted_button_is_pressed_while_its_input_is_released() {
    let p = setup_profile(ButtonSetup {
        invert: true,
        toggle: false,
        pulse: None,
    });
    let mut e = Evaluator::default();
    assert!(
        at(&mut e, &p, 0, Some(false)),
        "a switch resting off: on from the start"
    );
    assert!(!at(&mut e, &p, 10, Some(true)));
    assert!(at(&mut e, &p, 20, Some(false)));
    assert!(
        !at(&mut e, &p, 30, None),
        "offline: released, inverted or not (O7)"
    );
}

#[test]
fn a_pulse_on_press_lasts_its_length_whatever_the_button_does() {
    let p = setup_profile(pulse(PulseOn::Press));
    let mut e = Evaluator::default();
    assert!(!at(&mut e, &p, 0, Some(false)));
    assert!(at(&mut e, &p, 100, Some(true)));
    assert_eq!(e.next_change(ms(100)), Some(ms(190)));
    assert!(at(&mut e, &p, 150, Some(true)));
    assert!(
        !at(&mut e, &p, 190, Some(true)),
        "over after 90 ms, still held"
    );
    assert_eq!(e.next_change(ms(190)), None);
    assert!(!at(&mut e, &p, 300, Some(false)), "no pulse on release");
    // A short tap still gives the whole pulse.
    assert!(at(&mut e, &p, 400, Some(true)));
    assert!(at(&mut e, &p, 410, Some(false)));
    assert!(!at(&mut e, &p, 490, Some(false)));
}

#[test]
fn a_pulse_on_release_and_on_both() {
    let p = setup_profile(pulse(PulseOn::Release));
    let mut e = Evaluator::default();
    at(&mut e, &p, 0, Some(false));
    assert!(!at(&mut e, &p, 100, Some(true)));
    assert!(at(&mut e, &p, 200, Some(false)));

    let p = setup_profile(pulse(PulseOn::Both));
    let mut e = Evaluator::default();
    at(&mut e, &p, 0, Some(false));
    assert!(at(&mut e, &p, 100, Some(true)));
    assert!(!at(&mut e, &p, 200, Some(true)));
    assert!(at(&mut e, &p, 300, Some(false)));
}

#[test]
fn a_quick_flip_back_queues_a_second_pulse() {
    let p = setup_profile(pulse(PulseOn::Both));
    let mut e = Evaluator::default();
    at(&mut e, &p, 0, Some(false));
    assert!(at(&mut e, &p, 100, Some(true)));
    assert!(
        at(&mut e, &p, 130, Some(false)),
        "flipped back: the first pulse goes on"
    );
    assert!(!at(&mut e, &p, 190, Some(false)), "the gap");
    assert!(at(&mut e, &p, 280, Some(false)), "the second pulse (O6)");
    assert!(!at(&mut e, &p, 370, Some(false)));
}

#[test]
fn no_pulse_at_the_start_on_a_device_return_or_on_a_profile_switch() {
    let p = setup_profile(pulse(PulseOn::Both));
    let mut e = Evaluator::default();
    assert!(
        !at(&mut e, &p, 0, Some(true)),
        "switch already on at the start (X8)"
    );
    assert!(!at(&mut e, &p, 100, None));
    assert!(
        !at(&mut e, &p, 200, Some(false)),
        "back, switch moved meanwhile (D17)"
    );
    assert!(at(&mut e, &p, 300, Some(true)), "a real change");
    e.new_profile();
    assert!(
        !at(&mut e, &p, 310, Some(false)),
        "dropped on a profile switch (O8)"
    );
}

#[test]
fn a_pulse_needs_its_conditions_when_it_starts_not_after() {
    let mut p = setup_profile(pulse(PulseOn::Press));
    p.stacks[0].actions[0].when = all(vec![held(1, 2)]);
    let step = |e: &mut Evaluator, t: u64, b1: bool, b2: bool| {
        e.step(&p, &state(&[b(1, b1), b(2, b2)]), ms(t)).buttons[&vbutton(1, 1)]
    };
    let mut e = Evaluator::default();
    step(&mut e, 0, false, false);
    assert!(!step(&mut e, 100, true, false), "condition false: no pulse");
    step(&mut e, 200, false, true);
    assert!(step(&mut e, 300, true, true));
    assert!(step(&mut e, 310, true, false), "runs to its end (O8)");
    assert!(!step(&mut e, 390, true, false));
}

// ---- Short / long press, toggle ----

use crate::button::Press;

/// Device 1 button 1: a short press → vJoy 1 button 1, a long press → vJoy 1 button 2.
fn short_long_profile() -> Profile {
    let mut stack = button_stack(1, 1, vbutton(1, 1));
    stack.actions[0].press = Press::Short(None);
    let mut long = Action::new(ActionKind::Button {
        setup: ButtonSetup::default(),
        target: vbutton(1, 2),
    });
    long.press = Press::Long(None);
    stack.actions.push(long);
    profile(vec![stack])
}

fn both(e: &mut Evaluator, p: &Profile, t: u64, pressed: bool) -> (bool, bool) {
    let out = e.step(p, &state(&[b(1, pressed)]), ms(t));
    (out.buttons[&vbutton(1, 1)], out.buttons[&vbutton(1, 2)])
}

#[test]
fn a_tap_clicks_on_its_release_and_a_hold_is_held_from_the_threshold() {
    let p = short_long_profile();
    let mut e = Evaluator::default();
    both(&mut e, &p, 0, false);
    assert_eq!(
        both(&mut e, &p, 100, true),
        (false, false),
        "nothing while it may be either"
    );
    assert_eq!(
        both(&mut e, &p, 200, false),
        (true, false),
        "a tap: a click on release"
    );
    assert_eq!(both(&mut e, &p, 290, false), (false, false), "90 ms");

    assert_eq!(both(&mut e, &p, 1000, true), (false, false));
    assert_eq!(
        e.next_change(ms(1000)),
        Some(ms(1300)),
        "wake for the threshold"
    );
    assert_eq!(
        both(&mut e, &p, 1300, true),
        (false, true),
        "long: held from 300 ms"
    );
    assert_eq!(both(&mut e, &p, 2000, true), (false, true));
    assert_eq!(
        both(&mut e, &p, 2010, false),
        (false, false),
        "released: no short click"
    );
}

#[test]
fn a_toggle_flips_on_each_real_press() {
    let p = setup_profile(ButtonSetup {
        toggle: true,
        ..ButtonSetup::default()
    });
    let mut e = Evaluator::default();
    assert!(
        !at(&mut e, &p, 0, Some(true)),
        "held at the start: no flip (X8)"
    );
    at(&mut e, &p, 10, Some(false));
    assert!(at(&mut e, &p, 20, Some(true)), "on");
    assert!(at(&mut e, &p, 30, Some(false)), "stays on");
    assert!(!at(&mut e, &p, 40, None), "offline: released (D4)…");
    assert!(
        at(&mut e, &p, 50, Some(false)),
        "…but still on when it's back"
    );
    assert!(!at(&mut e, &p, 60, Some(true)), "off");
    at(&mut e, &p, 70, Some(false));
    assert!(at(&mut e, &p, 80, Some(true)));
    e.new_profile();
    assert!(
        !at(&mut e, &p, 90, Some(true)),
        "a profile switch resets it"
    );
}

#[test]
fn a_long_press_toggle_flips_at_the_threshold() {
    let mut p = setup_profile(ButtonSetup {
        toggle: true,
        ..ButtonSetup::default()
    });
    p.stacks[0].actions[0].press = Press::Long(None);
    let mut e = Evaluator::default();
    at(&mut e, &p, 0, Some(false));
    assert!(!at(&mut e, &p, 100, Some(true)));
    assert!(!at(&mut e, &p, 200, Some(false)), "a tap does nothing");
    at(&mut e, &p, 300, Some(true));
    assert!(at(&mut e, &p, 600, Some(true)), "on at 300 ms");
    assert!(at(&mut e, &p, 700, Some(false)));
}

#[test]
fn mode_switches_on_a_long_press() {
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Long switches"

[[mode]]
id = "m1"
name = "Combat"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { hard = "m1" }
press = "long"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
switch = { temporary = "m1" }
press = "long"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
switch = { hard = "m0" }
press = "short"
"#,
    )
    .unwrap();
    let combat = ModeId(1);
    let mut e = Evaluator::default();
    let mut step = |t: u64, held: &[u16]| {
        let inputs = state(&[
            b(1, held.contains(&1)),
            b(2, held.contains(&2)),
            b(3, held.contains(&3)),
        ]);
        e.step(&p, &inputs, ms(t));
        e.active_modes()
    };
    step(0, &[]);
    assert_eq!(step(100, &[1]), [ModeId::DEFAULT], "not yet");
    assert_eq!(step(400, &[1]), [combat], "hard switch after 300 ms");
    step(500, &[]);
    assert_eq!(step(600, &[3]), [combat], "a short press acts on release");
    assert_eq!(step(700, &[]), [ModeId::DEFAULT]);
    assert_eq!(step(800, &[2]), [ModeId::DEFAULT]);
    assert_eq!(
        step(1100, &[2]),
        [ModeId::DEFAULT, combat],
        "temporary from 300 ms"
    );
    assert_eq!(step(1200, &[]), [ModeId::DEFAULT], "until release");
}

// ---- Keyboard and mouse ----

#[test]
fn keys_and_mouse_buttons_behave_like_buttons_and_the_wheel_steps_once_per_press() {
    // Button 1: Ctrl+F1 held, and a wheel step per press. Button 2: Ctrl+F1 too (either holds it), and a
    // click of the right mouse button. Afterburner zone (X past 80 %): the A key, from a zone (Z8).
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Keys"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { key = "Ctrl+F1" }
[[stack.action]]
to = { mouse = "wheel-up" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { key = "Ctrl+F1" }
[[stack.action]]
to = { mouse = "right" }
pulse = "press"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
zone = { id = "z2", name = "Afterburner", in = [80, 100] }

[[stack]]
from = { zone = "z2" }
[[stack.action]]
to = { key = "a" }
"#,
    )
    .unwrap();
    let ctrl_f1 = KeyCombo::parse("Ctrl+F1").unwrap();
    let a = KeyCombo::parse("A").unwrap();
    let mut e = Evaluator::default();
    let mut at = |t: u64, b1: bool, b2: bool, xv: f64| {
        e.step(&p, &state(&[b(1, b1), b(2, b2), x(xv)]), ms(t))
    };

    let out = at(0, false, false, 0.0);
    assert!(!out.keys[&ctrl_f1] && !out.keys[&a] && !out.mouse[&MouseButton::Right]);
    let out = at(10, true, false, 0.0);
    assert!(out.keys[&ctrl_f1]);
    assert_eq!(out.wheel, 1, "a wheel step on the press");
    let out = at(20, true, true, 0.0);
    assert_eq!(out.wheel, 0, "held: no more steps");
    assert!(
        out.mouse[&MouseButton::Right],
        "a click of the right button"
    );
    let out = at(30, false, true, 0.0);
    assert!(out.keys[&ctrl_f1], "still held by button 2");
    let out = at(200, false, false, 0.9);
    assert!(!out.keys[&ctrl_f1] && !out.mouse[&MouseButton::Right]);
    assert!(out.keys[&a], "a key from a zone");
}

#[test]
fn a_dropout_during_a_pulse_leaves_no_wake_in_the_past() {
    // The device away while a pulse runs, its end passes unseen.
    let p = setup_profile(pulse(PulseOn::Press));
    let mut e = Evaluator::default();
    at(&mut e, &p, 0, Some(false));
    assert!(at(&mut e, &p, 10, Some(true)));
    at(&mut e, &p, 20, None);
    let later = 20 + u64::try_from(PULSE.as_millis()).unwrap() * 3;
    at(&mut e, &p, later, None);
    let next = e.next_change(ms(later));
    assert!(
        next.is_none_or(|t| t > ms(later)),
        "a wake in the past: {next:?}"
    );
}
