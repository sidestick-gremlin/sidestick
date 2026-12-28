//! An add-on's list file, `addon.toml` beside its exe in its own subfolder of the add-ons folder (IDEAS.md "Step 1,
//! PR 3", points 2 and 4): what it is, the game version it reads, the exe SideStick starts and the inputs it declares
//! with their words. What the card, the editor and the condition form read while the game is closed; at connect, the
//! wire's own list is checked against it.
//!
//! ```toml
//! format = 3
//! signature = "star-citizen"      # the wire's `hello`, the profile's `game = …`
//! game = "Star Citizen"           # the game's name, as shown
//! reads = "4.5"                   # the game version it reads (the card: "SideStick add-on for 4.5")
//! exe = "sc-telemetry.exe"        # a bare file name in this folder: no path, no arguments
//! typed_names = true              # format 3, optional: it takes names of the user's ("Type a name")
//! typed_commands = true           # format 7, optional: and commands of the user's (their names that send)
//!
//! [typed_form]                    # format 4, optional: the "+ Add…" form's words, the add-on's own (IDEAS.md "Type a name")
//! example = "L:XMLVAR_Gear_Lever" # the name field's example (else neutral words)
//! unit_hint = "number, bool, knots" # the unit field's hint
//! unchecked = ["L:"]             # names it can't check (made when first asked): never orange, they read 0
//! unchecked_hint = "…"            # under "Now: 0" for one of those
//! same_reading = "…"              # after "the same number twice" for one of those
//!
//! [needs]                         # optional: a file of the game's it loads, the user can point at ("Find it…")
//! file = "SimConnect.dll"        # the picker's filter: a bare file name
//! name = "SimConnect"            # as the card says it: "Can't find SimConnect"
//!
//! [[value]]
//! key = "hull"
//! name = "Hull"
//!
//! [[state]]
//! key = "gear"
//! name = "Landing gear"
//! values = ["retracted", "deploying", "deployed", "retracting"]
//!
//! [[number]]                      # a number with a unit and no bounds
//! key = "airspeed"
//! name = "Airspeed"
//! unit = "knots"                  # a key word: what a zone on it is typed in
//! margin = 5                      # its zones' default let-go margin, in its unit
//! shown = "kt"                    # format 2, optional: the unit as shown (else its key word)
//! shown_many = "kt"               # format 2, optional: after anything but 1 ("notches")
//! whole = false                   # format 2, optional: whole numbers only (a notch)
//!
//! [[command]]                     # format 5: a command SideStick may send (IDEAS.md "Output to the game")
//! key = "gear_toggle"             # its own keys, apart from the inputs'
//! name = "Toggle the landing gear"
//! mark = "one-shot"              # optional: "one-shot" (the default), "holdable" (start, stop) or "while-held" (repeated) (held ones: format 8, `start` and `stop`)
//! range = [0, 100]                # optional: a value command, its range (a fixed value or a step: later steps; an axis is an [[axis]])
//! essential = true                # optional: among the game's own essentials (MSFS's `main` tag): seeds "Most used"
//! category = "Gear"               # optional: its category in the menu (none: the list flat)
//! event = "GEAR_TOGGLE"           # format 9, optional: the game's own name for it, one control with the catalogue's
//!
//! [[axis]]                        # format 6: an axis SideStick may drive (output to the game, its axes)
//! key = "throttle"                # its own keys, apart from the inputs' and the commands'
//! name = "Throttle"
//! rest = -1.0                     # optional: where it goes at Off and when nothing drives it, -1 to 1 (default 0, the middle)
//! category = "Engines"            # optional, as a command's
//! event = "AXIS_THROTTLE_SET"     # format 9, optional, as a command's
//!
//! [[control_category]]            # format 9: the controls catalogue's starting categories, the rule's order ([`super::controls`])
//! key = "lights"
//! name = "Lights"
//! words = ["LIGHT", "STROBES"]    # a control's name with one of these as a whole part files here (the first category wins)
//! pages = ["Electrical"]          # else one of these pages of `catalogue.toml`
//! ```
//!
//! ```toml
//! [[value_command]]               # format 10: a control that takes a number, a button's or an axis's ([`super::value`])
//! key = "heading_bug_set"         # on the wire; its own among the commands and the axes too
//! event = "HEADING_BUG_SET"       # what the user sees and the profile says
//! category = "Autopilot"
//! unit = "°"
//! range = [0, 359]
//! least = 1                       # the smallest step (default 1)
//! round = true                    # it goes round: "Wrap around" offered
//! does = [{ step = 5 }, { set = 0 }] # a button's choices, the first picked, each with its first number; none: an axis's only
//! rest = 0                        # where "Hold at" lets go and an axis goes at Off (default: 0 inside its range, else its low end)
//! covers = ["throttle1"]          # the values this one moves too, by key
//! switch = true                   # On or Off (a light): no unit or range, never an axis's
//! same = ["AP_HEADING_SET"]       # the game's other names for the same thing
//! start = true                    # in the catalogue from the start (default: the user adds it)
//! ```
//!
//! ```toml
//! version = "1.1"                 # format 11, optional: the add-on's own version (none counts as older than any)
//! needs_sidestick = "tester build 13" # format 11, optional: what it needs, in words, only ever shown
//!
//! [typed_values]                  # format 11: it takes values of the user's own ([`super::own`])
//! variables = ["L:"]              # names set directly, decimals too, by their start; any other is an event: whole numbers
//! watch = "watch the plane"       # optional: beside "Send" in "Try it"
//! try_when = "Switch on with a flight loaded to try it" # optional: why it's grayed while its game can't show it
//! ```
//!
//! **The header** ([`Header`]): `format`, `signature`, `short`, `version` and `needs_sidestick` are read alone first, whatever
//! the rest holds, by any SideStick from format 11 on. They never change their meaning.
//!
//! Format 10 also has `hidden = true` on a `[[command]]`: still taken, for old profiles, in no catalogue and no menu.
//!
//! Format 9 also has, at the top: `command_ways = ["one-shot", "while-held"]` (the ways its game takes a command of the
//! user's; default all) and `[value_names]` (`starts`, `parts`: a name that takes a value, never a button's).

use std::time::Duration;

use serde::Deserialize;

use super::link;
use super::value::{FileValueCommand, ValueCommand};

/// The newest list format this SideStick reads.
pub const FORMAT: u32 = 11;

/// The longest `version` and `needs_sidestick`, in characters.
const MAX_HEADER_WORDS: usize = 40;

/// What any `addon.toml` says of itself, a newer SideStick's too ([`Self::read`]): enough to say "MSFS 2.0 needs a newer
/// SideStick" of a file this one can't read (IDEAS.md "Adding and updating an add-on", the review's points 1 and 2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub signature: String,
    /// None: not said, or not a number.
    pub format: Option<u32>,
    pub short: Option<String>,
    pub version: Option<String>,
    /// In words ("tester build 13"): shown, never compared (the tester builds were all 0.4.0).
    pub needs_sidestick: Option<String>,
}

impl Header {
    /// Read alone, everything else in the file ignored, one of its own of another shape too. None: not an add-on's file (no
    /// signature, or not TOML).
    pub fn read(text: &str) -> Option<Self> {
        let file: toml::Table = toml::from_str(text).ok()?;
        let words = |k: &str| {
            let v = file.get(k)?.as_str()?.trim();
            (!v.is_empty()).then(|| v.chars().take(MAX_HEADER_WORDS).collect::<String>())
        };
        let signature = file.get("signature")?.as_str()?;
        Some(Self {
            signature: link::key(signature).ok()?.to_string(),
            format: (file.get("format").and_then(toml::Value::as_integer))
                .and_then(|f| u32::try_from(f).ok()),
            short: words("short"),
            version: words("version"),
            needs_sidestick: words("needs_sidestick"),
        })
    }
}

/// What a list file says.
#[derive(Debug, Clone, PartialEq)]
pub struct AddonFile {
    pub signature: String,
    pub game: String,
    /// Its game's short name ("MSFS"), where room is short: the card's line "Add-on for MSFS 2020".
    pub short: Option<String>,
    pub reads: String,
    pub exe: String,
    pub values: Vec<Named>,
    pub states: Vec<NamedState>,
    pub numbers: Vec<NamedNumber>,
    /// Format 3: it takes names of the user's ("Type a name", `typed_names = true`): SideStick's form offers them, the
    /// add-on reads them ([`super::typed`]). Only where it applies.
    pub typed_names: bool,
    /// Format 7: it takes commands of the user's too (`typed_commands = true`, needs `typed_names`): their names that
    /// send (`sends = "event"`), mapped by `map` and sent by their key (IDEAS.md "Output to the game", point 11).
    pub typed_commands: bool,
    /// A file of the game's it loads and may not find (`[needs]`): "Find it…" points at it, passed as `--needs <path>`.
    pub needs: Option<Needs>,
    /// Format 4: the "+ Add…" form's words, its own (`[typed_form]`: nothing MSFS's in
    /// SideStick). Default: none, the form's neutral words.
    pub typed_form: TypedForm,
    /// Format 5: the commands SideStick may send it, in its list's order.
    pub commands: Vec<Command>,
    /// Format 6: the axes SideStick may drive, in its list's order; then the values an axis can drive (format 10), each as an
    /// axis of its key.
    pub axes: Vec<GameAxisDef>,
    /// Format 10: the controls that take a number, in its list's order ([`super::value`]).
    pub value_commands: Vec<ValueCommand>,
    /// Format 9: the controls catalogue's starting categories, in the rule's order ([`super::controls`]).
    pub control_categories: Vec<ControlCategory>,
    /// Format 9: the ways its game takes a command of the user's ("Held" hidden for MSFS, whose events
    /// have no stop). All three when it says none.
    pub command_ways: Vec<Mark>,
    /// Format 9: which names take a value, when the catalogue doesn't have them.
    pub value_names: ValueNames,
    /// Format 11: it takes values of the user's own ([`super::own`]). None: they stay grayed.
    pub typed_values: Option<TypedValues>,
    /// Format 11: its own version, for people ("1.1").
    pub version: Option<String>,
    /// Format 11: the SideStick it needs, in words, only ever shown.
    pub needs_sidestick: Option<String>,
}

