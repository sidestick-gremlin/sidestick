use sidestick_core::game::TypedClash;
use sidestick_core::game::addon::TypedForm as FormWords;
use sidestick_core::game::link::{Quiet, TrialNow};
use sidestick_core::game::typed::{TypedKind, TypedName, TypedProblem, TypedValue};
use sidestick_core::input::DeviceId;

use super::*;
use crate::i18n::Words;
use crate::model::{TypedOutcome, TypedRefusal};

fn msfs() -> DeviceId {
    DeviceId::game("msfs")
}

fn lever() -> TypedName {
    TypedName::new(
        "L:XMLVAR_Gear_Lever",
        None,
        TypedKind::Values(vec![
            TypedValue {
                at: 0.0,
                is: "Up".into(),
            },
            TypedValue {
                at: 2.0,
                is: "Down".into(),
            },
        ]),
    )
}

fn words() -> FormWords {
    FormWords {
        example: Some("L:XMLVAR_Gear_Lever".into()),
        command_example: Some("GEAR_TOGGLE".into()),
        unit_hint: None,
        unchecked: vec!["L:".into()],
        unchecked_hint: Some("MSFS answers 0 to an L: name it doesn't have.".into()),
        same_reading: Some("Did the lever move? Check the name.".into()),
    }
}

const FREE: fn(&str) -> bool = |_| false;

/// A new form is a plain number; a name typed makes one; "Reads as" picks the kind, never guessed from the fields.
#[test]
fn the_form_makes_a_name_of_the_kind_picked() {
    let mut f = Form::new(msfs());
    assert_eq!(f.reads, ReadsAs::Number);
    assert_eq!(
        f.check(FREE),
        Err(vec![Problem::Typed(TypedProblem::NoName)])
    );
    f.name = "  GEAR  HANDLE POSITION ".into();
    f.min = "5".into();
    let def = f.check(FREE).unwrap();
    assert_eq!(def.name, "GEAR HANDLE POSITION");
    assert_eq!(
        def.kind,
        TypedKind::Plain,
        "a min typed under Number is not a range"
    );
    f.reads = ReadsAs::Range;
    assert_eq!(f.check(FREE), Err(vec![Problem::NotANumber]));
    f.max = "1".into();
    assert_eq!(
        f.check(FREE),
        Err(vec![Problem::Typed(TypedProblem::BadNumber)])
    );
    f.max = "100.5".into();
    assert_eq!(
        f.check(FREE).unwrap().kind,
        TypedKind::Range {
            min: 5.0,
            max: 100.5
        }
    );
    f.max = "100,5".into();
    assert_eq!(
        f.check(FREE),
        Err(vec![Problem::NotANumber]),
        "a point, every language"
    );
    f.reads = ReadsAs::Values;
    assert_eq!(f.check(FREE), Err(vec![Problem::NoRows]));
    f.add_row(Some(2.0));
    f.add_row(None);
    assert_eq!(f.rows[0].at, "2");
    assert_eq!(f.rows[1].at, "");
    f.rows[0].word = "Down".into();
    f.rows[1].word = "Up".into();
    // The empty row reads as 0 for the engine, but it's the field's fault: said once as such.
    assert_eq!(f.check(FREE), Err(vec![Problem::NotANumber]));
    f.rows[1].at = "0".into();
    f.unit = " ".into();
    let def = f.check(FREE).unwrap();
    assert_eq!(def.unit, None, "an empty unit: the game's own");
    assert!(matches!(def.kind, TypedKind::Values(ref v) if v.len() == 2));
}

