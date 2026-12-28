//! The waits on the game (IDEAS.md "The waits on the game"): a wait linked to an add-on's input passes when the game
//! answers, freezes while it talks without answering or is quiet, and runs its time only while the game is lost or gone;
//! the button's own next press ends a waiting run (Q12, Q13).

use super::*;
use crate::game::command::GameSend;

/// Button 1: "Gear": vJoy 1 (0-90), until Gear is down or 3 s (180-3180), vJoy 2 (3180-3270), `lights` (one-shot, at 3360).
/// Button 2: "Not": until Gear is *not* down or 1 s (0-1000), vJoy 3. Button 3: "Gear" repeated every second, toggled.
/// Button 4: an LED action: LED 1 blinks amber until Gear is down or 3 s, then green.
/// Button 5: "Last" repeated every second, toggled: vJoy 1, then until Gear is down or 1 s, its last step.
const PROFILE: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Waits"

[[macro]]
name = "Gear"
steps = [
    { vjoy = 1, button = 1 },
    { wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } },
    { vjoy = 1, button = 2 },
    { game = "fake", command = "lights" },
]

[[macro]]
name = "Not"
steps = [
    { wait = { ms = 1000, until = { game = "fake", state = "gear", is = "down", not = true } } },
    { vjoy = 1, button = 3 },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { macro = "Gear" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { macro = "Not" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { macro = "Gear" }
repeat_ms = 1000

[[macro]]
name = "Last"
steps = [
    { vjoy = 1, button = 1 },
    { wait = { ms = 1000, until = { game = "fake", state = "gear", is = "down" } } },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 5 }
[[stack.action]]
to = { macro = "Last" }
repeat_ms = 1000

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
leds = [
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "orange", blink = "slow" },
  { wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "green" },
]
"#;

fn parse() -> Profile {
    crate::config::parse_profile(PROFILE).unwrap()
}

/// What the game says: None, nothing (lost, gone, never there); else the gear down or not, and quiet or not.
#[derive(Clone, Copy)]
enum Game {
    Away,
    Live { down: bool },
    Quiet { down: bool },
}

fn inputs(p: &Profile, buttons: &[u16], game: Game) -> InputState {
    let mut s: InputState = (1..=5).map(|n| b(n, buttons.contains(&n))).collect();
    let fake = DeviceId::game("fake");
    let at = |control| InputRef {
        device: fake,
        control,
    };
    let down = p
        .until_input(&crate::macros::Until::state("fake", "gear", "down"))
        .expect("numbered by its wait alone");
    let (live, quiet, is_down) = match game {
        Game::Away => (false, false, false),
        Game::Live { down } => (true, false, down),
        Game::Quiet { down } => (true, true, down),
    };
    if live {
        s.insert(at(crate::game::ALIVE), InputValue::Axis(0.0));
        s.insert(down, InputValue::Button(is_down));
    }
    if quiet {
        s.insert(at(crate::game::QUIET), InputValue::Button(true));
    }
    s
}

/// vJoy 1's buttons held at a step, and the one-shots sent.
fn step(e: &mut Evaluator, p: &Profile, buttons: &[u16], game: Game, t: u64) -> (Vec<u16>, usize) {
    let out = e.step(p, &inputs(p, buttons, game), ms(t));
    let held = (1..=3).filter(|&n| out.buttons[&vbutton(1, n)]).collect();
    let sent = (out.game.iter()).filter(|GameSend { on, .. }| *on).count();
    (held, sent)
}

/// An evaluator past its first step, so a button held next is a press (X8: one held at a start isn't).
fn fresh(p: &Profile) -> Evaluator {
    let mut e = Evaluator::default();
    e.step(p, &inputs(p, &[], Game::Away), ms(0));
    e
}

const UP: Game = Game::Live { down: false };
const DOWN: Game = Game::Live { down: true };

#[test]
fn a_wait_read_only_by_a_wait_is_numbered_and_fed() {
    let p = parse();
    let down = p.until_input(&crate::macros::Until::state("fake", "gear", "down"));
    assert!(down.is_some());
    assert!(
        p.game_reads().contains(&down.unwrap()),
        "in the masked feed (the first review, point 4)"
    );
    assert_eq!(
        p.until_game(&crate::macros::Until::state("fake", "gear", "down")),
        Some(DeviceId::game("fake"))
    );
}

#[test]
fn the_game_talking_freezes_the_wait_and_its_answer_passes_it() {
    let p = parse();
    let mut e = fresh(&p);
    assert_eq!(step(&mut e, &p, &[1], UP, 0).0, [1]);
    // At the wait: frozen, nothing to wake for (the game's news is an input).
    assert_eq!(step(&mut e, &p, &[], UP, 200).0, Vec::<u16>::new());
    assert_eq!(e.waiting_macros(ms(200)), 1);
    assert_eq!(e.next_change(ms(200)), None, "frozen: no clock");
    // Ten seconds of the game talking: its 3 s never run.
    assert_eq!(step(&mut e, &p, &[], UP, 10_000).0, Vec::<u16>::new());
    // The gear down: the steps after it, now; the one-shot after them sent once.
    assert_eq!(step(&mut e, &p, &[], DOWN, 10_010).0, [2]);
    assert_eq!(step(&mut e, &p, &[], DOWN, 10_100).1, 0);
    let (held, sent) = step(&mut e, &p, &[], DOWN, 10_190);
    assert!(held.is_empty());
    assert_eq!(sent, 1, "`lights` once");
    assert_eq!(step(&mut e, &p, &[], DOWN, 10_200).1, 0, "never twice");
    step(&mut e, &p, &[], DOWN, 10_400);
    assert_eq!(e.waiting_macros(ms(10_400)), 0, "over");
}

#[test]
fn an_answer_already_there_passes_the_wait_at_once() {
    // A level, not an edge (the first review, point 3).
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], DOWN, 0);
    assert_eq!(step(&mut e, &p, &[], DOWN, 180).0, [2]);
}

