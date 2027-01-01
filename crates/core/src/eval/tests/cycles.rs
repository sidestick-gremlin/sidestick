//! The cycle (DESIGN.md "The cycle"): one row per press on the release, a hold re-arming row 1, the position shared
//! across modes, clicks never lost.

use super::*;
use crate::eval::offline::GRACE;

/// Button 1: the gear, rows vJoy 21, 22, 23, in the default mode and the same in Landing (m2, its own stack). Button
/// 5 toggles Landing. Button 2: a cycle of 31, 32 beside a long press on vJoy 40 (300 ms).
const GEAR: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Gear"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Landing"
parent = "m1"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }] },
  { steps = [{ vjoy = 1, button = 22 }] },
  { steps = [{ vjoy = 1, button = 23 }] },
]

[[stack]]
mode = "m2"
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }] },
  { steps = [{ vjoy = 1, button = 22 }] },
  { steps = [{ vjoy = 1, button = 23 }] },
]

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 2 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 31 }] },
  { steps = [{ vjoy = 1, button = 32 }] },
]

[[stack.action]]
to = { vjoy = 1, button = 40 }
press = "long"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 5 }

[[stack.action]]
switch = { toggle = "m2" }
"#;

fn gear() -> Profile {
    crate::config::parse_profile(GEAR).unwrap()
}

fn buttons(held: &[u16]) -> InputState {
    let device = DeviceId(Uuid::parse_str("0b1c2d3e-0000-4000-8000-000000000001").unwrap());
    [1, 2, 5]
        .into_iter()
        .map(|n| {
            let input = InputRef {
                device,
                control: Control::Button(n),
            };
            (input, InputValue::Button(held.contains(&n)))
        })
        .collect()
}

/// One step with these buttons held; the vJoy buttons pressed, among 21 to 40.
fn at(e: &mut Evaluator, p: &Profile, held: &[u16], t: u64) -> Vec<u16> {
    let out = e.step(p, &buttons(held), ms(t));
    (21..=40)
        .filter(|&n| out.buttons.get(&vbutton(1, n)) == Some(&true))
        .collect()
}

/// A tap of `button` from `t` ms, `length` ms long; what's pressed at its release.
fn tap(e: &mut Evaluator, p: &Profile, button: u16, t: u64, length: u64) -> Vec<u16> {
    at(e, p, &[button], t);
    at(e, p, &[], t + length)
}

#[test]
fn a_press_sends_the_armed_row_on_its_release_and_arms_the_next() {
    let p = gear();
    let mut e = Evaluator::default();
    assert_eq!(at(&mut e, &p, &[], 0), [0u16; 0]);
    assert_eq!(at(&mut e, &p, &[1], 10), [0u16; 0], "nothing on the press");
    assert_eq!(at(&mut e, &p, &[], 50), [21], "row 1 on the release");
    assert_eq!(e.next_change(ms(50)), Some(ms(140)), "its click's end");
    assert_eq!(at(&mut e, &p, &[], 100), [21]);
    assert_eq!(at(&mut e, &p, &[], 140), [0u16; 0], "a 90 ms click");
    assert_eq!(tap(&mut e, &p, 1, 300, 50), [22]);
    assert_eq!(tap(&mut e, &p, 1, 600, 50), [23]);
    assert_eq!(tap(&mut e, &p, 1, 900, 50), [21], "round again");
}

#[test]
fn a_hold_re_arms_row_1_sending_nothing_and_a_slow_press_still_steps() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    // A slow press (400 ms, under the 600 ms reset hold) steps.
    assert_eq!(tap(&mut e, &p, 1, 300, 400), [22]);
    // A hold: nothing sent, then or after.
    at(&mut e, &p, &[1], 1000);
    assert_eq!(at(&mut e, &p, &[1], 1700), [0u16; 0]);
    assert_eq!(
        at(&mut e, &p, &[], 1800),
        [0u16; 0],
        "nothing on its release"
    );
    assert_eq!(at(&mut e, &p, &[], 1850), [0u16; 0]);
    assert_eq!(tap(&mut e, &p, 1, 2000, 50), [21], "row 1 again");
}

