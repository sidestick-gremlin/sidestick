use super::*;

fn ms(n: u64) -> Duration {
    Duration::from_millis(n)
}

/// The fake add-on's list, as the profile names some of it.
fn sc() -> (GameLink, GameInputs) {
    let mut link = GameLink::default();
    for line in [
        "hello 1 star-citizen",
        "value hull 0 100",
        "value fuel 0 1",
        "state gear retracted deploying deployed retracting",
    ] {
        link.line(line, ms(0)).unwrap();
    }
    let mut game = GameInputs::new("star-citizen");
    game.value("hull");
    game.state("gear", "deployed");
    game.state("gear", "retracted");
    (link, game)
}

/// What the profile's names get (the heartbeat aside: its own test).
fn fed(link: &GameLink, game: &GameInputs, now: Duration) -> (Feed, InputState) {
    let mut out = InputState::new();
    let feed = link.feed(game, game.controls(), now, &mut out);
    out.remove(&input(game, crate::game::ALIVE));
    out.remove(&input(game, crate::game::QUIET));
    (feed, out)
}

fn input(game: &GameInputs, control: Control) -> InputRef {
    InputRef {
        device: game.device,
        control,
    }
}

/// A profile reading only names the add-on doesn't have: the game is still there (its heartbeat), never a dropout.
#[test]
fn a_live_add_on_is_present_whatever_names_the_profile_reads() {
    let (link, _) = sc();
    let mut typo = GameInputs::new("star-citizen");
    typo.value("hul");
    let mut out = InputState::new();
    assert_eq!(
        link.feed(&typo, typo.controls(), ms(10), &mut out),
        Feed::Live
    );
    assert_eq!(out.len(), 1);
    assert!(out.contains_key(&input(&typo, crate::game::ALIVE)));
    let mut out = InputState::new();
    assert_eq!(
        link.feed(&typo, typo.controls(), LOST + ms(10), &mut out),
        Feed::Silent
    );
    assert!(out.is_empty(), "silent: nothing, the dropout");
}

#[test]
fn values_and_states_feed_what_the_profile_reads() {
    let (mut link, game) = sc();
    link.line("set hull 75", ms(10)).unwrap();
    link.line("set fuel 0.5", ms(10)).unwrap();
    link.line("set gear deployed", ms(10)).unwrap();
    let (feed, out) = fed(&link, &game, ms(20));
    assert_eq!(feed, Feed::Live);
    assert_eq!(
        out[&input(&game, Control::Value(1))],
        InputValue::Axis(0.5),
        "75 % of 0 … 100"
    );
    assert_eq!(
        out[&input(&game, Control::Button(1))],
        InputValue::Button(true)
    );
    assert_eq!(
        out[&input(&game, Control::Button(2))],
        InputValue::Button(false),
        "one at a time"
    );
    assert_eq!(
        out.len(),
        3,
        "fuel isn't read by the profile: not in the compared state"
    );
    link.line("set gear retracted", ms(30)).unwrap();
    let (_, out) = fed(&link, &game, ms(30));
    assert_eq!(
        out[&input(&game, Control::Button(1))],
        InputValue::Button(false)
    );
    assert_eq!(
        out[&input(&game, Control::Button(2))],
        InputValue::Button(true)
    );
}

#[test]
fn nothing_set_yet_feeds_nothing() {
    let (link, game) = sc();
    let (feed, out) = fed(&link, &game, ms(10));
    assert_eq!(feed, Feed::Live);
    assert!(out.is_empty());
}

#[test]
fn a_value_outside_its_range_is_clamped() {
    let (mut link, game) = sc();
    link.line("set hull 140", ms(0)).unwrap();
    let (_, out) = fed(&link, &game, ms(0));
    assert_eq!(out[&input(&game, Control::Value(1))], InputValue::Axis(1.0));
}

#[test]
fn no_heartbeat_for_a_second_is_silent_and_a_beat_brings_it_back() {
    let (mut link, game) = sc();
    link.line("set hull 50", ms(0)).unwrap();
    assert_eq!(fed(&link, &game, ms(999)).0, Feed::Live);
    let (feed, out) = fed(&link, &game, ms(1000));
    assert_eq!(feed, Feed::Silent, "a dropout (D15)");
    assert!(out.is_empty());
    link.line("beat", ms(1500)).unwrap();
    assert_eq!(
        fed(&link, &game, ms(1600)).1.len(),
        1,
        "back with its last values"
    );
    // Its stdout closed (crashed): the beats stop, so a dropout a second later; never "closed".
    link.eof();
    assert_eq!(link.take_closed(), None);
    assert_eq!(fed(&link, &game, ms(2500)).0, Feed::Silent);
}

