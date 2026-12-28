//! The "+ Add…" form ("Type a name", IDEAS.md points 4, 7 and 8; sketch `docs/gui/typed-name-form.html`): its fields as
//! typed, the name they make, the words of its refusals, its keys and the pause before its name is asked of the game.
//! Pure: no egui, tested anywhere. Drawn by `typed_form_ui` (Windows).

use sidestick_core::game::TypedClash;
use sidestick_core::game::addon::TypedForm as FormWords;
use sidestick_core::game::link::{Quiet, TrialNow};
use sidestick_core::game::typed::{
    self, MAX_VALUES, TypedKind, TypedName, TypedProblem, TypedValue,
};
use sidestick_core::input::DeviceId;

use sidestick_core::game::catalogue::{Catalogue, Entry, Hit, Side};

use crate::i18n::Words;
use crate::model::{TypedOutcome, TypedRefusal};
use crate::number_zone::{self as nz, Typed};

/// How long after the last key the name is asked of the game (the sketch: "after a short pause", or when the field is
/// left): never at each key, a half-typed name would be asked each time (point 8).
pub const PAUSE: f64 = 0.6;

/// "Reads as" (a segmented choice), picked, never guessed from what's filled.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ReadsAs {
    /// A plain number, its zones give it its meaning: the default.
    #[default]
    Number,
    /// A state: one word per value.
    Values,
    /// 0 to 100 % between a min and a max.
    Range,
}

/// A value row as typed: its number (a point for decimals, every language) and its word, and the word it had when the
/// form opened (a Save renames it in every profile: `words`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Row {
    pub at: String,
    pub word: String,
    pub was: Option<String>,
}

/// What the form refuses, as the engine does ([`TypedProblem`]) and its own two.
#[derive(Debug, Clone, PartialEq)]
pub enum Problem {
    Typed(TypedProblem),
    /// "Values" with no row.
    NoRows,
    /// A field that isn't a number ("120,5", empty).
    NotANumber,
}

/// The form open on an add-on: a new name (`old` None) or one of the user's edited.
#[derive(Debug, Clone, PartialEq)]
pub struct Form {
    pub device: DeviceId,
    /// Editing: the name before (Save, not Add).
    pub old: Option<String>,
    pub name: String,
    pub unit: String,
    /// Advanced open (the unit), open from the start when the name has one.
    pub advanced: bool,
    pub reads: ReadsAs,
    pub rows: Vec<Row>,
    pub min: String,
    pub max: String,
    /// Add or Save sent, its ask number: waiting for its outcome (the form stays open, its buttons grayed).
    pub waiting: Option<u32>,
    /// The last Add or Save refused, until the next change.
    pub refused: Option<TypedRefusal>,
    /// The name field takes the focus (the first frame).
    pub focus: bool,
    /// The name and unit asked of the game, tidied; None: nothing asked.
    asked: Option<(String, Option<String>)>,
    /// When the name or the unit was last typed in (egui's time, in seconds).
    typed_at: Option<f64>,
    /// The catalogue's list under the name field is open (IDEAS.md "The add-on's catalogue", point 3): on the field's
    /// focus or a key; closed by a pick, Escape or a click elsewhere.
    pub listing: bool,
    /// The category browsed while the name is empty (None: the categories).
    pub browsing: Option<usize>,
    /// The name picked is a numbered one (`GENERAL ENG RPM:1`): its hint says to change the number for another.
    pub numbered: bool,
    /// "Reads as" and its rows are a pick's (a yes/no's No and Yes), not the user's: the next pick may change them; any
    /// change of the user's makes them theirs.
    filled: bool,
    /// The list's last search, by the name and the browsing: searched again on a key, not each frame.
    listed: Option<(String, Option<usize>, Listed)>,
}

impl Form {
    /// "+ Add…": empty, a plain number, the name focused.
    pub fn new(device: DeviceId) -> Self {
        Self {
            device,
            old: None,
            name: String::new(),
            unit: String::new(),
            advanced: false,
            reads: ReadsAs::Number,
            rows: Vec::new(),
            min: String::new(),
            max: String::new(),
            waiting: None,
            refused: None,
            focus: true,
            asked: None,
            typed_at: None,
            listing: false,
            browsing: None,
            numbered: false,
            filled: false,
            listed: None,
        }
    }

