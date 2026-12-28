//! Macros (DESIGN.md "Macros, as built" and "The stack editor", point 9): a list of steps a button runs. A run
//! always goes to its end (Q6); a step taps a target, holds one down while the steps nested under it run ("LShift,
//! held while:"), or waits. There is no down or up step: a group can't leave anything stuck down.
//!
//! A macro is a button's own (in its action) or a preset's, shared on this PC ([`crate::macro_preset`]).
//!
//! A run is a timeline: each step starts when the one before is over. A tap holds its target for its length
//! (this PC's default macro tap, [`crate::times`], unless the step has its own), then leaves a release gap of that default, so
//! two taps of the same key are two presses. A group takes the time of its steps. The engine plays the flat form
//! ([`Flat`]: taps, downs, ups and waits), worked out once when the macro is made, never on a step.

use std::time::Duration;

use crate::input::InputRef;
use crate::keys::{KeyCombo, MouseButton};
use crate::output::VJoyButton;
use crate::times::{TimeOf, Times};

/// What a step presses.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Target {
    VJoy(VJoyButton),
    Key(KeyCombo),
    Mouse(MouseButton),
    /// A device button: its stack runs as if it was pressed, but conditions and modes don't see it (Q5).
    Device(InputRef),
    /// A command to a game through its add-on (IDEAS.md "Held commands", call 3): a one-shot sent once at its step's start, a
    /// held one (holdable, "while held") held for its step, as a vJoy button. Its mark is the add-on's, applied by the engine.
    /// A value's with its number, sent once at its step's start.
    Game(
        crate::game::command::GameCommand,
        crate::game::value::StepAct,
    ),
}

/// A game command a macro's step sends, and what it does.
pub type Sent<'a> = (
    &'a crate::game::command::GameCommand,
    crate::game::value::StepAct,
);

/// One step, as the editor shows it.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// A press and its release. `hold`: None follows this PC's default macro tap (shown faint in the editor).
    Tap {
        target: Target,
        hold: Option<Duration>,
    },
    /// `target` held down while `steps` run, let go after them.
    Hold {
        target: Target,
        steps: Vec<Step>,
    },
    Wait(Wait),
}

/// A wait, and whether recording made it (DESIGN.md "The stack editor", point 9: "Use default timings" takes away the
/// waits recording made, a wait typed or edited by hand stays). The engine plays both the same.
///
/// **Linked to the game** (IDEAS.md "The waits on the game"): `until`, what it waits for; its `length` is then its
/// fallback, run only while the game is lost or gone (frozen while it talks or is quiet), the most it lasts with the game
/// away. "Until Gear is down, or 3 s".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wait {
    /// None: this PC's default macro wait (shown faint in the editor).
    pub length: Option<Duration>,
    pub recorded: bool,
    pub until: Option<Until>,
}

/// What a wait linked to the game waits for: what a condition reads, by name, so a macro or LED preset mounted in another
/// profile still means it ([`crate::profile::Profile::until_input`] numbers it).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Until {
    pub reads: UntilReads,
    /// "Until Gear is not down".
    pub not: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum UntilReads {
    /// One value of a game's state, or of a name of the user's with values ("Gear is down", "Airspeed: fast").
    State {
        game: String,
        state: String,
        is: String,
    },
    /// A zone of the profile, by its name (a zone on a game's value or number). A preset's wait finds the zone of that name
    /// in the profile it's used in; none: it reads nothing, its time runs.
    Zone(String),
}

impl Until {
    /// A game state's value: "Until Gear is down".
    pub fn state(game: &str, state: &str, is: &str) -> Self {
        Self {
            reads: UntilReads::State {
                game: game.to_string(),
                state: state.to_string(),
                is: is.to_string(),
            },
            not: false,
        }
    }
}

impl Wait {
    /// A new one: at the default.
    pub fn at_default() -> Self {
        Self {
            length: None,
            recorded: false,
            until: None,
        }
    }

    /// A wait typed by hand.
    pub fn typed(length: Duration) -> Self {
        Self {
            length: Some(length),
            ..Self::at_default()
        }
    }

    pub fn recorded(length: Duration) -> Self {
        Self {
            length: Some(length),
            recorded: true,
            until: None,
        }
    }

    /// A wait linked to the game, `length` its fallback.
    pub fn until(length: Option<Duration>, until: Until) -> Self {
        Self {
            length,
            recorded: false,
            until: Some(until),
        }
    }
}

