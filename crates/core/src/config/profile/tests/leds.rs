//! LED actions.

use super::*;
use crate::led::{Color, LedState};

const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";

/// A one-line list's targets and look (the old, short form reads as one line).
fn one(lines: &[crate::profile::LedLine]) -> (&[crate::profile::LedTarget], &LedState) {
    match lines {
        [crate::profile::LedLine::Show { targets, show }] => (targets, show),
        other => panic!("not one line: {other:?}"),
    }
}

fn led_action(fields: &str) -> String {
    header(&format!(
        "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\n{fields}\n"
    ))
}

#[test]
fn led_actions_read_and_write_back() {
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nto = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"red\" }}\n\
         [[stack.action]]\nto = {{ device = \"{THROTTLE}\", led = \"slave:1\", color = \"#4080FF\", off = \"green\" }}\n\
         blink_ms = 500\nblink_off = \"white\"\ntoggle = true\n"
    ));
    let p = parse_profile(&text).unwrap();
    let actions = &p.stacks[0].actions;
    match &actions[0].kind {
        ActionKind::Led { lines, off, .. } => {
            let (targets, show) = one(lines);
            assert_eq!(
                crate::profile::LedTarget::list_text(targets.iter().copied()),
                "onboard:3"
            );
            assert_eq!(*show, LedState::Solid(Color::rgb(255, 0, 0)));
            assert!(off.is_empty(), "the baseline");
        }
        _ => panic!(),
    }
    match &actions[1].kind {
        ActionKind::Led {
            setup, lines, off, ..
        } => {
            assert!(setup.toggle);
            let show = one(lines).1;
            assert_eq!(
                *show,
                LedState::Blink {
                    color: Color::rgb(0x40, 0x80, 0xFF),
                    period: Period::Own(Duration::from_millis(500)),
                    between: Some(Color::rgb(255, 255, 255))
                }
            );
            assert_eq!(*one(off).1, LedState::Solid(Color::rgb(0, 255, 0)));
        }
        _ => panic!(),
    }
    let written = write_profile(&p);
    assert!(!written.contains("leds = ["), "the short form: {written}");
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
    assert_eq!(p.leds().len(), 2);
}

