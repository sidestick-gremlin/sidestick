//! The cycle (DESIGN.md "The cycle"): `rows`, each a table of macro steps (a single tap for now).

use super::*;
use crate::cycle::CycleRow;
use crate::macros::Target;
use crate::output::{VJoyButton, VJoyId};
use crate::profile::ActionKind;

fn gear(rows: &str, beside: &str) -> String {
    header(&format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n[[stack.action]]\n{beside}rows = [\n{rows}]\n"
    ))
}

const THREE: &str = "  { steps = [{ vjoy = 1, button = 21 }] },\n  { steps = [{ key = \"G\", hold_ms = 200 }] },\n  { steps = [{ mouse = \"left\" }] },\n";

#[test]
fn a_cycle_reads_and_writes_back() {
    let p = parse_profile(&gear(THREE, "")).unwrap();
    let ActionKind::Cycle { rows } = &p.stacks[0].actions[0].kind else {
        panic!("not a cycle: {:?}", p.stacks[0].actions[0].kind);
    };
    assert_eq!(rows.len(), 3);
    assert_eq!(
        rows[0],
        CycleRow::tap(Target::VJoy(VJoyButton {
            device: VJoyId(1),
            button: 21
        }))
    );
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let written = write_profile(&p);
    assert!(
        written.contains(&format!("rows = [\n{THREE}]\n")),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // Its targets count as the profile's (neutral outputs, keys, the vJoy buttons used).
    assert_eq!(p.macro_vjoy_buttons().count(), 1);
    assert!(p.uses_keyboard());
}

#[test]
fn a_cycle_is_its_rows_only_each_a_single_tap() {
    let err = |text: String| parse_profile(&text).unwrap_err().to_string();
    let two =
        "  { steps = [{ vjoy = 1, button = 21 }] },\n  { steps = [{ vjoy = 1, button = 22 }] },\n";
    for beside in [
        "press = \"long\"\n",
        "toggle = true\n",
        "to = { vjoy = 1, button = 3 }\n",
        "repeat_ms = 500\n",
    ] {
        let e = err(gear(two, beside));
        assert!(e.contains("`rows` is a cycle of its own"), "{beside}: {e}");
    }
    let e = err(gear("  { steps = [{ vjoy = 1, button = 21 }] },\n", ""));
    assert!(e.contains("at least 2 rows"), "{e}");
    let e = err(gear(
        "  { steps = [{ vjoy = 1, button = 21 }, { vjoy = 1, button = 22 }] },\n  { steps = [{ vjoy = 1, button = 23 }] },\n",
        "",
    ));
    assert!(e.contains("row 1: a row is a single tap"), "{e}");
    let e = err(gear(
        "  { steps = [{ vjoy = 1, button = 21 }] },\n  { steps = [{ wait_ms = 200 }] },\n",
        "",
    ));
    assert!(e.contains("row 2"), "{e}");
    let e = err(gear(
        &format!("  {{ steps = [{{ device = \"{DEV}\", button = 9 }}] }},\n{two}"),
        "",
    ));
    assert!(e.contains("no device button"), "{e}");
}

/// A new one, its editor not done when the app closed: the profile still loads.
#[test]
fn a_cycle_with_no_row_reads_and_writes_back() {
    let p = parse_profile(&gear("", "")).unwrap();
    let none = ActionKind::Cycle { rows: Vec::new() };
    assert_eq!(p.stacks[0].actions[0].kind, none);
    assert_eq!(parse_profile(&write_profile(&p)).unwrap(), p);
}

#[test]
fn a_cycle_goes_on_a_real_button_only() {
    let two = "rows = [\n  { steps = [{ vjoy = 1, button = 21 }] },\n  { steps = [{ vjoy = 1, button = 22 }] },\n]\n";
    // On a zone: refused when read (resting in a zone would read as a hold).
    let e = parse_profile(&header(&format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\
         [[stack.action]]\nzone = {{ id = \"z1\", name = \"Idle\", in = [0, 5] }}\n\
         [[stack]]\nfrom = {{ zone = \"z1\" }}\n[[stack.action]]\n{two}"
    )))
    .unwrap_err()
    .to_string();
    assert!(
        e.contains("stack 2, action 1: action kind doesn't match"),
        "{e}"
    );
    // On an axis: refused too.
    let e = parse_profile(&header(&format!(
        "[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n[[stack.action]]\n{two}"
    )))
    .unwrap_err()
    .to_string();
    assert!(
        e.contains("stack 1, action 1: action kind doesn't match"),
        "{e}"
    );
}

/// Step 5: a row's `sets`, a game state's value by name, read and written back; the profile reads it (its add-on feeds
/// it).
#[test]
fn a_synced_cycle_reads_and_writes_back_and_the_profile_reads_its_tags() {
    let rows = "  { steps = [{ vjoy = 1, button = 21 }], sets = { game = \"fake\", state = \"gear\", is = \"up\" } },\n  { steps = [{ vjoy = 1, button = 22 }], sets = { game = \"fake\", state = \"gear\", is = \"down\" } },\n";
    let p = parse_profile(&gear(rows, "")).unwrap();
    let ActionKind::Cycle { rows: read } = &p.stacks[0].actions[0].kind else {
        panic!("not a cycle");
    };
    let tags: Vec<_> = read.iter().filter_map(|r| r.sets).collect();
    assert_eq!(tags.len(), 2);
    assert_eq!(p.game_reads(), tags, "only the cycle reads the game");
    assert!(p.reads_typed("fake", "gear"));
    let written = write_profile(&p);
    assert!(
        written.contains(&format!("rows = [\n{rows}]\n")),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

/// Every row tagged or none; a tag is one value of a game state, never on two rows.
#[test]
fn a_synced_cycle_tags_every_row_each_once() {
    let err = |rows: &str| parse_profile(&gear(rows, "")).unwrap_err().to_string();
    let up = "sets = { game = \"fake\", state = \"gear\", is = \"up\" }";
    let e = err(&format!(
        "  {{ steps = [{{ vjoy = 1, button = 21 }}], {up} }},\n  {{ steps = [{{ vjoy = 1, button = 22 }}] }},\n"
    ));
    assert!(e.contains("every row says the game state it sets"), "{e}");
    let e = err(&format!(
        "  {{ steps = [{{ vjoy = 1, button = 21 }}], {up} }},\n  {{ steps = [{{ vjoy = 1, button = 22 }}], {up} }},\n"
    ));
    assert!(
        e.contains("row 2: another row sets the same game state"),
        "{e}"
    );
    // One game input per cycle: the gear's Up and the lights' On could both be on.
    let on = "sets = { game = \"fake\", state = \"lights\", is = \"on\" }";
    let e = err(&format!(
        "  {{ steps = [{{ vjoy = 1, button = 21 }}], {up} }},\n  {{ steps = [{{ vjoy = 1, button = 22 }}], {on} }},\n"
    ));
    assert!(
        e.contains("row 2: every row sets a value of the same game state"),
        "{e}"
    );
    let other_game = "sets = { game = \"dcs\", state = \"gear\", is = \"down\" }";
    let e = err(&format!(
        "  {{ steps = [{{ vjoy = 1, button = 21 }}], {up} }},\n  {{ steps = [{{ vjoy = 1, button = 22 }}], {other_game} }},\n"
    ));
    assert!(e.contains("one game input per cycle"), "{e}");
    let e = err(
        "  { steps = [{ vjoy = 1, button = 21 }], sets = { game = \"fake\", value = \"hull\" } },\n  { steps = [{ vjoy = 1, button = 22 }] },\n",
    );
    assert!(
        e.contains("value"),
        "a value with bounds isn't a state's value: {e}"
    );
}
