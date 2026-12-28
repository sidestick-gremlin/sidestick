use crate::condition::{Condition, Reads, Test};
use crate::config::{parse_profile, write_profile};
use crate::input::{Control, InputRef};
use crate::mode_edit::{DeleteReport, ModeError};
use crate::profile::{ModeId, Profile};
use crate::stack_edit::{NewAction, StackAt, StackEdit};

const DEV: &str = "6f0c2b1e-3c55-4d7e-9a43-1a2b3c4d5e6f";

const TURRET: ModeId = ModeId::game_state(0);
const HORNET: ModeId = ModeId::game_state(1);
const ROVER: ModeId = ModeId::game_state(2);

/// Combat (a mode of the tree); three configs: Turret (seat is turret, or gunner), Hornet (ship is hornet), Rover
/// (another game's seat is driver). Default: button 1 → vJoy. Turret: button 1 its own, with "Hornet is active" on it.
/// Hornet: button 2, and an LED. Rover: button 3.
fn profile() -> Profile {
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\nnext_id = 9\n\n\
         [[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n\
         [[game_state]]\nid = \"m2\"\nname = \"Turret\"\n\
         used_for = [{{ game = \"fake\", state = \"seat\", is = \"turret\" }}, {{ game = \"fake\", state = \"seat\", is = \"gunner\" }}]\n\n\
         [[game_state]]\nid = \"m3\"\nname = \"Hornet\"\n\
         used_for = [{{ game = \"fake\", state = \"ship\", is = \"hornet\" }}]\n\
         leds = [{{ device = \"{DEV}\", led = \"onboard:1\", color = \"green\" }}]\n\n\
         [[game_state]]\nid = \"m4\"\nname = \"Rover\"\n\
         used_for = [{{ game = \"other\", state = \"seat\", is = \"driver\" }}]\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n\n\
         [[stack]]\nmode = \"m2\"\nfrom = {{ device = \"{DEV}\", button = 1 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 11 }}\n\n\
         [[stack]]\nmode = \"m3\"\nfrom = {{ device = \"{DEV}\", button = 2 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\n\
         [[stack]]\nmode = \"m4\"\nfrom = {{ device = \"{DEV}\", button = 3 }}\n\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 3 }}\n"
    );
    let mut p = parse_profile(&text).unwrap();
    let b1 = (p.stacks.iter()).position(|s| s.mode == TURRET).unwrap();
    let input = p.stacks[b1].input;
    p.stacks[b1].when.list.push(Condition {
        input: Reads::Input(input),
        test: Test::ModeActive(HORNET),
        not: false,
    });
    p
}

/// A state's value, as the profile reads it (from a config's entries).
fn value(p: &Profile, config: ModeId, entry: usize) -> InputRef {
    p.game_states[config.0 - TURRET.0].used_for[entry][0]
}

fn button(n: u16) -> InputRef {
    InputRef {
        device: profile().stacks[0].input.device,
        control: Control::Button(n),
    }
}

/// Written and read back, the same file.
fn round_trip(p: &Profile) {
    // By the text: with no add-on installed, a game's values are numbered by what the profile reads, so a value no
    // longer read shifts the others' numbers on a reload; the file names them, the meaning stays.
    let written = write_profile(p);
    assert_eq!(write_profile(&parse_profile(&written).unwrap()), written);
}

/// A config is a mode: renamed and colored by the mode tree's own edits, one set of names.
#[test]
fn a_config_is_renamed_and_colored_as_a_mode() {
    let mut p = profile();
    assert_eq!(p.rename_mode(HORNET, "Hornet F7"), Ok(()));
    assert_eq!(p.mode_name(HORNET), "Hornet F7");
    assert_eq!(
        p.rename_mode(HORNET, "combat"),
        Err(ModeError::BadName),
        "a mode's"
    );
    assert_eq!(
        p.rename_mode(HORNET, "Turret"),
        Err(ModeError::BadName),
        "a config's"
    );
    assert_eq!(
        p.rename_mode(ModeId(1), "Rover"),
        Err(ModeError::BadName),
        "a mode named as a config"
    );
    assert_eq!(
        p.add_mode(ModeId::DEFAULT, None, "Rover"),
        Err(ModeError::BadName)
    );
    let color = crate::profile::MODE_PALETTE[7];
    assert_eq!(p.set_mode_color(HORNET, color), Ok(()));
    assert_eq!(p.mode_color(HORNET), color);
    round_trip(&p);
}

/// The tree's own edits leave the configs out: flat, never a parent, never the start mode.
#[test]
fn a_config_has_no_place_in_the_tree() {
    let mut p = profile();
    let before = p.clone();
    assert_eq!(p.move_mode(HORNET, ModeId(1)), Err(ModeError::GameState));
    assert!(!p.can_move_mode(HORNET, ModeId(1)));
    assert_eq!(p.move_mode(ModeId(1), HORNET), Err(ModeError::NoSuchMode));
    assert_eq!(
        p.add_mode(HORNET, None, "Under"),
        Err(ModeError::NoSuchMode)
    );
    assert_eq!(
        p.add_mode(ModeId::DEFAULT, Some(HORNET), "Beside"),
        Err(ModeError::GameState)
    );
    assert_eq!(p.set_start_mode(HORNET), Err(ModeError::NoSuchMode));
    assert_eq!(p, before);
}

/// A new config goes last, its parent the default mode, its color free and written down.
#[test]
fn a_new_config_goes_last_with_a_color_of_its_own() {
    let mut p = profile();
    let others: Vec<_> = (0..=p.modes.len())
        .map(ModeId)
        .chain(p.game_state_ids())
        .map(|m| p.mode_color(m))
        .collect();
    assert_eq!(p.add_game_state("Combat"), Ok(ModeId::game_state(3)));
    let new = &p.game_states[3];
    assert_eq!(new.mode.name, "Combat 2", "a mode's name taken");
    assert_eq!(new.mode.parent, ModeId::DEFAULT);
    assert!(new.used_for.is_empty());
    let color = new.mode.color.expect("written down");
    assert!(!others.contains(&color), "{color:?} in {others:?}");
    assert_eq!(p.add_game_state("  "), Err(ModeError::BadName));
    round_trip(&p);
}

/// The order is the priority: a move renumbers every reference (stacks, "is active", LEDs), the tree untouched.
#[test]
fn moving_a_config_renumbers_what_names_it() {
    let mut p = profile();
    let ids: Vec<_> = p.game_state_ids().map(|m| p.mode_id(m)).collect();
    let color = p.mode_color(ROVER);
    assert_eq!(p.move_game_state(ROVER, 0), Ok(()));
    let names: Vec<_> = p.game_state_ids().map(|m| p.mode_name(m)).collect();
    assert_eq!(names, ["Rover", "Turret", "Hornet"]);
    assert_eq!(
        p.game_state_ids().map(|m| p.mode_id(m)).collect::<Vec<_>>(),
        [ids[2], ids[0], ids[1]],
        "the hidden IDs travel"
    );
    assert_eq!(p.mode_color(ModeId::game_state(0)), color, "its color too");
    let mode_of = |p: &Profile, b: u16| {
        (p.stacks.iter())
            .find(|s| s.input == button(b) && s.mode != ModeId::DEFAULT)
            .unwrap()
            .mode
    };
    assert_eq!(mode_of(&p, 3), ModeId::game_state(0), "Rover's stack");
    assert_eq!(mode_of(&p, 1), ModeId::game_state(1), "Turret's stack");
    assert_eq!(mode_of(&p, 2), ModeId::game_state(2), "Hornet's stack");
    let turret = (p.stacks.iter())
        .find(|s| s.mode == ModeId::game_state(1))
        .unwrap();
    assert_eq!(
        turret.when.list[0].test,
        Test::ModeActive(ModeId::game_state(2)),
        "Hornet is active"
    );
    assert_eq!(p.mode_leds[0].mode, ModeId::game_state(2), "Hornet's LED");
    assert_eq!(p.modes[0].name, "Combat");

    // Back down: the last place, past the end too.
    assert_eq!(p.move_game_state(ModeId::game_state(0), 99), Ok(()));
    let mut back = profile();
    back.keep_colors();
    assert_eq!(
        p, back,
        "every reference back where it was, the colors written down"
    );
    assert_eq!(
        p.move_game_state(ModeId(1), 0),
        Err(ModeError::NoSuchMode),
        "a mode of the tree"
    );
    round_trip(&p);
}

/// A config is deleted as a mode, asked first with what goes: its stacks, the "is active" on it, its LEDs; the
/// configs after it move up a place.
#[test]
fn deleting_a_config_takes_what_reads_it() {
    let mut p = profile();
    let rover = p.mode_id(ROVER);
    let report = p.delete_report(HORNET).unwrap();
    assert_eq!(
        report,
        DeleteReport {
            children: vec![],
            parent: ModeId::DEFAULT,
            inputs: 1,
            zones: 0,
            switches: 0,
            conditions: 1,
            leds: 1,
            was_start: false,
        }
    );
    assert_eq!(p.delete_mode(HORNET), Ok(report));
    assert_eq!(p.game_states.len(), 2);
    assert_eq!(p.mode_id(ModeId::game_state(1)), rover, "Rover moved up");
    assert!(
        p.stacks.iter().all(|s| s.input != button(2)),
        "Hornet's stack went"
    );
    assert!(
        p.stacks.iter().all(|s| s.when.list.is_empty()),
        "Hornet is active went"
    );
    assert!(p.mode_leds.is_empty());
    let rover_stack = (p.stacks.iter()).find(|s| s.input == button(3)).unwrap();
    assert_eq!(rover_stack.mode, ModeId::game_state(1));
    assert_eq!(p.modes.len(), 1, "the tree untouched");
    round_trip(&p);
}

/// An entry: the add-on's state values, all true together; one game, each state once; the same as another is one;
/// none left removes it.
#[test]
fn entries_are_set_checked_and_merged() {
    let mut p = profile();
    let (turret, gunner) = (value(&p, TURRET, 0), value(&p, TURRET, 1));
    let hornet = value(&p, HORNET, 0);
    let driver = value(&p, ROVER, 0);

    // A new entry, two values; its order doesn't matter.
    assert_eq!(
        p.set_game_state_entry(TURRET, None, &[hornet, turret]),
        Ok(())
    );
    assert_eq!(p.game_states[0].used_for.len(), 3);
    let mut row = vec![turret, hornet];
    row.sort();
    assert_eq!(p.game_states[0].used_for[2], row);
    // The same again: one.
    assert_eq!(
        p.set_game_state_entry(TURRET, None, &[turret, hornet]),
        Ok(())
    );
    assert_eq!(p.game_states[0].used_for.len(), 3);

    // Refused, the profile as it was.
    let before = p.clone();
    for (bad, why) in [
        (vec![turret, driver], "two games"),
        (vec![turret, gunner], "the seat twice"),
        (vec![button(1)], "not a game state's value"),
    ] {
        assert_eq!(
            p.set_game_state_entry(TURRET, None, &bad),
            Err(ModeError::BadEntry),
            "{why}"
        );
    }
    assert_eq!(
        p.set_game_state_entry(TURRET, Some(9), &[turret]),
        Err(ModeError::NoSuchEntry)
    );
    assert_eq!(
        p.set_game_state_entry(ModeId(1), None, &[turret]),
        Err(ModeError::NoSuchMode)
    );
    assert_eq!(p, before);

    // Edited into a copy of another: one.
    assert_eq!(p.set_game_state_entry(TURRET, Some(2), &[gunner]), Ok(()));
    assert_eq!(p.game_states[0].used_for, [vec![turret], vec![gunner]]);
    // Edited: in place.
    assert_eq!(
        p.set_game_state_entry(TURRET, Some(0), &[turret, hornet]),
        Ok(())
    );
    assert_eq!(p.game_states[0].used_for[0], row);
    // Done with none left: removed.
    assert_eq!(p.set_game_state_entry(TURRET, Some(1), &[]), Ok(()));
    assert_eq!(p.game_states[0].used_for, [row.clone()]);
    // Found by its content, in any order (the GUI names an entry as it was opened).
    assert_eq!(p.find_game_state_entry(TURRET, &[hornet, turret]), Some(0));
    assert_eq!(p.find_game_state_entry(TURRET, &[gunner]), None);
    assert_eq!(
        p.set_game_state_entry(TURRET, None, &[]),
        Ok(()),
        "nothing to add"
    );
    assert_eq!(p.game_states[0].used_for.len(), 1);
    round_trip(&p);
}

/// A config's stacks are edited as a mode's: a first stack made there, and "use Default's stack" (the stack edits
/// refused a config's number before).
#[test]
fn a_configs_stacks_are_edited_as_a_modes() {
    let mut p = profile();
    let at = StackAt {
        mode: HORNET,
        input: button(4),
        block: 0,
    };
    assert_eq!(p.edit_stack(at, StackEdit::Add(NewAction::Key)), Ok(()));
    assert!(
        p.stacks
            .iter()
            .any(|s| s.mode == HORNET && s.input == button(4))
    );
    assert_eq!(p.use_parent_stack(button(1), TURRET), Ok(1));
    assert!(
        p.stacks.iter().all(|s| s.mode != TURRET),
        "Turret now reads Default's"
    );
    round_trip(&p);
}

/// Copy and New in a config, as in a mode (the tab's Edit / Copy / New over Default's stack).
#[test]
fn copy_and_new_make_a_configs_own_stack() {
    let mut p = profile();
    assert_eq!(p.copy_inherited(button(1), HORNET), Ok(1));
    let copied: Vec<_> = (p.stacks.iter())
        .filter(|s| s.mode == HORNET && s.input == button(1))
        .collect();
    assert_eq!(copied.len(), 1);
    assert_eq!(copied[0].actions, p.stacks[0].actions, "Default's actions");
    assert_eq!(p.new_stack_here(button(1), ROVER), Ok(()));
    assert!(
        (p.stacks.iter()).any(|s| s.mode == ROVER && s.input == button(1) && s.actions.is_empty())
    );
    round_trip(&p);
}
