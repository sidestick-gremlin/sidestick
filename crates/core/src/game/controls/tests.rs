use super::*;

const FILE: &str = r#"
format = 9
signature = "fake"
game = "Fake"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true
command_ways = ["one-shot", "while-held"]

[value_names]
starts = ["AXIS"]
parts = ["SET"]

[[control_category]]
key = "lights"
name = "Lights"
words = ["LIGHT"]

[[control_category]]
key = "pilot"
name = "Pilot"
words = ["AP_", "NAV"]
pages = ["Autopilot page"]

[[command]]
key = "brakes"
name = "Brakes"
category = "pilot"
mark = "holdable"

[[command]]
key = "beacon"
name = "The beacon"
event = "TOGGLE_BEACON"
category = "Lights"

[[axis]]
key = "throttle"
name = "Throttle"
event = "AXIS_THROTTLE_SET"
"#;

fn file() -> AddonFile {
    AddonFile::parse(FILE).unwrap()
}

#[test]
fn a_word_is_a_whole_part_of_the_name() {
    for (name, word, yes) in [
        ("NAV_LIGHTS_ON", "LIGHT", true),
        ("LIGHT2_ON", "LIGHT", true),
        ("lights_on", "LIGHT", true),
        ("FLIGHT_MAP", "LIGHT", false),
        ("LIGHTING_ON", "LIGHT", false),
        ("AP_MASTER", "AP_", true),
        ("TOGGLE_AP_MODE", "AP_", false),
        ("TOGGLE_AP_MODE", "AP", true),
    ] {
        assert_eq!(has_part(name, word), yes, "{word} in {name}");
    }
}

#[test]
fn the_rule_goes_by_word_then_page_then_other() {
    let f = file();
    let c = Catalogue::parse(
        "format = 1\nsims = [\"1\"]\ndocs = \"d\"\n\n[[command_category]]\nname = \"Autopilot page\"\npage = \"p\"\n\
         sends = [{ name = \"FLIGHT_DIRECTOR\" }, { name = \"THE_SET\" }, { name = \"PITCH\", value = true }]\n",
    )
    .unwrap();
    assert_eq!(
        f.rule("NAV_LIGHTS_ON", Some(&c)),
        "lights",
        "the first one's"
    );
    assert_eq!(f.rule("flight_director", Some(&c)), "pilot", "its page's");
    assert_eq!(f.rule("FLIGHT_DIRECTOR", None), OTHER);
    // The add-on's own says it itself, by the category's name.
    assert_eq!(f.rule("TOGGLE_BEACON", None), "lights");
    assert_eq!(f.rule("key:brakes", None), "pilot");
    // The list says whether it takes a value, else the name does.
    assert!(!f.takes_value("THE_SET", Some(&c)) && f.takes_value("THE_SET", None));
    assert!(f.takes_value("PITCH", Some(&c)) && !f.takes_value("PITCH", None));
}

/// An add-on of before format 9: no event, no rule. Its categories are its own controls', every way offered.
#[test]
fn an_older_add_on() {
    let old = "format = 8\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\n\
               [[command]]\nkey = \"gear\"\nname = \"Gear\"\ncategory = \"Flight controls\"\n";
    let f = AddonFile::parse(old).unwrap();
    assert_eq!(
        f.starting_categories(),
        [("flight-controls".to_string(), "Flight controls".to_string())]
    );
    assert_eq!(f.rule("key:gear", None), "flight-controls");
    assert_eq!(f.rule("GEAR_TOGGLE", None), OTHER);
    assert_eq!(f.command_ways, Mark::ALL);
    assert!(f.seed().events.is_empty());
    for (new, why) in [
        ("[[command]]", "[[command]]\nevent = \"GEAR\""),
        (
            "[[command]]",
            "[[control_category]]\nkey = \"a\"\nname = \"A\"\n\n[[command]]",
        ),
    ] {
        let text = old.replace(new, why);
        let e = AddonFile::parse(&text).unwrap_err().join("\n");
        assert!(e.contains("format = 9"), "{e}");
        assert!(AddonFile::parse(&text.replace("format = 8", "format = 9")).is_ok());
    }
}

