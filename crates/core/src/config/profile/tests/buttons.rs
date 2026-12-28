//! Button setups, presses and toggles; keys and mouse.

use super::*;

#[test]
fn button_setups_read_and_write_back() {
    let text = header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\ninvert = true\n\
         [[stack.action]]\nto = { vjoy = 1, button = 2 }\npulse = \"both\"\n\
         [[stack.action]]\nto = { vjoy = 1, button = 3 }\ninvert = true\npulse = \"press\"\npulse_ms = 250\n",
    );
    let p = parse_profile(&text).unwrap();
    let setups: Vec<ButtonSetup> = p.stacks[0]
        .actions
        .iter()
        .map(|a| match a.kind {
            ActionKind::Button { setup, .. } => setup,
            _ => panic!(),
        })
        .collect();
    assert!(setups[0].invert && setups[0].pulse.is_none());
    assert_eq!(
        setups[1].pulse,
        Some(Pulse {
            on: PulseOn::Both,
            length: None
        })
    );
    assert_eq!(
        setups[2].pulse.unwrap().length,
        Some(Duration::from_millis(250))
    );
    let written = write_profile(&p);
    assert!(
        !written.contains("pulse_ms = 90"),
        "the default isn't written"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn presses_and_toggles_read_and_write_back() {
    let text = header(
        "[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\npress = \"short\"\n\
         [[stack.action]]\nto = { vjoy = 1, button = 2 }\npress = \"long\"\npress_ms = 500\ntoggle = true\n\
         [[stack.action]]\nswitch = { hard = \"m1\" }\npress = \"long\"\n",
    );
    let p = parse_profile(&text).unwrap();
    let actions = &p.stacks[0].actions;
    assert_eq!(actions[0].press, Press::Short(None));
    assert_eq!(
        actions[1].press,
        Press::Long(Some(Duration::from_millis(500)))
    );
    assert!(matches!(actions[1].kind, ActionKind::Button { setup, .. } if setup.toggle));
    assert_eq!(actions[2].press, Press::Long(None));
    let written = write_profile(&p);
    assert!(
        !written.contains("press_ms = 300"),
        "the default isn't written"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn presses_and_toggles_are_checked() {
    let found = problems(&header(
        "[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\ntoggle = true\npulse = \"press\"\n\
         [[stack.action]]\nto = { vjoy = 1, button = 2 }\npress = \"short\"\npulse = \"press\"\n\
         [[stack.action]]\nto = { vjoy = 1, button = 3 }\npress_ms = 400\n\
         [[stack.action]]\nswitch = { toggle = \"m1\" }\npress = \"long\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 2 }\n\
         [[stack.action]]\nswitch = { temporary = \"m1\" }\npress = \"short\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\npress = \"long\"\n",
    ));
    let expected = [
        "a toggle holds its output: no pulse",
        "a short press is already a click",
        "`press_ms` needs `press`",
        "a toggle switch reacts to every press for now",
        "a temporary switch on a short press would end at once",
        "`press` only applies to button actions and mode switches",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
}

#[test]
fn button_setups_are_checked() {
    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\npulse_ms = 100\n\
         [[stack.action]]\nto = { vjoy = 1, button = 2 }\npulse = \"press\"\npulse_ms = 0\n\
         [[stack.action]]\nswitch = \"parent\"\ninvert = true\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\npulse = \"press\"\n",
    ));
    assert_eq!(found.len(), 4, "{found:#?}");
    assert!(
        found[0].contains("`pulse_ms` needs `pulse`"),
        "{}",
        found[0]
    );
    assert!(found[1].contains("`pulse_ms` goes from 1"), "{}", found[1]);
    assert!(
        found[2].contains("a switch reads its button as it is"),
        "{}",
        found[2]
    );
    assert!(
        found[3].contains("pulse and toggle only apply to button actions"),
        "{}",
        found[3]
    );
}

#[test]
fn keys_and_mouse_read_and_write_back() {
    let text = header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { key = \"F1 + ctrl\" }\npulse = \"press\"\n\
         [[stack.action]]\nto = { key = \"a\" }\n\
         [[stack.action]]\nto = { mouse = \"Right\" }\npress = \"long\"\n\
         [[stack.action]]\nto = { mouse = \"wheel-up\" }\n",
    );
    let p = parse_profile(&text).unwrap();
    let written = write_profile(&p);
    assert!(
        written.contains("to = { key = \"LCtrl+F1\" }\npulse = \"press\""),
        "{written}"
    );
    assert!(written.contains("to = { key = \"A\" }"), "{written}");
    assert!(
        written.contains("to = { mouse = \"right\" }\npress = \"long\""),
        "{written}"
    );
    assert!(
        written.contains("to = { mouse = \"wheel-up\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn keys_and_mouse_are_checked() {
    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { key = \"Banana\" }\n\
         [[stack.action]]\nto = { key = \"F1\", vjoy = 1 }\n\
         [[stack.action]]\nto = { mouse = \"thumb\" }\n\
         [[stack.action]]\nto = { mouse = \"wheel-down\" }\ntoggle = true\n\
         [[stack.action]]\nto = { key = \"F2\" }\ncurve = \"linear\"\n",
    ));
    let expected = [
        "\"Banana\" isn't a key",
        "`to` is a vJoy output",
        "\"thumb\" isn't a mouse button",
        "a wheel step is a click per press",
        "only apply to axis actions",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
    // A key on an axis: the model check.
    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { key = \"F3\" }\n",
    ));
    assert!(
        found[0].starts_with("stack 1, action 1: action kind doesn't match the input"),
        "{found:#?}"
    );
}
