//! Macros.

use super::*;

const MACROS: &str = r#"
format = 1

[profile]
name = "Macros"

[[mode]]
id = "m1"
name = "Combat"

# 0-90 G, 180-270 vJoy 5, 360-450 device button 9; over at 540.
[[macro]]
name = "Tap"
steps = [
  { key = "G" },
  { vjoy = 1, button = 5 },
  { device = "00000000-0000-0000-0000-000000000001", button = 9 },
]

[[macro]]
name = "Rep"
steps = [{ vjoy = 1, button = 6 }]

[[macro]]
name = "Held"
steps = [{ vjoy = 1, button = 7 }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
to = { macro = "Tap" }

# Button 9: vJoy 9, and a hard switch, which a macro's press must not trigger (Q5).
[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 9 }
[[stack.action]]
to = { vjoy = 1, button = 9 }
[[stack.action]]
switch = { hard = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { macro = "Rep" }
repeat_ms = 1000

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
[[stack.action]]
to = { macro = "Held" }
repeat_ms = 300
repeat = "held"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 4 }
[[stack.action]]
switch = { hard = "m1" }

# X past 80 %: a zone that starts "Tap" (Z8).
[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }
[[stack.action]]
zone = { id = "z2", name = "Far", in = [80, 100] }

[[stack]]
from = { zone = "z2" }
[[stack.action]]
to = { macro = "Tap" }
"#;

/// Buttons 1 to 4 held as given, X at `xv`.
fn macro_step(e: &mut Evaluator, p: &Profile, t: u64, held: &[u16], xv: f64) -> Outputs {
    let mut values: Vec<_> = (1..=4).map(|n| b(n, held.contains(&n))).collect();
    values.push(x(xv));
    e.step(p, &state(&values), ms(t))
}

#[test]
fn a_macro_runs_its_steps_once_and_its_device_press_runs_only_the_stack() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let g = KeyCombo::parse("G").unwrap();
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    let out = macro_step(&mut e, &p, 10, &[1], 0.0);
    assert!(out.keys[&g], "G");
    assert_eq!(e.next_change(ms(10)), Some(ms(100)));
    assert!(!macro_step(&mut e, &p, 110, &[], 0.0).keys[&g], "the gap");
    assert!(
        macro_step(&mut e, &p, 200, &[1], 0.0).buttons[&vbutton(1, 5)],
        "vJoy 5 (a second press: ignored)"
    );
    let out = macro_step(&mut e, &p, 400, &[], 0.0);
    assert!(out.buttons[&vbutton(1, 9)], "button 9's stack ran");
    assert_eq!(
        e.active_modes(),
        [ModeId::DEFAULT],
        "but not its mode switch (Q5)"
    );
    let out = macro_step(&mut e, &p, 600, &[], 0.0);
    assert!(
        !out.buttons[&vbutton(1, 9)] && !out.buttons[&vbutton(1, 5)],
        "over"
    );
    assert!(e.repeating_macros().is_empty());
}

#[test]
fn a_repeat_goes_on_until_its_button_is_pressed_again_or_the_mode_changes() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let six = vbutton(1, 6);
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    assert!(macro_step(&mut e, &p, 10, &[2], 0.0).buttons[&six]);
    macro_step(&mut e, &p, 300, &[], 0.0);
    assert!(
        macro_step(&mut e, &p, 1010, &[], 0.0).buttons[&six],
        "again a second later"
    );
    assert_eq!(
        (e.repeating_macros().iter())
            .map(|r| r.1)
            .collect::<Vec<_>>(),
        [RepeatStop::Toggle]
    );
    macro_step(&mut e, &p, 1050, &[2], 0.0);
    assert!(
        macro_step(&mut e, &p, 1060, &[], 0.0).buttons[&six],
        "toggled off: the run goes on"
    );
    assert!(
        !macro_step(&mut e, &p, 2010, &[], 0.0).buttons[&six],
        "no more"
    );

    // A mode change stops it too.
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    macro_step(&mut e, &p, 10, &[2], 0.0);
    macro_step(&mut e, &p, 500, &[4], 0.0);
    assert!(!macro_step(&mut e, &p, 1010, &[], 0.0).buttons[&six]);
}

