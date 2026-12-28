//! Game devices (IDEAS.md "Game readers: the shape", step 1): a game's telemetry, piped in by its add-on, read as a
//! device of its own. The profile names what it reads; the names are matched to the add-on's list on connect.
//!
//! In the profile file:
//!
//! ```toml
//! from = { game = "star-citizen", value = "hull" }                    # a value with bounds: an axis
//! from = { game = "star-citizen", state = "gear", is = "deployed" }   # one value of a state: a button
//! ```
//!
//! A condition reads a state's value the same way (`when = [{ game = …, state = …, is = … }]`) and a value through a
//! zone, as an axis.

use crate::input::{Control, DeviceId, InputRef};

pub mod addon;
pub mod addon_list;
pub mod addon_rows;
pub mod catalogue;
pub mod command;
pub mod controls;
pub mod install;
pub mod link;
pub mod own;
pub mod typed;
pub mod value;

/// One add-on's inputs the profile reads, by name. Value `i` is [`Control::Value`]`(i + 1)`, state value `i` is
/// [`Control::Button`]`(i + 1)`: one pressed at a time, the add-on's to keep. Numbered in the order the profile names
/// them; only the names reach the file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameInputs {
    /// The add-on's signature (our arbitrary one, "star-citizen"): what its [`DeviceId`] is made from.
    pub signature: String,
    pub device: DeviceId,
    /// The values with bounds, by name ("hull").
    pub values: Vec<String>,
    /// The states' values: (the state, the value), ("gear", "deployed").
    pub states: Vec<(String, String)>,
    /// The numbers with a unit and no bounds ("airspeed"), [`Control::Number`]: their unit and default let-go margin
    /// when the add-on's list file says them (seeded), else unknown.
    pub numbers: Vec<GameNumber>,
    /// The names of the user's ("Type a name") among them, with their definitions: this PC's, or a profile's copy when
    /// this PC hasn't the name ("Add it").
    pub typed: Vec<Typed>,
    /// Its list's commands that are held (holdable or "while held"), by key, from its list file (seeded): a command not here is a
    /// one-shot. Read live, never stored in an action ([K14](../../docs/EDGE_CASES.md#output-risks)): an add-on update re-marks
    /// its buttons at the next load.
    pub marks: Vec<(String, addon::Mark)>,
    /// Its list's commands with an event (format 9), key then event, removed from this PC's catalogue or not: `gear_toggle`
    /// and `GEAR_TOGGLE` are one control ([`Self::one_control`]).
    pub events: Vec<(String, String)>,
    /// Its axes that rest at their low end (`rest = -1` in its list file: a throttle), by key (seeded): two levers merged onto
    /// one count from there, not from the middle (T12, [`crate::profile::Profile::merge_rest`]).
    pub low_axes: Vec<String>,
    /// Its controls that take a number (format 10, seeded): what a button may do with one, its range, its twins.
    pub value_commands: Vec<value::ValueCommand>,
    /// The user's own values ([`own`]): this PC's (seeded) and the profile's copies.
    pub own: Vec<own::OwnValue>,
    /// How a name set directly starts (`L:`), which takes decimals where an event takes whole numbers only: its list file's
    /// (format 11). None: no list file says, so nothing is refused for its decimals here.
    pub variables: Option<Vec<String>>,
}

/// A name of the user's a game's inputs number ([`typed`]): its definition, and whether it's this PC's (`bindings.toml`)
/// or only a profile's copy, the PC lacking it (shown orange, "Add it": IDEAS.md "Type a name", point 5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Typed {
    pub def: typed::TypedName,
    pub here: bool,
}

/// One game number, by name: its unit and its zones' default let-go margin, from the add-on's list file.
#[derive(Debug, Clone, PartialEq)]
pub struct GameNumber {
    pub name: String,
    /// The unit, a stable word ("knots", "feet-per-minute"; the shown text from the add-on's translation file).
    pub unit: Option<String>,
    /// How far past a zone's end the number goes before the zone lets go, in its unit (5 kt).
    pub margin: Option<f64>,
    /// The unit as shown after a number ("kt"; "notches" after anything but 1: `shown_many`), from the add-on's list
    /// (format 2): English for now, its translation file later. None: the unit's key word.
    pub shown: Option<String>,
    pub shown_many: Option<String>,
    /// Whole numbers only (flaps' notches): the zone panel takes no decimals.
    pub whole: bool,
}

