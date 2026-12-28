//! The user's own values (IDEAS.md "The user's own values"): their numbers raw, a hold with where it lets go, an axis over
//! their two ends, and whose numbers a profile has once the add-on measured the same control.

use super::*;
use crate::config::{parse_profile, parse_profile_seeded, write_profile};
use crate::game::GameInputs;
use crate::game::addon::AddonFile;
use crate::game::own::{UsedFor, UserValue};
use crate::game::value::{Amount, StepAct, ValueProblem};

const ADDON: &str = r#"
format = 11
signature = "fake"
game = "Fake"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true

[typed_values]
variables = ["L:"]
"#;

const MEASURED: &str = r#"
[[value_command]]
key = "cowl"
event = "COWL_SET"
unit = "%"
range = [0, 100]
does = [{ set = 50 }, { hold = 100 }]
same = ["AXIS_COWL"]
"#;

fn a(v: f64) -> Amount {
    Amount::new(v).unwrap()
}

fn button(name: &str) -> UserValue {
    UserValue {
        used_for: Some(UsedFor::Button),
        ..UserValue::new(name)
    }
}

fn axis(name: &str, low: f64, high: f64, rest: Option<f64>) -> UserValue {
    UserValue {
        used_for: Some(UsedFor::Axis),
        low: Some(a(low)),
        high: Some(a(high)),
        at_rest: rest.map(a),
        ..UserValue::new(name)
    }
}

/// This PC's add-on, with the user's own values.
fn seed(measured: bool, own: &[UserValue]) -> GameInputs {
    let text = format!("{ADDON}{}", if measured { MEASURED } else { "" });
    let file = AddonFile::parse(&text).unwrap();
    let mut g = file.seed();
    file.seed_own(&mut g, own);
    g
}

/// A profile's file: `rest`, then one button per line of `buttons` and one axis (x, y) per name of `axes`.
fn text(rest: &str, buttons: &[&str], axes: &[&str]) -> String {
    let device = "device = \"00000000-0000-0000-0000-000000000001\"";
    let mut text =
        String::from("format = 1\n\n[[game]]\nname = \"fake\"\n\n[profile]\nname = \"V\"\n");
    text += rest;
    for (i, does) in buttons.iter().enumerate() {
        text += &format!(
            "\n[[stack]]\nfrom = {{ {device}, button = {} }}\n[[stack.action]]\nto = {{ game = \"fake\", {does} }}\n",
            i + 1
        );
    }
    for (axis, name) in ["x", "y"].iter().zip(axes) {
        text += &format!(
            "\n[[stack]]\nfrom = {{ {device}, axis = \"{axis}\" }}\n[[stack.action]]\nto = {{ game = \"fake\", game_axis = \"{name}\" }}\n"
        );
    }
    text
}

fn read(text: &str, seed: GameInputs) -> Profile {
    parse_profile_seeded(text, &[seed]).unwrap()
}

/// What goes out with buttons `down`, then what's held.
fn said(e: &mut Evaluator, p: &Profile, down: &[u16], t: u64) -> Vec<String> {
    let inputs: Vec<_> = (1..=9).map(|n| b(n, down.contains(&n))).collect();
    let out = e.step(p, &state(&inputs), ms(t));
    let name = |c: u32| e.commands()[c as usize].name.clone();
    let sent = out.game.iter().map(|s| match s.act {
        StepAct::Set(to) => format!("put {} {to}", name(s.command)),
        other => format!("{} {other:?}", name(s.command)),
    });
    let held = (out.game_held.iter()).map(|(c, h)| {
        let h = h.expect("a value's number");
        format!("{} {} then {}", name(*c), h.at, h.then.unwrap())
    });
    sent.chain(held).collect()
}

