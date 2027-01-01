//! "Set an axis to…" (DESIGN.md "Set an axis", EDGE_CASES O19, T21, T22): an axis moved by steps put at a place by a button.

use super::*;
use crate::eval::StepGate;

const DEV: &str = "00000000-0000-0000-0000-000000000001";

/// Device 1's knob: buttons 1 and 2 turn it, 2 % a click, on vJoy 1 X. Its click is button 3, with `on_click`; button 4 has
/// `on_four`. Button 5 holds the Ground mode, where the knob is off.
fn profile(on_click: &str, on_four: &str) -> Profile {
    let mut text = format!(
        "format = 2\n[profile]\nname = \"t\"\nnext_id = 9\n\n[[mode]]\nid = \"m1\"\nname = \"Ground\"\n\n\
         [[stepped_axis]]\nid = \"sa2\"\nname = \"Saturation knob\"\nup = {{ device = \"{DEV}\", button = 1 }}\n\
         down = {{ device = \"{DEV}\", button = 2 }}\nclicks = 100\nmodes = {{ m1 = false }}\n\n\
         [[stack]]\nfrom = {{ stepped_axis = \"sa2\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\n\
         [[stack]]\nfrom = {{ device = \"{DEV}\", button = 5 }}\n[[stack.action]]\nswitch = {{ temporary = \"m1\" }}\n"
    );
    for (n, actions) in [(3, on_click), (4, on_four)] {
        if !actions.is_empty() {
            text +=
                &format!("\n[[stack]]\nfrom = {{ device = \"{DEV}\", button = {n} }}\n{actions}");
        }
    }
    crate::config::parse_profile(&text).unwrap()
}

fn set(to: f64, press: &str) -> String {
    format!("[[stack.action]]\nset_axis = {{ stepped_axis = \"sa2\", to = {to} }}\n{press}\n")
}

/// Combat, landing, back to the middle.
const PRESETS: &str = "[[stack.action]]\nrows = [\n\
    { steps = [{ set_axis = { stepped_axis = \"sa2\", to = 21 } }] },\n\
    { steps = [{ set_axis = { stepped_axis = \"sa2\", to = -15 } }] },\n\
    { steps = [{ set_axis = { stepped_axis = \"sa2\", to = 0 } }] },\n]\n";

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

fn down(buttons: &[u16]) -> InputState {
    (1..=5)
        .map(|n| {
            let on = InputValue::Button(buttons.contains(&n));
            (input(1, Control::Button(n)), on)
        })
        .collect()
}

/// The engine, its clock moved on by each call.
struct Rig {
    p: Profile,
    e: Evaluator,
    now: u64,
}

impl Rig {
    fn new(p: Profile) -> Self {
        let mut r = Rig {
            p,
            e: Evaluator::default(),
            now: 0,
        };
        r.hold(&[], 10);
        r
    }

    /// These buttons down for `length` ms, stepped as the app steps it: each wake it asks for.
    fn hold(&mut self, buttons: &[u16], length: u64) -> Outputs {
        let (inputs, end) = (down(buttons), self.now + length);
        let mut out = self.e.step(&self.p, &inputs, ms(self.now));
        let mut wakes = 0;
        while let Some(t) = self.e.next_change(ms(self.now)).filter(|t| *t < ms(end)) {
            self.now = u64::try_from(t.as_millis()).unwrap();
            out = self.e.step(&self.p, &inputs, t);
            wakes += 1;
            assert!(wakes < 1000, "the engine never rests");
        }
        self.now = end;
        out
    }

    /// Where the knob is, on vJoy, in %, after `buttons` were down for `length` ms.
    fn press(&mut self, buttons: &[u16], length: u64) -> f64 {
        self.hold(buttons, length);
        self.at()
    }

    fn at(&mut self) -> f64 {
        let out = self.hold(&[], 20);
        (out.axes[&vaxis(1, Axis::X)] * 1000.0).round() / 10.0
    }
}

#[test]
fn a_press_puts_it_there_and_the_knob_goes_on_from_there() {
    let mut r = Rig::new(profile(&set(21.0, ""), &set(-100.0, "")));
    assert_eq!(r.at(), 0.0);
    // On the press, not the release: the next step, asked for at once.
    let held = r.hold(&[3], 5);
    assert_eq!(held.axes[&vaxis(1, Axis::X)], 0.21);
    assert_eq!(r.at(), 21.0);
    assert_eq!(r.press(&[1], 20), 22.0, "the knob's next place up");
    r.press(&[3], 20);
    assert_eq!(r.press(&[2], 20), 20.0, "and down");
    assert_eq!(r.press(&[4], 20), -100.0);
    assert_eq!(r.press(&[2], 20), -100.0, "the end");
}