/// `[typed_values]`: the add-on takes values of the user's own.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypedValues {
    /// How a name set directly starts (MSFS's `L:`): it takes decimals, and is never a command. Any other name is an event,
    /// which takes whole numbers only.
    #[serde(default)]
    pub variables: Vec<String>,
    /// Beside "Send" in "Try it" ("watch the plane"), and why it's grayed while its game can't show it: its own words, as
    /// `[typed_form]`'s (SideStick knows no game). None: SideStick's neutral ones.
    #[serde(default)]
    pub watch: Option<String>,
    #[serde(default)]
    pub try_when: Option<String>,
}

/// `[[control_category]]`: a starting category of the controls catalogue and what files there (IDEAS.md "The controls
/// catalogue": the rule is the add-on's, SideStick only applies it, [`AddonFile::rule`]).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ControlCategory {
    pub key: String,
    pub name: String,
    /// Whole parts of a name (between underscores; a plural or a number after it allowed): `LIGHT`, or `AP_` for a first
    /// part only.
    #[serde(default)]
    pub words: Vec<String>,
    /// The game docs' pages (`catalogue.toml`'s command categories) whose controls no word placed.
    #[serde(default)]
    pub pages: Vec<String>,
}

/// `[value_names]`: a name whose first part is one of `starts`, or with one of `parts`, takes a value (MSFS's `AXIS_…` and
/// `…_SET`): sent with none it would be 0, a throttle or a trim put to 0.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ValueNames {
    #[serde(default)]
    pub starts: Vec<String>,
    #[serde(default)]
    pub parts: Vec<String>,
}

/// How a command behaves when sent (IDEAS.md "Output to the game", point 3: the add-on marks each, no setting for the
/// user; the review's point 5: a "while held" one is repeated by the add-on, at its game's rate).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mark {
    /// One send.
    #[default]
    OneShot,
    /// The game's own start and stop: the press starts it, the release stops it.
    Holdable,
    /// Repeated by the add-on from the press to the release (MSFS's trim steps).
    WhileHeld,
}

impl Mark {
    /// Held from the press to the release (holdable or "while held"): a level in the engine, started and stopped (IDEAS.md
    /// "Held commands", the review's point 1); a one-shot is an event.
    pub fn is_held(self) -> bool {
        self != Self::OneShot
    }

    /// The three, in the menus' order.
    pub const ALL: [Self; 3] = [Self::OneShot, Self::Holdable, Self::WhileHeld];

    /// Its word in the files (`mark = "holdable"`).
    pub fn word(self) -> &'static str {
        match self {
            Self::OneShot => "one-shot",
            Self::Holdable => "holdable",
            Self::WhileHeld => "while-held",
        }
    }

    /// From its word in the files.
    pub fn from_word(word: &str) -> Option<Self> {
        (Self::ALL.into_iter()).find(|m| m.word() == word)
    }
}

/// `[[command]]`: a command an add-on takes.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Command {
    pub key: String,
    pub name: String,
    #[serde(default)]
    pub mark: Mark,
    /// A value command's range (min below max).
    #[serde(default)]
    pub range: Option<[f64; 2]>,
    /// Among the game's own essentials (MSFS's `main` tag; the list postponed).
    #[serde(default)]
    pub essential: bool,
    /// Its category in the menu ("Gear", "Lights"; the catalogue's, in our words): none, the add-on's list flat.
    #[serde(default)]
    pub category: Option<String>,
    /// The game's own name for it (format 9, `GEAR_TOGGLE`): one control with the catalogue's of that name. None: its own
    /// creation ("Brakes"), known by its key.
    #[serde(default)]
    pub event: Option<String>,
    /// Still taken, for old profiles, in no catalogue and no menu (format 10).
    #[serde(default)]
    pub hidden: bool,
}

/// `[[axis]]`: an axis an add-on takes (output to the game, its axes). On the wire its value is -1 to 1
/// (`axis <key> <value>`): the add-on owns its game's range and direction (MSFS's elevator reads the other way round, the
/// send probe), so a stick mapped straight works as the game's own binding of it would.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GameAxisDef {
    pub key: String,
    pub name: String,
    /// Where it goes at Off, a profile switch or when nothing drives it, -1 to 1 (K11, as vJoy's, the add-on declaring
    /// it): a throttle's idle is -1. Default 0, the middle.
    #[serde(default)]
    pub rest: f64,
    /// Its category in the menu, as a command's.
    #[serde(default)]
    pub category: Option<String>,
    /// The game's own name for it (format 9), as a command's.
    #[serde(default)]
    pub event: Option<String>,
}

/// `[typed_form]`: what an add-on that takes names of the user's says in the "+ Add…" form (IDEAS.md "Type a name" points 4
/// and 8), in English for now (its translation file later, as `shown`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TypedForm {
    /// The name field's example ("L:XMLVAR_Gear_Lever").
    #[serde(default)]
    pub example: Option<String>,
    /// A command's (format 7, `typed_commands`): "GEAR_TOGGLE".
    #[serde(default)]
    pub command_example: Option<String>,
    /// The unit field's hint ("number, bool, knots").
    #[serde(default)]
    pub unit_hint: Option<String>,
    /// The names it can't check, by their start ("L:", MSFS's: made when first asked, they read 0 and are never unknown).
    #[serde(default)]
    pub unchecked: Vec<String>,
    /// The gray hint under "Now: 0" for one of those.
    #[serde(default)]
    pub unchecked_hint: Option<String>,
    /// Said after the refusal of the same number twice, for one of those ("did the lever move? Check the name").
    #[serde(default)]
    pub same_reading: Option<String>,
}

impl TypedForm {
    /// Whether the add-on can't check `name` (it starts as one of [`Self::unchecked`]).
    pub fn unchecked(&self, name: &str) -> bool {
        self.unchecked
            .iter()
            .any(|u| !u.is_empty() && name.starts_with(u.as_str()))
    }
}

/// `[needs]`: a file of the game's an add-on loads (the MSFS add-on's `SimConnect.dll`), which the user can point at when
/// it isn't where the add-on looks (IDEAS.md "The MSFS add-on, its first step", point 4 (a) to (c)).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Needs {
    /// Its file name, the picker's filter ("SimConnect.dll").
    pub file: String,
    /// How the card says it ("SimConnect").
    pub name: String,
}

/// The exit code of an add-on that can't find the file it needs (`[needs]`): not a crash, never started again by
/// itself; a pick ("Find it…") or the next Switch on tries again (not the game's next start: SideStick can't see it once
/// the add-on has ended).
pub const NEEDS_ITS_FILE: i32 = 3;

/// The exit code of an add-on whose file is there but won't load (a wrong version, a missing runtime): as
/// [`NEEDS_ITS_FILE`], its card "Can't load SimConnect".
pub const CANT_LOAD_ITS_FILE: i32 = 4;

/// Why an add-on can't use the file it needs (`[needs]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileTrouble {
    /// Not there ([`NEEDS_ITS_FILE`]).
    NotFound,
    /// There, but it won't load ([`CANT_LOAD_ITS_FILE`]).
    WontLoad,
}

/// An add-on ended with `code`: its file's trouble (parked, no crash counted) rather than a crash. Only an add-on that
/// declares `[needs]` (`declares`): another one's code 3 or 4 is a crash like any other.
pub fn file_trouble(code: Option<i32>, declares: bool) -> Option<FileTrouble> {
    match code {
        Some(NEEDS_ITS_FILE) if declares => Some(FileTrouble::NotFound),
        Some(CANT_LOAD_ITS_FILE) if declares => Some(FileTrouble::WontLoad),
        _ => None,
    }
}

/// What an add-on's last real try of its file gave (it connected, or ended with a [`FileTrouble`]), remembered on this
/// PC (`bindings.toml`, never in a report): said at the next profile load, before Switch on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LastTry {
    Found,
    Failed(FileTrouble),
}

impl LastTry {
    /// Its word in `bindings.toml`.
    pub fn word(self) -> &'static str {
        match self {
            LastTry::Found => "found",
            LastTry::Failed(FileTrouble::NotFound) => "cant-find",
            LastTry::Failed(FileTrouble::WontLoad) => "cant-load",
        }
    }

    pub fn from_word(word: &str) -> Option<Self> {
        [
            LastTry::Found,
            LastTry::Failed(FileTrouble::NotFound),
            LastTry::Failed(FileTrouble::WontLoad),
        ]
        .into_iter()
        .find(|l| l.word() == word)
    }
}

/// Why an add-on may not get its file, said before it really tries this session: orange, red only once the real try
/// failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FileWarning {
    /// The file the user pointed at ("Find it…") isn't there any more.
    PickGone,
    /// Its last real try failed so.
    Last(FileTrouble),
}

/// What to warn of before Switch on, from the user's pick (`Some(on disk)` when one is kept) and the last real try. The
/// pick gone first (the surest), then "can't load", then "can't find".
pub fn file_warning(pick_on_disk: Option<bool>, last: Option<LastTry>) -> Option<FileWarning> {
    match (pick_on_disk, last) {
        (Some(false), _) => Some(FileWarning::PickGone),
        (_, Some(LastTry::Failed(t))) => Some(FileWarning::Last(t)),
        _ => None,
    }
}

/// A number with a unit and no bounds (airspeed): its key, its name, its unit (a stable word, "knots") and its zones'
/// default let-go margin in that unit (IDEAS.md "The MSFS add-on, its first step", point 6).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedNumber {
    pub key: String,
    pub name: String,
    pub unit: String,
    pub margin: f64,
    /// The unit as shown ("kt"), and after anything but 1 ("notches"); format 2.
    #[serde(default)]
    pub shown: Option<String>,
    #[serde(default)]
    pub shown_many: Option<String>,
    /// Whole numbers only (a notch); format 2.
    #[serde(default)]
    pub whole: bool,
}