    /// The pen: the form on one of the user's names, as it is ("Add it" on a profile's copy sends it as it is).
    pub fn edit(device: DeviceId, def: &TypedName) -> Self {
        let mut form = Self::new(device);
        form.old = Some(def.name.clone());
        form.name = def.name.clone();
        form.unit = def.unit.clone().unwrap_or_default();
        form.advanced = def.unit.is_some();
        match &def.kind {
            // A command is the controls catalogue's, never this form's.
            TypedKind::Plain | TypedKind::Command(_) => {}
            TypedKind::Range { min, max } => {
                form.reads = ReadsAs::Range;
                form.min = nz::field_text(Some(*min));
                form.max = nz::field_text(Some(*max));
            }
            TypedKind::Values(values) => {
                form.reads = ReadsAs::Values;
                form.rows = (values.iter())
                    .map(|v| Row {
                        at: nz::field_text(Some(v.at)),
                        word: v.is.clone(),
                        was: Some(v.is.clone()),
                    })
                    .collect();
            }
        }
        form
    }

    /// The name or the unit typed in at `now`: asked again after [`PAUSE`]; a refusal shown goes (it was about what was).
    pub fn typed_name(&mut self, now: f64) {
        self.typed_at = Some(now);
        self.refused = None;
    }

    /// Any other field changed: a refusal shown goes.
    pub fn touched(&mut self) {
        self.refused = None;
        self.filled = false;
    }

    /// The name it makes, or what's wrong (the engine's own check, and the form's). `taken`: a name the add-on has already
    /// (one of its own keys, or another of the user's): the engine refuses it at Add, the form says it before.
    pub fn check(&self, taken: impl Fn(&str) -> bool) -> Result<TypedName, Vec<Problem>> {
        let mut problems = Vec::new();
        let number = |text: &str, problems: &mut Vec<Problem>| match nz::read(text, false) {
            Typed::Number(x) => x,
            _ => {
                if !problems.contains(&Problem::NotANumber) {
                    problems.push(Problem::NotANumber);
                }
                0.0
            }
        };
        let kind = match self.reads {
            ReadsAs::Number => TypedKind::Plain,
            ReadsAs::Range => {
                let min = number(&self.min, &mut problems);
                let max = number(&self.max, &mut problems);
                TypedKind::Range { min, max }
            }
            ReadsAs::Values => {
                if self.rows.is_empty() {
                    problems.push(Problem::NoRows);
                }
                let values = (self.rows.iter())
                    .map(|r| TypedValue {
                        at: number(&r.at, &mut problems),
                        is: r.word.clone(),
                    })
                    .collect();
                TypedKind::Values(values)
            }
        };
        let def = TypedName::new(&self.name, Some(&self.unit), kind);
        let mut own = def.problems();
        // A bad field reads 0: its "twice" or "min not below max" would be the field's fault, said once as such.
        if problems.contains(&Problem::NotANumber) {
            own.retain(|p| !matches!(p, TypedProblem::ValueTwice(_) | TypedProblem::BadNumber));
        }
        if !def.name.is_empty()
            && self.old.as_deref() != Some(def.name.as_str())
            && taken(&def.name)
        {
            own.push(TypedProblem::Taken);
        }
        problems.extend(own.into_iter().map(Problem::Typed));
        if problems.is_empty() {
            Ok(def)
        } else {
            Err(problems)
        }
    }

    /// Each row's word before and now, for a Save (the engine renames those in every profile reading the name); a row
    /// added in the form has none before. None unless it reads as values: the rows hidden behind another "Reads as" are
    /// gone with a Save (else they keep the old words alive in every profile).
    pub fn words(&self) -> Vec<(String, String)> {
        if self.reads != ReadsAs::Values {
            return Vec::new();
        }
        (self.rows.iter())
            .filter_map(|r| r.was.clone().map(|was| (was, typed::tidy(&r.word))))
            .collect()
    }

