//! What the screens show (DESIGN.md "The Screen action"): which action, in what colors, and its number.

use super::*;
use crate::led::Color;
use crate::screen::{DeviceScreen, Face, Screen, ScreenId, ScreenShow, Side, Third};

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

/// Each in mode Trim's own stack: key 12 switches the mode, "Trim off" on it, "Trim" on blue while on; the
/// stick's Rz has its curve and its value on that key in the mode.
fn trim() -> Profile {
    let in_trim = "mode = \"m1\"";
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
                &deck(12),
                in_trim,
                &[&on(12, "text = \"Trim\", background = \"medium blue\"")],
            )
            + &stack(
                &stick("axis = \"rz\""),
                in_trim,
                &[
                    "to = { vjoy = 1, axis = \"rz\" }",
                    &on(12, "value = \"output\", name = \"Trim\""),
                ],
            )),
    )
}

#[test]
fn a_trim_shows_on_its_keys_own_background() {
    let p = trim();
    let mut e = Evaluator::default();
    let k12 = Control::Button(12);
    let out = e.step(&p, &there(0.4, &[]), ms(0));
    assert_eq!(said(&out, 12).unwrap(), "Trim\noff");
    assert_eq!(
        (shown(&out, 12).color, shown(&out, 12).background),
        (WHITE, Color::OFF)
    );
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
    assert_eq!(
        (shown(&out, 12).color, shown(&out, 12).background),
        (WHITE, BLUE),
        "the button's blue"
    );
    let Face::Value { widest, .. } = shown(&out, 12).face else {
        panic!("a value")
    };
    assert_eq!(widest, (-100, 100), "the minus keeps its place");
    // Pressed again: off.
    e.step(&p, &there(0.4, &[k12]), ms(510));
    let out = e.step(&p, &there(0.4, &[]), ms(520));
    assert_eq!(said(&out, 12).unwrap(), "Trim\noff");
}

#[test]
fn a_short_dropout_keeps_what_it_showed_and_a_long_one_says_so() {
    let axis = [on(9, "value = \"input\", name = \"Rz\"")];
    let button = [on(10, "text = \"Held\", held = true")];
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
    let before = all(&e.step(&p, &there(0.3, &[b1]), ms(0)));
    assert_eq!(before, [some("Rz|30|%"), some("Held"), some("There")]);
    assert_eq!(all(&e.step(&p, &gone, ms(100))), before, "briefly away");
    assert_eq!(all(&e.step(&p, &gone, ms(300))), before, "still");
    let long = all(&e.step(&p, &gone, ms(100) + GRACE + ms(100)));
    assert_eq!(long, [some("Rz|—|%"), None, some("There")], "gone");
    let back = all(&e.step(&p, &there(0.5, &[]), ms(60_000)));
    assert_eq!(back, [some("Rz|50|%"), None, some("There")]);
}

