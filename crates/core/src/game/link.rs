//! The link to a telemetry add-on (IDEAS.md "Game readers: the shape", step 1, PR 2): what it says on its stdout,
//! one line at a time, and what that gives the engine. Pure: the app's reader thread hands it the lines, the run
//! loop asks it what to feed, with the time passed in.
//!
//! **The wire** (version 1): plain ASCII lines, words apart by spaces. A key (a value's, a state's or one of its values)
//! is 1 to 64 of `a-z`, `0-9`, `_`, `-`, `.`: what a profile stores, the same in every language (the words the user sees
//! come from the add-on's own translation file, later).
//!
//! ```text
//! hello 1 star-citizen                  the protocol's version and the add-on's signature: first, and again after a
//!                                       restart of the game (it clears what was said before)
//! value hull 0 100                      a value with bounds, its range (min below max)
//! state gear retracted deploying deployed retracting
//!                                       a state and its values (at most 64)
//! number airspeed knots                 a number with a unit and no bounds (any finite value, never clamped); the unit
//!                                       a key word ("knots", "feet-per-minute"), the one its list file says
//! set hull 74.5                         a value now (inside its range, clamped otherwise; never NaN)
//! set gear deployed                     a state's value now
//! beat                                  the heartbeat, at least every 250 ms: none for a second is a dropout (D15)
//! quiet loading                         why the game says nothing (loading, paused, menu, no-data): the last values hold
//! live                                  the game talks again
//! closed                                the game closed: gone at once (M15)
//! set typed-3 2                         a name of the user's now ([`super::typed`]): a number, the key SideStick gave
//!                                       it in a `watch` on the add-on's stdin (an add-on with `typed_names` only)
//! unknown typed-3                       the game doesn't know that name (orange where it's used)
//! unknown gear_toggle                  the game doesn't know that command (format 5's `[[command]]`), checked at connect
//! ```
//!
//! The list (`value`, `state`) comes right after the `hello`: it closes at the first `set` or `beat`, and a declaration
//! after that is refused. The add-on is connected then: what it has is known.
//! After `closed`, nothing until a new `hello`, beats included (they would be refused). A `hello` again without a
//! `closed` (the game restarted unsaid) clears every value: until the add-on sets them again, nothing is fed, so past the
//! 9 s grace the game reads as gone, beating or not (nothing to read is nothing to read).
//!
//! A name of the user's is never in the list: SideStick asks for it (`watch`, `forget`), at the
//! add-on's start and live, and keeps it through a `hello` and a `closed` (the add-on goes on reading it).
//!
//! SideStick to the add-on, on its stdin: `send <key>` (a one-shot command of its list, or one of the user's by the key
//! SideStick gave it, output to the game), `start <key>` and `stop <key>` (a held one), besides `watch` and `forget`
//! ([`super::typed`]) and `map typed-4 GEAR_TOGGLE` (one of the user's names that sends: take it under that key; an
//! add-on with `typed_commands` only). A line it can't take: `unknown <key>`
//! back, nothing else.
//!
//! **Values** (format 10's `[[value_command]]`, by its key, numbers in the value's own unit; only to an add-on that lists it):
//! `put flaps_set 33` ("Set to"); `start brake 60` and `stop brake` ("Hold at": a second `start` changes the number, never let
//! go between); `step heading_bug_set -5`, with `wrap` after it round the ends ("Step": the add-on adds it to what its game
//! has); `axis flaps_set 0.25000`, -1 to 1 over its range, as any axis; `free flaps_set`: no profile drives that axis any more (it
//! went to its rest first): never told to the game again by itself. A `step` while the game is quiet is dropped by the
//! add-on, a `put` and a `start` go ([K12](EDGE_CASES.md#output-risks)).
//!
//! **The user's own values** (format 11's `[typed_values]`, [`super::own`]; an add-on without it is never told one):
//! `value typed-5 COWLFLAP1_SET` names one under a key of SideStick's; for an axis's, `ends typed-5 0 16383 0` after it, its
//! lowest, its highest and where it rests, in the game's own numbers, again when they change. Then as any value, its numbers
//! raw and never held to the ends: `put typed-5 8000`; `start typed-5 1 0`, the second number where it lets go, told at the
//! start (SideStick gone or the line lost, the add-on knows it); `stop typed-5`; `axis typed-5 0.25000`, over its ends;
//! `free typed-5`. Never a `step`. A name its game doesn't know: `unknown typed-5`.
//!
//! The add-on ends when its stdin closes (the app stopped or died). Anything else on a line is refused, the line
//! alone: the link goes on.

use std::collections::HashMap;
use std::time::Duration;

use super::GameInputs;
use super::own::{MAX_OWN, UserValue};
use super::typed::{MAX_TYPED, Reading, TypedName};
use crate::eval::InputState;
use crate::input::{Control, InputRef, InputValue};

/// The protocol's version this build speaks.
pub const VERSION: u32 = 1;

