use sidestick_core::input::Control;
use sidestick_core::macros::Target;
use sidestick_core::output::{VJoyButton, VJoyId};

use super::*;

fn input(game: &str, n: u16) -> InputRef {
    InputRef {
        device: DeviceId::game(game),
        control: Control::Button(n),
    }
}

fn line(game: &str, n: u16, state: &str, is: &str, check: NameCheck, yours: bool) -> GameLine {
    GameLine {
        input: input(game, n),
        name: GameName::State {
            state: state.into(),
            is: is.into(),
        },
        check,
        label: None,
        plain: false,
        yours,
        unit: None,
    }
}

/// MSFS: its gear handle (Up, Down) and the user's lever (Up, Off, Down).
fn msfs() -> Vec<GameLine> {
    vec![
        line("msfs", 1, "GEAR", "Up", NameCheck::There, false),
        line("msfs", 2, "GEAR", "Down", NameCheck::There, false),
        line("msfs", 3, "L:LEVER", "Up", NameCheck::There, true),
        line("msfs", 4, "L:LEVER", "Off", NameCheck::There, true),
        line("msfs", 5, "L:LEVER", "Down", NameCheck::There, true),
    ]
}

fn rows(buttons: &[u16]) -> Vec<CycleRow> {
    (buttons.iter())
        .map(|&button| {
            CycleRow::tap(Target::VJoy(VJoyButton {
                device: VJoyId(1),
                button,
            }))
        })
        .collect()
}

fn buttons(rows: &[CycleRow]) -> Vec<u16> {
    (rows.iter())
        .map(|r| match r.click() {
            Some((Target::VJoy(b), _)) => b.button,
            _ => 0,
        })
        .collect()
}

fn lever(games: &[GameLine]) -> Followable {
    followables(games)
        .into_iter()
        .find(|f| f.state == "L:LEVER")
        .unwrap()
}

#[test]
fn the_inputs_with_values_in_their_order() {
    let all = followables(&msfs());
    assert_eq!(all.len(), 2);
    assert_eq!((all[0].state.as_str(), all[0].yours), ("GEAR", false));
    let words: Vec<&str> = all[1].values.iter().map(|(w, _)| w.as_str()).collect();
    assert_eq!(words, ["Up", "Off", "Down"]);
    assert_eq!(offered(&all, |_| true), all);
    assert!(shown(&all, None));
    // Installed but not in the profile (P22): nothing to pick either.
    let other = offered(&all, |d| d == DeviceId::game("xplane"));
    assert!(other.is_empty());
    assert!(!shown(&other, None));
    assert!(shown(&other, Some(&all[0])), "followed already");
    // An add-on not on this PC gives nothing to pick: no "Follows" line, unless the cycle follows it already.
    let away: Vec<GameLine> = (msfs().into_iter())
        .map(|mut g| {
            g.check = NameCheck::NotChecked;
            g
        })
        .collect();
    let all = followables(&away);
    assert!(offered(&all, |_| true).is_empty());
}

/// Dealt 1 for 1 in order; a drag moves the buttons, the values stay; a delete drops the last place's value.
#[test]
fn values_stay_with_their_places() {
    let games = msfs();
    let f = lever(&games);
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(&f));
    let all = followables(&games);
    assert_eq!(following(&r, &all, &games), Some(&f));
    let words = |r: &[CycleRow]| row_values(r, Some(&f), &games).unwrap();
    assert_eq!(
        words(&r),
        [
            RowValue::Value("Up".into()),
            RowValue::Value("Off".into()),
            RowValue::Value("Down".into())
        ]
    );
    move_row(&mut r, 2, 0);
    assert_eq!(buttons(&r), [23, 21, 22]);
    assert_eq!(words(&r)[0], RowValue::Value("Up".into()), "row 1 still Up");
    delete_row(&mut r, 0);
    assert_eq!(buttons(&r), [21, 22]);
    assert_eq!(
        words(&r),
        [RowValue::Value("Up".into()), RowValue::Value("Off".into())]
    );
    let l = levels(&r, Some(&f), &games);
    assert_eq!(l.unrowed, ["Down"], "yellow: Down has no row");
    assert!(!waits(&r));
    // Added back: the first value no row has.
    let next = next_value(&r, Some(&f));
    assert_eq!(next, Some(input("msfs", 5)));
    // Nothing followed: every tag gone.
    deal(&mut r, None);
    assert!(r.iter().all(|x| x.sets.is_none()));
    assert_eq!(following(&r, &all, &games), None);
}

