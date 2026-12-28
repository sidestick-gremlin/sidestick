//! A value command's numbers (IDEAS.md "Value commands: the planning pass", points 12 to 15): a control that takes a
//! number ("Set to" flaps 33 %, "Hold at" full brakes, "Step" the heading by 5°).
//!
//! The number is **whole thousandths** of the value's unit, never a float: what a button does stays comparable and
//! sortable (a macro's targets, the held set) and "not a number" can't exist. The profile's file and the wire write it the
//! same way ([`Amount`]'s `Display`).

use std::fmt;

use serde::Deserialize;

use super::command::SendOn;

/// The largest number either way, in the value's unit: past any game's (a guard against a typo in a file, and room so no
/// sum of two overflows).
const MAX: f64 = 1e9;

/// A number in a value's unit, in whole thousandths: 0.2 % is 200.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Amount(i64);

impl Amount {
    pub const ZERO: Self = Self(0);
    /// The furthest either way.
    pub const LOWEST: Self = Self(-(MAX as i64) * 1000);
    pub const HIGHEST: Self = Self(MAX as i64 * 1000);

    /// From its thousandths.
    pub const fn thousandths(n: i64) -> Self {
        Self(n)
    }

    /// The nearest thousandth. None: not a number, or past ±1,000,000,000.
    pub fn new(v: f64) -> Option<Self> {
        (v.is_finite() && v.abs() <= MAX).then(|| Self((v * 1000.0).round() as i64))
    }

    pub fn as_f64(self) -> f64 {
        self.0 as f64 / 1000.0
    }

    pub fn is_zero(self) -> bool {
        self.0 == 0
    }

    /// No decimals.
    pub fn is_whole(self) -> bool {
        self.0 % 1000 == 0
    }
}

/// As the profile's file and the wire write it: no more decimals than it has ("33", "-0.2"), never "-0".
impl fmt::Display for Amount {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let n = self.0.unsigned_abs();
        let (whole, part) = (n / 1000, n % 1000);
        if part == 0 {
            return write!(f, "{sign}{whole}");
        }
        let part = format!("{part:03}");
        write!(f, "{sign}{whole}.{}", part.trim_end_matches('0'))
    }
}

/// What a value takes, from its add-on's file: its two ends, its smallest step, and whether it goes round (a heading).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    /// Below `high` (checked as the file is read).
    pub low: Amount,
    pub high: Amount,
    /// The smallest step (above 0): 0.1 % for a trim, 1 for a degree.
    pub least: Amount,
    pub round: bool,
}

impl Span {
    /// `v` as the value takes it: past an end, that end; on one that goes round, round it (360 on a heading is 0, not 359).
    pub fn fit(&self, v: Amount) -> Amount {
        if self.round {
            self.wrap(v)
        } else {
            self.clamp(v)
        }
    }

    /// Where a step of `by` from `now` lands: at the ends it stops, unless `wrap` is ticked on a value that goes round.
    pub fn step(&self, now: Amount, by: Amount, wrap: bool) -> Amount {
        let to = Amount(now.0.saturating_add(by.0));
        if wrap && self.round {
            self.wrap(to)
        } else {
            self.clamp(to)
        }
    }

    fn clamp(&self, v: Amount) -> Amount {
        v.clamp(self.low, self.high)
    }

    /// One turn is its two ends and the smallest step between the last and the first: 0 to 359 by 1 is 360.
    fn wrap(&self, v: Amount) -> Amount {
        let turn = self.high.0 - self.low.0 + self.least.0;
        let at = self.low.0 + (v.0 - self.low.0).rem_euclid(turn);
        // Between the last and the first (359.5): the last.
        Amount(at).min(self.high)
    }
}

/// One thing a button can do with a value, and its first number ("the brakes, hold at 100 %").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Does {
    /// "Set to": it stays there.
    Set(Amount),
    /// "Hold at": from the press to the release.
    Hold(Amount),
    /// "Step": from where the game has it, this much up (the button's own setting says down).
    Step(Amount),
}

impl Does {
    /// The action it starts as.
    pub fn act(self) -> Act {
        match self {
            Self::Set(to) => Act::Set {
                to,
                on_release: false,
            },
            Self::Hold(at) => Act::Hold(at.into()),
            Self::Step(by) => Act::Step { by, wrap: false },
        }
    }
}

