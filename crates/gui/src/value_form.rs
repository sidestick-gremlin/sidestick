//! A game value on a button, in a macro's step or in a cycle's row (IDEAS.md "Value commands"; the sketches
//! `docs/gui/value-command-editor.html` and `value-command-rows.html`): the choices it offers, their numbers and their
//! words. Pure: no egui, tested anywhere; drawn by `value_ui` (Windows). What can't play is [`play`]'s to say, as the
//! engine's.

use sidestick_core::game::command::{GameAxis, GameCommand};
use sidestick_core::game::value::{
    Act, Amount, Does, HoldAt, StepAct, ValueCommand, ValueProblem, play,
};

use sidestick_core::macros::{Macro, Target};
use sidestick_core::profile::{ActionKind, AxisTarget};

use crate::i18n::Words;
use crate::model::{AddonCommands, LineWarning};
use crate::number_zone::{Typed, places, read};

/// Where a value is set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Button,
    /// A macro's step or a cycle's row: no "Hold at" (the second pass, point 7).
    Step,
}

/// What it does with its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Set,
    Hold,
    Step,
}

impl Choice {
    /// None: a plain command's (no number).
    pub fn of(act: Act) -> Option<Self> {
        match act {
            Act::Send(_) => None,
            Act::Set { .. } => Some(Self::Set),
            Act::Hold(_) => Some(Self::Hold),
            Act::Step { .. } => Some(Self::Step),
        }
    }

    pub fn words(self, w: &Words) -> String {
        w.get(
            match self {
                Self::Set => "value.set",
                Self::Hold => "value.hold",
                Self::Step => "value.step",
            },
            &[],
        )
    }
}

/// The choices `v` offers there, the add-on's order: the first is the one picked at first.
pub fn choices(v: &ValueCommand, place: Place) -> Vec<Choice> {
    (v.does.iter())
        .filter_map(|d| Choice::of(d.act()))
        .filter(|c| place == Place::Button || *c != Choice::Hold)
        .collect()
}

/// What an editor remembers while it's open: each choice's last number, so a look at another choice loses nothing (the
/// sketch).
#[derive(Debug, Clone, Default)]
pub struct Kept {
    /// The value they're of, by its key: another one starts afresh.
    of: String,
    acts: Vec<Act>,
}

impl Kept {
    /// `choice` picked instead of `now`: with the number it had, else the add-on's first one.
    pub fn pick(&mut self, v: &ValueCommand, now: Act, choice: Choice) -> Act {
        if self.of != v.key {
            self.of.clone_from(&v.key);
            self.acts.clear();
        }
        let is = |a: &Act, c| Choice::of(*a) == Some(c);
        if let Some(was) = Choice::of(now) {
            self.acts.retain(|a| !is(a, was));
            self.acts.push(now);
        }
        let first = || (v.does.iter().map(|d: &Does| d.act())).find(|a| is(a, choice));
        (self.acts.iter().copied().find(|a| is(a, choice)))
            .or_else(first)
            .unwrap_or(now)
    }
}

/// Its number, a step's without its way. None: it has none.
pub fn amount(act: Act) -> Option<Amount> {
    match act {
        Act::Send(_) => None,
        Act::Set { to, .. } => Some(to),
        Act::Hold(h) => Some(h.at),
        Act::Step { by, .. } => Some(size(by)),
    }
}

fn size(by: Amount) -> Amount {
    if by < Amount::ZERO { minus(by) } else { by }
}

fn minus(a: Amount) -> Amount {
    Amount::new(-a.as_f64()).unwrap_or(a)
}

/// `act` with another number, as the value takes it: inside its range (or gone round it), a step its smallest at least.
pub fn with_amount(v: &ValueCommand, act: Act, to: Amount) -> Act {
    match act {
        Act::Send(_) => act,
        Act::Set { on_release, .. } => Act::Set {
            to: v.fit(to),
            on_release,
        },
        Act::Hold(h) => Act::Hold(HoldAt { at: v.fit(to), ..h }),
        Act::Step { by, wrap } => {
            let (least, most) = step_range(v);
            let to = size(to).clamp(least, most);
            let down = by < Amount::ZERO;
            Act::Step {
                by: if down { minus(to) } else { to },
                wrap,
            }
        }
    }
}

/// Where a "Hold at" lets go, one of the user's own values' only ("Let go, then"). None: nothing to say there.
pub fn lets_go(v: &ValueCommand, act: Act) -> Option<Amount> {
    match act {
        Act::Hold(h) if v.own.is_some() => Some(h.then.unwrap_or(v.rest)),
        _ => None,
    }
}

/// `act` letting go at `to`; where the value rests: nothing written, it follows it.
pub fn letting_go(v: &ValueCommand, act: Act, to: Amount) -> Act {
    match act {
        Act::Hold(h) => Act::Hold(HoldAt {
            then: (to != v.rest).then_some(to),
            ..h
        }),
        _ => act,
    }
}