    /// A name picked in the catalogue's list at `now` (point 3): its name (a numbered one with 1, the first) and its unit
    /// (Advanced opened on it). On a new name, a yes/no reads as its two values, `no` and `yes` (the only values we fill:
    /// any other's are its maker's words), and another pick after it puts "A number" back. Never over what the user set:
    /// their rows, their range, or an edited name's kind (its words are renamed in every profile at Save). The list closes.
    pub fn pick(&mut self, entry: &Entry, now: f64, no: &str, yes: &str) {
        self.name = if entry.numbered {
            entry.with_number(1)
        } else {
            entry.name.clone()
        };
        self.numbered = entry.numbered;
        self.unit = entry.unit.clone();
        self.advanced = true;
        let untouched = self.reads == ReadsAs::Number && self.rows.is_empty();
        if self.old.is_none() && (self.filled || untouched) {
            if entry.is_bool() {
                self.reads = ReadsAs::Values;
                self.rows = [(0, no), (1, yes)]
                    .map(|(at, word)| Row {
                        at: at.to_string(),
                        word: word.into(),
                        was: None,
                    })
                    .into();
                self.filled = true;
            } else if self.filled {
                self.reads = ReadsAs::Number;
                self.rows.clear();
                self.filled = false;
            }
        }
        self.listing = false;
        self.browsing = None;
        self.typed_name(now);
    }

    /// The name typed in by hand: the list opens on what it finds, only with a catalogue (none: no list to close, so
    /// Enter, Escape and leaving the field stay the form's), the browsing goes; the numbered hint stays while it's still
    /// a numbered name of the catalogue with its number.
    pub fn typed_by_hand(&mut self, now: f64, catalogue: Option<&Catalogue>) {
        self.listing = catalogue.is_some();
        self.browsing = None;
        self.numbered = self.name.contains(':')
            && catalogue
                .and_then(|c| c.find(&self.name, Side::Reads).map(|h| c.entry(h).numbered))
                .unwrap_or(false);
        self.typed_name(now);
    }

    /// What the list shows now ([`listed`]), searched again only when the name or the browsing changed.
    pub fn listed(&mut self, catalogue: &Catalogue) -> Listed {
        match &self.listed {
            Some((name, browsing, l)) if *name == self.name && *browsing == self.browsing => {
                l.clone()
            }
            _ => {
                let l = listed(catalogue, &self.name, self.browsing);
                self.listed = Some((self.name.clone(), self.browsing, l.clone()));
                l
            }
        }
    }

    /// "Add row ›": a new row at the game's reading now when there is one (point 8: move the lever, Add row, type its
    /// word), else empty. Not past [`MAX_VALUES`].
    pub fn add_row(&mut self, reading: Option<f64>) {
        if self.rows.len() < MAX_VALUES {
            self.rows.push(Row {
                at: nz::field_text(reading),
                ..Row::default()
            });
            self.touched();
        }
    }

    /// The name to ask of the game, when it changed and the pause is over or the field was left (`left`): Some(what to
    /// send). The name alone matters on the wire (and its unit): a name the wire can't carry is never asked by the add-on.
    pub fn trial_due(&mut self, now: f64, left: bool) -> Option<Option<TypedName>> {
        let name = typed::tidy(&self.name);
        let unit = self.unit_asked();
        let wanted = (!name.is_empty()).then(|| (name.clone(), unit.clone()));
        if wanted == self.asked {
            return None;
        }
        let paused = self.typed_at.is_none_or(|t| now - t >= PAUSE);
        if !(paused || left) {
            return None;
        }
        self.asked = wanted;
        Some((self.asked.as_ref()).map(|(n, u)| TypedName::new(n, u.as_deref(), TypedKind::Plain)))
    }

    /// The unit as asked of the game.
    fn unit_asked(&self) -> Option<String> {
        Some(typed::tidy(&self.unit)).filter(|u| !u.is_empty())
    }

    /// The name and its unit as typed can go on the wire (no `|`, ASCII, not too long): else the add-on never asks it.
    pub fn carried(&self) -> bool {
        let unit = Some(typed::tidy(&self.unit)).filter(|u| !u.is_empty());
        let def = TypedName::new(&typed::tidy(&self.name), unit.as_deref(), TypedKind::Plain);
        !def.problems().iter().any(|p| {
            matches!(
                p,
                TypedProblem::BadCharacter | TypedProblem::NameTooLong | TypedProblem::UnitTooLong
            )
        })
    }

