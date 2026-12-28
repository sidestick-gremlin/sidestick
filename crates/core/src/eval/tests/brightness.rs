//! The "Brightness" action (DESIGN.md "Brightness"): a step per press, more while held, from a real press to its release.

use super::*;

const UP: &str = "brightness = \"up\"";

/// A profile with one button per line of `actions` (button 1 the first), and `rest` before.
fn profile(actions: &[&str], rest: &str) -> Profile {
    let mut text = format!("format = 1\n\n[profile]\nname = \"B\"\n{rest}");
    for (i, a) in actions.iter().enumerate() {
        text += &format!(
            "\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = {} }}\n[[stack.action]]\n{a}\n",
            i + 1
        );
    }
    crate::config::parse_profile(&text).unwrap()
}

/// The device there, with these buttons down.
fn down(p: &Profile, buttons: &[u16]) -> InputState {
    (p.stacks.iter())
        .map(|s| s.input)
        .map(|i| {
            let on = buttons.iter().any(|&b| i.control == Control::Button(b));
            (i, InputValue::Button(on))
        })
        .collect()
}

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn step(e: &mut Evaluator, p: &Profile, buttons: &[u16], at: u64) -> i32 {
    e.step(p, &down(p, buttons), ms(at)).brightness
}

#[test]
fn a_press_is_a_step_and_a_held_one_goes_on() {
    let p = profile(&[UP, "brightness = \"down\""], "");
    let mut e = Evaluator::default();
    assert_eq!(step(&mut e, &p, &[], 0), 0);
    assert_eq!(step(&mut e, &p, &[1], 10), 1);
    assert_eq!(step(&mut e, &p, &[1], 20), 0, "once");
    let first = ms(10) + STEP_PAUSE;
    assert_eq!(e.next_change(ms(20)), Some(first), "its own wake");
    assert_eq!(step(&mut e, &p, &[1], 409), 0);
    assert_eq!(step(&mut e, &p, &[1], 410), 1, "after the pause");
    assert_eq!(e.next_change(ms(410)), Some(first + BRIGHTNESS_EVERY));
    assert_eq!(step(&mut e, &p, &[1], 610), 1);
    assert_eq!(
        step(&mut e, &p, &[1], 5000),
        1,
        "a late wake: one, no burst"
    );
    assert_eq!(step(&mut e, &p, &[], 5010), 0);
    assert_eq!(e.next_change(ms(5010)), None, "let go: nothing to wake for");
    assert_eq!(step(&mut e, &p, &[2], 5020), -1);
    assert_eq!(step(&mut e, &p, &[], 5030), 0);
    assert_eq!(
        step(&mut e, &p, &[1, 2], 5040),
        0,
        "both at once: they cancel out"
    );
}

/// A knob's click is let go long before the pause: a step each, never a repeat.
#[test]
fn an_encoders_clicks_are_a_step_each() {
    let p = profile(&[UP], "");
    let mut e = Evaluator::default();
    let mut n = step(&mut e, &p, &[], 0);
    for click in 0..5 {
        n += step(&mut e, &p, &[1], 10 + click * 50);
        n += step(&mut e, &p, &[], 35 + click * 50);
    }
    assert_eq!(n, 5);
    assert_eq!(step(&mut e, &p, &[], 5000), 0);
}

#[test]
fn a_short_press_steps_on_its_release_a_long_one_past_its_time() {
    let p = profile(
        &[&format!(
            "{UP}\npress = \"short\"\n\n[[stack.action]]\nbrightness = \"down\"\npress = \"long\""
        )],
        "",
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), 0);
    assert_eq!(step(&mut e, &p, &[], 100), 1, "short: on the release");
    assert_eq!(step(&mut e, &p, &[], 2000), 0, "and never again");
    assert_eq!(step(&mut e, &p, &[1], 3000), 0);
    assert_eq!(step(&mut e, &p, &[1], 3300), -1, "long: past its time");
    assert_eq!(step(&mut e, &p, &[1], 3700), -1, "held on: it goes on");
    assert_eq!(step(&mut e, &p, &[], 3710), 0);
}

#[test]
fn one_held_at_a_start_or_through_a_dropout_does_nothing() {
    let p = profile(&[UP], "");
    let mut e = Evaluator::default();
    for t in [0, 500, 1000] {
        assert_eq!(step(&mut e, &p, &[1], t), 0, "held at Switch on, at {t}");
    }
    step(&mut e, &p, &[], 1010);
    assert_eq!(step(&mut e, &p, &[1], 1020), 1);
    let gone = InputState::new();
    for t in [1030, 1500, 1900] {
        assert_eq!(e.step(&p, &gone, ms(t)).brightness, 0, "away at {t}");
    }
    assert!(
        e.next_change(ms(1900)).is_none_or(|t| t > ms(1900)),
        "no wake left in the past: the engine would spin"
    );
    assert_eq!(step(&mut e, &p, &[1], 2000), 0, "back: a new press first");
    assert_eq!(step(&mut e, &p, &[1], 4000), 0);
    step(&mut e, &p, &[], 4010);
    assert_eq!(step(&mut e, &p, &[1], 4020), 1);
}

/// Its conditions gate the press; once pressed it goes on to its release, whatever they do (C1).
#[test]
fn conditions_gate_the_press_only() {
    let when = "when = [{ device = \"00000000-0000-0000-0000-000000000001\", button = 2 }]";
    let p = profile(
        &[&format!("{UP}\n{when}"), "to = { vjoy = 1, button = 1 }"],
        "",
    );
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), 0, "its condition false");
    assert_eq!(step(&mut e, &p, &[1, 2], 600), 0, "true later: no press");
    step(&mut e, &p, &[2], 700);
    assert_eq!(step(&mut e, &p, &[1, 2], 710), 1);
    assert_eq!(step(&mut e, &p, &[1], 1110), 1, "false meanwhile: held on");
}

#[test]
fn a_live_edit_keeps_a_held_one_and_a_turned_one_stops() {
    let old = profile(&[UP], "");
    let more = profile(&[UP, "to = { vjoy = 1, button = 1 }"], "");
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0);
    assert_eq!(step(&mut e, &old, &[1], 10), 1);
    e.edit_profile(&old, &more);
    assert_eq!(step(&mut e, &more, &[1], 410), 1, "an edit elsewhere");
    let down = profile(
        &["brightness = \"down\"", "to = { vjoy = 1, button = 1 }"],
        "",
    );
    e.edit_profile(&more, &down);
    assert_eq!(step(&mut e, &down, &[1], 610), 0, "a new press first");
    assert_eq!(step(&mut e, &down, &[1], 3000), 0);
}

/// Through the step skip: the kept outputs would ask for the same step on every wake.
#[test]
fn the_step_skip_never_sends_a_step_twice() {
    let p = profile(&[UP], "");
    let mut e = Evaluator::default();
    let mut gate = StepGate::default();
    let mut asked = |buttons: &[u16], at: u64| {
        gate.step(&mut e, &p, &mut down(&p, buttons), ms(at), true);
        gate.parts().unwrap().1.brightness
    };
    asked(&[], 0);
    let steps: Vec<i32> = [10, 11, 12, 300, 410, 411, 500, 610]
        .map(|t| asked(&[1], t))
        .into();
    assert_eq!(steps, [1, 0, 0, 0, 1, 0, 0, 1]);
}
