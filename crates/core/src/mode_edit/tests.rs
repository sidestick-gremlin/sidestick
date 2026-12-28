use super::*;
use crate::condition::{Condition, Conditions, Reads};
use crate::config::{parse_profile, write_profile};
use crate::input::Control;

const DEV: &str = "6f0c2b1e-3c55-4d7e-9a43-1a2b3c4d5e6f";
const OTHER: &str = "0b5b3a7e-1d2c-4e5f-8a9b-0c1d2e3f4a5b";

/// Default → Combat → Missile, Default → Ground; Combat starts and paints an LED.
/// Default: button 1 switches to Combat (alone), button 2 → vJoy and toggles Ground.
/// Combat: X with a zone "High" of its own (and the zone's stack). Missile: the other device's button 1.
/// Ground: button 3 switches hard to Missile.
fn profile() -> Profile {
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nstart_mode = \"m1\"\nnext_id = 5\n\n\
         [[mode]]\nid = \"m1\"\nname = \"Combat\"\n\
         leds = [{{ device = \"{DEV}\", led = \"onboard:1\", color = \"purple\" }}]\n\n\
         [[mode]]\nid = \"m2\"\nname = \"Missile\"\nparent = \"m1\"\n\n\
         [[mode]]\nid = \"m3\"\nname = \"Ground\"\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n\n\
         [[stack.action]]\nswitch = {{ temporary = \"m1\" }}\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 2 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\n\
         [[stack.action]]\nswitch = {{ toggle = \"m3\" }}\n\n\
         [[stack]]\nmode = \"m1\"\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\n\
         [[stack.action]]\nzone = {{ id = \"z4\", name = \"High\", in = [90, 100] }}\n\n\
         [[stack]]\nmode = \"m1\"\nfrom = {{ zone = \"z4\" }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 9 }}\n\n\
         [[stack]]\nmode = \"m2\"\nfrom = {{ device = \"{OTHER}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n\n\
         [[stack]]\nmode = \"m3\"\nfrom = {{ device = \"{DEV}\", button = 3 }}\n\n\
         [[stack.action]]\nswitch = {{ hard = \"m2\" }}\n"
    );
    parse_profile(&text).unwrap()
}

fn named(p: &Profile, name: &str) -> ModeId {
    (0..=p.modes.len())
        .map(ModeId)
        .find(|&m| p.mode_name(m) == name)
        .unwrap()
}

fn stack_of(p: &Profile, button: u16) -> &crate::profile::Stack {
    p.stacks
        .iter()
        .find(|s| s.input.control == Control::Button(button) && s.input.device.0.to_string() == DEV)
        .unwrap()
}

fn switch_target(p: &Profile, button: u16) -> Option<ModeId> {
    stack_of(p, button)
        .actions
        .iter()
        .find_map(|a| match a.kind {
            ActionKind::Switch(Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m)) => {
                Some(m)
            }
            _ => None,
        })
}

/// The file it writes reads back the same.
fn round_trips(p: &Profile) {
    let again = parse_profile(&write_profile(p)).unwrap();
    assert_eq!(&again, p);
}

#[test]
fn a_child_goes_after_its_siblings_and_every_reference_follows() {
    let mut p = profile();
    let combat = named(&p, "Combat");
    // Default's children: Combat, Ground; a new child goes after Ground, at the end.
    let new = p.add_mode(ModeId::DEFAULT, None, "Landing").unwrap();
    assert_eq!(new, ModeId(4));
    assert_eq!(
        p.mode_children(ModeId::DEFAULT),
        [combat, named(&p, "Ground"), new]
    );

    // A child of Combat goes after Missile, ahead of Ground: Ground and Landing shift.
    let sub = p.add_mode(combat, None, "Torpedo").unwrap();
    assert_eq!(sub, ModeId(3));
    assert_eq!(p.mode_name(ModeId(4)), "Ground");
    assert_eq!(p.mode_children(combat), [named(&p, "Missile"), sub]);
    assert_eq!(switch_target(&p, 2), Some(named(&p, "Ground")));
    assert_eq!(switch_target(&p, 3), Some(named(&p, "Missile")));
    assert_eq!(stack_of(&p, 3).mode, named(&p, "Ground"));
    assert_eq!(p.start_mode, combat);
    round_trips(&p);
}