#[test]
fn a_quick_double_press_sends_both_rows_one_after_the_other() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 10), [21]);
    // Again 10 ms later, row 1's click still going: row 2 queued behind it and a gap, never lost nor overlapping.
    assert_eq!(tap(&mut e, &p, 1, 30, 10), [21]);
    assert_eq!(at(&mut e, &p, &[], 100), [21]);
    assert_eq!(at(&mut e, &p, &[], 150), [0u16; 0], "the gap");
    assert_eq!(e.next_change(ms(150)), Some(ms(200)));
    assert_eq!(at(&mut e, &p, &[], 200), [22]);
    assert_eq!(at(&mut e, &p, &[], 290), [0u16; 0]);
}

#[test]
fn a_long_press_action_on_the_button_takes_the_hold_and_its_threshold() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 2, 10, 100), [31]);
    // 400 ms: the long press (300 ms) fires, the cycle doesn't step (its limit is 300 ms there).
    at(&mut e, &p, &[2], 500);
    assert_eq!(at(&mut e, &p, &[2], 850), [40]);
    assert_eq!(at(&mut e, &p, &[], 900), [0u16; 0]);
    assert_eq!(at(&mut e, &p, &[], 950), [0u16; 0]);
    // Nor reset: the hold was the long press's. Row 2 still armed.
    assert_eq!(tap(&mut e, &p, 2, 1000, 100), [32]);
}

#[test]
fn the_position_is_shared_by_the_same_rows_in_another_mode() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    // Landing on: its own stack for button 1, the same rows: row 2 armed there too.
    tap(&mut e, &p, 5, 200, 50);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)]);
    assert_eq!(tap(&mut e, &p, 1, 400, 50), [22]);
    tap(&mut e, &p, 5, 600, 50);
    assert_eq!(e.active_modes(), [ModeId(1)]);
    assert_eq!(tap(&mut e, &p, 1, 800, 50), [23]);
}

#[test]
fn a_press_across_a_mode_switch_steps_once_and_a_started_click_runs_to_its_end() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    // Pressed in Flight, Landing on while held, released in Landing: one step.
    at(&mut e, &p, &[1], 10);
    at(&mut e, &p, &[1, 5], 20);
    at(&mut e, &p, &[1], 30);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)]);
    assert_eq!(at(&mut e, &p, &[], 40), [21]);
    // Landing off while row 1's click runs: it runs to its end (O8).
    at(&mut e, &p, &[5], 50);
    assert_eq!(at(&mut e, &p, &[], 60), [21]);
    assert_eq!(at(&mut e, &p, &[], 130), [0u16; 0]);
    assert_eq!(tap(&mut e, &p, 1, 300, 50), [22], "stepped once");
}

#[test]
fn no_step_at_a_start_and_none_while_the_game_is_away() {
    let p = gear();
    let mut e = Evaluator::default();
    // Held at the first step: its release isn't a press (X8).
    at(&mut e, &p, &[1], 0);
    assert_eq!(at(&mut e, &p, &[], 50), [0u16; 0]);
    // The game away: nothing sent, the position not moved (as a macro, Q11).
    e.set_away(true);
    assert_eq!(tap(&mut e, &p, 1, 100, 50), [0u16; 0]);
    e.set_away(false);
    assert_eq!(tap(&mut e, &p, 1, 300, 50), [21]);
}

#[test]
fn a_brief_dropout_keeps_the_position_a_device_gone_re_arms_row_1() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    // Away a second (D15): kept.
    e.step(&p, &InputState::new(), ms(200));
    at(&mut e, &p, &[], 1200);
    assert_eq!(tap(&mut e, &p, 1, 1300, 50), [22]);
    // Gone (past the grace period): back to row 1.
    e.step(&p, &InputState::new(), ms(2000));
    let back = ms(2000) + GRACE + ms(100);
    e.step(&p, &InputState::new(), back);
    let t = u64::try_from(back.as_millis()).unwrap() + 100;
    at(&mut e, &p, &[], t);
    assert_eq!(tap(&mut e, &p, 1, t + 100, 50), [21]);
}