/// "Let go, then" goes with the hold: the one typed, else where the value rests, else 0. Past the ends, as typed.
#[test]
fn a_hold_says_where_it_lets_go_and_no_number_is_held_to_the_ends() {
    let own = [button("LIGHT_SET"), axis("COWL_SET", 100.0, 200.0, None)];
    let p = read(
        &text(
            "",
            &[
                "name = \"LIGHT_SET\", hold = 1",
                "name = \"light_set\", hold = 2, then = 5",
                "name = \"COWL_SET\", hold = 900",
                "name = \"COWL_SET\", set = -20000",
            ],
            &[],
        ),
        seed(false, &own),
    );
    assert_eq!(p.value_problems(), []);
    let mut e = Evaluator::default();
    said(&mut e, &p, &[], 0);
    assert_eq!(said(&mut e, &p, &[1], 10), ["LIGHT_SET 1 then 0"]);
    assert_eq!(
        said(&mut e, &p, &[1, 2], 20),
        ["LIGHT_SET 2 then 5"],
        "one control in any capitals, the last pressed"
    );
    assert_eq!(said(&mut e, &p, &[1], 30), ["LIGHT_SET 1 then 0"]);
    assert_eq!(said(&mut e, &p, &[3], 40), ["COWL_SET 900 then 100"]);
    assert_eq!(said(&mut e, &p, &[4], 50), ["put COWL_SET -20000"]);
    assert_eq!(parse_profile(&write_profile(&p)).unwrap().stacks, p.stacks);
}

/// An event takes whole numbers only, a variable decimals too: nothing rounded, nothing sent, a finding. No "Step", none
/// without its number, no "Let go, then" on one of the add-on's own.
#[test]
fn what_one_cannot_take_is_found_and_sends_nothing() {
    use ValueProblem::{NoNumber, NotAnAxis, NotOffered, WholeOnly};
    let own = [button("LIGHT_SET"), button("L:DIAL")];
    let p = read(
        &text(
            "",
            &[
                "name = \"LIGHT_SET\", set = 0.5",
                "name = \"LIGHT_SET\", hold = 1, then = 0.5",
                "name = \"LIGHT_SET\", step = 1",
                "name = \"LIGHT_SET\"",
                "name = \"COWL_SET\", hold = 1, then = 2",
                "name = \"L:DIAL\", set = 0.5",
            ],
            &["L:DIAL"],
        ),
        seed(true, &own),
    );
    let found: Vec<_> = (p.value_problems().iter())
        .map(|(stack, _, why)| (*stack, *why))
        .collect();
    assert_eq!(
        found,
        [
            (0, WholeOnly),
            (1, WholeOnly),
            (2, NotOffered),
            (3, NoNumber),
            (4, NotOffered),
            (6, NotAnAxis),
        ]
    );
    let mut e = Evaluator::default();
    said(&mut e, &p, &[], 0);
    assert_eq!(
        said(&mut e, &p, &[1, 2, 3, 4, 5, 6], 10),
        ["put L:DIAL 0.5"]
    );
    assert!(
        e.game_axes().is_empty(),
        "an axis on a button's drives nothing"
    );
}

/// An axis on one: known by its name, resting where the user says, also once the add-ons' own rests are read, and where
/// they say now after an edit.
#[test]
fn an_axis_rests_where_the_user_says() {
    let of = |rest| {
        read(
            &text("", &[], &["cowl_set"]),
            seed(false, &[axis("COWL_SET", 0.0, 200.0, rest)]),
        )
    };
    let (low, mid) = (of(None), of(Some(100.0)));
    let mut e = Evaluator::default();
    e.step(&low, &InputState::new(), ms(0));
    assert_eq!(e.game_axes()[0].name, "COWL_SET");
    assert_eq!(e.game_rests(), [-1.0]);
    e.set_game_rests(Default::default());
    assert_eq!(e.game_rests(), [-1.0]);
    e.edit_profile(&low, &mid);
    e.step(&mid, &InputState::new(), ms(10));
    assert_eq!(e.game_rests(), [0.0]);
    let g = &low.games[0];
    let cowl = crate::game::command::GameAxis::named("fake", "COWL_SET").unwrap();
    assert!(g.rests_low(&cowl), "two levers merged count from there");
    assert!(!mid.games[0].rests_low(&cowl));
}