// Finite numbers only (the list file refuses NaN): equality is total.
impl Eq for GameNumber {}

/// Why a name of the user's can't be renamed in a profile ([`GameInputs::rename_typed`]): the GUI words it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedClash {
    /// The profile already has an input of the new name: its own copy of it (a shared profile's, this PC lacking it).
    Name,
    /// Two of its words would be one: this word, a word removed that the profile still reads taken by another.
    Word(String),
    /// A parked stack of the profile already reads the new name: bringing it back would make two inputs one.
    Parked,
}

/// What one game input is, by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameInput<'a> {
    Value(&'a str),
    State { state: &'a str, is: &'a str },
    Number(&'a str),
}

impl GameInputs {
    pub fn new(signature: &str) -> Self {
        Self {
            signature: signature.to_string(),
            device: DeviceId::game(signature),
            values: Vec::new(),
            states: Vec::new(),
            numbers: Vec::new(),
            typed: Vec::new(),
            marks: Vec::new(),
            events: Vec::new(),
            low_axes: Vec::new(),
            value_commands: Vec::new(),
            own: Vec::new(),
            variables: None,
        }
    }

    /// Whether a value of this name takes decimals: a variable, not an event.
    fn takes_decimals(&self, name: &str) -> bool {
        (self.variables.as_ref()).is_none_or(|v| starts_as_one_of(name, v))
    }

    /// A value of the user's: this PC's (`here`), or a profile's copy, which says its numbers are raw. This PC's settings
    /// win whichever comes first. False: not added (one of the add-on's own keys, this PC's not set up yet, a copy twice).
    pub fn add_own(&mut self, def: &own::UserValue, here: bool) -> bool {
        let decimals = self.takes_decimals(&def.name);
        if self.value_commands.iter().any(|v| v.key == def.name)
            || (here && def.not_ready(decimals).is_some())
        {
            return false;
        }
        let new = own::OwnValue {
            command: def.command(decimals),
            def: def.clone(),
            here,
            carried: !here,
            theirs: false,
        };
        match (self.own.iter_mut()).find(|o| o.def.name.eq_ignore_ascii_case(&def.name)) {
            None => self.own.push(new),
            Some(o) if here && !o.here => {
                *o = own::OwnValue {
                    carried: o.carried,
                    ..new
                }
            }
            Some(o) if !here && !o.carried => o.carried = true,
            Some(_) => return false,
        }
        true
    }

    /// The value of the user's of this name, its numbers raw. None: not one, or this profile's numbers are the add-on's own
    /// ([`own::OwnValue::theirs`]).
    pub fn own(&self, name: &str) -> Option<&own::OwnValue> {
        (self.own.iter()).find(|o| !o.theirs && o.def.name.eq_ignore_ascii_case(name))
    }

    /// Whether `axis` ([`Self::one_axis`]'s) rests at its low end: a throttle, or a value of the user's.
    pub fn rests_low(&self, axis: &command::GameAxis) -> bool {
        self.low_axes.contains(&axis.name)
            || (self.axis_value(axis)).is_some_and(|v| v.own.is_some() && v.axis_rest() <= -1.0)
    }

    /// The value `axis` drives, if it is one's.
    pub fn axis_value(&self, axis: &command::GameAxis) -> Option<&value::ValueCommand> {
        match self.own(&axis.name) {
            Some(o) => o.command.as_ref(),
            None => {
                (self.value_commands.iter()).find(|v| v.key == axis.name || v.is_named(&axis.name))
            }
        }
    }

    /// `command` as the one control it is (IDEAS.md "The review of the window's pass", point 5): a key of the add-on's
    /// list with an event is that event, a name in other capitals the one known here. What has no event ("Brakes") or
    /// isn't known stays itself. Worked out as a profile is prepared, never per step; the profile keeps what it says.
    ///
    /// A value goes by its key (`flaps_set`, what the wire carries), whatever the profile calls it; the user's own by its
    /// name (its key is its link's).
    pub fn one_control(&self, command: &command::GameCommand) -> command::GameCommand {
        if let Some(o) = self.own(&command.name).filter(|_| command.typed) {
            return command::GameCommand {
                name: o.def.name.clone(),
                ..command.clone()
            };
        }
        if let Some(v) = self.value_of(command) {
            return command::GameCommand {
                game: command.game.clone(),
                name: v.key.clone(),
                typed: false,
            };
        }
        let name = match command.typed {
            true => &command.name,
            false => match self.events.iter().find(|(k, _)| *k == command.name) {
                Some((_, event)) => event,
                None => return command.clone(),
            },
        };
        let known = (self.typed_command(name).map(|t| &t.def.name)).or_else(|| {
            (self.events.iter().map(|(_, e)| e)).find(|e| e.eq_ignore_ascii_case(name))
        });
        command::GameCommand {
            game: command.game.clone(),
            name: known.unwrap_or(name).clone(),
            typed: true,
        }
    }

    /// The value `command` is: the user's own by its name, else by its event, a twin's or its key. None: a plain command, or
    /// one nobody here knows.
    pub fn value_of(&self, command: &command::GameCommand) -> Option<&value::ValueCommand> {
        if let Some(o) = self.own(&command.name).filter(|_| command.typed) {
            return o.command.as_ref();
        }
        (self.value_commands.iter()).find(|v| match command.typed {
            true => v.is_named(&command.name),
            false => v.key == command.name,
        })
    }

    /// `axis` by the add-on's key, whatever the profile calls it (a value's event or a twin's).
    pub fn one_axis(&self, axis: &command::GameAxis) -> command::GameAxis {
        let name = match self.own(&axis.name) {
            Some(o) => &o.def.name,
            None => self.axis_value(axis).map_or(&axis.name, |v| &v.key),
        };
        command::GameAxis {
            game: axis.game.clone(),
            name: name.clone(),
        }
    }

    /// The definition a command named to the game has: this PC's mark, else the profile's copy, else its list's (a demo
    /// removed from this PC's catalogue, used by its old key). None: nobody here says it (a hand-written name), or a key
    /// with no event, which needs no naming.
    pub fn command_def(&self, command: &command::GameCommand) -> Option<typed::TypedName> {
        // A value goes by its key, or named to the game with its ends: never as a plain command.
        if self.value_of(command).is_some() || (command.typed && self.own(&command.name).is_some())
        {
            return None;
        }
        let command = self.one_control(command);
        if !command.typed {
            return None;
        }
        if let Some(t) = self.typed_command(&command.name) {
            return Some(t.def.clone());
        }
        let (key, event) = (self.events.iter()).find(|(_, e)| *e == command.name)?;
        let mark = typed::TypedKind::Command(self.listed_mark(key));
        Some(typed::TypedName::new(event, None, mark))
    }

    /// A command of the user's by its name, case aside (the game's own rule).
    fn typed_command(&self, name: &str) -> Option<&Typed> {
        (self.typed.iter())
            .find(|t| t.def.kind.is_command() && t.def.name.eq_ignore_ascii_case(name))
    }

    /// The key of the add-on's own command `def` is, when `def` acts another way than its list says.
    pub fn changed_key(&self, def: &typed::TypedName) -> Option<&str> {
        let typed::TypedKind::Command(mark) = def.kind else {
            return None;
        };
        (self.events.iter())
            .find(|(k, e)| e.eq_ignore_ascii_case(&def.name) && self.listed_mark(k) != mark)
            .map(|(k, _)| k.as_str())
    }

    fn listed_mark(&self, key: &str) -> addon::Mark {
        (self.marks.iter())
            .find(|(k, _)| k == key)
            .map(|(_, m)| *m)
            .unwrap_or_default()
    }

    /// How `command` (one of this game's) behaves: its list's mark, or a typed one's own (K14: read live). Unknown: a one-shot.
    pub fn mark_of(&self, command: &command::GameCommand) -> addon::Mark {
        match self.command_def(command).map(|d| d.kind) {
            Some(typed::TypedKind::Command(m)) => m,
            _ if command.typed => addon::Mark::default(),
            _ => self.listed_mark(&command.name),
        }
    }

    /// The input reading a value, numbered if it's new.
    pub fn value(&mut self, name: &str) -> InputRef {
        let i = match self.values.iter().position(|v| v == name) {
            Some(i) => i,
            None => {
                self.values.push(name.to_string());
                self.values.len() - 1
            }
        };
        self.input(Control::Value(number(i)))
    }

    /// The input reading a number, numbered if it's new (its unit and margin unknown until a seed says them).
    pub fn number(&mut self, name: &str) -> InputRef {
        let i = match self.numbers.iter().position(|n| n.name == name) {
            Some(i) => i,
            None => {
                self.numbers.push(GameNumber {
                    name: name.to_string(),
                    unit: None,
                    margin: None,
                    shown: None,
                    shown_many: None,
                    whole: false,
                });
                self.numbers.len() - 1
            }
        };
        self.input(Control::Number(number(i)))
    }

    /// A number's unit and margin, by its control. None for a number this game doesn't have.
    pub fn number_of(&self, control: Control) -> Option<&GameNumber> {
        match control {
            Control::Number(n) => self.numbers.get(usize::from(n).checked_sub(1)?),
            _ => None,
        }
    }

    /// The input reading one value of a state, numbered if it's new.
    pub fn state(&mut self, state: &str, is: &str) -> InputRef {
        let i = match (self.states.iter()).position(|(s, v)| s == state && v == is) {
            Some(i) => i,
            None => {
                self.states.push((state.to_string(), is.to_string()));
                self.states.len() - 1
            }
        };
        self.input(Control::Button(number(i)))
    }

    /// A name of the user's: its inputs numbered (a state's values in their order, a range's value, a plain number with
    /// its unit), its definition kept. This PC's (`here`) wins over a profile's copy; a copy never replaces anything, nor
    /// does any name already numbered as the add-on's own (its key: never the user's, the form refuses it). False: not
    /// added.
    pub fn add_typed(&mut self, def: &typed::TypedName, here: bool) -> bool {
        let own = self.values.contains(&def.name)
            || self.states.iter().any(|(s, _)| *s == def.name)
            || self.numbers.iter().any(|n| n.name == def.name);
        // A command's name is the game's, case aside; a reading's as typed.
        let same = |t: &Typed| {
            t.def.name == def.name
                || (t.def.kind.is_command()
                    && def.kind.is_command()
                    && t.def.name.eq_ignore_ascii_case(&def.name))
        };
        match self.typed.iter_mut().find(|t| same(t)) {
            Some(t) if here && !t.here => {
                t.def = def.clone();
                t.here = true;
            }
            Some(_) => return false,
            None if own => return false,
            None => self.typed.push(Typed {
                def: def.clone(),
                here,
            }),
        }
        self.number_typed(def);
        true
    }

    /// A name of the user's renamed or edited on this PC (the form's Save, IDEAS.md "Type a name" point 8): `old`'s
    /// inputs take `new`'s name and every word its new one (`words`: old word, new word; a word not in it keeps its
    /// own), keeping their numbers, so whatever reads them (stacks, conditions, zones, game states, the cycle's rows)
    /// follows. Its definition becomes `new`, this PC's; a new word is numbered after. A word removed (in neither
    /// `words` nor `new`) that the profile reads (`read`) stays, its stacks orange as designed; one it doesn't read loses
    /// its word (never written, never matched: a word is 1 to 32 characters), so a renamed word can take it.
    /// Refused, nothing changed: an input of `new`'s name already here (a profile's own copy: merging two is the swap's,
    /// refused for now) or two words the profile reads made one.
    pub fn rename_typed(
        &mut self,
        old: &str,
        new: &typed::TypedName,
        words: &[(String, String)],
        read: impl Fn(Control) -> bool,
    ) -> Result<(), TypedClash> {
        let named = |n: &str| {
            self.values.iter().any(|v| v == n)
                || self.states.iter().any(|(s, _)| s == n)
                || self.numbers.iter().any(|x| x.name == n)
                || self.typed.iter().any(|t| t.def.name == n)
        };
        if new.name != old && named(&new.name) {
            return Err(TypedClash::Name);
        }
        // A word not renamed is kept when the new definition still has it and no other word was renamed onto it.
        let kept = |is: &str| {
            !words.iter().any(|(_, to)| to == is)
                && matches!(&new.kind, typed::TypedKind::Values(values) if values.iter().any(|v| v.is == is))
        };
        // Each of its words, by number, as it will be.
        let mut renamed: Vec<(usize, String)> = Vec::new();
        for (i, (_, is)) in (self.states.iter().enumerate()).filter(|(_, (s, _))| s == old) {
            let to = match words.iter().find(|(from, _)| from == is) {
                Some((_, to)) => to.clone(),
                None if kept(is) || read(Control::Button(number(i))) => is.clone(),
                None => String::new(),
            };
            // Case aside, as the form compares words.
            if !to.is_empty() && renamed.iter().any(|(_, w)| w.eq_ignore_ascii_case(&to)) {
                return Err(TypedClash::Word(to));
            }
            renamed.push((i, to));
        }
        for v in self.values.iter_mut().filter(|v| *v == old) {
            *v = new.name.clone();
        }
        for n in self.numbers.iter_mut().filter(|n| n.name == old) {
            n.name = new.name.clone();
        }
        for (i, is) in renamed {
            self.states[i] = (new.name.clone(), is);
        }
        match self.typed.iter_mut().find(|t| t.def.name == old) {
            Some(t) => {
                t.def = new.clone();
                t.here = true;
            }
            None => self.typed.push(Typed {
                def: new.clone(),
                here: true,
            }),
        }
        self.number_typed(new);
        Ok(())
    }

    /// A name of the user's numbered as its kind wants (a state's words in their order, a range's value, a plain
    /// number with its unit): what's already numbered keeps its number.
    fn number_typed(&mut self, def: &typed::TypedName) {
        match &def.kind {
            typed::TypedKind::Plain => {
                self.number(&def.name);
                if let Some(n) = self.numbers.iter_mut().find(|n| n.name == def.name) {
                    n.unit = Some(def.unit_key());
                    n.margin = Some(0.0);
                }
            }
            typed::TypedKind::Range { .. } => {
                self.value(&def.name);
            }
            typed::TypedKind::Values(values) => {
                for v in values {
                    self.state(&def.name, &v.is);
                }
            }
            // Sent, not read: no input.
            typed::TypedKind::Command(_) => {}
        }
    }

    /// A name of the user's, by its name.
    pub fn typed(&self, name: &str) -> Option<&Typed> {
        self.typed.iter().find(|t| t.def.name == name)
    }

    /// The input a name reads in this profile, if it has it (no number added).
    pub fn input_of(&self, name: &GameInput) -> Option<InputRef> {
        let control = match name {
            GameInput::Value(v) => Control::Value(number(self.values.iter().position(|x| x == v)?)),
            GameInput::State { state, is } => Control::Button(number(
                (self.states.iter()).position(|(s, i)| s == state && i == is)?,
            )),
            GameInput::Number(v) => {
                Control::Number(number(self.numbers.iter().position(|x| x.name == *v)?))
            }
        };
        Some(self.input(control))
    }

    /// Every input it numbers, by name: its values, then its states' values, then its numbers.
    pub fn inputs(&self) -> impl Iterator<Item = (InputRef, GameInput<'_>)> {
        let values = (self.values.iter().enumerate())
            .map(|(i, v)| (self.input(Control::Value(number(i))), GameInput::Value(v)));
        let states = (self.states.iter().enumerate()).map(|(i, (state, is))| {
            (
                self.input(Control::Button(number(i))),
                GameInput::State { state, is },
            )
        });
        let numbers = (self.numbers.iter().enumerate()).map(|(i, n)| {
            (
                self.input(Control::Number(number(i))),
                GameInput::Number(&n.name),
            )
        });
        values.chain(states).chain(numbers)
    }

    /// Every control it numbers (a profile reading them all: the tests' and the fake's).
    pub fn controls(&self) -> impl Iterator<Item = Control> + '_ {
        self.inputs().map(|(i, _)| i.control)
    }

    /// What an input of this game device is, by name. None for a number this game doesn't have.
    pub fn name_of(&self, control: Control) -> Option<GameInput<'_>> {
        match control {
            Control::Value(n) => {
                let name = self.values.get(usize::from(n).checked_sub(1)?)?;
                Some(GameInput::Value(name))
            }
            Control::Button(n) => {
                let (state, is) = self.states.get(usize::from(n).checked_sub(1)?)?;
                Some(GameInput::State { state, is })
            }
            Control::Number(n) => {
                let n = self.numbers.get(usize::from(n).checked_sub(1)?)?;
                Some(GameInput::Number(&n.name))
            }
            Control::Axis(_) | Control::Hat(_) | Control::Clicks(_) => None,
        }
    }

    fn input(&self, control: Control) -> InputRef {
        InputRef {
            device: self.device,
            control,
        }
    }
}