#[test]
fn a_sibling_goes_right_after_the_mode_its_plus_was_next_to() {
    let mut p = profile();
    let combat = named(&p, "Combat");
    let new = p.add_mode(ModeId::DEFAULT, Some(combat), "Flight").unwrap();
    // Right after Combat in the profile's order: between Combat and its child Missile.
    assert_eq!(new, ModeId(2));
    assert_eq!(
        p.mode_children(ModeId::DEFAULT),
        [combat, new, named(&p, "Ground")]
    );
    assert_eq!(p.mode_parent(named(&p, "Missile")), Some(combat));
    // The default mode has no siblings; a sibling under the wrong parent is refused.
    let missile = named(&p, "Missile");
    assert_eq!(
        p.add_mode(ModeId::DEFAULT, Some(missile), "X"),
        Err(ModeError::NoSuchMode)
    );
    round_trips(&p);
}

#[test]
fn names_are_unique_case_aside_and_never_default() {
    let mut p = profile();
    for bad in ["", "  ", "combat", "DEFAULT"] {
        assert_eq!(
            p.add_mode(ModeId::DEFAULT, None, bad),
            Err(ModeError::BadName),
            "{bad:?}"
        );
    }
    assert_eq!(p.free_mode_name("Combat"), "Combat 2");
    assert_eq!(p.free_mode_name("New mode"), "New mode");
    let combat = named(&p, "Combat");
    // Renaming to its own name in another case is fine; to another mode's isn't.
    assert_eq!(p.rename_mode(combat, " COMBAT "), Ok(()));
    assert_eq!(p.mode_name(combat), "COMBAT");
    assert_eq!(p.rename_mode(combat, "ground"), Err(ModeError::BadName));
    assert_eq!(
        p.rename_mode(ModeId::DEFAULT, "Root"),
        Err(ModeError::IsDefault)
    );
    // The hidden ID doesn't change with the name.
    let id = p.mode_id(combat);
    p.rename_mode(combat, "Fight").unwrap();
    assert_eq!(p.mode_id(combat), id);
}

#[test]
fn moving_never_loops_and_the_default_mode_stays_the_root() {
    let mut p = profile();
    let (combat, missile, ground) = (
        named(&p, "Combat"),
        named(&p, "Missile"),
        named(&p, "Ground"),
    );
    assert!(!p.can_move_mode(combat, missile), "onto its own child");
    assert!(!p.can_move_mode(combat, combat), "onto itself");
    assert!(
        !p.can_move_mode(combat, ModeId::DEFAULT),
        "onto its own parent"
    );
    assert!(!p.can_move_mode(ModeId::DEFAULT, ground), "the root");
    assert_eq!(p.move_mode(combat, missile), Err(ModeError::Loop));
    assert_eq!(
        p.move_mode(ModeId::DEFAULT, ground),
        Err(ModeError::IsDefault)
    );

    assert!(p.can_move_mode(combat, ground));
    p.move_mode(combat, ground).unwrap();
    // Its child comes along.
    assert_eq!(p.lens(missile), [missile, combat, ground, ModeId::DEFAULT]);
    round_trips(&p);
}

#[test]
fn start_mode_and_color() {
    let mut p = profile();
    let ground = named(&p, "Ground");
    p.set_start_mode(ground).unwrap();
    assert_eq!(p.start_mode, ground);
    assert_eq!(p.set_start_mode(ModeId(9)), Err(ModeError::NoSuchMode));
    p.set_mode_color(ground, MODE_PALETTE[7]).unwrap();
    assert_eq!(p.mode_color(ground), MODE_PALETTE[7]);
    round_trips(&p);
}

