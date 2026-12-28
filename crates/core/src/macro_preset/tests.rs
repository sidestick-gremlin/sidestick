//! Macro presets, PC-wide as the LED presets (DESIGN.md "The stack editor", point 9).

use super::*;
use crate::config::{parse_macro_preset, parse_profile, write_macro_preset, write_profile};
use crate::keys::KeyCombo;
use crate::macros::{Repeat, RepeatStop, Step, Target};
use crate::preset_store::{PresetError, Store, delete, detach, save_as, update, uses};
use std::time::Duration;

/// Button 1: its own macro (G, then LShift held while A), repeated. Button 2: linked to "Gear down", repeated
/// differently. Button 3: linked to "Gear down" too.
const PROFILE: &str = r#"format = 1
[profile]
name = "Presets"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
steps = [{ key = "G" }, { down = { key = "LShift" } }, { key = "A" }, { up = { key = "LShift" } }]
repeat_ms = 1000

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
macro_preset = "Gear down"
repeat_ms = 500
repeat = "held"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
macro_preset = "gear DOWN"
"#;

fn key(k: &str) -> Target {
    Target::Key(KeyCombo::parse(k).unwrap())
}

fn gear() -> MacroPreset {
    MacroPreset {
        id: uuid::Uuid::from_u128(9),
        name: "Gear down".into(),
        steps: Macro::new(vec![
            Step::tap(key("G")),
            Step::wait(Duration::from_millis(500)),
        ]),
    }
}

fn presets(list: Vec<MacroPreset>, deleted: Vec<MacroPreset>) -> Presets {
    let deleted = deleted
        .into_iter()
        .map(|p| (crate::preset::file_stem(&p.name), p))
        .collect();
    Presets {
        macros: Store::with_deleted(list, deleted),
        ..Presets::default()
    }
}

fn kind(p: &Profile, s: usize) -> &ActionKind {
    &p.stacks[s].actions[0].kind
}

fn steps(p: &Profile, s: usize) -> &Macro {
    match kind(p, s) {
        ActionKind::Macro { steps, .. } => steps,
        other => panic!("not a macro: {other:?}"),
    }
}

fn link(p: &Profile, s: usize) -> (Option<&str>, Option<&str>) {
    match kind(p, s) {
        ActionKind::Macro {
            preset, was_preset, ..
        } => (
            preset.as_ref().map(|l| l.name.as_str()),
            was_preset.as_deref(),
        ),
        other => panic!("not a macro: {other:?}"),
    }
}

#[test]
fn a_preset_file_reads_and_writes_back() {
    let text = write_macro_preset(&MacroPreset {
        id: uuid::Uuid::from_u128(5),
        name: "Shifted".into(),
        steps: Macro::new(vec![Step::Hold {
            target: key("LShift"),
            steps: vec![Step::Tap {
                target: key("A"),
                hold: Some(Duration::from_millis(150)),
            }],
        }]),
    });
    assert!(
        text.contains(
            "[macro_preset]\nid = \"00000000-0000-0000-0000-000000000005\"\nname = \"Shifted\"\nsteps = [\n  { down = { key = \"LShift\" } },"
        ),
        "{text}"
    );
    let back = parse_macro_preset(&text).unwrap();
    assert_eq!(write_macro_preset(&back), text);
    assert!(
        parse_macro_preset("format = 1\n[macro_preset]\nname = \" \"\nsteps = [{ key = \"G\" }]\n")
            .is_err()
    );
    assert!(
        parse_macro_preset(
            "format = 1\n[macro_preset]\nname = \"X\"\nsteps = [{ up = { key = \"G\" } }]\n"
        )
        .is_err(),
        "an up with nothing down"
    );
}

#[test]
fn mounting_gives_linked_buttons_the_presets_steps_and_keeps_their_repeat() {
    let mut p = parse_profile(PROFILE).unwrap();
    assert!(mount(&mut p, &presets(vec![gear()], vec![])).is_empty());
    assert_eq!(*steps(&p, 1), gear().steps);
    assert_eq!(*steps(&p, 2), gear().steps, "the name, case aside");
    assert!(matches!(
        kind(&p, 1),
        ActionKind::Macro {
            repeat: Some(Repeat {
                stop: RepeatStop::Held,
                ..
            }),
            ..
        }
    ));
    // Written back: still only the links.
    let written = write_profile(&p);
    assert_eq!(written.matches("macro_preset").count(), 2, "{written}");
    assert!(!written.contains("wait_ms = 500"), "{written}");
}

