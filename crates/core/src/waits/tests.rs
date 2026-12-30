//! The waits on the game in the profile: the file, the names found in the profile, a preset
//! mounted, a zone on a game number.

use super::*;
use crate::config::{parse_macro_preset, parse_profile, write_macro_preset, write_profile};
use crate::macros::{Flat, Wait};
use std::time::Duration;

const STICK: &str = "00000000-0000-0000-0000-000000000001";
const LEDS: &str = "00000000-0000-0000-0000-000000000002";

fn profile(body: &str) -> String {
    format!("format = 1\n[[game]]\nname = \"fake\"\n[profile]\nname = \"W\"\n{body}")
}

fn with_steps(steps: &str) -> String {
    profile(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\nsteps = [{steps}]\n"
    ))
}

#[test]
fn a_linked_wait_reads_and_writes_back_the_same() {
    let text = with_steps(
        r#"{ wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } }, { key = "G" }, { wait = { ms = 500, until = { zone = "Fast", not = true } } }"#,
    );
    let p = parse_profile(&text).unwrap();
    let steps = p.stacks[0].actions[0].kind.step_lists().next().unwrap();
    assert_eq!(
        steps.flat()[0],
        Flat::Wait(Wait::until(
            Some(Duration::from_secs(3)),
            Until::state("fake", "gear", "down")
        ))
    );
    let Flat::Wait(w) = &steps.flat()[2] else {
        panic!("a wait")
    };
    assert_eq!(
        w.until,
        Some(Until {
            reads: UntilReads::Zone("Fast".into()),
            not: true
        })
    );
    let written = write_profile(&p);
    assert!(
        written.contains(
            r#"{ wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } }"#
        ),
        "{written}"
    );
    assert!(
        written.contains(r#"until = { zone = "Fast", not = true }"#),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p, "round trip");
}

/// 0.9.2 offered the link in the LED lists too: read as a plain wait of its time, and saved so.
#[test]
fn an_led_lists_old_wait_on_the_game_is_a_plain_one() {
    let red = format!(
        "{{ targets = [{{ device = \"{LEDS}\", led = \"onboard:1\" }}], color = \"red\" }}"
    );
    let list = format!("[{red}, {{ wait = {{ ms = 4000, until = {{ zone = \"Fast\" }} }} }}]");
    let on = format!("[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n");
    let same = |what: &str, old: &str, now: &str| {
        let (old, now) = (parse_profile(old), parse_profile(now));
        let old = old.unwrap_or_else(|e| panic!("{what}: {e}"));
        assert_eq!(old, now.unwrap(), "{what}");
        assert_eq!(old.waits().count(), 0, "{what}");
        let written = write_profile(&old);
        assert!(written.contains("wait_ms = 4000"), "{what}: {written}");
        assert!(!written.contains("until"), "{what}: {written}");
    };
    let plain = |s: &str| {
        s.replace(
            "wait = { ms = 4000, until = { zone = \"Fast\" } }",
            "wait_ms = 4000",
        )
    };
    for (what, body) in [
        ("held", format!("{on}[[stack.action]]\nleds = {list}\n")),
        (
            "released",
            format!("{on}[[stack.action]]\nleds = [{red}]\nleds_off = {list}\n"),
        ),
        (
            "a Screen's",
            format!(
                "{on}[[stack.action]]\nscreen = {{ on = {{ device = \"{LEDS}\", button = 12 }}, text = \"Gear\", leds = {list} }}\n"
            ),
        ),
    ] {
        same(what, &profile(&body), &profile(&plain(&body)));
    }
    let preset = |list: &str| {
        crate::config::parse_led_preset(&format!(
            "format = 1\n[led_preset]\nid = \"00000000-0000-0000-0000-000000000009\"\nname = \"Gear\"\nleds = {list}\n"
        ))
    };
    assert_eq!(
        preset(&list).unwrap().lines,
        preset(&plain(&list)).unwrap().lines
    );
}

#[test]
fn a_bad_link_is_refused_with_what_to_write() {
    for (steps, says) in [
        (
            r#"{ wait = { ms = 3000, until = { game = "fake", state = "gear" } } }"#,
            "`game`, `state` and `is`",
        ),
        (
            r#"{ wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down", zone = "Fast" } } }"#,
            "or a zone",
        ),
        (
            r#"{ wait = { ms = 3000, until = { zone = "Fast" } }, hold_ms = 50 }"#,
            "no `hold_ms`",
        ),
        (
            r#"{ wait = { ms = 3000, until = { zone = "Fast" } }, wait_ms = 50 }"#,
            "a step is one of",
        ),
        (
            r#"{ wait = { ms = 5, until = { zone = "Fast" } } }"#,
            "`wait.ms` goes from 10",
        ),
        (
            r#"{ down = { wait = { ms = 300, until = { zone = "Fast" } } } }"#,
            "inside `down`",
        ),
    ] {
        let err = parse_profile(&with_steps(steps)).unwrap_err().to_string();
        assert!(err.contains(says), "{steps}: {err}");
    }
}

#[test]
fn a_zone_on_a_game_number_follows_that_game() {
    let text = profile(&format!(
        "[[stack]]\nfrom = {{ game = \"fake\", number = \"airspeed\" }}\n[[stack.action]]\n\
         zone = {{ id = \"z1\", name = \"Fast\", at_least = 250, unit = \"knots\", margin = 5 }}\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", axis = \"x\" }}\n[[stack.action]]\n\
         zone = {{ id = \"z2\", name = \"Right\", in = [50, 100] }}\n"
    ));
    let p = parse_profile(&text).unwrap();
    let fast = Until {
        reads: UntilReads::Zone("fast".into()),
        not: false,
    };
    assert_eq!(
        p.until_input(&fast),
        Some(zone_input(0)),
        "by name, case aside"
    );
    assert_eq!(p.until_game(&fast), Some(DeviceId::game("fake")));
    let right = Until {
        reads: UntilReads::Zone("Right".into()),
        not: false,
    };
    assert_eq!(
        p.until_game(&right),
        None,
        "a stick's zone: no game, a plain wait"
    );
    let none = Until {
        reads: UntilReads::Zone("Slow".into()),
        not: false,
    };
    assert_eq!(p.until_input(&none), None);
}

#[test]
fn a_presets_wait_is_numbered_in_the_profile_it_is_mounted_in() {
    // A preset's wait read by name is fed only once the profile numbers it.
    let preset = parse_macro_preset(
        "format = 1\n[macro_preset]\nid = \"00000000-0000-0000-0000-000000000009\"\nname = \"Gear down\"\n\
         steps = [{ wait = { ms = 3000, until = { game = \"fake\", state = \"gear\", is = \"down\" } } }, { key = \"L\" }]\n",
    )
    .unwrap();
    assert!(
        write_macro_preset(&preset)
            .contains(r#"until = { game = "fake", state = "gear", is = "down" }"#)
    );
    let mut p = parse_profile(&profile(&format!(
        "[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\nmacro_preset = \"Gear down\"\n"
    )))
    .unwrap();
    let gear = Until::state("fake", "gear", "down");
    assert_eq!(p.until_input(&gear), None, "not mounted yet");
    let presets = crate::preset::Presets {
        macros: crate::preset_store::Store::new(vec![preset]),
        ..Default::default()
    };
    assert!(crate::macro_preset::mount(&mut p, &presets).is_empty());
    let down = p.until_input(&gear).expect("numbered at the mount");
    assert!(p.game_reads().contains(&down), "and fed");
}

#[test]
fn a_waits_link_survives_a_rename_through_edit_waits() {
    let mut steps = crate::macros::Macro::new(vec![crate::macros::Step::Wait(Wait::until(
        Some(Duration::from_secs(1)),
        Until {
            reads: UntilReads::Zone("Fast".into()),
            not: false,
        },
    ))]);
    steps.edit_waits(|u| {
        if u.reads == UntilReads::Zone("Fast".into()) {
            u.reads = UntilReads::Zone("Quick".into());
        }
    });
    assert_eq!(
        steps.game_waits()[0].until.reads,
        UntilReads::Zone("Quick".into())
    );
}

#[test]
fn a_wait_its_games_only_reader_is_numbered_from_the_seed() {
    // One numbering, the GUI's and the engine's (seeded from the add-on's list), marks kept.
    let mut seed = crate::game::GameInputs::new("fake");
    seed.state("gear", "up");
    seed.state("gear", "down");
    seed.marks = vec![("brake".into(), crate::game::addon::Mark::Holdable)];
    let text = with_steps(
        r#"{ wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } }, { key = "G" }"#,
    );
    let p = crate::config::parse_profile_seeded(&text, std::slice::from_ref(&seed)).unwrap();
    let gear = Until::state("fake", "gear", "down");
    assert_eq!(
        p.until_input(&gear),
        seed.input_of(&crate::game::GameInput::State {
            state: "gear",
            is: "down"
        })
    );
    assert_eq!(p.games.len(), 1);
    assert_eq!(p.games[0].marks, seed.marks, "the seed's, whole");
}

#[test]
fn a_link_made_in_the_editor_reads_the_seeds_number() {
    // The test as written (COMMANDS.md): the add-on just added to the profile, the wait its first reader, linked
    // in the macro editor (a `Replace` of the action), the profile parsed seeded as home's copies are.
    let mut seed = crate::game::GameInputs::new("fake");
    seed.state("gear", "retracted");
    seed.state("gear", "deployed");
    let text = with_steps(r#"{ key = "G" }, { wait_ms = 3000 }"#);
    let mut p = crate::config::parse_profile_seeded(&text, std::slice::from_ref(&seed)).unwrap();
    let mut action = p.stacks[0].actions[0].clone();
    let crate::profile::ActionKind::Macro { steps, .. } = &mut action.kind else {
        panic!("a macro")
    };
    let mut list = steps.steps().to_vec();
    list[1] = crate::macros::Step::Wait(Wait::until(
        Some(Duration::from_secs(3)),
        Until::state("fake", "gear", "deployed"),
    ));
    *steps = crate::macros::Macro::new(list);
    let at = crate::stack_edit::StackAt {
        mode: p.stacks[0].mode,
        input: p.stacks[0].input,
        block: 0,
    };
    p.edit_stack(
        at,
        crate::stack_edit::StackEdit::Replace(0, Box::new(action)),
    )
    .unwrap();
    let deployed = p.until_input(&Until::state("fake", "gear", "deployed"));
    assert_eq!(
        deployed,
        seed.input_of(&crate::game::GameInput::State {
            state: "gear",
            is: "deployed"
        })
    );
    assert!(p.game_reads().contains(&deployed.unwrap()), "fed");
}