/// More rows than values: the rows past the last say "no value", the editor's changes wait (Done grayed).
#[test]
fn rows_past_the_last_value_wait() {
    let games = msfs();
    let all = followables(&games);
    let gear = &all[0];
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(gear));
    assert_eq!(
        row_values(&r, Some(gear), &games).unwrap()[2],
        RowValue::NoValue
    );
    assert_eq!(levels(&r, Some(gear), &games).extra, 1);
    assert!(waits(&r));
    delete_row(&mut r, 1);
    assert!(!waits(&r), "two rows, two values");
    assert_eq!(levels(&r, Some(gear), &games), Levels::default());
}

/// A word removed from the user's name after: its row keeps it, gone (orange), never shifted; a new row takes the
/// first value no row has, none here.
#[test]
fn a_word_gone_stays_on_its_row() {
    let mut games = msfs();
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(&lever(&games)));
    games[3].check = NameCheck::Missing;
    let f = lever(&games);
    assert_eq!(
        row_values(&r, Some(&f), &games).unwrap(),
        [
            RowValue::Value("Up".into()),
            RowValue::Gone("Off".into()),
            RowValue::Value("Down".into())
        ]
    );
    let l = levels(&r, Some(&f), &games);
    assert_eq!(l.gone, [("Off".to_string(), 2)]);
    assert!(l.unrowed.is_empty() && l.extra == 0);
    assert_eq!(next_value(&r, Some(&f)), None, "every value has its row");
    assert!(!waits(&r), "saved: the engine never syncs on it");
    // Picked again: the values in order again, the third row past them.
    deal(&mut r, Some(&f));
    assert_eq!(levels(&r, Some(&f), &games).extra, 1);
}

/// Its add-on not on this PC: the cycle keeps its values and counts the presses (orange line).
#[test]
fn its_addon_away() {
    let games = msfs();
    let mut r = rows(&[21, 22]);
    deal(&mut r, Some(&followables(&games)[0]));
    let away: Vec<GameLine> = (games.into_iter())
        .map(|mut g| {
            g.check = NameCheck::NotChecked;
            g
        })
        .collect();
    let all = followables(&away);
    let f = following(&r, &all, &away).expect("still followed");
    assert!(levels(&r, Some(f), &away).away);
    assert_eq!(
        row_values(&r, Some(f), &away).unwrap()[1],
        RowValue::Value("Down".into())
    );
}

