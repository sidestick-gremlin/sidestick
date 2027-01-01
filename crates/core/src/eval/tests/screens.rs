//! What the screens show (DESIGN.md "The Screen action"): which action, in what colors, and its number.

use super::*;
use crate::led::{Color, DeviceLed, KeyPart, LedState};
use crate::screen::{
    DeviceScreen, Face, Scale, ScreenId, ScreenShow, Side, Third, Turned, ValueLook,
};

const STICK: &str = "00000000-0000-0000-0000-000000000001";
const DECK: &str = "00000000-0000-0000-0000-000000000002";
const WHITE: Color = Color::rgb(255, 255, 255);
const BLUE: Color = Color::rgb(0, 0, 170);

fn stack(from: &str, mode: &str, actions: &[&str]) -> String {
    let mut t = format!("\n[[stack]]\nfrom = {{ {from} }}\n{mode}\n");
    for a in actions {
        t += &format!("[[stack.action]]\n{a}\n");
    }
    t
}

fn profile(rest: &str) -> Profile {
    let text = format!("format = 1\n\n[profile]\nname = \"S\"\n{rest}");
    let p = crate::config::parse_profile(&text).unwrap_or_else(|e| panic!("{e}\n{text}"));
    assert!(p.validate().is_empty(), "{:?}", p.validate());
    let again = crate::config::parse_profile(&crate::config::write_profile(&p)).unwrap();
    assert_eq!(again, p, "written back as it was");
    p
}

fn deck(n: u16) -> String {
    format!("device = \"{DECK}\", button = {n}")
}

fn stick(control: &str) -> String {
    format!("device = \"{STICK}\", {control}")
}

/// A Screen action's line, on the deck's key `n`.
fn on(n: u16, rest: &str) -> String {
    format!("screen = {{ on = {{ {} }}, {rest} }}", deck(n))
}

fn key(n: u16) -> DeviceScreen {
    DeviceScreen {
        device: DeviceId(DECK.parse().unwrap()),
        screen: ScreenId::Button(n),
    }
}

fn input(device: &str, control: Control) -> InputRef {
    InputRef {
        device: DeviceId(device.parse().unwrap()),
        control,
    }
}

const RZ: Control = Control::Axis(Axis::Rz);

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// Both devices there: the stick's Rz, its button 1 and the deck's keys 9 to 20, those in `down` pressed.
fn there(rz: f64, down: &[Control]) -> InputState {
    let button = |d: &str, c: Control| (input(d, c), InputValue::Button(down.contains(&c)));
    let mut all: InputState = (9..=20).map(|n| button(DECK, Control::Button(n))).collect();
    all.extend([button(STICK, Control::Button(1))]);
    all.insert(input(STICK, RZ), InputValue::Axis(rz));
    all
}

/// "Trim off", "—", "-12 %"…: what the key shows; None: its number.
fn said(out: &Outputs, n: u16) -> Option<String> {
    let show = out.screens[&key(n)].as_ref()?;
    Some(match &show.face {
        Face::Text(t) => t.to_string(),
        Face::Icon { icon, name } => format!("({icon}) {name}"),
        Face::Picture { picture, name } => format!("[{}] {name}", picture.words()),
        Face::Value {
            name,
            unit,
            number,
            decimals,
            ..
        } => {
            let number = number.map_or("—".into(), |n| {
                let sign = if n < 0 { "-" } else { "" };
                format!("{sign}{}", crate::screen::digits(n, *decimals))
            });
            format!("{name}|{number}|{unit}")
        }
    })
}

fn shown(out: &Outputs, n: u16) -> &ScreenShow {
    out.screens[&key(n)].as_ref().expect("something shows")
}

const TRIM: &str = "\n[[mode]]\nid = \"m1\"\nname = \"Trim\"\n";

/// The design's example: key 12 switches mode Trim, "Trim off" on it; the stick's Rz has its curve in the mode and its value on
/// that key, its light blue.
fn trim() -> Profile {
    profile(
        &(TRIM.to_string()
            + &stack(
                &deck(12),
                "",
                &[
                    &on(12, "text = \"Trim\\noff\""),
                    "switch = { toggle = \"m1\" }",
                ],
            )
            + &stack(
                &stick("axis = \"rz\""),
                "mode = \"m1\"",
                &[
                    "to = { vjoy = 1, axis = \"rz\" }",
                    &on(
                        12,
                        &format!(
                            "value = \"output\", name = \"Trim\", leds = [{}]",
                            lit("blue")
                        ),
                    ),
                ],
            )),
    )
}

/// A line of a Screen's light on its own key.
fn lit(color: &str) -> String {
    format!("{{ targets = [{{ this_key = true }}], color = \"{color}\" }}")
}

/// Key `n`'s light. None: nothing sets it.
fn light(out: &Outputs, n: u16) -> Option<LedState> {
    out.leds[&key(n).light().unwrap()].clone()
}

fn solid(color: &str) -> Option<LedState> {
    Some(LedState::Solid(color.parse().unwrap()))
}

