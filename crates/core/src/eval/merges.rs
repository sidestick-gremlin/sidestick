//! Merges (two axes → one virtual axis, T2, T3): their axes added to the inputs before a step.

use super::{Evaluator, InputState};
use crate::input::{InputRef, InputValue};
use crate::profile::{MergeHow, Profile, merge_input};
use crate::stepped::stepped_of;

/// One source: its raw value and how it reads (`Some(rest_high)` one-sided, None centered, Z2).
type Source = (f64, Option<bool>);

impl Evaluator {
    /// The merged axes, into `out` (which holds the stepped axes, which merges can read). A merge with one source offline works on the live one; with none, it's
    /// missing, like an offline axis (T4, Q3).
    pub(super) fn add_merges(&self, profile: &Profile, inputs: &InputState, out: &mut InputState) {
        for (i, m) in profile.merges.iter().enumerate() {
            let rest = self.merge_rests.get(i).copied().flatten();
            let value = |n: usize| {
                let from = &m.from[n];
                let read = match stepped_of(*from) {
                    Some(_) => out.get(from),
                    None => inputs.get(from),
                };
                match read {
                    Some(InputValue::Axis(v)) => Some(*v),
                    _ => None,
                }
            };
            let readings = m.from.map(|input| self.reading(input));
            let values = [value(0), value(1)];
            if let Some(value) = merge_value(m.how, rest, m.from, readings, values) {
                out.insert(merge_input(i), InputValue::Axis(value));
            }
        }
    }
}

/// A merge's raw value (-1 … 1) from its sources' raw values, as the engine works it out (None: both missing):
/// the GUI's own reading, for the live views and the conditions editor while Off. `readings`: how the profile reads
/// each source; `rest`: how one that doesn't say rests ([`Profile::merge_rest`]). Resting high, the merged axis does too: its
/// inverted action expects it.
///
/// An axis moved by steps (a knob trimming a throttle) counts from its middle and takes no part in how the merge rests: the
/// other source alone says it, away or not (T13).
pub fn merge_value(
    how: MergeHow,
    rest: crate::travel::Reading,
    from: [InputRef; 2],
    readings: [crate::travel::Reading; 2],
    values: [Option<f64>; 2],
) -> Option<f64> {
    let stepped = from.map(|f| stepped_of(f).is_some());
    let reads = |n: usize| {
        if stepped[n] {
            None
        } else {
            readings[n].or(rest)
        }
    };
    let source = |n: usize| -> Option<Source> { values[n].map(|v| (v, reads(n))) };
    let one_sided = match stepped {
        // When every live source does.
        [false, false] => (0..2).all(|n| values[n].is_none() || reads(n).is_some()),
        [false, true] => reads(0).is_some(),
        [true, false] => reads(1).is_some(),
        [true, true] => rest.is_some(),
    };
    let value = merged(how, one_sided, source(0), source(1))?;
    Some(if rest == Some(true) { -value } else { value })
}

/// Where a source is, in Z2's terms: -1 … 1 centered, 0 (rest) … 1 one-sided.
fn position((v, reading): Source) -> f64 {
    match reading {
        None => v,
        Some(false) => (v + 1.0) / 2.0,
        Some(true) => (1.0 - v) / 2.0,
    }
}

/// How far a source is from its rest, 0 … 1.
fn travel(s: Source) -> f64 {
    position(s).abs().min(1.0)
}

/// The merged raw value (-1 … 1), None when both sources are missing. `one_sided`: sum and max rest at the low end.
fn merged(how: MergeHow, one_sided: bool, a: Option<Source>, b: Option<Source>) -> Option<f64> {
    let live: Vec<Source> = [a, b].into_iter().flatten().collect();
    if live.is_empty() {
        return None;
    }
    let raw = |p: f64| {
        if one_sided {
            2.0 * p.clamp(0.0, 1.0) - 1.0
        } else {
            p.clamp(-1.0, 1.0)
        }
    };
    Some(match how {
        MergeHow::Sum => raw(live.iter().map(|&s| position(s)).sum()),
        MergeHow::Max => raw(live.iter().map(|&s| position(s)).fold(0.0, |best: f64, p| {
            if p.abs() > best.abs() { p } else { best }
        })),
        // The first source pulls one way, the second the other: two toe brakes → a rudder.
        MergeHow::CenterSplit => b.map_or(0.0, travel) - a.map_or(0.0, travel),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOW: Option<bool> = Some(false);

    #[test]
    fn center_split_makes_a_rudder_from_two_toe_brakes() {
        let brake = |travel: f64| Some((2.0 * travel - 1.0, LOW));
        let rudder = |l, r| merged(MergeHow::CenterSplit, false, brake(l), brake(r)).unwrap();
        assert_eq!(rudder(0.0, 0.0), 0.0);
        assert_eq!(rudder(1.0, 0.0), -1.0, "left brake: full left");
        assert_eq!(rudder(0.0, 0.5), 0.5);
        assert_eq!(rudder(1.0, 1.0), 0.0, "both at once cancel out");
        assert_eq!(
            merged(MergeHow::CenterSplit, false, None, brake(1.0)),
            Some(1.0),
            "one brake offline: the other still works (T4)"
        );
        assert_eq!(merged(MergeHow::CenterSplit, false, None, None), None);
    }

    #[test]
    fn sum_and_max() {
        let stick = |v: f64| Some((v, None));
        assert_eq!(
            merged(MergeHow::Sum, false, stick(0.6), stick(0.7)),
            Some(1.0),
            "capped"
        );
        assert_eq!(
            merged(MergeHow::Sum, false, stick(0.5), stick(-0.2)),
            Some(0.3)
        );
        assert_eq!(
            merged(MergeHow::Max, false, stick(0.5), stick(-0.8)),
            Some(-0.8)
        );
        // Two one-sided levers: 30 % + 40 % = 70 %, read from the low end.
        let lever = |t: f64| Some((2.0 * t - 1.0, LOW));
        let v = merged(MergeHow::Sum, true, lever(0.3), lever(0.4)).unwrap();
        assert!((v - 0.4).abs() < 1e-9, "70 % of travel is 0.4 raw, got {v}");
        assert_eq!(
            merged(MergeHow::Max, true, lever(0.3), lever(0.0)),
            Some(-0.4)
        );
    }
}
