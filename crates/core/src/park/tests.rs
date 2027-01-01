use super::*;
use crate::input::Control;

const STICK: &str = "00000000-0000-0000-0000-000000000001";
const THROTTLE: &str = "00000000-0000-0000-0000-000000000002";

fn id(s: &str) -> DeviceId {
    DeviceId(uuid::Uuid::parse_str(s).unwrap())
}

fn read(text: &str) -> Profile {
    parse_profile(text).unwrap()
}

/// The stick: Y in two modes (Combat only through its toggle, which runs a macro too), a "Forward" zone and its
/// stack. The throttle: Z, and a button gated on the stick's button 3 (that stays when the stick leaves).
const PROFILE: &str = r#"
format = 1

[profile]
name = "Test"

[[device]]
id = "00000000-0000-0000-0000-000000000001"

[[device]]
id = "00000000-0000-0000-0000-000000000002"

[[mode]]
id = "m1"
name = "Combat"
color = "red"

[[mode]]
id = "m2"
name = "Unused"

[[macro]]
name = "Greet"
steps = [{ key = "H" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }

[[stack.action]]
to = { vjoy = 1, axis = "y" }

[[stack.action]]
zone = { id = "z3", name = "Forward", in = [50, 100] }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "y" }
mode = "m1"

[[stack.action]]
to = { vjoy = 1, axis = "x" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }

[[stack.action]]
to = { macro = "Greet" }

[[stack.action]]
switch = { toggle = "m1" }

[[stack]]
from = { zone = "z3" }

