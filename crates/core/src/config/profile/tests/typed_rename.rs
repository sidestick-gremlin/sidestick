//! A name of the user's renamed or edited on this PC ("Type a name" point 8): whatever reads it follows, in the
//! profile's numbering; the file says the new name and words.

use super::*;
use crate::config::parse_profile_seeded;
use crate::game::typed::{TypedKind, TypedName, TypedValue};
use crate::game::{GameInputs, TypedClash};

const STICK: &str = "00000000-0000-0000-0000-000000000001";

fn lever(name: &str, words: &[&str]) -> TypedName {
    TypedName::new(
        name,
        None,
        TypedKind::Values(
            (words.iter().zip(0..))
                .map(|(w, at)| TypedValue {
                    at: f64::from(at),
                    is: (*w).into(),
                })
                .collect(),
        ),
    )
}

fn seed(names: &[TypedName]) -> GameInputs {
    let mut g = GameInputs::new("msfs");
    for t in names {
        g.add_typed(t, true);
    }
    g
}

/// The 737's gear lever: an LED on Down, a joystick button only while it's Up.
fn gear(name: &str) -> String {
    header(&format!(
        "[[game]]\nname = \"msfs\"\n\n\
         [[stack]]\nfrom = {{ game = \"msfs\", state = \"{name}\", is = \"Down\" }}\n\
         [[stack.action]]\nto = {{ device = \"{STICK}\", led = \"onboard:1\", color = \"green\" }}\n\
         [[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n\
         [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\
         when = [{{ game = \"msfs\", state = \"{name}\", is = \"Off\" }}]\n"
    ))
}

#[test]
fn a_renamed_name_and_word_follow_in_the_profile() {
    let old = lever("L:XMLVAR_Gear_Levr", &["Up", "Off", "Down"]);
    let new = lever("L:XMLVAR_Gear_Lever", &["Up", "Neutral", "Down"]);
    let mut p =
        parse_profile_seeded(&gear(&old.name), &[seed(std::slice::from_ref(&old))]).unwrap();
    let before = p.stacks.iter().map(|s| s.input).collect::<Vec<_>>();
    let words = [("Off".to_string(), "Neutral".to_string())];
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &words), Ok(true));
    assert_eq!(
        p.stacks.iter().map(|s| s.input).collect::<Vec<_>>(),
        before,
        "the numbers kept"
    );
    let written = write_profile(&p);
    assert!(!written.contains("Levr"), "{written}");
    assert!(written.contains("state = \"L:XMLVAR_Gear_Lever\", is = \"Down\""));
    assert!(written.contains("state = \"L:XMLVAR_Gear_Lever\", is = \"Neutral\""));
    assert!(
        written.contains("name = \"L:XMLVAR_Gear_Lever\""),
        "its copy, new"
    );
    // Read again with this PC's names as they are now: the same profile, written the same.
    let again = parse_profile_seeded(&written, &[seed(std::slice::from_ref(&new))]).unwrap();
    assert_eq!(write_profile(&again), written);
    assert_eq!(again.stacks.len(), 2);
    let g = &again.games[0];
    assert!(g.typed(&new.name).is_some_and(|t| t.here));
}

#[test]
fn a_profile_not_reading_the_name_is_left_alone() {
    let old = lever("L:A", &["Up", "Down"]);
    let other = lever("L:B", &["Up", "Down"]);
    let mut p = parse_profile_seeded(&gear(&other.name), &[seed(&[old.clone(), other])]).unwrap();
    let was = p.clone();
    let new = lever("L:C", &["Up", "Down"]);
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &[]), Ok(false));
    assert_eq!(p, was);
    assert_eq!(p.rename_typed("dcs", &old.name, &new, &[]), Ok(false));
}

/// Renamed onto a name the profile carries its own copy of (a shared profile), refused for now:
/// merging two inputs is the swap's.
#[test]
fn a_name_the_profile_carries_its_own_copy_of_is_refused() {
    let old = lever("L:A", &["Up", "Off", "Down"]);
    let text = format!(
        "{}[[typed]]\ngame = \"msfs\"\nname = \"L:B\"\n\n\
         [[stack]]\nfrom = {{ game = \"msfs\", number = \"L:B\" }}\n",
        gear(&old.name)
    );
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    let was = p.clone();
    let new = lever("L:B", &["Up", "Off", "Down"]);
    assert_eq!(
        p.rename_typed("msfs", &old.name, &new, &[]),
        Err(TypedClash::Name)
    );
    assert_eq!(p, was, "nothing changed");
}

/// A word removed: read, it stays (orange) and no other word may take it; not read, another may.
#[test]
fn a_removed_word_stays_while_read() {
    let old = lever("L:A", &["Up", "Off", "Down"]);
    let words = [("Up".to_string(), "Off".to_string())];
    // Off read by the condition: Up renamed to Off would make two inputs one.
    let mut p =
        parse_profile_seeded(&gear(&old.name), &[seed(std::slice::from_ref(&old))]).unwrap();
    let was = p.clone();
    let new = lever("L:A", &["Off", "Down"]);
    assert_eq!(
        p.rename_typed("msfs", &old.name, &new, &words),
        Err(TypedClash::Word("Off".into()))
    );
    assert_eq!(p, was);
    // Case aside, as the form compares words: Up renamed to OFF clashes with the Off it reads.
    let shout = [("Up".to_string(), "OFF".to_string())];
    assert_eq!(
        p.rename_typed("msfs", &old.name, &lever("L:A", &["OFF", "Down"]), &shout),
        Err(TypedClash::Word("Off".into()))
    );
    assert_eq!(p, was);
    // Off removed and read, nothing renamed onto it: kept, the file still says it (shown missing).
    let removed = lever("L:A", &["Up", "Down"]);
    assert_eq!(p.rename_typed("msfs", &old.name, &removed, &[]), Ok(true));
    assert!(write_profile(&p).contains("is = \"Off\""));
    // Off not read (the condition reads Up): Up renamed to Off takes it.
    let text = gear(&old.name).replace("is = \"Off\"", "is = \"Up\"");
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &words), Ok(true));
    let written = write_profile(&p);
    assert!(
        written.contains("is = \"Off\"") && !written.contains("is = \"Up\""),
        "{written}"
    );
    let again = parse_profile_seeded(&written, &[seed(&[new])]).unwrap();
    assert_eq!(write_profile(&again), written);
}