/// While it's pressed only, or always; a mode with its own stack for the input doesn't show the one under it.
#[test]
fn it_comes_and_goes_with_the_press_the_condition_and_the_stack() {
    let p = profile(
        &(TRIM.to_string()
            + &stack(
                &stick("button = 1"),
                "",
                &[&on(9, "text = \"Fire\", held = true")],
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

/// Over the key's own: a mode's own stack before one under it, one that comes and goes before one always there, the last.
#[test]
fn the_top_one_shows() {
    let speed = stack(&stick("axis = \"rz\""), "", &[&on(12, "text = \"Speed\"")]);
    let gear = stack(
        &stick("button = 1"),
        "",
        &[&on(12, "text = \"Gear\", held = true")],
    );
    let own = stack(&deck(12), "", &[&on(12, "text = \"Key\"")]);
    let shows = |rest: &str, down: &[Control]| {
        let p = profile(rest);
        said(&evaluate(&p, &there(0.0, down)), 12).unwrap()
    };
    let b1 = [Control::Button(1)];
    // Whatever their order in the profile.
    for rest in [
        format!("{own}{gear}{speed}"),
        format!("{speed}{gear}{own}"),
        format!("{gear}{own}{speed}"),
    ] {
        assert_eq!(shows(&rest, &[]), "Speed", "over the key's own");
        assert_eq!(shows(&rest, &b1), "Gear", "an always one never hides it");
    }
    // Alike: the last in the profile.
    let other = stack(&deck(9), "", &[&on(12, "text = \"Other\"")]);
    assert_eq!(shows(&format!("{speed}{other}"), &[]), "Other");
    assert_eq!(shows(&format!("{other}{speed}"), &[]), "Speed");
    // The mode's own, over one that comes and goes under it.
    let start = "start_mode = \"m1\"\n";
    let of_mode = stack(
        &stick("axis = \"rz\""),
        "mode = \"m1\"",
        &[&on(12, "text = \"Mode\"")],
    );
    assert_eq!(shows(&format!("{start}{TRIM}{of_mode}{gear}"), &b1), "Mode");
    // The key's own keeps the same order: "Trim off" always there, added last, hides nothing.
    let held = stack(
        &deck(12),
        "",
        &[
            &on(12, "text = \"Down\", held = true"),
            &on(12, "text = \"Key\""),
        ],
    );
    assert_eq!(shows(&held, &[Control::Button(12)]), "Down");
}

/// Another input's hidden there gives no color; the blink is the shown one's alone.
#[test]
fn colors_come_from_the_key_alone() {
    let p = profile(
        &(stack(
            &deck(12),
            "",
            &[&on(12, "text = \"\", color = \"yellow\", blink = \"slow\"")],
        ) + &stack(
            &deck(9),
            "",
            &[&on(12, "text = \"Red\", background = \"red\"")],
        ) + &stack(&deck(10), "", &[&on(12, "text = \"Top\"")])),
    );
    let out = evaluate(&p, &there(0.0, &[]));
    let top = shown(&out, 12);
    assert_eq!(said(&out, 12).as_deref(), Some("Top"));
    assert_eq!(
        (top.color, top.background, top.blink),
        (Color::rgb(255, 255, 0), Color::OFF, None)
    );
    let own = profile(&stack(
        &deck(12),
        "",
        &[&on(12, "text = \" \", blink = \"slow\"")],
    ));
    let out = evaluate(&own, &there(0.0, &[]));
    assert_eq!(said(&out, 12).as_deref(), Some("12"), "empty: its number");
    assert_eq!(shown(&out, 12).blink, Some(Duration::from_secs(1)));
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
    assert_eq!((show.color, show.background), (WHITE, Color::OFF));
    assert_eq!(show.stays, Some(ms(5000)));
    // Empty while held: the bar meanwhile, not the value under it.
    let empty = stack(
        &stick("button = 1"),
        "",
        &[&on_part("text = \" \", held = true")],
    );
    let both = format!("{value}{empty}");
    assert!(shows(&both, &[]).is_some());
    assert_eq!(shows(&both, &[Control::Button(1)]), None);
    // Two always there: one hides the other, no base to tell them apart by.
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
        with("value = \"input\", name = \"Rz\", color = \"red\""),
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
    assert!(p.screen_comes_and_goes(1, 0) && !p.screen_always(1, 0));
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
    let always = (0..p.stacks.len()).find(|&s| {
        !p.stacks[s].actions.is_empty() && Screen::of(&p.stacks[s].actions[0]).is_some()
    });
    assert!(p.screen_always(always.unwrap(), 0));
    let mut e = Evaluator::default();
    let mut step = |down: &[Control], at| said(&e.step(&p, &there(0.0, down), ms(at)), 12);
    assert_eq!(step(&[], 0).as_deref(), Some("Top"));
    step(&[Control::Button(9)], 10);
    assert_eq!(step(&[Control::Button(9)], 20), None, "not in Trim");
    step(&[], 30);
    assert_eq!(step(&[], 40).as_deref(), Some("Top"));
}