#[test]
fn a_held_repeat_stops_when_its_button_is_let_go_and_a_profile_switch_stops_everything() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let seven = vbutton(1, 7);
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    assert!(macro_step(&mut e, &p, 10, &[3], 0.0).buttons[&seven]);
    macro_step(&mut e, &p, 200, &[3], 0.0);
    assert!(
        macro_step(&mut e, &p, 310, &[3], 0.0).buttons[&seven],
        "held: again"
    );
    assert!(
        macro_step(&mut e, &p, 360, &[], 0.0).buttons[&seven],
        "let go: this run ends"
    );
    macro_step(&mut e, &p, 500, &[], 0.0);
    assert!(
        !macro_step(&mut e, &p, 610, &[], 0.0).buttons[&seven],
        "no next run"
    );

    // A profile switch: stopped and let go at once.
    macro_step(&mut e, &p, 700, &[1], 0.0);
    e.new_profile();
    assert!(!macro_step(&mut e, &p, 710, &[], 0.0).keys[&KeyCombo::parse("G").unwrap()]);
}

#[test]
fn a_zone_starts_a_macro() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    assert!(macro_step(&mut e, &p, 10, &[], 0.9).keys[&KeyCombo::parse("G").unwrap()]);
}

#[test]
fn losing_the_focus_stops_every_macro_and_a_held_button_does_not_start_it_again() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let (six, seven) = (vbutton(1, 6), vbutton(1, 7));
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    macro_step(&mut e, &p, 10, &[2], 0.0);
    assert!(macro_step(&mut e, &p, 20, &[3], 0.0).buttons[&seven]);
    assert_eq!(e.repeating_macros().len(), 2);

    // Alt-tab with button 3 held: both stop and let go at once (Q11).
    assert!(e.stop_macros());
    let out = macro_step(&mut e, &p, 30, &[3], 0.0);
    assert!(!out.buttons[&six] && !out.buttons[&seven], "let go");
    assert!(e.repeating_macros().is_empty());
    assert!(
        !macro_step(&mut e, &p, 1010, &[3], 0.0).buttons[&six],
        "the toggled repeat is off when the game comes back"
    );
    assert!(
        !macro_step(&mut e, &p, 1100, &[3], 0.0).buttons[&seven],
        "still held: no new start"
    );
    assert!(!e.stop_macros(), "nothing left to stop");

    // The next press starts the repeat afresh (not a toggle off).
    assert!(macro_step(&mut e, &p, 1200, &[2], 0.0).buttons[&six]);
    assert_eq!(
        (e.repeating_macros().iter())
            .map(|r| r.1)
            .collect::<Vec<_>>(),
        [RepeatStop::Toggle]
    );
}

#[test]
fn a_press_while_the_game_is_away_starts_nothing_and_queues_nothing() {
    let p = crate::config::parse_profile(MACROS).unwrap();
    let (six, seven) = (vbutton(1, 6), vbutton(1, 7));
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    e.set_away(true);
    assert!(
        !macro_step(&mut e, &p, 10, &[2], 0.0).buttons[&six],
        "pressed away"
    );
    assert!(
        !macro_step(&mut e, &p, 20, &[3], 0.0).buttons[&seven],
        "held away"
    );
    assert!(e.repeating_macros().is_empty());

    // Back in the game: nothing plays until the next press.
    e.set_away(false);
    assert!(!macro_step(&mut e, &p, 30, &[3], 0.0).buttons[&six]);
    assert!(!macro_step(&mut e, &p, 1010, &[3], 0.0).buttons[&seven]);
    assert!(macro_step(&mut e, &p, 1020, &[2, 3], 0.0).buttons[&six]);
}

#[test]
fn a_macro_preset_runs_once_at_a_time_from_any_button() {
    // Buttons 2 and 3 both linked to "Gear down" (Q1, as a named macro before).
    let mut p = crate::config::parse_profile(
        "format = 1\n[profile]\nname = \"P\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 2 }\n\
         [[stack.action]]\nmacro_preset = \"Gear down\"\n\
         [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 3 }\n\
         [[stack.action]]\nmacro_preset = \"gear DOWN\"\n",
    )
    .unwrap();
    let gear = crate::macro_preset::MacroPreset {
        id: uuid::Uuid::from_u128(3),
        name: "Gear down".into(),
        steps: crate::macros::Macro::new(vec![
            crate::macros::Step::tap(crate::macros::Target::Key(KeyCombo::parse("G").unwrap())),
            crate::macros::Step::wait(ms(500)),
        ]),
    };
    let presets = crate::preset::Presets {
        macros: crate::preset_store::Store::new(vec![gear]),
        ..Default::default()
    };
    assert!(crate::macro_preset::mount(&mut p, &presets).is_empty());
    let g = KeyCombo::parse("G").unwrap();
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    assert!(
        macro_step(&mut e, &p, 10, &[2], 0.0).keys[&g],
        "button 2 starts it"
    );
    macro_step(&mut e, &p, 200, &[], 0.0);
    // Still running at 300 ms (G, its gap, then 500 ms of wait): button 3's press doesn't start it again.
    assert!(!macro_step(&mut e, &p, 300, &[3], 0.0).keys[&g]);
    assert!(!macro_step(&mut e, &p, 320, &[3], 0.0).keys[&g]);
    // Over at 690 ms: the next press of button 3 starts it.
    macro_step(&mut e, &p, 700, &[], 0.0);
    assert!(macro_step(&mut e, &p, 710, &[3], 0.0).keys[&g]);
}