#[test]
fn a_late_step_never_carries_a_run_past_a_wait() {
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], UP, 0);
    // The next step comes five seconds late, the game still talking: at the wait, not past it.
    assert!(step(&mut e, &p, &[], UP, 5_000).0.is_empty());
    assert_eq!(e.waiting_macros(ms(5_000)), 1);
}

#[test]
fn the_fallback_runs_only_while_the_game_is_away() {
    // Alive 10 s without answering, then lost: 3 s after the loss.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], UP, 0);
    step(&mut e, &p, &[], UP, 200);
    step(&mut e, &p, &[], Game::Away, 10_000);
    assert_eq!(e.next_change(ms(10_000)), Some(ms(13_000)));
    // Back for a second at 11 s: frozen there, 1 s of its 3 run.
    step(&mut e, &p, &[], UP, 11_000);
    assert_eq!(e.next_change(ms(11_000)), None);
    step(&mut e, &p, &[], Game::Away, 12_000);
    assert!(step(&mut e, &p, &[], Game::Away, 13_999).0.is_empty());
    assert_eq!(step(&mut e, &p, &[], Game::Away, 14_000).0, [2]);
}

#[test]
fn a_game_never_there_makes_it_a_plain_wait() {
    // A macro works with the sim closed.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], Game::Away, 0);
    step(&mut e, &p, &[], Game::Away, 100);
    assert_eq!(e.next_change(ms(100)), Some(ms(180)), "the wait's start");
    step(&mut e, &p, &[], Game::Away, 180);
    assert_eq!(e.next_change(ms(180)), Some(ms(3_180)));
    assert!(step(&mut e, &p, &[], Game::Away, 3_179).0.is_empty());
    assert_eq!(step(&mut e, &p, &[], Game::Away, 3_180).0, [2]);
}