#[test]
fn a_trim_takes_its_keys_words_and_light_while_its_mode_is_on() {
    let p = trim();
    assert!(p.screen_clashes().is_empty(), "one per key and mode");
    let mut e = Evaluator::default();
    let k12 = Control::Button(12);
    let out = e.step(&p, &there(0.4, &[]), ms(0));
    assert_eq!(said(&out, 12).unwrap(), "Trim\noff");
    assert_eq!(light(&out, 12), None, "what's under");
    e.step(&p, &there(0.4, &[k12]), ms(10));
    e.step(&p, &there(0.4, &[]), ms(20));
    // The output eases in: the number follows what the game gets, not the hand.
    let easing = e.step(&p, &there(0.4, &[]), ms(100));
    let game = easing.axes.values().next().copied().unwrap();
    assert!(game > 0.05 && game < 0.35, "{game}");
    let want = format!("Trim|{}|%", (game * 100.0).round());
    assert_eq!(said(&easing, 12).unwrap(), want);
    let out = e.step(&p, &there(0.4, &[]), ms(500));
    assert_eq!(said(&out, 12).unwrap(), "Trim|40|%");
    assert_eq!(light(&out, 12), solid("blue"));
    let Face::Value { widest, .. } = shown(&out, 12).face else {
        panic!("a value")
    };
    assert_eq!(widest, (-100, 100), "the minus keeps its place");
    // Pressed again: off.
    e.step(&p, &there(0.4, &[k12]), ms(510));
    let out = e.step(&p, &there(0.4, &[]), ms(520));
    assert_eq!(said(&out, 12).unwrap(), "Trim\noff");
    assert_eq!(light(&out, 12), None);
}

/// Each press shows the other text and plays its light: one state for both. Held at the start, it isn't a press.
#[test]
fn each_press_turns_the_text_and_its_light() {
    let lights = format!(
        "text = \"Lights\\noff\", again = {{ text = \"Lights\\non\", leds = [{}] }}",
        lit("green")
    );
    let p = profile(&stack(&deck(9), "", &[&on(9, &lights)]));
    let mut e = Evaluator::default();
    let mut at = |t: u64, down: bool| {
        let down = if down { &[Control::Button(9)][..] } else { &[] };
        let out = e.step(&p, &there(0.0, down), ms(t));
        (said(&out, 9).unwrap().replace('\n', " "), light(&out, 9))
    };
    let (off, lit) = (
        ("Lights off".to_string(), None),
        ("Lights on".to_string(), solid("green")),
    );
    assert_eq!(at(0, true), off, "held at the start");
    assert_eq!(at(10, false), off);
    assert_eq!(at(20, true), lit, "on the press");
    assert_eq!(at(30, false), lit, "let go");
    assert_eq!(at(40, true), off);
    assert_eq!(at(50, false), off);
}

/// An empty second text says the same: only the light changes. A hat turns it too, once a push.
#[test]
fn an_empty_second_text_changes_only_the_light() {
    let gear = format!(
        "text = \"Gear\", again = {{ text = \"\", leds = [{}] }}",
        lit("red")
    );
    let p = profile(&stack(&stick("hat = 1"), "", &[&on(9, &gear)]));
    let mut e = Evaluator::default();
    let mut at = |t: u64, way: HatValue| {
        let mut s = there(0.0, &[]);
        s.insert(input(STICK, Control::Hat(1)), InputValue::Hat(way));
        let out = e.step(&p, &s, ms(t));
        assert_eq!(said(&out, 9).as_deref(), Some("Gear"));
        light(&out, 9)
    };
    let (up, right) = (HatValue::Direction(0), HatValue::Direction(9000));
    assert_eq!(at(0, HatValue::Centered), None);
    assert_eq!(at(10, up), solid("red"));
    assert_eq!(at(20, right), solid("red"), "rolled over: the same push");
    assert_eq!(at(30, HatValue::Centered), solid("red"));
    assert_eq!(at(40, right), None);
}

/// On a zone the second text is there while the axis is in it; on at the start, its light is at its list's end, no blink first. In
/// again later, the list plays.
#[test]
fn on_a_zone_the_second_text_follows_it() {
    let zone = "zone = { id = \"z1\", name = \"Top\", in = [80, 100] }";
    let blink = "{ targets = [{ this_key = true }], color = \"red\", blink_ms = 400 }";
    let gear = format!(
        "text = \"Up\", leds = [{}], again = {{ text = \"Down\", leds = [{blink}, {{ wait_ms = 1000 }}, {}] }}",
        lit("yellow"),
        lit("green")
    );
    let p = profile(
        &(stack(&stick("axis = \"rz\""), "", &[zone])
            + &stack("zone = \"z1\"", "", &[&on(9, &gear)])),
    );
    let mut e = Evaluator::default();
    let out = e.step(&p, &there(1.0, &[]), ms(0));
    let all = |out: &Outputs| (said(out, 9).unwrap(), light(out, 9));
    assert_eq!(all(&out), ("Down".into(), solid("green")));
    let out = e.step(&p, &there(0.0, &[]), ms(100));
    assert_eq!(all(&out), ("Up".into(), solid("yellow")));
    let out = e.step(&p, &there(1.0, &[]), ms(200));
    let (text, show) = all(&out);
    assert_eq!(text, "Down");
    assert!(
        matches!(show, Some(LedState::Sequence(ref s)) if s.steps.len() == 2),
        "the blink, then green: {show:?}"
    );
    assert_eq!(out.led_start(key(9).light().unwrap()), Some(ms(200)));
}

