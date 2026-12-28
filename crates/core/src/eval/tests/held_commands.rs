//! Held commands and commands in macros and cycles (IDEAS.md "Held commands: the planning pass"): a held command is a
//! level from a real press to its release, never started by an edge nobody made; a one-shot in a macro sends once at its
//! step's start; a held one in a cycle row plays as a tap (K14).

use super::*;
use crate::game::addon::Mark;
use crate::game::command::GameSend;

/// Button 1: `brake`, holdable. Button 2: `trim`, while held, as a toggle. Button 3: a macro, `gear` (one-shot) twice
/// then `brake` held 300 ms. Button 4: a cycle, rows `brake` (held: a tap) and `gear`. Button 5: a typed command of the
/// profile's, `PUSH` (its copy says while held).
const PROFILE: &str = r#"
format = 1

[[game]]
name = "fake"

[[typed]]
game = "fake"
name = "PUSH"
sends = "event"
mark = "while-held"

[profile]
name = "Held"

[[macro]]
name = "Group"
steps = [
    { down = { game = "fake", command = "brake" } },
    { wait_ms = 300 },
    { up = { game = "fake", command = "brake" } },
]

[[macro]]
name = "Mixed"
steps = [
    { game = "fake", command = "gear" },
    { game = "fake", command = "gear" },
    { game = "fake", command = "brake", hold_ms = 300 },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { game = "fake", command = "brake" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { game = "fake", command = "trim" }
toggle = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { macro = "Mixed" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
rows = [
    { steps = [{ game = "fake", command = "brake" }] },
    { steps = [{ game = "fake", command = "gear" }] },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
to = { game = "fake", name = "PUSH" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 6 }
[[stack.action]]
to = { game = "fake", command = "brake" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 7 }
[[stack.action]]
to = { macro = "Group" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 8 }
[[stack.action]]
to = { game = "elsewhere", command = "boost" }
"#;

fn parse() -> Profile {
    let mut seed = crate::game::GameInputs::new("fake");
    seed.marks = vec![
        ("brake".into(), Mark::Holdable),
        ("trim".into(), Mark::WhileHeld),
    ];
    crate::config::parse_profile_seeded(PROFILE, &[seed]).unwrap()
}

fn held(down: &[u16]) -> InputState {
    (1..=8).map(|n| b(n, down.contains(&n))).collect()
}

/// The one-shots sent at a step, and the held commands held, by name.
fn step(e: &mut Evaluator, p: &Profile, down: &[u16], t: u64) -> (Vec<String>, Vec<String>) {
    let out = e.step(p, &held(down), ms(t));
    let name = |c: u32| e.commands()[c as usize].name.clone();
    let sent = (out.game.iter())
        .map(|GameSend { command, on, .. }| {
            assert!(*on, "a one-shot only ever sends its \"on\" here");
            name(*command)
        })
        .collect();
    let held = out.game_held.keys().map(|c| name(*c)).collect();
    (sent, held)
}

fn none() -> (Vec<String>, Vec<String>) {
    (Vec::new(), Vec::new())
}

fn holding(names: &[&str]) -> (Vec<String>, Vec<String>) {
    (Vec::new(), names.iter().map(ToString::to_string).collect())
}

#[test]
fn the_marks_come_from_the_list_and_the_typed_copy() {
    let p = parse();
    let mark = |name: &str, typed: bool| {
        let c = crate::game::command::GameCommand {
            game: "fake".into(),
            name: name.into(),
            typed,
        };
        p.mark_of(&c)
    };
    assert_eq!(mark("brake", false), Mark::Holdable);
    assert_eq!(mark("trim", false), Mark::WhileHeld);
    assert_eq!(mark("gear", false), Mark::OneShot, "not marked: a one-shot");
    assert_eq!(mark("PUSH", true), Mark::WhileHeld);
}

#[test]
fn a_held_command_is_a_level_from_press_to_release_with_no_event() {
    let p = parse();
    let mut e = Evaluator::default();
    assert_eq!(step(&mut e, &p, &[], 0), none());
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[1], 500), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], 510), none());
    // A typed one, by its copy's mark.
    assert_eq!(step(&mut e, &p, &[5], 600), holding(&["PUSH"]));
    assert_eq!(step(&mut e, &p, &[], 610), none());
}

#[test]
fn every_button_behavior_applies_a_toggle_holds_until_the_next_press() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[2], 10), holding(&["trim"]));
    assert_eq!(step(&mut e, &p, &[], 20), holding(&["trim"]));
    assert_eq!(step(&mut e, &p, &[2], 30), none());
}

