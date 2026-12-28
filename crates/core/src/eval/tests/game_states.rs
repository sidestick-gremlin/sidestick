//! The game state layer (IDEAS.md "The game state layer"): configs picked by the game, between the user's modes and
//! the default mode.

use super::*;
use crate::eval::StepGate;
use crate::game::GameInput;
use crate::profile::ModeId;

/// The stick's trigger (button 1): vJoy button 1 by default, 2 in the turret, 3 as a pilot, 5 in the Hornet,
/// 4 in the user's Missile mode (toggled by button 5). Turret before Hornet: in the Hornet's turret, Turret wins.
const PROFILE: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Seats"

[[mode]]
id = "m1"
name = "Missile"

[[game_state]]
id = "m2"
name = "Turret"
used_for = [{ game = "fake", state = "seat", is = "turret" }]

[[game_state]]
id = "m3"
name = "Pilot"
color = "cyan"
used_for = [{ game = "fake", state = "seat", is = "pilot" }]

[[game_state]]
id = "m4"
name = "Hornet"
used_for = [{ game = "fake", state = "ship", is = "hornet" }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 1 }

[[stack]]
mode = "m2"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 2 }

[[stack]]
mode = "m3"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 3 }

[[stack]]
mode = "m4"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 5 }

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 4 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
switch = { toggle = "m1" }

"#;

const TURRET: ModeId = ModeId::game_state(0);
const PILOT: ModeId = ModeId::game_state(1);
const HORNET: ModeId = ModeId::game_state(2);
const MISSILE: ModeId = ModeId(1);

fn parse() -> Profile {
    crate::config::parse_profile(PROFILE).unwrap()
}

/// The game's state input, by name; None if the profile doesn't read it (the add-on doesn't feed it).
fn read(p: &Profile, state: &str, is: &str) -> Option<InputRef> {
    let g = p.games.iter().find(|g| g.signature == "fake")?;
    g.input_of(&GameInput::State { state, is })
}

fn game(p: &Profile, state: &str, is: &str) -> InputRef {
    read(p, state, is).unwrap()
}

/// The stick's buttons held, the seat and the ship the game says (None: the game not fed).
fn inputs(p: &Profile, held: &[u16], seat: Option<&str>, ship: Option<&str>) -> InputState {
    let mut s = state(&(1..=5).map(|n| b(n, held.contains(&n))).collect::<Vec<_>>());
    for (state, values, now) in [
        ("seat", ["turret", "pilot"], seat),
        ("ship", ["hornet", "hornet"], ship),
    ] {
        if let Some(now) = now {
            for v in values {
                if let Some(input) = read(p, state, v) {
                    s.insert(input, InputValue::Button(v == now));
                }
            }
        }
    }
    s
}

/// The vJoy buttons on, by number.
fn fired(out: &Outputs) -> Vec<u16> {
    (1..=5)
        .filter(|&n| out.buttons.get(&vbutton(1, n)).copied().unwrap_or(false))
        .collect()
}

/// The wait before a pick is taken (M17), in ms.
const SETTLE: u64 = crate::modes::GAME_STATE_SETTLE.as_millis() as u64;

#[test]
fn the_game_picks_the_config() {
    let p = parse();
    let mut e = Evaluator::default();
    let out = e.step(&p, &inputs(&p, &[1], None, None), ms(0));
    assert_eq!(fired(&out), [1], "no game: the default mode");
    assert_eq!(e.search_order(&p), [ModeId::DEFAULT]);
    // Released between seats: a held trigger keeps what its press started (as on a mode switch).
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(5));
    assert_eq!(
        e.search_order(&p),
        [ModeId::DEFAULT],
        "not yet: the pick waits"
    );
    let out = e.step(&p, &inputs(&p, &[1], Some("pilot"), None), ms(5 + SETTLE));
    assert_eq!(fired(&out), [3], "a pilot");
    e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(1000));
    let out = e.step(
        &p,
        &inputs(&p, &[1], Some("turret"), None),
        ms(1000 + SETTLE),
    );
    assert_eq!(fired(&out), [2], "in the turret");
    assert_eq!(e.search_order(&p), [TURRET, ModeId::DEFAULT]);
    assert!(e.take_modes_changed(), "the live views follow");
}