/// A game device's heartbeat, fed while its add-on talks ([`link::GameLink::feed`]): the device counts as present
/// whatever names the profile reads. Number 0, never a name's (names count from 1); nothing reads it.
pub const ALIVE: Control = Control::Value(0);

/// A game device's "quiet" (paused, a menu, loading, no data: [`link::Quiet`]), fed beside [`ALIVE`] while its add-on says so
/// (an input, so the step skip and a replay see it with nothing new). A wait linked to the
/// game freezes on it. Number 0, never a name's; nothing else reads it.
pub const QUIET: Control = Control::Button(0);

/// Whether `name` starts as one of `starts` (`L:`), case aside.
pub(crate) fn starts_as_one_of(name: &str, starts: &[String]) -> bool {
    (starts.iter())
        .any(|s| !s.is_empty() && (name.get(..s.len())).is_some_and(|n| n.eq_ignore_ascii_case(s)))
}

/// Number `i + 1`. Past 65,535 inputs of one game two would share the last number: unreachable, the add-on's list is
/// capped far below (512).
pub(crate) fn number(i: usize) -> u16 {
    u16::try_from(i + 1).unwrap_or(u16::MAX)
}

/// The game inputs of a profile, found or added by signature.
pub fn game_inputs<'a>(games: &'a mut Vec<GameInputs>, signature: &str) -> &'a mut GameInputs {
    match games.iter().position(|g| g.signature == signature) {
        Some(i) => &mut games[i],
        None => {
            games.push(GameInputs::new(signature));
            games.last_mut().expect("just pushed")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    #[test]
    fn a_game_device_is_told_from_its_id_alone() {
        let sc = DeviceId::game("star-citizen");
        assert!(sc.is_game());
        assert!(!sc.is_virtual());
        assert!(!sc.is_physical());
        assert_eq!(
            sc,
            DeviceId::game("star-citizen"),
            "the same on every machine"
        );
        assert_ne!(sc, DeviceId::game("msfs"));
        assert!(DeviceId::game("").is_game());
    }

    #[test]
    fn no_other_id_reads_as_a_game_device() {
        // Real devices: random, version 4.
        for _ in 0..1000 {
            let d = DeviceId(Uuid::new_v4());
            assert!(!d.is_game() && d.is_physical());
        }
        assert!(!DeviceId::ZONES.is_game());
        for i in [0, 1, 7, 65_535] {
            let merge = crate::profile::merge_input(i).device;
            assert!(!merge.is_game() && merge.is_virtual());
        }
        // Another version 8 without our mark.
        let other = DeviceId(uuid::Builder::from_custom_bytes([7; 16]).into_uuid());
        assert!(!other.is_game());
    }

    #[test]
    fn inputs_are_numbered_by_name_and_named_back() {
        let mut sc = GameInputs::new("star-citizen");
        let hull = sc.value("hull");
        let shields = sc.value("shields");
        let down = sc.state("gear", "deployed");
        let up = sc.state("gear", "retracted");
        assert_eq!(hull.control, Control::Value(1));
        assert_eq!(shields.control, Control::Value(2));
        assert_eq!(down.control, Control::Button(1));
        assert_eq!(up.control, Control::Button(2));
        assert_eq!(sc.value("hull"), hull, "found again, not added");
        assert_eq!(sc.state("gear", "deployed"), down);
        assert_eq!(hull.device, DeviceId::game("star-citizen"));
        assert_eq!(
            sc.name_of(Control::Button(2)),
            Some(GameInput::State {
                state: "gear",
                is: "retracted"
            })
        );
        assert_eq!(
            sc.name_of(Control::Value(1)),
            Some(GameInput::Value("hull"))
        );
        assert_eq!(sc.name_of(Control::Value(3)), None);
        assert_eq!(sc.name_of(Control::Button(0)), None);
    }
}