#[test]
fn quiet_freezes_the_wait_whatever_the_values_say() {
    // The sim paused: its values hold their last ones, the macro doesn't carry on into a paused game.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], UP, 0);
    assert!(
        step(&mut e, &p, &[], Game::Quiet { down: true }, 200)
            .0
            .is_empty()
    );
    assert!(
        step(&mut e, &p, &[], Game::Quiet { down: true }, 60_000)
            .0
            .is_empty()
    );
    assert_eq!(e.next_change(ms(60_000)), None);
    assert_eq!(step(&mut e, &p, &[], DOWN, 60_010).0, [2]);
}

#[test]
fn is_not_never_passes_on_a_game_away() {
    // Read only while the game talks: "Until Gear is not down" with the game gone runs its time.
    let p = parse();
    let mut e = fresh(&p);
    assert!(step(&mut e, &p, &[2], Game::Away, 0).0.is_empty());
    assert!(step(&mut e, &p, &[], Game::Away, 10).0.is_empty());
    assert_eq!(step(&mut e, &p, &[], Game::Away, 1_000).0, [3]);
    // The game talking, the gear up: passes at once.
    let mut e = fresh(&p);
    assert_eq!(step(&mut e, &p, &[2], UP, 0).0, [3]);
}

#[test]
fn its_own_next_press_ends_a_waiting_run_and_starts_anew() {
    // Q12: the gear damaged, the game never answers; the button isn't dead until Off.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], UP, 0);
    step(&mut e, &p, &[], UP, 500);
    assert_eq!(step(&mut e, &p, &[1], UP, 600).0, [1], "anew");
    assert_eq!(
        e.waiting_macros(ms(600)),
        0,
        "at its start, not at the wait"
    );
    step(&mut e, &p, &[], UP, 700);
    assert!(step(&mut e, &p, &[], UP, 800).0.is_empty());
    assert_eq!(e.waiting_macros(ms(800)), 1, "one run");
}

#[test]
fn a_press_before_the_wait_does_nothing_as_before() {
    // Q1: a run not waiting isn't started again.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], UP, 0);
    step(&mut e, &p, &[], UP, 50);
    assert_eq!(step(&mut e, &p, &[1], UP, 60).0, [1]);
    assert!(
        step(&mut e, &p, &[1], UP, 100).0.is_empty(),
        "the first run's tap is over"
    );
}

#[test]
fn a_toggled_repeat_waiting_stops_for_good_on_its_next_press() {
    // Q13.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[3], UP, 0);
    step(&mut e, &p, &[], UP, 500);
    assert_eq!(e.repeating_macros().len(), 1);
    assert!(step(&mut e, &p, &[3], UP, 600).0.is_empty(), "no new run");
    assert!(e.repeating_macros().is_empty());
    assert_eq!(e.waiting_macros(ms(600)), 0);
}

#[test]
fn a_repeat_counts_its_every_from_the_real_start() {
    // Every second, the wait answered at once: each run is 3.54 s long on its timeline (its fallback counted) but plays in
    // 540 ms; the next starts a second after the last one started (the wait answered at 180 ms moved nothing).
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[3], DOWN, 0);
    step(&mut e, &p, &[], DOWN, 180);
    step(&mut e, &p, &[], DOWN, 460);
    step(&mut e, &p, &[], DOWN, 600);
    assert_eq!(e.next_change(ms(600)), Some(ms(1_000)));
    assert!(step(&mut e, &p, &[], DOWN, 999).0.is_empty());
    assert_eq!(step(&mut e, &p, &[], DOWN, 1_000).0, [1]);
}

#[test]
fn a_linked_wait_counts_its_fallback_in_the_length() {
    // The editor's "3.2 s or more", the repeat's next start.
    let p = parse();
    let gear = (p.stacks[0].actions[0].kind.step_lists().next()).unwrap();
    assert_eq!(gear.length(), ms(180 + 3000 + 180 + 180));
    assert_eq!(gear.game_waits()[0].start, ms(180));
    assert_eq!(gear.game_waits()[0].end, ms(3180));
}