#[test]
fn a_profile_switch_and_an_edit_of_the_rows_re_arm_row_1_another_edit_keeps_it() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    // An edit elsewhere (Landing's toggle gone): row 2 still armed.
    let mut edited = p.clone();
    edited.stacks.pop();
    e.edit_profile(&p, &edited);
    assert_eq!(tap(&mut e, &edited, 1, 300, 50), [22]);
    // An edit of the rows: row 1 again.
    let mut rows = edited.clone();
    if let ActionKind::Cycle { rows } = &mut rows.stacks[0].actions[0].kind {
        rows.pop();
    }
    e.edit_profile(&edited, &rows);
    at(&mut e, &rows, &[], 550);
    assert_eq!(tap(&mut e, &rows, 1, 600, 50), [21]);
    assert_eq!(tap(&mut e, &rows, 1, 900, 50), [22]);
    // Another profile: row 1.
    e.new_profile();
    at(&mut e, &rows, &[], 1200);
    assert_eq!(tap(&mut e, &rows, 1, 1300, 50), [21]);
}

#[test]
fn a_copy_made_in_another_mode_while_on_takes_the_kept_position() {
    // Landing without its own button 1 at first: Flight's stack serves both modes.
    let full = gear();
    let mut before = full.clone();
    before.stacks.remove(1);
    let mut e = Evaluator::default();
    at(&mut e, &before, &[], 0);
    assert_eq!(tap(&mut e, &before, 1, 10, 50), [21]);
    // The button overridden in Landing while On (a copy of the stack): row 2 armed there too, not row 1.
    e.edit_profile(&before, &full);
    at(&mut e, &full, &[], 200);
    tap(&mut e, &full, 5, 300, 50);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)]);
    assert_eq!(tap(&mut e, &full, 1, 500, 50), [22]);
}

#[test]
fn a_double_press_across_a_mode_switch_never_holds_two_rows() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 10), [21]);
    // Landing on, then button 1 again in Landing's stack while row 1's click still runs.
    tap(&mut e, &p, 5, 30, 10);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)]);
    assert_eq!(
        tap(&mut e, &p, 1, 50, 10),
        [21],
        "row 2 queued, not beside row 1"
    );
    assert_eq!(at(&mut e, &p, &[], 150), [0u16; 0], "the gap");
    assert_eq!(at(&mut e, &p, &[], 200), [22]);
}

#[test]
fn a_disabled_long_press_action_leaves_the_hold_to_the_cycle() {
    let mut p = gear();
    p.stacks[2].actions[1].enabled = false;
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    // 400 ms: under the cycle's own 600 ms, a step.
    assert_eq!(tap(&mut e, &p, 2, 10, 400), [31]);
    // A hold re-arms row 1.
    tap(&mut e, &p, 2, 600, 700);
    assert_eq!(tap(&mut e, &p, 2, 1500, 50), [31]);
}

#[test]
fn a_live_edit_moving_the_leader_keeps_the_running_click() {
    // Flight's and Landing's stacks swapped while a click runs, so the group's leader (its
    // lowest slot) changes. The click runs on to its end (O8), nothing left behind to wake the engine for good.
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    at(&mut e, &p, &[1], 10);
    assert_eq!(at(&mut e, &p, &[], 30), [21]);
    let mut swapped = p.clone();
    swapped.stacks.swap(0, 1);
    e.edit_profile(&p, &swapped);
    assert_eq!(at(&mut e, &swapped, &[], 50), [21], "still running");
    assert_eq!(
        at(&mut e, &swapped, &[], 120),
        [0u16; 0],
        "over at its time"
    );
    assert_eq!(e.next_change(ms(5000)), None, "nothing left to wake for");
    assert_eq!(tap(&mut e, &swapped, 1, 300, 50), [22], "the position kept");
}

#[test]
fn a_dropout_during_a_click_leaves_no_wake_in_the_past() {
    let p = gear();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    // The device away a moment while the click runs: the click's end passes unseen.
    e.step(&p, &InputState::new(), ms(100));
    e.step(&p, &InputState::new(), ms(200));
    assert!(
        e.next_change(ms(200)).is_none_or(|t| t > ms(200)),
        "a wake in the past: {:?}",
        e.next_change(ms(200))
    );
}

/// Button 3: the gear in Flight, its long press a temporary Landing (m2), where the same gear sits with no long action.
const TEMP: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Temp"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Landing"
parent = "m1"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }] },
  { steps = [{ vjoy = 1, button = 22 }] },
]

[[stack.action]]
switch = { temporary = "m2" }
press = "long"

[[stack]]
mode = "m2"
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }] },
  { steps = [{ vjoy = 1, button = 22 }] },
]
"#;