    /// A name typed waits for its pause before it's asked: the window draws once more at its end.
    pub fn trial_waits(&self) -> bool {
        let name = typed::tidy(&self.name);
        let unit = self.unit_asked();
        let wanted = (!name.is_empty()).then_some((name, unit));
        wanted != self.asked
    }

    /// Asked again at the next [`Self::trial_due`] (a Switch on starts the add-on afresh: it knows nothing asked before).
    pub fn ask_again(&mut self) {
        self.asked = None;
        self.typed_at = None;
    }

    /// The form closing: Some(None) when its name was asked (the add-on forgets it), else nothing to send.
    pub fn closing(&mut self) -> Option<Option<TypedName>> {
        self.asked.take().map(|_| None)
    }

    /// What the game says of the form's name: only its answer for the name asked, while the field still says it (one for a
    /// name before is stale, also while the new one waits for its pause).
    /// The unit too: an answer read in the unit before is stale.
    pub fn now(&self, trial: Option<&(String, Option<String>, TrialNow)>) -> Option<TrialNow> {
        let (name, unit, now) = trial?;
        let typed_unit = self.unit_asked();
        let typed = (typed::tidy(&self.name), typed_unit);
        (self.asked.as_ref() == Some(&typed) && (name, unit) == (&typed.0, &typed.1))
            .then_some(*now)
    }

    /// Enter is Add (or Save) when Add can go: nothing wrong, nothing waiting.
    pub fn enter_adds(&self, can_go: bool) -> bool {
        can_go && self.waiting.is_none()
    }

    /// Add or Save sent with `ask`.
    pub fn sent(&mut self, ask: u32) {
        self.waiting = Some(ask);
        self.refused = None;
    }

    /// Its outcome, if it's the one waited for: true when done (the form closes), else the refusal shows.
    pub fn outcome(&mut self, outcome: Option<&TypedOutcome>) -> bool {
        let Some(o) = outcome.filter(|o| Some(o.ask) == self.waiting) else {
            return false;
        };
        self.waiting = None;
        self.refused = o.refused.clone();
        self.refused.is_none()
    }
}

/// What the name field says under it.
#[derive(Debug, Clone, PartialEq)]
pub enum TrialLine {
    /// Off, or the add-on isn't running: "Checked when MSFS runs".
    Later,
    /// Asked, no answer yet: "Checking…", with why when the game is quiet ("MSFS is paused").
    Checking(Option<Quiet>),
    /// "Now: 2".
    Now(f64),
    /// "MSFS doesn't know this name", orange.
    Unknown,
    /// Nothing typed yet.
    Nothing,
}

/// The name field's line: `running` the add-on talks (connected), `quiet` why its game is quiet, `now` what the game
/// said of the name asked.
pub fn trial_line(
    form: &Form,
    running: bool,
    quiet: Option<Quiet>,
    now: Option<TrialNow>,
) -> TrialLine {
    // A name the wire can't carry is never asked by the add-on: no "Checking…" beside the result line's reason (it would
    // wait forever).
    if typed::tidy(&form.name).is_empty() || !form.carried() {
        return TrialLine::Nothing;
    }
    if !running {
        return TrialLine::Later;
    }
    match now {
        Some(TrialNow::Reading(x)) => TrialLine::Now(x),
        Some(TrialNow::Unknown) => TrialLine::Unknown,
        // `Asked` never times out: the game's quiet says why no answer comes.
        Some(TrialNow::Asked) | None => TrialLine::Checking(quiet),
    }
}