/// A game passing through another config's row for less than the wait changes nothing (M17): an aircraft's states
/// half updated.
/// The add-on removed from the profile (P22) while its states still pick a config: away, they read as nothing (as a
/// device not in the profile), even with the game sending them; the default mode stays.
#[test]
fn an_add_on_away_reads_as_nothing() {
    let p = parse();
    let away =
        crate::config::parse_profile(&PROFILE.replacen("[[game]]\nname = \"fake\"\n", "", 1))
            .unwrap();
    assert!(!away.addons_away().is_empty(), "read, not added: away");
    let mut e = Evaluator::default();
    // The same inputs as when it's in: the game says "pilot".
    let pilot = inputs(&p, &[], Some("pilot"), None);
    e.step(&away, &pilot, ms(0));
    e.step(&away, &pilot, ms(SETTLE));
    assert_eq!(e.search_order(&away), [ModeId::DEFAULT], "away: not read");
}

#[test]
fn a_pick_held_less_than_the_wait_changes_nothing() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(0));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(SETTLE));
    assert_eq!(e.search_order(&p), [PILOT, ModeId::DEFAULT]);
    e.take_modes_changed();
    // The turret for a moment, then the pilot again.
    e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(1000));
    e.step(
        &p,
        &inputs(&p, &[], Some("turret"), None),
        ms(1000 + SETTLE - 1),
    );
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(1000 + SETTLE));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(2000));
    assert_eq!(e.search_order(&p), [PILOT, ModeId::DEFAULT]);
    assert!(!e.take_modes_changed(), "no flash");
    // Through no row at all for a moment: the default mode doesn't flash either.
    e.step(&p, &inputs(&p, &[], Some("standing"), None), ms(3000));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(3010));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(4000));
    assert!(!e.take_modes_changed(), "no flash to the default mode");
    // The wait starts again with each new pick: turret, then standing, each held less than the wait.
    e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(5000));
    e.step(
        &p,
        &inputs(&p, &[], Some("standing"), None),
        ms(5000 + SETTLE - 10),
    );
    e.step(
        &p,
        &inputs(&p, &[], Some("standing"), None),
        ms(5000 + SETTLE + 10),
    );
    assert_eq!(
        e.search_order(&p),
        [PILOT, ModeId::DEFAULT],
        "standing for 20 ms"
    );
    e.step(
        &p,
        &inputs(&p, &[], Some("standing"), None),
        ms(5000 + 2 * SETTLE),
    );
    assert_eq!(e.search_order(&p), [ModeId::DEFAULT]);
}

#[test]
fn the_first_matching_config_wins() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[], Some("turret"), Some("hornet")), ms(0));
    let out = e.step(
        &p,
        &inputs(&p, &[1], Some("turret"), Some("hornet")),
        ms(SETTLE),
    );
    assert_eq!(fired(&out), [2], "the Hornet's turret: Turret comes first");
    // Out of the turret, still in the Hornet: the next one down takes over.
    e.step(
        &p,
        &inputs(&p, &[], Some("standing"), Some("hornet")),
        ms(1000),
    );
    let out = e.step(
        &p,
        &inputs(&p, &[1], Some("standing"), Some("hornet")),
        ms(1000 + SETTLE),
    );
    assert_eq!(fired(&out), [5]);
    assert_eq!(e.search_order(&p), [HORNET, ModeId::DEFAULT]);
}

