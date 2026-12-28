//! The shared logic, on the macro kind (the smallest); the curve and LED tests run it through their own kinds.

use super::*;
use crate::input::{Control, DeviceId, InputRef};
use crate::macro_preset::MacroPreset;
use crate::macros::Macro;
use crate::profile::{ActionKind, Stack};

fn id(n: u128) -> PresetId {
    Uuid::from_u128(n)
}

fn preset(n: u128, name: &str) -> MacroPreset {
    MacroPreset {
        id: id(n),
        name: name.into(),
        steps: Macro::default(),
    }
}

fn macro_action(link: Option<PresetLink>) -> Action {
    Action::new(ActionKind::Macro {
        steps: Macro::default(),
        repeat: None,
        preset: link,
        was_preset: None,
    })
}

fn profile(actions: Vec<Action>) -> Profile {
    Profile {
        name: "t".into(),
        stacks: vec![Stack {
            input: InputRef {
                device: DeviceId(Uuid::from_u128(1)),
                control: Control::Button(1),
            },
            mode: Default::default(),
            actions,
            when: Default::default(),
        }],
        ..Profile::default()
    }
}

fn links(p: &Profile) -> Vec<Option<PresetLink>> {
    (p.stacks[0].actions.iter())
        .map(|a| MacroPreset::link(a).cloned())
        .collect()
}

#[test]
fn loading_never_refuses_a_file_and_says_what_it_fixed() {
    let files = vec![
        ("gear".to_string(), preset(1, "Gear")),
        ("gear-copy".to_string(), preset(1, "Flaps")), // a copy by hand: the ID taken
        ("gear-2".to_string(), preset(2, "gear")),     // from another PC: the name taken
        ("gear-2b".to_string(), preset(3, "Gear 2")),  // an existing "Gear 2" is skipped
        ("old".to_string(), preset(0, "Old")),         // today's files: no ID
    ];
    let (store, fixed) = Store::load(files, Vec::new());
    let names: Vec<_> = store.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["Gear", "Flaps", "gear 3", "Gear 2", "Old"]);
    let ids: Vec<_> = store.iter().map(|p| p.id).collect();
    assert!(
        (ids.iter().enumerate()).all(|(i, a)| !a.is_nil() && !ids[..i].contains(a)),
        "every ID set and unique: {ids:?}"
    );
    assert_eq!((ids[0], ids[2], ids[3]), (id(1), id(2), id(3)), "kept");
    let said: Vec<_> = (fixed.iter())
        .map(|f| (f.stem.as_str(), f.renamed_from.as_deref(), f.id))
        .collect();
    assert_eq!(
        said,
        [
            ("gear-copy", None, Some(IdFix::Duplicate)),
            ("gear-2", Some("gear"), None),
            ("old", None, Some(IdFix::Given)),
        ]
    );
    assert_eq!(
        fixed[0].preset,
        store.iter().nth(1).unwrap().clone(),
        "as fixed"
    );
}

#[test]
fn an_id_given_at_load_is_the_same_at_every_load() {
    // The file couldn't be written back (read-only, locked): the next launch must give the same IDs, or a profile
    // linking one loses its preset.
    let files = || {
        vec![
            ("old".to_string(), preset(0, "Old")),
            ("old-again".to_string(), preset(0, " old ")), // same name, no ID: told apart by its file
            ("gear".to_string(), preset(1, "Gear")),
            ("gear-copy".to_string(), preset(1, "Flaps")), // a copy by hand
        ]
    };
    let archived = || vec![("ancient".to_string(), preset(0, "Ancient"))];
    let (a, _) = Store::load(files(), archived());
    let (b, _) = Store::load(files(), archived());
    let ids = |s: &Store<MacroPreset>| s.iter().map(|p| p.id).collect::<Vec<_>>();
    assert_eq!(ids(&a), ids(&b), "stable across loads");
    let all = ids(&a);
    assert!(
        (all.iter().enumerate()).all(|(i, x)| !x.is_nil() && !all[..i].contains(x)),
        "set and unique: {all:?}"
    );
    let gone = |s: &Store<MacroPreset>| s.find_deleted(&PresetLink::by_name("Ancient")).unwrap().id;
    assert_eq!(gone(&a), gone(&b), "an archived copy too");
    // The same-named preset of today's files on another PC gets the same ID.
    let (other_pc, _) = Store::load(vec![("x".to_string(), preset(0, "OLD"))], Vec::new());
    assert_eq!(other_pc.iter().next().unwrap().id, all[0]);
}