/// The line's words, and whether it's orange.
pub fn trial_words(w: &Words, game: &str, line: &TrialLine) -> (String, bool) {
    match line {
        TrialLine::Nothing => (String::new(), false),
        TrialLine::Later => (w.get("typed_form.later", &[("game", game)]), false),
        TrialLine::Checking(quiet) => {
            let why = match quiet {
                Some(Quiet::Loading) => Some("home.addon_loading"),
                Some(Quiet::Paused) => Some("home.addon_paused"),
                Some(Quiet::Menu) => Some("home.addon_menu"),
                Some(Quiet::NoData) => Some("home.addon_no_data"),
                None => None,
            };
            let text = match why {
                Some(key) => w.get(
                    "typed_form.checking_quiet",
                    &[("why", &w.get(key, &[("game", game)]))],
                ),
                None => w.get("typed_form.checking", &[]),
            };
            (text, false)
        }
        TrialLine::Now(x) => (
            w.get("typed_form.now", &[("now", &nz::shown(w, *x))]),
            false,
        ),
        TrialLine::Unknown => (w.get("typed_form.unknown", &[("game", game)]), true),
    }
}

/// The gray hint under "Now: 0" for a name the add-on can't check (MSFS's `L:`: it reads 0 when it doesn't exist), from
/// the add-on's own words (point 4).
pub fn unchecked_hint<'a>(words: &'a FormWords, name: &str, line: &TrialLine) -> Option<&'a str> {
    (*line == TrialLine::Now(0.0) && words.unchecked(&typed::tidy(name)))
        .then_some(words.unchecked_hint.as_deref())
        .flatten()
}

/// A problem in words, for the form's result line. `game`: the add-on's game ("MSFS"); `words` and `name`: the add-on's
/// own sentence after "the same number twice" on a name it can't check, read at 0 (point 4: "Both read 0: did the lever
/// move? Check the name.").
pub fn problem_words(w: &Words, game: &str, words: &FormWords, name: &str, p: &Problem) -> String {
    let p = match p {
        Problem::NoRows => return w.get("typed_form.no_rows", &[]),
        Problem::NotANumber => return w.get("typed_form.not_a_number", &[]),
        Problem::Typed(p) => p,
    };
    match p {
        TypedProblem::NoName => w.get("typed_form.no_name", &[]),
        TypedProblem::NameTooLong => w.get(
            "typed_form.name_too_long",
            &[("n", &typed::MAX_NAME.to_string())],
        ),
        TypedProblem::UnitTooLong => w.get(
            "typed_form.unit_too_long",
            &[("n", &typed::MAX_NAME.to_string())],
        ),
        TypedProblem::BadCharacter => w.get("typed_form.bad_character", &[]),
        TypedProblem::BadWord => w.get(
            "typed_form.bad_word",
            &[("n", &typed::MAX_WORD.to_string())],
        ),
        TypedProblem::WordTwice(word) => w.get("typed_form.word_twice", &[("word", word)]),
        TypedProblem::ValueTwice(at) => {
            let shown = nz::shown(w, *at);
            match words.same_reading.as_deref() {
                Some(said) if *at == 0.0 && words.unchecked(&typed::tidy(name)) => {
                    w.get("typed_form.both_zero", &[("said", said)])
                }
                _ => w.get("typed_form.value_twice", &[("at", &shown)]),
            }
        }
        TypedProblem::TooManyValues => w.get(
            "typed_form.too_many_values",
            &[("n", &MAX_VALUES.to_string())],
        ),
        TypedProblem::BadNumber => w.get("typed_form.bad_number", &[]),
        TypedProblem::Taken => w.get("typed_form.taken", &[("game", game)]),
        TypedProblem::TooMany => w.get(
            "typed_form.too_many",
            &[("game", game), ("n", &typed::MAX_TYPED.to_string())],
        ),
        TypedProblem::TakesValue => w.get("typed_form.takes_value", &[]),
        TypedProblem::NotTaken => w.get("typed_form.not_taken", &[("game", game)]),
    }
}