#[test]
fn a_long_press_into_a_temporary_mode_leaves_the_cycle_where_it_is() {
    // The long press enters Landing, whose copy of the gear has no long action of its own; the release there is still the
    // long press's, not a hold re-arming row 1 (the editor's note: "the cycle stays").
    let p = crate::config::parse_profile(TEMP).unwrap();
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    assert_eq!(tap(&mut e, &p, 1, 10, 50), [21]);
    at(&mut e, &p, &[1], 300);
    at(&mut e, &p, &[1], 700);
    assert_eq!(e.active_modes(), [ModeId(1), ModeId(2)], "held: Landing");
    assert_eq!(at(&mut e, &p, &[], 1100), [0u16; 0], "nothing sent");
    assert_eq!(e.active_modes(), [ModeId(1)]);
    assert_eq!(tap(&mut e, &p, 1, 1300, 50), [22], "row 2 still armed");
}

/// Step 5, synced to the game: button 1, rows vJoy 21, 22, 23 tagged with the fake's lever Up, Off, Down; the same in
/// Landing (m2, toggled by button 5).
const SYNCED: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Synced"
start_mode = "m1"

[[mode]]
id = "m1"
name = "Flight"

[[mode]]
id = "m2"
name = "Landing"
parent = "m1"

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }], sets = { game = "fake", state = "lever", is = "up" } },
  { steps = [{ vjoy = 1, button = 22 }], sets = { game = "fake", state = "lever", is = "off" } },
  { steps = [{ vjoy = 1, button = 23 }], sets = { game = "fake", state = "lever", is = "down" } },
]

[[stack]]
mode = "m2"
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 1 }

[[stack.action]]
rows = [
  { steps = [{ vjoy = 1, button = 21 }], sets = { game = "fake", state = "lever", is = "up" } },
  { steps = [{ vjoy = 1, button = 22 }], sets = { game = "fake", state = "lever", is = "off" } },
  { steps = [{ vjoy = 1, button = 23 }], sets = { game = "fake", state = "lever", is = "down" } },
]

[[stack]]
from = { device = "0b1c2d3e-0000-4000-8000-000000000001", button = 5 }

[[stack.action]]
switch = { toggle = "m2" }
"#;

/// The lever as the game says it: no telemetry, between two positions, or at a row's position (0 Up, 1 Off, 2 Down).
#[derive(Clone, Copy)]
enum Lever {
    Gone,
    Moving,
    At(usize),
}

/// One step with these buttons held and the lever as said; the vJoy buttons pressed, among 21 to 40.
fn synced(e: &mut Evaluator, p: &Profile, held: &[u16], lever: Lever, t: u64) -> Vec<u16> {
    let ActionKind::Cycle { rows } = &p.stacks[0].actions[0].kind else {
        unreachable!()
    };
    let mut inputs = buttons(held);
    for (i, row) in rows.iter().enumerate() {
        let on = match lever {
            Lever::Gone => continue,
            Lever::Moving => false,
            Lever::At(at) => at == i,
        };
        inputs.insert(row.sets.unwrap(), InputValue::Button(on));
    }
    let out = e.step(p, &inputs, ms(t));
    (21..=40)
        .filter(|&n| out.buttons.get(&vbutton(1, n)) == Some(&true))
        .collect()
}

/// A tap of button 1 from `t` ms, the lever as said throughout; what's pressed at its release.
fn synced_tap(e: &mut Evaluator, p: &Profile, lever: Lever, t: u64) -> Vec<u16> {
    synced(e, p, &[1], lever, t);
    synced(e, p, &[], lever, t + 50)
}

fn synced_profile() -> Profile {
    crate::config::parse_profile(SYNCED).unwrap()
}

/// The first reading is a change: the cycle starts where the game is (the lever Up: the next press sends Off).
#[test]
fn a_synced_cycle_starts_where_the_game_is() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(0), 0);
    assert_eq!(synced_tap(&mut e, &p, Lever::At(0), 100), [22]);
}

/// A change of the game's state arms the row after it; the same reading again moves nothing (a quick double press isn't
/// undone while the game catches up).
#[test]
fn a_change_of_the_game_arms_the_row_after_the_same_reading_moves_nothing() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(0), 0);
    assert_eq!(synced_tap(&mut e, &p, Lever::At(0), 100), [22]);
    // The game still says Up (not caught up yet): the press goes on to Down.
    assert_eq!(synced_tap(&mut e, &p, Lever::At(0), 400), [23]);
    // The lever moved by hand in the game to Off: the next press is Down.
    synced(&mut e, &p, &[], Lever::At(1), 700);
    assert_eq!(synced_tap(&mut e, &p, Lever::At(1), 800), [23]);
}

