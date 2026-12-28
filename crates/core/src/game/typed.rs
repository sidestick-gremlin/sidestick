//! "Type a name" (IDEAS.md "Type a name"): a game input of the user's own, the game's own name for it (MSFS's SimConnect
//! name, `L:XMLVAR_Gear_Lever`), read by the add-on as a number, and made by what the user types into one of the three
//! kinds SideStick already has:
//!
//! - **values typed** ("0 Up, 1 Off, 2 Down"): a **state**, one value per typed value; a reading matching none (1.5
//!   while the lever moves) is none of them;
//! - **a range typed** (min and max): a **value with bounds**, read as 0 to 100 % (as Star Citizen's hull);
//! - **neither**: a **plain number**, its zones give it its meaning (as Airspeed).
//!
//! Its identity is its name as typed (trimmed, its spaces single): what the profile names (`state = "L:…"`), what the
//! add-on is asked to read. Never one of the add-on's own keys (those are keys, checked at the form).
//!
//! The wire, SideStick to the add-on (its stdin; only to an add-on whose `addon.toml` says `typed_names = true`):
//!
//! ```text
//! watch typed-3 L:XMLVAR_Gear_Lever|number     read this name under this key, in this unit (empty: the add-on's own)
//! forget typed-3                               stop reading it
//! ```
//!
//! The add-on answers on its stdout with `set typed-3 2` (a number, any time after its `hello`) or `unknown typed-3`
//! (the game doesn't know the name). The keys are SideStick's, never reused within one link.

/// At most this many names of the user's an add-on reads.
pub const MAX_TYPED: usize = 64;
/// At most this many controls in an add-on's catalogue: a guard against a broken file, past the longest list a game has
/// (MSFS's 1,838), never one a user meets.
pub const MAX_CONTROLS: usize = 4000;
/// The longest name or unit, in characters.
pub const MAX_NAME: usize = 128;
/// The longest typed value's word ("Up").
pub const MAX_WORD: usize = 32;
/// At most this many values typed (a state's limit on the wire).
pub const MAX_VALUES: usize = 64;
/// The unit's key word when none is typed: the add-on's own default.
pub const NO_UNIT: &str = "number";

/// A table of names of the user's that couldn't be read (typed by hand, a later build's looser limits, a name twice):
/// kept as it was and written back at every save, never dropped by SideStick; the user removes it (IDEAS.md "Type a name"
/// point 7). Its content is kept, not its layout: comments and spacing go, as in the rest of the file.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptTyped {
    /// Its place among the add-on's tables as read (0 the first): written back there, so a save moves nothing and its
    /// reason ("name 2") still holds.
    pub at: usize,
    /// Its lines, the header left out: one `key = value` a line, each ending with a newline.
    pub text: String,
    /// Why it couldn't be read, in the CLI's English (the session log's line).
    pub why: String,
}

/// A name of the user's: the game's own, its unit (None: the add-on's default) and what it becomes.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedName {
    pub name: String,
    pub unit: Option<String>,
    pub kind: TypedKind,
}

// Finite numbers only (checked): equality is total.
impl Eq for TypedName {}

/// What a name of the user's becomes, by what was typed.
#[derive(Debug, Clone, PartialEq)]
pub enum TypedKind {
    /// Nothing typed: a plain number.
    Plain,
    /// A range: a value with bounds, 0 to 100 %.
    Range { min: f64, max: f64 },
    /// Values typed: a state.
    Values(Vec<TypedValue>),
    /// Not read: a command the game takes by this name (an event: MSFS's `GEAR_TOGGLE`), sent once per edge by a button
    /// (output to the game; IDEAS.md "Output to the game", point 11: kept per PC as a read name is, `sends = "event"`),
    /// with its mark (`mark = "holdable"`; one-shot by default). No unit.
    Command(super::addon::Mark),
}