/// The lines under the list in words, the worst first, and the card's title with its first problem on hover.
#[test]
fn the_lines_and_the_card() {
    let w = Words::english();
    let games = msfs();
    let all = followables(&games);
    let gear = &all[0];
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(gear));
    let (lines, done) = lines(&w, &r, gear, "MSFS", &games);
    assert_eq!(lines.len(), 1);
    assert_eq!(lines[0].level, Level::Orange);
    assert!(lines[0].text.contains("remove a row"), "{}", lines[0].text);
    assert!(done.unwrap().contains("Remove a row first"));
    // Two rows on the lever: Down has no row (yellow); Done closes.
    let lever = lever(&games);
    let mut r = rows(&[21, 22]);
    deal(&mut r, Some(&lever));
    let (lines, done) = super::lines(&w, &r, &lever, "MSFS", &games);
    assert_eq!(done, None);
    assert_eq!(lines[0].level, Level::Yellow);
    assert_eq!(lines[0].title.as_deref(), Some("Down has no row:"));
    assert!(
        lines[0].words().starts_with("Down has no row: when"),
        "{}",
        lines[0].words()
    );
    // The card: its input's name, no problem (a yellow line isn't one).
    let tags: Vec<_> = r.iter().map(|x| x.sets).collect();
    let addons = [(DeviceId::game("msfs"), "MSFS".to_string())];
    let (follows, problem) = card(&w, &tags, &games, &addons).unwrap();
    assert_eq!((follows.as_str(), problem), ("follows L:LEVER", None));
    // Its word Off gone: the card's ⚠ says so.
    let mut gone = games.clone();
    gone[3].check = NameCheck::Missing;
    let (_, problem) = card(&w, &tags, &gone, &addons).unwrap();
    assert!(problem.unwrap().contains("MSFS's \"Your readings\""));
    assert_eq!(
        card(&w, &[None, None], &games, &addons),
        None,
        "counts the presses"
    );
}

/// Every word of the followed input gone (a name binned, a shared profile's name this PC lacks): still followed, each
/// row gone, the card's ⚠ (never read as "Nothing").
#[test]
fn every_word_gone_still_followed() {
    let mut games = msfs();
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(&lever(&games)));
    for g in &mut games[2..] {
        g.check = NameCheck::Missing;
    }
    let all = followables(&games);
    let f = following(&r, &all, &games).expect("still followed");
    assert!(f.values.is_empty());
    assert_eq!(levels(&r, Some(f), &games).gone.len(), 3);
    let tags: Vec<_> = r.iter().map(|x| x.sets).collect();
    let (_, problem) = card(&Words::english(), &tags, &games, &[]).unwrap();
    assert!(problem.is_some());
}

/// Every word gone: the line doesn't ask to pick the input again (the menu
/// no longer offers it); one value and two rows reads "has 1 value", not "1 values".
#[test]
fn the_lines_say_what_can_be_done() {
    let w = Words::english();
    let mut games = msfs();
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(&lever(&games)));
    for g in &mut games[2..] {
        g.check = NameCheck::Missing;
    }
    let all = followables(&games);
    let f = following(&r, &all, &games).unwrap();
    let (lines, _) = lines(&w, &r, f, "MSFS", &games);
    assert!(lines.iter().all(|l| !l.text.contains("again")), "{lines:?}");
    assert!(
        lines[0].text.contains("has no values left"),
        "{}",
        lines[0].text
    );
    // One value left (Up), three rows dealt afresh: two to remove, "1 value".
    let mut games = msfs();
    games[3].check = NameCheck::Missing;
    games[4].check = NameCheck::Missing;
    let f = lever(&games);
    deal(&mut r, Some(&f));
    let (lines, done) = super::lines(&w, &r, &f, "MSFS", &games);
    let extra = lines
        .iter()
        .find(|l| l.text.contains("remove 2 rows"))
        .unwrap();
    assert!(extra.text.contains("has 1 value,"), "{}", extra.text);
    assert!(done.unwrap().ends_with("has 1 value."));
}

/// A first row whose tag has no game line (not reachable from the GUI): the cycle
/// still follows the input the next tag names, that row reads "no value", never an empty word gone.
#[test]
fn a_tag_with_no_game_line() {
    let games = msfs();
    let all = followables(&games);
    let mut r = rows(&[21, 22, 23]);
    deal(&mut r, Some(&all[0]));
    r[0].sets = Some(input("msfs", 99));
    let f = following(&r, &all, &games).expect("the next tag's input");
    assert_eq!(f.state, "GEAR");
    assert_eq!(
        row_values(&r, Some(f), &games).unwrap()[0],
        RowValue::NoValue
    );
    assert!(levels(&r, Some(f), &games).gone.is_empty());
}