/// A value with bounds: its key and its name as shown.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Named {
    pub key: String,
    pub name: String,
}

/// A state: its key, its name, its values' keys.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedState {
    pub key: String,
    pub name: String,
    pub values: Vec<String>,
    /// `plain = true`: its values read alone in a game state's entry, even a value another state has too (the MSFS
    /// add-on's category: "Helicopter", not "Aircraft category helicopter"). The add-on says it,
    /// SideStick knows no game.
    #[serde(default)]
    pub plain: bool,
    /// `game_states_only = true`: what a game state is used for, not an action's input: left out of the add-on's list on
    /// the actions page unless a stack reads it (the MSFS add-on's category, engine type and count).
    #[serde(default)]
    pub game_states_only: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    signature: String,
    game: String,
    #[serde(default)]
    short: Option<String>,
    reads: String,
    exe: String,
    #[serde(default)]
    value: Vec<Named>,
    #[serde(default)]
    state: Vec<NamedState>,
    #[serde(default)]
    number: Vec<NamedNumber>,
    #[serde(default)]
    needs: Option<Needs>,
    #[serde(default)]
    typed_names: bool,
    #[serde(default)]
    typed_commands: bool,
    #[serde(default)]
    typed_form: Option<TypedForm>,
    #[serde(default)]
    command: Vec<Command>,
    #[serde(default)]
    axis: Vec<GameAxisDef>,
    #[serde(default)]
    value_command: Vec<FileValueCommand>,
    #[serde(default)]
    control_category: Vec<ControlCategory>,
    #[serde(default)]
    command_ways: Option<Vec<Mark>>,
    #[serde(default)]
    value_names: Option<ValueNames>,
    #[serde(default)]
    typed_values: Option<TypedValues>,
    #[serde(default)]
    version: Option<String>,
    #[serde(default)]
    needs_sidestick: Option<String>,
}

impl AddonFile {
    /// Its inputs in its list's order, values, each state's values, then its numbers (with their unit and margin): the GUI's numbers for its game device
    /// ([`crate::config::parse_profile_seeded`]), the same whatever order a profile names them in.
    pub fn seed(&self) -> crate::game::GameInputs {
        self.seed_with(&[], None)
    }

    /// [`Self::seed`], then this PC's names of the user's (`bindings.toml`), when it takes them (`typed_names`), after its
    /// own: one numbering for the GUI and the engine. A name the same as one of its own keys is left out (the form refuses it).
    /// Its own commands with an `event` are this PC's too, by that name and with their mark, unless the user removed them
    /// (`controls`) or has a line of their own for one.
    pub fn seed_with(
        &self,
        typed: &[super::typed::TypedName],
        controls: Option<&super::controls::Controls>,
    ) -> crate::game::GameInputs {
        let mut g = crate::game::GameInputs::new(&self.signature);
        for v in &self.values {
            g.value(&v.key);
        }
        for s in &self.states {
            for is in &s.values {
                g.state(&s.key, is);
            }
        }
        for n in &self.numbers {
            g.number(&n.key);
            if let Some(last) = g.numbers.last_mut() {
                last.unit = Some(n.unit.clone());
                last.margin = Some(n.margin);
                last.shown.clone_from(&n.shown);
                last.shown_many.clone_from(&n.shown_many);
                last.whole = n.whole;
            }
        }
        for c in (self.commands.iter()).filter(|c| c.mark.is_held()) {
            g.marks.push((c.key.clone(), c.mark));
        }
        for a in (self.axes.iter()).filter(|a| a.rest <= -1.0) {
            g.low_axes.push(a.key.clone());
        }
        g.value_commands.clone_from(&self.value_commands);
        // Its own keys refused by `add_typed`; past `MAX_TYPED`, never numbered (never watched either: `GameLink::sync`).
        if self.typed_names {
            // The readings' limit counts the readings only: a catalogue of 150 commands takes none of their places.
            let mut readings = 0;
            for t in typed {
                // A value of the add-on's is never a plain command, whatever an older line here says: sent with no number, it
                // would be 0.
                if t.kind.is_command() && self.value_named(&t.name).is_some() {
                    continue;
                }
                let reading = !t.kind.is_command();
                if reading && readings == super::typed::MAX_TYPED {
                    continue;
                }
                if g.add_typed(t, true) && reading {
                    readings += 1;
                }
            }
        }
        if self.typed_names && self.typed_commands {
            for c in &self.commands {
                let Some(event) = &c.event else {
                    continue;
                };
                g.events.push((c.key.clone(), event.clone()));
                if !controls.is_some_and(|u| u.is_removed(event)) {
                    let mark = super::typed::TypedKind::Command(c.mark);
                    g.add_typed(&super::typed::TypedName::new(event, None, mark), true);
                }
            }
        }
        g
    }

    /// This PC's values of the user's own put in [`Self::seed_with`]'s, when it takes them, [`super::own::MAX_OWN`] at most.
    pub fn seed_own(&self, g: &mut crate::game::GameInputs, own: &[super::own::UserValue]) {
        let Some(takes) = &self.typed_values else {
            return;
        };
        g.variables = Some(takes.variables.clone());
        let fine = own.iter().filter(|v| !self.sends_by(&v.name));
        for v in fine.take(super::own::MAX_OWN) {
            g.add_own(v, true);
        }
    }

    /// Whether `key` is the key of one of its own controls: a command, an axis or a value.
    pub fn sends_by(&self, key: &str) -> bool {
        self.demos().any(|d| d.key == key)
    }

    /// Whether `name` is set directly (`[typed_values]`'s `variables`): decimals too, and never a command.
    pub fn is_variable(&self, name: &str) -> bool {
        (self.typed_values.as_ref()).is_some_and(|t| super::starts_as_one_of(name, &t.variables))
    }

    /// Whether `key` is one of its own (a value, a state or a number).
    pub fn has_key(&self, key: &str) -> bool {
        (self.values.iter().map(|v| &v.key))
            .chain(self.states.iter().map(|s| &s.key))
            .chain(self.numbers.iter().map(|n| &n.key))
            .any(|k| k == key)
    }

    /// The value `name` is, by its event or a twin's.
    pub fn value_named(&self, name: &str) -> Option<&ValueCommand> {
        self.value_commands.iter().find(|v| v.is_named(name))
    }