/// The longest line read, in bytes: the reader cuts there (and refuses the line).
pub const MAX_LINE: usize = 1024;

/// No heartbeat for this long: a dropout (the add-on crashed or hangs), its inputs no longer fed (D15's grace from
/// there, M15).
pub const LOST: Duration = Duration::from_secs(1);

/// The keys SideStick gives the names of the user's on the wire (`typed-1`): an add-on declares none of its own so.
const WATCH_PREFIX: &str = "typed-";

/// At most this many values and states declared, and values per state.
const MAX_INPUTS: usize = 512;
const MAX_STATE_VALUES: usize = 64;
const MAX_KEY: usize = 64;

/// Why the game says nothing, while its add-on is alive (the six points, point 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quiet {
    Loading,
    Paused,
    /// In the game's menus, no flight or mission running (MSFS: the world map, the hangar).
    Menu,
    NoData,
}

/// A line refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// Past [`MAX_LINE`], or not ASCII.
    TooLong,
    /// Not one of the words above, or the wrong count of words after it.
    Unknown,
    /// Anything before the `hello`, or after one of a version this build doesn't speak.
    NoHello,
    /// A `hello` of another version.
    Version(u32),
    /// A key with other characters, or too long.
    BadKey,
    /// A number that isn't one (NaN and the infinities too), or a range with min not below max.
    BadNumber,
    /// A `set` of something not declared, or a state's value not in its list.
    NotDeclared,
    /// Past [`MAX_INPUTS`] or [`MAX_STATE_VALUES`], or declared twice.
    TooMany,
    /// A `value` or `state` after the list closed (at the first `set` or `beat`).
    ListClosed,
}

/// What an add-on's list declared ([`GameLink::declared`]): its values, its states with their values, its numbers with
/// their unit.
pub type Declared<'a> = (
    Vec<&'a str>,
    Vec<(&'a str, &'a [String])>,
    Vec<(&'a str, &'a str)>,
);

/// What an add-on says now, by name ([`GameLink::now`]): its values (-1 … 1), its states' values, its numbers (in their
/// unit).
pub type Now = (
    Vec<(String, f64)>,
    Vec<(String, String)>,
    Vec<(String, f64)>,
);

#[derive(Debug, Clone)]
struct Value {
    min: f64,
    max: f64,
    now: Option<f64>,
}

/// A number with a unit and no bounds: any finite value, never clamped.
#[derive(Debug, Clone)]
struct Number {
    unit: String,
    now: Option<f64>,
}

#[derive(Debug, Clone)]
struct State {
    values: Vec<String>,
    now: Option<usize>,
}

/// What the run loop feeds this update.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Feed {
    /// The add-on is alive (quiet or not): its inputs the profile reads went in.
    Live,
    /// No heartbeat for [`LOST`], or no `hello` yet: nothing went in (a dropout once it was seen).
    Silent,
}

/// One add-on's link: what it declared and said last.
#[derive(Debug, Default, Clone)]
pub struct GameLink {
    /// From the `hello`; None before one, or after one of another version.
    signature: Option<String>,
    values: HashMap<String, Value>,
    states: HashMap<String, State>,
    numbers: HashMap<String, Number>,
    last_beat: Option<Duration>,
    quiet: Option<Quiet>,
    /// A `closed` not yet taken by the run loop: its signature.
    closed: Option<String>,
    /// Its stdout closed (it ended or crashed): it takes no command from then, though its heartbeat counts for [`LOST`]
    /// more (else a press in that second is counted sent and lost). A `hello` clears it.
    ended: bool,
    /// The list closed (the first `set` or `beat` since the `hello`): what the add-on has is known.
    listed: bool,
    /// The list just closed, not yet taken: the connect's checks run then.
    connected: bool,
    /// The last `hello` spoke another version (the doctor's "speaks version N").
    other_version: Option<u32>,
    /// How many times its game closed: the supervisor's restart count resets on each (IDEAS.md "Step 1, PR 3", point 7).
    closes: u64,
    /// Lines taken and refused since the last [`Self::take_counts`].
    lines: u64,
    refused: u64,
    /// When the first line with news (not a beat) since the last [`Self::take_news_at`] came: the lag to the step.
    news_at: Option<Duration>,
    /// The names of the user's it's asked to read ([`super::typed`]): kept through a `hello` and a `closed` (the add-on
    /// keeps reading them), their readings and "unknown" cleared.
    watches: Vec<Watch>,
    /// The commands it's asked to take, by the names the profiles run so far send ([`Self::sync_commands`]): apart from
    /// [`Self::watches`] and its limit, and only ever added to. A `forget` would leave what's held under the key with no
    /// way to stop it, and a game doesn't unlearn an event anyway.
    commands: Vec<Watch>,
    /// The user's own values it's asked to take ([`Self::sync_own`]), only ever added to, as the commands.
    own: Vec<Own>,
    /// Those with no room left ([`MAX_OWN`]), once each: said beside "Send" and in the session log.
    own_no_room: Vec<String>,
    /// The next watch's key number: never reused within the link.
    next_watch: u32,
    /// The "+ Add…" form's name, asked before it's saved ([`Self::try_name`]: "Now: 2", a new row at the reading now).
    /// Apart from the watches: never fed, never orange, never counted; kept through a `hello` and a `closed` as they are.
    trial: Option<Watch>,
    /// The commands the add-on said its game doesn't know (`unknown <key>` naming no watch): checked at its connect
    /// (MSFS refuses an unknown event at its map: the send probe). Cleared by a `hello`.
    unknown_commands: Vec<String>,
}