/// A field's text for this value: no number for a decimal an event can't take, so the field keeps the one it had.
pub fn typed_for(v: &ValueCommand, text: &str) -> Option<f64> {
    let whole = v.own.is_some_and(|o| !o.decimals);
    match read(text, whole) {
        Typed::Number(x) => Some(x),
        _ => None,
    }
}

/// A step's smallest and largest: never 0, never past the whole range.
fn step_range(v: &ValueCommand) -> (Amount, Amount) {
    let whole = Amount::new(v.span.high.as_f64() - v.span.low.as_f64()).unwrap_or(v.span.high);
    (v.span.least, whole.max(v.span.least))
}

/// Whether a step goes up. None: not a step.
pub fn goes_up(act: Act) -> Option<bool> {
    match act {
        Act::Step { by, .. } => Some(by >= Amount::ZERO),
        _ => None,
    }
}

/// A step up or down, its number kept.
pub fn turned(act: Act, up: bool) -> Act {
    match act {
        Act::Step { by, wrap } => Act::Step {
            by: if up { size(by) } else { minus(size(by)) },
            wrap,
        },
        _ => act,
    }
}

/// A field's text as typed: a point in every language, never a comma (the number zones' rule).
pub fn typed(text: &str) -> Option<f64> {
    match read(text, false) {
        Typed::Number(x) => Some(x),
        _ => None,
    }
}

/// How many places a drag of the field goes by: a trim's tenths, a degree's none.
pub fn drag_places(v: &ValueCommand) -> usize {
    let text = v.span.least.to_string();
    text.split_once('.').map_or(0, |(_, part)| part.len())
}

/// How far a drag of one point goes: the whole range in about 300, a step's by its smallest. One of the user's own with no
/// ends: a unit in 5.
pub fn drag_speed(v: &ValueCommand, act: Act) -> f64 {
    match act {
        _ if v.own.is_some_and(|o| !o.axis) => 0.2,
        Act::Step { .. } => v.span.least.as_f64() / 5.0,
        _ => (v.span.high.as_f64() - v.span.low.as_f64()) / 300.0,
    }
}

/// After a number: "%", "°"; a light has On and Off instead.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Unit {
    words: String,
    switch: bool,
}

impl Unit {
    pub fn of(v: &ValueCommand) -> Self {
        Self {
            words: v.unit.clone(),
            switch: v.switch,
        }
    }

    /// Right after a number: " %", "°".
    pub fn suffix(&self) -> String {
        match self.words.starts_with('°') || self.words.is_empty() {
            true => self.words.clone(),
            false => format!(" {}", self.words),
        }
    }
}

/// "33 %", "10,000 ft", "5°", "On". `unit`: None when nobody here knows the value.
pub fn amount_words(w: &Words, unit: Option<&Unit>, a: Amount) -> String {
    match unit {
        Some(u) if u.switch => on_off(w, !a.is_zero()),
        Some(u) => format!("{}{}", places(w, a.as_f64(), 3), u.suffix()),
        None => places(w, a.as_f64(), 3),
    }
}

pub fn on_off(w: &Words, on: bool) -> String {
    w.get(if on { "value.on" } else { "value.off" }, &[])
}

fn step_words(w: &Words, unit: Option<&Unit>, by: Amount, wrap: bool) -> String {
    let key = match by < Amount::ZERO {
        true => "value.how_down",
        false => "value.how_up",
    };
    let step = w.get(key, &[("n", &amount_words(w, unit, size(by)))]);
    match wrap {
        true => format!("{step}, {}", w.get("value.how_wraps", &[])),
        false => step,
    }
}

/// On a closed card: "set to 33 %, on press", "hold at 60 %", "step down 5°, wraps around". None: a plain command.
pub fn card_words(w: &Words, unit: Option<&Unit>, act: Act) -> Option<String> {
    let n = |a| amount_words(w, unit, a);
    Some(match act {
        Act::Send(_) => return None,
        Act::Set { to, on_release } => {
            let when = match on_release {
                true => "device.how.send_on_release",
                false => "device.how.send_on",
            };
            let set = w.get("value.how_set", &[("n", &n(to))]);
            format!("{set}, {}", w.get(when, &[]))
        }
        Act::Hold(h) => w.get("value.how_hold", &[("n", &n(h.at))]),
        Act::Step { by, wrap } => step_words(w, unit, by, wrap),
    })
}

/// In a macro's or a cycle's list, after its name: "33 %", "step up 5°". None: a plain command.
pub fn row_words(w: &Words, unit: Option<&Unit>, act: StepAct) -> Option<String> {
    match act {
        StepAct::Send => None,
        StepAct::Set(to) => Some(amount_words(w, unit, to)),
        StepAct::Step { by, wrap } => Some(step_words(w, unit, by, wrap)),
    }
}