#[test]
fn quiet_holds_the_last_values() {
    let (mut link, game) = sc();
    link.line("set hull 50", ms(0)).unwrap();
    link.line("quiet loading", ms(10)).unwrap();
    assert_eq!(link.quiet(), Some(Quiet::Loading));
    link.line("beat", ms(900)).unwrap();
    let (feed, out) = fed(&link, &game, ms(1200));
    assert_eq!(feed, Feed::Live, "alive: the add-on still beats");
    assert_eq!(out.len(), 1, "the last values hold");
    // Quiet is an input beside the heartbeat: a wait on the game freezes on it.
    let quiet = input(&game, crate::game::QUIET);
    let mut all = InputState::new();
    link.feed(&game, game.controls(), ms(1200), &mut all);
    assert_eq!(all.get(&quiet), Some(&InputValue::Button(true)));
    link.line("live", ms(1300)).unwrap();
    assert_eq!(link.quiet(), None);
    let mut all = InputState::new();
    link.feed(&game, game.controls(), ms(1300), &mut all);
    assert!(!all.contains_key(&quiet), "live: not quiet");
    link.line("quiet menu", ms(1400)).unwrap();
    assert_eq!(link.quiet(), Some(Quiet::Menu), "in the menus");
    assert!(link.line("quiet lunch", ms(1500)).is_err());
}

#[test]
fn closed_is_said_once_and_forgets_everything_until_a_new_hello() {
    let (mut link, game) = sc();
    link.line("set hull 50", ms(0)).unwrap();
    link.line("closed", ms(10)).unwrap();
    assert_eq!(link.take_closed(), Some(game.device));
    assert_eq!(link.take_closed(), None, "once");
    assert_eq!(fed(&link, &game, ms(20)).0, Feed::Silent);
    assert_eq!(link.line("set hull 50", ms(30)), Err(Refused::NoHello));
    // The game started again: its list again, values afresh.
    link.line("hello 1 star-citizen", ms(40)).unwrap();
    link.line("value hull 0 100", ms(40)).unwrap();
    let (feed, out) = fed(&link, &game, ms(50));
    assert_eq!(feed, Feed::Live);
    assert!(out.is_empty(), "nothing set since");
}

#[test]
fn a_new_hello_clears_what_was_said() {
    let (mut link, game) = sc();
    link.line("set hull 50", ms(0)).unwrap();
    link.line("hello 1 star-citizen", ms(10)).unwrap();
    assert_eq!(link.line("set hull 50", ms(10)), Err(Refused::NotDeclared));
    assert!(fed(&link, &game, ms(10)).1.is_empty());
}

#[test]
fn another_games_link_feeds_nothing_to_this_one() {
    let (link, _) = sc();
    let other = GameInputs::new("msfs");
    assert_eq!(fed(&link, &other, ms(0)).0, Feed::Silent);
}

#[test]
fn an_unknown_version_is_refused_until_a_known_one() {
    let (mut link, game) = sc();
    assert_eq!(
        link.line("hello 2 star-citizen", ms(0)),
        Err(Refused::Version(2))
    );
    assert_eq!(link.line("beat", ms(0)), Err(Refused::NoHello));
    assert_eq!(fed(&link, &game, ms(0)).0, Feed::Silent);
    assert_eq!(link.signature(), None);
    link.line("hello 1 star-citizen", ms(0)).unwrap();
    assert_eq!(link.signature(), Some("star-citizen"));
}