/// What the game says of the form's name ([`GameLink::trial`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TrialNow {
    /// Asked, no answer yet ("Checking…").
    Asked,
    /// Its reading now ("Now: 2").
    Reading(f64),
    /// The game doesn't know it.
    Unknown,
}

/// A value of the user's the add-on is asked to take: its key on the wire, its settings, and whether the game said it doesn't
/// know it.
#[derive(Debug, Clone)]
struct Own {
    key: String,
    def: UserValue,
    unknown: bool,
}

impl Own {
    /// Its lines for a new run or a new one: its name, then an axis's ends.
    fn lines(&self) -> Vec<String> {
        std::iter::once(format!("value {} {}", self.key, self.def.name))
            .chain(self.def.ends_line(&self.key))
            .collect()
    }
}

/// A name of the user's the add-on is asked to read: its key on the wire, its definition, its last reading, and whether
/// the game said it doesn't know it.
#[derive(Debug, Clone)]
struct Watch {
    key: String,
    def: TypedName,
    reading: Option<f64>,
    unknown: bool,
}

impl GameLink {
    /// One line from the add-on, at `now` (the app's clock): true when it changed what is fed (a value set to
    /// another, a new `hello`, `closed`), so the run loop is woken only then. A refused line changes nothing.
    pub fn line(&mut self, line: &str, now: Duration) -> Result<bool, Refused> {
        self.lines += 1;
        let r = self.apply(line, now);
        match r {
            Err(_) => self.refused += 1,
            Ok(true) => {
                self.news_at.get_or_insert(now);
            }
            Ok(false) => {}
        }
        r
    }

