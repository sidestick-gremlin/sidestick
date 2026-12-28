//! A zone on a game number (sketch `docs/gui/number-zone-editor.html`): its fields read as typed,
//! its range in words (the stack's line), the panel's result line. Pure: no egui, tested anywhere.

use sidestick_core::profile::NumberRange;

use crate::i18n::Words;
use crate::model::{NumberZone, UnitCheck, UnitWords};

/// What a field holds, as typed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Typed {
    /// Empty: no end there.
    Empty,
    Number(f64),
    /// Not a number.
    Bad,
    /// A decimal where only whole numbers go (flaps' notches).
    NotWhole,
}

/// A field's text, read the same in every language: a point for the decimals ("120.5", French too)
/// and no thousands, so a comma is refused (orange), never read as thousands ("120,5" isn't 1205); "−500" too.
/// `whole`: whole numbers only.
pub fn read(text: &str, whole: bool) -> Typed {
    let s: String = text.trim().replace('\u{2212}', "-");
    if s.is_empty() {
        return Typed::Empty;
    }
    // Only what a number is made of: `parse` alone takes "inf" and "1e3".
    if !(s.chars()).all(|c| c.is_ascii_digit() || c == '.' || c == '-') {
        return Typed::Bad;
    }
    match s.parse::<f64>() {
        Ok(x) if x.is_finite() && whole && x.fract() != 0.0 => Typed::NotWhole,
        Ok(x) if x.is_finite() => Typed::Number(x),
        _ => Typed::Bad,
    }
}

/// A number as a line shows it: whole when it is, else up to 2 places ("120.5", not "120.50").
pub fn shown(w: &Words, x: f64) -> String {
    places(w, x, 2)
}

/// A live value on the input line: one place at most, so it doesn't flicker ("232.5 kt").
pub fn live(w: &Words, x: f64) -> String {
    places(w, (x * 10.0).round() / 10.0, 1)
}

/// `x` with as few places as it needs, `max` at most.
pub(crate) fn places(w: &Words, x: f64, max: i32) -> String {
    w.number(x, needed(x, max))
}

/// The unit after `x`: "notch" after 1, "notches" after anything else.
pub fn unit(words: &UnitWords, x: f64) -> &str {
    if x.abs() == 1.0 {
        &words.one
    } else {
        &words.many
    }
}

/// "250 kt".
fn with_unit(w: &Words, words: &UnitWords, x: f64) -> String {
    format!("{} {}", shown(w, x), unit(words, x))
}

/// The range in words, the stack's line: "above 250 kt", "under 250 kt", "120.5 … 140 kt", "no range yet".
pub fn range_words(w: &Words, zone: &NumberZone) -> String {
    let words = &zone.words;
    match (zone.low, zone.high) {
        (None, None) => w.get("number_zone.no_range", &[]),
        (Some(l), None) => w.get(
            "number_zone.above_words",
            &[("at", &with_unit(w, words, l))],
        ),
        (None, Some(h)) => w.get(
            "number_zone.under_words",
            &[("at", &with_unit(w, words, h))],
        ),
        (Some(l), Some(h)) => w.get(
            "number_zone.band_words",
            &[("low", &shown(w, l)), ("high", &with_unit(w, words, h))],
        ),
    }
}

/// The let-go margin it runs with: its own, else the add-on's, else 0.
pub fn margin(zone: &NumberZone) -> f64 {
    zone.margin.or(zone.default_margin).unwrap_or(0.0)
}