/// The sentence under a button's line. `driven`: an axis of the profile drives the value too ([`driven`]).
pub fn says(w: &Words, v: &ValueCommand, act: Act, driven: bool) -> String {
    let unit = Unit::of(v);
    let n = |a| amount_words(w, Some(&unit), a);
    let mut said = match act {
        Act::Send(_) => return String::new(),
        // Where it lets go is said both ways: the axis may be another mode's.
        Act::Hold(h) => {
            let key = match driven {
                true => "value.says_hold_driven",
                false => "value.says_hold",
            };
            let rest = h.then.unwrap_or(v.rest);
            let held = w.get(key, &[("n", &n(h.at)), ("rest", &n(rest))]);
            return match v.own {
                Some(o) if !o.decimals => format!("{held} {}", w.get("value.says_whole", &[])),
                _ => held,
            };
        }
        Act::Set { .. } => w.get("value.says_set", &[]),
        Act::Step { wrap, .. } => {
            let ends = match wrap && v.span.round {
                true => w.get(
                    "value.says_round",
                    &[("high", &n(v.span.high)), ("low", &n(v.span.low))],
                ),
                false => w.get("value.says_ends", &[]),
            };
            format!("{} {ends}", w.get("value.says_step", &[]))
        }
    };
    if driven {
        said = format!("{said} {}", w.get("value.says_driven", &[]));
    }
    if v.own.is_some_and(|o| !o.decimals) {
        said = format!("{said} {}", w.get("value.says_whole", &[]));
    }
    said
}

/// Whether one of the axes the profile drives (`axes`, by the add-on's keys) moves `v` too: its own, or the general
/// throttle's over each engine's and the other way round.
pub fn driven(values: &[ValueCommand], v: &ValueCommand, game: &str, axes: &[GameAxis]) -> bool {
    (axes.iter().filter(|a| a.game == game)).any(|a| {
        a.name == v.key
            || v.covers.contains(&a.name)
            || (values.iter()).any(|x| x.key == a.name && x.covers.contains(&v.key))
    })
}

/// What it takes, in the catalogue's window: "0 to 100 %", "0 to 359°, goes round", "On or Off".
pub fn takes(w: &Words, v: &ValueCommand) -> String {
    if v.switch {
        return w.get("value.takes_switch", &[]);
    }
    let low = amount_words(w, None, v.span.low);
    let high = amount_words(w, Some(&Unit::of(v)), v.span.high);
    let key = match v.span.round {
        true => "value.takes_round",
        false => "value.takes",
    };
    w.get(key, &[("low", &low), ("high", &high)])
}

/// Why `act` sends nothing on `value` (None: not a value), if it does: as the engine decides it.
pub fn problem(value: Option<&ValueCommand>, act: Act) -> Option<ValueProblem> {
    play(value, act).err()
}

/// Its orange line.
pub fn problem_words(w: &Words, why: ValueProblem) -> String {
    w.get(
        match why {
            ValueProblem::NoNumber => "value.no_number",
            ValueProblem::TakesNone => "value.takes_none",
            ValueProblem::NotOffered => "value.not_offered",
            ValueProblem::WholeOnly => "value.whole_only",
            ValueProblem::NotAnAxis => "value.not_an_axis",
        },
        &[],
    )
}

/// The orange line of an action that sends nothing for its number, on its card: its own, or one of its steps' or rows' (their
/// editor shows which). None: it plays, or its add-on isn't one of `addons` (which says so itself).
pub fn warning(addons: &[AddonCommands], kind: &ActionKind) -> Option<LineWarning> {
    let of = |command: &GameCommand, act| {
        let addon = addons.iter().find(|a| a.signature == command.game)?;
        addon.problem(command, act)
    };
    let in_steps = |m: &Macro| {
        (m.targets()).any(|t| matches!(t, Target::Game(c, act) if of(c, (*act).into()).is_some()))
    };
    match kind {
        ActionKind::Game { command, act, .. } => of(command, *act).map(LineWarning::Value),
        ActionKind::Axis {
            target: AxisTarget::Game(g),
            ..
        } => (addons.iter())
            .any(|a| a.signature == g.game && a.axis_refused(g))
            .then_some(LineWarning::Value(ValueProblem::NotAnAxis)),
        ActionKind::Macro { steps, .. } => in_steps(steps).then_some(LineWarning::ValueInSteps),
        ActionKind::Cycle { rows } => (rows.iter().filter_map(|r| r.steps()).any(in_steps))
            .then_some(LineWarning::ValueInRows),
        _ => None,
    }
}

#[cfg(test)]
mod tests;