    fn apply(&mut self, line: &str, now: Duration) -> Result<bool, Refused> {
        if line.len() > MAX_LINE || !line.is_ascii() {
            return Err(Refused::TooLong);
        }
        let words: Vec<&str> = line.split_ascii_whitespace().collect();
        let Some((&first, rest)) = words.split_first() else {
            // An empty line: nothing said.
            return Ok(false);
        };
        if first == "hello" {
            let [version, signature] = rest else {
                return Err(Refused::Unknown);
            };
            let version: u32 = version.parse().map_err(|_| Refused::Unknown)?;
            // Whatever came before is over: a new game, or the same one started again.
            let closed = self.closed.take();
            *self = Self {
                lines: self.lines,
                refused: self.refused,
                closes: self.closes,
                closed,
                watches: std::mem::take(&mut self.watches),
                commands: std::mem::take(&mut self.commands),
                own: std::mem::take(&mut self.own),
                next_watch: self.next_watch,
                trial: self.trial.take(),
                ..Self::default()
            };
            self.clear_readings();
            if version != VERSION {
                self.other_version = Some(version);
                return Err(Refused::Version(version));
            }
            self.signature = Some(key(signature)?.to_string());
            self.last_beat = Some(now);
            return Ok(true);
        }
        if self.signature.is_none() {
            return Err(Refused::NoHello);
        }
        if matches!(first, "value" | "state" | "number") && self.listed {
            return Err(Refused::ListClosed);
        }
        let news = match (first, rest) {
            ("beat", []) => {
                // News only when it ends a silence: fed again.
                let lost = self.last_beat.is_none_or(|b| now.saturating_sub(b) >= LOST);
                self.last_beat = Some(now);
                lost
            }
            ("value", [name, min, max]) => {
                let (min, max) = (number(min)?, number(max)?);
                if min >= max {
                    return Err(Refused::BadNumber);
                }
                let name = key(name)?;
                self.room_for(name)?;
                self.values.insert(
                    name.to_string(),
                    Value {
                        min,
                        max,
                        now: None,
                    },
                );
                false
            }
            ("state", [name, values @ ..]) if !values.is_empty() => {
                let name = key(name)?;
                if values.len() > MAX_STATE_VALUES {
                    return Err(Refused::TooMany);
                }
                let mut list: Vec<String> = Vec::with_capacity(values.len());
                for v in values {
                    let v = key(v)?;
                    if list.iter().any(|l| l == v) {
                        return Err(Refused::TooMany);
                    }
                    list.push(v.to_string());
                }
                self.room_for(name)?;
                self.states.insert(
                    name.to_string(),
                    State {
                        values: list,
                        now: None,
                    },
                );
                false
            }
            ("number", [name, unit]) => {
                let (name, unit) = (key(name)?, key(unit)?);
                self.room_for(name)?;
                self.numbers.insert(
                    name.to_string(),
                    Number {
                        unit: unit.to_string(),
                        now: None,
                    },
                );
                false
            }
            ("unknown", [key]) if self.own.iter().any(|o| o.key == *key) => {
                let own = self.own.iter_mut().find(|o| o.key == *key);
                own.is_some_and(|o| !std::mem::replace(&mut o.unknown, true))
            }
            ("unknown", [key]) => {
                // Not read any more: its last reading goes (never fed while orange). A watch forgotten since: nothing.
                let mut asked = self.watches.iter_mut().chain(&mut self.commands);
                match asked.find(|w| w.key == *key) {
                    Some(w) => {
                        let was = (w.unknown, w.reading.take());
                        w.unknown = true;
                        was != (true, None)
                    }
                    None => {
                        // The form's name: said to the form, never fed.
                        if let Some(t) = self.trial.as_mut().filter(|t| t.key == *key) {
                            t.reading = None;
                            t.unknown = true;
                            false
                        } else if key.starts_with("typed-") {
                            // A watch forgotten since.
                            false
                        } else {
                            // A command its game doesn't know (output to the game): said once.
                            let key = super::link::key(key)?;
                            let new = !self.unknown_commands.iter().any(|c| c == key);
                            if new {
                                self.unknown_commands.push(key.to_string());
                            }
                            new
                        }
                    }
                }
            }
            ("set", [name, what]) => {
                if let Some(v) = self.values.get_mut(*name) {
                    let now = Some(number(what)?.clamp(v.min, v.max));
                    std::mem::replace(&mut v.now, now) != now
                } else if let Some(n) = self.numbers.get_mut(*name) {
                    let now = Some(number(what)?);
                    std::mem::replace(&mut n.now, now) != now
                } else if let Some(s) = self.states.get_mut(*name) {
                    let i =
                        (s.values.iter().position(|v| v == what)).ok_or(Refused::NotDeclared)?;
                    s.now.replace(i) != Some(i)
                } else if let Some(w) = self.watches.iter_mut().find(|w| w.key == *name) {
                    let now = Some(number(what)?);
                    // Read again (another aircraft has it): no longer unknown.
                    let known = std::mem::replace(&mut w.unknown, false);
                    std::mem::replace(&mut w.reading, now) != now || known
                } else if let Some(t) = self.trial.as_mut().filter(|t| t.key == *name) {
                    // The form's name: said to the form, never fed.
                    t.reading = Some(number(what)?);
                    t.unknown = false;
                    false
                } else if name.starts_with(WATCH_PREFIX) {
                    // A watch forgotten since (its `forget` on its way): nothing, as `unknown`.
                    number(what)?;
                    false
                } else {
                    return Err(Refused::NotDeclared);
                }
            }
            ("quiet", [why]) => {
                self.quiet = Some(match *why {
                    "loading" => Quiet::Loading,
                    "paused" => Quiet::Paused,
                    "menu" => Quiet::Menu,
                    "no-data" => Quiet::NoData,
                    _ => return Err(Refused::Unknown),
                });
                false
            }
            ("live", []) => {
                self.quiet = None;
                false
            }
            ("closed", []) => {
                // Gone: nothing it said holds any more, until a new `hello`.
                *self = Self {
                    lines: self.lines,
                    refused: self.refused,
                    closes: self.closes + 1,
                    closed: self.signature.take(),
                    watches: std::mem::take(&mut self.watches),
                    commands: std::mem::take(&mut self.commands),
                    own: std::mem::take(&mut self.own),
                    next_watch: self.next_watch,
                    trial: self.trial.take(),
                    ..Self::default()
                };
                self.clear_readings();
                true
            }
            _ => return Err(Refused::Unknown),
        };
        if matches!(first, "set" | "beat") && !self.listed {
            self.listed = true;
            self.connected = true;
        }
        Ok(news)
    }

    /// A new name fits: not declared yet, and the list isn't full.
    fn room_for(&self, name: &str) -> Result<(), Refused> {
        // The names of the user's keys: never one of the add-on's.
        if name.starts_with(WATCH_PREFIX) {
            return Err(Refused::BadKey);
        }
        if self.values.contains_key(name)
            || self.states.contains_key(name)
            || self.numbers.contains_key(name)
            || self.values.len() + self.states.len() + self.numbers.len() >= MAX_INPUTS
        {
            return Err(Refused::TooMany);
        }
        Ok(())
    }

    /// Its watches' readings and "unknown" forgotten (a new `hello`, `closed`): the add-on says them again.
    fn clear_readings(&mut self) {
        let asked = self.watches.iter_mut().chain(&mut self.commands);
        for w in asked.chain(self.trial.as_mut()) {
            w.reading = None;
            w.unknown = false;
        }
        for o in &mut self.own {
            o.unknown = false;
        }
    }