/// The panel's result line, and whether it's orange (nothing sent: fix it first).
pub fn result(
    w: &Words,
    zone: &NumberZone,
    low: Typed,
    high: Typed,
    own_margin: Typed,
) -> (String, bool) {
    if let UnitCheck::Wrong { words, .. } = &zone.check {
        let line = w.get(
            "number_zone.result_wrong",
            &[("typed", &zone.words.many), ("now", &words.many)],
        );
        return (line, true);
    }
    let words = &zone.words;
    let bad = |t: Typed| matches!(t, Typed::Bad);
    if bad(low) || bad(high) || bad(own_margin) || own_margin.is_negative() {
        return (w.get("number_zone.result_bad", &[]), true);
    }
    if matches!(low, Typed::NotWhole) || matches!(high, Typed::NotWhole) {
        return (
            w.get("number_zone.result_whole", &[("unit", &words.many)]),
            true,
        );
    }
    let m = match own_margin {
        Typed::Number(m) => m,
        _ => zone.default_margin.unwrap_or(0.0),
    };
    let u = |x: f64| with_unit(w, words, x);
    match (low.number(), high.number()) {
        (None, None) => (w.get("number_zone.result_empty", &[]), false),
        (Some(l), Some(h)) if l >= h => (w.get("number_zone.result_over", &[]), true),
        (Some(l), Some(h)) => (
            w.get(
                "number_zone.result_band",
                &[
                    ("low", &u(l)),
                    ("high", &u(h)),
                    ("off_low", &u(l - m)),
                    ("off_high", &u(h + m)),
                ],
            ),
            false,
        ),
        (Some(l), None) => (
            w.get(
                "number_zone.result_above",
                &[("low", &u(l)), ("off", &u(l - m))],
            ),
            false,
        ),
        (None, Some(h)) => (
            w.get(
                "number_zone.result_under",
                &[("high", &u(h)), ("off", &u(h + m))],
            ),
            false,
        ),
    }
}

impl Typed {
    fn number(self) -> Option<f64> {
        match self {
            Typed::Number(x) => Some(x),
            _ => None,
        }
    }

    fn is_negative(self) -> bool {
        self.number().is_some_and(|x| x < 0.0)
    }
}

/// The edit the fields make, when they make a valid one: what the engine takes (`NumberRange::is_valid`). None while a
/// field is wrong (the result line says why), or when nothing changed.
pub fn edit(zone: &NumberZone, low: Typed, high: Typed, own_margin: Typed) -> Option<NumberRange> {
    let field = |t: Typed| match t {
        Typed::Empty => Some(None),
        Typed::Number(x) => Some(Some(x)),
        Typed::Bad | Typed::NotWhole => None,
    };
    let range = NumberRange {
        low: field(low)?,
        high: field(high)?,
        margin: field(own_margin)?,
    };
    let same = (range.low, range.high, range.margin) == (zone.low, zone.high, zone.margin);
    (range.is_valid() && !same).then_some(range)
}

/// The text a field starts with, as every language types it ([`read`]: a point, no thousands): its number in full (a
/// hand-written 120.456 isn't rounded, then sent back), or empty.
pub fn field_text(x: Option<f64>) -> String {
    x.map(|x| format!("{x:.*}", needed(x, 6)))
        .unwrap_or_default()
}

/// How many places `x` needs, `max` at most.
fn needed(x: f64, max: i32) -> usize {
    (0..=max)
        .find(|&p| {
            let f = 10f64.powi(p);
            ((x * f).round() - x * f).abs() < 1e-9
        })
        .unwrap_or(max) as usize
}

#[cfg(test)]
mod tests {
    use super::*;

    fn zone(low: Option<f64>, high: Option<f64>) -> NumberZone {
        NumberZone {
            low,
            high,
            margin: None,
            default_margin: Some(5.0),
            words: UnitWords {
                one: "kt".into(),
                many: "kt".into(),
            },
            whole: false,
            check: UnitCheck::There,
        }
    }

    #[test]
    fn a_field_takes_a_point_in_every_language() {
        assert_eq!(read(" 120.5 ", false), Typed::Number(120.5));
        assert_eq!(read("\u{2212}500", false), Typed::Number(-500.0));
        assert_eq!(read("", false), Typed::Empty);
        assert_eq!(read("1.5", true), Typed::NotWhole);
        assert_eq!(read("2", true), Typed::Number(2.0));
        // A comma refused, never thousands (English read "120,5" as 1205); no thousands at all.
        for bad in ["120,5", "1,200", "1 200", "fast", "inf", "1e3", "NaN"] {
            assert_eq!(read(bad, false), Typed::Bad, "{bad}");
        }
        // What a field starts with reads back the same, a French one too: no language in it.
        for x in [120.5, 3480.0, 12345.0, -0.25, 1.0, 120.456] {
            assert_eq!(read(&field_text(Some(x)), false), Typed::Number(x), "{x}");
        }
        assert_eq!(field_text(Some(12345.5)), "12345.5");
        assert_eq!(field_text(None), "");
    }

