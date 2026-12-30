//! The default times (DESIGN.md "Default times"): an action at its default follows this PC's, its own time stays its own,
//! and a change while On keeps what's on.

use super::*;
use crate::led::{Color, LedState};
use crate::times::Period;

const DEV: &str = "00000000-0000-0000-0000-000000000001";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Device 1's button 1 with `actions`, each a `[[stack.action]]`'s lines.
fn on_button(actions: &[&str]) -> Profile {
    let mut text = format!(
        "format = 2\n\n[profile]\nname = \"T\"\n\n[[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n"
    );
    for a in actions {
        text += &format!("[[stack.action]]\n{a}\n");
    }
    crate::config::parse_profile(&text).unwrap()
}

fn times(list: &[(TimeOf, u64)]) -> Times {
    let mut t = Times::default();
    for &(of, n) in list {
        t.set(of, ms(n));
    }
    t
}

fn down(on: bool) -> InputState {
    InputState::from([(input(1, Control::Button(1)), InputValue::Button(on))])
}

/// An evaluator with these times, the button seen up.
fn with(p: &Profile, list: &[(TimeOf, u64)]) -> Evaluator {
    let mut e = Evaluator::default();
    e.set_times(times(list), p);
    e.step(p, &down(false), ms(0));
    e
}

fn vjoy(e: &mut Evaluator, p: &Profile, button: u16, pressed: bool, at: u64) -> bool {
    e.step(p, &down(pressed), ms(at)).buttons[&vbutton(1, button)]
}

#[test]
fn a_pulse_follows_and_its_own_length_stays() {
    let p = on_button(&[
        "to = { vjoy = 1, button = 1 }\npulse = \"press\"",
        // Exactly the app's own default, said by the user: theirs.
        "to = { vjoy = 1, button = 2 }\npulse = \"press\"\npulse_ms = 90",
    ]);
    let mut e = with(&p, &[(TimeOf::ButtonPress, 200)]);
    let out = |e: &mut Evaluator, at| {
        let b = e.step(&p, &down(true), ms(at)).buttons;
        (b[&vbutton(1, 1)], b[&vbutton(1, 2)])
    };
    assert_eq!(out(&mut e, 10), (true, true));
    assert_eq!(out(&mut e, 101), (true, false));
    assert_eq!(out(&mut e, 209), (true, false));
    assert_eq!(out(&mut e, 211), (false, false));
}

#[test]
fn a_long_press_and_a_short_one_share_the_limit() {
    let p = on_button(&[
        "to = { vjoy = 1, button = 1 }\npress = \"short\"",
        "to = { vjoy = 1, button = 2 }\npress = \"long\"",
    ]);
    let mut e = with(&p, &[(TimeOf::LongPress, 600)]);
    assert!(!vjoy(&mut e, &p, 2, true, 10));
    assert!(!vjoy(&mut e, &p, 2, true, 400), "not long yet");
    assert!(vjoy(&mut e, &p, 1, false, 500), "a short one");
    vjoy(&mut e, &p, 2, true, 1000);
    assert!(vjoy(&mut e, &p, 2, true, 1600));
}

#[test]
fn a_macro_follows_its_tap_its_wait_and_its_repeat() {
    let p = on_button(&[
        "repeat_ms = \"default\"\nsteps = [{ vjoy = 1, button = 1 }, { wait_ms = \"default\" }, { vjoy = 1, button = 2 }]",
    ]);
    let list = [
        (TimeOf::MacroTap, 50),
        (TimeOf::MacroWait, 1000),
        (TimeOf::MacroRepeat, 3000),
    ];
    let mut e = with(&p, &list);
    assert!(vjoy(&mut e, &p, 1, true, 10));
    assert!(!vjoy(&mut e, &p, 1, true, 61), "its tap");
    // 50 held, 50 let go, 1000 waited.
    assert!(!vjoy(&mut e, &p, 2, true, 1109));
    assert!(vjoy(&mut e, &p, 2, true, 1110));
    vjoy(&mut e, &p, 2, true, 1300);
    assert!(!vjoy(&mut e, &p, 1, true, 3009));
    assert!(vjoy(&mut e, &p, 1, true, 3010), "its repeat");
}

#[test]
fn a_cycle_follows_its_row_and_its_reset() {
    let p = on_button(&[
        "rows = [{ steps = [{ vjoy = 1, button = 1 }] }, { steps = [{ vjoy = 1, button = 2 }] }]",
    ]);
    let mut e = with(&p, &[(TimeOf::MacroTap, 300), (TimeOf::CycleReset, 1000)]);
    vjoy(&mut e, &p, 1, true, 10);
    assert!(vjoy(&mut e, &p, 1, false, 800), "under the reset: a step");
    assert!(vjoy(&mut e, &p, 1, false, 1099));
    assert!(!vjoy(&mut e, &p, 1, false, 1101));
    vjoy(&mut e, &p, 1, true, 2000);
    vjoy(&mut e, &p, 1, false, 3001);
    vjoy(&mut e, &p, 1, true, 4000);
    assert!(vjoy(&mut e, &p, 1, false, 4100), "back to row 1");
}

