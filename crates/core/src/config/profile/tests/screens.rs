//! The Screen action (DESIGN.md "The Screen action"): `screen = { … }`, one table, alone in its action.

use super::*;
use crate::input::DeviceId;
use crate::led::{Color, KeyPart, LedState};
use crate::profile::{LedLine, LedTarget};
use crate::screen::{
    DeviceScreen, Screen, ScreenId, ScreenLight, Shows, Side, Third, Turned, ValueLook,
};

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
            "screen = {{ {deck}, value = \"input\", name = \"Trim\", leds = [{{ targets = [{{ this_key = true }}, {{ device = \"{DECK}\", led = \"round:1\" }}], color = \"#102030\" }}] }}\n\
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
    let round = crate::led::DeviceLed {
        device: key.device,
        led: "round:1".parse().unwrap(),
    };
    let full = Screen {
        on: Some(key),
        shows: Shows::value("Trim", true),
        again: None,
        light: ScreenLight {
            off: vec![LedLine::Show {
                targets: vec![LedTarget::THIS_KEY, LedTarget::Led(round)],
                show: LedState::Solid(Color::rgb(0x10, 0x20, 0x30)),
            }],
            ..ScreenLight::default()
        },
        background: None,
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

/// The second text and each one's light, the wait between two lines too; an empty one; a preset for both.
#[test]
fn a_second_text_and_its_light_read_and_write_back() {
    let deck = format!("on = {{ device = \"{DECK}\", button = 12 }}");
    let green = "targets = [{ this_key = true }], color = \"green\"";
    for screen in [
        format!(
            "screen = {{ {deck}, text = \"Lights\\noff\", again = {{ text = \"Lights\\non\", leds = [{{ {green} }}] }} }}"
        ),
        format!(
            "screen = {{ {deck}, text = \"Gear\", leds = [{{ {green}, blink = \"fast\" }}, {{ wait_ms = 4000 }}, {{ {green} }}], again = {{ text = \"\" }} }}"
        ),
        format!(
            "screen = {{ {deck}, text = \"Gear\", again = {{ text = \"up\" }}, led_preset = \"Gear\" }}"
        ),
        format!(
            "screen = {{ {deck}, text = \"Gear\", leds = [{{ {green} }}], was_preset = \"Gear\" }}"
        ),
    ] {
        let p = parse_profile(&on("button = 1", &screen)).unwrap_or_else(|e| panic!("{e}"));
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let written = write_profile(&p);
        // A text on two lines is written on two.
        if !screen.contains("\\n") {
            assert!(written.contains(&screen), "{written}");
        }
        assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
    }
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
        ("screen = { text = \"a\", background = \"beige\" }", "beige"),
        // Parts of the version before its light among today's: refused, saying what to write.
        (
            "screen = { text = \"a\", leds = [], color = \"red\" }",
            "no `color`",
        ),
        (
            "screen = { text = \"a\", leds = [], blink = \"slow\" }",
            "its key's light blinks",
        ),
        (
            "screen = { text = \"a\", leds = [], held = true }",
            "no `held`",
        ),
        (
            "screen = { value = \"output\", again = { text = \"b\" } }",
            "goes with a `text`",
        ),
        (
            "screen = { text = \"a\", again = { text = \"a\\nb\\nc\\nd\" } }",
            "3 lines",
        ),
        (
            "screen = { text = \"a\", leds = [], led_preset = \"b\" }",
            "no `leds`",
        ),
        (
            "screen = { text = \"a\", leds = [{ targets = [{ this_key = true, led = \"key:9\" }], color = \"red\" }] }",
            "no `device`, `led`",
        ),
        ("screen = { text = \"a\" }\ntoggle = true", "nothing else"),
        (
            "screen = { text = \"a\", leds = [] }\nwhen = [{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = 2 }]",
            "no `when` of its own",
        ),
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
    for (to, rest, says) in [
        (
            "button = 9",
            "leds = [], background = \"blue\"",
            "a key has its light",
        ),
        (
            "strip = \"left\", part = \"top\"",
            "leds = [{ targets = [{ this_key = true }], color = \"red\" }]",
            "a strip has no light",
        ),
    ] {
        let e = err(&format!(
            "screen = {{ on = {{ device = \"{DECK}\", {to} }}, text = \"a\", {rest} }}"
        ));
        assert!(e.contains(says), "{e}");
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

/// Each look with what goes beside it, written only when it isn't a new one's.
#[test]
fn a_look_reads_and_writes_back() {
    let deck = format!("on = {{ device = \"{DECK}\", button = 12 }}");
    let number = "[[game]]\nname = \"fake\"\n\n[[stack]]\nfrom = { game = \"fake\", number = \"airspeed\" }\n[[stack.action]]\n";
    let dial = |turned| ValueLook::Dial(turned);
    for (rest, look) in [
        ("", ValueLook::Number),
        (", look = \"ring\"", ValueLook::Ring),
        (", look = \"dial\"", dial(Turned::Up)),
        (", look = \"dial\", turned = \"right\"", dial(Turned::Right)),
        (", look = \"dial\", turned = \"down\"", dial(Turned::Down)),
        (", look = \"dial\", turned = \"left\"", dial(Turned::Left)),
        (", look = \"bar\"", ValueLook::Bar),
        (", look = \"graph\"", ValueLook::Graph),
        (", look = \"dial\", from = -2, to = 8.5", dial(Turned::Up)),
        (", look = \"bar\", to = 320", ValueLook::Bar),
    ] {
        let screen = format!("screen = {{ {deck}, value = \"output\"{rest} }}");
        let p = parse_profile(&header(&format!("{number}{screen}\n"))).unwrap();
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let Shows::Value { look: read, .. } = p.screens().next().unwrap().2.shows else {
            panic!("a value");
        };
        assert_eq!(read, look, "{rest}");
        let written = write_profile(&p);
        assert!(written.contains(&screen), "{written}");
        assert_eq!(parse_profile(&written).unwrap(), p);
    }
    for icon in [
        "icon = \"landing-gear\", text = \"Gear\", again = { text = \"Gear up\" }",
        "icon = \"landing-gear\", text = \"\"",
        "picture = \"Gear up-1f3a9c2e\", text = \"\"",
        "picture = \"Gear up-1f3a9c2e\", text = \"Gear\", again = { text = \"\" }",
        "picture = \"Gear up-1f3a9c2e\", text = \"\", again = { picture = \"été-00000000\", text = \"\" }",
    ] {
        let screen = format!("screen = {{ {deck}, {icon} }}");
        let p = parse_profile(&on("button = 1", &screen)).unwrap();
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let written = write_profile(&p);
        assert!(written.contains(&screen), "{written}");
        assert_eq!(parse_profile(&written).unwrap(), p);
    }
}

/// A look where it can't be, or beside what it has no use for.
#[test]
fn a_look_is_checked() {
    let (key, part) = ("button = 12", "strip = \"left\", part = \"top\"");
    for (to, rest, says) in [
        (key, "text = \"a\", look = \"ring\"", "go with a `value`"),
        (key, "text = \"a\", from = 1", "go with a `value`"),
        (
            key,
            "value = \"output\", icon = \"gear\"",
            "go with a `text`",
        ),
        (key, "icon = \"gear\"", "shows a `text`"),
        (key, "picture = \"a-1f3a9c2e\"", "shows a `text`"),
        (
            key,
            "picture = \"../a-1f3a9c2e\", text = \"\"",
            "picture's name",
        ),
        (
            key,
            "picture = \"a-1f3a9c2e\", icon = \"gear\", text = \"\"",
            "not both",
        ),
        (
            key,
            "text = \"\", again = { text = \"\", picture = \"a-1f3a9c2e\" }",
            "first text's",
        ),
        (
            key,
            "value = \"output\", picture = \"a-1f3a9c2e\"",
            "go with a `text`",
        ),
        (part, "picture = \"a-1f3a9c2e\", text = \"\"", "narrow"),
        (key, "icon = \"../gear\", text = \"\"", "icon's name"),
        (
            key,
            "value = \"output\", look = \"ring\", turned = \"left\"",
            "a dial's",
        ),
        (key, "value = \"output\", look = \"clock\"", "clock"),
        (key, "value = \"output\", from = 5, to = 5", "under `to`"),
        (key, "value = \"output\", from = nan", "under `to`"),
        (part, "value = \"output\", look = \"dial\"", "narrow"),
        (part, "icon = \"gear\", text = \"\"", "narrow"),
    ] {
        let screen = format!("screen = {{ on = {{ device = \"{DECK}\", {to} }}, {rest} }}");
        let e = parse_profile(&on("axis = \"rz\"", &screen)).unwrap_err();
        assert!(e.to_string().contains(says), "{rest}: {e}");
    }
    // The two ends are a game's number's: an axis's range is known.
    let ends = on("axis = \"rz\"", "screen = { value = \"output\", to = 5 }");
    assert_eq!(parse_profile(&ends).map_or(1, |p| p.validate().len()), 1);
    let bar = format!(
        "screen = {{ on = {{ device = \"{DECK}\", {part} }}, value = \"output\", look = \"bar\" }}"
    );
    assert!(parse_profile(&on("axis = \"rz\"", &bar)).is_ok());
}

/// A saturation's and a trim's own screen: the looks with an amount, nothing that would hide it.
#[test]
fn a_built_in_screen_has_a_look() {
    let of = |rest: &str| {
        parse_profile(&on(
            "axis = \"x\"",
            &format!(
                "to = {{ vjoy = 1, axis = \"x\" }}\n[[stack.action]]\ntrim = {{ vjoy = 1, axis = \"x\" }}\n\
                 screen = {{ on = {{ device = \"{DECK}\", button = 12 }}, name = \"Trim\"{rest} }}"
            ),
        ))
    };
    for rest in [", look = \"ring\"", ", look = \"dial\", turned = \"left\""] {
        let p = of(rest).unwrap();
        let written = write_profile(&p);
        assert!(
            written.contains(&format!("name = \"Trim\"{rest}")),
            "{written}"
        );
        assert_eq!(parse_profile(&written).unwrap(), p);
    }
    for rest in [
        ", icon = \"gear\"",
        ", picture = \"a-1f3a9c2e\"",
        ", from = 1",
        ", to = 1",
    ] {
        let e = of(rest).unwrap_err().to_string();
        assert!(e.contains("shows the amount"), "{rest}: {e}");
    }
}

/// A value on what has one, a second text on what's pressed, a text on all.
#[test]
fn what_a_screen_shows_fits_its_input() {
    let wrong = |from: &str, screen: &str| {
        let text = on(from, &format!("screen = {{ {screen} }}"));
        parse_profile(&text).map_or(1, |p| p.validate().len())
    };
    let (text, again, value) = (
        "text = \"a\"",
        "text = \"a\", again = { text = \"b\" }",
        "value = \"output\"",
    );
    for (from, fits) in [
        ("button = 1", [0, 0, 1]),
        ("hat = 1", [0, 0, 1]),
        ("axis = \"x\"", [0, 1, 0]),
    ] {
        assert_eq!([text, again, value].map(|s| wrong(from, s)), fits, "{from}");
    }
}

/// A key's data and its ring by their address, on "This key" too, in an LED action, a condition's light and a Screen's: read and
/// written back.
#[test]
fn a_keys_parts_read_and_write_back() {
    let parts = "{ this_key = \"data\" }, { this_key = \"ring\" }, { this_key = true }";
    let led = |led: &str| format!("{{ device = \"{DECK}\", led = \"{led}\" }}");
    let p = parse_profile(&on(
        "axis = \"rz\"",
        &format!(
            "screen = {{ on = {{ device = \"{DECK}\", button = 12 }}, value = \"output\", leds = [{{ targets = [{parts}], color = \"red\" }}] }}\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\
             when = [{{ device = \"{DEV}\", button = 2 }}]\nlight = [{{ targets = [{}], color = \"blue\" }}]\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", button = 3 }}\n[[stack.action]]\nto = {{ device = \"{DECK}\", led = \"key:9:data\", color = \"green\", off = \"red\" }}",
            led("key:20:ring")
        ),
    ))
    .unwrap();
    let targets = |lines: &[LedLine]| lines[0].targets().to_vec();
    let (.., screen) = p.screens().next().unwrap();
    assert_eq!(
        targets(&screen.light.off),
        [
            LedTarget::ThisKey(KeyPart::Data),
            LedTarget::ThisKey(KeyPart::Ring),
            LedTarget::THIS_KEY
        ]
    );
    let text = write_profile(&p);
    for kept in [parts, "led = \"key:20:ring\"", "led = \"key:9:data\""] {
        assert!(text.contains(kept), "{kept}: {text}");
    }
    assert_eq!(write_profile(&parse_profile(&text).unwrap()), text);
}

/// A part of a key is lit by an LED action, a condition's light or a Screen only: a mode's colors, a group and an app signal are
/// refused it, with why.
#[test]
fn a_keys_parts_have_no_place_elsewhere() {
    let refused = |e: String| assert!(e.contains("is a part of a key"), "{e}");
    for led in ["key:9:data", "key:9:ring"] {
        let leds = format!("leds = [{{ device = \"{DECK}\", led = \"{led}\", color = \"red\" }}]");
        refused(parse_profile(&header(&leds)).unwrap_err().to_string());
        let mode = format!("[[mode]]\nid = \"m1\"\nname = \"Combat\"\n{leds}\n");
        refused(parse_profile(&header(&mode)).unwrap_err().to_string());
        let group = format!(
            "[[led_group]]\nid = \"g1\"\nname = \"Weapons\"\ndevice = \"{DECK}\"\nleds = [\"{led}\"]\n"
        );
        refused(parse_profile(&header(&group)).unwrap_err().to_string());
    }
    for (this, says) in [
        ("\"dial\"", "use true"),
        ("1", "use true"),
        ("false", "needs its `led`"),
    ] {
        let line = format!("leds = [{{ targets = [{{ this_key = {this} }}], color = \"red\" }}]");
        let e = parse_profile(&on("button = 1", &line))
            .unwrap_err()
            .to_string();
        assert!(e.contains(says), "{this}: {e}");
    }
}