#[test]
fn held_at_a_start_isnt_started_until_the_next_press() {
    // Star Citizen's boost never lit by Switch on.
    let p = parse();
    let mut e = Evaluator::default();
    assert_eq!(step(&mut e, &p, &[1], 0), none());
    assert_eq!(step(&mut e, &p, &[1], 100), none());
    assert_eq!(step(&mut e, &p, &[], 200), none());
    assert_eq!(step(&mut e, &p, &[1], 300), holding(&["brake"]));
}

#[test]
fn a_dropout_lets_go_and_the_return_waits_for_a_new_press() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["brake"]));
    // The stick gone for a moment (D15): nothing of it held, the brake let go.
    let out = e.step(&p, &InputState::new(), ms(20));
    assert!(out.game_held.is_empty(), "let go during the dropout");
    // Back with the button still down: not started again.
    assert_eq!(step(&mut e, &p, &[1], 30), none());
    assert_eq!(step(&mut e, &p, &[], 40), none());
    assert_eq!(step(&mut e, &p, &[1], 50), holding(&["brake"]));
}

#[test]
fn a_macro_sends_each_one_shot_once_and_holds_a_held_one_for_its_step() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    // The first step starts at the press: one `gear` (never merged with the next: two steps, two sends).
    let (sent, held) = step(&mut e, &p, &[3], 10);
    assert_eq!((sent, held), (vec!["gear".to_string()], Vec::new()));
    // A late wake past the second tap's start still sends it, once.
    let (sent, _) = step(&mut e, &p, &[], 10 + 2 * DEFAULT_HOLD_MS + 10);
    assert_eq!(sent, vec!["gear".to_string()]);
    // The brake's step: held for its 300 ms, then let go at the macro's end.
    let brake_at = 10 + 4 * DEFAULT_HOLD_MS;
    assert_eq!(step(&mut e, &p, &[], brake_at + 10), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], brake_at + 290), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], brake_at + 310), none());
}

#[test]
fn a_held_command_in_a_cycle_row_plays_as_a_tap() {
    // K14: start and stop together, never a start alone.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(
        step(&mut e, &p, &[4], 10),
        none(),
        "a cycle steps on the release"
    );
    assert_eq!(step(&mut e, &p, &[], 20), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], 20 + DEFAULT_HOLD_MS + 5), none());
    // Row 2, a one-shot: sent once at its click's start.
    step(&mut e, &p, &[4], 500);
    assert_eq!(step(&mut e, &p, &[], 510).0, vec!["gear".to_string()]);
    assert_eq!(step(&mut e, &p, &[], 520), none());
}

/// The app's default tap, in ms.
const DEFAULT_HOLD_MS: u64 = TimeOf::MacroTap.built_in().as_millis() as u64;

#[test]
fn two_buttons_on_one_held_command_are_one_level() {
    // Started by the first, stopped when the last one is let go.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[1, 6], 20), holding(&["brake"]));
    assert_eq!(
        step(&mut e, &p, &[6], 30),
        holding(&["brake"]),
        "the pedal still holds it"
    );
    assert_eq!(step(&mut e, &p, &[], 40), none());
}

#[test]
fn a_held_while_group_holds_it_while_the_group_runs() {
    // As a vJoy button there, held while its group runs, not while the button is.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[7], 10), holding(&["brake"]));
    assert_eq!(
        step(&mut e, &p, &[], 20),
        holding(&["brake"]),
        "released, the group still runs"
    );
    assert_eq!(step(&mut e, &p, &[], 300), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], 320), none());
}

#[test]
fn a_macro_stopped_lets_go_of_what_it_held() {
    // Q9 and Q11 (a switch, the focus): the run ends, its held command stopped at the next step.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[7], 10), holding(&["brake"]));
    assert!(e.stop_macros());
    assert_eq!(step(&mut e, &p, &[7], 20), none());
}

#[test]
fn a_held_command_to_an_add_on_not_in_the_profile_holds_nothing() {
    // P22: `elsewhere` isn't in the profile: away, nothing sent nor held.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[8], 10), none());
}