impl TypedKind {
    /// A command it sends (any mark), not a name it reads.
    pub fn is_command(&self) -> bool {
        matches!(self, Self::Command(_))
    }
}

/// One value typed: the number the game says and the user's word for it.
#[derive(Debug, Clone, PartialEq)]
pub struct TypedValue {
    pub at: f64,
    pub is: String,
}

/// What's wrong with a name of the user's: the form says it (the GUI's words).
#[derive(Debug, Clone, PartialEq)]
pub enum TypedProblem {
    /// No name typed.
    NoName,
    /// Past [`MAX_NAME`].
    NameTooLong,
    /// A character the wire can't carry (`|`, not ASCII, a control character), in the name or the unit.
    BadCharacter,
    /// The unit past [`MAX_NAME`].
    UnitTooLong,
    /// A value typed without its word, or a word past [`MAX_WORD`].
    BadWord,
    /// The same word twice (case aside).
    WordTwice(String),
    /// The same number twice.
    ValueTwice(f64),
    /// Past [`MAX_VALUES`].
    TooManyValues,
    /// A number that isn't one, or a range with its min not below its max.
    BadNumber,
    /// The add-on has that name already: one of the user's, or one of its own keys.
    Taken,
    /// Past [`MAX_TYPED`] (a command, [`MAX_CONTROLS`]) for this add-on.
    TooMany,
    /// A control that takes a value (MSFS's `AXIS_…`, `…_SET`), typed or picked for a button: refused until value commands
    /// (sent with none it would be 0, a throttle or a trim put to 0).
    TakesValue,
    /// The add-on takes no names of the user's (no `typed_names` in its `addon.toml`).
    NotTaken,
}

/// What a reading gives, by the kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Reading {
    /// A state: the value it equals, or none (between two).
    State(Option<usize>),
    /// A value with bounds, in -1 … 1 (clamped).
    Axis(f64),
    /// A plain number.
    Number(f64),
}