/// The profile carries the values it uses, a button's or an axis's, not the others; this PC's settings win over its copy.
#[test]
fn a_profile_carries_those_it_uses_and_this_pcs_win() {
    let own = [
        axis("COWL_SET", 0.0, 16383.0, None),
        axis("L:DIAL", 0.0, 0.5, Some(0.25)),
        button("UNUSED_SET"),
    ];
    let first = text("", &["name = \"COWL_SET\", set = 8192"], &["L:DIAL"]);
    let written = write_profile(&read(&first, seed(false, &own)));
    for copy in [
        "[[value]]\ngame = \"fake\"\nname = \"COWL_SET\"\nfor = \"axis\"\nrange = [0, 16383]\n",
        "[[value]]\ngame = \"fake\"\nname = \"L:DIAL\"\nfor = \"axis\"\nrange = [0, 0.5]\nrest = 0.25\n",
    ] {
        assert!(written.contains(copy), "{written}");
    }
    assert!(!written.contains("UNUSED_SET"));
    // Another PC, with none of them: the copies do.
    let p = read(&written, seed(false, &[]));
    assert_eq!(p.value_problems(), []);
    assert!(p.games[0].own.iter().all(|o| !o.here && o.carried));
    assert_eq!(write_profile(&p), written);
    // One with its own ends: its own.
    let mine = axis("cowl_set", 0.0, 100.0, None);
    let p = read(&written, seed(false, std::slice::from_ref(&mine)));
    let o = p.games[0].own("COWL_SET").unwrap();
    assert!(o.here && o.def == mine);
    // One not set up here yet: the copy.
    let p = read(&written, seed(false, &[UserValue::new("COWL_SET")]));
    assert!(!p.games[0].own("COWL_SET").unwrap().here);
}

/// The add-on measured it since: a profile with its copy keeps its raw numbers, one without has the add-on's; whether this
/// PC has its own or not.
#[test]
fn a_number_never_changes_its_meaning() {
    let mine = [axis("COWL_SET", 0.0, 16383.0, None)];
    let bare = text("", &["name = \"COWL_SET\", set = 8192"], &[]);
    let raw = write_profile(&read(&bare, seed(false, &mine)));
    let sends = |p: &Profile| {
        let mut e = Evaluator::default();
        said(&mut e, p, &[], 0);
        said(&mut e, p, &[1], 10)
    };
    for own in [&mine[..], &[]] {
        let p = read(&raw, seed(true, own));
        assert_eq!(sends(&p), ["put COWL_SET 8192"], "its copy says raw");
        assert!(write_profile(&p).contains("[[value]]"));
        let p = read(&bare, seed(true, own));
        assert_eq!(sends(&p), ["put cowl 100"], "no copy: ours, in percent");
        assert!(!write_profile(&p).contains("[[value]]"));
    }
    // By a twin's name too, and by the add-on's key.
    for ours in [
        "name = \"AXIS_COWL\", set = 50",
        "command = \"cowl\", set = 50",
    ] {
        let p = read(&text("", &[ours], &[]), seed(true, &mine));
        assert_eq!(sends(&p), ["put cowl 50"]);
        assert!(
            p.games[0].own("COWL_SET").is_none(),
            "one scale per profile"
        );
    }
    // One that doesn't use it yet: the user's own, as the catalogue has it.
    let p = read(&text("", &[], &[]), seed(true, &mine));
    assert!(p.games[0].own("COWL_SET").is_some());
}

/// A parked device's stacks keep the copy: brought back, their numbers are still raw.
#[test]
fn parked_stacks_keep_their_values() {
    let mine = [axis("COWL_SET", 0.0, 16383.0, None)];
    let p = read(
        &text("", &["name = \"COWL_SET\", set = 8192"], &[]),
        seed(false, &mine),
    );
    let (rest, parked) = crate::park::park(&p, p.stacks[0].input.device, "2026-12-23");
    assert!(!write_profile(&rest).contains("[[value]]"));
    let mut archive = crate::park::Archive::default();
    archive.put(parked);
    let archive = crate::park::parse_archive(&crate::park::write_archive(&archive)).unwrap();
    let back = crate::park::bring_back(&rest, &archive.devices[0], &[]).unwrap();
    assert_eq!(
        back.games[0].own("COWL_SET").map(|o| &o.def),
        Some(&mine[0])
    );
}