#[test]
fn a_users_mode_beats_the_config() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[5], Some("pilot"), None), ms(0));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(5));
    let out = e.step(&p, &inputs(&p, &[1], Some("pilot"), None), ms(SETTLE));
    assert_eq!(
        fired(&out),
        [4],
        "Missile toggled on: its stack, not the Pilot's"
    );
    assert_eq!(e.search_order(&p), [MISSILE, PILOT, ModeId::DEFAULT]);
    assert_eq!(
        e.active_modes(),
        [ModeId::DEFAULT, MISSILE],
        "the tree's modes only"
    );
}

#[test]
fn a_held_button_keeps_what_its_press_started() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(0));
    let out = e.step(&p, &inputs(&p, &[1], Some("pilot"), None), ms(SETTLE));
    assert_eq!(fired(&out), [3]);
    // The seat changes under the held trigger: it keeps the Pilot's output, the turret's isn't pressed.
    e.step(&p, &inputs(&p, &[1], Some("turret"), None), ms(1000));
    let out = e.step(
        &p,
        &inputs(&p, &[1], Some("turret"), None),
        ms(1000 + SETTLE),
    );
    assert_eq!(e.search_order(&p), [TURRET, ModeId::DEFAULT]);
    assert_eq!(fired(&out), [3], "the hand-over presses nothing new");
    let out = e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(2000));
    assert_eq!(
        fired(&out),
        Vec::<u16>::new(),
        "released: everything let go"
    );
    let out = e.step(&p, &inputs(&p, &[1], Some("turret"), None), ms(2005));
    assert_eq!(fired(&out), [2]);
}

#[test]
fn what_picks_a_config_is_read_and_steps() {
    // A profile where only the configs read the game.
    let p = crate::config::parse_profile(
        r#"
format = 1
[[game]]
name = "fake"

[profile]
name = "Only configs"
[[game_state]]
id = "m1"
name = "Pilot"
used_for = [{ game = "fake", state = "seat", is = "pilot" }]
[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 3 }
[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 1 }
"#,
    )
    .unwrap();
    let seat = game(&p, "seat", "pilot");
    assert_eq!(p.game_reads(), [seat], "fed by the add-on");
    let mut e = Evaluator::default();
    let mut gate = StepGate::default();
    let fresh = |pilot: bool| state(&[b(1, false), (seat, InputValue::Button(pilot))]);
    assert!(gate.step(&mut e, &p, &mut fresh(false), ms(1), true));
    assert!(
        !gate.step(&mut e, &p, &mut fresh(false), ms(2), true),
        "skipped"
    );
    assert!(
        gate.step(&mut e, &p, &mut fresh(true), ms(3), true),
        "the seat alone steps"
    );
    assert_eq!(
        e.next_change(ms(3)),
        Some(ms(3 + SETTLE)),
        "the wait asks for a wake"
    );
    assert!(
        !gate.step(&mut e, &p, &mut fresh(true), ms(100), true),
        "nothing to do before the wait's end"
    );
    assert!(
        gate.step(&mut e, &p, &mut fresh(true), ms(3 + SETTLE), true),
        "the wait's end steps, nothing else moving"
    );
    assert_eq!(e.search_order(&p), [ModeId::game_state(0), ModeId::DEFAULT]);
    assert_eq!(e.next_change(ms(3 + SETTLE)), None);
}

/// The game's inputs follow a stick's rules (D15): a dropout keeps the config through the grace, "game closed" drops
/// it at once, no wait (M17).
#[test]
fn a_dropout_keeps_the_config_game_closed_drops_it() {
    let p = parse();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(0));
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(SETTLE));
    assert_eq!(e.search_order(&p), [PILOT, ModeId::DEFAULT]);
    e.step(&p, &inputs(&p, &[], None, None), ms(1000));
    assert_eq!(
        e.search_order(&p),
        [PILOT, ModeId::DEFAULT],
        "a dropout: kept"
    );
    e.step(&p, &inputs(&p, &[], None, None), ms(20_000));
    e.step(&p, &inputs(&p, &[], None, None), ms(20_000 + SETTLE));
    assert_eq!(
        e.search_order(&p),
        [ModeId::DEFAULT],
        "past the grace: dropped"
    );
    // Back, then closed: dropped at once.
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(21_000));
    e.step(
        &p,
        &inputs(&p, &[], Some("pilot"), None),
        ms(21_000 + SETTLE),
    );
    assert_eq!(e.search_order(&p), [PILOT, ModeId::DEFAULT]);
    e.game_closed(DeviceId::game("fake"));
    e.step(&p, &inputs(&p, &[], None, None), ms(21_500));
    assert_eq!(e.search_order(&p), [ModeId::DEFAULT], "closed: at once");
}