#[test]
fn an_led_actions_list_reads_and_writes_back() {
    const STICK: &str = "00000000-0000-0000-0000-000000000009";
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nto = {{ targets = [{{ device = \"{THROTTLE}\", led = \"onboard:3\" }}, \
         {{ device = \"{STICK}\", led = \"onboard:1\" }}], color = \"red\", off = \"blue\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let ActionKind::Led { lines, .. } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    let targets = one(lines).0;
    assert_eq!(targets.len(), 2);
    assert_ne!(targets[0].device(), targets[1].device(), "two devices");
    let written = write_profile(&p);
    assert!(written.contains("targets = ["), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
    assert_eq!(p.leds().len(), 2);
}

#[test]
fn an_led_actions_list_says_what_is_wrong() {
    for (to, says) in [
        ("targets = [], color = \"red\"".to_string(), "at least one"),
        (
            format!(
                "device = \"{THROTTLE}\", targets = [{{ device = \"{THROTTLE}\", led = \"onboard:3\" }}], color = \"red\""
            ),
            "no `device`, `led` or `group` beside it",
        ),
        (
            "targets = [{ led = \"onboard:3\" }], color = \"red\"".to_string(),
            "needs its `device`",
        ),
    ] {
        let text = header(&format!(
            "[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
             [[stack.action]]\nto = {{ {to} }}\n"
        ));
        let err = parse_profile(&text).unwrap_err().to_string();
        assert!(err.contains(says), "{to}: {err}");
    }
}

#[test]
fn led_actions_say_what_is_wrong() {
    let cases = [
        (
            "to = { led = \"onboard:3\", color = \"red\" }".to_string(),
            "needs its `device`",
        ),
        (
            format!("to = {{ device = \"{THROTTLE}\", led = \"onboard:3\" }}"),
            "needs its `color`",
        ),
        (
            format!("to = {{ device = \"{THROTTLE}\", led = \"panel:3\", color = \"red\" }}"),
            "unknown LED",
        ),
        (
            format!("to = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"pink\" }}"),
            "unknown color",
        ),
        (
            format!(
                "to = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"red\" }}\nblink_ms = 20"
            ),
            "`blink_ms`",
        ),
        (
            "to = { vjoy = 1, button = 1, color = \"red\" }".to_string(),
            "only apply to an LED",
        ),
        (
            format!(
                "to = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"red\", key = \"A\" }}"
            ),
            "nothing else",
        ),
        (
            format!(
                "to = {{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"red\" }}\ncurve = \"linear\""
            ),
            "only apply to axis actions",
        ),
    ];
    for (fields, expected) in cases {
        let all = problems(&led_action(&fields)).join("\n");
        assert!(all.contains(expected), "{fields}: {all}");
    }
}

#[test]
fn mode_leds_read_and_write_back() {
    let text = format!(
        "format = 1\n[profile]\nname = \"Test\"\n\
         leds = [{{ device = \"{THROTTLE}\", led = \"onboard:3\", color = \"white\" }}]\n\
         [[mode]]\nid = \"m1\"\nname = \"Missile\"\n\
         leds = [\n  {{ device = \"{THROTTLE}\", led = \"onboard:1\", color = \"purple\" }},\n  \
         {{ device = \"{THROTTLE}\", led = \"onboard:2\", color = \"red\", blink_ms = 400, blink_off = \"white\" }},\n]\n"
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.mode_leds.len(), 3);
    assert_eq!(p.mode_leds[0].mode, ModeId::DEFAULT);
    assert_eq!(p.mode_leds[1].mode, ModeId(1));
    assert_eq!(
        p.mode_leds[1].show,
        LedState::Solid(Color::rgb(128, 0, 255))
    );
    assert_eq!(p.leds().len(), 3);
    let written = write_profile(&p);
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
}

#[test]
fn mode_leds_say_what_is_wrong() {
    let led = |fields: &str| format!("{{ device = \"{THROTTLE}\", {fields} }}");
    let cases = [
        (
            led("led = \"onboard:1\", color = \"pink\""),
            "unknown color",
        ),
        (led("led = \"panel:1\", color = \"red\""), "unknown LED"),
        (
            led("led = \"onboard:1\", color = \"red\", blink_off = \"white\""),
            "needs `blink_ms`",
        ),
        (
            format!(
                "{}, {}",
                led("led = \"onboard:1\", color = \"red\""),
                led("led = \"onboard:1\", color = \"blue\"")
            ),
            "listed twice",
        ),
    ];
    for (leds, expected) in cases {
        let text = format!(
            "format = 1\n[profile]\nname = \"T\"\n[[mode]]\nid = \"m1\"\nname = \"Missile\"\nleds = [{leds}]\n"
        );
        let all = problems(&text).join("\n");
        assert!(
            all.contains(expected) && all.contains("mode \"Missile\""),
            "{leds}: {all}"
        );
    }
}

#[test]
fn led_sequences_read_and_write_back() {
    let text = format!(
        "format = 1\n[profile]\nname = \"Gear\"\n\
         leds = [{{ device = \"{THROTTLE}\", led = \"onboard:4\", sequence = \"Gear down\" }}]\n\
         [[led_sequence]]\nname = \"Gear down\"\n\
         steps = [{{ color = \"red\", blink_ms = 300, blink_off = \"white\", ms = 4000 }}, {{ color = \"green\" }}]\n\
         [[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nto = {{ device = \"{THROTTLE}\", led = \"onboard:3\", sequence = \"gear down\", off_sequence = \"Gear down\" }}\n\
         toggle = true\n"
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.led_sequences.len(), 1);
    assert_eq!(p.led_sequences[0].steps.len(), 2);
    assert_eq!(
        p.led_sequences[0].steps[0].length,
        Some(Duration::from_millis(4000))
    );
    assert_eq!(p.led_sequences[0].steps[1].length, None);
    let written = write_profile(&p);
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
}

#[test]
fn led_sequences_say_what_is_wrong() {
    let sequence = |steps: &str| {
        format!(
            "format = 1\n[profile]\nname = \"T\"\n[[led_sequence]]\nname = \"S\"\nsteps = [{steps}]\n"
        )
    };
    let cases = [
        (sequence(""), "no steps"),
        (
            sequence("{ color = \"red\" }, { color = \"green\" }"),
            "needs `ms`",
        ),
        (
            sequence("{ color = \"red\", ms = 100 }"),
            "the last step stays",
        ),
        (sequence("{ color = \"pink\" }"), "unknown color"),
        (
            sequence("{ color = \"red\", ms = 50 }, { color = \"green\" }"),
            "`ms` goes from 100 to 60000",
        ),
        (
            led_action(&format!(
                "to = {{ device = \"{THROTTLE}\", led = \"onboard:1\", sequence = \"Nope\" }}"
            )),
            "no LED sequence \"Nope\"",
        ),
        (
            led_action(&format!(
                "to = {{ device = \"{THROTTLE}\", led = \"onboard:1\", color = \"red\", sequence = \"S\" }}"
            )),
            "not both",
        ),
    ];
    for (text, expected) in cases {
        let all = problems(&text).join("\n");
        assert!(all.contains(expected), "{expected}: {all}");
    }
}

/// Groups (DESIGN.md "The LED canvas", points 5 and 13): this profile's own copy of the throttle's groups. A device's
/// own groups are the bindings'.
fn groups_profile() -> String {
    header(&format!(
        "own_led_groups = [\"{THROTTLE}\"]\n\
         leds = [{{ device = \"{THROTTLE}\", group = \"g3\", color = \"medium purple\" }}]\n\n\
         [[led_group]]\nid = \"g3\"\nname = \"Weapons\"\ndevice = \"{THROTTLE}\"\nleds = [\"onboard:1\", \"onboard:2\"]\ncopied_from = \"g1\"\n\n\
         [[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nto = {{ device = \"{THROTTLE}\", group = \"g3\", color = \"red\", off = \"dim green\" }}\n"
    ))
}

#[test]
fn led_groups_read_and_write_back() {
    use crate::profile::LedTarget;
    let p = parse_profile(&groups_profile()).unwrap();
    assert_eq!(p.led_groups.len(), 1);
    let g = &p.led_groups[0];
    assert_eq!((g.name.as_str(), g.leds.len()), ("Weapons", 2));
    assert_eq!(
        (g.origin, g.mounted),
        (Some(crate::profile::ItemId(1)), false)
    );
    assert!(p.owns_groups(g.device));
    let ActionKind::Led { lines, off, .. } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(
        *one(lines).0,
        [LedTarget::Group {
            device: g.device,
            id: g.id
        }]
    );
    assert_eq!(*one(off).1, LedState::Solid(Color::rgb(0, 85, 0)));
    assert!(p.mode_leds[0].target.is_group());
    let fire = crate::led::DeviceLed {
        device: g.device,
        led: "onboard:1".parse().unwrap(),
    };
    assert_eq!(p.group_of(fire).map(|g| g.name.as_str()), Some("Weapons"));
    assert_eq!(p.leds().len(), 2, "the group's LEDs, one by one");
    assert!(p.next_id > 3, "past the group's ID");

    let written = write_profile(&p);
    assert!(written.contains("[[led_group]]\nid = \"g3\""), "{written}");
    assert!(written.contains("copied_from = \"g1\""), "{written}");
    assert!(
        written.contains(&format!("own_led_groups = [\"{THROTTLE}\"]")),
        "{written}"
    );
    assert!(written.contains(&format!(
        "to = {{ device = \"{THROTTLE}\", group = \"g3\", color = \"red\", off = \"dim green\" }}"
    )));
    assert_eq!(parse_profile(&written).unwrap(), p);
    // A device's group (not this profile's copy): mounted, never written.
    let mut mounted = p.clone();
    mounted.led_groups[0].mounted = true;
    assert!(!write_profile(&mounted).contains("[[led_group]]"));
}

#[test]
fn led_group_mistakes_are_refused() {
    let base = groups_profile();
    let refused = |from: &str, to: &str, says: &str| {
        let text = base.replacen(from, to, 1);
        assert_ne!(text, base, "{from}");
        let err = parse_profile(&text).unwrap_err().to_string();
        assert!(err.contains(says), "{to}: {err}");
    };
    let on_throttle = format!("to = {{ device = \"{THROTTLE}\", group = \"g3\"");
    refused(
        &on_throttle,
        &format!("to = {{ device = \"{THROTTLE}\", group = \"g9\""),
        "no LED group \"g9\"",
    );
    refused(
        &on_throttle,
        "to = { group = \"g3\"",
        "a group needs its `device`",
    );
    refused("id = \"g3\"", "id = \"m3\"", "isn't an LED group ID");
    refused(
        "\n\n[[stack]]",
        &format!(
            "\n\n[[led_group]]\nid = \"g4\"\nname = \"Gear\"\ndevice = \"{THROTTLE}\"\nleds = [\"onboard:2\"]\n\n[[stack]]"
        ),
        "onboard:2 is in group \"Weapons\" already",
    );
    refused("name = \"Weapons\"", "name = \"\"", "needs a name");
    refused(
        &on_throttle,
        &format!("to = {{ device = \"{THROTTLE}\", led = \"onboard:1\", group = \"g3\""),
        "not both",
    );
}

/// A profile's own copy whose last group went: the device is still listed in `own_led_groups`, so a target naming a group
/// of that device is refused, not taken for one of the device's.
#[test]
fn an_empty_own_copy_still_refuses_a_missing_group() {
    let text = header(&format!(
        "own_led_groups = [\"{THROTTLE}\"]\n\n\
         [[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
         [[stack.action]]\nto = {{ device = \"{THROTTLE}\", group = \"g3\", color = \"red\" }}\n"
    ));
    let all = problems(&text).join("\n");
    assert!(all.contains("no LED group \"g3\" on that device"), "{all}");
}

#[test]
fn an_led_actions_lines_read_and_write_back() {
    let t = |s: &str| format!("{{ device = \"{THROTTLE}\", {s} }}");
    let text = led_action(&format!(
        "leds = [\n  {{ targets = [{}, {}], color = \"red\", blink = \"fast\" }},\n  {{ wait_ms = 4000 }},\n  \
         {{ targets = [{}], color = \"green\" }},\n  {{ targets = [{}], color = \"dim red\", blink = \"slow\", blink_off = \"white\" }},\n]\n\
         leds_off = [{{ targets = [{}], color = \"blue\", blink_ms = 250 }}]\ntoggle = true",
        t("led = \"onboard:3\""),
        t("led = \"onboard:4\""),
        t("led = \"onboard:3\""),
        t("led = \"onboard:5\""),
        t("led = \"onboard:3\""),
    ));
    let p = parse_profile(&text).unwrap();
    let ActionKind::Led {
        setup, lines, off, ..
    } = &p.stacks[0].actions[0].kind
    else {
        panic!()
    };
    assert!(setup.toggle);
    assert_eq!(lines.len(), 4);
    assert_eq!(
        lines[1],
        crate::profile::LedLine::Wait(Some(Duration::from_secs(4)), None)
    );
    assert!(
        matches!(one(off).1, LedState::Blink { period, .. } if *period == Period::Own(Duration::from_millis(250)))
    );
    let written = write_profile(&p);
    assert!(written.contains("blink = \"fast\""), "{written}");
    assert!(written.contains("blink = \"slow\""), "{written}");
    assert!(written.contains("leds_off = ["), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
}

#[test]
fn an_led_actions_lines_say_what_is_wrong() {
    let t = format!("{{ device = \"{THROTTLE}\", led = \"onboard:3\" }}");
    for (fields, says) in [
        (
            format!("leds = [{{ wait_ms = 100, targets = [{t}], color = \"red\" }}]"),
            "not both",
        ),
        (
            "leds = [{ color = \"red\" }]".to_string(),
            "needs its `targets`",
        ),
        (
            "leds = [{ wait_ms = 100 }]".to_string(),
            "at least one line",
        ),
        (
            format!("leds = [{{ targets = [{t}], color = \"red\" }}, {{ wait_ms = 0 }}]"),
            "`wait_ms` goes from 100 to 60000",
        ),
        (
            format!("leds = [{{ targets = [{t}], color = \"red\" }}, {{ wait_ms = 60001 }}]"),
            "`wait_ms` goes from 100 to 60000",
        ),
        (
            format!(
                "leds = [{{ targets = [{t}], color = \"red\" }}]\nto = {{ vjoy = 1, button = 1 }}"
            ),
            "no `to`",
        ),
        (
            format!(
                "leds = [{{ targets = [{t}], color = \"red\", blink = \"fast\", blink_ms = 300 }}]"
            ),
            "`blink` or `blink_ms`",
        ),
    ] {
        let err = parse_profile(&led_action(&fields)).unwrap_err().to_string();
        assert!(err.contains(says), "{fields}: {err}");
    }
}