/// "Hold at": the number from the press to the release, then the one it lets go to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldAt {
    pub at: Amount,
    /// "Let go, then", a value of the user's only ([`Own`]); None: where it rests. One of ours: always where its add-on says.
    pub then: Option<Amount>,
}

impl From<Amount> for HoldAt {
    fn from(at: Amount) -> Self {
        Self { at, then: None }
    }
}

/// What a button does with a game command (point 14: one enum, so a "Step" with a rest or a "Hold at" with
/// a "Sends" can't be written).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    /// A plain command: sent, or held if its mark says so.
    Send(SendOn),
    /// "Set to" (`set = 33`), on the press or on the release.
    Set { to: Amount, on_release: bool },
    /// "Hold at" (`hold = 60`; `then = 0` where it lets go): from the press to the release.
    Hold(HoldAt),
    /// "Step" (`step = -5`: down), again and again while held; `wrap`: round the ends of a value that goes round.
    Step { by: Amount, wrap: bool },
}

impl Default for Act {
    fn default() -> Self {
        Self::Send(SendOn::On)
    }
}

impl Act {
    /// When it goes out: a "Step" on the press, as "Set to" unless it says the release.
    pub fn send_on(self) -> SendOn {
        match self {
            Self::Send(on) => on,
            Self::Set {
                on_release: true, ..
            } => SendOn::OnRelease,
            _ => SendOn::On,
        }
    }

    pub fn is_hold(self) -> bool {
        matches!(self, Self::Hold(_))
    }
}

/// What a macro's step or a cycle's row does with one: no "Hold at" there (the first version; IDEAS.md, point 7 of the
/// second pass). Also what goes out at a step of the engine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum StepAct {
    #[default]
    Send,
    Set(Amount),
    Step {
        by: Amount,
        wrap: bool,
    },
}

impl From<StepAct> for Act {
    fn from(a: StepAct) -> Self {
        match a {
            StepAct::Send => Self::Send(SendOn::On),
            StepAct::Set(to) => Self::Set {
                to,
                on_release: false,
            },
            StepAct::Step { by, wrap } => Self::Step { by, wrap },
        }
    }
}

impl From<Act> for StepAct {
    /// What goes out of an action at an edge; a held one's `start` isn't one ([`crate::eval::Outputs::game_held`]).
    fn from(a: Act) -> Self {
        match a {
            Act::Send(_) | Act::Hold(_) => Self::Send,
            Act::Set { to, .. } => Self::Set(to),
            Act::Step { by, wrap } => Self::Step { by, wrap },
        }
    }
}

/// Why a command can't do what the profile asks: it sends nothing, its line orange (a finding, never a refused profile).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueProblem {
    /// A value with no number (a hand-written file): never sent as 0, a throttle or a trim put to 0.
    NoNumber,
    /// A number to a command that takes none, or to one nobody here knows.
    TakesNone,
    /// A choice its add-on doesn't offer (a "Step" on the brakes: their reading doesn't say what was sent).
    NotOffered,
    /// A number with decimals to an event of the user's, which takes whole numbers only: never rounded in silence.
    WholeOnly,
    /// An axis on a value that is a button's only.
    NotAnAxis,
}

impl ValueProblem {
    /// For the session log.
    pub fn why(self) -> &'static str {
        match self {
            Self::NoNumber => "it takes a number and has none (set, hold or step)",
            Self::TakesNone => "it has a number and takes none, or its add-on doesn't list it",
            Self::NotOffered => "its add-on doesn't offer that choice (set, hold or step) for it",
            Self::WholeOnly => "it takes whole numbers only",
            Self::NotAnAxis => "it is set up for a button, not an axis",
        }
    }
}