/// The profile without Pilot: Hornet moves up to the second place.
fn without_pilot() -> Profile {
    let text = PROFILE
        .replace(
            "[[game_state]]\nid = \"m3\"\nname = \"Pilot\"\ncolor = \"cyan\"\nused_for = [{ game = \"fake\", state = \"seat\", is = \"pilot\" }]\n",
            "",
        )
        .replace(
            "[[stack]]\nmode = \"m3\"\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n[[stack.action]]\nto = { vjoy = 1, button = 3 }\n",
            "",
        );
    let p = crate::config::parse_profile(&text).unwrap();
    assert_eq!(p.game_states.len(), 2);
    p
}

#[test]
fn a_live_edit_removing_the_config_in_charge() {
    let (old, new) = (parse(), without_pilot());
    let mut e = Evaluator::default();
    e.step(&old, &inputs(&old, &[], Some("pilot"), None), ms(0));
    e.step(&old, &inputs(&old, &[], Some("pilot"), None), ms(SETTLE));
    assert_eq!(e.search_order(&old), [PILOT, ModeId::DEFAULT]);
    e.edit_profile(&old, &new);
    assert_eq!(
        e.search_order(&new),
        [ModeId::DEFAULT],
        "gone with it, before any step"
    );
    let out = e.step(&new, &inputs(&new, &[1], Some("pilot"), None), ms(1000));
    assert_eq!(fired(&out), [1]);
}

/// A config moved by the edit (Hornet, second now) is followed by its ID, before the next step picks.
#[test]
fn a_live_edit_follows_the_config_in_charge() {
    let (old, new) = (parse(), without_pilot());
    let mut e = Evaluator::default();
    e.step(
        &old,
        &inputs(&old, &[], Some("standing"), Some("hornet")),
        ms(0),
    );
    e.step(
        &old,
        &inputs(&old, &[], Some("standing"), Some("hornet")),
        ms(SETTLE),
    );
    assert_eq!(e.search_order(&old), [HORNET, ModeId::DEFAULT]);
    e.edit_profile(&old, &new);
    assert_eq!(
        e.search_order(&new),
        [ModeId::game_state(1), ModeId::DEFAULT]
    );
    let out = e.step(
        &new,
        &inputs(&new, &[1], Some("standing"), Some("hornet")),
        ms(1000),
    );
    assert_eq!(fired(&out), [5]);
}

/// A pick waiting when the profile is edited waits afresh: its config's number may have moved.
#[test]
fn a_live_edit_during_a_wait_starts_it_again() {
    let (old, new) = (parse(), without_pilot());
    let mut e = Evaluator::default();
    e.step(
        &old,
        &inputs(&old, &[], Some("standing"), Some("hornet")),
        ms(0),
    );
    e.edit_profile(&old, &new);
    e.step(
        &new,
        &inputs(&new, &[], Some("standing"), Some("hornet")),
        ms(SETTLE),
    );
    assert_eq!(e.search_order(&new), [ModeId::DEFAULT], "waits afresh");
    e.step(
        &new,
        &inputs(&new, &[], Some("standing"), Some("hornet")),
        ms(2 * SETTLE),
    );
    assert_eq!(
        e.search_order(&new),
        [ModeId::game_state(1), ModeId::DEFAULT]
    );
}