    /// Reads a list file: every problem said (in the CLI's English).
    pub fn parse(text: &str) -> Result<Self, Vec<String>> {
        let file: File = toml::from_str(text).map_err(|e| vec![e.to_string()])?;
        let mut problems = Vec::new();
        // 2: a number's `shown`, `shown_many` and `whole` (build 10 refuses it, as it should).
        // 3: `typed_names` ("Type a name").
        // 4: `[typed_form]`, the form's words ("Type a name" point 8).
        if !(1..=FORMAT).contains(&file.format) {
            problems.push(format!(
                "format {} isn't one this SideStick reads (1 to {FORMAT})",
                file.format
            ));
        }
        if file.typed_names && file.format < 3 {
            problems.push("`typed_names` needs format = 3".to_string());
        }
        if file.typed_form.is_some() && file.format < 4 {
            problems.push("`[typed_form]` needs format = 4".to_string());
        }
        if file.typed_form.is_some() && !file.typed_names {
            problems.push("`[typed_form]` needs `typed_names = true`".to_string());
        }
        // 7: `typed_commands` (commands of the user's).
        if file.typed_commands && file.format < 7 {
            problems.push("`typed_commands` needs format = 7".to_string());
        }
        if file.typed_commands && !file.typed_names {
            problems.push("`typed_commands` needs `typed_names = true`".to_string());
        }
        // 5: `[[command]]`, what SideStick may send (output to the game).
        if !file.command.is_empty() && file.format < 5 {
            problems.push("`[[command]]` needs format = 5".to_string());
        }
        // 8: held commands (`mark = "holdable"` or `"while-held"`): the add-on takes `start` and `stop` (IDEAS.md "Held
        // commands", the review's point 9). Before, every command is a one-shot.
        if file.format < 8 && file.command.iter().any(|c| c.mark.is_held()) {
            problems.push(
                "a held command (`mark = \"holdable\"` or `\"while-held\"`) needs format = 8"
                    .to_string(),
            );
        }
        // 6: `[[axis]]`, the axes SideStick may drive (output to the game, its axes).
        if !file.axis.is_empty() && file.format < 6 {
            problems.push("`[[axis]]` needs format = 6".to_string());
        }
        // 9: the controls catalogue (`event`, `[[control_category]]`, `command_ways`, `[value_names]`).
        let events = (file.command.iter().map(|c| &c.event))
            .chain(file.axis.iter().map(|a| &a.event))
            .flatten();
        let nine = events.clone().next().is_some()
            || !file.control_category.is_empty()
            || file.command_ways.is_some()
            || file.value_names.is_some();
        if nine && file.format < 9 {
            problems.push(
                "`event`, `[[control_category]]`, `command_ways` and `[value_names]` need format = 9".to_string(),
            );
        }
        // 10: `[[value_command]]` and `hidden` (value commands).
        let ten = !file.value_command.is_empty() || file.command.iter().any(|c| c.hidden);
        if ten && file.format < 10 {
            problems.push("`[[value_command]]` and `hidden` need format = 10".to_string());
        }
        // 11: the user's own values and the header.
        let eleven =
            file.typed_values.is_some() || file.version.is_some() || file.needs_sidestick.is_some();
        if eleven && file.format < 11 {
            problems.push(
                "`[typed_values]`, `version` and `needs_sidestick` need format = 11".to_string(),
            );
        }
        for (what, words) in [
            ("version", &file.version),
            ("needs_sidestick", &file.needs_sidestick),
        ] {
            let fits = |w: &String| {
                let n = w.trim().chars().count();
                (1..=MAX_HEADER_WORDS).contains(&n)
            };
            if words.as_ref().is_some_and(|w| !fits(w)) {
                problems.push(format!("`{what}` is 1 to {MAX_HEADER_WORDS} characters"));
            }
        }
        let value_commands: Vec<ValueCommand> = (file.value_command.into_iter())
            .filter_map(|v| v.read(&mut problems))
            .collect();
        // One name, one control: a value's twins too.
        let values = (value_commands.iter()).flat_map(|v| std::iter::once(&v.event).chain(&v.same));
        let mut seen: Vec<&str> = Vec::new();
        for e in events.chain(values) {
            let named = super::typed::TypedName::new(
                e,
                None,
                super::typed::TypedKind::Command(Mark::OneShot),
            );
            if named.name != *e || !named.problems().is_empty() {
                problems.push(format!("event \"{e}\": not a name the wire carries"));
            }
            if seen.iter().any(|s| s.eq_ignore_ascii_case(e)) {
                problems.push(format!("event \"{e}\" on two controls"));
            }
            seen.push(e);
        }
        if file.command_ways.as_ref().is_some_and(Vec::is_empty) {
            problems.push("`command_ways`: at least one".to_string());
        }
        let key = |what: &str, k: &str, problems: &mut Vec<String>| {
            if link::key(k).is_err() {
                problems.push(format!("{what} \"{k}\": a key is 1 to 64 of a-z 0-9 _ - ."));
            } else if k.starts_with("typed-") {
                problems.push(format!(
                    "{what} \"{k}\": `typed-` keys are SideStick's (\"Type a name\")"
                ));
            }
        };
        key("signature", &file.signature, &mut problems);
        if !bare_exe(&file.exe) {
            problems.push(format!(
                "exe \"{}\": a file name ending in .exe, in the add-on's own folder (no path)",
                file.exe
            ));
        }
        let mut keys: Vec<&str> = Vec::new();
        for v in &file.value {
            key("value", &v.key, &mut problems);
            keys.push(&v.key);
        }
        for s in &file.state {
            key("state", &s.key, &mut problems);
            keys.push(&s.key);
            if s.values.is_empty() {
                problems.push(format!("state \"{}\": no values", s.key));
            }
            for (i, v) in s.values.iter().enumerate() {
                key("state value", v, &mut problems);
                if s.values[..i].contains(v) {
                    problems.push(format!("state \"{}\": \"{v}\" twice", s.key));
                }
            }
        }
        for n in &file.number {
            key("number", &n.key, &mut problems);
            key("unit", &n.unit, &mut problems);
            keys.push(&n.key);
            for shown in [&n.shown, &n.shown_many].into_iter().flatten() {
                if shown.trim().is_empty() || shown.chars().count() > 16 {
                    problems.push(format!(
                        "number \"{}\": `shown` and `shown_many` are 1 to 16 characters",
                        n.key
                    ));
                }
            }
            if !(n.margin.is_finite() && n.margin >= 0.0) {
                problems.push(format!(
                    "number \"{}\": `margin` is a number, 0 or more, in its unit",
                    n.key
                ));
            }
        }
        let mut commands: Vec<&str> = Vec::new();
        for c in &file.command {
            key("command", &c.key, &mut problems);
            if commands.contains(&c.key.as_str()) {
                problems.push(format!("command \"{}\" declared twice", c.key));
            }
            commands.push(&c.key);
            if c.name.trim().is_empty() {
                problems.push(format!("command \"{}\": a name is needed", c.key));
            }
            if let Some([min, max]) = c.range
                && !(min.is_finite() && max.is_finite() && min < max)
            {
                problems.push(format!(
                    "command \"{}\": `range` is [min, max], min below max",
                    c.key
                ));
            }
        }
        let mut axes: Vec<&str> = Vec::new();
        for a in &file.axis {
            key("axis", &a.key, &mut problems);
            // A command's key too: the add-on's "unknown <key>" couldn't tell them apart.
            if axes.contains(&a.key.as_str()) || commands.contains(&a.key.as_str()) {
                problems.push(format!("axis \"{}\" declared twice", a.key));
            }
            axes.push(&a.key);
            if a.name.trim().is_empty() {
                problems.push(format!("axis \"{}\": a name is needed", a.key));
            }
            if !(a.rest.is_finite() && (-1.0..=1.0).contains(&a.rest)) {
                problems.push(format!("axis \"{}\": `rest` is -1 to 1", a.key));
            }
        }
        for (i, v) in value_commands.iter().enumerate() {
            key("value", &v.key, &mut problems);
            // `start` and `stop` are a command's too, `axis` an axis's: one key, one control.
            if commands.contains(&v.key.as_str())
                || axes.contains(&v.key.as_str())
                || value_commands[..i].iter().any(|o| o.key == v.key)
            {
                problems.push(format!("value \"{}\": its key declared twice", v.event));
            }
            for c in &v.covers {
                if *c == v.key || !value_commands.iter().any(|o| o.key == *c && !o.switch) {
                    problems.push(format!(
                        "value \"{}\": `covers` \"{c}\" isn't another value's key",
                        v.event
                    ));
                }
            }
        }
        for (i, c) in file.control_category.iter().enumerate() {
            key("control category", &c.key, &mut problems);
            // SideStick's own: "Other", where nothing files a control, and the user's categories.
            if c.key == super::controls::OTHER || c.key.starts_with(super::controls::USER_PREFIX) {
                problems.push(format!("control category \"{}\": SideStick's key", c.key));
            }
            if c.name.trim().is_empty() {
                problems.push(format!("control category \"{}\": a name is needed", c.key));
            }
            let twice =
                |o: &ControlCategory| o.key == c.key || o.name.eq_ignore_ascii_case(&c.name);
            if file.control_category[..i].iter().any(twice) {
                problems.push(format!("control category \"{}\" declared twice", c.key));
            }
        }
        if let Some(n) = &file.needs
            && (n.name.trim().is_empty() || !bare_file(&n.file))
        {
            problems.push(format!(
                "needs \"{}\": a file name (no path) and the name the card says",
                n.file
            ));
        }
        for (i, k) in keys.iter().enumerate() {
            if keys[..i].contains(k) {
                problems.push(format!("\"{k}\" declared twice"));
            }
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        let driven = (value_commands.iter().filter(|v| !v.switch)).map(|v| GameAxisDef {
            key: v.key.clone(),
            name: v.event.clone(),
            rest: v.axis_rest(),
            category: v.category.clone(),
            event: Some(v.event.clone()),
        });
        let axes = file.axis.into_iter().chain(driven).collect();
        Ok(Self {
            signature: file.signature,
            game: file.game,
            short: file.short,
            reads: file.reads,
            exe: file.exe,
            values: file.value,
            states: file.state,
            numbers: file.number,
            needs: file.needs,
            typed_names: file.typed_names,
            typed_commands: file.typed_commands,
            typed_form: file.typed_form.unwrap_or_default(),
            commands: file.command,
            axes,
            value_commands,
            control_categories: file.control_category,
            command_ways: file.command_ways.unwrap_or_else(|| Mark::ALL.to_vec()),
            value_names: file.value_names.unwrap_or_default(),
            typed_values: file.typed_values,
            version: file.version.map(|v| v.trim().to_string()),
            needs_sidestick: file.needs_sidestick.map(|v| v.trim().to_string()),
        })
    }

    /// Whether a state's value or a value with bounds is in the file: for the editor's names (point 8).
    pub fn has(&self, input: &super::GameInput) -> bool {
        match *input {
            super::GameInput::Value(v) => self.values.iter().any(|n| n.key == v),
            super::GameInput::State { state, is } => {
                (self.states.iter()).any(|s| s.key == state && s.values.iter().any(|v| v == is))
            }
            super::GameInput::Number(n) => self.numbers.iter().any(|x| x.key == n),
        }
    }
}

/// The waits before starting a crashed add-on again: the window's rule (`tray_rule::OPEN_WAITS`, 3, 6 and 15 s), so a
/// minor crash passes inside the 9 s grace. After the third, it stays stopped until the user starts it again (IDEAS.md
/// "Step 1, PR 3", point 7).
pub const RESTART_WAITS: [Duration; 3] = [
    Duration::from_secs(3),
    Duration::from_secs(6),
    Duration::from_secs(15),
];

/// Running this long without a crash, the waits start again (the window's 60 s).
pub const CALM_AFTER: Duration = Duration::from_secs(60);

/// An add-on's crashes, counted per run of its game: reset when its game stops (its `closed`), after
/// [`CALM_AFTER`] running without one, or by the user's "Start it again". A crash with the game closed counts.
/// The time is passed in.
#[derive(Debug, Default, Clone)]
pub struct Restarts {
    crashes: usize,
    started_at: Option<Duration>,
}

impl Restarts {
    /// It started (or started again) at `now`.
    pub fn started(&mut self, now: Duration) {
        self.started_at = Some(now);
    }

    /// It ended by itself at `now` (a crash: any exit code but a [`FileTrouble`]'s from an add-on with `[needs]`; SideStick
    /// ends it, never itself): how long to
    /// wait before starting it again, None when it stays stopped.
    pub fn crashed(&mut self, now: Duration) -> Option<Duration> {
        if (self.started_at.take()).is_some_and(|s| now.saturating_sub(s) >= CALM_AFTER) {
            self.crashes = 0;
        }
        let wait = RESTART_WAITS.get(self.crashes).copied();
        self.crashes += 1;
        wait
    }

    /// Its game stopped (it said `closed`), or the user started it again: the waits start again.
    pub fn reset(&mut self) {
        self.crashes = 0;
    }