fn led1(out: &Outputs) -> Option<crate::led::LedState> {
    let led = crate::led::DeviceLed {
        device: device(2),
        led: "onboard:1".parse().unwrap(),
    };
    out.leds.get(&led).cloned().flatten()
}

fn led_since(out: &Outputs) -> Option<Duration> {
    (out.led_since.iter().rev())
        .find(|(l, _)| l.led.to_string() == "onboard:1")
        .map(|(_, t)| *t)
}

#[test]
fn an_led_list_blinks_until_the_game_answers_its_blink_on_one_clock() {
    let p = parse();
    let mut e = fresh(&p);
    let out = e.step(&p, &inputs(&p, &[4], UP), ms(0));
    assert!(matches!(
        led1(&out),
        Some(crate::led::LedState::Blink { .. })
    ));
    assert_eq!(led_since(&out), Some(ms(0)));
    // Ten seconds on, the game still talking: the same blink, its start never moved (its beat kept).
    let out = e.step(&p, &inputs(&p, &[4], UP), ms(10_000));
    assert!(matches!(
        led1(&out),
        Some(crate::led::LedState::Blink { .. })
    ));
    assert_eq!(led_since(&out), Some(ms(0)));
    // The gear down: green from then on.
    let out = e.step(&p, &inputs(&p, &[4], DOWN), ms(10_010));
    assert!(matches!(led1(&out), Some(crate::led::LedState::Solid(_))));
    assert_eq!(led_since(&out), Some(ms(10_010)));
}

#[test]
fn an_led_list_runs_its_fallback_while_the_game_is_away() {
    let p = parse();
    let mut e = fresh(&p);
    e.step(&p, &inputs(&p, &[4], Game::Away), ms(0));
    assert_eq!(e.next_change(ms(0)), Some(ms(3_000)));
    let out = e.step(&p, &inputs(&p, &[4], Game::Away), ms(2_999));
    assert!(matches!(
        led1(&out),
        Some(crate::led::LedState::Blink { .. })
    ));
    let out = e.step(&p, &inputs(&p, &[4], Game::Away), ms(3_000));
    assert!(matches!(led1(&out), Some(crate::led::LedState::Solid(_))));
}

#[test]
fn an_led_list_at_a_start_stands_at_its_first_wait() {
    // Its end at once (held at the start), never jumped past a wait on the game (the first review, point 5).
    let p = parse();
    let mut e = Evaluator::default();
    let out = e.step(&p, &inputs(&p, &[4], UP), ms(0));
    let out2 = e.step(&p, &inputs(&p, &[4], UP), ms(5_000));
    // Held at the very first step is a start: the blink shown (its end before the wait), the green not.
    assert!(!matches!(led1(&out), Some(crate::led::LedState::Solid(_))));
    assert!(!matches!(led1(&out2), Some(crate::led::LedState::Solid(_))));
    let out = e.step(&p, &inputs(&p, &[4], DOWN), ms(5_010));
    assert!(matches!(led1(&out), Some(crate::led::LedState::Solid(_))));
}

#[test]
fn the_waits_away_add_on_is_a_finding_with_its_places() {
    // P23: a linked wait on an add-on not in the profile is a finding like any read.
    let text = PROFILE.replace("[[game]]\nname = \"fake\"\n", "");
    let p = crate::config::parse_profile(&text).unwrap();
    assert!(p.addons_away().contains(&DeviceId::game("fake")));
    let away = crate::go::addons_away(&p);
    assert_eq!(away.len(), 1);
    assert_eq!(
        away[0].places.len(),
        5,
        "the four macros' buttons and the LED action's"
    );
    // At runtime its wait just runs its time: the add-on's news never reaches the engine.
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], DOWN, 0);
    assert!(
        step(&mut e, &p, &[], DOWN, 180).0.is_empty(),
        "never answered"
    );
    assert_eq!(step(&mut e, &p, &[], DOWN, 3_180).0, [2]);
}