#[test]
fn a_copy_written_wrong_is_refused() {
    for (bad, says) in [
        ("name = \"A\"\nfor = \"axis\"\nrange = [0, 1]", "`game`"),
        ("game = \"fake\"\nname = \"A\"", "ToSetUp"),
        (
            "game = \"fake\"\nname = \"A\"\nfor = \"axis\"",
            "EndMissing",
        ),
        (
            "game = \"fake\"\nname = \"A\"\nfor = \"axis\"\nrange = [1, 0]",
            "EndsSwapped",
        ),
        ("game = \"fake\"\nname = \"A\"\nfor = \"lever\"", "lever"),
        (
            "game = \"fake\"\nname = \"A|B\"\nfor = \"button\"",
            "BadCharacter",
        ),
    ] {
        let e = parse_profile(&text(&format!("\n[[value]]\n{bad}\n"), &[], &[]));
        let e = e.unwrap_err().to_string();
        assert!(e.contains(says), "{bad}: {e}");
    }
    let one = "\n[[value]]\ngame = \"fake\"\nname = \"A\"\nfor = \"button\"\n";
    let e = parse_profile(&text(&format!("{one}{one}"), &[], &[])).unwrap_err();
    assert!(e.to_string().contains("twice"), "{e}");
    for (does, says) in [
        (
            "name = \"A\", set = 1, then = 0",
            "`then` goes with a `hold`",
        ),
        ("name = \"A\", hold = 1, then = 1e12", "isn't a number"),
    ] {
        let e = parse_profile(&text("", &[does], &[]))
            .unwrap_err()
            .to_string();
        assert!(e.contains(says), "{does}: {e}");
    }
}

/// One name both read and sent: renaming what's read (the lever's reading) leaves what's sent alone, in the profile and in its
/// parked stacks.
#[test]
fn a_name_read_and_sent_is_renamed_where_its_read_only() {
    use crate::game::typed::{TypedKind, TypedName};
    let plain = |n: &str| TypedName::new(n, None, TypedKind::Plain);
    let mut g = seed(false, &[button("L:DIAL")]);
    g.add_typed(&plain("L:DIAL"), true);
    let reads = "\n[[stack]]\nfrom = { game = \"fake\", number = \"L:DIAL\" }\n";
    let full = format!(
        "{}{reads}",
        text(
            "",
            &["name = \"L:DIAL\", set = 1", "name = \"L:DIAL\", hold = 1"],
            &[]
        )
    );
    let mut p = read(&full, g);
    let written = write_profile(&p);
    assert!(
        written.contains("[[typed]]") && written.contains("[[value]]"),
        "{written}"
    );
    assert!(p.reads_typed("fake", "L:DIAL") && !p.sends_typed("fake", "L:DIAL"));
    let (_, parked) = crate::park::park(&p, p.stacks[0].input.device, "2026-12-23");
    let mut archive = crate::park::Archive::default();
    archive.put(parked);
    assert!(!archive.reads_typed("fake", "L:DIAL"), "only sent there");
    assert_eq!(
        archive.rename_typed("fake", "L:DIAL", "L:KNOB", &[]),
        Ok(false)
    );
    assert_eq!(
        p.rename_typed("fake", "L:DIAL", &plain("L:KNOB"), &[]),
        Ok(true)
    );
    assert!(p.reads_typed("fake", "L:KNOB") && !p.reads_typed("fake", "L:DIAL"));
    assert_eq!(p.value_problems(), []);
    let mut e = Evaluator::default();
    said(&mut e, &p, &[], 0);
    assert_eq!(said(&mut e, &p, &[1], 10), ["put L:DIAL 1"]);
}
