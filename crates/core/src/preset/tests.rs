use super::*;
use crate::axis::Curve;
use crate::input::{Axis, Control, DeviceId, InputRef};
use crate::output::{VJoyAxis, VJoyId};
use crate::preset_store::Store;
use crate::profile::{Action, Stack};

fn soft() -> Preset {
    Preset {
        id: uuid::Uuid::from_u128(7),
        name: "Soft pitch".into(),
        setup: AxisSetup {
            curve: Curve::expo(0.5).unwrap(),
            ..AxisSetup::default()
        },
    }
}

fn presets(list: Vec<Preset>) -> Presets {
    Presets {
        curves: Store::new(list),
        ..Presets::default()
    }
}

fn axis_action(preset: Option<PresetLink>, setup: AxisSetup) -> Action {
    let mut action = Action::new(ActionKind::Axis {
        setup,
        target: VJoyAxis {
            device: VJoyId(1),
            axis: Axis::Y,
        }
        .into(),
    });
    action.preset = preset;
    action
}

fn by_name(name: &str) -> Option<PresetLink> {
    Some(PresetLink::by_name(name))
}

fn profile(actions: Vec<Action>) -> Profile {
    Profile {
        name: "t".into(),
        stacks: vec![Stack {
            input: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(1)),
                control: Control::Axis(Axis::Y),
            },
            mode: Default::default(),
            actions,
            when: Default::default(),
        }],
        ..Profile::default()
    }
}

#[test]
fn mounting_gives_linked_axes_their_preset_and_reports_missing_ones() {
    let presets = presets(vec![soft()]);
    let mut p = profile(vec![
        axis_action(by_name("soft PITCH"), AxisSetup::default()),
        axis_action(by_name("Nope"), AxisSetup::default()),
    ]);
    let problems = mount(&mut p, &presets);
    let a = &p.stacks[0].actions[0];
    assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup));
    let link = a.preset.as_ref().unwrap();
    assert_eq!(
        (link.id, link.name.as_str()),
        (Some(soft().id), "Soft pitch"),
        "a link by name found once: the ID and the name as it is now"
    );
    assert_eq!(
        problems,
        ["stack 1, action 2: no preset \"Nope\" in the presets folder"]
    );
}

#[test]
fn a_link_follows_the_id_not_the_name() {
    let renamed = Preset {
        name: "Precision".into(),
        ..soft()
    };
    let other = Preset {
        id: uuid::Uuid::from_u128(8),
        setup: AxisSetup::default(),
        ..soft()
    };
    // The link names "Soft pitch" (renamed since) by ID 7; another preset is called "Soft pitch" now.
    let mut p = profile(vec![axis_action(
        Some(PresetLink::of(&soft())),
        AxisSetup::default(),
    )]);
    assert!(mount(&mut p, &presets(vec![other, renamed])).is_empty());
    let a = &p.stacks[0].actions[0];
    assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup));
    assert_eq!(
        a.preset.as_ref().unwrap().name,
        "Precision",
        "its name refreshed"
    );
}

#[test]
fn a_copy_keeps_the_setup_and_drops_the_link() {
    let presets = presets(vec![soft()]);
    let mut p = profile(vec![axis_action(
        by_name("Soft pitch"),
        AxisSetup::default(),
    )]);
    mount(&mut p, &presets);
    assert_eq!(preset_store::detach_all(&mut p, &soft()), 1);
    let action = &p.stacks[0].actions[0];
    assert_eq!(action.preset, None);
    assert!(matches!(&action.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup));
}

#[test]
fn a_deleted_preset_leaves_marked_copies_that_write_and_read_back() {
    let presets = presets(vec![soft()]);
    let mut p = profile(vec![
        axis_action(by_name("Soft pitch"), AxisSetup::default()),
        axis_action(by_name("Other"), AxisSetup::default()),
    ]);
    mount(&mut p, &presets);
    assert_eq!(delete(&mut p, &soft()), 1);
    let a = &p.stacks[0].actions[0];
    assert_eq!(
        (a.preset.as_ref(), a.was_preset.as_deref()),
        (None, Some("Soft pitch"))
    );
    assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup));
    // The other link is untouched.
    assert_eq!(p.stacks[0].actions[1].preset, by_name("Other"));
    p.stacks[0].actions.truncate(1);
    let text = crate::config::write_profile(&p);
    assert!(text.contains("was_preset = \"Soft pitch\""), "{text}");
    assert_eq!(crate::config::parse_profile(&text).unwrap(), p);
}