    /// The names of the user's it should read now (this PC's, for an add-on that takes them): the lines for its stdin,
    /// a `forget` for each one gone or whose unit changed, a `watch` for each one new (or its unit changed). A change of
    /// its values or range only is SideStick's alone: no line. Past [`MAX_TYPED`], the rest are left out. The commands
    /// among them are passed over: what a profile sends says those ([`Self::sync_commands`]).
    pub fn sync(&mut self, defs: &[TypedName]) -> Vec<String> {
        let mut lines = Vec::new();
        let defs = || defs.iter().filter(|d| !d.kind.is_command());
        self.watches.retain(|w| {
            let kept = defs().any(|d| d.name == w.def.name && d.unit == w.def.unit);
            if !kept {
                lines.push(format!("forget {}", w.key));
            }
            kept
        });
        for def in defs() {
            if let Some(w) = self.watches.iter_mut().find(|w| w.def.name == def.name) {
                w.def = def.clone();
            } else if self.watches.len() < MAX_TYPED {
                let watch = self.new_watch(def);
                lines.extend(watch.def.ask_lines(&watch.key));
                self.watches.push(watch);
            }
        }
        lines
    }

    /// The commands the profile now running sends, with their marks ([`crate::game::GameInputs::command_def`]): the lines
    /// for its stdin, a `map` for each one not named yet, a `mark` for one that acts another way now. Those of the
    /// profiles before stay named (never a `forget`: [`Self::commands`]). For before that profile's first send.
    pub fn sync_commands(&mut self, defs: &[TypedName]) -> Vec<String> {
        use super::typed::{MAX_CONTROLS, TypedKind};
        let mut lines = Vec::new();
        for def in defs {
            let TypedKind::Command(now) = def.kind else {
                continue;
            };
            let same = |w: &&mut Watch| w.def.name.eq_ignore_ascii_case(&def.name);
            if let Some(w) = self.commands.iter_mut().find(same) {
                if w.def.kind != def.kind {
                    lines.push(format!("mark {} {}", w.key, now.word()));
                    w.def.kind = def.kind.clone();
                }
            } else if self.commands.len() < MAX_CONTROLS {
                let watch = self.new_watch(def);
                lines.extend(watch.def.ask_lines(&watch.key));
                self.commands.push(watch);
            }
        }
        lines
    }

    /// The user's own values the profile now running drives, or the one being tried: the lines for its stdin, a `value` for
    /// each one not named yet, its `ends` when they changed. Those before stay named, as the commands do. Past [`MAX_OWN`]
    /// in one run of SideStick, the rest are left out ([`Self::own_no_room`]).
    pub fn sync_own(&mut self, defs: &[UserValue]) -> Vec<String> {
        let mut lines = Vec::new();
        for def in defs {
            let same = |o: &&mut Own| o.def.name.eq_ignore_ascii_case(&def.name);
            if let Some(o) = self.own.iter_mut().find(same) {
                let was = o.def.ends_line(&o.key);
                o.def = def.clone();
                lines.extend((o.def.ends_line(&o.key)).filter(|now| Some(now) != was.as_ref()));
            } else if self.own.len() < MAX_OWN {
                let own = Own {
                    key: self.new_key(),
                    def: def.clone(),
                    unknown: false,
                };
                lines.extend(own.lines());
                self.own.push(own);
            } else if !(self.own_no_room.iter()).any(|n| n.eq_ignore_ascii_case(&def.name)) {
                self.own_no_room.push(def.name.clone());
            }
        }
        lines
    }

    /// The user's own values it had no room for since Switch on.
    pub fn own_no_room(&self) -> &[String] {
        &self.own_no_room
    }

    /// An axis output's own value: its key by its exact name. Our own axes' keys are often an event's name in lower case, never
    /// to be taken for the user's; the engine gives the user's as they spelled it.
    pub fn own_axis_key(&self, name: &str) -> Option<&str> {
        (self.own.iter())
            .find(|o| o.def.name == name)
            .map(|o| o.key.as_str())
    }

    /// A value of the user's, by its name: the key it goes under (`put typed-5 1`), and whether the game said it doesn't know
    /// it, case aside. None: not named to it ([`Self::sync_own`]).
    pub fn own_key(&self, name: &str) -> Option<(&str, bool)> {
        (self.own.iter())
            .find(|o| o.def.name.eq_ignore_ascii_case(name))
            .map(|o| (o.key.as_str(), o.unknown))
    }

    /// A key never used before.
    fn new_key(&mut self) -> String {
        self.next_watch += 1;
        format!("{WATCH_PREFIX}{}", self.next_watch)
    }

    /// `def` under a key of its own.
    fn new_watch(&mut self, def: &TypedName) -> Watch {
        Watch {
            key: self.new_key(),
            def: def.clone(),
            reading: None,
            unknown: false,
        }
    }

