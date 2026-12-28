//! The "Brightness" action (DESIGN.md "Brightness"): `brightness = "up"`, its press and nothing else.

use super::*;
use crate::brightness::Turn;

fn on_button(action: &str) -> String {
    header(&format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n[[stack.action]]\n{action}\n"
    ))
}

#[test]
fn a_brightness_action_reads_and_writes_back() {
    let p = parse_profile(&on_button(
        "brightness = \"up\"\npress = \"short\"\n[[stack.action]]\nbrightness = \"down\"\npress = \"long\"\nenabled = false",
    ))
    .unwrap();
    let kinds: Vec<_> = (p.stacks[0].actions.iter()).map(|a| &a.kind).collect();
    assert_eq!(
        kinds,
        [
            &ActionKind::Brightness { turn: Turn::Up },
            &ActionKind::Brightness { turn: Turn::Down }
        ]
    );
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let written = write_profile(&p);
    assert!(
        written.contains("brightness = \"up\"\npress = \"short\"\n"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_brightness_action_is_checked() {
    let err = |text: &str| parse_profile(&on_button(text)).unwrap_err().to_string();
    assert!(err("brightness = \"left\"").contains("\"up\" or \"down\""));
    for beside in [
        "to = { vjoy = 1, button = 1 }",
        "toggle = true",
        "invert = true",
        "pulse = \"press\"",
        "repeat_ms = 200",
        "switch = \"parent\"",
    ] {
        let e = err(&format!("brightness = \"up\"\n{beside}"));
        assert!(e.contains("nothing else"), "{beside}: {e}");
    }
}

/// On a real button only: never an axis, nor its zone (a lever resting there would step on to the end).
#[test]
fn a_brightness_action_is_a_real_buttons() {
    let on = |stacks: &str| {
        let text = header(stacks);
        parse_profile(&text).map_or(1, |p| p.validate().len())
    };
    let axis = format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n[[stack.action]]\nbrightness = \"up\"\n"
    );
    assert_eq!(on(&axis), 1, "an axis");
    let zone = format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n[[stack.action]]\nzone = {{ id = \"z1\", name = \"Top\", in = [80, 100] }}\n\
         [[stack]]\nfrom = {{ zone = \"z1\" }}\n[[stack.action]]\nbrightness = \"up\"\n"
    );
    assert_eq!(on(&zone), 1, "its zone");
}