impl Step {
    pub fn tap(target: Target) -> Self {
        Self::Tap { target, hold: None }
    }

    /// A wait typed by hand.
    pub fn wait(length: Duration) -> Self {
        Self::Wait(Wait::typed(length))
    }
}

/// A step of the timeline the engine plays (and the profile file writes): a group is a down, its steps, an up.
#[derive(Debug, Clone, PartialEq)]
pub enum Flat {
    Tap {
        target: Target,
        hold: Option<Duration>,
    },
    Down(Target),
    Up(Target),
    Wait(Wait),
}

/// Why a flat list (a hand-written profile) isn't a macro: its downs and ups don't nest.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NestError {
    /// An `up` of a target that isn't down.
    NotDown(Target),
    /// An `up` of `up` while `inner`, pressed after it, is still down.
    Crossed { up: Box<Target>, inner: Box<Target> },
    /// A `down` of a target already down.
    AlreadyDown(Target),
}

impl std::fmt::Display for NestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotDown(t) => write!(f, "an `up` of {} that isn't down", target_name(t)),
            Self::Crossed { up, inner } => write!(
                f,
                "{} let go while {}, pressed after it, is still down: holds must nest (let go of {} first)",
                target_name(up),
                target_name(inner),
                target_name(inner)
            ),
            Self::AlreadyDown(t) => {
                write!(f, "a `down` of {} that is already down", target_name(t))
            }
        }
    }
}

fn target_name(t: &Target) -> String {
    match t {
        Target::Key(k) => format!("\"{k}\""),
        Target::Mouse(b) => format!("mouse {b:?}"),
        Target::VJoy(b) => format!("vJoy {} button {}", b.device.0, b.button),
        Target::Device(i) => format!("device button {:?}", i.control),
        Target::Game(c, _) => format!("the command {} of {}", c.name, c.game),
    }
}

/// A macro: its steps, and the timeline worked out from them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Macro {
    steps: Vec<Step>,
    flat: Vec<Flat>,
    /// Its timeline is worked out with these times: the app's own until [`Macro::timed`].
    tap: Duration,
    wait: Duration,
    length: Duration,
    /// Its waits linked to the game, in time order: where each starts and ends on the timeline (its fallback counted).
    games: Vec<GameWait>,
}

/// A wait linked to the game, on a macro's timeline: the run stops there until the game answers, or its fallback runs out
/// while the game is away ([`crate::eval`]).
#[derive(Debug, Clone, PartialEq)]
pub struct GameWait {
    pub start: Duration,
    pub end: Duration,
    pub until: Until,
}

impl Macro {
    pub fn new(steps: Vec<Step>) -> Self {
        Self::with(
            steps,
            TimeOf::MacroTap.built_in(),
            TimeOf::MacroWait.built_in(),
        )
    }

    /// The same steps, played with this PC's times: a run keeps those it started with.
    pub fn timed(&self, times: &Times) -> Self {
        Self::with(
            self.steps.clone(),
            times.get(TimeOf::MacroTap),
            times.get(TimeOf::MacroWait),
        )
    }

    fn with(steps: Vec<Step>, tap: Duration, wait: Duration) -> Self {
        let mut flat = Vec::new();
        flatten(&steps, &mut flat);
        let mut games = Vec::new();
        let mut length = Duration::ZERO;
        for f in &flat {
            if let Flat::Wait(Wait {
                length: l,
                until: Some(until),
                ..
            }) = f
            {
                games.push(GameWait {
                    start: length,
                    end: length + l.unwrap_or(wait),
                    until: until.clone(),
                });
            }
            length += flat_length(f, tap, wait);
        }
        Self {
            steps,
            flat,
            tap,
            wait,
            length,
            games,
        }
    }

    /// The timeline worked out again, its steps changed.
    fn again(&mut self) {
        *self = Self::with(std::mem::take(&mut self.steps), self.tap, self.wait);
    }

