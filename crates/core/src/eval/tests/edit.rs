//! Live edit: the state follows stacks and actions across an edit.

use super::*;

/// Device 1: X → vJoy 1 X; button 1 toggles vJoy 1 button 1; button 2 toggles the Combat mode, where button 3
/// → vJoy 1 button 3.
const LIVE: &str = r#"
format = 1

[profile]
name = "Live"

[[mode]]
id = "m1"
name = "Combat"

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", axis = "x" }

[[stack.action]]
to = { vjoy = 1, axis = "x" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 1 }

[[stack.action]]
to = { vjoy = 1, button = 1 }
toggle = true

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 2 }

[[stack.action]]
switch = { toggle = "m1" }

[[stack]]
from = { device = "00000000-0000-0000-0000-000000000001", button = 3 }
mode = "m1"

[[stack.action]]
to = { vjoy = 1, button = 3 }
"#;

fn read(text: &str) -> Profile {
    crate::config::parse_profile(text).unwrap()
}

/// The X axis inverted: a curve-like tweak.
fn tweaked() -> Profile {
    read(&LIVE.replace(
        "to = { vjoy = 1, axis = \"x\" }",
        "to = { vjoy = 1, axis = \"x\" }\ninvert = true",
    ))
}

fn step(e: &mut Evaluator, p: &Profile, held: &[u16], x_value: f64, t: u64) -> Outputs {
    let mut values = vec![x(x_value)];
    values.extend((1..=3).map(|n| b(n, held.contains(&n))));
    e.step(p, &state(&values), ms(t))
}

/// Button 1 toggled on, and released.
fn toggled_on(p: &Profile) -> Evaluator {
    let mut e = Evaluator::default();
    step(&mut e, p, &[], 0.0, 0);
    step(&mut e, p, &[1], 0.0, 10);
    step(&mut e, p, &[], 0.0, 20);
    e
}

#[test]
fn a_toggle_stays_on_across_a_curve_tweak() {
    let old = read(LIVE);
    let new = tweaked();
    let mut e = toggled_on(&old);
    e.edit_profile(&old, &new);
    assert!(step(&mut e, &new, &[], 0.0, 30).buttons[&vbutton(1, 1)]);
    // A profile switch, by contrast, starts fresh.
    let mut e = toggled_on(&old);
    e.new_profile();
    assert!(!step(&mut e, &new, &[], 0.0, 30).buttons[&vbutton(1, 1)]);
}

#[test]
fn an_action_inserted_above_moves_the_toggle_with_it() {
    let old = read(LIVE);
    let new = read(&LIVE.replace(
        "[[stack.action]]\nto = { vjoy = 1, button = 1 }\ntoggle = true",
        "[[stack.action]]\nto = { vjoy = 1, button = 9 }\n\n[[stack.action]]\nto = { vjoy = 1, button = 1 }\ntoggle = true",
    ));
    let mut e = toggled_on(&old);
    e.edit_profile(&old, &new);
    let out = step(&mut e, &new, &[], 0.0, 30);
    assert!(out.buttons[&vbutton(1, 1)], "the toggle is still on");
    assert!(!out.buttons[&vbutton(1, 9)]);
    // A stack inserted before it too.
    let newer = read(&new_stack_first(&LIVE.replace(
        "[[stack.action]]\nto = { vjoy = 1, button = 1 }\ntoggle = true",
        "[[stack.action]]\nto = { vjoy = 1, button = 9 }\n\n[[stack.action]]\nto = { vjoy = 1, button = 1 }\ntoggle = true",
    )));
    e.edit_profile(&new, &newer);
    assert!(step(&mut e, &newer, &[], 0.0, 40).buttons[&vbutton(1, 1)]);
}

fn new_stack_first(text: &str) -> String {
    text.replacen(
        "[[stack]]",
        "[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 4 }\n\n[[stack.action]]\nto = { vjoy = 1, button = 4 }\n\n[[stack]]",
        1,
    )
}

#[test]
fn a_changed_target_starts_fresh_and_the_old_one_is_released() {
    let old = read(LIVE);
    let new = read(&LIVE.replace(
        "to = { vjoy = 1, button = 1 }\ntoggle = true",
        "to = { vjoy = 1, button = 5 }\ntoggle = true",
    ));
    let mut e = toggled_on(&old);
    e.edit_profile(&old, &new);
    let out = step(&mut e, &new, &[], 0.0, 30);
    assert!(!out.buttons[&vbutton(1, 5)], "a new toggle, off");
    assert!(!out.buttons.get(&vbutton(1, 1)).copied().unwrap_or(false));
    // A held button turned into a toggle starts fresh too (its setup is part of who it is).
    let held = read(&LIVE.replace("toggle = true", ""));
    let mut e = Evaluator::default();
    step(&mut e, &held, &[1], 0.0, 0);
    e.edit_profile(&held, &old);
    step(&mut e, &old, &[1], 0.0, 10);
    assert!(
        !step(&mut e, &old, &[], 0.0, 20).buttons[&vbutton(1, 1)],
        "no press seen by the new toggle: it was already held"
    );
}