#[test]
fn a_missing_preset_leaves_its_buttons_doing_nothing() {
    let mut p = parse_profile(PROFILE).unwrap();
    let problems = mount(&mut p, &Presets::default());
    assert_eq!(problems.len(), 2, "{problems:#?}");
    assert!(steps(&p, 1).steps().is_empty());
    assert_eq!(steps(&p, 1).length(), Duration::ZERO);
    assert_eq!(link(&p, 1), (Some("Gear down"), None), "the link stays");
}

#[test]
fn a_deleted_presets_link_loads_as_a_marked_copy() {
    let mut p = parse_profile(PROFILE).unwrap();
    assert!(mount(&mut p, &presets(vec![], vec![gear()])).is_empty());
    assert_eq!(*steps(&p, 1), gear().steps);
    assert_eq!(link(&p, 1), (None, Some("Gear down")));
    let written = write_profile(&p);
    assert!(written.contains("was_preset = \"Gear down\""), "{written}");
}

#[test]
fn save_as_load_detach_and_edit_for_all() {
    let mut p = parse_profile(PROFILE).unwrap();
    let none = Presets::default();
    assert_eq!(
        save_as(
            &mut p,
            0,
            0,
            crate::preset_store::new_id(),
            " ",
            &none.macros
        ),
        Err(PresetError::NoName)
    );
    assert_eq!(
        save_as(
            &mut p,
            0,
            0,
            crate::preset_store::new_id(),
            "gear down",
            &presets(vec![gear()], vec![]).macros
        ),
        Err(PresetError::NameTaken)
    );
    assert_eq!(
        save_as(
            &mut p,
            9,
            0,
            crate::preset_store::new_id(),
            "X",
            &none.macros
        ),
        Err(PresetError::WrongAction)
    );
    let own = steps(&p, 0).clone();
    let shifted = save_as(
        &mut p,
        0,
        0,
        crate::preset_store::new_id(),
        " Shifted ",
        &none.macros,
    )
    .unwrap();
    assert_eq!(shifted.name, "Shifted");
    assert_eq!(shifted.steps, own);
    assert_eq!(link(&p, 0), (Some("Shifted"), None));
    // Load: button 2 takes Shifted's steps; its repeat stays.
    link_to(&mut p, 1, &shifted);
    assert_eq!(*steps(&p, 1), own);
    assert!(matches!(
        kind(&p, 1),
        ActionKind::Macro {
            repeat: Some(_),
            ..
        }
    ));
    // Edit for all: both buttons follow.
    let edited = MacroPreset {
        steps: Macro::new(vec![Step::tap(key("H"))]),
        ..shifted.clone()
    };
    assert_eq!(update(&mut p, &edited), 2);
    assert_eq!(*steps(&p, 0), edited.steps);
    assert_eq!(*steps(&p, 1), edited.steps);
    // Detach: button 1 keeps the steps as its own; an edit no longer reaches it.
    detach::<MacroPreset>(&mut p, 0, 0);
    assert_eq!(link(&p, 0), (None, None));
    assert_eq!(update(&mut p, &shifted), 1);
    assert_eq!(*steps(&p, 0), edited.steps);
}

fn link_to(p: &mut Profile, s: usize, preset: &MacroPreset) {
    crate::preset_store::link(p, s, 0, preset);
}

#[test]
fn delete_and_uses() {
    let mut p = parse_profile(PROFILE).unwrap();
    mount(&mut p, &presets(vec![gear()], vec![]));
    let other = p.clone();
    let used = uses([&p, &other], &presets(vec![gear()], vec![]).macros);
    assert_eq!(
        used[&gear().id],
        [(0, 1, 0), (0, 2, 0), (1, 1, 0), (1, 2, 0)]
    );
    assert_eq!(delete(&mut p, &gear()), 2);
    assert_eq!(link(&p, 2), (None, Some("Gear down")));
    assert_eq!(
        *steps(&p, 2),
        gear().steps,
        "the steps stay, as its own copy"
    );
}

#[test]
fn a_missing_preset_is_an_orange_finding_with_its_places() {
    let p = parse_profile(PROFILE).unwrap();
    assert!(crate::go::missing_macro_presets(&p, &presets(vec![gear()], vec![])).is_empty());
    assert!(
        crate::go::missing_macro_presets(&p, &presets(vec![], vec![gear()])).is_empty(),
        "a deleted one mounts as a copy"
    );
    let missing = crate::go::missing_macro_presets(&p, &Presets::default());
    assert_eq!(missing.len(), 1, "one name, two places");
    assert_eq!(missing[0].places.len(), 2);
    let v = crate::go::Verdict::Go.with_missing_macro_presets(&missing);
    assert!(v.allows(false), "never a block");
    assert_eq!(v.level(), crate::level::Level::Orange);
}