/// The engine's refusals reach the form as they are (the four the sketch lacked among them), and a name the add-on has
/// already is said before Add, its own name aside when editing.
#[test]
fn the_engines_refusals_and_a_name_taken() {
    let mut f = Form::new(msfs());
    let typed = |p| Err(vec![Problem::Typed(p)]);
    f.name = "A|B".into();
    assert_eq!(f.check(FREE), typed(TypedProblem::BadCharacter));
    f.name = "A".repeat(129);
    assert_eq!(f.check(FREE), typed(TypedProblem::NameTooLong));
    f.name = "A".into();
    f.unit = "u".repeat(129);
    assert_eq!(f.check(FREE), typed(TypedProblem::UnitTooLong));
    f.unit.clear();
    f.reads = ReadsAs::Values;
    f.add_row(Some(0.0));
    f.add_row(Some(0.0));
    f.rows[0].word = "Up".into();
    f.rows[1].word = "Down".into();
    assert_eq!(f.check(FREE), typed(TypedProblem::ValueTwice(0.0)));
    f.rows[1].at = "1".into();
    f.rows[1].word = "up".into();
    assert_eq!(f.check(FREE), typed(TypedProblem::WordTwice("up".into())));
    f.rows[1].word = "Down".into();
    let taken = |n: &str| n == "A" || n == "gear";
    assert_eq!(f.check(taken), typed(TypedProblem::Taken));
    let mut e = Form::edit(msfs(), &lever());
    assert!(
        e.check(|n| n == "L:XMLVAR_Gear_Lever").is_ok(),
        "its own name isn't taken"
    );
    e.name = "gear".into();
    assert_eq!(e.check(taken), typed(TypedProblem::Taken));
    // At 64 rows "Add row" adds nothing more.
    let mut many = Form::new(msfs());
    for _ in 0..70 {
        many.add_row(None);
    }
    assert_eq!(many.rows.len(), 64);
}

/// The pen opens the form as the name is; a Save says each row's word before and now (a renamed word follows in every
/// profile), a row added has none before, a row removed none at all.
#[test]
fn editing_keeps_each_rows_word_before() {
    let mut f = Form::edit(msfs(), &lever());
    assert_eq!(f.old.as_deref(), Some("L:XMLVAR_Gear_Lever"));
    assert_eq!(f.reads, ReadsAs::Values);
    assert_eq!((f.rows[0].at.as_str(), f.rows[1].at.as_str()), ("0", "2"));
    assert!(!f.advanced, "no unit: Advanced closed");
    f.rows[1].word = " Lowered ".into();
    f.rows.remove(0);
    f.add_row(Some(1.0));
    f.rows[1].word = "Off".into();
    assert_eq!(f.words(), [("Down".to_string(), "Lowered".to_string())]);
    // Switched to a range before the Save: its rows hidden, no word kept alive.
    f.reads = ReadsAs::Range;
    assert!(f.words().is_empty());
    let range = TypedName::new(
        "R",
        Some("percent"),
        TypedKind::Range {
            min: -1.5,
            max: 1.0,
        },
    );
    let r = Form::edit(msfs(), &range);
    assert_eq!(
        (r.min.as_str(), r.max.as_str(), r.advanced),
        ("-1.5", "1", true)
    );
    assert_eq!(r.unit, "percent");
}