#[test]
fn bad_lines_are_refused_alone() {
    let (mut link, game) = sc();
    let long = format!("set hull {}", "1".repeat(MAX_LINE));
    let cases: Vec<(&str, Refused)> = vec![
        (&long, Refused::TooLong),
        ("set hull ½", Refused::TooLong),
        ("set hull NaN", Refused::BadNumber),
        ("set hull inf", Refused::BadNumber),
        ("set hull -inf", Refused::BadNumber),
        ("set hull lots", Refused::BadNumber),
        ("set wings 3", Refused::NotDeclared),
        ("set gear exploded", Refused::NotDeclared),
        ("value speed 10 10", Refused::BadNumber),
        ("value Speed 0 1", Refused::BadKey),
        ("value sp\u{0}eed 0 1", Refused::BadKey),
        ("value hull 0 1", Refused::TooMany),
        ("state lights on on", Refused::TooMany),
        ("state lights", Refused::Unknown),
        ("quiet bored", Refused::Unknown),
        ("beat now", Refused::Unknown),
        ("explode", Refused::Unknown),
        ("hello", Refused::Unknown),
    ];
    for (line, why) in cases {
        assert_eq!(link.line(line, ms(0)), Err(why.clone()), "{line}");
    }
    let long_key = format!("value {} 0 1", "k".repeat(65));
    assert_eq!(link.line(&long_key, ms(0)), Err(Refused::BadKey));
    // The link goes on.
    link.line("set hull 25", ms(0)).unwrap();
    assert_eq!(fed(&link, &game, ms(0)).1.len(), 1);
    assert_eq!(link.take_counts().1, 19, "each refused line counted");
}

#[test]
fn the_list_has_a_limit() {
    let mut link = GameLink::default();
    link.line("hello 1 big", ms(0)).unwrap();
    for i in 0..MAX_INPUTS {
        link.line(&format!("value v{i} 0 1"), ms(0)).unwrap();
    }
    assert_eq!(
        link.line("value one-more 0 1", ms(0)),
        Err(Refused::TooMany)
    );
    let values: Vec<String> = (0..=MAX_STATE_VALUES).map(|i| format!("s{i}")).collect();
    let mut link = GameLink::default();
    link.line("hello 1 big", ms(0)).unwrap();
    assert_eq!(
        link.line(&format!("state many {}", values.join(" ")), ms(0)),
        Err(Refused::TooMany)
    );
}

#[test]
fn empty_lines_and_extra_spaces_are_fine() {
    let (mut link, game) = sc();
    link.line("", ms(0)).unwrap();
    link.line("  set   hull  50  ", ms(0)).unwrap();
    assert_eq!(fed(&link, &game, ms(0)).1.len(), 1);
}

/// The run loop is woken only by what changes what is fed.
#[test]
fn only_a_change_is_news() {
    let (mut link, _) = sc();
    assert_eq!(link.take_news_at(), Some(ms(0)), "the hello");
    assert_eq!(link.line("set hull 50", ms(10)), Ok(true));
    assert_eq!(
        link.line("set hull 50", ms(20)),
        Ok(false),
        "the same value"
    );
    assert_eq!(link.line("set gear deployed", ms(30)), Ok(true));
    assert_eq!(link.line("set gear deployed", ms(40)), Ok(false));
    assert_eq!(
        link.take_news_at(),
        Some(ms(10)),
        "the oldest news not taken"
    );
    assert_eq!(link.take_news_at(), None);
    assert_eq!(link.line("beat", ms(500)), Ok(false));
    assert_eq!(
        link.line("quiet paused", ms(600)),
        Ok(false),
        "the values hold"
    );
    assert_eq!(link.line("live", ms(700)), Ok(false));
    assert_eq!(
        link.line("beat", ms(1600)),
        Ok(true),
        "ends a silence: fed again"
    );
    assert_eq!(link.line("closed", ms(1700)), Ok(true));
}

/// The list closes at the first `set` or `beat`: connected then, once; a declaration after is refused.
#[test]
fn the_list_closes_at_the_first_set_or_beat() {
    let mut link = GameLink::default();
    link.line("hello 1 star-citizen", ms(0)).unwrap();
    link.line("value hull 0 100", ms(0)).unwrap();
    assert!(!link.take_connected(), "still listing");
    assert_eq!(link.line("set hull 101 2", ms(0)), Err(Refused::Unknown));
    assert!(!link.take_connected(), "a refused line closes nothing");
    link.line("beat", ms(10)).unwrap();
    assert!(link.take_connected());
    assert!(!link.take_connected(), "once");
    assert_eq!(
        link.line("value shields 0 100", ms(20)),
        Err(Refused::ListClosed)
    );
    // A new hello lists again.
    link.line("hello 1 star-citizen", ms(30)).unwrap();
    link.line("value shields 0 100", ms(30)).unwrap();
}