/// `act` as `value` (what the command is here; None: not a value) takes it: its number inside the range or gone round, a
/// step never under the smallest. Worked out as a profile is prepared; the file keeps what it says.
pub fn play(value: Option<&ValueCommand>, act: Act) -> Result<Act, ValueProblem> {
    let Some(v) = value else {
        return match act {
            Act::Send(_) => Ok(act),
            _ => Err(ValueProblem::TakesNone),
        };
    };
    if let Some(own) = v.own {
        return play_own(v, own, act);
    }
    let offers = |is: fn(&Does) -> bool| match v.does.iter().any(is) {
        true => Ok(()),
        false => Err(ValueProblem::NotOffered),
    };
    match act {
        Act::Send(_) => Err(ValueProblem::NoNumber),
        Act::Set { to, on_release } => {
            offers(|d| matches!(d, Does::Set(_)))?;
            Ok(Act::Set {
                to: v.span.fit(to),
                on_release,
            })
        }
        // "Let go, then" is a raw number of the user's own: one of ours lets go where its add-on says.
        Act::Hold(HoldAt { then: Some(_), .. }) => Err(ValueProblem::NotOffered),
        Act::Hold(HoldAt { at, then: None }) => {
            offers(|d| matches!(d, Does::Hold(_)))?;
            Ok(Act::Hold(v.span.fit(at).into()))
        }
        Act::Step { by, wrap } => {
            offers(|d| matches!(d, Does::Step(_)))?;
            let size = Amount(by.0.saturating_abs()).max(v.span.least);
            Ok(Act::Step {
                by: if by < Amount::ZERO {
                    Amount(-size.0)
                } else {
                    size
                },
                wrap: wrap && v.span.round,
            })
        }
    }
}

/// [`play`] for a value of the user's: its numbers as typed, never held to the two ends (the user tries past them to find
/// them), "Let go, then" worked out so the add-on is told at the start.
fn play_own(v: &ValueCommand, own: Own, act: Act) -> Result<Act, ValueProblem> {
    let fits = |a: Amount| match own.decimals || a.is_whole() {
        true => Ok(a),
        false => Err(ValueProblem::WholeOnly),
    };
    match act {
        Act::Send(_) => Err(ValueProblem::NoNumber),
        Act::Set { to, on_release } => Ok(Act::Set {
            to: fits(to)?,
            on_release,
        }),
        Act::Hold(h) => Ok(Act::Hold(HoldAt {
            at: fits(h.at)?,
            then: Some(fits(h.then.unwrap_or(v.rest))?),
        })),
        Act::Step { .. } => Err(ValueProblem::NotOffered),
    }
}

/// What makes a value the user's own ([`super::own`]): its numbers are the game's, raw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Own {
    /// An axis may drive it (it has its two ends); a button always may.
    pub axis: bool,
    /// It takes decimals (a variable), else whole numbers only (an event).
    pub decimals: bool,
}

/// `[[value_command]]` (format 10): a control that takes a number. **How the game takes it (its event's own numbers, its
/// reading) stays in the add-on**: here only what the user sees and what goes on the wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueCommand {
    /// On the wire (`put flaps_set 33`).
    pub key: String,
    /// The game's own name: what the user sees and the profile says.
    pub event: String,
    pub category: Option<String>,
    /// As shown after a number ("%", "°", "ft"); empty for a switch.
    pub unit: String,
    pub span: Span,
    /// What a button can do with it, the first one picked. Empty: an axis's only (the ailerons).
    pub does: Vec<Does>,
    /// Where "Hold at" lets go, and where an axis goes at Off.
    pub rest: Amount,
    /// The keys of the values this one moves too (the general throttle: each engine's).
    pub covers: Vec<String>,
    /// On or Off (a light), 1 or 0: never an axis's.
    pub switch: bool,
    /// The game's other names for the same thing (`AXIS_FLAPS_SET`): one of these in a profile or a catalogue is this one.
    pub same: Vec<String>,
    /// In the catalogue from the start; else the user adds it.
    pub start: bool,
    /// One of the user's, not in any add-on's file.
    pub own: Option<Own>,
}

impl ValueCommand {
    /// `v` as it takes it: inside its range or gone round it; a value of the user's own, as typed (the user tries past the
    /// ends to find them).
    pub fn fit(&self, v: Amount) -> Amount {
        match self.own {
            Some(_) => v,
            None => self.span.fit(v),
        }
    }

    /// Whether an axis may drive it: not a switch's, nor one of the user's set up for a button.
    pub fn takes_axis(&self) -> bool {
        !self.switch && self.own.is_none_or(|o| o.axis)
    }

    /// Whether `name` is it: its event or one of its twins, case aside as the game does.
    pub fn is_named(&self, name: &str) -> bool {
        self.event.eq_ignore_ascii_case(name) || self.is_twin(name)
    }

    /// Whether `name` is another of the game's names for it.
    pub fn is_twin(&self, name: &str) -> bool {
        self.same.iter().any(|s| s.eq_ignore_ascii_case(name))
    }

    /// What a button just given it does: its first choice with its first number. None: an axis's only.
    pub fn first(&self) -> Option<Act> {
        self.does.first().map(|d| d.act())
    }