/// Button 1: two waits on the game in a row (500 ms each), then `lights`. Button 2: vJoy 1 held while the run waits until
/// the airspeed is Fast (a zone on a game number) or 2 s, then vJoy 2. Button 3: LED 1 red, a plain 1 s, then green until
/// Gear is down or 2 s, then off.
const MORE: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "More waits"

[[stack]]
from = { game = "fake", number = "airspeed" }
[[stack.action]]
zone = { id = "z1", name = "Fast", at_least = 250, unit = "knots", margin = 5 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
steps = [
    { wait = { ms = 500, until = { game = "fake", state = "gear", is = "down" } } },
    { wait = { ms = 500, until = { game = "fake", state = "gear", is = "up" } } },
    { game = "fake", command = "lights" },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
steps = [
    { down = { vjoy = 1, button = 1 } },
    { wait = { ms = 2000, until = { zone = "Fast" } } },
    { up = { vjoy = 1, button = 1 } },
    { vjoy = 1, button = 2 },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
leds = [
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "red" },
  { wait_ms = 1000 },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "green" },
  { wait = { ms = 2000, until = { game = "fake", state = "gear", is = "down" } } },
  { targets = [{ device = "00000000-0000-0000-0000-000000000002", led = "onboard:1" }], color = "blue" },
]
"#;

/// The game: None away, else the airspeed in knots and the gear down or not.
fn more_inputs(p: &Profile, buttons: &[u16], game: Option<(f64, bool)>) -> InputState {
    let mut s: InputState = (1..=3).map(|n| b(n, buttons.contains(&n))).collect();
    if let Some((knots, down)) = game {
        let fake = DeviceId::game("fake");
        s.insert(
            InputRef {
                device: fake,
                control: crate::game::ALIVE,
            },
            InputValue::Axis(0.0),
        );
        let airspeed = p.games[0]
            .input_of(&crate::game::GameInput::Number("airspeed"))
            .unwrap();
        s.insert(airspeed, InputValue::Number(knots));
        for (is, on) in [("down", down), ("up", !down)] {
            let gear = p.until_input(&crate::macros::Until::state("fake", "gear", is));
            s.insert(gear.unwrap(), InputValue::Button(on));
        }
    }
    s
}

fn more() -> (Profile, Evaluator) {
    let p = crate::config::parse_profile(MORE).unwrap();
    let mut e = Evaluator::default();
    e.step(&p, &more_inputs(&p, &[], None), ms(0));
    (p, e)
}

/// LED 1's color by its name at `now` (a sequence plays from its start).
fn color(out: &Outputs, now: u64) -> Option<&'static str> {
    let ran = ms(now).saturating_sub(led_since(out).unwrap_or_default());
    led1(out)
        .and_then(|s| s.color_at(ran, crate::led::Color::OFF).named())
        .map(|(name, _)| name)
}

#[test]
fn two_waits_in_a_row_pass_in_one_late_step_the_command_after_sent_once() {
    let (p, mut e) = more();
    e.step(&p, &more_inputs(&p, &[1], None), ms(10));
    // Five seconds late, the game away all along: both fallbacks ran out; `lights` once.
    let out = e.step(&p, &more_inputs(&p, &[], None), ms(5_000));
    assert_eq!(out.game.len(), 1);
    let out = e.step(&p, &more_inputs(&p, &[], None), ms(5_010));
    assert!(out.game.is_empty(), "never twice");
    // The game talking, both answered at the press: in one step.
    let (p, mut e) = more();
    e.step(&p, &more_inputs(&p, &[], Some((100.0, true))), ms(5));
    let out = e.step(&p, &more_inputs(&p, &[1], Some((100.0, true))), ms(10));
    assert!(
        out.game.is_empty(),
        "the gear down, not up: at the second wait"
    );
    let out = e.step(&p, &more_inputs(&p, &[], Some((100.0, false))), ms(20));
    assert_eq!(out.game.len(), 1);
}