/// The profile's names the add-on doesn't have (point 8), known once its list closed.
#[test]
fn missing_names_are_known_at_connect() {
    let mut link = GameLink::default();
    link.line("hello 1 star-citizen", ms(0)).unwrap();
    link.line("value hull 0 100", ms(0)).unwrap();
    link.line("state gear retracted deployed", ms(0)).unwrap();
    let mut game = GameInputs::new("star-citizen");
    game.value("hull");
    game.value("shields");
    game.state("gear", "deployed");
    game.state("gear", "extended");
    game.state("seat", "pilot");
    assert!(
        link.missing(&game, game.controls()).is_empty(),
        "nothing known before the list closed"
    );
    link.line("beat", ms(0)).unwrap();
    use crate::game::GameInput;
    assert_eq!(
        link.missing(&game, game.controls()),
        [
            GameInput::Value("shields"),
            GameInput::State {
                state: "gear",
                is: "extended"
            },
            GameInput::State {
                state: "seat",
                is: "pilot"
            },
        ]
    );
}

#[test]
fn another_version_is_kept_for_the_doctor() {
    let mut link = GameLink::default();
    assert_eq!(
        link.line("hello 2 star-citizen", ms(0)),
        Err(Refused::Version(2))
    );
    assert_eq!(link.other_version(), Some(2));
    link.line("hello 1 star-citizen", ms(0)).unwrap();
    assert_eq!(link.other_version(), None);
}

/// The device view's live lines: every value it knows, whatever the profile reads; nothing while silent.
#[test]
fn now_gives_every_value_known_by_name() {
    let (mut link, _) = sc();
    link.line("set hull 75", ms(10)).unwrap();
    link.line("set gear deployed", ms(10)).unwrap();
    let (values, states, numbers) = link.now(ms(20));
    assert_eq!(values, [("hull".to_string(), 0.5)]);
    assert_eq!(states, [("gear".to_string(), "deployed".to_string())]);
    assert!(numbers.is_empty(), "none set");
    assert_eq!(link.now(LOST + ms(20)), Default::default());
}

/// Seeded from the add-on's whole list (one numbering, the GUI's and the engine's), only what the profile reads is fed
/// and checked for missing names.
#[test]
fn only_what_the_profile_reads_is_fed() {
    let (mut link, _) = sc();
    let mut game = GameInputs::new("star-citizen");
    for name in ["hull", "fuel"] {
        game.value(name);
    }
    for is in [
        "retracted",
        "deploying",
        "deployed",
        "retracting",
        "extended",
    ] {
        game.state("gear", is);
    }
    link.line("set hull 75", ms(10)).unwrap();
    link.line("set fuel 0.5", ms(10)).unwrap();
    link.line("set gear deployed", ms(10)).unwrap();
    let hull = game.value("hull");
    let deployed = game.state("gear", "deployed");
    let extended = game.state("gear", "extended");
    let reads = [hull.control, deployed.control];
    let mut out = InputState::new();
    assert_eq!(link.feed(&game, reads, ms(20), &mut out), Feed::Live);
    out.remove(&input(&game, crate::game::ALIVE));
    assert_eq!(out.len(), 2, "the hull and gear deployed only: {out:?}");
    assert_eq!(out[&hull], InputValue::Axis(0.5));
    assert_eq!(out[&deployed], InputValue::Button(true));
    // Nothing read: the heartbeat alone.
    let mut out = InputState::new();
    assert_eq!(link.feed(&game, [], ms(20), &mut out), Feed::Live);
    assert_eq!(out.len(), 1);
    // "extended" isn't in the add-on's list: missing only once the profile reads it.
    assert!(link.missing(&game, reads).is_empty());
    use crate::game::GameInput;
    assert_eq!(
        link.missing(&game, [hull.control, extended.control]),
        [GameInput::State {
            state: "gear",
            is: "extended"
        }]
    );
}