/// One control, two names (IDEAS.md "The review of the window's pass", point 5): a button by the add-on's old key and
/// another by its event hold and send the same one, with this PC's way of acting, the old key following.
#[test]
fn an_old_key_and_its_event_are_one_control() {
    use crate::game::addon::AddonFile;
    use crate::game::typed::{TypedKind, TypedName};
    let file = AddonFile::parse(
        "format = 9\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\
         typed_names = true\ntyped_commands = true\n\n\
         [[command]]\nkey = \"trim\"\nname = \"Trim\"\nmark = \"while-held\"\nevent = \"TRIM_UP\"\n\n\
         [[command]]\nkey = \"gear\"\nname = \"Gear\"\nevent = \"GEAR_TOGGLE\"\n\n\
         [[command]]\nkey = \"brake\"\nname = \"Brake\"\nmark = \"holdable\"\n",
    )
    .unwrap();
    let action = |button: u8, to: &str| {
        format!(
            "\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = {button} }}\n\
             [[stack.action]]\nto = {{ game = \"fake\", {to} }}\n"
        )
    };
    let text = format!(
        "format = 1\n\n[[game]]\nname = \"fake\"\n\n[profile]\nname = \"One\"\n{}{}{}{}{}",
        action(1, "command = \"trim\""),
        action(2, "name = \"trim_up\""),
        action(3, "command = \"gear\""),
        action(4, "command = \"brake\""),
        action(5, "name = \"NOBODYS\""),
    );
    let parsed = |typed: &[TypedName]| {
        crate::config::parse_profile_seeded(&text, &[file.seed_with(typed, None)]).unwrap()
    };
    let p = parsed(&[]);
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["TRIM_UP"]));
    let first = e.step(&p, &held(&[1]), ms(20)).game_held;
    // The other button joins, the first lets go: held all along, no second start.
    assert_eq!(e.step(&p, &held(&[1, 2]), ms(30)).game_held, first);
    assert_eq!(e.step(&p, &held(&[2]), ms(40)).game_held, first);
    assert_eq!(step(&mut e, &p, &[], 50), none());
    assert_eq!(
        step(&mut e, &p, &[3], 60).0,
        ["GEAR_TOGGLE"],
        "sent by its event"
    );
    assert_eq!(
        step(&mut e, &p, &[4], 70),
        holding(&["brake"]),
        "no event: its key"
    );
    // What the add-on is told: the marks, none for a name nobody here defines.
    let defs: Vec<_> = (e.commands().iter())
        .filter_map(|c| p.games[0].command_def(c))
        .collect();
    let def = |n: &str, m| TypedName::new(n, None, TypedKind::Command(m));
    assert_eq!(
        defs,
        [
            def("TRIM_UP", Mark::WhileHeld),
            def("GEAR_TOGGLE", Mark::OneShot)
        ]
    );
    // This PC's way of acting wins, the old key following.
    let p = parsed(&[def("GEAR_TOGGLE", Mark::WhileHeld)]);
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[3], 10), holding(&["GEAR_TOGGLE"]));
    // The profile keeps what it says.
    assert!(crate::config::write_profile(&p).contains("command = \"gear\""));
}

#[test]
fn a_late_wake_plays_a_macros_missed_held_step_as_a_tap() {
    // A held step begun and over between two steps was skipped, never told to the game.
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    step(&mut e, &p, &[3], 10);
    // The engine starved past the brake's 300 ms, the macro over.
    let late = 10 + 4 * DEFAULT_HOLD_MS + 400;
    assert_eq!(
        step(&mut e, &p, &[], late),
        (vec!["gear".to_string()], vec!["brake".to_string()])
    );
    // A tap's length, the engine waking by itself to let go.
    assert_eq!(e.next_change(ms(late)), Some(ms(late + DEFAULT_HOLD_MS)));
    let end = late + DEFAULT_HOLD_MS;
    assert_eq!(step(&mut e, &p, &[], end - 1), holding(&["brake"]));
    assert_eq!(step(&mut e, &p, &[], end), none());
    assert_eq!(e.next_change(ms(end)), None);
}

#[test]
fn a_missed_step_played_late_stops_with_the_macros_and_the_profile() {
    let p = parse();
    let late = 10 + 4 * DEFAULT_HOLD_MS + 400;
    let tapping = || {
        let mut e = Evaluator::default();
        step(&mut e, &p, &[], 0);
        step(&mut e, &p, &[3], 10);
        assert_eq!(step(&mut e, &p, &[], late).1, ["brake"]);
        e
    };
    // The focus lost (Q11): its run is over, what it still holds is let go, and the step gate steps for it.
    let mut e = tapping();
    let before = e.touched();
    e.stop_macros();
    assert!(e.touched() > before);
    assert_eq!(step(&mut e, &p, &[], late + 5), none());
    // A profile switch (Q9).
    let mut e = tapping();
    e.new_profile();
    assert_eq!(step(&mut e, &p, &[], late + 5), none());
    // A live edit: its places are worked out again.
    let mut e = tapping();
    e.edit_profile(&p, &p);
    assert_eq!(step(&mut e, &p, &[], late + 5), none());
}

/// Button 5's typed command, a one-shot sent on press and release, or while held.
fn push_marked(mark: &str) -> Profile {
    let text = PROFILE
        .replace("mark = \"while-held\"", &format!("mark = \"{mark}\""))
        .replace(
            "to = { game = \"fake\", name = \"PUSH\" }",
            "to = { game = \"fake\", name = \"PUSH\" }\nsend = \"on-and-off\"",
        );
    crate::config::parse_profile_seeded(&text, &[crate::game::GameInputs::new("fake")]).unwrap()
}