    /// From a flat list (a profile file's `down` / `up`): each down opens a group its up closes. Downs still open
    /// at the end close there (the end lets go of everything anyway).
    pub fn from_flat(list: Vec<Flat>) -> Result<Self, NestError> {
        // The groups open, outermost first: the target and the steps gathered so far.
        let mut open: Vec<(Target, Vec<Step>)> = Vec::new();
        let mut top: Vec<Step> = Vec::new();
        fn push(open: &mut [(Target, Vec<Step>)], top: &mut Vec<Step>, s: Step) {
            match open.last_mut() {
                Some((_, steps)) => steps.push(s),
                None => top.push(s),
            }
        }
        for f in list {
            match f {
                Flat::Tap { target, hold } => push(&mut open, &mut top, Step::Tap { target, hold }),
                Flat::Wait(d) => push(&mut open, &mut top, Step::Wait(d)),
                Flat::Down(t) => {
                    if open.iter().any(|(o, _)| *o == t) {
                        return Err(NestError::AlreadyDown(t));
                    }
                    open.push((t, Vec::new()));
                }
                Flat::Up(t) => match open.last() {
                    Some((o, _)) if *o == t => {
                        let (target, steps) = open.pop().expect("just looked");
                        push(&mut open, &mut top, Step::Hold { target, steps });
                    }
                    Some((inner, _)) if open.iter().any(|(o, _)| *o == t) => {
                        return Err(NestError::Crossed {
                            up: Box::new(t),
                            inner: Box::new(inner.clone()),
                        });
                    }
                    _ => return Err(NestError::NotDown(t)),
                },
            }
        }
        while let Some((target, steps)) = open.pop() {
            push(&mut open, &mut top, Step::Hold { target, steps });
        }
        Ok(Self::new(top))
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// The timeline: what the engine plays, what the profile file writes.
    pub fn flat(&self) -> &[Flat] {
        &self.flat
    }

    /// How long one run takes: a wait linked to the game counted at its fallback, the most it lasts with the game away
    /// (the repeat's next start, the editor's "3.2 s or more").
    pub fn length(&self) -> Duration {
        self.length
    }

    /// Its waits linked to the game, in time order.
    pub fn game_waits(&self) -> &[GameWait] {
        &self.games
    }

    /// Every wait's link, to change (a zone renamed, a name of the user's renamed): the timeline is worked out again after.
    pub fn edit_waits(&mut self, mut edit: impl FnMut(&mut Until)) {
        fn walk(steps: &mut [Step], edit: &mut impl FnMut(&mut Until)) {
            for s in steps {
                match s {
                    Step::Wait(Wait { until: Some(u), .. }) => edit(u),
                    Step::Hold { steps, .. } => walk(steps, edit),
                    Step::Tap { .. } | Step::Wait(_) => {}
                }
            }
        }
        walk(&mut self.steps, &mut edit);
        self.again();
    }

    /// What a run holds `at` this long after its start, and the wheel steps it starts between `from` and `at`
    /// (taps of `wheel-up` / `wheel-down`, one each).
    pub fn at(&self, from: Option<Duration>, at: Duration) -> (Vec<Target>, i32) {
        let (held, wheel, _) = self.at_with_games(from, at);
        (held, wheel)
    }

    /// [`Self::at`], and the game commands whose step starts between `from` and `at` (a tap or a group's down, each once:
    /// a one-shot sends then, never merged with another; a late wake loses none, as wheel steps). Game commands held `at`
    /// are in the held list too: the engine keeps those whose mark is held.
    pub fn at_with_games(
        &self,
        from: Option<Duration>,
        at: Duration,
    ) -> (Vec<Target>, i32, Vec<Sent<'_>>) {
        let mut held: Vec<Target> = Vec::new();
        let mut wheel = 0;
        let mut started = Vec::new();
        let mut t = Duration::ZERO;
        for step in &self.flat {
            if t > at {
                break;
            }
            match step {
                Flat::Tap { target, hold } => {
                    if at < t + hold.unwrap_or(self.tap) && !held.contains(target) {
                        held.push(target.clone());
                    }
                    if let Target::Mouse(b) = target
                        && b.is_wheel()
                        && from.is_none_or(|f| f < t)
                    {
                        wheel += if *b == MouseButton::WheelUp { 1 } else { -1 };
                    }
                    if let Target::Game(c, act) = target
                        && from.is_none_or(|f| f < t)
                    {
                        started.push((c, *act));
                    }
                }
                Flat::Down(target) => {
                    if let Target::Game(c, act) = target
                        && from.is_none_or(|f| f < t)
                    {
                        started.push((c, *act));
                    }
                    if !held.contains(target) {
                        held.push(target.clone());
                    }
                }
                Flat::Up(target) => held.retain(|h| h != target),
                Flat::Wait(_) => {}
            }
            t += flat_length(step, self.tap, self.wait);
        }
        // The end lets go of everything.
        if at >= self.length {
            held.clear();
        }
        // A wheel step has no "held".
        held.retain(|h| !matches!(h, Target::Mouse(b) if b.is_wheel()));
        (held, wheel, started)
    }

    /// When what a run holds changes next, after `at` (for the engine to wake in time).
    pub fn next_change(&self, at: Duration) -> Option<Duration> {
        let mut t = Duration::ZERO;
        for step in &self.flat {
            if let Flat::Tap { hold, .. } = step {
                let hold = hold.unwrap_or(self.tap);
                if t + hold > at {
                    return Some(if t > at { t } else { t + hold });
                }
            }
            if t > at {
                return Some(t);
            }
            t += flat_length(step, self.tap, self.wait);
        }
        (t > at).then_some(t)
    }

    /// The device buttons this macro presses, for the loop check (Q1).
    pub fn device_buttons(&self) -> impl Iterator<Item = InputRef> + '_ {
        self.targets().filter_map(|t| match t {
            Target::Device(input) => Some(*input),
            _ => None,
        })
    }