#[test]
fn a_wait_on_a_zone_follows_its_game_and_a_group_stays_held_while_it_waits() {
    let (p, mut e) = more();
    let held = |out: &Outputs, n| out.buttons[&vbutton(1, n)];
    e.step(&p, &more_inputs(&p, &[], Some((100.0, false))), ms(5));
    let out = e.step(&p, &more_inputs(&p, &[2], Some((100.0, false))), ms(10));
    assert!(held(&out, 1), "the group's target, down");
    // Slow, the game talking: frozen, the target still held ("held until Fast": the second review, point 7).
    let out = e.step(&p, &more_inputs(&p, &[], Some((100.0, false))), ms(10_000));
    assert!(held(&out, 1) && !held(&out, 2));
    // Lost: its 2 s run.
    e.step(&p, &more_inputs(&p, &[], None), ms(11_000));
    let out = e.step(&p, &more_inputs(&p, &[], None), ms(12_999));
    assert!(held(&out, 1));
    let out = e.step(&p, &more_inputs(&p, &[], None), ms(13_000));
    assert!(!held(&out, 1) && held(&out, 2), "let go, then the tap");
    // Fast: passes at once.
    let (p, mut e) = more();
    e.step(&p, &more_inputs(&p, &[], Some((300.0, false))), ms(5));
    let out = e.step(&p, &more_inputs(&p, &[2], Some((300.0, false))), ms(10));
    assert!(!held(&out, 1) && held(&out, 2));
}

#[test]
fn an_led_lists_fallback_adds_up_its_time_away() {
    let (p, mut e) = more();
    let away = |e: &mut Evaluator, t| e.step(&p, &more_inputs(&p, &[3], None), ms(t));
    let talking =
        |e: &mut Evaluator, t| e.step(&p, &more_inputs(&p, &[3], Some((0.0, false))), ms(t));
    // Red for the plain second, then green at the wait.
    assert_eq!(color(&away(&mut e, 10), 10), Some("red"));
    assert_eq!(color(&away(&mut e, 1_010), 1_010), Some("green"));
    // 0.5 s away, then talking 10 s (frozen), then away again: 1.5 s more.
    assert_eq!(color(&talking(&mut e, 1_510), 1_510), Some("green"));
    assert_eq!(color(&talking(&mut e, 11_510), 11_510), Some("green"));
    assert_eq!(e.next_change(ms(11_510)), None, "frozen: no clock");
    away(&mut e, 12_000);
    assert_eq!(e.next_change(ms(12_000)), Some(ms(13_500)));
    assert_eq!(color(&away(&mut e, 13_499), 13_499), Some("green"));
    assert_eq!(color(&away(&mut e, 13_500), 13_500), Some("blue"));
}

#[test]
fn the_step_skip_wakes_for_a_fallback_running_out() {
    let (p, mut e) = more();
    let mut gate = crate::eval::StepGate::default();
    let feed = |e: &mut Evaluator, gate: &mut crate::eval::StepGate, buttons: &[u16], t| {
        let mut i = more_inputs(&p, buttons, None);
        gate.step(e, &p, &mut i, ms(t), true);
        let (_, out) = gate.parts().unwrap();
        (out.buttons[&vbutton(1, 2)], color(out, t))
    };
    feed(&mut e, &mut gate, &[], 5);
    feed(&mut e, &mut gate, &[2, 3], 10);
    // The same inputs every 50 ms: skipped steps until a fallback runs out, never a missed one.
    let mut tapped = None;
    let mut blue = None;
    for t in (50..=4_000).step_by(50) {
        let (b2, c) = feed(&mut e, &mut gate, &[2, 3], t);
        if b2 && tapped.is_none() {
            tapped = Some(t);
        }
        if c == Some("blue") && blue.is_none() {
            blue = Some(t);
        }
    }
    assert_eq!(
        tapped,
        Some(2_050),
        "the 2 s fallback from 10 ms, at the next update"
    );
    assert_eq!(blue, Some(3_050), "1 s, then 2 s, from 10 ms");
    assert!(gate.take_counts().1 > 0, "some steps skipped");
}

