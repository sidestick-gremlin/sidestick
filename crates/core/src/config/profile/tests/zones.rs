//! Zones.

use super::*;

#[test]
fn zones_read_and_write_back_in_percent() {
    let text = header(
        "[[stack]]\nfrom = { zone = \"z2\" }\nwhen = [{ zone = \"z1\", not = true }]\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Idle\", in = [0, 5] }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"Afterburner\", in = [80, 100] }\n",
    );
    let p = parse_profile(&text).unwrap();
    // In the order they're defined; read by their IDs, before they're defined too.
    assert_eq!(p.zone_names(), ["Idle", "Afterburner"]);
    assert_eq!(p.stacks[0].input, zone_input(1));
    assert_eq!(
        p.stacks[0].when.list[0].input,
        crate::condition::Reads::Input(zone_input(0))
    );
    assert_eq!(
        p.stacks[1].actions[1].kind,
        ActionKind::Zone(Zone {
            zone: 1,
            low: Travel(80.0),
            high: Travel(100.0),
            one_sided: false,
            number: None
        })
    );
    let written = write_profile(&p);
    assert!(
        written.contains("zone = { id = \"z2\", name = \"Afterburner\", in = [80, 100] }"),
        "{written}"
    );
    assert!(written.contains("from = { zone = \"z2\" }"), "{written}");
    assert!(
        written.contains("{ zone = \"z1\", not = true }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn zones_are_checked() {
    let found = problems(&header(
        "[[stack]]\nfrom = { zone = \"z9\" }\n\
         [[stack.action]]\nto = { vjoy = 1, button = 1 }\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"A\", in = [90, 80] }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"B\", in = [80, 100] }\nto = { vjoy = 1, button = 2 }\n",
    ));
    let expected = [
        "stack 1: `from` no zone \"z9\"",
        "zone \"A\": `in = [low, high]` in %",
        "a zone is its ID, its name and its range",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
    // Model checks: a zone on a button, or twice in one mode. A zone with conditions is fine (Z9).
    let found = problems(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"A\", in = [0, 100] }\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"B\", in = [0, 100] }\n\
         when = [{ device = \"00000000-0000-0000-0000-000000000001\", button = 2 }]\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"y\" }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"B\", in = [0, 100] }\n",
    ));
    let expected = [
        "stack 1, action 1: action kind doesn't match the input",
        "stack 3, action 1: this zone is already defined in this mode",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
    // Device space (Z2): below 0 % of the travel is refused, whatever the axis reads (a centered axis's
    // -100 … -80 is 0 … 10 there).
    let err = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Low\", in = [-100, -80] }\n",
    ))
    .unwrap_err();
    assert!(err.to_string().contains("0 at its low stop"), "{err}");
    // A zone nothing reads.
    let p = parse_profile(&header(
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Lonely\", in = [0, 100] }\n",
    ))
    .unwrap();
    assert!(
        p.warnings()[0].starts_with("zone \"Lonely\": no stack"),
        "{:?}",
        p.warnings()
    );
}

/// A home card's vJoy list is what the profile makes the device drive: through a merge it's
/// part of, and through the zones its axis (or that merge) defines.
#[test]
fn a_device_drives_the_vjoy_of_its_merges_and_zones() {
    let dev = |n: u128| sidestick_core_device(n);
    let text = header(
        "[[merge]]\nid = \"mg1\"\nname = \"Brakes\"\n\
         from = [{ device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }, \
         { device = \"00000000-0000-0000-0000-000000000002\", axis = \"x\" }]\nhow = \"max\"\n\
         [[stack]]\nfrom = { merge = \"mg1\" }\n\
         [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n\
         [[stack.action]]\nzone = { id = \"z2\", name = \"Hard\", in = [80, 100] }\n\
         [[stack]]\nfrom = { zone = \"z2\" }\n\
         [[stack.action]]\nto = { vjoy = 3, button = 9 }\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000003\", axis = \"z\" }\n\
         [[stack.action]]\nzone = { id = \"z3\", name = \"High\", in = [50, 100] }\n\
         [[stack]]\nfrom = { zone = \"z3\" }\n\
         [[stack.action]]\nto = { vjoy = 2, button = 1 }\n",
    );
    let p = parse_profile(&text).unwrap();
    let vjoy = |n| {
        p.vjoy_of(dev(n))
            .into_iter()
            .map(|v| v.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(vjoy(1), [1, 3], "only part of a merge, and its zone");
    assert_eq!(vjoy(2), [1, 3]);
    assert_eq!(vjoy(3), [2], "through its axis's zone");
    assert!(vjoy(4).is_empty());
}

fn sidestick_core_device(n: u128) -> crate::input::DeviceId {
    crate::input::DeviceId(uuid::Uuid::from_u128(n))
}

/// DESIGN.md "Identity and names", EDGE_CASES Z11.
const AXIS: &str =
    "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"z\" }\n";

#[test]
fn a_zone_in_two_modes_is_one_zone_and_a_rename_changes_one_line() {
    // Z11 b: a mode copy of the stack keeps the zone's ID, with its own range there (Z4).
    let text = header(&format!(
        "next_id = 7\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\
         {AXIS}[[stack.action]]\nzone = {{ id = \"z2\", name = \"Afterburner\", in = [90, 100] }}\n\
         {AXIS}mode = \"m1\"\n[[stack.action]]\nzone = {{ id = \"z2\", name = \"Afterburner\", in = [80, 100] }}\n\
         [[stack]]\nfrom = {{ zone = \"z2\" }}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    ));
    let mut p = parse_profile(&text).unwrap();
    assert_eq!(p.zone_names(), ["Afterburner"]);
    assert_eq!(p.next_id, 7, "the file's counter, past every ID");
    let before = write_profile(&p);
    // Z11 c: one zone, one name in every mode; nothing pointing at it changes.
    p.zones[0].name = "Boost".into();
    let after = write_profile(&p);
    let changed: Vec<(&str, &str)> = before
        .lines()
        .zip(after.lines())
        .filter(|(a, b)| a != b)
        .collect();
    assert_eq!(
        changed.len(),
        2,
        "the zone's two definitions only: {changed:?}"
    );
    assert!(
        changed
            .iter()
            .all(|(_, b)| b.contains("id = \"z2\", name = \"Boost\""))
    );
    assert_eq!(parse_profile(&after).unwrap(), p);
}

#[test]
fn ids_are_checked() {
    let zone = |id: &str, name: &str| {
        format!("[[stack.action]]\nzone = {{ id = \"{id}\", name = \"{name}\", in = [0, 50] }}\n")
    };
    let cases = [
        // One ID, two names.
        (
            format!("{AXIS}{}", zone("z1", "A") + &zone("z1", "B")),
            "zone \"B\": its ID \"z1\" is zone \"A\"'s",
        ),
        // One name, two IDs: names stay unique.
        (
            format!("{AXIS}{}", zone("z1", "A") + &zone("z2", "a")),
            "zone \"a\": the name is used twice",
        ),
        // A number shared by a mode and a zone (a block copied by hand).
        (
            format!(
                "[[mode]]\nid = \"m1\"\nname = \"Combat\"\n{AXIS}{}",
                zone("z1", "A")
            ),
            "zone \"A\" has the number 1 of mode \"Combat\"'s ID",
        ),
        // Not an ID at all.
        (
            format!("{AXIS}{}", zone("Afterburner", "A")),
            "\"Afterburner\" isn't a zone ID",
        ),
        // Another kind's.
        (
            format!("{AXIS}{}", zone("m1", "A")),
            "\"m1\" isn't a zone ID",
        ),
        // 0: the default mode's number, never a zone's.
        (
            format!("{AXIS}{}", zone("z0", "A")),
            "\"z0\": 0 is the default mode's number",
        ),
    ];
    for (body, expected) in cases {
        let found = problems(&header(&body)).join("\n");
        assert!(found.contains(expected), "expected `{expected}`\n→ {found}");
    }
}

#[test]
fn the_counter_never_goes_back() {
    // Z11 a: left out, or below what the file holds (edited by hand): past every ID, a broken condition's too.
    let body = format!(
        "{AXIS}[[stack.action]]\nzone = {{ id = \"z4\", name = \"A\", in = [0, 50] }}\n\
         [[stack]]\nfrom = {{ zone = \"z4\" }}\nwhen = [{{ zone = \"z9\", was = \"Gone\" }}]\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    );
    let p = parse_profile(&header(&body)).unwrap();
    assert_eq!(p.next_id, 10);
    let p = parse_profile(&header(&format!("next_id = 2\n{body}"))).unwrap();
    assert_eq!(p.next_id, 10);
    let mut p = parse_profile(&header(&format!("next_id = 20\n{body}"))).unwrap();
    assert_eq!(p.next_id, 20);
    assert_eq!(p.new_id(), crate::profile::ItemId(20));
    assert!(write_profile(&p).contains("next_id = 21\n"));
}

#[test]
fn a_broken_condition_reads_a_zone_of_its_last_name() {
    // C14: "fixed by name": a zone called what the broken one last read, and it reads that one, by its ID.
    let body = format!(
        "{AXIS}[[stack.action]]\nzone = {{ id = \"z4\", name = \"Hard\", in = [50, 100] }}\n\
         [[stack]]\nfrom = {{ zone = \"z4\" }}\nwhen = [{{ zone = \"z2\", was = \"hard\" }}]\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    );
    let p = parse_profile(&header(&body)).unwrap();
    assert!(p.broken_conditions().is_empty());
    assert_eq!(
        p.stacks[1].when.list[0].input,
        crate::condition::Reads::Input(zone_input(0))
    );
    assert!(write_profile(&p).contains("when = [\n  { zone = \"z4\" },\n]"));
}