/// The first text's light covers a mode's color and gives way to any press; the second's is a pressed one, and a game's beats a
/// press (G7).
#[test]
fn its_light_ranks_as_an_led_actions() {
    let button = |color: &str| {
        stack(
            &stick("button = 1"),
            "",
            &[&format!(
                "to = {{ device = \"{DECK}\", led = \"key:9\", color = \"{color}\" }}"
            )],
        )
    };
    let painted =
        format!("leds = [{{ device = \"{DECK}\", led = \"key:9\", color = \"white\" }}]\n");
    let one = format!("text = \"Gear\", leds = [{}]", lit("yellow"));
    let p = profile(&(painted + &stack(&deck(9), "", &[&on(9, &one)]) + &button("blue")));
    let b1 = [Control::Button(1)];
    assert_eq!(light(&evaluate(&p, &there(0.0, &[])), 9), solid("yellow"));
    assert_eq!(light(&evaluate(&p, &there(0.0, &b1)), 9), solid("blue"));
    // A game's state, on: over the press. Off: its first text's light, under it.
    let two = format!(
        "{one}, again = {{ text = \"Down\", leds = [{}] }}",
        lit("green")
    );
    let p = profile(
        &("\n[[game]]\nname = \"fake\"\n".to_string()
            + &stack(
                "game = \"fake\", state = \"gear\", is = \"down\"",
                "",
                &[&on(9, &two)],
            )
            + &button("blue")),
    );
    let gear = p.stacks[0].input;
    let shows = |down: bool| {
        let mut s = there(0.0, &b1);
        s.insert(gear, InputValue::Button(down));
        let out = evaluate(&p, &s);
        (said(&out, 9).unwrap(), light(&out, 9))
    };
    assert_eq!(shows(true), ("Down".into(), solid("green")));
    assert_eq!(shows(false), ("Gear".into(), solid("blue")));
}

/// Only the one that shows is lit: the one it hides sets no LED, another device's included.
#[test]
fn a_hidden_screens_light_is_out() {
    let round =
        format!("{{ targets = [{{ device = \"{DECK}\", led = \"round:1\" }}], color = \"red\" }}");
    let under = stack(
        &deck(9),
        "",
        &[&on(9, &format!("text = \"Under\", leds = [{round}]"))],
    );
    let over = stack(
        &stick("button = 1"),
        "mode = \"m1\"",
        &[&on(9, "text = \"Over\"")],
    );
    let switch = stack(&deck(20), "", &["switch = { temporary = \"m1\" }"]);
    let p = profile(&(TRIM.to_string() + &under + &over + &switch));
    let led = DeviceLed {
        led: "round:1".parse().unwrap(),
        ..key(9).light().unwrap()
    };
    let mut e = Evaluator::default();
    let out = e.step(&p, &there(0.0, &[]), ms(0));
    assert_eq!(
        (said(&out, 9).as_deref(), &out.leds[&led]),
        (Some("Under"), &solid("red"))
    );
    e.step(&p, &there(0.0, &[Control::Button(20)]), ms(10));
    let out = e.step(&p, &there(0.0, &[Control::Button(20)]), ms(20));
    assert_eq!(
        (said(&out, 9).as_deref(), &out.leds[&led]),
        (Some("Over"), &None)
    );
}

#[test]
fn a_short_dropout_keeps_what_it_showed_and_a_long_one_says_so() {
    let axis = [on(9, "value = \"input\", name = \"Rz\"")];
    let twice = format!(
        "text = \"Up\", again = {{ text = \"Down\", leds = [{}] }}",
        lit("red")
    );
    let button = [on(10, &twice)];
    let always = [on(11, "text = \"There\"")];
    let p = profile(
        &(stack(&stick("axis = \"rz\""), "", &[&axis[0]])
            + &stack(&stick("button = 1"), "", &[&button[0], &always[0]])),
    );
    let mut e = Evaluator::default();
    let gone: InputState = (there(0.0, &[]).into_iter())
        .filter(|(i, _)| i.device == input(DECK, RZ).device)
        .collect();
    let b1 = Control::Button(1);
    let all = |out: &Outputs| [9, 10, 11].map(|n| said(out, n));
    let some = |t: &str| Some(t.to_string());
    e.step(&p, &there(0.3, &[]), ms(0));
    let before = all(&e.step(&p, &there(0.3, &[b1]), ms(10)));
    assert_eq!(before, [some("Rz|30|%"), some("Down"), some("There")]);
    for t in [100, 300] {
        let out = e.step(&p, &gone, ms(t));
        assert_eq!(
            (all(&out), light(&out, 10)),
            (before.clone(), solid("red")),
            "briefly away"
        );
    }
    let long = all(&e.step(&p, &gone, ms(100) + GRACE + ms(100)));
    assert_eq!(long, [some("Rz|—|%"), some("Up"), some("There")], "gone");
    // Back: no press made by the cable.
    let back = all(&e.step(&p, &there(0.5, &[b1]), ms(60_000)));
    assert_eq!(back, [some("Rz|50|%"), some("Up"), some("There")]);
}

/// Pressed or not; with its stack's condition; a mode with its own stack for the input doesn't show the one under it.
#[test]
fn it_comes_and_goes_with_its_stack() {
    let p = profile(
        &(TRIM.to_string()
            + &stack(
                &deck(9),
                &format!("when = [{{ {} }}]", stick("button = 1")),
                &[&on(9, "text = \"Fire\"")],
            )
            + &stack(&deck(10), "", &[&on(10, "text = \"Flaps\"")])
            + &stack(
                &deck(10),
                "mode = \"m1\"",
                &["to = { vjoy = 1, button = 1 }"],
            )
            + &stack(&deck(20), "", &["switch = { temporary = \"m1\" }"])),
    );
    let mut e = Evaluator::default();
    let out = e.step(&p, &there(0.0, &[]), ms(0));
    assert_eq!(
        (said(&out, 9), said(&out, 10)),
        (None, Some("Flaps".into()))
    );
    let out = e.step(&p, &there(0.0, &[Control::Button(1)]), ms(10));
    assert_eq!(said(&out, 9).as_deref(), Some("Fire"));
    let out = e.step(&p, &there(0.0, &[]), ms(20));
    assert_eq!(said(&out, 9), None, "let go");
    e.step(&p, &there(0.0, &[Control::Button(20)]), ms(30));
    let out = e.step(&p, &there(0.0, &[Control::Button(20)]), ms(40));
    assert_eq!(
        said(&out, 10),
        None,
        "the mode's own stack shows nothing: the number"
    );
}