#[test]
fn a_bad_catalogue_part_is_refused() {
    let bad = |from: &str, to: &str, why: &str| {
        let e = AddonFile::parse(&FILE.replacen(from, to, 1))
            .unwrap_err()
            .join("\n");
        assert!(e.contains(why), "{e}");
    };
    bad(
        "event = \"TOGGLE_BEACON\"",
        "event = \"axis_throttle_set\"",
        "on two controls",
    );
    bad("event = \"TOGGLE_BEACON\"", "event = \"A|B\"", "not a name");
    bad("key = \"pilot\"", "key = \"other\"", "SideStick's key");
    bad("key = \"pilot\"", "key = \"user-1\"", "SideStick's key");
    bad("name = \"Pilot\"", "name = \"lights\"", "declared twice");
    bad("[\"one-shot\", \"while-held\"]", "[]", "at least one");
}

/// A control is this PC's by its event, with its mark; removed here, a profile's copy says how it acts, else the add-on.
#[test]
fn who_says_how_a_command_acts() {
    use crate::game::typed::{TypedKind, TypedName};
    let f = AddonFile::parse(&FILE.replace(
        "event = \"TOGGLE_BEACON\"",
        "event = \"TOGGLE_BEACON\"\nmark = \"while-held\"",
    ))
    .unwrap();
    let def = |n: &str, m| TypedName::new(n, None, TypedKind::Command(m));
    let key = GameCommand::new("fake", "beacon").unwrap();
    let event = GameCommand::typed("fake", "toggle_beacon").unwrap();
    let copy = def("TOGGLE_BEACON", Mark::OneShot);
    let marks = |typed: &[TypedName], removed: bool, copied: bool| {
        let mut c = Controls::default();
        if removed {
            c.removed.insert("TOGGLE_BEACON".into());
        }
        let mut g = f.seed_with(typed, Some(&c));
        if copied {
            g.add_typed(&copy, false);
        }
        assert_eq!(g.one_control(&key), g.one_control(&event));
        assert_eq!(g.mark_of(&key), g.mark_of(&event));
        assert_eq!(g.command_def(&key).unwrap().name, "TOGGLE_BEACON");
        g.mark_of(&key)
    };
    assert_eq!(marks(&[], false, false), Mark::WhileHeld, "the add-on's");
    assert_eq!(marks(&[], false, true), Mark::WhileHeld, "over a copy");
    assert_eq!(marks(&[], true, true), Mark::OneShot, "removed: the copy");
    assert_eq!(
        marks(&[], true, false),
        Mark::WhileHeld,
        "no copy: the add-on's"
    );
    let mine = [def("toggle_beacon", Mark::OneShot)];
    let g = f.seed_with(&mine, None);
    assert_eq!(g.mark_of(&key), Mark::OneShot, "the user's line");
    // "Brakes" has no event: nothing to name, its key as before. A name nobody defines: nothing either.
    let brakes = GameCommand::new("fake", "brakes").unwrap();
    assert_eq!(g.one_control(&brakes), brakes);
    assert_eq!(
        (g.command_def(&brakes), g.mark_of(&brakes)),
        (None, Mark::Holdable)
    );
    assert_eq!(
        g.command_def(&GameCommand::typed("fake", "NOPE").unwrap()),
        None
    );
}