#[test]
fn a_short_press_and_a_long_one_each_their_place() {
    let two = set(21.5, "press = \"short\"") + &set(0.0, "press = \"long\"");
    let mut r = Rig::new(profile(&two, ""));
    assert_eq!(r.press(&[3], 100), 21.5);
    let long = TimeOf::LongPress.built_in().as_millis() as u64;
    // While still held, once the press is a long one.
    let held = r.hold(&[3], long + 50);
    assert_eq!(held.axes[&vaxis(1, Axis::X)], 0.0);
    assert_eq!(r.at(), 0.0, "its release does nothing more");
}

/// The cycle counts its presses, wherever the knob was turned since.
#[test]
fn a_cycles_rows_set_it_in_turn() {
    let mut r = Rig::new(profile(PRESETS, ""));
    assert_eq!(r.press(&[3], 50), 21.0);
    assert_eq!(r.press(&[1], 20), 22.0);
    assert_eq!(r.press(&[3], 50), -15.0);
    assert_eq!(r.press(&[3], 50), 0.0);
    assert_eq!(r.press(&[3], 50), 21.0);
    // A hold is the cycle's: nothing set, row 1 again.
    assert_eq!(r.press(&[3], 700), 21.0);
    r.press(&[1], 20);
    assert_eq!(r.press(&[3], 50), 21.0);
}

/// A long press takes the hold, the cycle stays where it was (O19).
#[test]
fn a_long_press_beside_a_cycle_sets_it_and_leaves_the_cycle() {
    let both = PRESETS.to_string() + &set(0.0, "press = \"long\"");
    let mut r = Rig::new(profile(&both, ""));
    assert_eq!(r.press(&[3], 50), 21.0);
    assert_eq!(r.press(&[3], 700), 0.0);
    assert_eq!(r.press(&[3], 50), -15.0);
}

/// Two quick presses: both rows, none waits for a click to end, one that sends a button beside them.
#[test]
fn a_row_that_sets_an_axis_never_waits() {
    let rows = "[[stack.action]]\nrows = [\n{ steps = [{ vjoy = 1, button = 7 }] },\n\
         { steps = [{ set_axis = { stepped_axis = \"sa2\", to = 50 } }] },\n]\n";
    let mut r = Rig::new(profile(rows, ""));
    r.hold(&[3], 10);
    let out = r.hold(&[], 10);
    assert!(out.buttons[&vbutton(1, 7)], "row 1's click");
    r.hold(&[3], 10);
    let out = r.hold(&[], 10);
    assert_eq!(out.axes[&vaxis(1, Axis::X)], 0.5);
    assert!(out.buttons[&vbutton(1, 7)], "still going");
}

/// T22: the knob's click first, then the place set; two at once, the last in the stacks' order.
#[test]
fn set_while_turned_the_place_wins() {
    let mut r = Rig::new(profile(&set(21.0, ""), &set(-30.0, "")));
    assert_eq!(r.press(&[1, 3], 20), 21.0);
    assert_eq!(r.press(&[3, 4], 20), -30.0);
}

/// T22: off in this mode, it's put there all the same, as what reads it elsewhere still does.
#[test]
fn set_in_a_mode_where_the_knob_is_off() {
    let mut r = Rig::new(profile(&set(21.0, ""), ""));
    r.hold(&[5], 20);
    r.hold(&[3, 5], 20);
    // Back in charge, the output eases to it (C2).
    r.hold(&[], 1000);
    assert_eq!(r.at(), 21.0);
}

/// T22: its device gone, it's back in the middle and a button elsewhere doesn't move it; only briefly away, it does.
#[test]
fn its_device_gone_it_stays_in_the_middle() {
    let mut p = profile(&set(21.0, ""), "");
    let click = p.stacks.last_mut().unwrap();
    click.input = input(2, Control::Button(3));
    // Where it is, whether shown or not.
    let run = |away: Duration| {
        let mut e = Evaluator::default();
        let other = |on| (input(2, Control::Button(3)), InputValue::Button(on));
        let mut inputs = down(&[]);
        inputs.extend([other(false)]);
        e.step(&p, &inputs, ms(0));
        e.step(&p, &InputState::from([other(false)]), ms(10));
        e.step(&p, &InputState::from([other(false)]), ms(10) + away);
        e.step(&p, &InputState::from([other(true)]), ms(20) + away);
        e.stepped[0].value()
    };
    assert_eq!(run(ms(100)), 0.21, "a short dropout");
    assert_eq!(run(GRACE + ms(100)), 0.0, "gone");
}