/// The top mode's that has one running, whichever input it's on; two in one mode, the last in the profile (G27).
#[test]
fn the_top_modes_one_shows() {
    let speed = stack(&stick("axis = \"rz\""), "", &[&on(12, "text = \"Speed\"")]);
    let own = stack(&deck(12), "", &[&on(12, "text = \"Key\"")]);
    let shows = |rest: &str| {
        let p = profile(rest);
        let clashes = p.screen_clashes().len();
        (said(&evaluate(&p, &there(0.0, &[])), 12).unwrap(), clashes)
    };
    assert_eq!(shows(&format!("{own}{speed}")), ("Speed".into(), 1));
    assert_eq!(shows(&format!("{speed}{own}")), ("Key".into(), 1));
    let start = "start_mode = \"m1\"\n";
    let of_mode = stack(
        &stick("button = 1"),
        "mode = \"m1\"",
        &[&on(12, "text = \"Mode\"")],
    );
    for rest in [format!("{of_mode}{own}"), format!("{own}{of_mode}")] {
        assert_eq!(shows(&format!("{start}{TRIM}{rest}")), ("Mode".into(), 0));
    }
    // Empty: its number.
    let empty = stack(&deck(12), "", &[&on(12, "text = \" \"")]);
    assert_eq!(shows(&empty), ("12".into(), 0));
}

/// On a strip: with its seconds, on black, nothing of the strip's own axis under it; an empty text leaves the bar.
#[test]
fn a_strips_part_has_its_seconds_and_no_base() {
    let part = DeviceScreen {
        screen: ScreenId::Strip(Side::Left, Third::Middle),
        ..key(9)
    };
    let on_part = |rest: &str| {
        format!(
            "screen = {{ on = {{ device = \"{DECK}\", strip = \"left\", part = \"middle\" }}, {rest} }}"
        )
    };
    let value = stack(
        &stick("axis = \"rz\""),
        "",
        &[&on_part("value = \"output\", stays_ms = 5000")],
    );
    let shows = |rest: &str, down: &[Control]| {
        evaluate(&profile(rest), &there(0.4, down)).screens[&part].clone()
    };
    let show = shows(&value, &[]).unwrap();
    assert!(matches!(
        show.face,
        Face::Value {
            number: Some(40),
            ..
        }
    ));
    assert_eq!(show.colors(None), (WHITE, Color::OFF));
    assert_eq!(show.stays, Some(ms(5000)));
    // Empty: the bar.
    let empty = stack(&stick("button = 1"), "", &[&on_part("text = \" \"")]);
    assert_eq!(shows(&empty, &[]), None);
    // Its own color behind its words.
    let blue = stack(
        &stick("axis = \"rz\""),
        "",
        &[&on_part("value = \"output\", background = \"medium blue\"")],
    );
    assert_eq!(shows(&blue, &[]).unwrap().colors(None), (WHITE, BLUE));
    // Two in one mode: one hides the other.
    let other = stack(&deck(9), "", &[&on_part("text = \"Key\"")]);
    let clashes = profile(&format!("{value}{other}")).screen_clashes();
    assert_eq!((clashes.len(), clashes[0].screen), (1, part));
    // A key's has none.
    let keys = profile(&stack(&deck(9), "", &[&on(9, "text = \"a\"")]));
    assert_eq!(shown(&evaluate(&keys, &there(0.0, &[])), 9).stays, None);
}

/// What the game gets: the last live output of its own stack; none live, the last one, at its rest; none at all, where it is.
#[test]
fn a_value_is_its_own_stacks_output() {
    let shows = |actions: &[&str], rz: f64| {
        let p = profile(&(TRIM.to_string() + &stack(&stick("axis = \"rz\""), "", actions)));
        said(&evaluate(&p, &there(rz, &[])), 9).unwrap()
    };
    let screen = on(9, "value = \"output\"");
    let to = |axis: &str, rest: &str| format!("to = {{ vjoy = 1, axis = \"{axis}\" }}\n{rest}");
    let off = format!("when = [{{ {} }}]", stick("button = 1"));
    assert_eq!(shows(&[&screen], 0.4), "|40|%", "no output: where it is");
    assert_eq!(shows(&[&screen, &to("x", "invert = true")], 0.4), "|-40|%");
    let raw = on(9, "value = \"input\"");
    assert_eq!(shows(&[&raw, &to("x", "invert = true")], 0.4), "|40|%");
    let (x, y) = (to("x", "invert = true"), to("y", ""));
    assert_eq!(shows(&[&screen, &x, &y], 0.4), "|40|%", "several: the last");
    let y_off = to("y", &off);
    assert_eq!(
        shows(&[&screen, &x, &y_off], 0.4),
        "|-40|%",
        "the last live"
    );
    assert_eq!(
        shows(&[&screen, &to("x", &off)], 0.4),
        "|0|%",
        "none live: at its rest"
    );
    let lever = to("x", "range = \"one-sided\"");
    assert_eq!(shows(&[&screen, &lever], -1.0), "|0|%", "one-sided: from 0");
    assert_eq!(shows(&[&screen, &lever], 1.0), "|100|%");
}

