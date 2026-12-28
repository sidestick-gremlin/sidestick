//! Modes.

use super::*;

fn with_modes(modes: &str, stack_extra: &str, action: &str) -> String {
    format!(
        "format = 1\n[profile]\nname = \"t\"\n{modes}\n\n[[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n{stack_extra}\n\n[[stack.action]]\n{action}\n"
    )
}

#[test]
fn modes_are_read_and_written() {
    let text = with_modes(
        "start_mode = \"m2\"\n\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n[[mode]]\nid = \"m2\"\nname = \"Missile\"\nparent = \"m1\"",
        "mode = \"m2\"",
        "switch = { toggle = \"m1\" }",
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.modes.len(), 2);
    assert_eq!(p.modes[1].parent, ModeId(1));
    assert_eq!(p.start_mode, ModeId(2));
    assert_eq!(p.stacks[0].mode, ModeId(2));
    assert_eq!(
        p.stacks[0].actions[0].kind,
        ActionKind::Switch(Switch::Toggle(ModeId(1)))
    );
    let written = write_profile(&p);
    assert!(
        written.contains("[[mode]]\nid = \"m2\"\nname = \"Missile\"\nparent = \"m1\""),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // "parent" and mode names in any case.
    let p = parse_profile(&with_modes(
        "[[mode]]\nid = \"m1\"\nname = \"Combat\"",
        "",
        "switch = \"parent\"",
    ))
    .unwrap();
    assert_eq!(
        p.stacks[0].actions[0].kind,
        ActionKind::Switch(Switch::Parent)
    );
    let p = parse_profile(&with_modes(
        "[[mode]]\nid = \"m1\"\nname = \"Combat\"",
        "mode = \"m1\"",
        "switch = { hard = \"m0\" }",
    ))
    .unwrap();
    assert_eq!(p.stacks[0].mode, ModeId(1));
    assert_eq!(
        p.stacks[0].actions[0].kind,
        ActionKind::Switch(Switch::Hard(ModeId::DEFAULT))
    );
}

#[test]
fn mode_problems_are_reported() {
    let cases = [
        (
            with_modes(
                "[[mode]]\nid = \"m3\"\nname = \"A\"\nparent = \"m4\"\n\n[[mode]]\nid = \"m4\"\nname = \"B\"\nparent = \"m3\"",
                "",
                "to = { vjoy = 1, button = 1 }",
            ),
            "mode 1 (\"A\"): its parents loop back to it",
        ),
        (
            with_modes(
                "[[mode]]\nid = \"m5\"\nname = \"Default\"",
                "",
                "to = { vjoy = 1, button = 1 }",
            ),
            "\"Default\" is the built-in default mode",
        ),
        (
            with_modes(
                "[[mode]]\nid = \"m3\"\nname = \"A\"\n\n[[mode]]\nid = \"m4\"\nname = \"a\"",
                "",
                "to = { vjoy = 1, button = 1 }",
            ),
            "mode 2 (\"a\"): the name is used twice",
        ),
        (
            with_modes(
                "[[mode]]\nid = \"m3\"\nname = \"A\"\n\n[[mode]]\nid = \"m3\"\nname = \"B\"",
                "",
                "to = { vjoy = 1, button = 1 }",
            ),
            "mode 2 (\"B\"): the ID \"m3\" is used twice",
        ),
        (
            with_modes(
                "[[mode]]\nid = \"m0\"\nname = \"A\"",
                "",
                "to = { vjoy = 1, button = 1 }",
            ),
            "mode 1 (\"A\"): \"m0\" is the default mode's ID",
        ),
        (
            with_modes("", "mode = \"m6\"", "to = { vjoy = 1, button = 1 }"),
            "stack 1: mode \"m6\" isn't a mode",
        ),
        (
            with_modes("start_mode = \"m6\"", "", "to = { vjoy = 1, button = 1 }"),
            "start_mode: \"m6\" isn't a mode",
        ),
        (
            with_modes("", "", "switch = { toggle = \"m6\" }"),
            "stack 1, action 1: \"m6\" isn't a mode",
        ),
        (
            with_modes("", "", "switch = \"parent\"\nto = { vjoy = 1, button = 1 }"),
            "an action has `to` or `switch`, not both",
        ),
        (
            with_modes("", "", "enabled = true"),
            "an action needs `to` (a vJoy output), `switch` (a mode) or `zone` (on an axis)",
        ),
        (
            with_modes("", "", "switch = { sideways = \"Default\" }"),
            "switch must be { hard = \"m2\" }",
        ),
    ];
    for (text, expected) in cases {
        let err = parse_profile(&text).unwrap_err().to_string();
        assert!(err.contains(expected), "expected `{expected}`\n→ {err}");
    }
    // A switch on an axis: refused by the model checks.
    let text = format!(
        "format = 1\n[profile]\nname = \"t\"\n\n[[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n[[stack.action]]\nswitch = \"parent\"\n"
    );
    let err = parse_profile(&text).unwrap_err().to_string();
    assert!(err.contains("action kind doesn't match the input"), "{err}");
}

/// The game state layer (IDEAS.md): `[[game_state]]`, a mode's ID, its color, its LEDs and what it's used for, in its
/// order; read back the same.
#[test]
fn game_states_are_read_and_written() {
    let text = with_modes(
        "[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n\
         [[game_state]]\nid = \"m2\"\nname = \"Turret\"\ncolor = \"#23BC9F\"\n\
         used_for = [{ game = \"fake\", state = \"seat\", is = \"turret\" }, { game = \"fake\", state = \"seat\", is = \"gunner\" }]\nleds = [{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", led = \"onboard:1\", color = \"green\" }]\n\n\
         [[game_state]]\nid = \"m3\"\nname = \"Hornet\"\nused_for = [{ game = \"fake\", state = \"ship\", is = \"hornet\" }]",
        "mode = \"m2\"",
        "to = { vjoy = 1, button = 1 }",
    );
    let p = parse_profile(&text).unwrap();
    assert_eq!(p.modes.len(), 1, "the tree holds no config");
    assert_eq!(p.game_states.len(), 2);
    assert_eq!(p.game_states[0].used_for.len(), 2);
    assert_eq!(p.stacks[0].mode, ModeId::game_state(0));
    assert_eq!(p.mode_name(ModeId::game_state(1)), "Hornet");
    assert_eq!(p.mode_parent(ModeId::game_state(1)), Some(ModeId::DEFAULT));
    assert_eq!(p.game_reads().len(), 3, "what picks them is read");
    assert_eq!(
        (p.mode_leds.iter())
            .filter(|l| l.mode == ModeId::game_state(0))
            .count(),
        1,
        "its LED colors"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("[[game_state]]\nid = \"m2\"\nname = \"Turret\""),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

/// A row of several values: `is` a table of states' values, read as one row, written back the same, by state name; a
/// one-value row keeps the short form; the same row twice is one.
#[test]
fn a_row_of_several_values_is_read_and_written() {
    let text = with_modes(
        "[[game_state]]\nid = \"m2\"\nname = \"Twin turboprop\"\n\
         used_for = [{ game = \"msfs\", is = { engine-type = \"turboprop\", category = \"airplane\", \"engine count\" = \"2\" } }, \
         { game = \"msfs\", state = \"category\", is = \"helicopter\" }, \
         { game = \"msfs\", is = { category = \"airplane\", engine-type = \"turboprop\", \"engine count\" = \"2\" } }]",
        "mode = \"m2\"",
        "to = { vjoy = 1, button = 1 }",
    );
    let p = parse_profile(&text).unwrap();
    let rows = &p.game_states[0].used_for;
    assert_eq!(rows.len(), 2, "the same row twice is one");
    assert_eq!((rows[0].len(), rows[1].len()), (3, 1));
    assert_eq!(p.game_reads().len(), 4, "every value of every row is read");
    let written = write_profile(&p);
    assert!(
        written.contains(
            "    { game = \"msfs\", is = { category = \"airplane\", \"engine count\" = \"2\", engine-type = \"turboprop\" } },\n    { game = \"msfs\", state = \"category\", is = \"helicopter\" },\n"
        ),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    assert_eq!(
        write_profile(&parse_profile(&written).unwrap()),
        written,
        "byte-stable"
    );
}

/// A mode under a game state is told so, not "isn't a mode": a config has no children.
#[test]
fn a_game_state_as_a_parent_says_so() {
    let p = problems(&with_modes(
        "[[mode]]\nid = \"m1\"\nname = \"Gunner\"\nparent = \"m2\"\n\n[[game_state]]\nid = \"m2\"\nname = \"Turret\"",
        "",
        "to = { vjoy = 1, button = 1 }",
    ));
    assert!(
        p.iter()
            .any(|p| p.contains("parent \"m2\" is a game state")),
        "{p:?}"
    );
    assert!(!p.iter().any(|p| p.contains("isn't a mode")), "{p:?}");
}

/// A row that could never be told is refused, never one that always matches (an empty row would).
#[test]
fn a_row_that_cant_be_told_is_a_problem() {
    let with = |row: &str| {
        problems(&with_modes(
            &format!("[[game_state]]\nid = \"m2\"\nname = \"Turret\"\nused_for = [{row}]"),
            "",
            "to = { vjoy = 1, button = 1 }",
        ))
    };
    for (row, says) in [
        ("{ game = \"fake\", is = {} }", "at least one state's value"),
        ("{ game = \"fake\", is = \"turret\" }", "needs `state` too"),
        (
            "{ game = \"fake\", state = \"seat\", is = { seat = \"turret\" } }",
            "no `state` beside it",
        ),
        (
            "{ game = \"fake\", is = { seat = \"\" } }",
            "a state and its value",
        ),
        (
            "{ game = \"\", state = \"seat\", is = \"turret\" }",
            "a state and its value",
        ),
    ] {
        let p = with(row);
        assert!(
            p.iter()
                .any(|p| p.contains("used for 1") && p.contains(says)),
            "{row}: {p:?}"
        );
    }
}

/// An `is` that is neither a text nor a table says so in words, not serde's "untagged enum FileIs".
#[test]
fn an_is_of_the_wrong_kind_says_what_it_takes() {
    for is in ["3", "true"] {
        let text = with_modes(
            &format!(
                "[[game_state]]\nid = \"m2\"\nname = \"Turret\"\nused_for = [{{ game = \"fake\", state = \"seat\", is = {is} }}]"
            ),
            "",
            "to = { vjoy = 1, button = 1 }",
        );
        let error = parse_profile(&text).unwrap_err().to_string();
        assert!(
            error.contains("a text, or a table of states' values") && !error.contains("FileIs"),
            "{is}: {error}"
        );
    }
}

/// A one-value table is the short form's row: written back short, on purpose (write.rs, `used_for_row`).
#[test]
fn a_one_value_table_is_written_back_short() {
    let text = with_modes(
        "[[game_state]]\nid = \"m2\"\nname = \"Helicopter\"\n\
         used_for = [{ game = \"msfs\", is = { category = \"helicopter\" } }]",
        "mode = \"m2\"",
        "to = { vjoy = 1, button = 1 }",
    );
    let p = parse_profile(&text).unwrap();
    let written = write_profile(&p);
    assert!(
        written.contains("{ game = \"msfs\", state = \"category\", is = \"helicopter\" }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn a_game_state_is_never_switched_to_nor_a_parent_nor_the_start() {
    let config = "[[game_state]]\nid = \"m2\"\nname = \"Turret\"";
    let switch = problems(&with_modes(config, "", "switch = { hard = \"m2\" }"));
    assert!(
        switch.iter().any(|p| p.contains("picked by the game")),
        "{switch:?}"
    );
    let start = problems(&with_modes(
        &format!("start_mode = \"m2\"\n{config}"),
        "",
        "to = { vjoy = 1, button = 1 }",
    ));
    assert!(start.iter().any(|p| p.contains("start_mode")), "{start:?}");
    let parent = problems(&with_modes(
        &format!("{config}\n\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\nparent = \"m2\""),
        "",
        "to = { vjoy = 1, button = 1 }",
    ));
    assert!(parent.iter().any(|p| p.contains("parent")), "{parent:?}");
    let named = problems(&with_modes(
        "[[mode]]\nid = \"m1\"\nname = \"Turret\"\n\n[[game_state]]\nid = \"m2\"\nname = \"turret\"",
        "",
        "to = { vjoy = 1, button = 1 }",
    ));
    assert!(named.iter().any(|p| p.contains("name")), "{named:?}");
}