/// Between two positions (none on) keeps the counter; back on a position is a change again, even the one it left (the
/// press didn't take: the cycle follows the game).
#[test]
fn moving_keeps_the_counter_and_back_on_a_position_syncs_again() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(1), 0);
    assert_eq!(synced_tap(&mut e, &p, Lever::At(1), 100), [23]);
    synced(&mut e, &p, &[], Lever::Moving, 400);
    synced(&mut e, &p, &[], Lever::At(1), 500);
    assert_eq!(
        synced_tap(&mut e, &p, Lever::At(1), 600),
        [23],
        "Off again: Down next"
    );
}

/// No telemetry: the plain counter, from row 1.
#[test]
fn no_telemetry_is_the_plain_counter() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::Gone, 0);
    assert_eq!(synced_tap(&mut e, &p, Lever::Gone, 100), [21]);
    assert_eq!(synced_tap(&mut e, &p, Lever::Gone, 400), [22]);
}

/// The game's change and a release in the same step: the change first, then the release plays the row after it.
#[test]
fn a_change_and_a_release_in_one_step_both_count() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(0), 0);
    synced(&mut e, &p, &[1], Lever::At(0), 100);
    assert_eq!(synced(&mut e, &p, &[], Lever::At(1), 150), [23]);
}

/// A hold re-arms row 1 and it stays there until the game changes.
#[test]
fn a_hold_resets_until_the_next_change() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(0), 0);
    synced(&mut e, &p, &[1], Lever::At(0), 100);
    assert_eq!(
        synced(&mut e, &p, &[], Lever::At(0), 800),
        [0u16; 0],
        "held 700 ms"
    );
    assert_eq!(synced_tap(&mut e, &p, Lever::At(0), 1000), [21], "row 1");
}

/// The position follows the game in another mode too (the peers share it).
#[test]
fn a_synced_cycle_follows_the_game_in_another_mode() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(2), 0);
    synced(&mut e, &p, &[5], Lever::At(2), 100);
    synced(&mut e, &p, &[], Lever::At(2), 150);
    synced(&mut e, &p, &[], Lever::At(0), 300);
    assert_eq!(
        synced_tap(&mut e, &p, Lever::At(0), 400),
        [22],
        "in Landing, after Up"
    );
}

/// It follows the game while the game isn't in front (the position, never a click) and with the cycle's conditions off.
#[test]
fn a_synced_cycle_follows_the_game_away_and_with_its_conditions_off() {
    let p = synced_profile();
    let mut e = Evaluator::default();
    e.set_away(true);
    synced(&mut e, &p, &[], Lever::At(0), 0);
    synced(&mut e, &p, &[], Lever::At(1), 100);
    e.set_away(false);
    assert_eq!(synced_tap(&mut e, &p, Lever::At(1), 200), [23], "after Off");
    // Its condition (button 2 held) off while the game moves: followed all the same.
    let text = SYNCED.replacen(
        "[[stack.action]]\nrows",
        "[[stack.action]]\nwhen = [{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = 2 }]\nrows",
        2,
    );
    let p = crate::config::parse_profile(&text).unwrap();
    let mut e = Evaluator::default();
    synced(&mut e, &p, &[], Lever::At(0), 0);
    synced(&mut e, &p, &[], Lever::At(2), 100);
    synced(&mut e, &p, &[1, 2], Lever::At(2), 200);
    assert_eq!(
        synced(&mut e, &p, &[2], Lever::At(2), 250),
        [21],
        "after Down"
    );
}

/// A new one, its editor not done: a press does nothing.
#[test]
fn a_cycle_with_no_row_does_nothing() {
    let mut p = gear();
    for a in p.stacks.iter_mut().flat_map(|s| &mut s.actions) {
        if let ActionKind::Cycle { rows } = &mut a.kind {
            rows.clear();
        }
    }
    let mut e = Evaluator::default();
    at(&mut e, &p, &[], 0);
    for t in [100, 400] {
        assert_eq!(tap(&mut e, &p, 1, t, 50), [0u16; 0]);
    }
}