    /// The same in a macro's step or a cycle's row, which have no "Hold at" (the brakes: "Set to").
    pub fn first_step(&self) -> Option<StepAct> {
        (self.does.iter().map(|d| d.act()))
            .find(|a| !a.is_hold())
            .map(StepAct::from)
    }

    /// Its rest as an axis has it, -1 to 1: exactly -1 at its low end (what two merged levers count from: T12).
    pub fn axis_rest(&self) -> f64 {
        let (low, high) = (self.span.low.as_f64(), self.span.high.as_f64());
        -1.0 + 2.0 * (self.rest.as_f64() - low) / (high - low)
    }
}

/// A `[[value_command]]` as the file says it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FileValueCommand {
    key: String,
    event: String,
    category: Option<String>,
    unit: Option<String>,
    range: Option<[f64; 2]>,
    least: Option<f64>,
    #[serde(default)]
    round: bool,
    #[serde(default)]
    does: Vec<FileDoes>,
    rest: Option<f64>,
    #[serde(default)]
    covers: Vec<String>,
    #[serde(default)]
    switch: bool,
    #[serde(default)]
    same: Vec<String>,
    #[serde(default)]
    start: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDoes {
    set: Option<f64>,
    hold: Option<f64>,
    step: Option<f64>,
}

impl FileValueCommand {
    /// Read and checked on its own, every problem said with its event. What it shares with the file's other controls
    /// (keys, events, `covers`) is the file's check. None: a problem.
    pub(super) fn read(self, problems: &mut Vec<String>) -> Option<ValueCommand> {
        let event = self.event.clone();
        let mut whys: Vec<&str> = Vec::new();
        let read = self.checked(&mut whys);
        let fine = whys.is_empty();
        problems.extend(whys.iter().map(|why| format!("value \"{event}\": {why}")));
        read.filter(|_| fine)
    }