    #[test]
    fn the_range_reads_in_words_with_its_unit() {
        let w = Words::english();
        assert_eq!(range_words(&w, &zone(Some(250.0), None)), "above 250 kt");
        assert_eq!(range_words(&w, &zone(None, Some(250.0))), "under 250 kt");
        assert_eq!(
            range_words(&w, &zone(Some(120.5), Some(140.0))),
            "120.5 … 140 kt"
        );
        assert_eq!(range_words(&w, &zone(None, None)), "no range yet");
        let mut flaps = zone(Some(1.0), None);
        flaps.words = UnitWords {
            one: "notch".into(),
            many: "notches".into(),
        };
        assert_eq!(range_words(&w, &flaps), "above 1 notch");
        flaps.low = Some(2.0);
        assert_eq!(range_words(&w, &flaps), "above 2 notches");
    }

    #[test]
    fn the_result_line_says_where_it_lets_go() {
        let w = Words::english();
        let z = zone(Some(250.0), None);
        let n = Typed::Number;
        let (line, wrong) = result(&w, &z, n(250.0), Typed::Empty, Typed::Empty);
        assert!(!wrong);
        assert_eq!(line, "On from 250 kt up. Off again below 245 kt.");
        let (line, _) = result(&w, &z, n(120.5), n(140.0), n(2.0));
        assert_eq!(
            line,
            "On from 120.5 kt to 140 kt. Off again below 118.5 kt or above 142 kt."
        );
        assert!(result(&w, &z, n(3.0), n(2.0), Typed::Empty).1, "over");
        assert!(result(&w, &z, Typed::Bad, Typed::Empty, Typed::Empty).1);
        assert!(
            result(&w, &z, n(1.0), Typed::Empty, n(-1.0)).1,
            "a margin under 0"
        );
        assert!(
            !result(&w, &z, Typed::Empty, Typed::Empty, Typed::Empty).1,
            "no range yet: not an error"
        );
        let mut wrong_unit = z.clone();
        wrong_unit.check = UnitCheck::Wrong {
            unit: "km-per-hour".into(),
            words: UnitWords {
                one: "km/h".into(),
                many: "km/h".into(),
            },
        };
        let (line, orange) = result(&w, &wrong_unit, n(250.0), Typed::Empty, Typed::Empty);
        assert!(orange && line.contains("km/h"), "{line}");
    }

    #[test]
    fn only_a_valid_change_is_sent() {
        let z = zone(Some(250.0), None);
        let n = Typed::Number;
        assert_eq!(
            edit(&z, n(250.0), Typed::Empty, Typed::Empty),
            None,
            "unchanged"
        );
        assert_eq!(
            edit(&z, n(260.0), Typed::Empty, Typed::Empty),
            Some(NumberRange {
                low: Some(260.0),
                high: None,
                margin: None
            })
        );
        assert_eq!(edit(&z, n(3.0), n(2.0), Typed::Empty), None, "over");
        assert_eq!(edit(&z, Typed::Bad, Typed::Empty, Typed::Empty), None);
        assert_eq!(edit(&z, Typed::NotWhole, Typed::Empty, Typed::Empty), None);
        // A hand-written 120.456 opens as typed: Done sends nothing.
        let w = Words::english();
        let odd = zone(Some(120.456), None);
        let low = read(&field_text(odd.low), false);
        assert_eq!(edit(&odd, low, Typed::Empty, Typed::Empty), None);
        assert_eq!(live(&w, 232.46), "232.5");
        // Both emptied: no range yet, saved (Z14).
        assert_eq!(
            edit(&z, Typed::Empty, Typed::Empty, Typed::Empty),
            Some(NumberRange::EMPTY)
        );
    }
}
