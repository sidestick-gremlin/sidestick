//! Conditions.

use super::*;

fn with_when(when: &str) -> String {
    format!(
        "format = 1\n[profile]\nname = \"t\"\n\n[[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n{when}\n\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
    )
}

#[test]
fn conditions_are_read_and_written() {
    use crate::condition::HatDirection;
    let text = with_when(&format!(
        "when_any = [\n  {{ device = \"{DEV}\", button = 2, not = true }},\n  {{ device = \"{DEV}\", hat = 1, direction = \"left\" }},\n]"
    ));
    let p = parse_profile(&text).unwrap();
    let when = &p.stacks[0].when;
    assert!(when.any);
    assert_eq!(when.list.len(), 2);
    assert!(when.list[0].not && when.list[0].test == Test::Held);
    assert_eq!(when.list[1].test, Test::Toward(HatDirection::Left));
    let written = write_profile(&p);
    assert!(written.contains("when_any = ["), "{written}");
    assert!(
        written.contains("hat = 1, direction = \"left\""),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
}

#[test]
fn condition_problems_are_reported() {
    // Zones only: an axis range or a merge in a condition says to read a zone instead.
    let zone = "a condition reads an axis through one of its zones, never a range";
    let cases = [
        (
            format!(
                "when = [{{ device = \"{DEV}\", button = 2 }}]\nwhen_any = [{{ device = \"{DEV}\", button = 3 }}]"
            ),
            "stack 1: use `when` (all of them) or `when_any` (any of them), not both",
        ),
        (
            format!("when = [{{ device = \"{DEV}\", axis = \"z\", in = [60, 100] }}]"),
            zone,
        ),
        (
            format!("when = [{{ device = \"{DEV}\", axis = \"z\" }}]"),
            zone,
        ),
        (
            "when = [{ merge = \"mg1\", in = [0, 25] }]".to_string(),
            zone,
        ),
        ("when = [{ merge = \"mg1\" }]".to_string(), zone),
        (
            format!("when = [{{ device = \"{DEV}\", hat = 1 }}]"),
            "stack 1: condition 1: a hat condition needs `direction = \"up\"`",
        ),
        (
            format!("when = [{{ device = \"{DEV}\", button = 2, direction = \"up\" }}]"),
            "stack 1: condition 1: `direction` only applies to a hat",
        ),
    ];
    for (when, expected) in cases {
        let err = parse_profile(&with_when(&when)).unwrap_err().to_string();
        assert!(err.contains(expected), "{when}\n→ {err}");
    }
}

#[test]
fn a_condition_on_a_zone_not_there_loads_broken() {
    // C13: a typo or something deleted elsewhere loads, broken, listed to fix; written back as it was.
    use crate::condition::{Gone, Reads};
    let text = with_when(
        "when = [\n  { zone = \"z5\", was = \"Hard\", not = true },\n  { zone = \"z9\" },\n]",
    );
    let p = parse_profile(&text).unwrap();
    let gone = |id, name: &str| {
        Reads::Gone(Gone {
            id: crate::profile::ItemId(id),
            name: name.into(),
        })
    };
    let when = &p.stacks[0].when.list;
    assert_eq!(when[0].input, gone(5, "Hard"));
    assert!(when[0].not && when[0].test == Test::Held);
    // No name it last had (deleted by hand): its ID stands for it.
    assert_eq!(when[1].input, gone(9, "z9"));
    // The counter stays past the IDs the broken ones hold: never given again (Z11 a).
    assert_eq!(p.next_id, 10);
    assert!(p.validate().is_empty(), "not a profile error");
    assert_eq!(p.broken_conditions().len(), 2);
    let warnings = p.warnings().join("\n");
    assert!(
        warnings.contains("no zone \"Hard\" in the profile"),
        "{warnings}"
    );
    let written = write_profile(&p);
    assert!(
        written.contains("{ zone = \"z5\", was = \"Hard\", not = true }"),
        "{written}"
    );
    assert_eq!(parse_profile(&written).unwrap(), p);
    // Still errors: a zone with an axis, `in` on a zone, or not an ID.
    assert!(parse_profile(&with_when("when = [{ zone = \"z5\", button = 1 }]")).is_err());
    assert!(parse_profile(&with_when("when = [{ zone = \"z5\", in = [0, 50] }]")).is_err());
    let err = parse_profile(&with_when("when = [{ zone = \"Hard\" }]")).unwrap_err();
    assert!(err.to_string().contains("isn't a zone ID"), "{err}");
}