#[test]
fn with_the_game_away_a_press_does_nothing_as_on_a_plain_wait() {
    // Its fallback running, the wait is a plain one (Q1); a toggled repeat stops after its run.
    let p = parse();
    let mut e = fresh(&p);
    step(&mut e, &p, &[1], Game::Away, 10);
    step(&mut e, &p, &[], Game::Away, 500);
    assert!(
        step(&mut e, &p, &[1], Game::Away, 600).0.is_empty(),
        "no new run"
    );
    assert_eq!(
        step(&mut e, &p, &[], Game::Away, 3_190).0,
        [2],
        "the first run goes on"
    );
}

/// A repeat whose last step is a linked wait, its fallback run out (the game away) and the step come late, took
/// `length - base` with `base` past `length` (a panic). It starts again, its next run counted from when the last one really ended,
/// never before.
#[test]
fn a_repeat_ending_on_a_wait_run_out_late_starts_again() {
    let p = parse();
    let mut e = fresh(&p);
    assert_eq!(step(&mut e, &p, &[5], Game::Away, 10).0, [1]);
    step(&mut e, &p, &[], Game::Away, 120);
    // Its wait (the macro's last step, 180 to 1180 on its timeline: 190 to 1190 here) runs its fallback, the game away.
    step(&mut e, &p, &[], Game::Away, 500);
    // The step comes 10 ms past its end. No panic: over at 1190, its next run started then (a second after it began at 10
    // is 1010, already past: never before the last one ended), so vJoy 1 is held again, 10 ms into it.
    assert_eq!(step(&mut e, &p, &[], Game::Away, 1200).0, [1]);
    assert_eq!(e.repeating_macros().len(), 1, "the repeat goes on");
    // Its tap over at 1280 (1190 + 90), not counted from the late step.
    assert_eq!(step(&mut e, &p, &[], Game::Away, 1275).0, [1]);
    assert!(step(&mut e, &p, &[], Game::Away, 1285).0.is_empty());
}

/// Q12's mode change: button 1 "Gear" in the default mode, vJoy 3 in Combat; button 2 "Gear", nothing
/// in Combat (it falls through); button 3 "Gear" repeated, toggled, vJoy 3 in Combat; button 4 vJoy 3, "Gear" in Combat.
/// Button 6: Combat while held; button 7: Combat for good.
const MODES: &str = r#"
format = 1

[[game]]
name = "fake"

[profile]
name = "Waits and modes"

[[mode]]
id = "m1"
name = "Combat"