/// The name is asked after a pause or when the field is left, never at each key; once per name; forgotten when the form
/// closes; asked again after a Switch on. An answer for another name is stale.
#[test]
fn the_name_is_asked_after_a_pause() {
    let mut f = Form::new(msfs());
    assert_eq!(
        f.trial_due(0.0, false),
        None,
        "nothing typed, nothing asked"
    );
    f.name = "L:A".into();
    f.typed_name(1.0);
    assert_eq!(f.trial_due(1.2, false), None, "still typing");
    assert!(f.trial_waits(), "a frame at the pause's end");
    let asked = f.trial_due(1.0 + PAUSE, false).expect("the pause is over");
    assert_eq!(asked.map(|d| d.name), Some("L:A".to_string()));
    assert_eq!(f.trial_due(9.0, false), None, "asked once");
    assert!(!f.trial_waits(), "nothing more to draw for");
    assert_eq!(
        f.now(Some(&("L:A".into(), None, TrialNow::Reading(2.0)))),
        Some(TrialNow::Reading(2.0))
    );
    f.name = "L:AB".into();
    f.typed_name(10.0);
    assert_eq!(
        f.now(Some(&("L:A".into(), None, TrialNow::Reading(2.0)))),
        None,
        "the name before"
    );
    let left = f.trial_due(10.1, true).expect("the field left: at once");
    assert_eq!(left.map(|d| d.name), Some("L:AB".to_string()));
    // A unit changed: asked again (the add-on reads it in that unit).
    f.unit = "bool".into();
    f.typed_name(11.0);
    assert_eq!(
        f.now(Some(&("L:AB".into(), None, TrialNow::Reading(2.0)))),
        None,
        "the reading in the unit before"
    );
    assert!(f.trial_due(12.0, false).is_some());
    // Asked again, the answer in the unit before still on its way back: stale; the new one shown.
    assert_eq!(
        f.now(Some(&("L:AB".into(), None, TrialNow::Reading(2.0)))),
        None,
        "the unit before, after the new ask"
    );
    assert_eq!(
        f.now(Some(&(
            "L:AB".into(),
            Some("bool".into()),
            TrialNow::Reading(1.0)
        ))),
        Some(TrialNow::Reading(1.0))
    );
    f.ask_again();
    assert!(
        f.trial_due(12.0, false).is_some(),
        "a Switch on: asked again"
    );
    assert_eq!(f.closing(), Some(None), "closing: forgotten");
    assert_eq!(f.closing(), None, "once");
    // Emptied: forgotten.
    let mut g = Form::new(msfs());
    g.name = "X".into();
    g.trial_due(0.0, true);
    g.name = "  ".into();
    assert_eq!(g.trial_due(5.0, false), Some(None));
    // A name the wire can't carry: no "Checking…".
    g.name = "L:A|B".into();
    assert_eq!(
        trial_line(&g, true, None, Some(TrialNow::Asked)),
        TrialLine::Nothing
    );
    g.name = "L:A".into();
    assert!(matches!(
        trial_line(&g, true, None, None),
        TrialLine::Checking(None)
    ));
}

/// Enter adds when Add can go; the outcome of its own ask closes the form or shows the refusal, another's is ignored; a
/// change clears a refusal shown.
#[test]
fn enter_add_and_the_outcome() {
    let mut f = Form::new(msfs());
    assert!(!f.enter_adds(false));
    assert!(f.enter_adds(true));
    f.sent(3);
    assert!(!f.enter_adds(true), "waiting: not twice");
    let refused = TypedOutcome {
        ask: 3,
        refused: Some(TypedRefusal::Failed("disk full".into())),
    };
    assert!(!f.outcome(Some(&TypedOutcome {
        ask: 2,
        ..refused.clone()
    })));
    assert_eq!(f.waiting, Some(3), "another ask's outcome");
    assert!(!f.outcome(Some(&refused)));
    assert!(f.refused.is_some() && f.waiting.is_none());
    f.touched();
    assert!(f.refused.is_none());
    f.sent(4);
    assert!(f.outcome(Some(&TypedOutcome {
        ask: 4,
        refused: None
    })));
}

/// The name field's line: nothing typed, later (Off, not running), checking (with why the game is quiet: `Asked` never
/// times out), the reading, unknown in orange; the add-on's hint under "Now: 0" for a name it can't check.
#[test]
fn the_name_fields_line() {
    let w = Words::english();
    let mut f = Form::new(msfs());
    assert_eq!(trial_line(&f, true, None, None), TrialLine::Nothing);
    f.name = "L:X".into();
    let line = trial_line(&f, false, None, Some(TrialNow::Reading(1.0)));
    assert_eq!(line, TrialLine::Later);
    assert_eq!(
        trial_words(&w, "MSFS", &line),
        ("Checked when MSFS runs".into(), false)
    );
    let line = trial_line(&f, true, Some(Quiet::Paused), Some(TrialNow::Asked));
    assert_eq!(trial_words(&w, "MSFS", &line).0, "Checking… MSFS is paused");
    assert_eq!(
        trial_words(&w, "MSFS", &trial_line(&f, true, None, None)).0,
        "Checking…"
    );
    let unknown = trial_line(&f, true, None, Some(TrialNow::Unknown));
    assert_eq!(
        trial_words(&w, "MSFS", &unknown),
        ("MSFS doesn't know this name".into(), true)
    );
    let zero = trial_line(&f, true, None, Some(TrialNow::Reading(0.0)));
    assert_eq!(trial_words(&w, "MSFS", &zero).0, "Now: 0");
    let words = words();
    assert!(unchecked_hint(&words, "L:X", &zero).is_some());
    assert!(
        unchecked_hint(&words, "GEAR HANDLE POSITION", &zero).is_none(),
        "one it checks"
    );
    assert!(unchecked_hint(&words, "L:X", &TrialLine::Now(2.0)).is_none());
}