/// A way of acting picked here, then the control removed: the button keeps it, by the old key as by the name (the
/// profile's copy, written at its next save). One acting as the add-on says needs no copy.
#[test]
fn a_removed_control_goes_on_acting_as_it_did() {
    use crate::config::{parse_profile_seeded, write_profile};
    use crate::game::typed::{TypedKind, TypedName};
    let f = file();
    let mut removed = Controls::default();
    removed.removed.insert("TOGGLE_BEACON".into());
    for to in ["command = \"beacon\"", "name = \"TOGGLE_BEACON\""] {
        let text = format!(
            "format = 1\n\n[profile]\nname = \"P\"\n\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
             [[stack.action]]\nto = {{ game = \"fake\", {to} }}\n"
        );
        let mark = |text: &str, typed: &[TypedName], c: Option<&Controls>| {
            let p = parse_profile_seeded(text, &[f.seed_with(typed, c)]).unwrap();
            let marks: Vec<Mark> = p.sent_marks().into_values().collect();
            (marks, write_profile(&p))
        };
        let picked = TypedName::new("TOGGLE_BEACON", None, TypedKind::Command(Mark::WhileHeld));
        let (marks, saved) = mark(&text, &[picked], None);
        assert_eq!(marks, [Mark::WhileHeld]);
        assert!(saved.contains("mark = \"while-held\""), "{saved}");
        assert_eq!(
            mark(&saved, &[], Some(&removed)).0,
            [Mark::WhileHeld],
            "{to}"
        );
        let (_, plain) = mark(&text, &[], None);
        assert_eq!(
            plain.contains("[[typed]]"),
            to.starts_with("name"),
            "{plain}"
        );
    }
}

/// 64 readings still fit beside any number of commands.
#[test]
fn commands_take_no_readings_place() {
    use crate::game::typed::{MAX_TYPED, TypedKind, TypedName};
    let commands =
        (0..100).map(|i| TypedName::new(&format!("C{i}"), None, TypedKind::Command(Mark::OneShot)));
    let readings =
        (0..MAX_TYPED + 5).map(|i| TypedName::new(&format!("R{i}"), None, TypedKind::Plain));
    let typed: Vec<TypedName> = commands.chain(readings).collect();
    let g = file().seed_with(&typed, None);
    assert_eq!(g.numbers.len(), MAX_TYPED);
    assert!(g.typed("C99").is_some());
    let mut link = crate::game::link::GameLink::default();
    assert_eq!(link.sync(&typed).len(), MAX_TYPED);
    assert_eq!(link.sync_commands(&typed).len(), 100);
}

/// What uses a control, each input once: by its event, its old key, in a macro's step, on a zone; parked stacks too.
#[test]
fn what_uses_a_control() {
    let f = file();
    let dev = |n: u8| format!("00000000-0000-0000-0000-00000000000{n}");
    let from = |d: u8, what: &str| {
        format!(
            "\n[[stack]]\nfrom = {{ device = \"{}\", {what} }}\n",
            dev(d)
        )
    };
    let action = |to: &str| format!("[[stack.action]]\nto = {{ {to} }}\n");
    let text = [
        "format = 1\n\n[profile]\nname = \"A320\"\n\n[[macro]]\nname = \"M\"\nsteps = [{ game = \"fake\", command = \"beacon\" }]\n".to_string(),
        from(1, "button = 1"),
        action("game = \"fake\", command = \"beacon\""),
        action("game = \"fake\", name = \"toggle_beacon\""),
        from(1, "button = 2"),
        action("macro = \"M\""),
        from(2, "button = 3"),
        action("game = \"fake\", name = \"TOGGLE_BEACON\""),
        from(2, "axis = \"x\""),
        action("game = \"fake\", game_axis = \"throttle\""),
        from(2, "button = 4"),
        action("game = \"elsewhere\", command = \"beacon\""),
    ]
    .concat();
    let p = crate::config::parse_profile_seeded(&text, &[f.seed()]).unwrap();
    let beacon = f.control_id("TOGGLE_BEACON");
    let uses: Vec<String> = (p.control_uses("fake", &beacon).iter())
        .map(|i| format!("{:?}", i.control))
        .collect();
    assert_eq!(uses, ["Button(1)", "Button(2)", "Button(3)"]);
    assert_eq!(
        p.control_uses("fake", &f.control_id("AXIS_THROTTLE_SET"))
            .len(),
        1
    );
    assert!(
        p.control_uses("fake", &f.control_id("key:brakes"))
            .is_empty()
    );
    // Its devices parked: found by the key and by the event.
    let id = |n| crate::input::DeviceId(uuid::Uuid::parse_str(&dev(n)).unwrap());
    let mut archive = crate::park::Archive::default();
    for n in [1, 2] {
        let (_, parked) = crate::park::park(&p, id(n), "2026-12-22");
        archive.put(parked);
    }
    assert_eq!(archive.control_uses("fake", &beacon), [id(1), id(2)]);
    assert_eq!(
        archive.control_uses("fake", &f.control_id("AXIS_THROTTLE_SET")),
        [id(2)]
    );
    assert!(
        archive
            .control_uses("fake", &ControlId::event("NOPE"))
            .is_empty()
    );
}