#[test]
fn a_new_mode_takes_a_color_no_mode_shows() {
    let mut p = profile();
    let shown: Vec<Color> = (0..=3).map(|i| p.mode_color(ModeId(i))).collect();
    let new = p.add_mode(ModeId::DEFAULT, None, "Landing").unwrap();
    assert!(!shown.contains(&p.mode_color(new)));
    // Nobody else's changed, though their places did not here; written down, they never will.
    for (i, c) in shown.iter().enumerate() {
        assert_eq!(p.mode_color(ModeId(i)), *c);
    }
}

#[test]
fn the_side_panels_counts() {
    let p = profile();
    // Combat: X and its zone, both on the stick.
    assert_eq!(p.mode_changes(named(&p, "Combat")), (2, 1));
    assert_eq!(p.mode_changes(named(&p, "Missile")), (1, 1));
    assert_eq!(p.mode_changes(ModeId::DEFAULT), (2, 1));
    assert_eq!(p.mode_switched_by(named(&p, "Combat")), 1);
    assert_eq!(p.mode_switched_by(named(&p, "Missile")), 1);
    assert_eq!(p.mode_switched_by(ModeId::DEFAULT), 0);
}

#[test]
fn deleting_a_mode_takes_its_condition_from_a_shared_list_too() {
    // The delete cleaned the actions' copies, not the shared list, so the next sync put the
    // deleted mode's condition back, renumbered onto another mode.
    let mut p = profile();
    let (combat, ground) = (named(&p, "Combat"), named(&p, "Ground"));
    let b2 = (p.stacks.iter())
        .position(|s| s.input.control == Control::Button(2))
        .unwrap();
    let input = p.stacks[b2].input;
    let on = |m| Condition {
        input: Reads::Input(input),
        test: Test::ModeActive(m),
        not: false,
    };
    let id = p.new_id();
    p.shared.push(crate::shared::SharedCondition {
        id,
        preset: None,
        when: Conditions {
            list: vec![on(combat), on(ground)],
            ..Default::default()
        },
    });
    p.stacks[b2].actions[0].shared = Some(id);
    p.sync_shared();
    assert_eq!(p.stacks[b2].actions[0].when.list.len(), 2);

    p.delete_mode(combat).unwrap();
    let ground = named(&p, "Ground");
    let shared = p.shared_condition(id).expect("still has Ground's");
    assert_eq!(
        shared.when.list,
        [on(ground)],
        "Combat's gone, Ground's renumbered"
    );
    let b2 = (p.stacks.iter())
        .position(|s| s.input.control == Control::Button(2))
        .unwrap();
    assert_eq!(
        p.stacks[b2].actions[0].when, shared.when,
        "the copy equals its list"
    );
}

#[test]
fn deleting_a_mode_moves_its_children_up_and_takes_what_reads_it() {
    let mut p = profile();
    let combat = named(&p, "Combat");
    let missile_id = p.mode_id(named(&p, "Missile"));
    let colors: Vec<(String, Color)> = (2..=3)
        .map(|i| (p.mode_name(ModeId(i)).to_string(), p.mode_color(ModeId(i))))
        .collect();
    // A "mode is active" condition on Combat (the model only), on button 2's stack.
    let b2 = p
        .stacks
        .iter()
        .position(|s| s.input.control == Control::Button(2))
        .unwrap();
    let input = p.stacks[b2].input;
    p.stacks[b2].when.list.push(Condition {
        input: Reads::Input(input),
        test: Test::ModeActive(combat),
        not: false,
    });

    let report = p.delete_report(combat).unwrap();
    assert_eq!(
        report,
        DeleteReport {
            children: vec![named(&p, "Missile")],
            parent: ModeId::DEFAULT,
            inputs: 2,
            zones: 1,
            switches: 1,
            conditions: 1,
            leds: 1,
            was_start: true,
        }
    );
    let before = p.clone();
    assert_eq!(p.delete_mode(combat), Ok(report));
    assert_ne!(p, before);

    assert_eq!(p.modes.len(), 2);
    let (missile, ground) = (named(&p, "Missile"), named(&p, "Ground"));
    assert_eq!(p.mode_id(missile), missile_id);
    assert_eq!(p.mode_parent(missile), Some(ModeId::DEFAULT));
    assert_eq!(p.start_mode, ModeId::DEFAULT);
    // Its stacks and its zone went; button 1's stack held only the switch to it: it died.
    assert!(p.zones.is_empty());
    assert!(
        p.stacks
            .iter()
            .all(|s| s.input.control != Control::Axis(crate::input::Axis::X))
    );
    assert!(
        !p.stacks
            .iter()
            .any(|s| s.input.control == Control::Button(1) && s.input.device.0.to_string() == DEV)
    );
    assert!(stack_of(&p, 2).when.list.is_empty());
    assert!(p.mode_leds.is_empty());
    // The others renumbered with their references.
    assert_eq!(switch_target(&p, 2), Some(ground));
    assert_eq!(switch_target(&p, 3), Some(missile));
    assert_eq!(stack_of(&p, 3).mode, ground);
    // Nobody's color shifted.
    for (name, color) in colors {
        assert_eq!(p.mode_color(named(&p, &name)), color, "{name}");
    }
    assert!(p.validate().is_empty());
    round_trips(&p);
}