/// Every refusal has its words, the four the sketch lacked included; the same number twice at 0 on a name the add-on
/// can't check adds the add-on's own sentence (point 4).
#[test]
fn every_refusal_in_words() {
    let w = Words::english();
    let fw = words();
    let say =
        |name: &str, p: TypedProblem| problem_words(&w, "MSFS", &fw, name, &Problem::Typed(p));
    for p in [
        TypedProblem::NoName,
        TypedProblem::NameTooLong,
        TypedProblem::BadCharacter,
        TypedProblem::UnitTooLong,
        TypedProblem::BadWord,
        TypedProblem::WordTwice("Up".into()),
        TypedProblem::ValueTwice(1.5),
        TypedProblem::TooManyValues,
        TypedProblem::BadNumber,
        TypedProblem::Taken,
        TypedProblem::TooMany,
        TypedProblem::NotTaken,
        TypedProblem::TakesValue,
    ] {
        let text = say("X", p.clone());
        assert!(!text.is_empty() && !text.contains('{'), "{p:?}: {text}");
    }
    assert_eq!(
        say("X", TypedProblem::NameTooLong),
        "A name of 128 characters at most."
    );
    assert_eq!(
        say("X", TypedProblem::ValueTwice(1.5)),
        "1.5 twice: each value once."
    );
    assert_eq!(
        say("L:X", TypedProblem::ValueTwice(0.0)),
        "Both read 0. Did the lever move? Check the name."
    );
    assert_eq!(
        say("GEAR", TypedProblem::ValueTwice(0.0)),
        "0 twice: each value once.",
        "a name the add-on checks"
    );
    let form = |p| problem_words(&w, "MSFS", &fw, "X", &p);
    assert!(form(Problem::NoRows).starts_with("Add a row"));
    assert!(form(Problem::NotANumber).contains("120.5"));
    let refused = |r| refusal_words(&w, "MSFS", &fw, "X", &r);
    assert_eq!(
        refused(TypedRefusal::Clash {
            profile: "737 Gear".into(),
            clash: TypedClash::Name
        }),
        "\"737 Gear\" has its own copy of this name: a rename onto it isn't possible yet."
    );
    assert!(
        refused(TypedRefusal::Clash {
            profile: "737 Gear".into(),
            clash: TypedClash::Word("Up".into())
        })
        .contains("\"Up\"")
    );
    assert_eq!(
        refused(TypedRefusal::Problems(vec![TypedProblem::Taken])),
        "MSFS has this name already."
    );
    assert_eq!(refused(TypedRefusal::Failed("x".into())), "Not saved: x");
    let read_by = ["737 Gear".to_string(), "A320".to_string()];
    assert_eq!(
        bin_question(&w, "L:XMLVAR_Gear_Lever", &read_by).as_deref(),
        Some("L:XMLVAR_Gear_Lever is read by 737 Gear and A320. Remove it?")
    );
    assert_eq!(bin_question(&w, "X", &[]), None, "removed at once");
    assert!(read_by_words(&w, &read_by).is_some());
}

