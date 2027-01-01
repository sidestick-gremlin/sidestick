use super::*;
use std::time::Duration;

use crate::axis::{AxisRange, Curve, Smoothing};
use crate::button::{ButtonSetup, Press, Pulse, PulseOn};
use crate::condition::Test;
use crate::config::ConfigError;
use crate::input::Axis;
use crate::input::Control;
use crate::output::{VJoyAxis, VJoyId};
use crate::profile::{ActionKind, ModeId, Switch, Zone, zone_input};
use crate::travel::Travel;

const EXAMPLE: &str = include_str!("../../../../../../docs/examples/profile.toml");
const RECIPES: &str = include_str!("../../../../../../docs/RECIPES.md");

/// Every snippet in the user's recipes is a valid piece of profile, with no warning.
#[test]
fn the_recipes_parse() {
    let mut snippets = 0;
    // A Windows checkout may have CRLF line ends.
    let recipes = RECIPES.replace("\r\n", "\n");
    for block in recipes.split("```toml\n").skip(1) {
        let snippet = block.split("```").next().unwrap();
        let p = parse_profile(&header(snippet))
            .unwrap_or_else(|e| panic!("{e:?}\nin this recipe:\n{snippet}"));
        assert!(
            p.warnings().is_empty(),
            "{:?}\nin this recipe:\n{snippet}",
            p.warnings()
        );
        snippets += 1;
    }
    assert!(snippets >= 10, "only {snippets} snippets found");
}

fn header(body: &str) -> String {
    format!("format = 2\n[profile]\nname = \"t\"\n{body}")
}

fn problems(text: &str) -> Vec<String> {
    match parse_profile(text) {
        Err(ConfigError::Invalid(p)) => p,
        other => panic!("expected Invalid, got {other:?}"),
    }
}

#[test]
fn the_example_profile_parses() {
    let p = parse_profile(EXAMPLE).unwrap();
    assert_eq!(p.name, "Star Citizen");
    assert_eq!(p.executables, ["**/StarCitizen/*/Bin64/StarCitizen.exe"]);
    assert_eq!(p.stacks.len(), 24);
    assert_eq!(
        p.leds().len(),
        5,
        "the LED examples: two actions, the profile's, Missile's, a Screen's key"
    );
    // In today's form (the GUI's): the gear's timed lists are its own lines, no named `[[led_sequence]]`.
    assert!(p.led_sequences.is_empty());
    assert_eq!(p.macros().count(), 2);
    // Modes: Combat and its child Missile, starting in Combat; the trigger has a Missile stack.
    assert_eq!(p.modes.len(), 2);
    assert_eq!(p.start_mode, ModeId(1));
    assert_eq!(p.stacks[19].mode, ModeId(2));
    // Combat's color picked, Missile's from the palette; the rudder listed, optional.
    assert_eq!(p.mode_color(ModeId(1)).to_string(), "#2FB39A");
    assert_eq!(p.mode_color(ModeId(2)), crate::profile::MODE_PALETTE[2]);
    assert_eq!(p.device_list.len(), 1);
    assert!(p.is_optional(p.device_list[0].id));
    assert!(p.devices().contains(&p.device_list[0].id));
    assert_eq!(
        p.stacks[20].actions[0].kind,
        ActionKind::Switch(Switch::Toggle(ModeId(2)))
    );
    // Precision mode: a second action on X, only while button 2 is held.
    assert_eq!(p.stacks[0].actions.len(), 2);
    assert_eq!(p.stacks[0].actions[1].when.list[0].test, Test::Held);
    // Y's precision curve, linked to the preset's shared condition: its list copied on the action.
    assert_eq!(p.shared.len(), 1);
    assert_eq!(p.stacks[1].actions[1].shared, Some(p.shared[0].id));
    assert_eq!(p.stacks[1].actions[1].when, p.shared[0].when);
    // A stack condition on the brake lever, through its zone "Brake pulled".
    let pulled = p.zone_named("Brake pulled").unwrap();
    let c = &p.stacks[5].when.list[0];
    assert_eq!(c.test, Test::Held);
    assert_eq!(
        c.input,
        crate::condition::Reads::Input(crate::profile::zone_input(pulled))
    );

    let ActionKind::Axis { setup, target } = &p.stacks[3].actions[0].kind else {
        panic!()
    };
    assert_eq!(setup.range, AxisRange::OneSided);
    assert_eq!(setup.deadzone.low_end(), 0.08);
    assert_eq!(
        target.vjoy(),
        Some(VJoyAxis {
            device: VJoyId(2),
            axis: Axis::Z
        })
    );

    let trigger = &p.stacks[4];
    assert_eq!(trigger.input.control, Control::Button(1));
    assert!(trigger.actions[0].enabled);
    assert!(!trigger.actions[1].enabled);
}