/// A game's number in its unit, sized for the widest it read; quiet, a dash.
#[test]
fn a_games_number_shows_in_its_unit() {
    let mut p = profile(
        &("\n[[game]]\nname = \"fake\"\n".to_string()
            + &stack(
                "game = \"fake\", number = \"airspeed\"",
                "",
                &[&on(10, "value = \"output\", name = \"IAS\", decimals = 1")],
            )),
    );
    let game = &mut p.games[0];
    let speed = game.number("airspeed");
    game.numbers[0].unit = Some("knots".into());
    game.numbers[0].shown = Some("knot".into());
    game.numbers[0].shown_many = Some("knots".into());
    let mut e = Evaluator::default();
    let mut at = |v: Option<f64>, t: u64| {
        let mut state = there(0.0, &[]);
        let alive = InputRef {
            control: crate::game::ALIVE,
            ..speed
        };
        state.insert(alive, InputValue::Axis(0.0));
        state.extend(v.map(|v| (speed, InputValue::Number(v))));
        let out = e.step(&p, &state, ms(t));
        let Face::Value { widest, .. } = shown(&out, 10).face else {
            panic!("a value")
        };
        (said(&out, 10).unwrap(), widest)
    };
    assert_eq!(at(Some(142.34), 0), ("IAS|142.3|knots".into(), (0, 1423)));
    assert_eq!(
        at(Some(1.0), 10),
        ("IAS|1.0|knot".into(), (0, 1423)),
        "it keeps its size"
    );
    assert_eq!(at(Some(-3.0), 20).1, (-30, 1423), "and the minus its place");
    assert_eq!(at(None, 30).0, "IAS|—|knots");
}

/// The number drawn doesn't tremble; the outputs are equal, so nothing is redrawn.
#[test]
fn a_trembling_axis_redraws_nothing() {
    let p = profile(&stack(
        &stick("axis = \"rz\""),
        "",
        &[&on(9, "value = \"input\"")],
    ));
    let mut e = Evaluator::default();
    let first = e.step(&p, &there(0.125, &[]), ms(0)).screens;
    for i in 1..200 {
        let rz = if i % 2 == 0 { 0.123 } else { 0.128 };
        let now = e.step(&p, &there(rz, &[]), ms(i)).screens;
        assert_eq!(now, first, "step {i}");
    }
}

/// A live edit keeps the number drawn; the last Screen action taken away under a running engine is no trouble (On).
#[test]
fn a_live_edit_keeps_the_number_and_may_take_the_last_one() {
    let with = |rest: &str| {
        let screens: Vec<String> = match rest {
            "" => Vec::new(),
            r => vec![on(9, r)],
        };
        let mut actions = vec!["to = { vjoy = 1, axis = \"rz\" }"];
        actions.extend(screens.iter().map(String::as_str));
        profile(&stack(&stick("axis = \"rz\""), "", &actions))
    };
    let (a, b, none) = (
        with("value = \"input\""),
        with(&format!(
            "value = \"input\", name = \"Rz\", leds = [{}]",
            lit("red")
        )),
        with(""),
    );
    let mut e = Evaluator::default();
    e.step(&a, &there(0.12, &[]), ms(0));
    e.edit_profile(&a, &b);
    let out = e.step(&b, &there(0.1285, &[]), ms(10));
    assert_eq!(said(&out, 9).unwrap(), "Rz|12|%", "13 when read afresh");
    e.edit_profile(&b, &none);
    assert!(e.step(&none, &there(0.5, &[]), ms(20)).screens.is_empty());
    e.edit_profile(&none, &a);
    let out = e.step(&a, &there(0.5, &[]), ms(30));
    assert_eq!(said(&out, 9).unwrap(), "|50|%");
}

/// Out isn't offline: an "Always" text on a zone goes when the zone does (its gate closed, Z9; a
/// mode with its own stack for the axis, Z6), not with its axis's cable.
#[test]
fn an_always_text_on_a_zone_lasts_as_long_as_the_zone_is_there() {
    let rz = stick("axis = \"rz\"");
    let gate = format!("when = [{{ {} }}]", stick("button = 1"));
    let zone = "zone = { id = \"z1\", name = \"Top\", in = [80, 100] }";
    let text = on(12, "text = \"Top\"");
    let trim = "mode = \"m2\"";
    let modes = "[[mode]]\nid = \"m2\"\nname = \"Trim\"\n";
    let switch = stack(&deck(9), "", &["switch = { temporary = \"m2\" }"]);
    let held = [Control::Button(1)];
    // Its axis's stack has the gate: closed, the text goes, whatever the axis says.
    let p = profile(
        &(stack(&rz, &gate, &[zone]) + &stack("zone = \"z1\"", "", std::slice::from_ref(&&*text))),
    );
    let mut e = Evaluator::default();
    let mut step = |inputs: &InputState, at| said(&e.step(&p, inputs, ms(at)), 12);
    assert_eq!(
        step(&there(0.0, &held), 0).as_deref(),
        Some("Top"),
        "not in it"
    );
    assert_eq!(
        step(&there(1.0, &held), 10).as_deref(),
        Some("Top"),
        "in it"
    );
    assert_eq!(step(&there(1.0, &[]), 20), None, "its gate closed");
    // The axis gone for good, its gate still open: missing, not out.
    let mut away = there(0.0, &held);
    away.remove(&input(STICK, RZ));
    assert_eq!(step(&away, 30).as_deref(), Some("Top"));
    assert_eq!(step(&away, 60_000).as_deref(), Some("Top"));
    // Trim has its own stack for the axis, without the zone.
    let own = stack(&rz, trim, &["to = { vjoy = 1, axis = \"rz\" }"]);
    let p = profile(
        &(modes.to_string()
            + &stack(&rz, "", &[zone])
            + &stack("zone = \"z1\"", "", std::slice::from_ref(&&*text))
            + &own
            + &switch),
    );
    let mut e = Evaluator::default();
    let mut step = |down: &[Control], at| said(&e.step(&p, &there(0.0, down), ms(at)), 12);
    assert_eq!(step(&[], 0).as_deref(), Some("Top"));
    step(&[Control::Button(9)], 10);
    assert_eq!(step(&[Control::Button(9)], 20), None, "not in Trim");
    step(&[], 30);
    assert_eq!(step(&[], 40).as_deref(), Some("Top"));
}