    /// The "+ Add…" form's name, asked before it's saved (None: the form closed, or its field emptied): the lines for the
    /// add-on's stdin, a `forget` for the one asked before, a `watch` under a new key. The same name and unit again: none.
    pub fn try_name(&mut self, def: Option<&TypedName>) -> Vec<String> {
        // Only what the wire carries: a name with a character it can't (`|`, an accent) or too long is never asked, the one
        // before forgotten (the form says its problem). Its values and range are SideStick's alone.
        use crate::game::typed::TypedProblem as P;
        let def = def.filter(|d| {
            !(d.problems().iter()).any(|p| {
                matches!(
                    p,
                    P::NoName | P::NameTooLong | P::UnitTooLong | P::BadCharacter
                )
            })
        });
        let same = |t: &Watch| def.is_some_and(|d| d.name == t.def.name && d.unit == t.def.unit);
        if self.trial.as_ref().is_some_and(same) || (def.is_none() && self.trial.is_none()) {
            return Vec::new();
        }
        let mut lines: Vec<String> = (self.trial.take())
            .map(|t| format!("forget {}", t.key))
            .into_iter()
            .collect();
        if let Some(def) = def {
            let watch = self.new_watch(def);
            lines.push(def.watch_line(&watch.key));
            self.trial = Some(watch);
        }
        lines
    }

    /// What the game says of the form's name, if one is asked: its name, its unit (an answer read in another unit is
    /// stale for the form) and its state.
    pub fn trial(&self) -> Option<(&str, Option<&str>, TrialNow)> {
        let t = self.trial.as_ref()?;
        let now = match (t.unknown, t.reading) {
            (true, _) => TrialNow::Unknown,
            (false, Some(v)) => TrialNow::Reading(v),
            (false, None) => TrialNow::Asked,
        };
        Some((t.def.name.as_str(), t.def.unit.as_deref(), now))
    }

    /// Every `watch`, `map` and `value` line: for a new run of the add-on (it starts knowing none).
    pub fn watch_lines(&self) -> Vec<String> {
        (self
            .watches
            .iter()
            .chain(&self.commands)
            .chain(self.trial.as_ref()))
        .flat_map(|w| w.def.ask_lines(&w.key))
        .chain(self.own.iter().flat_map(Own::lines))
        .collect()
    }

    /// The commands the game said it doesn't know (`unknown <key>`, checked at connect): orange where they're sent.
    pub fn unknown_commands(&self) -> &[String] {
        &self.unknown_commands
    }

    /// Whether a command sent now reaches the game: it talks ([`Self::alive`]: a heartbeat within [`LOST`]), its list
    /// said, not closed. Else the app drops it and counts it, never queued for later (a hung add-on would play it late).
    /// Quiet (a paused sim, a menu) takes it too: [K12](EDGE_CASES.md#output-risks).
    pub fn takes_commands(&self, now: Duration) -> bool {
        self.alive(now) && self.listed && self.closed.is_none() && !self.ended
    }

    /// Whether a held command's `stop` goes in: always while its process reads its stdin, lost or closed (IDEAS.md "Held
    /// commands", the review's point 2: a dropped stop leaves the brakes on; it reads it when it wakes). Only an add-on
    /// ended takes none (its own end stopped what it held: K11).
    pub fn takes_a_stop(&self) -> bool {
        !self.ended
    }

    /// The names of the user's the game said it doesn't know (`unknown`): orange where they're used (point 4).
    pub fn unknown(&self) -> Vec<&str> {
        (self.watches.iter().chain(&self.commands))
            .filter(|w| w.unknown)
            .map(|w| w.def.name.as_str())
            .chain((self.own.iter().filter(|o| o.unknown)).map(|o| o.def.name.as_str()))
            .collect()
    }

    /// A command of the user's, by its name: the key it goes under (`send typed-4`), and whether the game said it doesn't
    /// know it, case aside. None: not named to it ([`Self::sync_commands`]).
    pub fn command_key(&self, name: &str) -> Option<(&str, bool)> {
        (self.commands.iter())
            .find(|w| w.def.name.eq_ignore_ascii_case(name))
            .map(|w| (w.key.as_str(), w.unknown))
    }

    /// What a name of the user's reads now, if it's watched and the add-on said it.
    fn typed_reading(&self, name: &str) -> Option<Reading> {
        let w = self.watches.iter().find(|w| w.def.name == name)?;
        Some(w.def.read(w.reading?))
    }