#[test]
fn written_profiles_read_back_the_same() {
    let p = parse_profile(EXAMPLE).unwrap();
    let written = write_profile(&p);
    assert_eq!(parse_profile(&written).unwrap(), p, "written:\n{written}");
}

#[test]
fn defaults_are_left_out_when_writing() {
    let p = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n",
    ))
    .unwrap();
    let written = write_profile(&p);
    for key in [
        "deadzone",
        "curve",
        "invert",
        "range",
        "enabled",
        "executables",
    ] {
        assert!(!written.contains(key), "{key} in:\n{written}");
    }
}

#[test]
fn integers_are_accepted_where_numbers_are_expected() {
    let p = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\ncurve = { points = [[-1, -1], [1, 1]] }\n",
    ));
    assert!(p.is_ok(), "{p:?}");
}

#[test]
fn format_version_is_checked_first() {
    assert!(matches!(
        parse_profile("[profile]\nname = \"t\""),
        Err(ConfigError::MissingFormat)
    ));
    // A newer file with fields we don't know: reported as a newer format, not as unknown fields.
    assert!(matches!(
        parse_profile("format = 3\n[profile]\nname = \"t\"\nfuture = true"),
        Err(ConfigError::UnsupportedFormat(3, 2))
    ));
}

#[test]
fn typos_are_syntax_errors_with_a_line() {
    let err = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\ndeadzon = { center = 0.1 }\n",
    ))
    .unwrap_err();
    let ConfigError::Syntax(e) = &err else {
        panic!("{err:?}")
    };
    assert!(e.to_string().contains("deadzon"), "{e}");
    assert!(e.span().is_some());
}

#[test]
fn every_problem_is_reported_with_where_it_is() {
    let found = problems(&header(
        "[[stack]]\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\", button = 1 }\n\
         [[stack]]\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"y\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\nrange = \"one-sided\"\n\
         deadzone = { center = 0.1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 3 }\ncurve = \"linear\"\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"y\" }\ncurve = { expo = 2.0 }\n",
    ));
    assert_eq!(found.len(), 4, "{found:#?}");
    assert!(found[0].starts_with("stack 1: `from` needs exactly one"));
    assert!(found[1].starts_with(
        "stack 2, action 1: a one-sided axis (brake lever, throttle) has no center deadzone"
    ));
    assert!(found[2].starts_with("stack 2, action 2: range, deadzone and curve only apply"));
    assert!(found[3].starts_with("stack 2, action 3: expo amount"));
}

#[test]
fn model_checks_point_at_the_right_stack() {
    let found = problems(&header(
        "[[stack]]\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\n\
         [[stack]]\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n\
         [[stack.action]]\nto = { vjoy = 17, button = 200 }\n",
    ));
    assert_eq!(found.len(), 3, "{found:#?}");
    assert!(found[0].starts_with("stack 2, action 1: vJoy button 200"));
    assert!(found[1].starts_with("stack 2, action 1: action kind doesn't match"));
    assert!(found[2].starts_with("stack 2, action 1: vJoy device 17"));
}

const DEV: &str = "0b1c2d3e-0000-4000-8000-000000000001";

mod axes;
mod brightness;
mod buttons;
mod conditions;
mod cycles;
mod games;
mod leds;
mod macros;
mod modes;
mod screens;
mod set_axis;
mod times;
mod typed_rename;
mod zones;