#[test]
fn a_zone_still_defined_elsewhere_stays() {
    let mut p = profile();
    let combat = named(&p, "Combat");
    let ground = named(&p, "Ground");
    // Ground defines High too, with a stack of its own: deleting Combat keeps the zone.
    let copies: Vec<_> = p
        .stacks
        .iter()
        .filter(|s| s.mode == combat)
        .cloned()
        .collect();
    for mut copy in copies {
        copy.mode = ground;
        p.stacks.push(copy);
    }
    let mut dead = p.clone();
    let report = p.delete_mode(combat).unwrap();
    assert_eq!(report.zones, 0);
    assert_eq!(p.zone_names(), ["High"]);
    round_trips(&p);

    // Defined in Ground but its only stack in Combat: an empty zone is a dead zone, it goes.
    let zone_stack = dead
        .stacks
        .iter()
        .rposition(|s| s.mode == ground && zone_of(s.input).is_some())
        .unwrap();
    dead.stacks.remove(zone_stack);
    assert_eq!(dead.delete_mode(combat).unwrap().zones, 1);
    assert!(dead.zones.is_empty());
    round_trips(&dead);
}

#[test]
fn the_default_mode_cant_be_deleted() {
    let mut p = profile();
    assert_eq!(p.delete_mode(ModeId::DEFAULT), Err(ModeError::IsDefault));
    assert_eq!(p.delete_mode(ModeId(9)), Err(ModeError::NoSuchMode));
}

#[test]
fn deleting_a_mode_that_was_a_list_s_last_condition_takes_its_light_too() {
    // The delete emptied the list and left its light, which then lit on nothing.
    let mut p = profile();
    let (combat, ground) = (named(&p, "Combat"), named(&p, "Ground"));
    let b2 = (p.stacks.iter())
        .position(|s| s.input.control == Control::Button(2))
        .unwrap();
    let input = p.stacks[b2].input;
    let on = |m| Condition {
        input: Reads::Input(input),
        test: Test::ModeActive(m),
        not: false,
    };
    let light = vec![crate::profile::LedLine::Wait(
        Some(std::time::Duration::from_millis(100)),
        None,
    )];
    p.stacks[b2].actions[0].when = Conditions {
        list: vec![on(combat)],
        light: light.clone(),
        ..Default::default()
    };
    p.stacks[b2].when = Conditions {
        list: vec![on(combat), on(ground)],
        light: light.clone(),
        ..Default::default()
    };

    p.delete_mode(combat).unwrap();
    let b2 = (p.stacks.iter())
        .position(|s| s.input.control == Control::Button(2))
        .unwrap();
    assert!(p.stacks[b2].actions[0].when.list.is_empty());
    assert!(
        p.stacks[b2].actions[0].when.light.is_empty(),
        "no condition left: no light"
    );
    assert_eq!(p.stacks[b2].when.list.len(), 1, "Ground's stays");
    assert_eq!(
        p.stacks[b2].when.light, light,
        "a condition left: its light stays"
    );
}