/// A number: declared with its unit, any finite value (never clamped), fed in its unit; another unit than the
/// profile's list file says is a missing name, never fed.
#[test]
fn a_number_is_fed_in_its_unit() {
    let mut link = GameLink::default();
    for line in [
        "hello 1 msfs",
        "number airspeed knots",
        "number altitude feet",
        "set airspeed 251.5",
    ] {
        link.line(line, ms(0)).unwrap();
    }
    assert_eq!(link.line("set altitude 45000", ms(0)), Ok(true));
    assert_eq!(link.line("set altitude 45000", ms(0)), Ok(false), "no news");
    assert!(link.line("set airspeed nan", ms(0)).is_err());
    let mut game = GameInputs::new("msfs");
    let speed = game.number("airspeed");
    let alt = game.number("altitude");
    game.numbers[1].unit = Some("meters".into());
    let mut out = InputState::new();
    link.feed(&game, game.controls(), ms(10), &mut out);
    assert_eq!(out.get(&speed), Some(&InputValue::Number(251.5)));
    assert_eq!(out.get(&alt), None, "feet, the profile expects meters");
    use crate::game::GameInput;
    assert_eq!(
        link.missing(&game, game.controls()),
        [GameInput::Number("altitude")]
    );
    assert!(
        link.line("number late knots", ms(20)).is_err(),
        "the list closed"
    );
}

/// The three names of the user's of "Type a name" (IDEAS.md): a lever's values, a range, a plain number.
fn typed() -> Vec<crate::game::typed::TypedName> {
    use crate::game::typed::{TypedKind, TypedName, TypedValue};
    let words = ["Up", "Off", "Down"];
    vec![
        TypedName::new(
            "L:XMLVAR_Gear_Lever",
            None,
            TypedKind::Values(
                (words.iter().zip(0..))
                    .map(|(is, at)| TypedValue {
                        at: f64::from(at),
                        is: (*is).into(),
                    })
                    .collect(),
            ),
        ),
        TypedName::new(
            "L:Shield",
            Some("percent over 100"),
            TypedKind::Range { min: 0.0, max: 1.0 },
        ),
        TypedName::new("TURB ENG N1:1", Some("Percent"), TypedKind::Plain),
    ]
}

/// The link asks for each name once, under a key of its own, and forgets one gone; a change of values only says nothing,
/// a change of unit asks again under a new key.
#[test]
fn names_of_the_users_are_watched_and_forgotten() {
    let (mut link, _) = sc();
    let mut names = typed();
    assert_eq!(
        link.sync(&names),
        [
            "watch typed-1 L:XMLVAR_Gear_Lever|",
            "watch typed-2 L:Shield|percent over 100",
            "watch typed-3 TURB ENG N1:1|Percent",
        ]
    );
    assert!(link.sync(&names).is_empty(), "once");
    if let crate::game::typed::TypedKind::Values(v) = &mut names[0].kind {
        v[2].at = 3.0;
    }
    assert!(
        link.sync(&names).is_empty(),
        "the values are SideStick's alone"
    );
    names[2].unit = Some("percent over 100".into());
    names.remove(1);
    assert_eq!(
        link.sync(&names),
        [
            "forget typed-2",
            "forget typed-3",
            "watch typed-4 TURB ENG N1:1|percent over 100",
        ]
    );
    assert_eq!(
        link.watch_lines().len(),
        2,
        "a new run of the add-on asks for both"
    );
}

/// The "+ Add…" form's name, asked before it's saved: its own key, never fed nor orange, asked again by a new run of the
/// add-on, its reading cleared by a `hello`; a new name forgets the one before, None forgets it.
#[test]
fn the_forms_name_is_tried_apart() {
    use super::TrialNow;
    let (mut link, game) = sc();
    let names = typed();
    link.sync(&names[..1]);
    assert_eq!(link.trial(), None);
    assert_eq!(
        link.try_name(Some(&names[2])),
        ["watch typed-2 TURB ENG N1:1|Percent"]
    );
    assert!(link.try_name(Some(&names[2])).is_empty(), "once");
    assert_eq!(
        link.trial(),
        Some(("TURB ENG N1:1", Some("Percent"), TrialNow::Asked))
    );
    assert_eq!(
        link.line("set typed-2 87.5", ms(10)),
        Ok(false),
        "never fed: no wake"
    );
    assert_eq!(
        link.trial(),
        Some(("TURB ENG N1:1", Some("Percent"), TrialNow::Reading(87.5)))
    );
    let (_, out) = fed(&link, &game, ms(20));
    assert!(out.is_empty(), "{out:?}");
    assert_eq!(link.line("unknown typed-2", ms(30)), Ok(false));
    assert_eq!(
        link.trial(),
        Some(("TURB ENG N1:1", Some("Percent"), TrialNow::Unknown))
    );
    assert!(link.unknown().is_empty(), "never orange");
    assert_eq!(link.watch_lines().len(), 2, "a new run asks for it too");
    link.line("hello 1 star-citizen", ms(40)).unwrap();
    assert_eq!(
        link.trial(),
        Some(("TURB ENG N1:1", Some("Percent"), TrialNow::Asked)),
        "cleared, kept"
    );
    assert_eq!(
        link.try_name(Some(&names[1])),
        ["forget typed-2", "watch typed-3 L:Shield|percent over 100"]
    );
    assert_eq!(link.try_name(None), ["forget typed-3"]);
    assert!(link.try_name(None).is_empty());
    assert_eq!(link.trial(), None);
    // A late answer to a forgotten key: nothing.
    assert_eq!(link.line("set typed-2 1", ms(50)), Ok(false));
    // What the wire can't carry is never asked; the one before is forgotten.
    link.try_name(Some(&names[1]));
    let bad =
        crate::game::typed::TypedName::new("L:A|B", None, crate::game::typed::TypedKind::Plain);
    assert_eq!(link.try_name(Some(&bad)), ["forget typed-4"]);
    assert_eq!(link.trial(), None);
}

