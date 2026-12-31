//! Game inputs, by name ([`crate::game`]): `{ game = …, value = … }` and `{ game = …, state = …, is = … }`.

use super::*;
use crate::game::{GameInput, GameInputs};
use crate::input::DeviceId;

const STICK: &str = "00000000-0000-0000-0000-000000000001";

fn game_profile() -> String {
    header(&format!(
        "[[stack]]\nfrom = {{ game = \"star-citizen\", state = \"gear\", is = \"deployed\" }}\n\
         [[stack.action]]\nto = {{ device = \"{STICK}\", led = \"onboard:1\", color = \"green\" }}\n\
         [[stack]]\nfrom = {{ game = \"star-citizen\", value = \"hull\" }}\n\
         [[stack.action]]\nzone = {{ id = \"z1\", name = \"Hull low\", in = [0, 25], range = \"one-sided\" }}\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\
         when = [{{ game = \"star-citizen\", state = \"gear\", is = \"retracted\" }}, {{ zone = \"z1\" }}]\n"
    ))
}

#[test]
fn game_inputs_read_by_name_and_write_back() {
    let p = parse_profile(&game_profile()).unwrap();
    let sc = DeviceId::game("star-citizen");
    assert_eq!(p.games.len(), 1);
    assert_eq!(p.games[0].device, sc);
    assert_eq!(p.stacks[0].input.device, sc);
    assert_eq!(p.stacks[0].input.control, Control::Button(1));
    assert_eq!(p.stacks[1].input.control, Control::Value(1));
    let gear_up = match &p.stacks[2].actions[0].when.list[0].input {
        crate::condition::Reads::Input(i) => *i,
        other => panic!("{other:?}"),
    };
    assert_eq!(gear_up.control, Control::Button(2));
    assert_eq!(
        p.game_name(gear_up).map(|(g, n)| (g.signature.as_str(), n)),
        Some((
            "star-citizen",
            GameInput::State {
                state: "gear",
                is: "retracted"
            }
        ))
    );
    let written = write_profile(&p);
    assert!(written.contains("from = { game = \"star-citizen\", value = \"hull\" }"));
    assert!(written.contains("game = \"star-citizen\", state = \"gear\", is = \"retracted\""));
    assert!(
        !written.contains(&sc.to_string()),
        "never its ID: {written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_game_input_named_wrong_is_refused() {
    let cases = [
        ("{ game = \"sc\" }", "needs `value"),
        ("{ value = \"hull\" }", "they need `game"),
        ("{ game = \"\", value = \"hull\" }", "they need `game"),
        (
            "{ game = \"sc\", value = \"hull\", state = \"gear\", is = \"up\" }",
            "needs `value",
        ),
        ("{ game = \"sc\", state = \"gear\" }", "needs `value"),
        ("{ game = \"sc\", value = \" \" }", "needs `value"),
        (
            "{ game = \"sc\", value = \"hull\", axis = \"x\" }",
            "by `game` and its name only",
        ),
    ];
    for (from, why) in cases {
        let p = problems(&header(&format!(
            "[[stack]]\nfrom = {from}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
        )));
        assert!(p.iter().any(|p| p.contains(why)), "{from}: {p:?}");
    }
}

#[test]
fn a_game_value_goes_to_no_vjoy_axis_and_is_read_through_a_zone() {
    let axis = problems(&header(
        "[[stack]]\nfrom = { game = \"sc\", value = \"hull\" }\n[[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n",
    ));
    assert!(!axis.is_empty(), "never sent to vJoy");
    let condition = problems(&header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n\
         when = [{{ game = \"sc\", value = \"hull\" }}]\n"
    )));
    assert!(
        condition
            .iter()
            .any(|p| p.contains("through one of its zones")),
        "{condition:?}"
    );
}

#[test]
fn a_game_device_id_written_by_hand_is_refused() {
    let id = DeviceId::game("star-citizen");
    let from = problems(&header(&format!(
        "[[stack]]\nfrom = {{ device = \"{id}\", button = 1 }}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    )));
    assert!(
        from.iter().any(|p| p.contains("a game device's")),
        "{from:?}"
    );
    let listed = problems(&header(&format!("[[device]]\nid = \"{id}\"\n")));
    assert!(
        listed.iter().any(|p| p.contains("a game device's")),
        "{listed:?}"
    );
}

#[test]
fn a_merge_reads_no_game_input() {
    let p = problems(&header(&format!(
        "[[merge]]\nid = \"mg1\"\nname = \"M\"\nhow = \"max\"\nfrom = [{{ game = \"sc\", value = \"hull\" }}, {{ device = \"{STICK}\", axis = \"x\" }}]\n"
    )));
    assert!(
        p.iter().any(|p| p.contains("no zone, merge or game input")),
        "{p:?}"
    );
}

/// A game input its profile doesn't name (a bug: inputs are added through `game_inputs`) is written so it can't
/// read back as another input: the file is refused, loudly.
#[test]
fn a_game_input_with_no_name_never_reads_back_as_another() {
    let mut p = parse_profile(&game_profile()).unwrap();
    p.games.clear();
    let written = write_profile(&p);
    assert!(parse_profile(&written).is_err(), "{written}");
}

/// A game input sends nothing: no vJoy, key or mode switch on a game state's stack, nor on a
/// zone of a game value (the hull's "under 25 %"); an LED is fine on both.
#[test]
fn a_game_input_sends_nothing() {
    let p = problems(&header(
        "[[stack]]\nfrom = { game = \"sc\", state = \"gear\", is = \"deployed\" }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\n\
         [[stack]]\nfrom = { game = \"sc\", value = \"hull\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Hull low\", in = [0, 25], range = \"one-sided\" }\n\
         [[stack]]\nfrom = { zone = \"z1\" }\n\
         [[stack.action]]\nto = { key = \"F1\" }\n",
    ));
    let sends: Vec<&String> = p
        .iter()
        .filter(|p| p.contains("a game input sends nothing"))
        .collect();
    assert_eq!(sends.len(), 2, "{p:?}");
    // A stick's zone, the same key: fine.
    let ok = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n\
         [[stack.action]]\nzone = {{ id = \"z1\", name = \"Low\", in = [0, 25], range = \"one-sided\" }}\n\
         [[stack]]\nfrom = {{ zone = \"z1\" }}\n\
         [[stack.action]]\nto = {{ key = \"F1\" }}\n"
    ));
    parse_profile(&ok).unwrap();
}

/// `[[game]]`: an add-on the profile uses, required unless `optional = true`, round-tripping even with no stack
/// reading it yet; never a physical member (no pre-map, bindings or missing block at Switch on).
#[test]
fn a_game_listed_is_a_member_required_or_optional() {
    let text = header(&format!(
        "[[device]]\nid = \"{STICK}\"\n\n[[game]]\nname = \"star-citizen\"\noptional = true\n\n[[game]]\nname = \"msfs\"\n"
    ));
    let p = parse_profile(&text).unwrap();
    let sc = DeviceId::game("star-citizen");
    let msfs = DeviceId::game("msfs");
    assert_eq!(p.addons(), [sc, msfs].into_iter().collect());
    assert!(p.is_optional(sc));
    assert!(!p.is_optional(msfs), "required by default");
    assert!(!p.members().contains(&sc) && !p.devices().contains(&sc));
    let written = write_profile(&p);
    assert!(
        written.contains("[[game]]\nname = \"star-citizen\"\noptional = true\n"),
        "{written}"
    );
    assert!(written.contains("[[game]]\nname = \"msfs\"\n"));
    assert!(
        !written.contains(&format!("id = \"{sc}\"")),
        "never a [[device]]"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // A game read by a stack is an add-on of the profile too, listed or not.
    assert!(
        parse_profile(&game_profile())
            .unwrap()
            .addons()
            .contains(&sc)
    );
}

#[test]
fn a_game_listed_twice_or_unnamed_is_refused() {
    let twice = problems(&header(
        "[[game]]\nname = \"sc\"\n[[game]]\nname = \"sc\"\n",
    ));
    assert!(
        twice.iter().any(|p| p.contains("listed twice")),
        "{twice:?}"
    );
    let unnamed = problems(&header("[[game]]\nname = \" \"\n"));
    assert!(
        unnamed.iter().any(|p| p.contains("a name is needed")),
        "{unnamed:?}"
    );
}

/// The GUI's copy: a game's inputs numbered in its add-on's list order, whatever order the file names them
/// in; a name the list doesn't have after them; a game the profile doesn't read stays out.
#[test]
fn a_seeded_profile_numbers_game_inputs_in_the_add_ons_order() {
    let mut seed = GameInputs::new("star-citizen");
    seed.value("fuel");
    seed.value("hull");
    seed.state("gear", "retracted");
    seed.state("gear", "deployed");
    let other = GameInputs::new("elite");
    let text = game_profile();
    let p = crate::config::parse_profile_seeded(&text, &[seed, other]).unwrap();
    assert_eq!(p.games.len(), 1, "elite isn't read: not added");
    let g = &p.games[0];
    assert_eq!(g.values, ["fuel", "hull"]);
    assert_eq!(
        g.states[..2],
        [
            ("gear".into(), "retracted".into()),
            ("gear".into(), "deployed".into())
        ]
    );
    assert_eq!(
        p.stacks[1].input.control,
        Control::Value(2),
        "hull: the list's second"
    );
    assert_eq!(
        p.stacks[0].input.control,
        Control::Button(2),
        "gear deployed"
    );
    // Written back: by name only, the same file as unseeded.
    assert_eq!(
        write_profile(&p),
        write_profile(&parse_profile(&text).unwrap())
    );
}

/// One numbering: seeded, the profile numbers the add-on's whole list, but what it reads is the
/// same names the unseeded parse numbered, the inputs fed before.
#[test]
fn a_seeded_profile_reads_the_names_it_names_only() {
    let mut seed = GameInputs::new("star-citizen");
    seed.value("fuel");
    seed.value("hull");
    seed.value("shields");
    for is in ["retracted", "deploying", "deployed", "retracting"] {
        seed.state("gear", is);
    }
    let text = game_profile();
    let seeded = crate::config::parse_profile_seeded(&text, &[seed]).unwrap();
    let plain = parse_profile(&text).unwrap();
    let names = |p: &crate::profile::Profile| {
        let mut n: Vec<String> = (p.game_reads().into_iter())
            .map(|i| format!("{:?}", p.game_name(i).unwrap().1))
            .collect();
        n.sort();
        n
    };
    let every: Vec<String> = {
        let mut n: Vec<String> = (plain.games[0].inputs())
            .map(|(_, name)| format!("{name:?}"))
            .collect();
        n.sort();
        n
    };
    assert_eq!(names(&seeded), every, "the names the profile names");
    assert_eq!(names(&plain), every);
    assert_eq!(seeded.game_reads().len(), 3, "of the seed's 7");
    assert!(
        (seeded.game_reads().iter()).all(|i| i.device == DeviceId::game("star-citizen")),
        "game inputs only, not the stick's button"
    );
}

/// One numbering, end to end: a seeded profile reading the gear in a condition only (no stack on it) gets the gear fed
/// by the link, on the number its condition reads.
#[test]
fn a_condition_on_a_seeded_game_state_is_fed() {
    let mut seed = GameInputs::new("star-citizen");
    seed.value("hull");
    for is in ["retracted", "deploying", "deployed", "retracting"] {
        seed.state("gear", is);
    }
    let p = crate::config::parse_profile_seeded(&game_profile(), &[seed]).unwrap();
    let gear_up = match &p.stacks[2].actions[0].when.list[0].input {
        crate::condition::Reads::Input(i) => *i,
        other => panic!("{other:?}"),
    };
    let mut link = crate::game::link::GameLink::default();
    for line in [
        "hello 1 star-citizen",
        "value hull 0 100",
        "state gear retracted deploying deployed retracting",
        "set gear retracted",
    ] {
        link.line(line, std::time::Duration::ZERO).unwrap();
    }
    let reads = p.game_reads();
    assert!(reads.contains(&gear_up), "{reads:?}");
    let mut out = crate::eval::InputState::new();
    link.feed(
        &p.games[0],
        reads.iter().map(|i| i.control),
        std::time::Duration::ZERO,
        &mut out,
    );
    assert_eq!(
        out.get(&gear_up),
        Some(&crate::input::InputValue::Button(true))
    );
}

/// A game number and its zones in the file: `number = …`, `at_least` / `at_most` in a `unit`, an optional `margin`.
#[test]
fn a_game_number_and_its_zones_read_and_write_back() {
    let text = header(
        "[[stack]]\nfrom = { game = \"msfs\", number = \"airspeed\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Fast\", at_least = 250, unit = \"knots\", margin = 5 }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"Band\", at_least = 120.5, at_most = 140, unit = \"knots\" }\n",
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.stacks[0].input.control, Control::Number(1));
    assert_eq!(p.zones[0].unit.as_deref(), Some("knots"));
    let ActionKind::Zone(z) = p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(
        z.number,
        Some(crate::profile::NumberRange {
            low: Some(250.0),
            high: None,
            margin: Some(5.0)
        })
    );
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let written = write_profile(&p);
    assert!(written.contains("from = { game = \"msfs\", number = \"airspeed\" }"));
    assert!(
        written.contains("at_least = 250, unit = \"knots\", margin = 5 }"),
        "{written}"
    );
    assert!(written.contains("at_least = 120.5, at_most = 140, unit = \"knots\" }"));
    assert_eq!(parse_profile(&written).unwrap(), p);
    // No add-on's list here (unseeded): no unit to type a new zone in (Z15).
    use crate::stack_edit::{NewAction, NewZoneAction, StackEdit, StackEditError};
    let mut edited = p.clone();
    let at = edited.stack_at(0).unwrap();
    assert_eq!(
        edited.edit_stack(
            at,
            StackEdit::Add(NewAction::Zone(NewZoneAction::Led(led())))
        ),
        Err(StackEditError::NoUnit)
    );
    // The "new zone" of a condition makes a % zone: never on a number.
    let speed = p.stacks[0].input;
    let (low, high) = (crate::travel::Travel(0.0), crate::travel::Travel(50.0));
    assert_eq!(
        edited.new_zone_here(crate::profile::ModeId::DEFAULT, speed, "New", low, high),
        Err(StackEditError::DoesNotFit)
    );
    assert_eq!(edited, p);
}

/// A number zone with no range yet (the zone panel's fresh zone): read, never on, written back as it was.
#[test]
fn a_number_zone_with_no_range_yet_reads_and_writes_back() {
    let text = header(
        "[[stack]]\nfrom = { game = \"msfs\", number = \"airspeed\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"New\", unit = \"knots\" }\n",
    );
    let p = parse_profile(&text).unwrap();
    let ActionKind::Zone(z) = p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(z.number, Some(crate::profile::NumberRange::EMPTY));
    assert_eq!(p.number_margin(p.stacks[0].input, &z), None, "never on");
    let written = write_profile(&p);
    assert!(
        written.contains("zone = { id = \"z1\", name = \"New\", unit = \"knots\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

/// The zone panel's edits on a number zone: a new one in the add-on's unit with no range, its range and margin, and "Use
/// km/h" (Z13).
#[test]
fn a_number_zone_is_added_and_edited() {
    use crate::profile::NumberRange;
    use crate::stack_edit::{NewAction, NewZoneAction, StackEdit, StackEditError};
    let text = header("[[stack]]\nfrom = { game = \"msfs\", number = \"airspeed\" }\n");
    let mut seed = crate::game::GameInputs::new("msfs");
    seed.number("airspeed");
    seed.numbers[0].unit = Some("knots".into());
    seed.numbers[0].margin = Some(5.0);
    let mut p = crate::config::parse_profile_seeded(&text, &[seed]).unwrap();
    let at = p.stack_at(0).unwrap();
    let edit = |p: &mut Profile, e| p.edit_stack(at, e);
    edit(
        &mut p,
        StackEdit::Add(NewAction::Zone(NewZoneAction::Led(led()))),
    )
    .unwrap();
    assert_eq!(p.zones[0].unit.as_deref(), Some("knots"));
    let zone = |p: &Profile| match p.stacks[0].actions[0].kind {
        ActionKind::Zone(z) => z,
        _ => panic!(),
    };
    assert_eq!(zone(&p).number, Some(NumberRange::EMPTY));
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let above = NumberRange {
        low: Some(250.0),
        high: None,
        margin: None,
    };
    edit(
        &mut p,
        StackEdit::NumberRange {
            action: 0,
            range: above,
        },
    )
    .unwrap();
    assert_eq!(zone(&p).number, Some(above));
    assert_eq!(p.number_margin(p.stacks[0].input, &zone(&p)), Some(5.0));
    for bad in [
        NumberRange {
            low: Some(3.0),
            high: Some(2.0),
            margin: None,
        },
        NumberRange {
            low: Some(f64::NAN),
            ..above
        },
        NumberRange {
            margin: Some(-1.0),
            ..above
        },
    ] {
        assert_eq!(
            edit(
                &mut p,
                StackEdit::NumberRange {
                    action: 0,
                    range: bad
                }
            ),
            Err(StackEditError::BadRange)
        );
    }
    // Z13: the add-on now says km/h; "Use km/h" takes its unit, the numbers kept.
    p.games[0].numbers[0].unit = Some("km-per-hour".into());
    assert_eq!(
        p.wrong_unit(p.stacks[0].input, &zone(&p)),
        Some("km-per-hour")
    );
    assert_eq!(p.number_margin(p.stacks[0].input, &zone(&p)), None);
    edit(
        &mut p,
        StackEdit::ZoneUnit {
            action: 0,
            unit: "km-per-hour".into(),
        },
    )
    .unwrap();
    assert_eq!(p.wrong_unit(p.stacks[0].input, &zone(&p)), None);
    assert_eq!(zone(&p).number, Some(above), "no conversion");
    assert_eq!(
        edit(
            &mut p,
            StackEdit::ZoneUnit {
                action: 0,
                unit: "Km/h!".into()
            }
        ),
        Err(StackEditError::NotAZone)
    );
    let written = write_profile(&p);
    assert!(
        written.contains("at_least = 250, unit = \"km-per-hour\" }"),
        "{written}"
    );
    // A zone with no action, for a condition: its stack there, empty.
    edit(
        &mut p,
        StackEdit::Add(NewAction::Zone(NewZoneAction::Empty)),
    )
    .unwrap();
    assert_eq!(p.zones.len(), 2);
    let input = crate::profile::zone_input(1);
    assert!((p.stacks.iter().filter(|s| s.input == input)).all(|s| s.actions.is_empty()));
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    assert_eq!(parse_profile(&write_profile(&p)).unwrap().zones.len(), 2);
}

#[test]
fn a_number_zone_written_wrong_is_refused() {
    let zone = |z: &str, from: &str| {
        header(&format!(
            "[[stack]]\nfrom = {from}\n[[stack.action]]\nzone = {{ id = \"z1\", name = \"Z\", {z} }}\n"
        ))
    };
    let number = "{ game = \"msfs\", number = \"airspeed\" }";
    for (z, why) in [
        ("at_least = 300, at_most = 200, unit = \"knots\"", "below"),
        ("at_least = 1, unit = \"knots\", margin = -1", "margin"),
        ("at_least = 1, unit = \"Knots!\"", "key word"),
        ("at_least = 1, unit = \"knots\", in = [0, 10]", "no `in`"),
        ("in = [0, 10], margin = 2", "game number"),
    ] {
        let e = parse_profile(&zone(z, number)).unwrap_err().to_string();
        assert!(e.contains(why), "{z}: {e}");
    }
    // A number zone on an axis, a % zone on a number: the check refuses them.
    let on_axis = zone(
        "at_least = 1, unit = \"knots\"",
        &format!("{{ device = \"{STICK}\", axis = \"x\" }}"),
    );
    let refused = |text: &str| parse_profile(text).map_or(true, |p| !p.validate().is_empty());
    assert!(refused(&on_axis));
    assert!(refused(&zone("in = [0, 10]", number)));
    // A condition reads a number through a zone, never itself.
    let when = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n\
         when = [{{ game = \"msfs\", number = \"airspeed\" }}]\n"
    ));
    assert!(parse_profile(&when).is_err());
}

/// An LED to light: what a game input's zone starts with (a game's input only shows).
fn led() -> crate::profile::LedTarget {
    crate::profile::LedTarget::Led(crate::led::DeviceLed {
        device: DeviceId(uuid::Uuid::from_u128(1)),
        led: "onboard:1".parse().unwrap(),
    })
}

/// A command of the user's a button sends is carried as its name is (`[[typed]]` with `sends = "event"`): another PC's
/// "Add it" needs it; one this PC has but no button sends isn't.
#[test]
fn a_profile_carries_the_commands_of_the_users_it_sends() {
    use crate::game::typed::{TypedKind, TypedName};
    let text = header(&format!(
        "[[typed]]\ngame = \"msfs\"\nname = \"GEAR_TOGGLE\"\nsends = \"event\"\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", name = \"GEAR_TOGGLE\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    assert_eq!(
        p.games[0].typed[0].def,
        TypedName::new(
            "GEAR_TOGGLE",
            None,
            TypedKind::Command(crate::game::addon::Mark::OneShot)
        )
    );
    let written = write_profile(&p);
    assert!(
        written.contains("[[typed]]\ngame = \"msfs\"\nname = \"GEAR_TOGGLE\"\nsends = \"event\"\n"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    let mut seed = GameInputs::new("msfs");
    seed.add_typed(
        &TypedName::new(
            "FLAPS_UP",
            None,
            TypedKind::Command(crate::game::addon::Mark::OneShot),
        ),
        true,
    );
    let p = crate::config::parse_profile_seeded(&text, &[seed]).unwrap();
    assert!(
        !write_profile(&p).contains("FLAPS_UP"),
        "not sent: not carried"
    );
}

/// "Type a name" (point 5): a profile carries the definitions of the names of the user's it reads (`[[typed]]`), read
/// back as a copy (not this PC's); this PC's, seeded, wins; one it doesn't read isn't written.
#[test]
fn a_profile_carries_the_names_of_the_users_it_reads() {
    use crate::game::typed::{TypedKind, TypedName, TypedValue};
    let lever = |down: f64| {
        TypedName::new(
            "L:XMLVAR_Gear_Lever",
            None,
            TypedKind::Values(vec![
                TypedValue {
                    at: 0.0,
                    is: "Up".into(),
                },
                TypedValue {
                    at: down,
                    is: "Down".into(),
                },
            ]),
        )
    };
    let text = header(&format!(
        "[[typed]]\ngame = \"msfs\"\nname = \"L:XMLVAR_Gear_Lever\"\nvalues = [{{ at = 0, is = \"Up\" }}, {{ at = 2, is = \"Down\" }}]\n\n\
         [[stack]]\nfrom = {{ game = \"msfs\", state = \"L:XMLVAR_Gear_Lever\", is = \"Down\" }}\n\
         [[stack.action]]\nto = {{ device = \"{STICK}\", led = \"onboard:1\", color = \"green\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let g = &p.games[0];
    assert_eq!(g.typed.len(), 1);
    assert!(!g.typed[0].here, "a copy");
    assert_eq!(g.typed[0].def, lever(2.0));
    assert_eq!(
        p.stacks[0].input.control,
        Control::Button(2),
        "Down: its second value"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("[[typed]]\ngame = \"msfs\"\nname = \"L:XMLVAR_Gear_Lever\"\nvalues = [{ at = 0.0, is = \"Up\" }, { at = 2.0, is = \"Down\" }]\n"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // This PC's own, seeded: it wins, and the next save carries it.
    let mut seed = GameInputs::new("msfs");
    seed.add_typed(&lever(1.0), true);
    let unused = TypedName::new("L:Other", None, TypedKind::Plain);
    seed.add_typed(&unused, true);
    let p = crate::config::parse_profile_seeded(&text, &[seed]).unwrap();
    let t = p.games[0].typed("L:XMLVAR_Gear_Lever").unwrap();
    assert!(t.here && t.def == lever(1.0));
    let written = write_profile(&p);
    assert!(written.contains("{ at = 1.0, is = \"Down\" }"));
    assert!(!written.contains("L:Other"), "not read: not carried");
    // A copy named as one of the add-on's own: never taken, its own kept (unit, margin), never carried.
    let mut seed = GameInputs::new("msfs");
    seed.number("flaps");
    seed.numbers[0].unit = Some("notch".into());
    seed.numbers[0].margin = Some(1.0);
    let own = header(
        "[[typed]]\ngame = \"msfs\"\nname = \"flaps\"\n\n[[stack]]\nfrom = { game = \"msfs\", number = \"flaps\" }\n",
    );
    let p = crate::config::parse_profile_seeded(&own, &[seed]).unwrap();
    let g = &p.games[0];
    assert!(g.typed.is_empty(), "{:?}", g.typed);
    assert_eq!(g.numbers.len(), 1);
    assert_eq!(g.numbers[0].unit.as_deref(), Some("notch"));
    assert_eq!(g.numbers[0].margin, Some(1.0));
    assert!(!write_profile(&p).contains("[[typed]]"));
    // Wrong: no game, both values and a range.
    for (bad, says) in [
        ("[[typed]]\nname = \"A\"\n", "its `game` is needed"),
        (
            "[[typed]]\ngame = \"msfs\"\nname = \"A\"\nrange = [0, 1]\nvalues = [{ at = 0, is = \"x\" }]\n",
            "not both",
        ),
        (
            "[[typed]]\ngame = \"msfs\"\nname = \"A\"\n[[typed]]\ngame = \"msfs\"\nname = \"A\"\n",
            "twice",
        ),
    ] {
        let p = problems(&header(bad));
        assert!(p.iter().any(|p| p.contains(says)), "{bad}: {p:?}");
    }
}

/// A game command (IDEAS.md "Output to the game"): a button action with every behavior, `send` written only when not
/// the default, read back the same; its add-on the profile's as a game input's is (started, listed, "used by").
#[test]
fn a_game_command_round_trips() {
    use crate::game::command::{GameCommand, SendOn};
    use crate::game::value::Act;
    use crate::profile::ActionKind;
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", command = \"gear_toggle\" }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", command = \"flaps_incr\" }}\nsend = \"on-and-off\"\ntoggle = true\n"
    ));
    let p = parse_profile(&text).unwrap();
    let kinds: Vec<&ActionKind> = p.stacks[0].actions.iter().map(|a| &a.kind).collect();
    assert!(
        matches!(kinds[0], ActionKind::Game { command, act: Act::Send(SendOn::On), setup }
        if *command == GameCommand::new("msfs", "gear_toggle").unwrap() && !setup.toggle)
    );
    assert!(
        matches!(kinds[1], ActionKind::Game { act: Act::Send(SendOn::OnAndOff), setup, .. } if setup.toggle)
    );
    // Sent to, never added: away, not in the profile (P22: as a device).
    assert!(!p.addons().contains(&DeviceId::game("msfs")));
    assert!(
        p.addons_away().contains(&DeviceId::game("msfs")),
        "the command's add-on isn't added: away"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("to = { game = \"msfs\", command = \"gear_toggle\" }"),
        "{written}"
    );
    assert_eq!(
        written.matches("send = ").count(),
        1,
        "the default isn't written: {written}"
    );
    assert_eq!(parse_profile(&written).unwrap().stacks, p.stacks);
}

/// A command of the user's by the game's own name (`name`): read and written back as such, never
/// taken for a listed key; `command` and `name` together refused.
#[test]
fn a_typed_game_command_round_trips() {
    use crate::game::command::GameCommand;
    use crate::profile::ActionKind;
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", name = \"GEAR_TOGGLE\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    assert!(
        matches!(&p.stacks[0].actions[0].kind, ActionKind::Game { command, .. }
        if *command == GameCommand::typed("msfs", "GEAR_TOGGLE").unwrap() && command.typed)
    );
    let written = write_profile(&p);
    assert!(
        written.contains("to = { game = \"msfs\", name = \"GEAR_TOGGLE\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap().stacks, p.stacks);
    let both = text.replace(
        "name = \"GEAR_TOGGLE\"",
        "command = \"gear_toggle\", name = \"GEAR_TOGGLE\"",
    );
    assert!(
        problems(&both).iter().any(|p| p.contains("not both")),
        "{:?}",
        problems(&both)
    );
}

/// What a game command refuses: half of it, another output beside it, axis settings, a word `send` doesn't know,
/// `send` on another action, a key that isn't one; and on a game's own input (it sends nothing).
#[test]
fn a_game_command_refuses() {
    let stick = |action: &str| {
        problems(&header(&format!(
            "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n[[stack.action]]\n{action}\n"
        )))
    };
    for (action, says) in [
        ("to = { game = \"msfs\" }", "both"),
        ("to = { command = \"gear\" }", "both"),
        (
            "to = { game = \"msfs\", command = \"gear\", vjoy = 1, button = 1 }",
            "alone in `to`",
        ),
        (
            "to = { game = \"msfs\", command = \"gear\" }\ncurve = \"linear\"",
            "axis actions",
        ),
        (
            "to = { game = \"msfs\", command = \"gear\" }\nsend = \"both\"",
            "`send` is",
        ),
        (
            "to = { vjoy = 1, button = 1 }\nsend = \"on\"",
            "game command's only",
        ),
        ("to = { game = \"msfs\", command = \"GEAR\" }", "a key is"),
    ] {
        let p = stick(action);
        assert!(p.iter().any(|p| p.contains(says)), "{action}: {p:?}");
    }
    let p = problems(&header(
        "[[stack]]\nfrom = { game = \"sc\", state = \"gear\", is = \"deployed\" }\n\
         [[stack.action]]\nto = { game = \"sc\", command = \"gear_up\" }\n",
    ));
    assert!(
        p.iter().any(|p| p.contains("a game input sends nothing")),
        "{p:?}"
    );
}

/// A game's axis (output to the game, its axes): an axis action with every axis setting, read back the same; its add-on
/// the profile's.
#[test]
fn a_game_axis_round_trips() {
    use crate::game::command::GameAxis;
    use crate::profile::{ActionKind, AxisTarget};
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", game_axis = \"throttle\" }}\ninvert = true\nrange = \"one-sided\"\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"y\" }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", game_axis = \"elevator\" }}\npart = [50, 100]\n"
    ));
    let p = parse_profile(&text).unwrap();
    let ActionKind::Axis { setup, target } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(
        *target,
        AxisTarget::Game(GameAxis::new("msfs", "throttle").unwrap())
    );
    assert!(setup.invert);
    assert!(
        p.stacks[1].actions[0].part.is_some(),
        "a part, as a vJoy axis's"
    );
    assert!(
        p.addons_away().contains(&DeviceId::game("msfs")),
        "sent to, never added: away (P22)"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("to = { game = \"msfs\", game_axis = \"throttle\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap().stacks, p.stacks);
}

/// What a game's axis refuses: half of it, another output beside it, button settings, `send`, `press`, a key that isn't
/// one; on a button, an axis action's error.
#[test]
fn a_game_axis_refuses() {
    let on = |control: &str, action: &str| {
        problems(&header(&format!(
            "[[stack]]\nfrom = {{ device = \"{STICK}\", {control} }}\n\n[[stack.action]]\n{action}\n"
        )))
    };
    for (action, says) in [
        ("to = { game_axis = \"throttle\" }", "both"),
        (
            "to = { game = \"msfs\", game_axis = \"throttle\", command = \"gear\" }",
            "alone in `to`",
        ),
        (
            "to = { game = \"msfs\", game_axis = \"throttle\", vjoy = 1 }",
            "alone in `to`",
        ),
        (
            "to = { game = \"msfs\", game_axis = \"throttle\" }\ntoggle = true",
            "button actions",
        ),
        (
            "to = { game = \"msfs\", game_axis = \"throttle\" }\nsend = \"on\"",
            "game command's only",
        ),
        (
            "to = { game = \"msfs\", game_axis = \"A|B\" }",
            "BadCharacter",
        ),
    ] {
        let p = on("axis = \"x\"", action);
        assert!(p.iter().any(|p| p.contains(says)), "{action}: {p:?}");
    }
    let p = on(
        "button = 1",
        "to = { game = \"msfs\", game_axis = \"throttle\" }",
    );
    assert!(!p.is_empty(), "an axis action on a button");
}

/// Commands in macros (IDEAS.md "Held commands", call 3): a step `{ game = …, command = … }` or `name = …` (one of the
/// user's), tapped or held as a group, written back the same; a held typed command's copy carries its mark, so "Add it"
/// on another PC brings it (K14). Nothing else beside them in a step.
#[test]
fn a_macro_step_sends_a_command_and_a_typed_copy_carries_its_mark() {
    use crate::game::addon::Mark;
    use crate::game::typed::TypedKind;
    use crate::macros::Target;
    let text = header(&format!(
        "[[typed]]\ngame = \"msfs\"\nname = \"ELEV_TRIM_UP\"\nsends = \"event\"\nmark = \"while-held\"\n\n\
         [[macro]]\nname = \"Gear and trim\"\nsteps = [\n  {{ game = \"msfs\", command = \"gear_toggle\" }},\n  \
         {{ down = {{ game = \"msfs\", name = \"ELEV_TRIM_UP\" }} }},\n  {{ wait_ms = 200 }},\n  \
         {{ up = {{ game = \"msfs\", name = \"ELEV_TRIM_UP\" }} }},\n]\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ macro = \"Gear and trim\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let targets: Vec<&Target> = p.macros().flat_map(crate::macros::Macro::targets).collect();
    assert!(matches!(targets[0], Target::Game(c, _) if c.name == "gear_toggle" && !c.typed));
    assert!(matches!(targets[1], Target::Game(c, _) if c.name == "ELEV_TRIM_UP" && c.typed));
    assert_eq!(
        p.games[0].typed[0].def.kind,
        TypedKind::Command(Mark::WhileHeld)
    );
    let written = write_profile(&p);
    assert!(written.contains("mark = \"while-held\"\n"), "{written}");
    assert!(
        written.contains("{ game = \"msfs\", command = \"gear_toggle\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // A step sending a command and pressing something else, or a mark on a name that's read: refused.
    for bad in [
        "{ game = \"msfs\", command = \"gear_toggle\", key = \"G\" }",
        "{ game = \"msfs\" }",
        "{ game = \"msfs\", command = \"gear_toggle\", name = \"GEAR_TOGGLE\" }",
    ] {
        let text = header(&format!(
            "[[macro]]\nname = \"Bad\"\nsteps = [{bad}]\n\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
             [[stack.action]]\nto = {{ macro = \"Bad\" }}\n"
        ));
        assert!(parse_profile(&text).is_err(), "{bad}");
    }
    let marked_read =
        header("[[typed]]\ngame = \"msfs\"\nname = \"L:LEVER\"\nmark = \"holdable\"\n");
    assert!(
        parse_profile(&marked_read).is_err(),
        "a mark is a command's only"
    );
}

/// P22: a macro (or a cycle row) sending to an add-on not in the profile makes it away, as a button action does.
#[test]
fn a_macro_sending_to_an_add_on_not_in_makes_it_away() {
    let text = header(&format!(
        "[[macro]]\nname = \"Gear\"\nsteps = [{{ game = \"msfs\", command = \"gear_toggle\" }}]\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ macro = \"Gear\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    assert!(p.addons_away().contains(&DeviceId::game("msfs")));
    assert_eq!(
        crate::go::addons_away(&p).len(),
        1,
        "a finding, with its place"
    );
}

/// Value commands (IDEAS.md, point 13): the choice is the word beside the command, in an action, a step and a row alike;
/// written back the same. An axis by its event, an old key still read.
#[test]
fn a_value_round_trips() {
    let steps = "steps = [{ game = \"msfs\", name = \"FLAPS_SET\", set = 33 }, { game = \"msfs\", name = \"HEADING\", step = -5, wrap = true }]";
    let text = header(&format!(
        "[[macro]]\nname = \"M\"\n{steps}\n\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", name = \"FLAPS_SET\", set = 33.5 }}\nsend = \"on-release\"\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", name = \"BRAKE\", hold = 60 }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", name = \"HEADING\", step = -5, wrap = true }}\n\n\
         [[stack.action]]\nto = {{ macro = \"M\" }}\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\n[[stack.action]]\nrows = [\n  \
         {{ steps = [{{ game = \"msfs\", name = \"FLAPS_SET\", set = 0 }}] }},\n  \
         {{ steps = [{{ game = \"msfs\", name = \"TRIM\", step = 0.2 }}] }},\n]\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", game_axis = \"FLAPS_SET\" }}\n\n\
         [[stack.action]]\nto = {{ game = \"msfs\", game_axis = \"throttle\" }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let written = write_profile(&p);
    for line in [
        "to = { game = \"msfs\", name = \"FLAPS_SET\", set = 33.5 }\nsend = \"on-release\"",
        "to = { game = \"msfs\", name = \"BRAKE\", hold = 60 }",
        "to = { game = \"msfs\", name = \"HEADING\", step = -5, wrap = true }",
        "{ game = \"msfs\", name = \"TRIM\", step = 0.2 }",
        "game_axis = \"FLAPS_SET\"",
        "game_axis = \"throttle\"",
    ] {
        assert!(written.contains(line), "{line}\n{written}");
    }
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_value_badly_written_is_refused() {
    let action = |to: &str| {
        header(&format!(
            "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n[[stack.action]]\nto = {{ {to}\n"
        ))
    };
    for (to, says) in [
        (
            "game = \"msfs\", name = \"A\", set = 1, step = 1 }",
            "one of `set`",
        ),
        ("game = \"msfs\", name = \"A\", step = 0 }", "does nothing"),
        (
            "game = \"msfs\", name = \"A\", step = 0.0001 }",
            "does nothing",
        ),
        (
            "game = \"msfs\", name = \"A\", set = 1, wrap = true }",
            "`wrap` goes with",
        ),
        (
            "game = \"msfs\", name = \"A\", set = nan }",
            "isn't a number",
        ),
        (
            "game = \"msfs\", name = \"A\", set = 1 }\nsend = \"on-and-off\"",
            "two actions",
        ),
        (
            "game = \"msfs\", name = \"A\", hold = 1 }\nsend = \"on-release\"",
            "a `set` only",
        ),
        ("vjoy = 1, button = 1, set = 1 }", "go with a game command"),
    ] {
        let p = problems(&action(to));
        assert!(p.iter().any(|p| p.contains(says)), "{to}: {p:?}");
    }
    let step = header(&format!(
        "[[macro]]\nname = \"M\"\nsteps = [{{ game = \"msfs\", name = \"A\", hold = 1 }}]\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\n[[stack.action]]\nto = {{ macro = \"M\" }}\n"
    ));
    assert!(
        problems(&step)
            .iter()
            .any(|p| p.contains("own action only"))
    );
}