/// 0.9.2's "While held" on a zone or a game's state (`config/profile/old_screen.rs`, this test goes with it): there while that's on, else
/// the key's number or the strip's bar, as it was.
#[test]
fn an_old_while_held_text_follows_its_zone_or_state() {
    let zone = stack(
        &stick("axis = \"rz\""),
        "",
        &["zone = { id = \"z1\", name = \"Top\", in = [80, 100] }"],
    );
    let old = "text = \"Gear up\", background = \"red\", held = true";
    let p = profile(&(zone.clone() + &stack("zone = \"z1\"", "", &[&on(12, old)])));
    let mut e = Evaluator::default();
    let mut at = |rz: f64, t: u64| {
        let out = e.step(&p, &there(rz, &[]), ms(t));
        (said(&out, 12).unwrap(), light(&out, 12))
    };
    assert_eq!(at(0.0, 0), ("12".into(), None));
    assert_eq!(at(1.0, 100), ("Gear up".into(), solid("red")));
    assert_eq!(at(0.0, 200), ("12".into(), None));

    let part = DeviceScreen {
        screen: ScreenId::Strip(Side::Left, Third::Top),
        ..key(9)
    };
    let strip = format!(
        "screen = {{ on = {{ device = \"{DECK}\", strip = \"left\", part = \"top\" }}, {old} }}"
    );
    let p = profile(&(zone + &stack("zone = \"z1\"", "", &[&strip])));
    let shows = |rz: f64| evaluate(&p, &there(rz, &[])).screens[&part].clone();
    assert_eq!(shows(0.0), None);
    let show = shows(1.0).unwrap();
    assert_eq!(show.face, Face::Text("Gear up".into()));
    assert_eq!(show.background, Some("red".parse().unwrap()));

    let mut p = profile(
        &("\n[[game]]\nname = \"fake\"\n".to_string()
            + &stack(
                "game = \"fake\", state = \"gear\", is = \"up\"",
                "",
                &[&on(12, old)],
            )),
    );
    let gear = p.games[0].state("gear", "up");
    let mut e = Evaluator::default();
    let mut at = |up: bool, t: u64| {
        let mut state = there(0.0, &[]);
        let alive = InputRef {
            control: crate::game::ALIVE,
            ..gear
        };
        state.extend([
            (alive, InputValue::Axis(0.0)),
            (gear, InputValue::Button(up)),
        ]);
        said(&e.step(&p, &state, ms(t)), 12).unwrap()
    };
    assert_eq!(at(false, 0), "12");
    assert_eq!(at(true, 100), "Gear up");
    assert_eq!(at(false, 200), "12");
}

/// "This key" in an LED action or a condition's light is its input's own light: a round button's (button 8 is the 0), a touch key's. A
/// stick's button has none we know, whatever its number: nothing lights there, nothing is sent to it (G29).
#[test]
fn this_key_in_an_led_action_is_its_inputs_own_light() {
    let green = "leds = [{ targets = [{ this_key = true }], color = \"green\" }]";
    let lit = "to = { vjoy = 1, button = 1 }\n\
               when = [{ device = \"DECK\", button = 10 }]\n\
               light = [{ targets = [{ this_key = true }], color = \"red\" }]"
        .replace("DECK", DECK);
    let mut p = profile(
        &(stack(&deck(8), "", &[green])
            + &stack(&deck(9), "", &[green])
            + &stack(&deck(10), "", &[&lit])
            + &stack(&stick("button = 9"), "", &[green])),
    );
    let led = |id: &str| DeviceLed {
        device: key(9).device,
        led: id.parse().unwrap(),
    };
    let down = |p: &Profile| {
        let mut state = there(0.0, &[Control::Button(9), Control::Button(10)]);
        state.insert(input(DECK, Control::Button(8)), InputValue::Button(true));
        state.insert(input(STICK, Control::Button(9)), InputValue::Button(true));
        evaluate(p, &state).leds
    };
    assert!(down(&p).is_empty(), "devices not known yet: nothing");
    p.lit_buttons.insert(key(9).device);
    let leds = down(&p);
    assert_eq!(leds.len(), 3, "none on the stick: {leds:?}");
    assert_eq!(leds[&led("round:0")], solid("green"));
    assert_eq!(leds[&led("key:9")], solid("green"));
    assert_eq!(leds[&led("key:10")], solid("red"));
}