    fn checked(self, bad: &mut Vec<&str>) -> Option<ValueCommand> {
        let range = match (self.range, self.switch) {
            (Some(r), false) => r,
            (None, true) => [0.0, 1.0],
            (Some(_), true) => {
                bad.push("a `switch` is On or Off: no `range`");
                [0.0, 1.0]
            }
            (None, false) => {
                bad.push("a `range` is needed");
                return None;
            }
        };
        let (Some(low), Some(high), Some(least)) = (
            Amount::new(range[0]),
            Amount::new(range[1]),
            Amount::new(self.least.unwrap_or(1.0)),
        ) else {
            bad.push("`range` and `least` are numbers");
            return None;
        };
        if low >= high {
            bad.push("`range` is [min, max], min below max");
            return None;
        }
        if least <= Amount::ZERO || least.0 > high.0 - low.0 {
            bad.push("`least`, its smallest step, is above 0 and inside its range");
            return None;
        }
        let unit = self.unit.unwrap_or_default().trim().to_string();
        if self.switch != unit.is_empty() || unit.chars().count() > 16 {
            bad.push("a `unit` of 1 to 16 characters (none for a `switch`)");
        }
        if self.switch && (self.round || self.least.is_some() || self.rest.is_some()) {
            bad.push("a `switch` has no `round`, `least` or `rest`");
        }
        let inside = |v: &Amount| (low..=high).contains(v);
        let default_rest = if inside(&Amount::ZERO) { 0.0 } else { range[0] };
        let rest = Amount::new(self.rest.unwrap_or(default_rest)).filter(inside);
        if rest.is_none() {
            bad.push("`rest` is inside its range");
        }
        let mut does: Vec<Does> = Vec::new();
        for d in &self.does {
            let one = match (d.set, d.hold, d.step) {
                (Some(v), None, None) => Amount::new(v).filter(inside).map(Does::Set),
                (None, Some(v), None) => Amount::new(v).filter(inside).map(Does::Hold),
                (None, None, Some(v)) => Amount::new(v).filter(|v| *v >= least).map(Does::Step),
                _ => None,
            };
            let Some(one) = one else {
                bad.push(
                    "each of `does` is one of `set`, `hold` (inside its range) or `step` (its `least` or more)",
                );
                continue;
            };
            if (does.iter()).any(|x| std::mem::discriminant(x) == std::mem::discriminant(&one)) {
                bad.push("`does` says each of `set`, `hold` and `step` once");
            }
            does.push(one);
        }
        if self.switch && !matches!(does[..], [Does::Set(_)]) {
            bad.push("a `switch` only `does` a `set`");
        }
        Some(ValueCommand {
            key: self.key,
            event: self.event,
            category: self.category,
            unit,
            span: Span {
                low,
                high,
                least,
                round: self.round,
            },
            does,
            rest: rest.unwrap_or(low),
            covers: self.covers,
            switch: self.switch,
            same: self.same,
            start: self.start,
            own: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: f64) -> Amount {
        Amount::new(v).unwrap()
    }

    fn span(low: f64, high: f64, least: f64, round: bool) -> Span {
        Span {
            low: a(low),
            high: a(high),
            least: a(least),
            round,
        }
    }

    #[test]
    fn a_number_is_written_as_it_was_typed() {
        for (v, text) in [
            (33.0, "33"),
            (-0.2, "-0.2"),
            (0.005, "0.005"),
            (-5.0, "-5"),
            (1013.25, "1013.25"),
            (-0.0001, "0"),
            (10_000.0, "10000"),
        ] {
            assert_eq!(a(v).to_string(), text);
            assert_eq!(a(text.parse().unwrap()), a(v), "{text} reads back the same");
        }
        for bad in [f64::NAN, f64::INFINITY, 1e10] {
            assert_eq!(Amount::new(bad), None);
        }
        assert!(a(0.0004).is_zero());
        assert_eq!(a(0.2).as_f64(), 0.2);
    }

    /// What a command plays: no number never becomes one, a choice not offered plays nothing, a number fitted.
    #[test]
    fn what_a_value_plays() {
        let v = |does: Vec<Does>, span: Span| ValueCommand {
            key: "v".into(),
            event: "V_SET".into(),
            category: None,
            unit: "%".into(),
            span,
            does,
            rest: span.low,
            covers: Vec::new(),
            switch: false,
            same: Vec::new(),
            start: false,
            own: None,
        };
        let trim = v(
            vec![Does::Step(a(0.2)), Does::Set(a(0.0))],
            span(-100.0, 100.0, 0.1, false),
        );
        let set = |to| Act::Set {
            to: a(to),
            on_release: true,
        };
        let step = |by, wrap| Act::Step { by: a(by), wrap };
        assert_eq!(
            play(Some(&trim), Act::default()),
            Err(ValueProblem::NoNumber)
        );
        assert_eq!(
            play(Some(&trim), Act::Hold(a(1.0).into())),
            Err(ValueProblem::NotOffered)
        );
        assert_eq!(play(None, set(1.0)), Err(ValueProblem::TakesNone));
        assert_eq!(play(None, Act::default()), Ok(Act::default()));
        assert_eq!(play(Some(&trim), set(150.0)), Ok(set(100.0)));
        assert_eq!(play(Some(&trim), step(-0.05, true)), Ok(step(-0.1, false)));
        let heading = v(vec![Does::Step(a(5.0))], span(0.0, 359.0, 1.0, true));
        assert_eq!(play(Some(&heading), step(5.0, true)), Ok(step(5.0, true)));
    }

    #[test]
    fn past_an_end_is_the_end() {
        let trim = span(-100.0, 100.0, 0.1, false);
        assert_eq!(trim.fit(a(120.0)), a(100.0));
        assert_eq!(trim.fit(a(-100.5)), a(-100.0));
        assert_eq!(trim.fit(a(12.3)), a(12.3));
        assert_eq!(trim.step(a(99.9), a(0.2), false), a(100.0));
        assert_eq!(
            trim.step(a(99.9), a(0.2), true),
            a(100.0),
            "wrap means nothing on a value that doesn't go round"
        );
    }

    #[test]
    fn a_heading_goes_round() {
        let heading = span(0.0, 359.0, 1.0, true);
        assert_eq!(heading.fit(a(360.0)), a(0.0));
        assert_eq!(heading.fit(a(-5.0)), a(355.0));
        assert_eq!(heading.fit(a(725.0)), a(5.0));
        assert_eq!(heading.fit(a(359.0)), a(359.0));
        assert_eq!(heading.fit(a(359.5)), a(359.0));
        assert_eq!(heading.step(a(357.0), a(5.0), true), a(2.0));
        assert_eq!(heading.step(a(2.0), a(-5.0), true), a(357.0));
        assert_eq!(
            heading.step(a(357.0), a(5.0), false),
            a(359.0),
            "not ticked: it stops"
        );
        assert_eq!(heading.step(a(2.0), a(-5.0), false), a(0.0));
    }
}