    /// Everything its steps press (a group's target once).
    pub fn targets(&self) -> impl Iterator<Item = &Target> {
        self.flat.iter().filter_map(|s| match s {
            Flat::Tap { target, .. } | Flat::Down(target) => Some(target),
            Flat::Up(_) | Flat::Wait(_) => None,
        })
    }

    /// Every target, to change (a vJoy button renumbered, …): the timeline is worked out again after.
    pub fn edit_targets(&mut self, mut edit: impl FnMut(&mut Target)) {
        fn walk(steps: &mut [Step], edit: &mut impl FnMut(&mut Target)) {
            for s in steps {
                match s {
                    Step::Tap { target, .. } => edit(target),
                    Step::Hold { target, steps } => {
                        edit(target);
                        walk(steps, edit);
                    }
                    Step::Wait(_) => {}
                }
            }
        }
        walk(&mut self.steps, &mut edit);
        self.again();
    }
}

/// "Use default timings" (DESIGN.md "The stack editor", point 9): every tap's hold back to the app's default, the
/// waits recording made gone; a wait typed or edited by hand stays. A group left with no step is a tap again.
pub fn default_timings(steps: &[Step]) -> Vec<Step> {
    steps
        .iter()
        .filter_map(|s| match s {
            Step::Tap { target, .. } => Some(Step::tap(target.clone())),
            Step::Hold { target, steps } => {
                let steps = default_timings(steps);
                Some(if steps.is_empty() {
                    Step::tap(target.clone())
                } else {
                    Step::Hold {
                        target: target.clone(),
                        steps,
                    }
                })
            }
            Step::Wait(w) if w.recorded => None,
            Step::Wait(w) => Some(Step::Wait(w.clone())),
        })
        .collect()
}

/// Whether "Use default timings" would change anything: a tap's own hold or a recorded wait.
pub fn has_own_timings(steps: &[Step]) -> bool {
    steps.iter().any(|s| match s {
        Step::Tap { hold, .. } => hold.is_some(),
        Step::Hold { steps, .. } => has_own_timings(steps),
        Step::Wait(w) => w.recorded,
    })
}

fn flatten(steps: &[Step], out: &mut Vec<Flat>) {
    for s in steps {
        match s {
            Step::Tap { target, hold } => out.push(Flat::Tap {
                target: target.clone(),
                hold: *hold,
            }),
            Step::Hold { target, steps } => {
                out.push(Flat::Down(target.clone()));
                flatten(steps, out);
                out.push(Flat::Up(target.clone()));
            }
            Step::Wait(d) => out.push(Flat::Wait(d.clone())),
        }
    }
}

/// `tap`: the default macro tap, the release after every tap too; `wait`: the default macro wait.
fn flat_length(step: &Flat, tap: Duration, wait: Duration) -> Duration {
    match step {
        Flat::Tap { hold, .. } => hold.unwrap_or(tap) + tap,
        Flat::Wait(w) => w.length.unwrap_or(wait),
        Flat::Down(_) | Flat::Up(_) => Duration::ZERO,
    }
}

/// How a button runs a macro again and again (Q6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Repeat {
    /// From the start of one run to the start of the next (a run still going finishes first). None: this PC's default.
    pub every: Option<Duration>,
    pub stop: RepeatStop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepeatStop {
    /// The next press of its button stops it (the default).
    Toggle,
    /// It repeats while its button is held.
    Held,
    /// This many runs in all.
    Runs(u32),
}

#[cfg(test)]
mod tests;