    /// Crashes counted so far (the doctor's "crashed 3 times").
    pub fn crashes(&self) -> usize {
        self.crashes
    }
}

/// Where an add-on stands, what its card and the doctor's row read (IDEAS.md "Step 1, PR 3", points 4 and 6). One
/// state, from the supervisor that starts it and the link that reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonState {
    /// Not started: SideStick is Off, or no loaded profile uses it. "Not connected", orange.
    Idle,
    /// Running, its game closed (or not talking yet): "waits for Star Citizen", orange on the card, gray in the doctor.
    Waiting,
    /// Its game talks; `quiet` says why it's quiet if it is ("Star Citizen is loading"). Green.
    Connected { quiet: Option<super::link::Quiet> },
    /// Crashed, started again after its wait (the window's rule): `crashes` so far.
    Restarting { crashes: usize },
    /// Crashed after its third start: stopped until "Start it again". Red.
    Stopped,
    /// It speaks another version of the wire (`theirs`): too old or needing a newer SideStick. Red.
    OtherVersion { theirs: u32 },
    /// Not started on purpose: SideStick runs as administrator, and an exe from a folder the user can write isn't
    /// started then.
    NotWhileAdmin,
    /// Its list file doesn't read, its exe isn't there, or it said another signature than its file's.
    Broken,
    /// It can't use the file it needs (`[needs]`, exit code [`NEEDS_ITS_FILE`] or [`CANT_LOAD_ITS_FILE`]): "Can't find
    /// SimConnect", "Can't load SimConnect", "Find it…". Red; not started again until a pick or the next Switch on.
    NeedsFile(FileTrouble),
    /// Off (or On before its real try: not started, or waiting for its game), with a reason it may not get its file: the
    /// pick gone, or its last try failed. Orange, with "Find it…".
    FileWarning(FileWarning),
}

impl AddonState {
    /// This state with `warning` when nothing has happened yet: Off, not started, or waiting for its game. A real
    /// try (connected, failed) or any other trouble says more.
    pub fn warned(self, warning: Option<FileWarning>) -> Self {
        match (self, warning) {
            (AddonState::Idle | AddonState::Waiting, Some(w)) => AddonState::FileWarning(w),
            (s, _) => s,
        }
    }

    /// What the doctor's row says, if anything (IDEAS.md "Step 1, PR 3", point 6): the state, then the names the profile
    /// reads that the add-on doesn't have (said once it connects, point 8). None: idle (Off, or no profile runs it),
    /// or connected with nothing wrong ("loading", "paused" and "menu" never alert). The card's band words the same problems.
    pub fn problem(
        &self,
        missing: &[String],
        needs: Option<&str>,
    ) -> Option<crate::setup::AddonProblem> {
        use crate::setup::AddonProblem as P;
        Some(match *self {
            AddonState::Idle => return None,
            AddonState::Waiting => P::Waits,
            AddonState::Restarting { .. } => P::Restarting,
            AddonState::Stopped => P::Stopped,
            AddonState::NotWhileAdmin => P::NotWhileAdmin,
            AddonState::Broken => P::CantStart,
            AddonState::OtherVersion { theirs } => P::OtherVersion { theirs },
            AddonState::NeedsFile(trouble) => P::NeedsFile {
                file: needs.unwrap_or_default().to_string(),
                trouble,
            },
            AddonState::FileWarning(warning) => P::FileWarning {
                file: needs.unwrap_or_default().to_string(),
                warning,
            },
            AddonState::Connected {
                quiet: Some(super::link::Quiet::NoData),
            } => P::NoData,
            AddonState::Connected { .. } if !missing.is_empty() => P::Missing(missing.to_vec()),
            AddonState::Connected { .. } => return None,
        })
    }
}

/// Why SideStick won't run a folder of the add-ons folder (a gray info row in the doctor, naming it).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Refusal {
    /// Its `addon.toml` doesn't read: the problems, in the CLI's English (the doctor's detail).
    Unreadable(String),
    /// Not one of ours: the signature it claims.
    NotOurs(String),
    /// Another folder claims the same signature: neither runs.
    Twice(String),
}

/// The red flags of required add-ons (IDEAS.md "Step 1, PR 3", point 5): one per outage, whatever
/// comes first (silent past the grace, stopped after its restarts, its server sending nothing), none again until it
/// has talked for [`CALM_AFTER`] ([`Self::back`]): a crash series (crash, back, crash) or a flapping server is one
/// outage, as the restart rule counts it. Optional add-ons: none, their card says it.
#[derive(Debug, Default)]
pub struct Outages {
    flagged: std::collections::BTreeMap<crate::input::DeviceId, Flagged>,
}

/// One flagged outage.
#[derive(Debug, Default)]
struct Flagged {
    /// Since when it talks again (None: still lost).
    since: Option<Duration>,
    /// Its "stopped" was said: the outage's last turn.
    stopped: bool,
}

impl Outages {
    /// `device` was lost for `why`: the red flag to raise, if it's required and this outage wasn't flagged yet; or its
    /// next turn, silent, when it stopped after its restarts (the same toast).
    pub fn lost(
        &mut self,
        device: crate::input::DeviceId,
        game: &str,
        why: crate::notice::AddonLostWhy,
        required: bool,
    ) -> Option<crate::notice::Notice> {
        let stopped = why == crate::notice::AddonLostWhy::Stopped;
        let notice = |again| crate::notice::Notice::AddonLost {
            game: game.to_string(),
            why,
            again,
        };
        if let Some(flag) = self.flagged.get_mut(&device) {
            flag.since = None;
            let turn = stopped && !flag.stopped;
            flag.stopped |= stopped;
            return turn.then(|| notice(true));
        }
        required.then(|| {
            self.flagged.insert(
                device,
                Flagged {
                    since: None,
                    stopped,
                },
            );
            notice(false)
        })
    }

    /// `device` talks at `now` (connected, its server sending): once for [`CALM_AFTER`], its next outage flags again.
    pub fn back(&mut self, device: crate::input::DeviceId, now: Duration) {
        if let Some(flag) = self.flagged.get_mut(&device) {
            let since = *flag.since.get_or_insert(now);
            if now.saturating_sub(since) >= CALM_AFTER {
                self.flagged.remove(&device);
            }
        }
    }
}

/// The add-on problems told while On ([`crate::notice::Notice::AddonTrouble`], IDEAS.md "The cost with an add-on, and
/// the doctor kept for Off"): each once, told again only after it changed. Read every step: nothing allocated unless
/// something is new.
#[derive(Debug, Default)]
pub struct Told {
    /// The state's problem last told per add-on (another version, can't start), until it connects fine.
    state: std::collections::BTreeMap<crate::input::DeviceId, crate::setup::AddonProblem>,
    /// The missing names last told per profile (by name) and add-on: its game restarting, or an alt-tab switching the
    /// profile back, says the same names again, told once.
    missing: std::collections::BTreeMap<(String, crate::input::DeviceId), Vec<String>>,
    /// The add-ons the user acted on ([`Self::forget`]): their problem is forgotten once their state has moved on.
    acted: std::collections::BTreeSet<crate::input::DeviceId>,
}

impl Told {
    /// What the doctor said already at Switch on (its exe gone: "can't start"): not told a second time.
    pub fn already(&mut self, device: crate::input::DeviceId, problem: crate::setup::AddonProblem) {
        self.state.insert(device, problem);
    }

    /// The user acted on `device` ("Find it…" picked a file, "Start it again"): its next problem is told even if it's
    /// the same, so a pick that didn't work says so. Forgotten once its state has moved on (started again): the old
    /// state, still seen a moment after the ask, isn't told twice.
    pub fn forget(&mut self, device: crate::input::DeviceId) {
        self.acted.insert(device);
    }

    /// `device`'s state at this step: the problem to tell, if it's new (another version, can't start). Connected again,
    /// the next one is told.
    pub fn state(
        &mut self,
        device: crate::input::DeviceId,
        state: AddonState,
        needs: Option<&str>,
    ) -> Option<crate::setup::AddonProblem> {
        use crate::setup::AddonProblem as P;
        if !self.acted.is_empty()
            && self.acted.contains(&device)
            && !matches!(
                state,
                AddonState::NeedsFile(_) | AddonState::Stopped | AddonState::Broken
            )
        {
            self.acted.remove(&device);
            self.state.remove(&device);
        }
        let problem = match state {
            AddonState::OtherVersion { theirs } => P::OtherVersion { theirs },
            AddonState::Broken => P::CantStart,
            AddonState::NeedsFile(trouble) => P::NeedsFile {
                file: needs.unwrap_or_default().to_string(),
                trouble,
            },
            AddonState::Connected { .. } => {
                if !self.state.is_empty() {
                    self.state.remove(&device);
                }
                return None;
            }
            _ => return None,
        };
        if self.state.get(&device) == Some(&problem) {
            return None;
        }
        self.state.insert(device, problem.clone());
        Some(problem)
    }

    /// `device` connected (or `profile` became the active one with it connected), and `profile` reads `names` it
    /// doesn't have: the problem to tell, unless these very names were told for this profile already. None missing: the
    /// next ones are told.
    pub fn missing(
        &mut self,
        profile: &str,
        device: crate::input::DeviceId,
        names: Vec<String>,
    ) -> Option<crate::setup::AddonProblem> {
        let key = (profile.to_string(), device);
        if names.is_empty() {
            self.missing.remove(&key);
            return None;
        }
        if self.missing.get(&key) == Some(&names) {
            return None;
        }
        self.missing.insert(key, names.clone());
        Some(crate::setup::AddonProblem::Missing(names))
    }
}

/// A file name ending in `.exe`, no folder in it: SideStick starts only the add-on's own exe, in its own folder.
fn bare_exe(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.len() > 4 && lower.ends_with(".exe") && bare_file(name)
}