    /// Whether a name of the user's is watched as this kind of input (a state with this word, a range, a plain number).
    fn typed_has(&self, input: &super::GameInput) -> bool {
        use super::typed::TypedKind;
        let def = |name: &str| {
            self.watches
                .iter()
                .find(|w| w.def.name == name)
                .map(|w| &w.def)
        };
        match *input {
            super::GameInput::Value(v) => {
                def(v).is_some_and(|d| matches!(d.kind, TypedKind::Range { .. }))
            }
            super::GameInput::Number(n) => def(n).is_some_and(|d| d.kind == TypedKind::Plain),
            super::GameInput::State { state, is } => def(state).is_some_and(|d| match &d.kind {
                TypedKind::Values(values) => values.iter().any(|v| v.is == is),
                _ => false,
            }),
        }
    }

    /// The add-on's stdout closed (it ended or crashed): its heartbeat stops, so it's a dropout after [`LOST`]. Not
    /// "closed": only the add-on knows the game closed. It takes no command from now on.
    pub fn eof(&mut self) {
        self.ended = true;
    }

    /// The list just closed (once): the add-on connected, what it has is known. The run loop checks it then: the
    /// profile's names it doesn't have ([`Self::missing`]), its list against its file.
    pub fn take_connected(&mut self) -> bool {
        std::mem::take(&mut self.connected)
    }

    /// How many times its game closed so far (it said `closed`).
    pub fn closes(&self) -> u64 {
        self.closes
    }

    /// Whether it talks: a `hello` of this version and a heartbeat within [`LOST`] (`now`: the app's clock).
    pub fn alive(&self, now: Duration) -> bool {
        self.signature.is_some() && self.last_beat.is_some_and(|b| now.saturating_sub(b) < LOST)
    }

    /// The version its last `hello` spoke, when this build doesn't (the doctor's line).
    pub fn other_version(&self) -> Option<u32> {
        self.other_version
    }