#[test]
fn a_link_to_a_deleted_preset_mounts_its_newest_copy_marked() {
    let older = Preset {
        setup: AxisSetup::default(),
        ..soft()
    };
    let archived = vec![
        ("soft-pitch-3".into(), soft()),
        ("soft-pitch".into(), older.clone()),
        ("soft-pitch-2".into(), older),
    ];
    let presets = Presets {
        curves: Store::with_deleted(vec![], archived),
        ..Presets::default()
    };
    assert!(
        presets.curves.by_name("Soft pitch").is_none(),
        "not offered as a preset"
    );
    for link in [PresetLink::by_name("soft pitch"), PresetLink::of(&soft())] {
        let mut p = profile(vec![axis_action(Some(link), AxisSetup::default())]);
        assert!(mount(&mut p, &presets).is_empty(), "it loads: not missing");
        let a = &p.stacks[0].actions[0];
        assert_eq!(
            (a.preset.as_ref(), a.was_preset.as_deref()),
            (None, Some("Soft pitch"))
        );
        assert!(
            matches!(&a.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup),
            "the newest copy, -3"
        );
    }
    // The preset back in the folder wins over the archive.
    let back = Presets {
        curves: Store::with_deleted(
            vec![soft()],
            vec![(
                "soft-pitch".into(),
                Preset {
                    setup: AxisSetup::default(),
                    ..soft()
                },
            )],
        ),
        ..Presets::default()
    };
    let mut p = profile(vec![axis_action(
        by_name("Soft pitch"),
        AxisSetup::default(),
    )]);
    mount(&mut p, &back);
    let a = &p.stacks[0].actions[0];
    assert_eq!(a.preset, Some(PresetLink::of(&soft())));
    assert!(matches!(&a.kind, ActionKind::Axis { setup, .. } if *setup == soft().setup));
    assert_eq!(file_stem("Soft pitch (SC)"), "soft-pitch-sc");
    assert_eq!(file_stem("  Précis  "), "précis");
    assert_eq!(file_stem("!!"), "preset");
    // Windows' device names get a word after them, any case; a name merely starting so doesn't.
    for name in ["con", "PRN", "Aux", "nul", "COM1", "com0", "Lpt9", "com¹"] {
        assert_eq!(
            file_stem(name),
            format!("{}-preset", name.to_lowercase()),
            "{name}"
        );
    }
    for name in ["Comfy", "Com10", "Auxiliary", "LPT", "NULL"] {
        assert!(!file_stem(name).ends_with("-preset"), "{name}");
    }
    // Cut to MAX_STEM, never ending on a dash.
    let long = file_stem(&"ab ".repeat(40));
    assert!(
        long.chars().count() <= MAX_STEM && !long.ends_with('-'),
        "{long}"
    );
}

#[test]
fn missing_presets_list_their_places_once_each() {
    let presets = presets(vec![soft()]);
    let mut p = profile(vec![
        axis_action(by_name("Nope"), AxisSetup::default()),
        axis_action(by_name("nope"), AxisSetup::default()),
        axis_action(by_name("Soft pitch"), AxisSetup::default()),
    ]);
    let mut x = p.stacks[0].clone();
    x.input.control = Control::Axis(Axis::X);
    p.stacks.push(x);
    mount(&mut p, &presets);
    let found = missing(&p, &presets);
    assert_eq!(found.len(), 1, "one per name, case apart");
    assert_eq!(found[0].name, "Nope");
    let inputs: Vec<_> = found[0].places.iter().map(|(_, i)| i.control).collect();
    assert_eq!(inputs, [Control::Axis(Axis::Y), Control::Axis(Axis::X)]);
}

#[test]
fn identical_copies_link_back_and_others_dont() {
    let other = Preset {
        id: uuid::Uuid::from_u128(8),
        name: "Other".into(),
        setup: AxisSetup::default(),
    };
    let mut p = profile(vec![
        axis_action(None, soft().setup),
        axis_action(None, AxisSetup::default()),
        axis_action(Some(PresetLink::of(&other)), soft().setup),
    ]);
    assert_eq!(link_same(&mut p, &soft()), 1);
    let links: Vec<_> = (p.stacks[0].actions.iter())
        .map(|a| a.preset.clone())
        .collect();
    assert_eq!(
        links,
        [
            Some(PresetLink::of(&soft())),
            None,
            Some(PresetLink::of(&other))
        ]
    );
    let used = preset_store::uses([&p], &Store::new(vec![soft(), other.clone()]));
    assert_eq!(used[&soft().id], [(0, 0, 0)]);
    assert_eq!(used[&other.id], [(0, 0, 2)]);
}
