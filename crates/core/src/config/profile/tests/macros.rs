//! Macros.

use super::*;
use crate::keys::KeyCombo;
use std::time::Duration;

use crate::macros::{Macro, Step, Target, Wait};
use crate::profile::ActionKind;

const STICK: &str = "00000000-0000-0000-0000-000000000001";

fn macro_of(p: &crate::profile::Profile, s: usize) -> (&Macro, Option<&str>) {
    match &p.stacks[s].actions[0].kind {
        ActionKind::Macro { steps, preset, .. } => {
            (steps, preset.as_ref().map(|l| l.name.as_str()))
        }
        other => panic!("not a macro: {other:?}"),
    }
}

#[test]
fn a_buttons_own_macro_reads_and_writes_back() {
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nrepeat_ms = 1000\nrepeat = 3\nsteps = [\n\
           {{ key = \"G\" }},\n\
           {{ key = \"L\", hold_ms = 500 }},\n\
           {{ down = {{ key = \"LShift\" }} }},\n\
           {{ vjoy = 1, button = 3 }},\n\
           {{ up = {{ key = \"LShift\" }} }},\n\
           {{ mouse = \"wheel-up\" }},\n\
           {{ device = \"{STICK}\", button = 9 }},\n\
           {{ wait_ms = 200 }},\n]\n"
    ));
    let p = parse_profile(&text).unwrap();
    let (m, preset) = macro_of(&p, 0);
    assert_eq!(preset, None);
    assert_eq!(m.steps().len(), 6, "LShift's group is one step");
    assert!(
        matches!(&m.steps()[2], Step::Hold { steps, .. } if steps.len() == 1),
        "the vJoy button under LShift"
    );
    assert_eq!(
        m.steps()[0],
        Step::tap(Target::Key(KeyCombo::parse("G").unwrap())),
        "default time: none stored"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("steps = [\n  { key = \"G\" },\n  { key = \"L\", hold_ms = 500 },\n  { down = { key = \"LShift\" } },"),
        "{written}"
    );
    assert!(
        written.contains("repeat_ms = 1000\nrepeat = 3\n"),
        "{written}"
    );
    assert!(!written.contains("[[macro]]"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_hand_written_macro_section_gives_each_button_its_own_copy() {
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ macro = \"gear down\" }}\nrepeat_ms = 500\nrepeat = \"held\"\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\
         [[stack.action]]\nto = {{ macro = \"Gear down\" }}\n\
         [[macro]]\nname = \"Gear down\"\nsteps = [{{ key = \"G\" }}, {{ wait_ms = 100 }}]\n"
    ));
    let p = parse_profile(&text).unwrap();
    assert_eq!(macro_of(&p, 0).0, macro_of(&p, 1).0);
    assert_eq!(macro_of(&p, 0).0.steps().len(), 2);
    assert_eq!(p.macros().count(), 2);
    let written = write_profile(&p);
    assert!(
        !written.contains("[[macro]]"),
        "written in each action: {written}"
    );
    assert!(written.contains("repeat = \"held\""), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_macro_linked_to_a_preset_writes_only_the_link() {
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nmacro_preset = \"Gear down\"\nrepeat_ms = 700\n"
    ));
    let p = parse_profile(&text).unwrap();
    let (m, preset) = macro_of(&p, 0);
    assert_eq!(preset, Some("Gear down"));
    assert!(m.steps().is_empty(), "mounted at load");
    let written = write_profile(&p);
    assert!(
        written.contains("macro_preset = \"Gear down\"\nrepeat_ms = 700\n"),
        "{written}"
    );
    assert!(!written.contains("steps"), "{written}");
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_recorded_wait_keeps_its_mark() {
    let text = header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nsteps = [\n\
           {{ key = \"G\", hold_ms = 80 }},\n\
           {{ wait_ms = 340, recorded = true }},\n\
           {{ wait_ms = 210 }},\n]\n"
    ));
    let p = parse_profile(&text).unwrap();
    let (m, _) = macro_of(&p, 0);
    assert_eq!(
        m.steps()[1..],
        [
            Step::Wait(Wait::recorded(Duration::from_millis(340))),
            Step::wait(Duration::from_millis(210)),
        ]
    );
    let written = write_profile(&p);
    assert!(
        written.contains("  { wait_ms = 340, recorded = true },\n  { wait_ms = 210 },\n"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn macros_are_checked() {
    let found = problems(&header(&format!(
        "[[macro]]\nname = \"M\"\nsteps = [\n\
           {{ key = \"G\", wait_ms = 100 }},\n\
           {{ wait_ms = 100, hold_ms = 50 }},\n\
           {{ down = {{ key = \"A\" }}, hold_ms = 50 }},\n\
           {{ vjoy = 1 }},\n\
           {{ key = \"A\", recorded = true }},\n]\n\
         [[macro]]\nname = \"m\"\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ macro = \"Nope\" }}\n\
         [[stack.action]]\nto = {{ macro = \"M\" }}\nrepeat = \"held\"\n\
         [[stack.action]]\nto = {{ key = \"A\" }}\nrepeat_ms = 100\n\
         [[stack.action]]\nsteps = [{{ down = {{ key = \"A\" }} }}, {{ down = {{ key = \"B\" }} }}, {{ up = {{ key = \"A\" }} }}]\n\
         [[stack.action]]\nsteps = [{{ key = \"A\" }}]\nmacro_preset = \"P\"\n\
         [[stack.action]]\nsteps = []\n"
    )));
    let expected = [
        "macro 1 (\"M\"), step 1: a step is one of",
        "macro 1 (\"M\"), step 2: a wait has no `hold_ms`",
        "macro 1 (\"M\"), step 3: `down` and `up` have no `hold_ms`",
        "macro 1 (\"M\"), step 4: one of: `key`",
        "macro 1 (\"M\"), step 5: only a wait is `recorded`",
        "macro 2 (\"m\"): the name is used twice",
        "macro 2 (\"m\"), no steps",
        "no macro \"Nope\"",
        "`repeat` needs `repeat_ms`",
        "`repeat_ms` and `repeat` only apply to a macro",
        "\"A\" let go while \"B\", pressed after it, is still down: holds must nest",
        "`macro_preset` is the macro's steps: no `steps` beside it",
        "`steps`: no steps",
    ];
    assert_eq!(found.len(), expected.len(), "{found:#?}");
    for (found, expected) in found.iter().zip(expected) {
        assert!(found.contains(expected), "{found}");
    }
}

#[test]
fn macro_loops_are_refused() {
    // Button 1's macro presses button 2, whose stack starts a macro pressing button 1 (in another mode).
    let found = problems(&header(&format!(
        "[[mode]]\nid = \"m1\"\nname = \"Other\"\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\nmode = \"m1\"\n\
         [[stack.action]]\nsteps = [{{ device = \"{STICK}\", button = 2 }}]\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\
         [[stack.action]]\nsteps = [{{ device = \"{STICK}\", button = 1 }}]\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 3 }}\n\
         [[stack.action]]\nswitch = {{ hard = \"m1\" }}\n"
    )));
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0]
            .contains("macros in a loop: button 1's macro → button 2's macro → button 1's macro"),
        "{}",
        found[0]
    );
    // Through a preset: its steps are in only once mounted, which says it.
    let mut p = parse_profile(&header(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nsteps = [{{ device = \"{STICK}\", button = 2 }}]\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 2 }}\n\
         [[stack.action]]\nmacro_preset = \"B\"\n"
    )))
    .unwrap();
    let back = crate::macro_preset::MacroPreset {
        id: uuid::Uuid::from_u128(3),
        name: "B".into(),
        steps: Macro::new(vec![Step::tap(Target::Device(p.stacks[0].input))]),
    };
    let presets = crate::preset::Presets {
        macros: crate::preset_store::Store::new(vec![back]),
        ..Default::default()
    };
    let found = crate::macro_preset::mount(&mut p, &presets);
    assert_eq!(found.len(), 1, "{found:#?}");
    assert!(
        found[0].starts_with("macros in a loop: button 1's macro → \"B\" → button 1's macro"),
        "{}",
        found[0]
    );
}

#[test]
fn waits_holds_and_repeats_have_their_limits() {
    // Refused with a message, never rewritten.
    let with = |action: &str| {
        header(&format!(
            "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\n{action}\n"
        ))
    };
    let cases = [
        (
            "steps = [{ wait_ms = 5 }]",
            "`wait_ms` goes from 10 to 60000",
        ),
        (
            "steps = [{ wait_ms = 60001 }]",
            "`wait_ms` goes from 10 to 60000",
        ),
        (
            "steps = [{ key = \"G\", hold_ms = 29 }]",
            "`hold_ms` goes from 30 to 10000",
        ),
        (
            "repeat_ms = 360001\nsteps = [{ key = \"G\" }]",
            "`repeat_ms` goes from 10 to 360000",
        ),
    ];
    for (action, expected) in cases {
        let all = problems(&with(action)).join("\n");
        assert!(all.contains(expected), "{action}: {all}");
    }
    assert!(
        parse_profile(&with(
            "repeat_ms = 360000\nsteps = [{ key = \"G\", hold_ms = 30 }, { wait_ms = 10 }]"
        ))
        .is_ok()
    );
}