/// Each reading fed as its kind: the lever's word (none while it moves), the range in -1 … 1, the number as it is; kept
/// through a `hello` (readings cleared), "unknown" said once.
#[test]
fn names_of_the_users_are_fed_as_their_kind() {
    let (mut link, mut game) = sc();
    let names = typed();
    for t in &names {
        game.add_typed(t, true);
    }
    link.sync(&names);
    for line in ["set typed-1 2", "set typed-2 0.25", "set typed-3 87.5"] {
        assert_eq!(link.line(line, ms(10)), Ok(true), "{line}");
    }
    let gear = |is| {
        game.input_of(&crate::game::GameInput::State {
            state: "L:XMLVAR_Gear_Lever",
            is,
        })
        .unwrap()
    };
    let shield = game
        .input_of(&crate::game::GameInput::Value("L:Shield"))
        .unwrap();
    let n1 = game
        .input_of(&crate::game::GameInput::Number("TURB ENG N1:1"))
        .unwrap();
    let (_, out) = fed(&link, &game, ms(20));
    assert_eq!(out.get(&gear("Down")), Some(&InputValue::Button(true)));
    assert_eq!(out.get(&gear("Up")), Some(&InputValue::Button(false)));
    assert_eq!(out.get(&shield), Some(&InputValue::Axis(-0.5)));
    assert_eq!(out.get(&n1), Some(&InputValue::Number(87.5)));
    link.line("set typed-1 1.5", ms(30)).unwrap();
    let (_, out) = fed(&link, &game, ms(40));
    for is in ["Up", "Off", "Down"] {
        assert_eq!(
            out.get(&gear(is)),
            Some(&InputValue::Button(false)),
            "moving: {is}"
        );
    }
    let (_, states, numbers) = link.now(ms(40));
    assert!(states.iter().all(|(n, _)| n != "L:XMLVAR_Gear_Lever"));
    assert!(numbers.contains(&("TURB ENG N1:1".into(), 87.5)));
    assert!(link.missing(&game, game.controls()).is_empty());
    assert_eq!(link.line("unknown typed-3", ms(50)), Ok(true));
    assert_eq!(link.line("unknown typed-3", ms(50)), Ok(false), "said once");
    assert_eq!(link.unknown(), ["TURB ENG N1:1"]);
    let (_, out) = fed(&link, &game, ms(50));
    assert_eq!(out.get(&n1), None, "never fed while unknown");
    // Another aircraft has it (no `hello`): read again, no longer unknown.
    assert_eq!(link.line("set typed-3 88", ms(55)), Ok(true));
    assert!(link.unknown().is_empty());
    assert_eq!(
        fed(&link, &game, ms(55)).1.get(&n1),
        Some(&InputValue::Number(88.0))
    );
    assert_eq!(link.line("unknown typed-3", ms(56)), Ok(true));
    assert_eq!(
        link.line("set typed-99 1", ms(56)),
        Ok(false),
        "forgotten since: silent"
    );
    assert_eq!(
        link.line("unknown typed-99", ms(50)),
        Ok(false),
        "forgotten since"
    );
    // A new run of the game: the names kept, their readings and "unknown" gone until said again.
    link.line("hello 1 star-citizen", ms(60)).unwrap();
    link.line("beat", ms(60)).unwrap();
    assert!(link.unknown().is_empty());
    let (_, out) = fed(&link, &game, ms(70));
    assert_eq!(out.get(&n1), None);
    assert_eq!(link.line("set typed-3 90", ms(70)), Ok(true));
    link.line("closed", ms(80)).unwrap();
    assert_eq!(link.watch_lines().len(), 3, "kept through closed");
    assert!(link.sync(&names).is_empty());
}