/// A name as kept: trimmed, its spaces single.
pub fn tidy(name: &str) -> String {
    name.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A character the wire carries: printable ASCII but `|`.
fn carried(c: char) -> bool {
    (' '..='~').contains(&c) && c != '|'
}

impl TypedName {
    /// A name of the user's, tidied: its name, its unit (an empty one is none) and its values' words trimmed.
    pub fn new(name: &str, unit: Option<&str>, kind: TypedKind) -> Self {
        let kind = match kind {
            TypedKind::Values(values) => TypedKind::Values(
                (values.into_iter())
                    .map(|v| TypedValue {
                        at: v.at,
                        is: tidy(&v.is),
                    })
                    .collect(),
            ),
            other => other,
        };
        Self {
            name: tidy(name),
            // A command has no unit.
            unit: (unit.map(tidy)).filter(|u| !u.is_empty() && !kind.is_command()),
            kind,
        }
    }

    /// What's wrong with it, if anything.
    pub fn problems(&self) -> Vec<TypedProblem> {
        let mut problems = Vec::new();
        if self.name.is_empty() {
            problems.push(TypedProblem::NoName);
        } else if self.name.chars().count() > MAX_NAME {
            problems.push(TypedProblem::NameTooLong);
        }
        if self
            .unit
            .as_ref()
            .is_some_and(|u| u.chars().count() > MAX_NAME)
        {
            problems.push(TypedProblem::UnitTooLong);
        }
        let texts = std::iter::once(&self.name).chain(&self.unit);
        if texts.flat_map(|t| t.chars()).any(|c| !carried(c)) {
            problems.push(TypedProblem::BadCharacter);
        }
        match &self.kind {
            TypedKind::Plain | TypedKind::Command(_) => {}
            TypedKind::Range { min, max } => {
                if !(min.is_finite() && max.is_finite() && min < max) {
                    problems.push(TypedProblem::BadNumber);
                }
            }
            TypedKind::Values(values) => {
                if values.len() > MAX_VALUES {
                    problems.push(TypedProblem::TooManyValues);
                }
                for (i, v) in values.iter().enumerate() {
                    if !v.at.is_finite() {
                        problems.push(TypedProblem::BadNumber);
                    }
                    if v.is.is_empty() || v.is.chars().count() > MAX_WORD {
                        problems.push(TypedProblem::BadWord);
                    }
                    let before = &values[..i];
                    if before.iter().any(|b| b.is.eq_ignore_ascii_case(&v.is)) && !v.is.is_empty() {
                        problems.push(TypedProblem::WordTwice(v.is.clone()));
                    }
                    if before.iter().any(|b| same(b.at, v.at)) {
                        problems.push(TypedProblem::ValueTwice(v.at));
                    }
                }
            }
        }
        problems.dedup();
        problems
    }

    /// Its unit as a key word, the one its number's zones are typed in: the unit lowercased, its spaces dashes, what a
    /// key can't hold left out; [`NO_UNIT`] when none.
    pub fn unit_key(&self) -> String {
        let key: String = (self.unit.as_deref().unwrap_or_default().chars())
            .map(|c| {
                if c == ' ' {
                    '-'
                } else {
                    c.to_ascii_lowercase()
                }
            })
            .filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "_-.".contains(*c))
            .take(64)
            .collect();
        if key.is_empty() { NO_UNIT.into() } else { key }
    }

    /// What a reading of the game's gives.
    pub fn read(&self, v: f64) -> Reading {
        match &self.kind {
            TypedKind::Plain => Reading::Number(v),
            TypedKind::Range { min, max } => Reading::Axis(
                (2.0 * (v.clamp(*min, *max) - min) / (max - min) - 1.0).clamp(-1.0, 1.0),
            ),
            TypedKind::Values(values) => Reading::State(values.iter().position(|t| same(t.at, v))),
            // Never read (never watched): a number, should a reading come.
            TypedKind::Command(_) => Reading::Number(v),
        }
    }

    /// Its line asking the add-on to read it under `key`; a command's, to take it under `key` (`map typed-4 GEAR_TOGGLE`:
    /// named to the game, never sent by the map itself).
    /// Its lines for a new run or a new name: [`Self::watch_line`], then a held command's mark (`mark typed-4 while-held`;
    /// an add-on before format 8 ignores the word, its commands one-shots).
    pub(crate) fn ask_lines(&self, key: &str) -> Vec<String> {
        let mut lines = vec![self.watch_line(key)];
        if let TypedKind::Command(mark) = &self.kind
            && mark.is_held()
        {
            lines.push(format!("mark {key} {}", mark.word()));
        }
        lines
    }

    pub(crate) fn watch_line(&self, key: &str) -> String {
        if self.kind.is_command() {
            return format!("map {key} {}", self.name);
        }
        format!(
            "watch {key} {}|{}",
            self.name,
            self.unit.as_deref().unwrap_or_default()
        )
    }
}