/// A file name alone: no folder, no drive, not hidden.
fn bare_file(name: &str) -> bool {
    !name.is_empty()
        && !name.contains(['/', '\\', ':'])
        && name != ".."
        && !name.starts_with('.')
        && !name.chars().any(char::is_control)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::GameInput;

    const SC: &str = r#"format = 1
signature = "star-citizen"
game = "Star Citizen"
reads = "4.5"
exe = "sc-telemetry.exe"

[[value]]
key = "hull"
name = "Hull"

[[state]]
key = "gear"
name = "Landing gear"
values = ["retracted", "deploying", "deployed", "retracting"]
"#;

    /// Format 5: `[[command]]`; format 8: each with its mark (one-shot by default), an optional range and the essential tag; its
    /// keys apart from the inputs'; every problem said.
    #[test]
    fn commands_are_listed_with_their_mark() {
        let text = format!(
            "{}\n[[command]]\nkey = \"gear_toggle\"\nname = \"Toggle the gear\"\nessential = true\n\n\
             [[command]]\nkey = \"boost\"\nname = \"Boost\"\nmark = \"holdable\"\n\n\
             [[command]]\nkey = \"trim_up\"\nname = \"Trim up\"\nmark = \"while-held\"\n\n\
             [[command]]\nkey = \"gear\"\nname = \"Gear, by name\"\nrange = [0, 1]\n",
            SC.replace("format = 1", "format = 8")
        );
        let file = AddonFile::parse(&text).unwrap();
        let marks: Vec<Mark> = file.commands.iter().map(|c| c.mark).collect();
        assert_eq!(
            marks,
            [
                Mark::OneShot,
                Mark::Holdable,
                Mark::WhileHeld,
                Mark::OneShot
            ]
        );
        assert!(file.commands[0].essential && !file.commands[1].essential);
        assert_eq!(
            file.commands[3].range,
            Some([0.0, 1.0]),
            "a key an input has too: apart"
        );
        let old = text.replace("format = 8", "format = 4");
        assert!(
            AddonFile::parse(&old)
                .unwrap_err()
                .iter()
                .any(|p| p.contains("needs format = 5"))
        );
        let before_held = text.replace("format = 8", "format = 7");
        assert!(
            AddonFile::parse(&before_held)
                .unwrap_err()
                .iter()
                .any(|p| p.contains("needs format = 8"))
        );
        for (from, to, says) in [
            ("key = \"boost\"", "key = \"gear_toggle\"", "declared twice"),
            ("range = [0, 1]", "range = [1, 0]", "min below max"),
            ("mark = \"holdable\"", "mark = \"held\"", "unknown variant"),
            ("name = \"Boost\"", "name = \" \"", "a name is needed"),
        ] {
            let bad = text.replace(from, to);
            let p = AddonFile::parse(&bad).unwrap_err();
            assert!(p.iter().any(|p| p.contains(says)), "{to}: {p:?}");
        }
    }

    /// Format 10: `[[value_command]]`, each checked on its own and against the file's others; those an axis can drive are
    /// axes too, their rest as an axis has it.
    #[test]
    fn values_are_listed_with_what_they_do() {
        use crate::game::value::{Amount, Does};
        let text = format!(
            "{}\n[[command]]\nkey = \"brakes\"\nname = \"Brakes\"\nmark = \"holdable\"\nhidden = true\n\n\
             [[value_command]]\nkey = \"throttle\"\nevent = \"THROTTLE_EX1\"\nunit = \"%\"\nrange = [0, 100]\n\
             does = [{{ set = 100 }}, {{ hold = 100 }}]\ncovers = [\"throttle1\"]\nsame = [\"THROTTLE_SET\"]\nstart = true\n\n\
             [[value_command]]\nkey = \"throttle1\"\nevent = \"THROTTLE1_EX1\"\nunit = \"%\"\nrange = [0, 100]\n\n\
             [[value_command]]\nkey = \"trim\"\nevent = \"TRIM_SET\"\nunit = \"%\"\nrange = [-100, 100]\nleast = 0.1\n\
             does = [{{ step = 0.2 }}, {{ set = 0 }}]\n\n\
             [[value_command]]\nkey = \"beacon\"\nevent = \"BEACON_SET\"\nswitch = true\ndoes = [{{ set = 1 }}]\n",
            SC.replace("format = 1", "format = 10")
        );
        let file = AddonFile::parse(&text).unwrap();
        let a = |v: f64| Amount::new(v).unwrap();
        assert!(file.commands[0].hidden);
        let trim = &file.value_commands[2];
        assert_eq!(trim.does, [Does::Step(a(0.2)), Does::Set(a(0.0))]);
        assert_eq!((trim.rest, trim.span.least), (a(0.0), a(0.1)));
        assert_eq!(
            file.value_named("throttle_set").map(|v| v.key.as_str()),
            Some("throttle"),
            "by a twin"
        );
        let axes: Vec<(&str, f64)> = file.axes.iter().map(|a| (a.key.as_str(), a.rest)).collect();
        assert_eq!(
            axes,
            [("throttle", -1.0), ("throttle1", -1.0), ("trim", 0.0)],
            "a light is never an axis's"
        );
        assert_eq!(file.seed().low_axes, ["throttle", "throttle1"], "T12");
        let old = text.replace("format = 10", "format = 9");
        let p = AddonFile::parse(&old).unwrap_err();
        assert!(p.iter().any(|p| p.contains("need format = 10")), "{p:?}");
        for (from, to, says) in [
            (
                "key = \"trim\"",
                "key = \"brakes\"",
                "its key declared twice",
            ),
            (
                "key = \"trim\"",
                "key = \"beacon\"",
                "its key declared twice",
            ),
            ("\"TRIM_SET\"", "\"throttle_set\"", "on two controls"),
            (
                "[\"throttle1\"]",
                "[\"throttle\"]",
                "isn't another value's key",
            ),
            (
                "[\"throttle1\"]",
                "[\"beacon\"]",
                "isn't another value's key",
            ),
            ("[-100, 100]", "[100, -100]", "min below max"),
            ("least = 0.1", "least = 0", "above 0"),
            ("least = 0.1", "rest = 101", "inside its range"),
            ("step = 0.2", "step = 0.05", "its `least` or more"),
            ("{ set = 0 }", "{ step = 1 }", "once"),
            ("{ set = 0 }", "{ set = 0, hold = 1 }", "is one of"),
            ("{ set = 0 }", "{ set = 200 }", "inside its range"),
            (
                "switch = true",
                "switch = true\nunit = \"%\"",
                "none for a `switch`",
            ),
            (
                "does = [{ set = 1 }]",
                "does = [{ hold = 1 }]",
                "only `does` a `set`",
            ),
        ] {
            let bad = text.replacen(from, to, 1);
            assert_ne!(bad, text, "{from}");
            let p = AddonFile::parse(&bad).unwrap_err();
            assert!(p.iter().any(|p| p.contains(says)), "{to}: {p:?}");
        }
    }

    /// Format 6: `[[axis]]`, each with its rest (the middle when not said), checked.
    #[test]
    fn axes_are_listed_with_their_rest() {
        let text = format!(
            "{}\n[[axis]]\nkey = \"throttle\"\nname = \"Throttle\"\nrest = -1.0\n\n\
             [[axis]]\nkey = \"ailerons\"\nname = \"Ailerons\"\ncategory = \"Flight controls\"\n",
            SC.replace("format = 1", "format = 6")
        );
        let file = AddonFile::parse(&text).unwrap();
        let axes: Vec<(&str, f64)> = file.axes.iter().map(|a| (a.key.as_str(), a.rest)).collect();
        assert_eq!(axes, [("throttle", -1.0), ("ailerons", 0.0)]);
        assert_eq!(
            file.seed().low_axes,
            ["throttle"],
            "what a merge of two levers counts from"
        );
        assert_eq!(file.axes[1].category.as_deref(), Some("Flight controls"));
        let old = text.replace("format = 6", "format = 5");
        assert!(
            AddonFile::parse(&old)
                .unwrap_err()
                .iter()
                .any(|p| p.contains("needs format = 6"))
        );
        for (from, to, says) in [
            ("key = \"ailerons\"", "key = \"throttle\"", "declared twice"),
            ("rest = -1.0", "rest = -1.5", "`rest` is -1 to 1"),
            ("name = \"Ailerons\"", "name = \"\"", "a name is needed"),
            ("key = \"ailerons\"", "key = \"Ailerons!\"", "a key is"),
        ] {
            let bad = text.replace(from, to);
            let p = AddonFile::parse(&bad).unwrap_err();
            assert!(p.iter().any(|p| p.contains(says)), "{to}: {p:?}");
        }
        let command =
            |key: &str| format!("{text}\n[[command]]\nkey = \"{key}\"\nname = \"A command\"\n");
        AddonFile::parse(&command("gear")).expect("a command beside the axes");
        let p = AddonFile::parse(&command("throttle")).unwrap_err();
        assert_eq!(
            p,
            ["axis \"throttle\" declared twice"],
            "a command and an axis, one key"
        );
    }

    /// `plain = true` on a state: its values read alone in an entry; off when not said.
    #[test]
    fn a_state_can_be_plain() {
        let file = AddonFile::parse(SC).unwrap();
        assert!(!file.states[0].plain);
        let plain = format!(
            "{SC}\n[[state]]\nkey = \"kind\"\nname = \"Kind\"\nvalues = [\"ship\"]\nplain = true\n"
        );
        let file = AddonFile::parse(&plain).unwrap();
        assert!(file.states[1].plain);
    }

    /// Format 2: a number's shown words and whole notches reach the seed (the zone panel's "above 1 notch").
    #[test]
    fn a_number_says_its_shown_words_and_whole_notches() {
        let text = format!(
            "{}\n[[number]]\nkey = \"flaps\"\nname = \"Flaps\"\nunit = \"notch\"\nmargin = 0\nshown = \"notch\"\n\
             shown_many = \"notches\"\nwhole = true\n",
            SC.replace("format = 1", "format = 2")
        );
        let seed = AddonFile::parse(&text).unwrap().seed();
        let n = &seed.numbers[0];
        assert_eq!(n.shown.as_deref(), Some("notch"));
        assert_eq!(n.shown_many.as_deref(), Some("notches"));
        assert!(n.whole);
        let empty = text.replace("shown = \"notch\"", "shown = \" \"");
        assert!(AddonFile::parse(&empty).is_err());
    }

    #[test]
    fn a_number_is_listed_with_its_unit_and_margin_and_seeded_last() {
        let text = format!(
            "{SC}\n[[number]]\nkey = \"airspeed\"\nname = \"Airspeed\"\nunit = \"knots\"\nmargin = 5\n"
        );
        let file = AddonFile::parse(&text).unwrap();
        assert!(file.has(&GameInput::Number("airspeed")));
        let seed = file.seed();
        assert_eq!(seed.numbers.len(), 1);
        assert_eq!(seed.numbers[0].unit.as_deref(), Some("knots"));
        assert_eq!(seed.numbers[0].margin, Some(5.0));
        let number = seed.input_of(&GameInput::Number("airspeed")).unwrap();
        assert_eq!(number.control, crate::input::Control::Number(1));
        for (unit, margin, why) in [
            ("km/h", "1", "unit"),
            ("knots", "-1", "margin"),
            ("knots", "nan", "margin"),
        ] {
            let bad = format!(
                "{SC}\n[[number]]\nkey = \"airspeed\"\nname = \"A\"\nunit = \"{unit}\"\nmargin = {margin}\n"
            );
            let problems = AddonFile::parse(&bad).unwrap_err();
            assert!(
                problems.iter().any(|p| p.contains(why)),
                "{unit} {margin}: {problems:?}"
            );
        }
        let twice = format!(
            "{SC}\n[[number]]\nkey = \"hull\"\nname = \"H\"\nunit = \"knots\"\nmargin = 0\n"
        );
        assert!(AddonFile::parse(&twice).is_err(), "a value's key");
    }

    #[test]
    fn crashes_wait_3_6_15_s_then_stop_and_calm_or_closed_starts_again() {
        let s = Duration::from_secs;
        let mut r = Restarts::default();
        r.started(s(0));
        assert_eq!(r.crashed(s(1)), Some(s(3)));
        r.started(s(4));
        assert_eq!(r.crashed(s(5)), Some(s(6)));
        r.started(s(11));
        assert_eq!(r.crashed(s(12)), Some(s(15)));
        r.started(s(27));
        assert_eq!(r.crashed(s(28)), None, "stopped after the third start");
        assert_eq!(r.crashes(), 4);
        // The user starts it again: the waits start again.
        r.reset();
        r.started(s(100));
        assert_eq!(r.crashed(s(101)), Some(s(3)));
        // A minute running without a crash: calm, the waits start again.
        r.started(s(104));
        assert_eq!(r.crashed(s(104 + 60)), Some(s(3)));
        // A crash while the game is closed counts; its `closed` resets.
        r.started(s(200));
        assert_eq!(r.crashed(s(201)), Some(s(6)));
        r.reset();
        r.started(s(210));
        assert_eq!(r.crashed(s(211)), Some(s(3)));
    }

    /// One red flag per outage, required add-ons only: silent, back a moment, then stopped is one (a crash series);
    /// a calm minute later, no data is another.
    #[test]
    fn one_red_flag_per_outage_for_a_required_add_on() {
        use crate::input::DeviceId;
        use crate::notice::AddonLostWhy::{NoData, Silent, Stopped};
        let s = Duration::from_secs;
        let sc = DeviceId::game("star-citizen");
        let mut o = Outages::default();
        assert!(
            o.lost(sc, "SC", Silent, false).is_none(),
            "optional: its card only"
        );
        assert!(o.lost(sc, "SC", Silent, true).is_some());
        o.back(sc, s(10));
        o.back(sc, s(15));
        let turn = o.lost(sc, "SC", Stopped, true);
        assert!(
            matches!(
                turn,
                Some(crate::notice::Notice::AddonLost { again: true, .. })
            ),
            "stopped: the same outage's next turn, silent"
        );
        assert!(o.lost(sc, "SC", Stopped, true).is_none(), "said once");
        o.back(sc, s(100));
        o.back(sc, s(159));
        assert!(
            o.lost(sc, "SC", NoData, true).is_none(),
            "59 s isn't calm yet"
        );
        o.back(sc, s(200));
        o.back(sc, s(260));
        assert!(
            o.lost(sc, "SC", NoData, true).is_some(),
            "a calm minute: a new outage"
        );
        assert!(o.lost(sc, "SC", NoData, true).is_none());
        let other = DeviceId::game("elite");
        assert!(
            o.lost(other, "Elite", Silent, true).is_some(),
            "each add-on its own"
        );
    }

    #[test]
    fn a_list_file_reads() {
        let f = AddonFile::parse(SC).unwrap();
        assert_eq!(f.signature, "star-citizen");
        assert_eq!(f.reads, "4.5");
        assert_eq!(f.exe, "sc-telemetry.exe");
        assert!(f.has(&GameInput::Value("hull")));
        assert!(f.has(&GameInput::State {
            state: "gear",
            is: "deployed"
        }));
        assert!(!f.has(&GameInput::State {
            state: "gear",
            is: "extended"
        }));
        assert!(!f.has(&GameInput::Value("shields")));
    }

    /// Format 4: the form's words, the add-on's own ("Type a name" point 8); none by default, neutral words then.
    #[test]
    fn the_form_words_are_the_add_ons() {
        let with = |format: u32, typed: bool| {
            format!(
                "{}\n[typed_form]\nexample = \"L:XMLVAR_Gear_Lever\"\nunchecked = [\"L:\"]\n\
                 unchecked_hint = \"Move the control and watch.\"\n",
                SC.replace(
                    "format = 1",
                    &format!("format = {format}\ntyped_names = {typed}")
                )
            )
        };
        let f = AddonFile::parse(&with(4, true)).unwrap();
        assert_eq!(f.typed_form.example.as_deref(), Some("L:XMLVAR_Gear_Lever"));
        assert!(f.typed_form.unchecked("L:XMLVAR_Gear_Lever"));
        assert!(!f.typed_form.unchecked("GEAR HANDLE POSITION"));
        assert_eq!(f.typed_form.unit_hint, None);
        assert!(AddonFile::parse(&with(3, true)).is_err(), "format 4's");
        assert!(
            AddonFile::parse(&with(4, false)).is_err(),
            "only with names"
        );
        let none = AddonFile::parse(SC).unwrap().typed_form;
        assert_eq!(none, TypedForm::default());
        assert!(!none.unchecked("L:A"));
    }

    #[test]
    fn an_exe_elsewhere_or_bad_keys_are_refused() {
        for exe in [
            "..\\x.exe",
            "C:\\x.exe",
            "sub/x.exe",
            "x.bat",
            ".exe",
            "x.exe --evil",
            "x.exe\x00",
        ] {
            let text = SC.replace("sc-telemetry.exe", &exe.replace('\\', "\\\\"));
            assert!(AddonFile::parse(&text).is_err(), "{exe}");
        }
        assert!(AddonFile::parse(&SC.replace("\"hull\"", "\"Hull\"")).is_err());
        assert!(
            AddonFile::parse(&SC.replace("\"deploying\"", "\"deployed\"")).is_err(),
            "a value twice"
        );
        assert!(
            AddonFile::parse(&SC.replace("key = \"gear\"", "key = \"hull\"")).is_err(),
            "a key twice"
        );
        assert!(
            AddonFile::parse(&SC.replace("key = \"hull\"", "key = \"typed-1\"")).is_err(),
            "SideStick's keys"
        );
        let later = format!("format = {}", FORMAT + 1);
        assert!(AddonFile::parse(&SC.replace("format = 1", &later)).is_err());
        // Format 7: commands of the user's, only with names of the user's.
        assert!(
            AddonFile::parse(&SC.replace(
                "format = 1",
                "format = 6\ntyped_names = true\ntyped_commands = true"
            ))
            .is_err()
        );
        assert!(
            AddonFile::parse(&SC.replace("format = 1", "format = 7\ntyped_commands = true"))
                .is_err()
        );
        assert!(
            AddonFile::parse(&SC.replace(
                "format = 1",
                "format = 7\ntyped_names = true\ntyped_commands = true"
            ))
            .unwrap()
            .typed_commands
        );
        let typed =
            AddonFile::parse(&SC.replace("format = 1", "format = 3\ntyped_names = true")).unwrap();
        assert!(typed.typed_names);
        assert!(
            AddonFile::parse(&SC.replace("format = 1", "format = 2\ntyped_names = true")).is_err(),
            "format 3's"
        );
        assert!(
            !AddonFile::parse(SC).unwrap().typed_names,
            "none by default"
        );
        assert!(
            AddonFile::parse(&format!("{SC}\nextra = 1\n")).is_err(),
            "unknown fields"
        );
    }

    /// `[needs]`: a bare file name and a name to say; a path, an empty name or an unknown field refused.
    #[test]
    fn the_file_it_needs_reads() {
        let needs = |file: &str, name: &str| {
            format!(
                "{SC}\n[needs]\nfile = \"{}\"\nname = \"{name}\"\n",
                file.replace('\\', "\\\\")
            )
        };
        assert_eq!(AddonFile::parse(SC).unwrap().needs, None);
        let file = AddonFile::parse(&needs("SimConnect.dll", "SimConnect")).unwrap();
        assert_eq!(
            file.needs,
            Some(Needs {
                file: "SimConnect.dll".into(),
                name: "SimConnect".into()
            })
        );
        for (f, n) in [
            ("C:\\MSFS\\SimConnect.dll", "SimConnect"),
            ("sub/SimConnect.dll", "SimConnect"),
            ("", "SimConnect"),
            ("SimConnect.dll", " "),
        ] {
            assert!(AddonFile::parse(&needs(f, n)).is_err(), "{f:?} {n:?}");
        }
        let extra = format!("{}extra = 1\n", needs("SimConnect.dll", "SimConnect"));
        assert!(AddonFile::parse(&extra).is_err(), "unknown fields");
    }

    /// Code 3 (not found) and 4 (won't load) from an add-on with `[needs]`; from another, or any other code: a crash.
    #[test]
    fn codes_3_and_4_are_its_file_only_with_needs() {
        assert_eq!(file_trouble(Some(3), true), Some(FileTrouble::NotFound));
        assert_eq!(file_trouble(Some(4), true), Some(FileTrouble::WontLoad));
        assert_eq!(file_trouble(Some(3), false), None, "no [needs]: a crash");
        assert_eq!(file_trouble(Some(4), false), None, "no [needs]: a crash");
        assert_eq!(file_trouble(Some(1), true), None);
        assert_eq!(file_trouble(None, true), None, "killed: a crash");
    }

    /// Before its real try: the pick gone first, then the last try's failure; found, or nothing known, says
    /// nothing. Orange, never told as a notification (Off only: the doctor says it).
    #[test]
    fn a_file_warning_is_orange_before_its_try() {
        use crate::input::DeviceId;
        use crate::level::Level;
        use crate::setup::AddonProblem as P;
        let cant_find = Some(LastTry::Failed(FileTrouble::NotFound));
        let cant_load = Some(LastTry::Failed(FileTrouble::WontLoad));
        assert_eq!(file_warning(None, None), None);
        assert_eq!(file_warning(Some(true), Some(LastTry::Found)), None);
        assert_eq!(file_warning(Some(false), None), Some(FileWarning::PickGone));
        assert_eq!(
            file_warning(Some(false), cant_load),
            Some(FileWarning::PickGone)
        );
        assert_eq!(
            file_warning(Some(true), cant_load),
            Some(FileWarning::Last(FileTrouble::WontLoad))
        );
        assert_eq!(
            file_warning(None, cant_find),
            Some(FileWarning::Last(FileTrouble::NotFound))
        );
        for l in [LastTry::Found]
            .into_iter()
            .chain(cant_find)
            .chain(cant_load)
        {
            assert_eq!(LastTry::from_word(l.word()), Some(l));
        }
        let state = AddonState::FileWarning(FileWarning::PickGone);
        let problem = state.problem(&[], Some("SimConnect")).unwrap();
        assert_eq!(
            problem,
            P::FileWarning {
                file: "SimConnect".into(),
                warning: FileWarning::PickGone
            }
        );
        assert_eq!(problem.level(true), Level::Orange, "required too");
        let mut told = Told::default();
        assert_eq!(
            told.state(DeviceId::game("msfs"), state, Some("SimConnect")),
            None
        );
        // Shown while nothing happened yet; a real try or another trouble says more.
        let w = Some(FileWarning::PickGone);
        assert_eq!(AddonState::Idle.warned(w), state);
        assert_eq!(AddonState::Waiting.warned(w), state);
        assert_eq!(AddonState::Idle.warned(None), AddonState::Idle);
        let connected = AddonState::Connected { quiet: None };
        assert_eq!(connected.warned(w), connected);
        assert_eq!(AddonState::Broken.warned(w), AddonState::Broken);
    }

    /// Its file not found (or not loading): red when required, orange when optional, by the name its card says; told
    /// once, again after a good start or once the user acted (a pick that didn't work says so).
    #[test]
    fn its_file_not_found_is_red_or_orange_and_told_once() {
        use crate::input::DeviceId;
        use crate::level::Level;
        use crate::setup::AddonProblem as P;
        let sc = DeviceId::game("msfs");
        let needs = AddonState::NeedsFile(FileTrouble::NotFound);
        let not_found = P::NeedsFile {
            file: "SimConnect".into(),
            trouble: FileTrouble::NotFound,
        };
        let problem = needs.problem(&[], Some("SimConnect"));
        assert_eq!(problem, Some(not_found.clone()));
        assert_eq!(problem.as_ref().unwrap().level(true), Level::Red);
        assert_eq!(problem.as_ref().unwrap().level(false), Level::Orange);
        let mut told = Told::default();
        let said = told.state(sc, needs, Some("SimConnect"));
        assert_eq!(said, Some(not_found.clone()));
        assert_eq!(told.state(sc, needs, Some("SimConnect")), None);
        assert_eq!(told.state(sc, AddonState::Idle, Some("SimConnect")), None);
        assert_eq!(
            told.state(sc, needs, Some("SimConnect")),
            None,
            "not again by itself"
        );
        told.forget(sc);
        assert_eq!(
            told.state(sc, needs, Some("SimConnect")),
            None,
            "the old state, a moment after the pick: not told twice"
        );
        assert_eq!(told.state(sc, AddonState::Idle, Some("SimConnect")), None);
        assert_eq!(
            told.state(sc, needs, Some("SimConnect")),
            Some(not_found),
            "again after a pick that didn't work"
        );
        let wont = AddonState::NeedsFile(FileTrouble::WontLoad);
        assert!(
            told.state(sc, wont, Some("SimConnect")).is_some(),
            "found, now refused: said"
        );
        told.state(sc, AddonState::Connected { quiet: None }, None);
        assert!(
            told.state(sc, needs, Some("SimConnect")).is_some(),
            "again after a good start"
        );
    }

    /// Each add-on problem told once while On: another version, can't start, the same missing names after its game
    /// restarts; told again once it changed (connected fine in between, other names).
    #[test]
    fn each_add_on_problem_is_told_once() {
        use crate::input::DeviceId;
        use crate::setup::AddonProblem as P;
        let sc = DeviceId::game("star-citizen");
        let other = DeviceId::game("elite");
        let mut told = Told::default();
        let v2 = AddonState::OtherVersion { theirs: 2 };
        let fine = AddonState::Connected { quiet: None };
        assert_eq!(
            told.state(sc, v2, None),
            Some(P::OtherVersion { theirs: 2 })
        );
        assert_eq!(told.state(sc, v2, None), None);
        assert_eq!(
            told.state(sc, AddonState::Restarting { crashes: 1 }, None),
            None
        );
        assert_eq!(
            told.state(sc, v2, None),
            None,
            "the same, between its restarts"
        );
        assert_eq!(
            told.state(other, v2, None),
            Some(P::OtherVersion { theirs: 2 }),
            "per add-on"
        );
        assert_eq!(told.state(sc, fine, None), None);
        assert_eq!(
            told.state(sc, v2, None),
            Some(P::OtherVersion { theirs: 2 }),
            "again after a good start"
        );
        assert_eq!(told.state(sc, AddonState::Broken, None), Some(P::CantStart));
        // Said by the doctor at Switch on: not twice.
        let mut told = Told::default();
        told.already(sc, P::CantStart);
        assert_eq!(told.state(sc, AddonState::Broken, None), None);
        // Missing names: once per list.
        let names = vec!["gear is extended".to_string()];
        assert_eq!(
            told.missing("SC", sc, names.clone()),
            Some(P::Missing(names.clone()))
        );
        assert_eq!(
            told.missing("SC", sc, names.clone()),
            None,
            "its game restarted"
        );
        let more = vec!["gear is extended".to_string(), "hul".to_string()];
        assert_eq!(
            told.missing("SC", sc, more.clone()),
            Some(P::Missing(more.clone()))
        );
        assert_eq!(
            told.missing("Elite", sc, more.clone()),
            Some(P::Missing(more.clone())),
            "per profile"
        );
        assert_eq!(
            told.missing("SC", sc, more.clone()),
            None,
            "back to the first profile: told already"
        );
        assert_eq!(told.missing("SC", sc, Vec::new()), None);
        assert_eq!(
            told.missing("SC", sc, names.clone()),
            Some(P::Missing(names)),
            "again once fixed"
        );
    }

    /// Format 11: it takes the user\x27s own values, says its version and what it needs; refused in an older format.
    #[test]
    fn format_11_takes_values_of_the_users() {
        let text = |format: u32, rest: &str| {
            format!(
                "format = {format}\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n{rest}\n"
            )
        };
        let file = AddonFile::parse(&text(
            11,
            "version = \"1.1\"\nneeds_sidestick = \"tester build 13\"\n[typed_values]\nvariables = [\"L:\"]",
        ))
        .unwrap();
        assert_eq!(file.version.as_deref(), Some("1.1"));
        assert_eq!(file.needs_sidestick.as_deref(), Some("tester build 13"));
        assert!(file.is_variable("l:DIAL") && !file.is_variable("LIGHT_SET"));
        assert!(file.takes_value("L:DIAL", None));
        for new in [
            "version = \"1.1\"",
            "needs_sidestick = \"x\"",
            "[typed_values]",
        ] {
            let e = AddonFile::parse(&text(10, new)).unwrap_err();
            assert!(e[0].contains("need format = 11"), "{e:?}");
        }
        assert!(AddonFile::parse(&text(11, "version = \" \"")).is_err());
        // One that doesn\x27t take them: they stay out.
        let old = AddonFile::parse(&text(10, "")).unwrap();
        let mut g = old.seed();
        let own = crate::game::own::UserValue {
            used_for: Some(crate::game::own::UsedFor::Button),
            ..crate::game::own::UserValue::new("A_SET")
        };
        old.seed_own(&mut g, std::slice::from_ref(&own));
        assert!(g.own.is_empty());
        file.seed_own(&mut g, &[own]);
        assert_eq!(g.own.len(), 1);
    }

    /// The header is read alone: from a file of a format to come, with tables nobody knows, or a field of another shape.
    #[test]
    fn a_header_is_read_whatever_the_rest_says() {
        let newer = "format = 99\nsignature = \"msfs\"\nshort = \"MSFS\"\nversion = \"2.0\"\n\
                     needs_sidestick = \"tester build 20\"\ngame = 5\n\n[[some_day]]\nx = 1\n";
        assert!(AddonFile::parse(newer).is_err());
        assert_eq!(
            Header::read(newer),
            Some(Header {
                signature: "msfs".into(),
                format: Some(99),
                short: Some("MSFS".into()),
                version: Some("2.0".into()),
                needs_sidestick: Some("tester build 20".into()),
            })
        );
        let odd = Header::read("signature = \"msfs\"\nformat = \"x\"\nversion = 2\n").unwrap();
        assert_eq!((odd.format, odd.version), (None, None));
        for not in ["", "version = \"1\"", "signature = \"A B\"", "signature = "] {
            assert_eq!(Header::read(not), None, "{not}");
        }
    }
}