/// A name the profile reads as another kind than its definition, or a word it hasn't: missing, never fed. An add-on
/// declaring a key of SideStick's is refused.
#[test]
fn a_name_of_the_users_read_otherwise_is_missing() {
    let (mut link, mut game) = sc();
    link.sync(&typed());
    link.line("set typed-2 1", ms(10)).unwrap();
    let as_number = game.number("L:Shield");
    let sideways = game.state("L:XMLVAR_Gear_Lever", "Sideways");
    let missing = link.missing(&game, [as_number.control, sideways.control]);
    assert_eq!(missing.len(), 2);
    let (_, out) = fed(&link, &game, ms(20));
    assert_eq!(out.get(&as_number), None);
    let mut fresh = GameLink::default();
    fresh.line("hello 1 star-citizen", ms(0)).unwrap();
    assert_eq!(fresh.line("value typed-1 0 1", ms(0)), Err(Refused::BadKey));
}

/// A cycle synced to the game (step 5) whose rows' tags are the profile's only read of a name of the user's: the profile
/// reads them ([`crate::profile::Profile::game_reads`]), so they're fed, the lever's word on, none while it moves.
#[test]
fn a_cycles_tags_alone_are_fed() {
    let (mut link, mut game) = sc();
    let names = typed();
    for t in &names {
        game.add_typed(t, true);
    }
    link.sync(&names);
    let row = |n: u16, is: &str| {
        format!(
            "  {{ steps = [{{ vjoy = 1, button = {n} }}], sets = {{ game = \"star-citizen\", state = \"L:XMLVAR_Gear_Lever\", is = \"{is}\" }} }},\n"
        )
    };
    let text = format!(
        "format = 1\n[profile]\nname = \"Gear\"\n\n[[game]]\nname = \"star-citizen\"\n\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n[[stack.action]]\nrows = [\n{}{}{}]\n",
        row(21, "Up"),
        row(22, "Off"),
        row(23, "Down")
    );
    let p = crate::config::parse_profile_seeded(&text, std::slice::from_ref(&game)).unwrap();
    let reads: Vec<Control> = (p.game_reads().into_iter())
        .filter(|i| i.device == game.device)
        .map(|i| i.control)
        .collect();
    assert_eq!(reads.len(), 3, "the three tags, nothing else");
    let crate::profile::ActionKind::Cycle { rows } = &p.stacks[0].actions[0].kind else {
        unreachable!()
    };
    let on = |out: &InputState| -> Vec<bool> {
        rows.iter()
            .map(|r| out.get(&r.sets.unwrap()) == Some(&InputValue::Button(true)))
            .collect()
    };
    link.line("set typed-1 1", ms(10)).unwrap();
    let mut out = InputState::new();
    link.feed(&game, reads.iter().copied(), ms(20), &mut out);
    assert_eq!(on(&out), [false, true, false], "Off");
    link.line("set typed-1 1.5", ms(30)).unwrap();
    let mut out = InputState::new();
    link.feed(&game, reads.iter().copied(), ms(40), &mut out);
    assert_eq!(on(&out), [false, false, false], "moving");
    assert!(link.missing(&game, reads.iter().copied()).is_empty());
}

/// Output to the game: a command its game doesn't know is said once (`unknown <key>`, checked at connect), forgotten
/// by a new `hello`; commands go out once its list is said, not while quiet nor after `closed`.
#[test]
fn an_unknown_command_and_when_commands_go_out() {
    let (mut link, _) = sc();
    assert!(!link.takes_commands(ms(5)), "its list not said yet");
    link.line("beat", ms(10)).unwrap();
    assert!(link.takes_commands(ms(20)));
    assert!(
        !link.takes_commands(ms(10) + LOST),
        "silent: a hung add-on would play it late"
    );
    assert_eq!(link.line("unknown gear_toggle", ms(20)), Ok(true));
    assert_eq!(
        link.line("unknown gear_toggle", ms(30)),
        Ok(false),
        "said once"
    );
    assert_eq!(link.unknown_commands(), ["gear_toggle"]);
    assert!(link.line("unknown GEAR", ms(40)).is_err(), "not a key");
    link.line("quiet paused", ms(50)).unwrap();
    assert!(link.takes_commands(ms(55)), "quiet takes it (K12, agreed)");
    link.line("closed", ms(60)).unwrap();
    assert!(!link.takes_commands(ms(65)), "closed");
    link.line("hello 1 star-citizen", ms(70)).unwrap();
    assert!(link.unknown_commands().is_empty(), "a new hello clears it");
    let command = crate::game::command::GameCommand::new("star-citizen", "gear_toggle").unwrap();
    assert_eq!(command.send_line(), "send gear_toggle");
}