/// A plain number with a zone on it: the zone follows, the unit is the new one.
#[test]
fn a_renamed_number_keeps_its_zones() {
    let old = TypedName::new("L:Fuel", None, TypedKind::Plain);
    let new = TypedName::new("L:FUEL_QTY", Some("gallons"), TypedKind::Plain);
    let text = header(
        "[[stack]]\nfrom = { game = \"msfs\", number = \"L:Fuel\" }\n\
         [[stack.action]]\nzone = { id = \"z1\", name = \"Low fuel\", at_most = 10, unit = \"number\" }\n",
    );
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &[]), Ok(true));
    let written = write_profile(&p);
    assert!(written.contains("number = \"L:FUEL_QTY\""), "{written}");
    assert!(written.contains("Low fuel"));
    assert_eq!(p.games[0].numbers[0].unit.as_deref(), Some("gallons"));
}

/// Read only by a game state's `used_for` (no stack, no condition): still read, so it follows.
#[test]
fn a_name_read_only_by_a_game_state_follows() {
    let old = lever("L:A", &["Up", "Down"]);
    let new = lever("L:B", &["Up", "Down"]);
    let text = header(
        "[[game]]\nname = \"msfs\"\n\n\
         [[game_state]]\nid = \"m2\"\nname = \"Gear down\"\n\
         used_for = [{ game = \"msfs\", state = \"L:A\", is = \"Down\" }]\n",
    );
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    assert!(p.reads_typed("msfs", "L:A"));
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &[]), Ok(true));
    let written = write_profile(&p);
    assert!(
        written.contains("state = \"L:B\", is = \"Down\""),
        "{written}"
    );
    assert!(!written.contains("L:A"), "{written}");
}

/// Two words nothing reads, removed: both lose their word (never written), the round trip holds.
#[test]
fn two_unread_words_removed_leave_nothing_behind() {
    let old = lever("L:A", &["Up", "Off", "Mid", "Down"]);
    let new = lever("L:A", &["Up", "Down"]);
    let mut p = parse_profile_seeded(
        &gear(&old.name).replace("is = \"Off\"", "is = \"Up\""),
        &[seed(std::slice::from_ref(&old))],
    )
    .unwrap();
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &[]), Ok(true));
    let written = write_profile(&p);
    assert!(
        !written.contains("Off") && !written.contains("Mid"),
        "{written}"
    );
    assert!(!written.contains("is = \"\""), "{written}");
    let again = parse_profile_seeded(&written, &[seed(&[new])]).unwrap();
    assert_eq!(write_profile(&again), written);
}

/// A name of the user's read only by a cycle's tags (step 5): the profile reads it, and a rename of it and of a word
/// follows into the rows' `sets`.
#[test]
fn a_rename_follows_into_a_cycles_tags() {
    let old = lever("L:LEVR", &["Up", "Off", "Down"]);
    let new = lever("L:LEVER", &["Up", "Middle", "Down"]);
    let row = |n: u16, is: &str| {
        format!(
            "  {{ steps = [{{ vjoy = 1, button = {n} }}], sets = {{ game = \"msfs\", state = \"{}\", is = \"{is}\" }} }},\n",
            old.name
        )
    };
    let text = header(&format!(
        "[[game]]\nname = \"msfs\"\n\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = 1 }}\n[[stack.action]]\nrows = [\n{}{}{}]\n",
        row(21, "Up"),
        row(22, "Off"),
        row(23, "Down")
    ));
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    assert!(p.reads_typed("msfs", &old.name), "a cycle's tags read it");
    let words = [("Off".to_string(), "Middle".to_string())];
    assert_eq!(p.rename_typed("msfs", &old.name, &new, &words), Ok(true));
    let written = write_profile(&p);
    assert!(!written.contains("LEVR"), "{written}");
    assert!(
        written.contains("sets = { game = \"msfs\", state = \"L:LEVER\", is = \"Middle\" }"),
        "{written}"
    );
}

/// Refused even when the profile doesn't read the old name, else this PC's definition would silently win over its copy
/// there.
#[test]
fn a_copy_of_the_new_name_is_refused_unread_old_name_or_not() {
    let old = lever("L:A", &["Up", "Down"]);
    let text = header(
        "[[game]]\nname = \"msfs\"\n\n[[typed]]\ngame = \"msfs\"\nname = \"L:B\"\n\n\
         [[stack]]\nfrom = { game = \"msfs\", number = \"L:B\" }\n",
    );
    let mut p = parse_profile_seeded(&text, &[seed(std::slice::from_ref(&old))]).unwrap();
    assert!(!p.reads_typed("msfs", &old.name));
    let was = p.clone();
    assert_eq!(
        p.rename_typed("msfs", &old.name, &lever("L:B", &["Up", "Down"]), &[]),
        Err(TypedClash::Name)
    );
    assert_eq!(p, was);
    assert_eq!(
        p.rename_typed("msfs", &old.name, &lever("L:C", &["Up", "Down"]), &[]),
        Ok(false),
        "another name: left alone"
    );
}