#[test]
fn two_kinds_of_one_name_get_two_ids() {
    // A curve "Gear" and an LED preset "Gear" got one ID, and the curve's Archive packed the
    // LED file too.
    let (macros, _) = Store::load(vec![("gear".to_string(), preset(0, "Gear"))], Vec::new());
    let led = crate::led_preset::LedPreset {
        id: Uuid::nil(),
        name: "Gear".into(),
        lines: Vec::new(),
        off: Vec::new(),
        toggle: false,
        on_press: false,
    };
    let (leds, _) = Store::load(vec![("gear".to_string(), led)], Vec::new());
    assert_ne!(
        macros.iter().next().unwrap().id,
        leds.iter().next().unwrap().id
    );
}

#[test]
fn a_rename_changes_no_profile_and_every_link_still_finds_it() {
    let store = Store::new(vec![preset(1, "gna"), preset(2, "Other")]);
    let mut p = profile(vec![macro_action(Some(PresetLink::by_name("GNA")))]);
    assert!(mount(&mut p, &store).is_empty());
    let before = p.clone();
    // A rename, "gna" → "Blabla"; the profile isn't touched at all.
    let renamed = store.rename(id(1), "Blabla").unwrap();
    assert_eq!((renamed.id, renamed.name.as_str()), (id(1), "Blabla"));
    let store = Store::new(vec![renamed, preset(2, "Other")]);
    // A Ctrl+Z brings back the profile as it was (its link says "gna"): it still finds the preset, by its ID.
    let mut undone = before.clone();
    assert!(mount(&mut undone, &store).is_empty());
    assert_eq!(
        links(&undone)[0].as_ref().unwrap().name,
        "Blabla",
        "the name refreshed"
    );
    assert_eq!(undone, before, "only the ID counts: the same profile");
    // Taken (case aside), empty, its own name in another case, an ID not there.
    assert_eq!(store.rename(id(1), "other"), Err(PresetError::NameTaken));
    assert_eq!(store.rename(id(1), "  "), Err(PresetError::NoName));
    assert_eq!(store.rename(id(1), "BLABLA").unwrap().name, "BLABLA");
    assert_eq!(store.rename(id(9), "New"), Err(PresetError::NotThere));
}

#[test]
fn a_link_with_an_id_never_falls_back_on_a_name() {
    // A preset deleted then made again under the same name is another preset: the old link mounts the archive.
    let gone = preset(1, "Gear");
    let store = Store::with_deleted(vec![preset(2, "Gear")], vec![("gear".into(), gone.clone())]);
    let mut p = profile(vec![macro_action(Some(PresetLink::of(&gone)))]);
    assert!(mount(&mut p, &store).is_empty());
    assert_eq!(links(&p), [None]);
    let ActionKind::Macro { was_preset, .. } = &p.stacks[0].actions[0].kind else {
        panic!()
    };
    assert_eq!(was_preset.as_deref(), Some("Gear"));
    // Nowhere at all: missing, said by the name beside the ID, the link kept for the day it's back.
    let mut p = profile(vec![macro_action(Some(PresetLink::of(&preset(5, "Far"))))]);
    assert_eq!(
        mount(&mut p, &Store::new(vec![preset(2, "Far")])),
        ["stack 1, action 1: no macro preset \"Far\" in the presets folder"]
    );
    assert_eq!(links(&p)[0].as_ref().unwrap().id, Some(id(5)));
}