/// Its stdout closed (it died): no command goes out from then, though its last heartbeat still counts (a press in that
/// second was counted sent and lost); a new `hello` takes them again.
#[test]
fn no_command_after_its_end() {
    let (mut link, _) = sc();
    link.line("beat", ms(10)).unwrap();
    assert!(link.takes_commands(ms(20)));
    link.eof();
    assert!(link.alive(ms(30)), "its heartbeat still counts");
    assert!(!link.takes_commands(ms(30)), "ended: dropped, counted");
    link.line("hello 1 star-citizen", ms(40)).unwrap();
    link.line("beat", ms(50)).unwrap();
    assert!(link.takes_commands(ms(60)), "started again");
}

/// The user's own values: named once under a key, an axis's ends after it and again when they change, never forgotten;
/// beside a reading of the same name; told again to a new run.
#[test]
fn own_values_are_named_with_their_ends() {
    use crate::game::own::{MAX_OWN, UsedFor, UserValue};
    use crate::game::value::Amount;
    let (mut link, _) = sc();
    let button = UserValue {
        used_for: Some(UsedFor::Button),
        ..UserValue::new("L:XMLVAR_Gear_Lever")
    };
    let axis = |high: f64| UserValue {
        used_for: Some(UsedFor::Axis),
        low: Amount::new(0.0),
        high: Amount::new(high),
        ..UserValue::new("COWLFLAP1_SET")
    };
    link.sync(&typed()[..1]);
    let both = [
        "value typed-2 L:XMLVAR_Gear_Lever",
        "value typed-3 COWLFLAP1_SET",
        "ends typed-3 0 16383 0",
    ];
    assert_eq!(link.sync_own(&[button.clone(), axis(16383.0)]), both);
    assert!(link.sync_own(&[button, axis(16383.0)]).is_empty(), "once");
    assert_eq!(link.sync_own(&[axis(100.0)]), ["ends typed-3 0 100 0"]);
    assert_eq!(link.own_key("cowlflap1_set"), Some(("typed-3", false)));
    assert_eq!(link.line("unknown typed-3", ms(10)), Ok(true));
    assert_eq!(link.line("unknown typed-3", ms(10)), Ok(false), "said once");
    assert_eq!(link.own_key("COWLFLAP1_SET"), Some(("typed-3", true)));
    assert_eq!(link.unknown(), ["COWLFLAP1_SET"]);
    // An axis of ours, its key the event's name in lower case, is never the user's.
    assert_eq!(link.own_axis_key("COWLFLAP1_SET"), Some("typed-3"));
    assert_eq!(link.own_axis_key("cowlflap1_set"), None);
    // The reading of the same name goes on.
    assert_eq!(link.line("set typed-1 2", ms(20)), Ok(true));
    link.line("hello 1 star-citizen", ms(30)).unwrap();
    assert_eq!(link.own_key("COWLFLAP1_SET"), Some(("typed-3", false)));
    assert_eq!(
        link.watch_lines(),
        [
            "watch typed-1 L:XMLVAR_Gear_Lever|",
            "value typed-2 L:XMLVAR_Gear_Lever",
            "value typed-3 COWLFLAP1_SET",
            "ends typed-3 0 100 0",
        ]
    );
    let many: Vec<UserValue> = (0..MAX_OWN)
        .map(|i| UserValue::new(&format!("V{i}")))
        .collect();
    assert_eq!(link.sync_own(&many).len(), MAX_OWN - 2, "64 at most");
    assert_eq!(link.own_no_room(), ["V62", "V63"]);
    link.sync_own(&many);
    assert_eq!(link.own_no_room().len(), 2, "said once each");
}