#[test]
fn the_active_modes_stay_and_a_deleted_one_falls_back_to_its_parent() {
    let old = read(LIVE);
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0.0, 0);
    step(&mut e, &old, &[2], 0.0, 10);
    step(&mut e, &old, &[], 0.0, 20);
    assert_eq!(e.active_modes(), [ModeId::DEFAULT, ModeId(1)]);
    let new = tweaked();
    e.edit_profile(&old, &new);
    assert!(step(&mut e, &new, &[3], 0.0, 30).buttons[&vbutton(1, 3)]);
    assert_eq!(e.active_modes(), [ModeId::DEFAULT, ModeId(1)]);
    // Combat deleted (and what used it): back to the default mode.
    let gone = read(
        "format = 1\n[profile]\nname = \"Live\"\n[[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }\n[[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\n",
    );
    e.edit_profile(&new, &gone);
    step(&mut e, &gone, &[], 0.0, 40);
    assert_eq!(e.active_modes(), [ModeId::DEFAULT]);
}

#[test]
fn a_curve_tweak_shows_at_once_without_easing() {
    let old = read(LIVE);
    let new = tweaked();
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0.5, 0);
    assert!((step(&mut e, &old, &[], 0.5, 10).axes[&vaxis(1, Axis::X)] - 0.5).abs() < 1e-9);
    e.edit_profile(&old, &new);
    let x = step(&mut e, &new, &[], 0.5, 11).axes[&vaxis(1, Axis::X)];
    assert!((x + 0.5).abs() < 1e-9, "inverted at once, got {x}");
}

#[test]
fn a_zone_condition_keeps_its_hysteresis_when_one_is_inserted_above() {
    // vJoy 1 button 1 while X (centered) is in its zone, 75 … 100 % of its travel, shown 50 … 100 %: true at 60 %,
    // then X at 49 % stays inside thanks to the zone's hysteresis (C3).
    let gated = |extra: &str| {
        read(&format!(
            "format = 1\n[profile]\nname = \"Range\"\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", axis = \"x\" }}\n[[stack.action]]\nzone = {{ id = \"z1\", name = \"R\", in = [75, 100] }}\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\nwhen = [{extra}{{ zone = \"z1\" }}]\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
        ))
    };
    let old = gated("");
    // A condition inserted above it: button 2 not held.
    let new =
        gated("{ device = \"00000000-0000-0000-0000-000000000001\", button = 2, not = true }, ");
    let mut e = Evaluator::default();
    // X inside, button 1 not pressed yet (a held press would keep its output whatever the conditions, C1).
    assert!(!step(&mut e, &old, &[], 0.6, 0).buttons[&vbutton(1, 1)]);
    e.edit_profile(&old, &new);
    assert!(
        step(&mut e, &new, &[1], 0.49, 10).buttons[&vbutton(1, 1)],
        "just below 50 %: still inside, the hysteresis kept"
    );
    // Without the edit's matching (a fresh start), just below 50 % is outside.
    let mut fresh = Evaluator::default();
    assert!(!step(&mut fresh, &new, &[1], 0.49, 0).buttons[&vbutton(1, 1)]);
}

#[test]
fn a_zone_renamed_keeps_its_state() {
    // DESIGN.md "Identity and names": a rename changes a name, not who the zone is (else the zone's button is released
    // and pressed again).
    let text = LIVE.replace(
        "to = { vjoy = 1, axis = \"x\" }",
        "to = { vjoy = 1, axis = \"x\" }\n\n[[stack.action]]\nzone = { id = \"z2\", name = \"Hard\", in = [50, 100] }",
    ) + "\n[[stack]]\nfrom = { zone = \"z2\" }\n\n[[stack.action]]\nto = { vjoy = 1, button = 6 }\ntoggle = true\n";
    let old = read(&text);
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], -1.0, 0);
    step(&mut e, &old, &[], 1.0, 10);
    assert!(step(&mut e, &old, &[], -1.0, 20).buttons[&vbutton(1, 6)]);
    let mut new = old.clone();
    new.zones[0].name = "Very hard".into();
    e.edit_profile(&old, &new);
    assert!(
        step(&mut e, &new, &[], -1.0, 30).buttons[&vbutton(1, 6)],
        "the toggle on the renamed zone stays on"
    );
}

#[test]
fn a_mode_renamed_stays_active() {
    let old = read(LIVE);
    let mut e = Evaluator::default();
    step(&mut e, &old, &[], 0.0, 0);
    step(&mut e, &old, &[2], 0.0, 10);
    step(&mut e, &old, &[], 0.0, 20);
    let mut new = old.clone();
    new.modes[0].name = "Fight".into();
    e.edit_profile(&old, &new);
    assert!(step(&mut e, &new, &[3], 0.0, 30).buttons[&vbutton(1, 3)]);
    assert_eq!(e.active_modes(), [ModeId::DEFAULT, ModeId(1)]);
}