#[test]
fn save_as_link_detach_update_delete_and_uses() {
    let store = Store::new(vec![preset(1, "Gear")]);
    let mut p = profile(vec![macro_action(None), macro_action(None)]);
    assert_eq!(
        save_as(
            &mut p,
            0,
            0,
            crate::preset_store::new_id(),
            " gear ",
            &store
        )
        .unwrap_err(),
        PresetError::NameTaken
    );
    assert_eq!(
        save_as(&mut p, 0, 0, crate::preset_store::new_id(), "", &store).unwrap_err(),
        PresetError::NoName
    );
    let new = save_as(
        &mut p,
        0,
        0,
        crate::preset_store::new_id(),
        " Flaps ",
        &store,
    )
    .unwrap();
    assert_eq!(new.name, "Flaps");
    assert!(!new.id.is_nil() && new.id != id(1), "a new ID");
    link(&mut p, 0, 1, &new);
    assert_eq!(
        links(&p),
        [Some(PresetLink::of(&new)), Some(PresetLink::of(&new))]
    );
    let store = Store::new(vec![preset(1, "Gear"), new.clone()]);
    assert_eq!(
        uses([&p, &p], &store)[&new.id],
        [(0, 0, 0), (0, 0, 1), (1, 0, 0), (1, 0, 1)]
    );
    detach::<MacroPreset>(&mut p, 0, 1);
    assert_eq!(links(&p)[1], None);
    let edited = MacroPreset {
        steps: Macro::new(vec![crate::macros::Step::tap(crate::macros::Target::Key(
            crate::keys::KeyCombo::parse("G").unwrap(),
        ))]),
        ..new.clone()
    };
    assert_eq!(update(&mut p, &edited), 1);
    assert!(
        matches!(&p.stacks[0].actions[0].kind, ActionKind::Macro { steps, .. } if *steps == edited.steps)
    );
    assert_eq!(delete(&mut p, &new), 1);
    assert_eq!(links(&p), [None, None]);
}

#[test]
fn links_compare_by_id_and_by_name_only_without_one() {
    let a = PresetLink::of(&preset(1, "Gear"));
    let renamed = PresetLink::of(&preset(1, "Landing gear"));
    let other = PresetLink::of(&preset(2, "Gear"));
    assert_eq!(a, renamed);
    assert_ne!(a, other);
    assert_eq!(PresetLink::by_name("gear"), PresetLink::by_name("GEAR"));
    assert!(PresetLink::by_name("gear").is(&preset(2, "Gear")));
    assert!(!a.is(&preset(2, "Gear")));
    assert_eq!(copy_number("soft-pitch-b", "Soft pitch"), 1);
    assert_eq!(copy_number("soft-pitch-1", "Soft pitch"), 1);
    assert_eq!(copy_number("renamed-7", "Soft pitch"), 1);
    assert_eq!(
        copy_number("f-16", "F-16"),
        1,
        "a plane number isn't a copy number"
    );
    assert_eq!(copy_number("f-16-2", "F-16"), 2);
}

#[test]
fn after_a_rename_the_names_beside_the_links_follow_in_memory_only() {
    let store = Store::new(vec![preset(1, "gna")]);
    let mut p = profile(vec![macro_action(Some(PresetLink::by_name("gna")))]);
    mount(&mut p, &store);
    let saved = p.clone();
    let store = Store::new(vec![store.rename(id(1), "Blabla").unwrap()]);
    refresh_names(&mut p, &store);
    assert_eq!(links(&p)[0].as_ref().unwrap().name, "Blabla");
    assert_eq!(p, saved, "not an edit: the same profile");
}

#[test]
fn a_macro_preset_twice_in_one_stack_is_refused() {
    // The exact same action twice in one stack.
    use crate::stack_edit::{StackAt, StackEdit, StackEditError};
    let gear = PresetLink::of(&preset(1, "Gear"));
    let mut p = profile(vec![macro_action(Some(gear.clone())), macro_action(None)]);
    let actions = &p.stacks[0].actions;
    assert!(twice_in_stack(
        actions,
        Some(1),
        &macro_action(Some(gear.clone()))
    ));
    assert!(
        !twice_in_stack(actions, Some(0), &macro_action(Some(gear.clone()))),
        "itself"
    );
    assert!(!twice_in_stack(
        actions,
        Some(1),
        &macro_action(Some(PresetLink::of(&preset(2, "Flaps"))))
    ));
    let at = StackAt {
        mode: Default::default(),
        input: p.stacks[0].input,
        block: 0,
    };
    assert_eq!(
        p.edit_stack(
            at,
            StackEdit::Replace(1, Box::new(macro_action(Some(gear))))
        ),
        Err(StackEditError::SamePresetTwice)
    );
    assert_eq!(links(&p)[1], None, "nothing changed");
}
