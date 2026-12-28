//! The default times in the files (DESIGN.md "Default times"): "at the default" said, a number the user's own, and a file from
//! before them read once with its defaults of then.

use super::*;
use crate::led::LedState;
use crate::profile::LedLine;
use crate::times::Period;

/// A button with every kind of time, its waits, repeats and blinks as `t` says them.
fn text(format: u32, wait: &str, led_wait: &str, repeat: &str, slow: &str) -> String {
    let led =
        "targets = [{ device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:1\" }]";
    format!(
        "format = {format}\n\n[profile]\nname = \"T\"\n\n\
         [[led_sequence]]\nname = \"S\"\nsteps = [{{ color = \"red\", {slow}, ms = 1000 }}, {{ color = \"green\" }}]\n\n\
         [[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nrepeat_ms = {repeat}\nsteps = [{{ key = \"A\" }}, {{ wait_ms = {wait} }}, \
         {{ wait_ms = 200, recorded = true }}, {{ wait_ms = 350 }}]\n\
         [[stack.action]]\nleds = [{{ {led}, color = \"red\", {slow} }}, {{ wait_ms = {led_wait} }}, {{ {led}, color = \"green\" }}]\n"
    )
}

/// The first wait, the recorded one and the third, the repeat, the LED wait, the line's blink and the sequence's.
fn read(
    p: &Profile,
) -> (
    Vec<Option<Duration>>,
    Option<Duration>,
    Option<Duration>,
    Period,
    Period,
) {
    let actions = &p.stacks[0].actions;
    let ActionKind::Macro { steps, repeat, .. } = &actions[0].kind else {
        panic!()
    };
    let waits = (steps.steps().iter())
        .filter_map(|s| match s {
            crate::macros::Step::Wait(w) => Some(w.length),
            _ => None,
        })
        .collect();
    let ActionKind::Led { lines, .. } = &actions[1].kind else {
        panic!()
    };
    let blink = |s: &LedState| match s {
        LedState::Blink { period, .. } => *period,
        other => panic!("{other:?}"),
    };
    let LedLine::Show { show, .. } = &lines[0] else {
        panic!()
    };
    let LedLine::Wait(led_wait, _) = lines[1] else {
        panic!()
    };
    (
        waits,
        repeat.unwrap().every,
        led_wait,
        blink(show),
        blink(&p.led_sequences[0].steps[0].show),
    )
}

fn ms(n: u64) -> Option<Duration> {
    Some(Duration::from_millis(n))
}

const DEFAULTS: (&str, &str, &str, &str) = (
    "\"default\"",
    "\"default\"",
    "\"default\"",
    "blink = \"slow\"",
);

#[test]
fn at_the_default_and_the_same_number_are_two_things() {
    let (w, l, r, b) = DEFAULTS;
    let p = parse_profile(&text(2, w, l, r, b)).unwrap();
    let at_default = (
        vec![None, ms(200), ms(350)],
        None,
        None,
        Period::Slow,
        Period::Slow,
    );
    assert_eq!(read(&p), at_default);
    assert_eq!(parse_profile(&write_profile(&p)).unwrap(), p);

    let own = parse_profile(&text(2, "200", "1000", "500", "blink_ms = 1000")).unwrap();
    let second = Period::Own(Duration::from_millis(1000));
    let owns = (
        vec![ms(200), ms(200), ms(350)],
        ms(500),
        ms(1000),
        second,
        second,
    );
    assert_eq!(read(&own), owns);
    let written = write_profile(&own);
    assert!(written.starts_with("format = 2\n"), "{written}");
    assert_eq!(read(&parse_profile(&written).unwrap()), owns, "{written}");
}

/// Every old action at the default of then follows today's. A recorded wait is the hand's, another number the user's.
#[test]
fn an_old_file_at_the_defaults_of_then_follows_once() {
    let (w, l, r, b) = DEFAULTS;
    let old = parse_profile(&text(1, "200", "1000", "500", "blink_ms = 1000")).unwrap();
    assert_eq!(old, parse_profile(&text(2, w, l, r, b)).unwrap());
    let other = parse_profile(&text(1, "210", "1100", "600", "blink_ms = 700")).unwrap();
    let own = Period::Own(Duration::from_millis(700));
    let kept = (vec![ms(210), ms(200), ms(350)], ms(600), ms(1100), own, own);
    assert_eq!(read(&other), kept);
}

/// These were left out at the default and dropped with its number at a save: never the user's own.
#[test]
fn an_old_files_other_times_at_the_default_follow_too() {
    let dev = "device = \"00000000-0000-0000-0000-000000000001\"";
    let file = |format: u32| {
        format!(
            "format = {format}\n\n[profile]\nname = \"T\"\n\n[[stack]]\nfrom = {{ {dev}, button = 1 }}\n\
             [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\npulse = \"press\"\npulse_ms = 90\npress = \"long\"\npress_ms = 300\n\
             [[stack.action]]\nscreen = {{ on = {{ {dev}, strip = \"left\", part = \"top\" }}, text = \"a\", stays_ms = 1500 }}\n\
             [[stack]]\nfrom = {{ {dev}, axis = \"x\" }}\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\nsmoothing = true\nsmoothing_ms = 150\n"
        )
    };
    let times = |format: u32| {
        let p = parse_profile(&file(format)).unwrap();
        let button = &p.stacks[0].actions[0];
        let ActionKind::Button { setup, .. } = &button.kind else {
            panic!()
        };
        let ActionKind::Axis { setup: axis, .. } = &p.stacks[1].actions[0].kind else {
            panic!()
        };
        let stays = p.screens().next().unwrap().2.stays;
        (
            setup.pulse.unwrap().length,
            button.press,
            stays,
            axis.smoothing,
        )
    };
    assert_eq!(
        times(1),
        (None, Press::Long(None), None, Smoothing::Default)
    );
    let smoothing = Smoothing::Own(Duration::from_millis(150));
    assert_eq!(
        times(2),
        (ms(90), Press::Long(ms(300)), ms(1500), smoothing)
    );
}

#[test]
fn an_old_preset_follows_too() {
    let mac = "format = 1\n\n[macro_preset]\nname = \"M\"\nsteps = [{ key = \"A\" }, { wait_ms = 200 }]\n";
    let m = crate::config::parse_macro_preset(mac).unwrap();
    assert_eq!(
        m.steps.steps()[1],
        crate::macros::Step::Wait(crate::macros::Wait::at_default())
    );
    let led = "format = 1\n\n[led_preset]\nname = \"L\"\nleds = [{ targets = [{ device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:1\" }], color = \"red\" }, { wait_ms = 1000 }]\n";
    let l = crate::config::parse_led_preset(led).unwrap();
    assert_eq!(l.lines[1], LedLine::Wait(None, None));
}

#[test]
fn a_time_is_a_number_or_the_word_default() {
    let (_, l, r, b) = DEFAULTS;
    for (wait, says) in [
        ("\"defualt\"", "a number of milliseconds or \"default\""),
        ("-5", "a number of milliseconds or \"default\""),
        ("5", "`wait_ms` goes from 10 to 60000"),
    ] {
        let err = parse_profile(&text(2, wait, l, r, b)).unwrap_err();
        assert!(err.to_string().contains(says), "{wait}: {err}");
    }
}