/// An Add or a Save refused, in words: the first problem (the result line holds one), a profile in the way, a file.
pub fn refusal_words(
    w: &Words,
    game: &str,
    words: &FormWords,
    name: &str,
    r: &TypedRefusal,
) -> String {
    match r {
        TypedRefusal::Problems(problems) => problems
            .first()
            .map(|p| problem_words(w, game, words, name, &Problem::Typed(p.clone())))
            .unwrap_or_default(),
        TypedRefusal::Clash {
            profile,
            clash: TypedClash::Name,
        } => w.get("typed_form.clash_name", &[("profile", profile)]),
        TypedRefusal::Clash {
            profile,
            clash: TypedClash::Word(word),
        } => w.get(
            "typed_form.clash_word",
            &[("profile", profile), ("word", word)],
        ),
        TypedRefusal::Clash {
            profile,
            clash: TypedClash::Parked,
        } => w.get("typed_form.clash_parked", &[("profile", profile)]),
        TypedRefusal::Switching => w.get("typed_form.switching", &[]),
        TypedRefusal::AddonGone => w.get("typed_form.addon_gone", &[("game", game)]),
        TypedRefusal::Failed(why) => w.get("typed_form.failed", &[("why", why)]),
    }
}

/// The form's context line when editing a name profiles read ("Read by 737 Gear and A320: a rename follows there").
pub fn read_by_words(w: &Words, read_by: &[String]) -> Option<String> {
    (!read_by.is_empty()).then(|| w.get("typed_form.read_by", &[("profiles", &w.list(read_by))]))
}

/// The bin's question when profiles read the name (point 7), None: removed at once.
pub fn bin_question(w: &Words, name: &str, read_by: &[String]) -> Option<String> {
    (!read_by.is_empty()).then(|| {
        w.get(
            "typed_form.bin_question",
            &[("name", name), ("profiles", &w.list(read_by))],
        )
    })
}

/// At most this many suggestions shown: the rest is "type more".
pub const MAX_SHOWN: usize = 50;

/// What the catalogue's list shows under the name field (point 3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Listed {
    /// The name empty: the categories to browse.
    Categories,
    /// A category browsed: its names.
    Category(usize),
    /// What the name finds, best first, and how many more there are.
    Hits { hits: Vec<Hit>, more: usize },
    /// Nothing found: the name is still taken as typed (an `L:` name, a newer sim's).
    NotListed,
}

/// What the list shows for `name` as typed, `browsing` a category while it's empty.
pub fn listed(catalogue: &Catalogue, name: &str, browsing: Option<usize>) -> Listed {
    if name.trim().is_empty() {
        return match browsing.filter(|&c| {
            catalogue
                .categories
                .get(c)
                .is_some_and(|c| c.side == Side::Reads)
        }) {
            Some(c) => Listed::Category(c),
            None => Listed::Categories,
        };
    }
    let mut hits = catalogue.search(name, Side::Reads);
    if hits.is_empty() {
        return Listed::NotListed;
    }
    let more = hits.len().saturating_sub(MAX_SHOWN);
    hits.truncate(MAX_SHOWN);
    Listed::Hits { hits, more }
}

/// Where a line of the add-on's list sits among "Your readings" (the sketch): the divider before the first, a heading before
/// a name with values (its words under it), the pen and the bin on the heading or on a one-line name.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Place {
    /// "Your readings" goes before this line.
    pub divider: bool,
    /// A heading goes before this line: the name with values, its pen and its bin.
    pub heading: Option<String>,
    /// A word under its heading: shown as the word alone, indented.
    pub word: bool,
    /// The pen and the bin go on this line: one of the user's names read as a number or a range.
    pub tools: Option<String>,
}

/// Each line's [`Place`], the list in its order ([`crate::game_lines::by_name`] with the user's names apart): `lines`,
/// each line's game input when it is one.
pub fn places(lines: &[Option<&crate::model::GameLine>]) -> Vec<Place> {
    use crate::model::GameName;
    let mut out = Vec::with_capacity(lines.len());
    let mut divided = false;
    let mut last_state: Option<&str> = None;
    for line in lines {
        let mut place = Place::default();
        if let Some(g) = line.filter(|g| g.yours) {
            place.divider = !divided;
            divided = true;
            match &g.name {
                GameName::State { state, .. } => {
                    if last_state != Some(state.as_str()) {
                        place.heading = Some(state.clone());
                    }
                    place.word = true;
                    last_state = Some(state.as_str());
                }
                GameName::Value(n) | GameName::Number(n) => {
                    place.tools = Some(n.clone());
                    last_state = None;
                }
            }
        } else {
            last_state = None;
        }
        out.push(place);
    }
    out
}

#[cfg(test)]
mod tests;