[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", axis = "z" }

[[stack.action]]
to = { vjoy = 2, axis = "z" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 1 }
when = [{ device = "00000000-0000-0000-0000-000000000001", button = 3 }]

[[stack.action]]
to = { vjoy = 2, button = 1 }
"#;

#[test]
fn removing_parks_its_stacks_in_every_mode_and_its_zones() {
    let profile = read(PROFILE);
    let (rest, parked) = park(&profile, id(STICK), "2026-11-04");
    // The throttle's two stacks stay, the stick leaves the device list.
    assert_eq!(rest.stacks.len(), 2);
    assert!(rest.stacks.iter().all(|s| s.input.device == id(THROTTLE)));
    assert_eq!(rest.device_list.len(), 1);
    // Y (both modes), button 1 and the zone's stack.
    assert_eq!(parked.stacks(), 4);
    // The rest reads as a profile; the condition on the stick's button stays (false while it's away).
    let rest = read(&write_profile(&rest));
    assert_eq!(
        rest.stacks[1].when.list[0].input.input().unwrap().device,
        id(STICK)
    );
    assert!(rest.zones.is_empty());
}

#[test]
fn the_archive_keeps_what_its_stacks_use_and_reads_back() {
    let profile = read(PROFILE);
    let (_, parked) = park(&profile, id(STICK), "2026-11-04");
    let mut archive = Archive::default();
    archive.put(parked.clone());
    let text = write_archive(&archive);
    let again = parse_archive(&text).unwrap();
    assert_eq!(again, archive);
    // Combat (its stack and its switch) and Greet's steps, in its action; not the unused mode.
    assert!(text.contains("Combat") && text.contains("{ key = \"H\" }"));
    assert!(!text.contains("Unused"));
    assert_eq!(again.get(id(STICK)).unwrap().date, "2026-11-04");
}

#[test]
fn bringing_back_restores_the_same_stacks() {
    let profile = read(PROFILE);
    let (rest, parked) = park(&profile, id(STICK), "2026-11-04");
    let rest = read(&write_profile(&rest));
    let preview = preview(&rest, &parked).unwrap();
    assert_eq!(preview.stacks, 4);
    assert!(preview.clashes.is_empty());
    assert!(preview.modes.is_empty(), "Combat is still there");
    let back = bring_back(&rest, &parked, &[]).unwrap();
    assert_eq!(back.stacks.len(), profile.stacks.len());
    for s in &profile.stacks {
        assert!(back.stacks.contains(s), "{s:?} came back");
    }
    assert!(back.devices().contains(&id(STICK)));
    assert!(back.device_list.iter().any(|d| d.id == id(STICK)));
}

#[test]
fn a_zone_read_elsewhere_breaks_and_comes_back() {
    // P16 (as Delete merge): the throttle's Z is gated on the stick's Forward zone. Removing
    // the stick is told first, then goes through: the condition keeps the name; bringing it back reads it again.
    let text = PROFILE.replace(
        "from = { device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }
",
        "from = { device = \"00000000-0000-0000-0000-000000000002\", axis = \"z\" }
when = [{ zone = \"z3\" }]
",
    );
    let profile = read(&text);
    let (rest, parked) = park(&profile, id(STICK), "2026-11-04");
    // What the question lists: the condition, shown on the throttle's Z.
    let breaks = crate::go::newly_broken(&profile, &rest);
    assert_eq!(breaks.len(), 1);
    assert_eq!(breaks[0].name, "Forward");
    assert_eq!(breaks[0].places[0].1.device, id(THROTTLE));
    // The throttle breaks nothing: it defines no zone.
    let (no_throttle, _) = park(&profile, id(THROTTLE), "2026-11-04");
    assert!(crate::go::newly_broken(&profile, &no_throttle).is_empty());
    assert!(rest.zones.is_empty());
    let broken = rest.broken_conditions();
    assert_eq!(broken.len(), 1);
    assert_eq!(broken[0].1.name, "Forward");
    let rest = read(&write_profile(&rest));
    assert_eq!(rest.broken_conditions().len(), 1);
    let back = bring_back(&rest, &parked, &[]).unwrap();
    assert!(back.broken_conditions().is_empty());
    assert_eq!(back.zones, profile.zones);
    for s in &profile.stacks {
        assert!(back.stacks.contains(s), "{s:?} came back");
    }
}

#[test]
fn a_mode_deleted_meanwhile_comes_back() {
    // P17: Combat deleted from the profile while the stick was away.
    let profile = read(PROFILE);
    let (mut rest, parked) = park(&profile, id(STICK), "2026-11-04");
    rest.modes.retain(|m| m.name != "Combat");
    let rest = read(&write_profile(&rest));
    let preview = preview(&rest, &parked).unwrap();
    assert_eq!(preview.modes, ["Combat"]);
    assert!(
        preview.macros.is_empty(),
        "a macro travels in its action: nothing to bring back by name"
    );
    let back = bring_back(&rest, &parked, &[]).unwrap();
    let combat = back.modes.iter().find(|m| m.name == "Combat").unwrap();
    assert!(combat.color.is_some(), "with its color");
    assert_eq!(back.stacks.len(), profile.stacks.len());
}

#[test]
fn an_input_with_a_new_stack_is_asked() {
    let profile = read(PROFILE);
    let (mut rest, parked) = park(&profile, id(STICK), "2026-11-04");
    // Meanwhile the stick's Y got a new stack (default mode) by hand.
    let y = InputRef {
        device: id(STICK),
        control: Control::Axis(crate::input::Axis::Y),
    };
    let mut new = rest.stacks[0].clone();
    new.input = y;
    rest.stacks.push(new.clone());
    let preview = preview(&rest, &parked).unwrap();
    assert_eq!(
        preview.clashes,
        [Clash {
            input: y,
            zone: None,
            mode: None
        }]
    );
    // Keep the new one: the parked Y is dropped, and with it the stack of the Forward zone it defined.
    let keep_new = bring_back(&rest, &parked, &[false]).unwrap();
    assert!(keep_new.stacks.contains(&new));
    assert!(keep_new.zones.is_empty());
    assert_eq!(keep_new.stacks.len(), profile.stacks.len() - 1);
    // Take the parked one: the new stack goes.
    let back = bring_back(&rest, &parked, &[true]).unwrap();
    assert!(!back.stacks.contains(&new));
    assert_eq!(back.stacks.len(), profile.stacks.len());
}

#[test]
fn parking_again_replaces_the_older_one() {
    let profile = read(PROFILE);
    let (_, first) = park(&profile, id(STICK), "2026-11-01");
    let (_, second) = park(&profile, id(STICK), "2026-11-04");
    let mut archive = Archive::default();
    archive.put(first);
    archive.put(second);
    assert_eq!(archive.devices.len(), 1);
    assert_eq!(archive.devices[0].date, "2026-11-04");
    assert!(archive.take(id(STICK)).is_some());
    assert!(archive.devices.is_empty());
}

#[test]
fn a_removed_device_is_no_member_but_still_read() {
    let profile = read(PROFILE);
    let (rest, _) = park(&profile, id(STICK), "2026-11-04");
    assert!(profile.members().contains(&id(STICK)));
    assert!(!rest.members().contains(&id(STICK)));
    // The throttle's button 1 is gated on the stick's button 3.
    assert_eq!(read_elsewhere(&rest, id(STICK)), 1);
    assert_eq!(read_elsewhere(&rest, id(THROTTLE)), 0);
}

#[test]
fn a_mode_renamed_meanwhile_is_still_there() {
    // DESIGN.md "Identity and names": the parked stacks point at the mode's ID, so a rename since changes nothing.
    let profile = read(PROFILE);
    let (rest, parked) = park(&profile, id(STICK), "2026-11-04");
    let mut rest = read(&write_profile(&rest));
    let combat = rest.modes.iter().position(|m| m.name == "Combat").unwrap();
    rest.modes[combat].name = "Fight".into();
    assert!(preview(&rest, &parked).unwrap().modes.is_empty());
    let back = bring_back(&rest, &parked, &[]).unwrap();
    assert_eq!(back.modes.len(), rest.modes.len(), "not brought back twice");
    assert_eq!(back.modes[combat].name, "Fight");
    assert_eq!(back.stacks.len(), profile.stacks.len());
}

/// A name of the user's renamed on this PC (EDGE_CASES P20): a parked stack naming it follows, its words
/// by the rename's; another game's input of the same name and a removed word stay.
#[test]
fn a_renamed_name_of_the_users_follows_in_the_archive() {
    let text = format!(
        "format = 1\n\n[profile]\nname = \"Gear\"\n\n[[device]]\nid = \"{STICK}\"\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\
         when = [{{ game = \"msfs\", state = \"L:A\", is = \"Off\" }}, {{ game = \"dcs\", is = \"Off\", state = \"L:A\" }}]\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 3 }}\n\
         when = [{{ game = \"msfs\", state = \"L:A\", is = \"Gone\" }}]\n"
    );
    let (_, parked) = park(&read(&text), id(STICK), "2026-12-19");
    let mut archive = Archive::default();
    archive.put(parked);
    let words = [("Off".to_string(), "Neutral".to_string())];
    // "Gone" read, not renamed: another word renamed onto it is refused, nothing changed.
    let was = archive.clone();
    let onto = [("Off".to_string(), "Gone".to_string())];
    assert_eq!(
        archive.rename_typed("msfs", "L:A", "L:B", &onto),
        Err(crate::game::TypedClash::Word("Gone".into()))
    );
    assert_eq!(archive, was);
    // Its values or range edited only (same name, no word renamed): nothing changes.
    assert_eq!(archive.rename_typed("msfs", "L:A", "L:A", &[]), Ok(false));
    assert_eq!(archive.rename_typed("msfs", "L:A", "L:B", &words), Ok(true));
    let written = write_archive(&archive);
    assert!(
        written.contains("{ game = \"msfs\", is = \"Neutral\", state = \"L:B\" }"),
        "{written}"
    );
    assert!(
        written.contains("{ game = \"dcs\", is = \"Off\", state = \"L:A\" }"),
        "another game's"
    );
    assert!(
        written.contains("{ game = \"msfs\", is = \"Gone\", state = \"L:B\" }"),
        "a removed word stays"
    );
    assert_eq!(parse_archive(&written).unwrap(), archive);
    assert_eq!(
        archive.rename_typed("msfs", "L:A", "L:C", &[]),
        Ok(false),
        "nothing left of it"
    );
}

/// A parked cycle synced to the game (step 5): its rows' `sets` follow a rename of a name of the user's, as a condition.
#[test]
fn a_parked_cycles_tags_follow_a_rename() {
    let row = |n: u16, is: &str| {
        format!(
            "  {{ steps = [{{ vjoy = 1, button = {n} }}], sets = {{ game = \"msfs\", state = \"L:A\", is = \"{is}\" }} }},\n"
        )
    };
    let text = format!(
        "format = 1\n\n[profile]\nname = \"Gear\"\n\n[[device]]\nid = \"{STICK}\"\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nrows = [\n{}{}]\n",
        row(21, "Up"),
        row(22, "Off")
    );
    let (_, parked) = park(&read(&text), id(STICK), "2026-12-19");
    let mut archive = Archive::default();
    archive.put(parked);
    let words = [("Off".to_string(), "Neutral".to_string())];
    assert_eq!(archive.rename_typed("msfs", "L:A", "L:B", &words), Ok(true));
    let written = write_archive(&archive);
    assert!(
        written.contains("is = \"Neutral\", state = \"L:B\""),
        "{written}"
    );
    assert!(
        written.contains("is = \"Up\", state = \"L:B\""),
        "{written}"
    );
    assert!(!written.contains("\"L:A\""), "{written}");
}

/// A parked stack already reading the new name refuses the rename, else bringing it back would put two stacks on one
/// input; it counts as reading the name (the bin's question).
#[test]
fn a_rename_onto_a_name_a_parked_stack_reads_is_refused() {
    let text = format!(
        "format = 1\n\n[profile]\nname = \"Gear\"\n\n[[device]]\nid = \"{STICK}\"\n\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\
         when = [{{ game = \"msfs\", state = \"L:A\", is = \"Up\" }}]\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 3 }}\n\
         when = [{{ game = \"msfs\", state = \"L:B\", is = \"Up\" }}]\n"
    );
    let (_, parked) = park(&read(&text), id(STICK), "2026-12-19");
    let mut archive = Archive::default();
    archive.put(parked);
    assert!(archive.reads_typed("msfs", "L:B"));
    assert!(!archive.reads_typed("dcs", "L:B"));
    let was = archive.clone();
    assert_eq!(
        archive.rename_typed("msfs", "L:A", "L:B", &[]),
        Err(crate::game::TypedClash::Parked)
    );
    assert_eq!(archive, was);
    assert_eq!(archive.rename_typed("msfs", "L:A", "L:C", &[]), Ok(true));
}

/// P22 (an add-on is a device like any other): removing the fake game parks its own stack; the
/// stick's button sending it a command and the throttle's condition reading its state stay, away, listed first by the
/// question and then as a finding; the removal sticks through a save; added back, nothing is away.
#[test]
fn an_add_on_removed_leaves_what_others_use_from_it_away() {
    let text = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Away"

[[device]]
id = "00000000-0000-0000-0000-000000000001"

[[device]]
id = "00000000-0000-0000-0000-000000000002"

[[stack]]
from = { game = "fake", state = "gear", is = "down" }

[[stack.action]]
to = { device = "00000000-0000-0000-0000-000000000001", led = "onboard:1", color = "green" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }

[[stack.action]]
to = { game = "fake", command = "gear_toggle" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000002", button = 2 }
when = [{ game = "fake", state = "gear", is = "down" }]

[[stack.action]]
to = { vjoy = 1, button = 2 }
"#;
    let fake = DeviceId::game("fake");
    let profile = read(text);
    assert!(profile.addons().contains(&fake));
    assert!(crate::go::addons_away(&profile).is_empty());
    let (rest, parked) = park(&profile, fake, "2026-12-21");
    assert_eq!(parked.stacks(), 1, "its own stack parked");
    assert!(!rest.addons().contains(&fake), "out of the profile");
    // What the question lists first: the stick's button and the throttle's, each a link.
    let away = crate::go::newly_away(&profile, &rest);
    assert_eq!(away.len(), 1);
    assert_eq!(away[0].addon, fake);
    let devices: Vec<DeviceId> = away[0].places.iter().map(|p| p.1.device).collect();
    assert_eq!(devices, [id(STICK), id(THROTTLE)]);
    // Through a save: still out, the same places away (the finding).
    let saved = read(&crate::config::write_profile(&rest));
    assert!(!saved.addons().contains(&fake));
    assert_eq!(crate::go::addons_away(&saved), away);
    // Added back (its `[[game]]` line): nothing away, nothing to redo.
    let back = read(&crate::config::write_profile(&rest).replacen(
        "[profile]",
        "[[game]]\nname = \"fake\"\n\n[profile]",
        1,
    ));
    assert!(back.addons().contains(&fake));
    assert!(crate::go::addons_away(&back).is_empty());
}

/// The finding and the engine agree (P22): every add-on the engine blanks (`Profile::addons_away`) is in the
/// finding, with a place or a config. A profile whose only use of the add-on is its game states: its config, no input.
#[test]
fn the_finding_names_every_add_on_the_engine_blanks() {
    let text = r#"
format = 1

[profile]
name = "States only"

[[device]]
id = "00000000-0000-0000-0000-000000000001"

[[game_state]]
id = "m1"
name = "Pilot"
used_for = [{ game = "fake", state = "seat", is = "pilot" }]
"#;
    let fake = DeviceId::game("fake");
    let p = read(text);
    assert_eq!(p.addons_away(), [fake].into_iter().collect());
    let away = crate::go::addons_away(&p);
    let named: BTreeSet<DeviceId> = away.iter().map(|a| a.addon).collect();
    assert_eq!(named, p.addons_away(), "the same add-ons");
    assert!(away[0].places.is_empty());
    assert_eq!(
        away[0].configs,
        [(crate::profile::ModeId::game_state(0), "Pilot".to_string())]
    );
    // Added: nothing away, nothing found.
    let added = read(&text.replace("[profile]", "[[game]]\nname = \"fake\"\n\n[profile]"));
    assert!(added.addons_away().is_empty() && crate::go::addons_away(&added).is_empty());
}

/// Parked before the default times (format 1): its wait at the default of then follows, back in a profile of today's format.
#[test]
fn an_old_archives_waits_at_the_default_come_back_at_the_default() {
    let steps = "steps = [{ key = \"A\" }, { wait_ms = 200 }, { wait_ms = 250 }]";
    let archive = |format: u32| {
        format!(
            "format = {format}\n\n[[parked]]\ndevice = \"{STICK}\"\ndate = \"2026-11-04\"\n\n\
             [[parked.stack]]\nfrom = {{ device = \"{STICK}\", button = 9 }}\n\n[[parked.stack.action]]\n{steps}\n"
        )
    };
    let waits = |format: u32| {
        let parked = parse_archive(&archive(format)).unwrap();
        let rest = read(&write_profile(&Profile::default()));
        let back = bring_back(&rest, parked.get(id(STICK)).unwrap(), &[]).unwrap();
        let steps = back.stacks[0].actions[0].kind.step_lists().next().unwrap();
        let ms = |s: &crate::macros::Step| match s {
            crate::macros::Step::Wait(w) => Some(w.length.map(|d| d.as_millis())),
            _ => None,
        };
        steps.steps().iter().filter_map(ms).collect::<Vec<_>>()
    };
    assert_eq!(waits(1), [None, Some(250)]);
    assert_eq!(waits(2), [Some(200), Some(250)]);
    assert!(parse_archive(&archive(3)).is_err());
}

/// "Add without them": the device's own axes go too, with their stacks and the merge reading one; what they moved on another device
/// stays, moved by nothing. Removing it leaves them, so bringing it back gives everything back.
#[test]
fn adding_a_device_without_its_stacks_takes_its_own_axes_too() {
    let on = |d: &str, n: u16| format!("{{ device = \"{d}\", button = {n} }}");
    let axis = |id: &str, name: &str, up: String, down: String| {
        format!(
            "\n[[stepped_axis]]\nid = \"{id}\"\nname = \"{name}\"\nup = {up}\ndown = {down}\nclicks = 20\n\
             [[stack]]\nfrom = {{ stepped_axis = \"{id}\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"rx\" }}\n"
        )
    };
    let text = format!(
        r#"{PROFILE}
[[stack]]
from = {{ device = "{THROTTLE}", axis = "x" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "z" }}
[[stack.action]]
trim = {{ vjoy = 1, axis = "z" }}
by = {{ stepped_axis = "sa11" }}
[[stack.action]]
saturation = {{ vjoy = 1, axis = "z" }}
by = {{ stepped_axis = "sa13" }}
{}{}{}
[[merge]]
id = "mg20"
name = "Both"
from = [{{ device = "{THROTTLE}", axis = "y" }}, {{ stepped_axis = "sa12" }}]
how = "max"
[[stack]]
from = {{ merge = "mg20" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "ry" }}
"#,
        axis("sa11", "Trim knob", on(STICK, 11), on(STICK, 12)),
        axis("sa12", "Merged knob", on(STICK, 13), on(STICK, 14)),
        axis("sa13", "Shared", on(STICK, 15), on(THROTTLE, 15)),
    )
    .replace("next_id = 9", "next_id = 30");
    let p = read(&text);
    let movers = |p: &Profile| -> Vec<Option<String>> {
        (p.stacks.iter().flat_map(|s| &s.actions))
            .filter_map(crate::modifier::Modifier::of)
            .map(|m| {
                let i = crate::stepped::stepped_of(m.by?)?;
                Some(p.stepped[i].name.clone())
            })
            .collect()
    };
    let names = |p: &Profile| p.stepped.iter().map(|a| a.name.clone()).collect::<Vec<_>>();
    let (trim, shared) = (Some("Trim knob".to_string()), Some("Shared".to_string()));
    assert_eq!(movers(&p), [trim.clone(), shared.clone()]);
    let (rest, parked) = park(&p, id(STICK), "2027-01-01");
    assert_eq!(names(&rest), names(&p), "they wait for it");
    assert_eq!(own_axes(&rest, id(STICK)), [0, 1]);

    let back = bring_back(&rest, &parked, &[]).unwrap();
    assert_eq!(movers(&back), [trim, shared.clone()]);
    assert_eq!(back.merges.len(), 1);

    let fresh = start_afresh(&rest, id(STICK));
    assert!(fresh.members().contains(&id(STICK)));
    assert!(fresh.stacks.iter().all(|s| s.input.device != id(STICK)));
    assert_eq!(names(&fresh), ["Shared"], "half the throttle's");
    assert_eq!(movers(&fresh), [None, shared], "the other one renumbered");
    assert!(fresh.merges.is_empty());
    let own = (fresh.stacks.iter()).filter(|s| crate::stepped::stepped_of(s.input).is_some());
    assert_eq!(own.count(), 1);
    assert!(fresh.validate().is_empty(), "{:?}", fresh.validate());
    assert_eq!(read(&write_profile(&fresh)), fresh);
    // Nothing of its own there: only listed.
    let (rest, _) = park(&p, id(THROTTLE), "2027-01-01");
    assert_eq!(names(&start_afresh(&rest, id(THROTTLE))).len(), 3);
}