    /// The profile's names for this game the add-on doesn't have (a typo, a field a patch renamed: IDEAS.md "Step 1,
    /// PR 3", point 8), among those it reads (`reads`, this game's controls). Empty before its list closed: nothing is
    /// known yet.
    pub fn missing<'a>(
        &self,
        game: &'a GameInputs,
        reads: impl IntoIterator<Item = Control>,
    ) -> Vec<super::GameInput<'a>> {
        if !self.listed {
            return Vec::new();
        }
        (reads.into_iter())
            .filter_map(|c| game.name_of(c))
            .filter(|name| !self.typed_has(name))
            .filter(|name| match name {
                super::GameInput::Value(v) => !self.values.contains_key(*v),
                super::GameInput::State { state, is } => !self
                    .states
                    .get(*state)
                    .is_some_and(|st| st.values.iter().any(|x| x == is)),
                super::GameInput::Number(n) => self.number_in(game, n).is_none(),
            })
            .collect()
    }

    /// Number `name` of `game`, when the add-on declared it in the unit the profile expects (its list file's, when
    /// known): a zone typed in knots never reads km/h. None otherwise (a missing name).
    fn number_in(&self, game: &GameInputs, name: &str) -> Option<&Number> {
        let n = self.numbers.get(name)?;
        let expected = (game.numbers.iter()).find(|x| x.name == name)?;
        (expected.unit.as_deref().is_none_or(|u| u == n.unit)).then_some(n)
    }

    /// What its list declared: the keys of its values, its states (with their values) and its numbers (with their
    /// unit), checked against its file at connect.
    pub fn declared(&self) -> Declared<'_> {
        let values = self.values.keys().map(String::as_str).collect();
        let states = (self.states.iter())
            .map(|(k, s)| (k.as_str(), s.values.as_slice()))
            .collect();
        let numbers = (self.numbers.iter())
            .map(|(k, n)| (k.as_str(), n.unit.as_str()))
            .collect();
        (values, states, numbers)
    }

    /// The signature its `hello` gave: which game device it is.
    pub fn signature(&self) -> Option<&str> {
        self.signature.as_deref()
    }

    /// Why the game is quiet, if it is.
    pub fn quiet(&self) -> Option<Quiet> {
        self.quiet
    }

    /// The game closed since the last call (once), its device: the run loop tells the engine
    /// ([`crate::eval::Evaluator::game_closed`]); nothing is fed meanwhile.
    pub fn take_closed(&mut self) -> Option<crate::input::DeviceId> {
        self.closed.take().map(|s| crate::input::DeviceId::game(&s))
    }

    /// When the oldest news not taken yet came (at the app's clock): the run loop measures its lag to the step.
    pub fn take_news_at(&mut self) -> Option<Duration> {
        self.news_at.take()
    }

    /// Lines taken and refused since the last call.
    pub fn take_counts(&mut self) -> (u64, u64) {
        let counts = (self.lines, self.refused);
        self.lines = 0;
        self.refused = 0;
        counts
    }

    /// Every value it knows now, by name (the device view's live lines: whatever the profile reads): each
    /// value with bounds in -1 … 1 as fed, each state's value. Empty while silent (as [`Self::feed`]).
    pub fn now(&self, now: Duration) -> Now {
        if !self.last_beat.is_some_and(|b| now.saturating_sub(b) < LOST) {
            return Default::default();
        }
        let mut values: Vec<(String, f64)> = (self.values.iter())
            .filter_map(|(name, v)| {
                Some((name.clone(), 2.0 * (v.now? - v.min) / (v.max - v.min) - 1.0))
            })
            .collect();
        let mut states: Vec<(String, String)> = (self.states.iter())
            .filter_map(|(name, s)| Some((name.clone(), s.values.get(s.now?)?.clone())))
            .collect();
        let mut numbers: Vec<(String, f64)> = (self.numbers.iter())
            .filter_map(|(name, n)| Some((name.clone(), n.now?)))
            .collect();
        for w in &self.watches {
            let name = w.def.name.clone();
            match w.reading.map(|r| w.def.read(r)) {
                Some(Reading::Axis(a)) => values.push((name, a)),
                Some(Reading::Number(n)) => numbers.push((name, n)),
                Some(Reading::State(Some(i))) => {
                    if let super::typed::TypedKind::Values(v) = &w.def.kind {
                        states.push((name, v[i].is.clone()));
                    }
                }
                Some(Reading::State(None)) | None => {}
            }
        }
        (values, states, numbers)
    }

    /// Puts into `out` the inputs of `game` (the profile's names for this add-on) it knows a value of, at `now`.
    /// Only what the profile reads goes in (`reads`, this game's controls: [`crate::profile::Profile::game_reads`]),
    /// though `game` numbers the add-on's whole list (one numbering, the GUI's and the engine's: seeded from its list
    /// file); the step skip compares them all. Nothing while silent. A value the add-on didn't declare, or hasn't set
    /// yet, stays out (not read, as a control a device doesn't have).
    pub fn feed(
        &self,
        game: &GameInputs,
        reads: impl IntoIterator<Item = Control>,
        now: Duration,
        out: &mut InputState,
    ) -> Feed {
        let alive = self.signature.as_deref() == Some(game.signature.as_str())
            && self.last_beat.is_some_and(|b| now.saturating_sub(b) < LOST);
        if !alive {
            return Feed::Silent;
        }
        // Its heartbeat: the game device present while its add-on talks, even when every name the profile reads is one
        // it doesn't have (C13's "read as off", not a dropout: a live add-on was flagged "lost" past the grace).
        out.insert(at(game, super::ALIVE), InputValue::Axis(0.0));
        if self.quiet.is_some() {
            out.insert(at(game, super::QUIET), InputValue::Button(true));
        }
        for control in reads {
            match game.name_of(control) {
                Some(super::GameInput::Value(name)) => {
                    if let Some(v) = self.values.get(name)
                        && let Some(now) = v.now
                    {
                        let axis = 2.0 * (now - v.min) / (v.max - v.min) - 1.0;
                        out.insert(at(game, control), InputValue::Axis(axis));
                    } else if let Some(Reading::Axis(axis)) = self.typed_reading(name) {
                        out.insert(at(game, control), InputValue::Axis(axis));
                    }
                }
                Some(super::GameInput::State { state, is }) => {
                    if let Some(s) = self.states.get(state)
                        && let Some(now) = s.now
                    {
                        out.insert(at(game, control), InputValue::Button(s.values[now] == is));
                    } else if let Some(w) = self.watches.iter().find(|w| w.def.name == state)
                        && let Some(r) = w.reading
                        && let super::typed::TypedKind::Values(values) = &w.def.kind
                        && values.iter().any(|v| v.is == is)
                    {
                        // Between two values (the lever moving): none of them.
                        let on =
                            matches!(w.def.read(r), Reading::State(Some(i)) if values[i].is == is);
                        out.insert(at(game, control), InputValue::Button(on));
                    }
                }
                Some(super::GameInput::Number(name)) => {
                    if let Some(n) = self.number_in(game, name)
                        && let Some(now) = n.now
                    {
                        out.insert(at(game, control), InputValue::Number(now));
                    } else if !self.numbers.contains_key(name)
                        && let Some(Reading::Number(now)) = self.typed_reading(name)
                    {
                        out.insert(at(game, control), InputValue::Number(now));
                    }
                }
                None => {}
            }
        }
        Feed::Live
    }
}

fn at(game: &GameInputs, control: Control) -> InputRef {
    InputRef {
        device: game.device,
        control,
    }
}

/// A key: 1 to 64 of `a-z 0-9 _ - .`.
pub(crate) fn key(word: &str) -> Result<&str, Refused> {
    let ok = !word.is_empty()
        && word.len() <= MAX_KEY
        && (word.bytes())
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-.".contains(&b));
    ok.then_some(word).ok_or(Refused::BadKey)
}

/// A finite number.
fn number(word: &str) -> Result<f64, Refused> {
    let n: f64 = word.parse().map_err(|_| Refused::BadNumber)?;
    n.is_finite().then_some(n).ok_or(Refused::BadNumber)
}

#[cfg(test)]
mod tests;