/// "Your readings" under the add-on's own: the divider once, a heading before a name with values (its words under it), the
/// pen and the bin on a one-line name.
#[test]
fn your_names_in_the_list() {
    use crate::model::{GameLine, GameName, NameCheck};
    use sidestick_core::input::{Control, InputRef};
    let line = |n: u16, name: GameName, yours: bool| GameLine {
        input: InputRef {
            device: msfs(),
            control: Control::Button(n),
        },
        name,
        check: NameCheck::There,
        label: None,
        plain: false,
        yours,
        unit: None,
    };
    let state = |s: &str, is: &str| GameName::State {
        state: s.into(),
        is: is.into(),
    };
    let own = line(0, GameName::Value("speed".into()), false);
    let alt = line(1, GameName::Number("ALT".into()), true);
    let up = line(2, state("L:GEAR", "Up"), true);
    let down = line(3, state("L:GEAR", "Down"), true);
    let flaps = line(4, state("L:FLAPS", "Full"), true);
    let lines = [
        Some(&own),
        None,
        Some(&alt),
        Some(&up),
        Some(&down),
        Some(&flaps),
    ];
    let p = places(&lines);
    assert_eq!(p[0], Place::default());
    assert_eq!(p[1], Place::default(), "a line with no game input");
    assert!(p[2].divider && p[2].tools.as_deref() == Some("ALT"));
    assert_eq!(p[3].heading.as_deref(), Some("L:GEAR"));
    assert!(p[3].word && !p[3].divider);
    assert!(
        p[4].heading.is_none() && p[4].word,
        "its second word: no heading again"
    );
    assert_eq!(p[5].heading.as_deref(), Some("L:FLAPS"));
}

mod catalogue {
    use super::*;
    use sidestick_core::game::catalogue::{Catalogue, Side};

    const FILE: &str = r#"
format = 1
sims = ["2020"]
docs = "https://example.org/"

[[category]]
name = "Gear"
page = "Gear.htm"
reads = [
  { name = "GEAR HANDLE POSITION", unit = "bool", settable = true },
  { name = "GEAR POSITION", unit = "enum", numbered = true },
]

[[category]]
name = "Engine"
page = "Engine.htm"
reads = [ { name = "GENERAL ENG RPM", unit = "rpm", numbered = true } ]
"#;

    pub(super) fn c() -> Catalogue {
        Catalogue::parse(FILE).unwrap()
    }

    #[test]
    fn empty_browses_typed_searches() {
        let c = c();
        assert_eq!(listed(&c, " ", None), Listed::Categories);
        assert_eq!(listed(&c, "", Some(1)), Listed::Category(1));
        // A category that's gone (another catalogue): the categories again.
        assert_eq!(listed(&c, "", Some(9)), Listed::Categories);
        let Listed::Hits { hits, more } = listed(&c, "gear", Some(1)) else {
            panic!("hits")
        };
        assert_eq!((hits.len(), more), (2, 0));
        assert_eq!(listed(&c, "L:XMLVAR_Gear_Lever", None), Listed::NotListed);
    }

    #[test]
    fn a_pick_fills_name_unit_and_a_yes_no() {
        let c = c();
        let mut form = Form::new(msfs());
        form.typed_by_hand(1.0, Some(&c));
        assert!(form.listing);
        form.pick(
            c.entry(c.find("gear handle position", Side::Reads).unwrap()),
            2.0,
            "No",
            "Yes",
        );
        assert_eq!(form.name, "GEAR HANDLE POSITION");
        assert_eq!(form.unit, "bool");
        assert!(form.advanced && !form.listing && !form.numbered);
        assert_eq!(form.reads, ReadsAs::Values);
        let def = form.check(|_| false).unwrap();
        assert_eq!(
            def.kind,
            TypedKind::Values(vec![
                TypedValue {
                    at: 0.0,
                    is: "No".into()
                },
                TypedValue {
                    at: 1.0,
                    is: "Yes".into()
                },
            ])
        );
        // Another kind's values are its maker's words: never filled, "Reads as" left as it is.
        let mut form = Form::new(msfs());
        form.pick(
            c.entry(c.find("GENERAL ENG RPM:1", Side::Reads).unwrap()),
            2.0,
            "No",
            "Yes",
        );
        assert_eq!(form.name, "GENERAL ENG RPM:1");
        assert!(form.numbered);
        assert_eq!(form.reads, ReadsAs::Number);
        assert!(form.rows.is_empty());
        // Typing again: the list opens; the hint stays only while it's still a numbered name.
        form.typed_by_hand(3.0, Some(&c));
        assert!(form.listing && form.numbered);
        form.name = "GENERAL ENG RPM".into();
        form.typed_by_hand(4.0, Some(&c));
        assert!(!form.numbered);
        // A number on a name that isn't a numbered one: no hint.
        form.name = "GEAR HANDLE POSITION:1".into();
        form.typed_by_hand(5.0, Some(&c));
        assert!(!form.numbered);
    }