/// A key's background, its data and its ring are three LEDs: each its own ranks, blinks and starts.
#[test]
fn a_keys_parts_are_lit_apart() {
    let part = |n: u16, part: KeyPart| DeviceLed {
        device: key(n).device,
        led: key(n).light().unwrap().led.part(part).unwrap(),
    };
    let speed = "value = \"output\", leds = [\
         { targets = [{ this_key = true }], color = \"blue\" },\
         { targets = [{ this_key = \"data\" }], color = \"yellow\" }]";
    let press = |led: &str, show: &str| {
        format!("leds = [{{ targets = [{{ device = \"{DECK}\", led = \"{led}\" }}], {show} }}]")
    };
    let p = profile(
        &("\n[[game]]\nname = \"fake\"\n".to_string()
            + &stack(&stick("axis = \"rz\""), "", &[&on(9, speed)])
            + &stack(
                &stick("button = 1"),
                "",
                &[&press("key:9:ring", "color = \"white\"")],
            )
            + &stack(
                &deck(10),
                "",
                &[&press("key:9:data", "color = \"red\", blink = \"fast\"")],
            )
            + &stack(
                "game = \"fake\", state = \"overspeed\", is = \"on\"",
                "",
                &[&press("key:9:ring", "color = \"red\"")],
            )),
    );
    let warning = p.stacks[3].input;
    let step = |down: &[Control], on: bool| {
        let mut s = there(0.5, down);
        s.insert(warning, InputValue::Button(on));
        evaluate(&p, &s)
    };
    let looks = |out: &Outputs| KeyPart::ALL.map(|x| out.leds[&part(9, x)].clone());

    assert_eq!(
        looks(&step(&[], false)),
        [solid("blue"), solid("yellow"), None]
    );
    let pressed = step(&[Control::Button(1), Control::Button(10)], false);
    let [background, data, ring] = looks(&pressed);
    assert_eq!((background, ring), (solid("blue"), solid("white")));
    assert!(matches!(data, Some(LedState::Blink { .. })), "{data:?}");
    // Its dark half: the light under it on that part, not the background's.
    let yellow: Color = "yellow".parse().unwrap();
    assert_eq!(pressed.led_under, [(part(9, KeyPart::Data), yellow)]);
    // The game beats a press.
    let [background, data, ring] = looks(&step(&[Control::Button(1)], true));
    assert_eq!(
        [background, data, ring],
        [solid("blue"), solid("yellow"), solid("red")]
    );
    assert!(
        p.led_warnings(&Default::default())
            .iter()
            .all(|w| !w.contains("key:9:"))
    );
}

/// A mode's color on the key leaves its parts alone, and "This key"'s data on a round button lights nothing (G29).
#[test]
fn a_part_the_light_does_not_have_lights_nothing() {
    let data = "leds = [{ targets = [{ this_key = \"data\" }, { this_key = \"ring\" }], color = \"green\" }]";
    let painted =
        format!("leds = [{{ device = \"{DECK}\", led = \"key:9\", color = \"white\" }}]\n");
    let mut p = profile(&(painted + &stack(&deck(8), "", &[data]) + &stack(&deck(9), "", &[data])));
    p.lit_buttons.insert(key(9).device);
    let mut state = there(0.0, &[Control::Button(9)]);
    for n in [8, 9] {
        state.insert(input(DECK, Control::Button(n)), InputValue::Button(true));
    }
    let leds = evaluate(&p, &state).leds;
    let shown: Vec<_> = (leds.iter())
        .map(|(l, show)| (l.led.to_string(), show.clone()))
        .collect();
    let lit = [
        ("key:9", "white"),
        ("key:9:data", "green"),
        ("key:9:ring", "green"),
    ];
    assert_eq!(shown, lit.map(|(l, c)| (l.to_string(), solid(c))));
}

/// What a key's gauge goes over, and its marks.
fn gauge(out: &Outputs, n: u16) -> (ValueLook, Scale, Vec<(i64, i64)>) {
    let Face::Value {
        look, scale, marks, ..
    } = &shown(out, n).face
    else {
        panic!("a value")
    };
    (*look, *scale, marks.to_vec())
}

/// What a graph is of: where an axis is, the same in every mode; what the game gets, each mode's own. Not its words.
#[test]
fn a_value_says_what_it_is_of() {
    use crate::profile::ModeId;
    use crate::screen::Source;
    let of = |screen: &str, mode: &str| {
        let to = "to = { vjoy = 1, axis = \"rz\" }";
        let here = stack(&stick("axis = \"rz\""), mode, &[to, &on(9, screen)]);
        let switch = stack(&deck(12), "", &["switch = { toggle = \"m1\" }"]);
        let p = profile(&(TRIM.to_string() + &switch + &here));
        let mut e = Evaluator::default();
        e.step(&p, &there(0.4, &[]), ms(0));
        let pressed = [Control::Button(12)];
        let down = if mode.is_empty() { &[][..] } else { &pressed };
        e.step(&p, &there(0.4, down), ms(10));
        match &shown(&e.step(&p, &there(0.4, down), ms(20)), 9).face {
            Face::Value { source, .. } => *source,
            _ => panic!("a value"),
        }
    };
    let (rz, trim) = (input(STICK, RZ), "mode = \"m1\"");
    for (name, mode) in [("A", ""), ("B", ""), ("B", trim)] {
        let screen = format!("value = \"input\", name = \"{name}\"");
        assert_eq!(of(&screen, mode), Source::Input(rz));
    }
    let game = "value = \"output\"";
    assert_eq!(of(game, ""), Source::Made(ModeId::DEFAULT, rz, None));
    assert_eq!(of(game, trim), Source::Made(ModeId(1), rz, None));
}