/// Two numbers the same, as a typed value and a reading: within a millionth, of the larger one above 1 (the wire
/// carries six decimals; a big number's float noise).
fn same(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * a.abs().max(b.abs()).max(1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lever() -> TypedName {
        TypedName::new(
            "  L:XMLVAR_Gear_Lever ",
            None,
            TypedKind::Values(vec![
                TypedValue {
                    at: 0.0,
                    is: "Up".into(),
                },
                TypedValue {
                    at: 1.0,
                    is: " Off".into(),
                },
                TypedValue {
                    at: 2.0,
                    is: "Down".into(),
                },
            ]),
        )
    }

    #[test]
    fn a_name_is_tidied_and_checked() {
        let l = lever();
        assert_eq!(l.name, "L:XMLVAR_Gear_Lever");
        assert!(l.problems().is_empty());
        let TypedKind::Values(v) = &l.kind else {
            unreachable!()
        };
        assert_eq!(v[1].is, "Off");
        let t = TypedName::new("GEAR   HANDLE POSITION", Some("  "), TypedKind::Plain);
        assert_eq!(
            (t.name.as_str(), t.unit.as_deref()),
            ("GEAR HANDLE POSITION", None)
        );
        let bad =
            |name: &str, unit: Option<&str>, kind| TypedName::new(name, unit, kind).problems();
        assert_eq!(bad(" ", None, TypedKind::Plain), [TypedProblem::NoName]);
        assert_eq!(
            bad("A|B", None, TypedKind::Plain),
            [TypedProblem::BadCharacter]
        );
        assert_eq!(
            bad("A", Some("é"), TypedKind::Plain),
            [TypedProblem::BadCharacter]
        );
        assert_eq!(
            bad(&"A".repeat(129), None, TypedKind::Plain),
            [TypedProblem::NameTooLong]
        );
        let range = |min, max| TypedKind::Range { min, max };
        assert_eq!(bad("A", None, range(1.0, 1.0)), [TypedProblem::BadNumber]);
        assert_eq!(
            bad("A", None, range(0.0, f64::NAN)),
            [TypedProblem::BadNumber]
        );
        let values = |v: &[(f64, &str)]| {
            TypedKind::Values(
                v.iter()
                    .map(|(at, is)| TypedValue {
                        at: *at,
                        is: (*is).into(),
                    })
                    .collect(),
            )
        };
        assert_eq!(
            bad("A", None, values(&[(0.0, "Up"), (1.0, "up")])),
            [TypedProblem::WordTwice("up".into())]
        );
        assert_eq!(
            bad("A", None, values(&[(0.0, "Up"), (0.0, "Down")])),
            [TypedProblem::ValueTwice(0.0)]
        );
        assert_eq!(
            bad("A", None, values(&[(0.0, " ")])),
            [TypedProblem::BadWord]
        );
        let many: Vec<(f64, String)> = (0..65).map(|i| (f64::from(i), format!("v{i}"))).collect();
        let many: Vec<(f64, &str)> = many.iter().map(|(a, s)| (*a, s.as_str())).collect();
        assert_eq!(bad("A", None, values(&many)), [TypedProblem::TooManyValues]);
    }

    /// Values typed: the one a reading equals, none in between; a range: -1 … 1, clamped; neither: the number.
    #[test]
    fn a_reading_becomes_its_kind() {
        let l = lever();
        assert_eq!(l.read(0.0), Reading::State(Some(0)));
        assert_eq!(l.read(2.000_000_1), Reading::State(Some(2)));
        assert_eq!(l.read(1.5), Reading::State(None), "the lever moving");
        let r = TypedName::new("A", None, TypedKind::Range { min: 0.0, max: 1.0 });
        assert_eq!(r.read(0.5), Reading::Axis(0.0));
        assert_eq!(r.read(1.0), Reading::Axis(1.0));
        assert_eq!(r.read(7.0), Reading::Axis(1.0));
        assert_eq!(r.read(-1.0), Reading::Axis(-1.0));
        let p = TypedName::new("A", Some("Feet per minute"), TypedKind::Plain);
        assert_eq!(p.read(-512.25), Reading::Number(-512.25));
        assert_eq!(p.unit_key(), "feet-per-minute");
        assert_eq!(l.unit_key(), NO_UNIT);
        assert_eq!(
            TypedName::new("A", Some("%/s"), TypedKind::Plain).unit_key(),
            "s"
        );
    }

    #[test]
    fn its_watch_line() {
        assert_eq!(
            lever().watch_line("typed-1"),
            "watch typed-1 L:XMLVAR_Gear_Lever|"
        );
        let p = TypedName::new(
            "GEAR HANDLE POSITION",
            Some("percent over 100"),
            TypedKind::Plain,
        );
        assert_eq!(
            p.watch_line("typed-2"),
            "watch typed-2 GEAR HANDLE POSITION|percent over 100"
        );
    }
}