/// A config's LED colors paint as a mode's do, under the user's modes: Missile's wins where both paint.
#[test]
fn a_configs_leds_paint_under_the_users_modes() {
    let text = PROFILE.replace(
        "color = \"cyan\"\n",
        "color = \"cyan\"\nleds = [\n  { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:1\", color = \"green\" },\n  { device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:2\", color = \"green\" },\n]\n",
    ).replace(
        "[[mode]]\nid = \"m1\"\nname = \"Missile\"\n",
        "[[mode]]\nid = \"m1\"\nname = \"Missile\"\nleds = [{ device = \"00000000-0000-0000-0000-000000000001\", led = \"onboard:2\", color = \"purple\" }]\n",
    );
    let p = crate::config::parse_profile(&text).unwrap();
    let led = |n: u8| crate::led::DeviceLed {
        device: device(1),
        led: format!("onboard:{n}").parse().unwrap(),
    };
    let color = |out: &Outputs, n| out.leds.get(&led(n)).cloned().flatten();
    let mut e = Evaluator::default();
    e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(0));
    let out = e.step(&p, &inputs(&p, &[], Some("turret"), None), ms(SETTLE));
    assert_eq!(color(&out, 1), None, "not the Pilot");
    e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(1000));
    let out = e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(1000 + SETTLE));
    assert_eq!(
        color(&out, 1),
        Some(crate::led::LedState::Solid("green".parse().unwrap())),
        "the Pilot paints"
    );
    // Missile toggled on: its purple over the Pilot's green.
    e.step(&p, &inputs(&p, &[5], Some("pilot"), None), ms(2000));
    let out = e.step(&p, &inputs(&p, &[], Some("pilot"), None), ms(2005));
    assert_eq!(
        color(&out, 2),
        Some(crate::led::LedState::Solid("purple".parse().unwrap()))
    );
    assert_eq!(
        color(&out, 1),
        Some(crate::led::LedState::Solid("green".parse().unwrap()))
    );
}

/// Twin piston, twin turboprop, single turboprop, each value shared by two of the three, so only rows of two values tell
/// them apart; the configs' order doesn't matter then.
#[test]
fn rows_tell_refinements_apart_in_any_order() {
    let configs = [
        ("m1", "Twin piston", "piston", "2"),
        ("m2", "Twin turboprop", "turboprop", "2"),
        ("m3", "Single turboprop", "turboprop", "1"),
    ];
    for order in [[0, 1, 2], [2, 1, 0], [1, 2, 0]] {
        let mut text =
            String::from("format = 1\n[[game]]\nname = \"fake\"\n[profile]\nname = \"Rows\"\n");
        for i in order {
            let (id, name, engine, count) = configs[i];
            text += &format!(
                "[[game_state]]\nid = \"{id}\"\nname = \"{name}\"\nused_for = [{{ game = \"fake\", is = {{ engine-type = \"{engine}\", engine-count = \"{count}\" }} }}]\n"
            );
        }
        let p = crate::config::parse_profile(&text).unwrap();
        let aircraft = |engine: &str, count: &str| {
            let mut s = InputState::default();
            for (state, values, now) in [
                ("engine-type", ["piston", "turboprop"], engine),
                ("engine-count", ["1", "2"], count),
            ] {
                for v in values {
                    if let Some(input) = read(&p, state, v) {
                        s.insert(input, InputValue::Button(v == now));
                    }
                }
            }
            let mut e = Evaluator::default();
            e.step(&p, &s, ms(0));
            e.step(&p, &s, ms(SETTLE));
            e.game_state().map(|m| p.mode_name(m).to_string())
        };
        assert_eq!(
            aircraft("piston", "2").as_deref(),
            Some("Twin piston"),
            "{order:?}"
        );
        assert_eq!(
            aircraft("turboprop", "2").as_deref(),
            Some("Twin turboprop"),
            "{order:?}"
        );
        assert_eq!(
            aircraft("turboprop", "1").as_deref(),
            Some("Single turboprop"),
            "{order:?}"
        );
        assert_eq!(
            aircraft("piston", "1"),
            None,
            "{order:?}: no row, the default mode"
        );
    }
}