    /// No catalogue (the fake, an add-on with no list, a list that failed to read): typing never opens a list, so the
    /// first Enter adds, the first Escape is the field's and leaving the field asks the game.
    #[test]
    fn no_catalogue_no_list() {
        let mut form = Form::new(msfs());
        form.name = "FAKE_LIGHTS".into();
        form.typed_by_hand(1.0, None);
        assert!(!form.listing && !form.numbered);
        form.name = "GENERAL ENG RPM:1".into();
        form.typed_by_hand(2.0, None);
        assert!(!form.listing && !form.numbered);
    }

    #[test]
    fn a_second_pick_changes_only_what_a_pick_filled() {
        let c = c();
        let handle = c.find("GEAR HANDLE POSITION", Side::Reads).unwrap();
        let rpm = c.find("GENERAL ENG RPM:1", Side::Reads).unwrap();
        // A yes/no, then a number: "A number" back, its rows gone.
        let mut form = Form::new(msfs());
        form.pick(c.entry(handle), 1.0, "No", "Yes");
        form.pick(c.entry(rpm), 2.0, "No", "Yes");
        assert_eq!(form.reads, ReadsAs::Number);
        assert!(form.rows.is_empty());
        // A yes/no whose word the user changed: theirs now, kept.
        let mut form = Form::new(msfs());
        form.pick(c.entry(handle), 1.0, "No", "Yes");
        form.rows[1].word = "Down".into();
        form.touched();
        form.pick(c.entry(rpm), 2.0, "No", "Yes");
        assert_eq!(form.reads, ReadsAs::Values);
        assert_eq!(form.rows[1].word, "Down");
        // A range the user set: a yes/no pick leaves it.
        let mut form = Form::new(msfs());
        form.reads = ReadsAs::Range;
        form.touched();
        form.pick(c.entry(handle), 1.0, "No", "Yes");
        assert_eq!(form.reads, ReadsAs::Range);
        assert!(form.rows.is_empty());
    }

    #[test]
    fn a_pick_while_editing_keeps_the_kind() {
        let c = c();
        // The pen on the lever: its words are renamed in every profile at Save, so a pick never replaces its rows.
        let mut form = Form::edit(msfs(), &lever());
        form.pick(
            c.entry(c.find("GEAR HANDLE POSITION", Side::Reads).unwrap()),
            1.0,
            "No",
            "Yes",
        );
        assert_eq!(form.name, "GEAR HANDLE POSITION");
        assert_eq!(form.unit, "bool");
        assert_eq!(form.rows.len(), 2);
        assert_eq!(form.rows[1].word, "Down");
        assert_eq!(form.rows[1].was.as_deref(), Some("Down"));
        assert!(form.words().iter().all(|(was, now)| was == now));
    }

    #[test]
    fn the_list_searches_once_per_change() {
        let c = c();
        let mut form = Form::new(msfs());
        form.name = "gear".into();
        let first = form.listed(&c);
        assert_eq!(form.listed(&c), first);
        form.name = "rpm".into();
        let Listed::Hits { hits, .. } = form.listed(&c) else {
            panic!("hits")
        };
        assert_eq!(c.entry(hits[0]).name, "GENERAL ENG RPM");
    }
}