/// X8: held at Switch on, no press. T21: no axis, nothing.
#[test]
fn nothing_at_a_start_nor_without_an_axis() {
    let p = profile(&set(21.0, ""), "[[stack.action]]\nset_axis = { to = 50 }\n");
    let mut e = Evaluator::default();
    e.step(&p, &down(&[3]), ms(0));
    e.step(&p, &down(&[3]), ms(10));
    assert_eq!(e.next_change(ms(10)), None);
    let mut r = Rig { p, e, now: 20 };
    assert_eq!(r.at(), 0.0);
    assert_eq!(r.press(&[4], 20), 0.0);
}

/// A press that changes nothing asks for no step more; one that does is never skipped.
#[test]
fn it_wakes_the_engine_only_when_it_moved() {
    let p = profile(&set(21.0, ""), "");
    let (mut e, mut gate) = (Evaluator::default(), StepGate::default());
    let mut at = |buttons: &[u16], t: u64| {
        let stepped = gate.step(&mut e, &p, &mut down(buttons), ms(t), true);
        let x = gate.parts().unwrap().1.axes[&vaxis(1, Axis::X)];
        (stepped, x, e.next_change(ms(t)))
    };
    at(&[], 0);
    assert_eq!(at(&[3], 10), (true, 0.0, Some(ms(10))), "once more, now");
    assert_eq!(at(&[3], 10), (true, 0.21, None));
    assert_eq!(at(&[3], 20), (false, 0.21, None));
    at(&[], 30);
    assert_eq!(at(&[3], 40), (true, 0.21, None), "there already");
}

/// Another axis deleted renumbers this one: the cycle keeps its place, and the button its axis.
#[test]
fn another_axis_deleted_while_on_keeps_the_cycles_place() {
    let text = crate::config::write_profile(&profile(PRESETS, ""));
    let first = format!(
        "[[stepped_axis]]\nid = \"sa7\"\nname = \"Other\"\nup = {{ device = \"{DEV}\", button = 8 }}\n\
         down = {{ device = \"{DEV}\", button = 9 }}\nclicks = 20\n\n[[stepped_axis]]"
    );
    let old = crate::config::parse_profile(&text.replacen("[[stepped_axis]]", &first, 1)).unwrap();
    let mut new = old.clone();
    new.delete_stepped(0).unwrap();
    let mut r = Rig::new(old.clone());
    assert_eq!(r.press(&[3], 50), 21.0);
    r.e.edit_profile(&old, &new);
    r.p = new;
    assert_eq!(r.at(), 21.0);
    assert_eq!(r.press(&[3], 50), -15.0);
}

/// The profile's game isn't in front: nothing goes out to another app, so a cycle's row that sets one still plays, as the action
/// does (O19); one that presses a button waits for the game, the cycle staying on it.
#[test]
fn a_cycle_sets_it_while_the_game_is_away() {
    let mut r = Rig::new(profile(PRESETS, &set(50.0, "")));
    r.e.set_away(true);
    assert_eq!(r.press(&[3], 50), 21.0);
    assert_eq!(r.press(&[1], 20), 22.0, "the knob goes on from there");
    assert_eq!(r.press(&[3], 50), -15.0);
    assert_eq!(r.press(&[4], 20), 50.0, "the action");
    // A hold: row 1 again.
    assert_eq!(r.press(&[3], 700), 50.0);
    assert_eq!(r.press(&[3], 50), 21.0);

    let rows = "[[stack.action]]\nrows = [\n\
         { steps = [{ set_axis = { stepped_axis = \"sa2\", to = 50 } }] },\n{ steps = [{ vjoy = 1, button = 7 }] },\n]\n";
    let mut r = Rig::new(profile(rows, ""));
    r.e.set_away(true);
    assert_eq!(r.press(&[3], 50), 50.0);
    for _ in 0..2 {
        r.hold(&[3], 10);
        let out = r.hold(&[], 10);
        assert!(!out.buttons[&vbutton(1, 7)], "waits for the game");
    }
    r.e.set_away(false);
    r.hold(&[3], 10);
    let out = r.hold(&[], 10);
    assert!(out.buttons[&vbutton(1, 7)], "still its turn");
}