#[test]
fn a_macro_held_at_a_start_never_runs() {
    // X8: only a press the engine saw starts it. Button 1 runs "Tap" (G first).
    let p = crate::config::parse_profile(MACROS).unwrap();
    let g = KeyCombo::parse("G").unwrap();
    // Switch on (a first step) with button 1 already held.
    let mut e = Evaluator::default();
    assert!(
        !macro_step(&mut e, &p, 0, &[1], 0.0)
            .keys
            .get(&g)
            .copied()
            .unwrap_or(false)
    );
    assert!(
        !macro_step(&mut e, &p, 50, &[1], 0.0)
            .keys
            .get(&g)
            .copied()
            .unwrap_or(false)
    );
    // Released, then pressed: that's a real press.
    macro_step(&mut e, &p, 100, &[], 0.0);
    assert!(macro_step(&mut e, &p, 110, &[1], 0.0).keys[&g]);
    // A profile switch (a new profile) with the button held: nothing.
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    e.new_profile();
    assert!(
        !macro_step(&mut e, &p, 10, &[1], 0.0)
            .keys
            .get(&g)
            .copied()
            .unwrap_or(false)
    );
    // The device coming back with the button held: nothing.
    let mut e = Evaluator::default();
    macro_step(&mut e, &p, 0, &[], 0.0);
    e.step(&p, &state(&[]), ms(10)); // the device gone
    assert!(
        !macro_step(&mut e, &p, 20, &[1], 0.0)
            .keys
            .get(&g)
            .copied()
            .unwrap_or(false)
    );
    // A live edit giving button 1 its macro while it's held: nothing until the next press.
    let mut old = p.clone();
    old.stacks
        .retain(|s| s.input != input(1, Control::Button(1)));
    let mut e = Evaluator::default();
    macro_step(&mut e, &old, 0, &[1], 0.0);
    macro_step(&mut e, &old, 10, &[1], 0.0);
    e.edit_profile(&old, &p);
    assert!(
        !macro_step(&mut e, &p, 20, &[1], 0.0)
            .keys
            .get(&g)
            .copied()
            .unwrap_or(false)
    );
    macro_step(&mut e, &p, 30, &[], 0.0);
    assert!(
        macro_step(&mut e, &p, 40, &[1], 0.0).keys[&g],
        "the next press runs it"
    );
}

#[test]
fn a_temporary_mode_let_go_stops_a_repeat_as_any_mode_change() {
    // Q6: a mode change stops a repeat after its run; the overlay's release is one (it ends at the step's start).
    let p = crate::config::parse_profile(
        r#"format = 1
[profile]
name = "Repeat and overlay"

[[mode]]
id = "m1"
name = "Combat"

[[macro]]
name = "Rep"
steps = [{ vjoy = 1, button = 6 }]

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }
[[stack.action]]
switch = { temporary = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }
[[stack.action]]
to = { macro = "Rep" }
repeat_ms = 1000
"#,
    )
    .unwrap();
    let mut e = Evaluator::default();
    let mut step = |t: u64, held: &[u16]| {
        let inputs = state(&[b(1, held.contains(&1)), b(2, held.contains(&2))]);
        let out = e.step(&p, &inputs, ms(t));
        (out.buttons[&vbutton(1, 6)], e.repeating_macros().len())
    };
    step(0, &[]);
    step(10, &[1]);
    assert_eq!(step(20, &[1, 2]), (true, 1));
    step(300, &[1]);
    step(400, &[]);
    assert_eq!(step(1_030, &[]), (false, 0), "stopped by the release");
}