#[test]
fn an_led_follows_its_wait_and_its_blink() {
    let p = on_button(&[&format!(
        "on_press = true\nleds = [\n  {{ targets = [{{ device = \"{DEV}\", led = \"onboard:1\" }}], color = \"red\", blink = \"fast\" }},\n  \
         {{ wait_ms = \"default\" }},\n  {{ targets = [{{ device = \"{DEV}\", led = \"onboard:1\" }}], color = \"green\" }},\n]"
    )]);
    let list = [(TimeOf::LedWait, 3000), (TimeOf::FastBlink, 250)];
    let mut e = with(&p, &list);
    let out = e.step(&p, &down(true), ms(10));
    let show = out.leds.values().next().unwrap().clone().unwrap();
    let LedState::Sequence(s) = show else {
        panic!("{show:?}")
    };
    assert_eq!(s.steps[0].length, Some(ms(3000)));
    let red = Color::rgb(255, 0, 0);
    let blink = LedState::Blink {
        color: red,
        period: Period::Own(ms(250)),
        between: None,
    };
    assert_eq!(s.steps[0].show, blink);
}

#[test]
fn a_strips_part_follows_its_seconds_and_a_keys_light_its_blink() {
    let part = |more: &str| {
        format!(
            "screen = {{ on = {{ device = \"{DEV}\", strip = \"left\", part = \"top\" }}, text = \"a\"{more} }}"
        )
    };
    let list = [(TimeOf::Strip, 4000), (TimeOf::SlowBlink, 2000)];
    for (more, stays) in [("", 4000), (", stays_ms = 1500", 1500)] {
        let p = on_button(&[&part(more)]);
        let mut e = with(&p, &list);
        let out = e.step(&p, &down(true), ms(10));
        let show = out.screens.values().next().unwrap().clone().unwrap();
        assert_eq!(show.stays, Some(ms(stays)));
    }
    let key = format!(
        "screen = {{ on = {{ device = \"{DEV}\", button = 9 }}, text = \"a\", leds = [{{ targets = [{{ this_key = true }}], color = \"red\", blink = \"slow\" }}] }}"
    );
    let p = on_button(&[&key]);
    let out = with(&p, &list).step(&p, &down(true), ms(10));
    assert!(matches!(
        out.leds.values().next(),
        Some(Some(LedState::Blink { period: Period::Own(p), .. })) if *p == ms(2000)
    ));
}

#[test]
fn an_axis_follows_its_smoothing_and_the_handover() {
    let x = |v: f64| InputState::from([(input(1, Control::Axis(Axis::X)), InputValue::Axis(v))]);
    let setup = AxisSetup {
        smoothing: crate::axis::Smoothing::Default,
        ..AxisSetup::default()
    };
    let p = profile(vec![axis_stack(1, Axis::X, setup, vaxis(1, Axis::X))]);
    let after = |list: &[(TimeOf, u64)]| {
        let mut e = Evaluator::default();
        e.set_times(times(list), &p);
        e.step(&p, &x(0.0), ms(0));
        e.step(&p, &x(1.0), ms(100)).axes[&vaxis(1, Axis::X)]
    };
    let usual = after(&[]);
    assert!(after(&[(TimeOf::Smoothing, 1000)]) < usual);
    assert!(after(&[(TimeOf::Smoothing, 20)]) > usual);
    // Its driver gone, the axis takes the handover's time to its rest.
    let plain = profile(vec![axis_stack(
        1,
        Axis::X,
        AxisSetup::default(),
        vaxis(1, Axis::X),
    )]);
    let mut e = Evaluator::default();
    e.set_times(times(&[(TimeOf::Handover, 1000)]), &plain);
    e.step(&plain, &x(1.0), ms(0));
    let at =
        |e: &mut Evaluator, t| e.step(&plain, &InputState::new(), ms(t)).axes[&vaxis(1, Axis::X)];
    at(&mut e, 10);
    assert!(at(&mut e, 510) > 0.4, "half way");
    assert_eq!(at(&mut e, 1010), 0.0);
}

/// The settings changed while On: taken at once, and nothing that's on is let go.
#[test]
fn a_change_while_on_keeps_what_is_on_and_is_seen_by_the_step_skip() {
    let p = on_button(&[
        "to = { vjoy = 1, button = 1 }\ntoggle = true",
        "to = { vjoy = 1, button = 2 }\npress = \"long\"",
        "steps = [{ vjoy = 1, button = 3 }, { wait_ms = \"default\" }, { vjoy = 1, button = 4 }]",
    ]);
    let mut e = with(&p, &[]);
    assert!(vjoy(&mut e, &p, 1, true, 10));
    let before = e.touched();
    e.set_times(times(&[]), &p);
    assert_eq!(e.touched(), before, "nothing new");
    e.set_times(
        times(&[(TimeOf::LongPress, 1000), (TimeOf::MacroWait, 5000)]),
        &p,
    );
    assert_ne!(e.touched(), before, "the step skip steps again");
    assert!(vjoy(&mut e, &p, 1, true, 14), "the toggle stays on");
    // The macro started with 200 ms and ends with them: 90 held, 90 let go.
    assert!(vjoy(&mut e, &p, 4, true, 10 + 180 + 200));
    assert!(
        !vjoy(&mut e, &p, 2, true, 900),
        "the press held now has the new limit"
    );
    assert!(vjoy(&mut e, &p, 2, true, 1010));
    vjoy(&mut e, &p, 1, false, 2000);
    vjoy(&mut e, &p, 1, true, 3000);
    assert!(
        !vjoy(&mut e, &p, 4, true, 3400),
        "the next one has the new wait"
    );
    assert!(vjoy(&mut e, &p, 4, true, 3000 + 180 + 5000));
}