[[macro]]
name = "Gear"
steps = [
    { vjoy = 1, button = 1 },
    { wait = { ms = 3000, until = { game = "fake", state = "gear", is = "down" } } },
    { vjoy = 1, button = 2 },
    { game = "fake", command = "lights" },
]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { macro = "Gear" }

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { vjoy = 1, button = 3 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { macro = "Gear" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { macro = "Gear" }
repeat_ms = 1000

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { vjoy = 1, button = 3 }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
to = { vjoy = 1, button = 3 }

[[stack]]
mode = "m1"
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
to = { macro = "Gear" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 6 }
[[stack.action]]
switch = { temporary = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 7 }
[[stack.action]]
switch = { hard = "m1" }
"#;

/// [`step`] on [`MODES`], with buttons 6 and 7.
fn mstep(e: &mut Evaluator, p: &Profile, buttons: &[u16], game: Game, t: u64) -> (Vec<u16>, usize) {
    let mut s = inputs(p, buttons, game);
    s.extend([b(6, buttons.contains(&6)), b(7, buttons.contains(&7))]);
    let out = e.step(p, &s, ms(t));
    let held = (1..=3).filter(|&n| out.buttons[&vbutton(1, n)]).collect();
    let sent = (out.game.iter()).filter(|GameSend { on, .. }| *on).count();
    (held, sent)
}

fn modes() -> (Profile, Evaluator) {
    let p = crate::config::parse_profile(MODES).unwrap();
    let mut e = Evaluator::default();
    mstep(&mut e, &p, &[], Game::Away, 0);
    (p, e)
}

#[test]
fn a_mode_change_ends_a_frozen_run_whose_stack_is_out() {
    // Q12: its button now runs another action, so nothing else could end it.
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[1], UP, 10);
    mstep(&mut e, &p, &[], UP, 500);
    assert_eq!(e.waiting_macros(ms(500)), 1, "frozen");
    mstep(&mut e, &p, &[7], UP, 600);
    mstep(&mut e, &p, &[], UP, 610);
    assert_eq!(e.waiting_macros(ms(610)), 0, "ended at the next step");
    assert_eq!(
        mstep(&mut e, &p, &[], DOWN, 700),
        (vec![], 0),
        "the game's answer starts nothing: no vJoy 2, no command"
    );
    assert_eq!(mstep(&mut e, &p, &[1], DOWN, 800).0, [3], "Combat's action");
}

#[test]
fn a_frozen_run_whose_stack_falls_through_is_kept() {
    // Combat has nothing on button 2: the same stack stays in charge, its press still ends the run (Q12's press).
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[2], UP, 10);
    mstep(&mut e, &p, &[], UP, 500);
    mstep(&mut e, &p, &[7], UP, 600);
    mstep(&mut e, &p, &[], UP, 610);
    assert_eq!(e.waiting_macros(ms(610)), 1, "kept");
    assert_eq!(mstep(&mut e, &p, &[2], UP, 700).0, [1], "anew");
}

#[test]
fn a_run_on_its_fallback_goes_on_through_a_mode_change() {
    // The game away: a plain wait, it ends by itself.
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[1], Game::Away, 10);
    mstep(&mut e, &p, &[], Game::Away, 500);
    mstep(&mut e, &p, &[7], Game::Away, 600);
    mstep(&mut e, &p, &[], Game::Away, 610);
    assert_eq!(
        mstep(&mut e, &p, &[], Game::Away, 3_200).0,
        [2],
        "its fallback ran out: on to vJoy 2"
    );
}

#[test]
fn a_run_reaching_its_wait_after_the_change_ends_there() {
    // Moving at the change (its tap), it goes on; frozen later with its stack out, it ends then, not dead.
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[1], UP, 10);
    mstep(&mut e, &p, &[7], UP, 50);
    assert_eq!(mstep(&mut e, &p, &[], UP, 60).0, [1], "its tap goes on");
    mstep(&mut e, &p, &[], UP, 500);
    assert_eq!(e.waiting_macros(ms(500)), 0, "ended at its wait");
    assert_eq!(mstep(&mut e, &p, &[], DOWN, 700), (vec![], 0));
}

#[test]
fn a_temporary_mode_let_go_ends_a_frozen_run_of_its_own() {
    // The overlay ends at the step's start (before the stacks): the run is cut in that same step.
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[6], UP, 10);
    mstep(&mut e, &p, &[6, 4], UP, 20);
    mstep(&mut e, &p, &[6], UP, 500);
    assert_eq!(e.waiting_macros(ms(500)), 1, "Combat's Gear, frozen");
    mstep(&mut e, &p, &[], UP, 600);
    assert_eq!(e.waiting_macros(ms(600)), 0, "button 6 let go: ended");
    assert_eq!(mstep(&mut e, &p, &[], DOWN, 700), (vec![], 0));
}

#[test]
fn a_frozen_repeat_out_of_charge_ends_for_good() {
    let (p, mut e) = modes();
    mstep(&mut e, &p, &[3], UP, 10);
    mstep(&mut e, &p, &[], UP, 500);
    mstep(&mut e, &p, &[7], UP, 600);
    mstep(&mut e, &p, &[], UP, 610);
    assert!(e.repeating_macros().is_empty());
    assert_eq!(
        mstep(&mut e, &p, &[], DOWN, 2_000),
        (vec![], 0),
        "no next run"
    );
}