/// An axis's gauge goes over all it can read, its zones a mark each where it is; on what the game gets, moved by a curve, none.
#[test]
fn an_axis_has_its_scale_and_its_zones() {
    let zone = "zone = { id = \"z1\", name = \"Low\", in = [0, 25] }";
    let shows = |screen: &str, more: &str| {
        let actions = [&on(9, screen), zone, more];
        let some = if more.is_empty() {
            &actions[..2]
        } else {
            &actions
        };
        let p = profile(&stack(&stick("axis = \"rz\""), "", some));
        gauge(&evaluate(&p, &there(0.4, &[])), 9)
    };
    let ring = "value = \"input\", look = \"ring\"";
    let centered = Scale::of((-100, 100));
    assert_eq!(
        shows(ring, ""),
        (ValueLook::Ring, centered, vec![(-100, -50)])
    );
    let left = ValueLook::Dial(Turned::Left);
    let dial = "value = \"input\", look = \"dial\", turned = \"left\"";
    assert_eq!(shows(dial, "").0, left);
    // No scale to read a mark on.
    assert_eq!(shows("value = \"input\"", "").2, []);
    assert_eq!(shows("value = \"input\", look = \"graph\"", "").2, []);
    let to = "to = { vjoy = 1, axis = \"x\" }\nrange = \"one-sided\"";
    let (_, scale, marks) = shows("value = \"output\", look = \"ring\"", to);
    assert_eq!((scale, marks), (Scale::of((0, 100)), vec![]));
    let off = zone.to_string() + "\nenabled = false";
    let p = profile(&stack(&stick("axis = \"rz\""), "", &[&on(9, ring), &off]));
    assert_eq!(gauge(&evaluate(&p, &there(0.4, &[])), 9).2, []);
}

/// A game's number: a scale that grows with what's read, the user's two ends once typed. Its zones in its unit, one open to its end.
#[test]
fn a_games_number_has_a_scale_that_grows() {
    let of = |rest: &str| {
        let screen = on(10, &format!("value = \"output\", look = \"dial\"{rest}"));
        let mut p = profile(
            &("\n[[game]]\nname = \"fake\"\n".to_string()
                + &stack(
                    "game = \"fake\", number = \"airspeed\"",
                    "",
                    &[
                        &screen,
                        "zone = { id = \"z1\", name = \"Fast\", at_least = 250, unit = \"knots\" }",
                        "zone = { id = \"z2\", name = \"Band\", at_least = 80, at_most = 120, unit = \"knots\" }",
                        "zone = { id = \"z3\", name = \"Metric\", at_least = 1, unit = \"km-h\" }",
                    ],
                )),
        );
        let speed = p.games[0].number("airspeed");
        p.games[0].numbers[0].unit = Some("knots".into());
        (p, speed)
    };
    let run = |(p, speed): &(Profile, InputRef), all: &[f64]| {
        let mut e = Evaluator::default();
        let mut scales = Vec::new();
        let mut marks = Vec::new();
        for (t, v) in (0..).zip(all) {
            let mut state = there(0.0, &[]);
            let alive = InputRef {
                control: crate::game::ALIVE,
                ..*speed
            };
            state.insert(alive, InputValue::Axis(0.0));
            state.insert(*speed, InputValue::Number(*v));
            let out = e.step(p, &state, ms(t * 10));
            let (_, scale, m) = gauge(&out, 10);
            scales.push((scale.low, scale.high, scale.known));
            marks = m;
        }
        (scales, marks)
    };
    let (scales, marks) = run(&of(""), &[60.0, 101.0, 320.0, 90.0, -5.0]);
    assert_eq!(
        scales,
        [
            (0, 100, false),
            (0, 200, false),
            (0, 500, false),
            (0, 500, false),
            (-500, 500, false)
        ]
    );
    assert_eq!(marks, [(250, i64::MAX), (80, 120)], "none in another unit");
    let typed = of(", decimals = 1, from = 40, to = 320");
    let (scales, marks) = run(&typed, &[60.0, 400.0]);
    assert_eq!(scales, [(400, 3200, true); 2], "past its end too");
    assert_eq!(marks[1], (800, 1200));
    // One end alone: nobody knows the range.
    assert_eq!(run(&of(", to = 320"), &[60.0]).0, [(0, 100, false)]);
}

/// An icon with its name, the second one while it's turned; with no name it's there all the same.
#[test]
fn an_icon_shows_with_its_name() {
    let shows = |rest: &str, down: &[Control]| {
        let screen = on(10, &format!("icon = \"landing-gear\", {rest}"));
        let p = profile(&stack(&stick("button = 1"), "", &[&screen]));
        let mut e = Evaluator::default();
        e.step(&p, &there(0.0, &[]), ms(0));
        said(&e.step(&p, &there(0.0, down), ms(10)), 10).unwrap()
    };
    let two = "text = \"Gear\", again = { text = \"Gear up\" }";
    assert_eq!(shows(two, &[]), "(landing-gear) Gear");
    assert_eq!(shows(two, &[Control::Button(1)]), "(landing-gear) Gear up");
    assert_eq!(shows("text = \"\"", &[]), "(landing-gear) ");
}

/// The user's own picture, another for the second text or the same one, each there with no name.
#[test]
fn a_picture_for_each_text() {
    let shows = |rest: &str, down: &[Control]| {
        let screen = on(10, &format!("picture = \"Gear up-1f3a9c2e\", {rest}"));
        let p = profile(&stack(&stick("button = 1"), "", &[&screen]));
        let mut e = Evaluator::default();
        e.step(&p, &there(0.0, &[]), ms(0));
        said(&e.step(&p, &there(0.0, down), ms(10)), 10).unwrap()
    };
    let (up, pressed) = (&[][..], &[Control::Button(1)][..]);
    let two = "text = \"\", again = { picture = \"Gear down-00000000\", text = \"\" }";
    assert_eq!(shows(two, up), "[Gear up] ");
    assert_eq!(shows(two, pressed), "[Gear down] ");
    let same = "text = \"Up\", again = { text = \"Down\" }";
    assert_eq!(shows(same, up), "[Gear up] Up");
    assert_eq!(shows(same, pressed), "[Gear up] Down");
}
