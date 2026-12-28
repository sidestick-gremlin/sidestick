//! The Screen action (DESIGN.md "The Screen action"): `screen = { … }`, one table, alone in its action.

use super::*;
use crate::input::DeviceId;
use crate::led::Color;
use crate::screen::{Blink, DeviceScreen, Screen, ScreenId, Shows, Side, Third};

const DECK: &str = "0b1c2d3e-0000-4000-8000-0000000000dd";

fn on(from: &str, action: &str) -> String {
    header(&format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", {from} }}\n[[stack.action]]\n{action}\n"
    ))
}

#[test]
fn a_screen_action_reads_and_writes_back() {
    let deck = format!("on = {{ device = \"{DECK}\", button = 12 }}");
    let p = parse_profile(&on(
        "axis = \"rz\"",
        &format!(
            "screen = {{ {deck}, value = \"input\", name = \"Trim\", color = \"dim red\", background = \"#102030\", blink = \"fast\" }}\n\
             enabled = false\n[[stack.action]]\nscreen = {{ text = \"Gear\\nup \\\"now\\\"\" }}"
        ),
    ))
    .unwrap();
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let screens: Vec<&Screen> = p.screens().map(|(_, _, s)| s).collect();
    let key = DeviceScreen {
        device: DeviceId(DECK.parse().unwrap()),
        screen: ScreenId::Button(12),
    };
    let full = Screen {
        on: Some(key),
        shows: Shows::Value {
            name: "Trim".into(),
            raw: true,
            decimals: 0,
        },
        color: Some("dim red".parse().unwrap()),
        background: Some(Color::rgb(0x10, 0x20, 0x30)),
        blink: Some(Blink::Fast),
        held: false,
        stays: None,
    };
    assert_eq!(screens[0], &full);
    assert_eq!(screens[1].on, None, "not picked yet");
    assert_eq!(screens[1].shows, Shows::Text("Gear\nup \"now\"".into()));
    assert!(!p.stacks[0].actions[0].enabled);
    let written = write_profile(&p);
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
    // A device only pointed at isn't in the profile, and the file says it once: the finding.
    assert!(!p.members().contains(&key.device));
}

/// Each of a device's six, and its seconds, written only when they aren't a new one's.
#[test]
fn a_strips_part_reads_and_writes_back() {
    for side in Side::ALL {
        for third in Third::ALL {
            let (strip, part) = (side.word(), third.word());
            let to =
                format!("on = {{ device = \"{DECK}\", strip = \"{strip}\", part = \"{part}\" }}");
            for (stays, ms) in [
                ("", None),
                (", stays_ms = 1500", Some(1500)),
                (", stays_ms = 5000", Some(5000)),
            ] {
                let action = format!("screen = {{ {to}, value = \"output\"{stays} }}");
                let p = parse_profile(&on("axis = \"rz\"", &action)).unwrap();
                let (_, _, s) = p.screens().next().unwrap();
                assert_eq!(s.on.unwrap().screen, ScreenId::Strip(side, third));
                assert_eq!(s.stays, ms.map(std::time::Duration::from_millis));
                let written = write_profile(&p);
                assert!(written.contains(&action), "{written}");
                assert_eq!(parse_profile(&written).unwrap(), p);
            }
        }
    }
}

#[test]
fn a_screen_action_is_checked() {
    let err = |text: &str| {
        parse_profile(&on("button = 1", text))
            .unwrap_err()
            .to_string()
    };
    for (text, says) in [
        ("screen = {}", "shows a `text`"),
        (
            "screen = { text = \"a\", value = \"output\" }",
            "shows a `text`",
        ),
        ("screen = { text = \"a\", name = \"b\" }", "go with `value`"),
        ("screen = { text = \"a\\nb\\nc\\nd\" }", "3 lines"),
        ("screen = { value = \"output\", decimals = 4 }", "0 to 3"),
        ("screen = { text = \"a\", color = \"beige\" }", "beige"),
        ("screen = { text = \"a\" }\ntoggle = true", "nothing else"),
        (
            "screen = { text = \"a\" }\npress = \"long\"",
            "nothing else",
        ),
        ("screen = { text = \"a\", size = 3 }", "size"),
        ("screen = { text = \"a\", stays_ms = 100 }", "500 to 60000"),
        (
            "screen = { text = \"a\", stays_ms = 60001 }",
            "500 to 60000",
        ),
    ] {
        let e = err(text);
        assert!(e.contains(says), "{text}: {e}");
    }
    let long = format!("screen = {{ text = \"{}\" }}", "é".repeat(121));
    assert!(err(&long).contains("120 characters"));
    for to in [
        "button = 0",
        "strip = \"left\"",
        "part = \"top\"",
        "button = 9, strip = \"left\", part = \"top\"",
    ] {
        let e = err(&format!(
            "screen = {{ on = {{ device = \"{DECK}\", {to} }}, text = \"a\" }}"
        ));
        assert!(e.contains("numbered from 1, or a `part`"), "{to}: {e}");
    }
}

/// A value on what has one, "while held" on what's pressed, a text on all.
#[test]
fn what_a_screen_shows_fits_its_input() {
    let wrong = |from: &str, screen: &str| {
        let text = on(from, &format!("screen = {{ {screen} }}"));
        parse_profile(&text).map_or(1, |p| p.validate().len())
    };
    let (text, held, value) = (
        "text = \"a\"",
        "text = \"a\", held = true",
        "value = \"output\"",
    );
    for (from, fits) in [
        ("button = 1", [0, 0, 1]),
        ("hat = 1", [0, 0, 1]),
        ("axis = \"x\"", [0, 1, 0]),
    ] {
        assert_eq!([text, held, value].map(|s| wrong(from, s)), fits, "{from}");
    }
    assert_eq!(wrong("axis = \"x\"", "value = \"output\", held = true"), 1);
}