/// A zone made in a config by the stack edits (the tab's "+ Add › Zone"): it runs while the config is in charge, not
/// in the default mode.
#[test]
fn a_zone_made_in_a_config_runs_while_it_is_in_charge() {
    use crate::stack_edit::{NewAction, NewZoneAction, StackAt, StackEdit};
    let mut p = parse();
    let at = StackAt {
        mode: TURRET,
        input: input(1, Control::Axis(Axis::X)),
        block: 0,
    };
    p.edit_stack(
        at,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    let zone = (p.stacks.iter())
        .find(|s| s.mode == TURRET && crate::profile::zone_of(s.input).is_some())
        .expect("the zone's own stack, in Turret");
    let ActionKind::Button { target, .. } = zone.actions[0].kind else {
        panic!("{:?}", zone.actions[0].kind)
    };
    let p = crate::config::parse_profile(&crate::config::write_profile(&p)).unwrap();
    let with_x = |seat| {
        let mut s = inputs(&p, &[], seat, None);
        let (i, v) = x(1.0);
        s.insert(i, v);
        s
    };
    let mut e = Evaluator::default();
    let out = e.step(&p, &with_x(None), ms(0));
    assert!(
        !out.buttons.get(&target).copied().unwrap_or(false),
        "the default mode: no zone"
    );
    e.step(&p, &with_x(Some("turret")), ms(10));
    e.step(&p, &with_x(Some("turret")), ms(10 + SETTLE));
    assert_eq!(e.search_order(&p), [TURRET, ModeId::DEFAULT]);
    // The zone follows on the next step (M18), and the engine asks for it at once: never "until the axis moves".
    let now = ms(10 + SETTLE);
    assert_eq!(e.next_change(now), Some(now), "a step at once");
    let out = e.step(&p, &with_x(Some("turret")), now);
    assert_ne!(e.next_change(now), Some(now), "then settled: no busy loop");
    assert!(
        out.buttons.get(&target).copied().unwrap_or(false),
        "in the turret: the zone"
    );
}

/// A switch action from a button comes at the step's end: the new mode's stacks and zones are worked out on the next
/// step, asked for at once (M18), then settled.
#[test]
fn a_mode_switch_steps_again_at_once() {
    use crate::stack_edit::{NewAction, NewZoneAction, StackAt, StackEdit};
    let mut p = parse();
    let at = StackAt {
        mode: MISSILE,
        input: input(1, Control::Axis(Axis::X)),
        block: 0,
    };
    p.edit_stack(
        at,
        StackEdit::Add(NewAction::Zone(NewZoneAction::VJoyButton)),
    )
    .unwrap();
    let zone = (p.stacks.iter())
        .find(|s| s.mode == MISSILE && crate::profile::zone_of(s.input).is_some())
        .unwrap();
    let ActionKind::Button { target, .. } = zone.actions[0].kind else {
        panic!("{:?}", zone.actions[0].kind)
    };
    let with_x = |held: &[u16]| {
        let mut s = inputs(&p, held, None, None);
        let (i, v) = x(1.0);
        s.insert(i, v);
        s
    };
    let mut e = Evaluator::default();
    e.step(&p, &with_x(&[]), ms(0));
    e.step(&p, &with_x(&[]), ms(5));
    assert_ne!(e.next_change(ms(5)), Some(ms(5)), "settled");
    e.step(&p, &with_x(&[5]), ms(10));
    assert_eq!(e.search_order(&p), [MISSILE, ModeId::DEFAULT]);
    assert_eq!(e.next_change(ms(10)), Some(ms(10)), "a step at once");
    let out = e.step(&p, &with_x(&[5]), ms(10));
    assert!(
        out.buttons.get(&target).copied().unwrap_or(false),
        "Missile's zone"
    );
    assert_ne!(
        e.next_change(ms(10)),
        Some(ms(10)),
        "then settled: no busy loop"
    );
}