#[test]
fn a_mark_changed_under_a_held_button_starts_nothing() {
    // Its "on" sent as a one-shot, the name made "while held" with the button down: it was
    // held from there, no press made.
    let (one_shot, held) = (push_marked("one-shot"), push_marked("while-held"));
    let mut e = Evaluator::default();
    step(&mut e, &one_shot, &[], 0);
    assert_eq!(
        step(&mut e, &one_shot, &[5], 10),
        (vec!["PUSH".to_string()], Vec::new())
    );
    e.edit_profile(&one_shot, &held);
    assert_eq!(step(&mut e, &held, &[5], 20), none());
    assert_eq!(step(&mut e, &held, &[], 30), none());
    assert_eq!(step(&mut e, &held, &[5], 40), holding(&["PUSH"]));
    // The other way: let go at the edit.
    e.edit_profile(&held, &one_shot);
    assert_eq!(step(&mut e, &one_shot, &[5], 50), none());
}

#[test]
fn a_live_edit_elsewhere_keeps_a_command_held() {
    let p = parse();
    let mut edited = p.clone();
    // A stack above it gone: every place shifts.
    edited.stacks.remove(1);
    edited.stacks.swap(0, 3);
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["brake"]));
    e.edit_profile(&p, &edited);
    assert_eq!(step(&mut e, &edited, &[1], 20), holding(&["brake"]));
    assert_eq!(step(&mut e, &edited, &[], 30), none());
}

#[test]
fn a_profile_switch_lets_go_until_a_new_press() {
    let p = parse();
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(step(&mut e, &p, &[1], 10), holding(&["brake"]));
    e.new_profile();
    assert_eq!(step(&mut e, &p, &[1], 20), none());
    assert_eq!(step(&mut e, &p, &[], 30), none());
    assert_eq!(step(&mut e, &p, &[1], 40), holding(&["brake"]));
}

#[test]
fn a_switch_left_on_through_a_profile_switch_sends_no_off() {
    // A two-way switch (send on press and release): it hasn't moved, so the game isn't told it did. Its own next move sends.
    let p = push_marked("one-shot");
    let mut e = Evaluator::default();
    step(&mut e, &p, &[], 0);
    assert_eq!(e.step(&p, &held(&[5]), ms(10)).game.len(), 1);
    e.new_profile();
    assert!(e.step(&p, &held(&[5]), ms(20)).game.is_empty());
    let off = e.step(&p, &held(&[]), ms(30)).game;
    assert_eq!(off.len(), 1);
    assert!(!off[0].on);
}

#[test]
fn a_mode_left_while_held_keeps_it_until_the_release() {
    // As a vJoy button there (C1): the release goes to what got the press.
    let mode = "\n[[mode]]\nid = \"m2\"\nname = \"Combat\"\n\n[[stack]]\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", button = 9 }\n\
         [[stack.action]]\nswitch = { toggle = \"m2\" }\n\n[[stack]]\nmode = \"m2\"\n\
         from = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
         [[stack.action]]\nto = { game = \"fake\", command = \"gear\" }\n";
    let mut seed = crate::game::GameInputs::new("fake");
    seed.marks = vec![("brake".into(), Mark::Holdable)];
    let p = crate::config::parse_profile_seeded(&format!("{PROFILE}{mode}"), &[seed]).unwrap();
    let mut e = Evaluator::default();
    let mut at = |down: &[u16], t: u64| {
        let inputs = (1..=9).map(|n| b(n, down.contains(&n))).collect();
        let out = e.step(&p, &inputs, ms(t));
        (out.game.len(), out.game_held.len())
    };
    at(&[], 0);
    assert_eq!(at(&[1], 10), (0, 1));
    assert_eq!(at(&[1, 9], 20), (0, 1));
    assert_eq!(at(&[1], 30), (0, 1), "the new mode's own gets no press");
    assert_eq!(at(&[], 40), (0, 0));
    assert_eq!(at(&[1], 50), (1, 0), "the new mode's");
}

#[test]
fn the_step_gate_never_sends_an_event_twice() {
    // With nothing moved, a skipped step keeps the last outputs, the event in them.
    use crate::eval::skip::StepGate;
    let p = push_marked("one-shot");
    let (mut e, mut gate) = (Evaluator::default(), StepGate::default());
    let mut sent = |down: &[u16], t: u64| {
        let stepped = gate.step(&mut e, &p, &mut held(down), ms(t), true);
        (stepped, gate.parts().unwrap().1.game.len())
    };
    sent(&[], 0);
    assert_eq!(sent(&[5], 10), (true, 1));
    assert_eq!(
        sent(&[5], 11),
        (true, 0),
        "the same inputs, stepped all the same"
    );
    assert_eq!(sent(&[5], 12), (false, 0), "then skipped");
}
