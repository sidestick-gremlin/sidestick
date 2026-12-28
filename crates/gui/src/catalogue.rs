//! The controls catalogue's window (IDEAS.md "The controls catalogue", "The window's pass"; the sketch
//! `docs/gui/controls-catalogue.html`): what it shows, what a click asks and what comes back. Pure: no egui, tested
//! anywhere. Drawn by `catalogue_ui` (Windows); the rule and the edits are `sidestick_core`'s (`game::controls`,
//! `bindings::controls`), done by the app one click at a time.

use std::collections::BTreeSet;
use std::sync::Arc;

use sidestick_core::bindings::controls::CategoryProblem;
use sidestick_core::game::TypedClash;
use sidestick_core::game::addon::{AddonFile, Mark};
use sidestick_core::game::catalogue::{Catalogue, Side, has_words};
use sidestick_core::game::command::GameCommand;
use sidestick_core::game::controls::{CategoryShown, Control, ControlKind, OTHER, Origin};
use sidestick_core::game::link::TrialNow;
use sidestick_core::game::own::{UsedFor, UserValue};
use sidestick_core::game::typed::{TypedKind, TypedName, TypedProblem, tidy};
use sidestick_core::game::value::ValueCommand;
use sidestick_core::input::DeviceId;

use crate::i18n::Words;
use crate::own_form::OwnForm;

/// One add-on's catalogue on this PC, as the app has it now.
#[derive(Debug, Clone, PartialEq)]
pub struct CatalogueView {
    pub device: DeviceId,
    /// Its game as short as its file says it ("MSFS").
    pub game: String,
    /// Its file: the rule on a name typed by hand, the ways its game takes a command.
    pub file: Arc<AddonFile>,
    /// A to Z.
    pub controls: Vec<Control>,
    /// A to Z, "Other" last.
    pub categories: Vec<CategoryShown>,
    /// The add-on's list (`catalogue.toml`), what "Add a control…" offers. None: names typed by hand only.
    pub list: Option<Arc<Catalogue>>,
}

impl CatalogueView {
    /// Whether the user has a catalogue of it to manage: the add-on takes commands of theirs. One that only reads its game
    /// has no book on its card.
    pub fn manages(&self) -> bool {
        self.file.typed_commands
    }

    pub fn control(&self, id: &str) -> Option<&Control> {
        self.controls.iter().find(|c| c.id == id)
    }

    /// The control of this name, whatever its capitals.
    fn named(&self, name: &str) -> Option<&Control> {
        (self.controls.iter()).find(|c| c.id.eq_ignore_ascii_case(name))
    }
}

/// What a click in the window asks of the app: each one saved at once and one step of Ctrl+Z.
#[derive(Debug, Clone, PartialEq)]
pub enum Edit {
    /// The window opened: Ctrl+Z goes back to here and no further. `other`: what this language calls "Other", a name no
    /// category can take.
    Open {
        other: String,
    },
    Close,
    Undo,
    Redo,
    /// A name of the add-on's list or typed by hand, or one of the add-on's own by its ID. `used_for`: the menu the window was
    /// opened from, what a value of the user's own is set up for at once.
    Add {
        name: String,
        used_for: Option<UsedFor>,
    },
    /// The settings of a value of the user's own, each as it's typed or picked.
    Own(UserValue),
    /// "Add to my catalogue", on a button sending one it lacks: it goes on acting as it does there.
    AddCopy {
        command: GameCommand,
        mark: Mark,
    },
    /// `sure`: the question was answered; else what's in use comes back ([`Said::InUse`]).
    Remove {
        ids: Vec<String>,
        sure: bool,
    },
    Move {
        ids: Vec<String>,
        to: MoveTo,
    },
    Mark {
        id: String,
        mark: Mark,
    },
    /// A name typed by hand renamed: every button sending it follows.
    Rename {
        id: String,
        to: String,
    },
    NewCategory(String),
    RenameCategory {
        key: String,
        label: String,
    },
    BinCategory(String),
}

/// Where "Move to…" puts the picked ones.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTo {
    /// A category's key.
    There(String),
    /// "New category…", by its name.
    New(String),
}

/// How many answers are kept: two clicks can go out in one frame (a name taken, then the click that took it).
pub const ANSWERS: usize = 8;

/// How the click numbered `ask` went.
#[derive(Debug, Clone, PartialEq)]
pub struct Answer {
    pub device: DeviceId,
    pub ask: u32,
    pub said: Said,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    Done,
    Refused(Refusal),
    /// A removal waits for its question: the controls in use, with what uses each.
    InUse(Vec<InUse>),
}

/// Why nothing was written.
#[derive(Debug, Clone, PartialEq)]
pub enum Refusal {
    Control(TypedProblem),
    Category(CategoryProblem),
    /// A profile in a rename's way, by its name.
    Clash {
        profile: String,
        clash: TypedClash,
    },
    /// While SideStick switches on or off.
    Switching,
    AddonGone,
    /// In the CLI's English.
    Failed(String),
}

/// A control to remove that something uses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InUse {
    pub name: String,
    pub uses: Vec<ControlUse>,
}

/// One input using a control: "A320 · Throttle, Button 12".
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlUse {
    pub profile: String,
    /// The device's name; empty for a merge.
    pub device: String,
    pub at: UseAt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UseAt {
    Input(sidestick_core::input::Control),
    Zone(String),
    Merge(String),
    /// An axis moved by steps, by its name.
    Stepped(String),
    /// The device was removed from the profile, its stacks kept.
    Parked,
}

/// What's being typed in place of a name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Naming {
    pub what: Named,
    pub text: String,
    /// The field takes the keyboard, its text selected (its first frame).
    pub first: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Named {
    NewCategory,
    /// "Move to…" › "New category…": the picked ones go in it.
    NewForPicked,
    Category(String),
    Control(String),
}

/// A line of the user's list.
#[derive(Debug, Clone, PartialEq)]
pub enum Row<'a> {
    Category {
        key: &'a str,
        /// None: "Other".
        label: Option<&'a str>,
        count: usize,
        shut: bool,
        /// In "Select multiple": all of it, some or none.
        picked: Picked,
    },
    /// In an open category with nothing in it.
    Empty(&'a str),
    Control(&'a Control),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    All,
    Some,
    None,
}

/// A line of the add-on's list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickRow {
    /// One of the game docs' pages, by its place in the list, opening its names.
    Page { page: usize, open: bool },
    Name {
        /// What a click adds ([`Edit::Add`]).
        add: String,
        name: String,
        fits: Fits,
        state: PickState,
        /// Its page, in a search's results.
        page: Option<usize>,
    },
    /// The name typed, which the list doesn't have.
    AsTyped {
        name: String,
        fits: Fits,
        state: PickState,
    },
    /// Nothing to add for what's typed.
    Nothing,
}

/// What a control goes on: its icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fits {
    pub button: bool,
    pub axis: bool,
}

impl Fits {
    pub const BUTTON: Self = Self {
        button: true,
        axis: false,
    };
    pub const AXIS: Self = Self {
        button: false,
        axis: true,
    };

    /// A value: both, a light the button only, what a button can do nothing with (the ailerons) the axis only.
    fn value(v: &ValueCommand) -> Self {
        Self {
            button: !v.does.is_empty(),
            axis: !v.switch,
        }
    }

    pub fn of(file: &AddonFile, c: &Control) -> Self {
        match &c.kind {
            ControlKind::Button(_) => Self::BUTTON,
            ControlKind::Axis(_) => Self::AXIS,
            // Both until the user says what it's for; an axis's works on a button too.
            ControlKind::Own(v) => Self {
                button: true,
                axis: v.used_for != Some(UsedFor::Button),
            },
            ControlKind::Value(key) => (file.value_commands.iter())
                .find(|v| v.key == *key)
                .map_or(Self::AXIS, Self::value),
        }
    }

    /// A name of the add-on's list, `takes`: it takes a value. One not measured yet: both, nobody knows better.
    fn listed(file: &AddonFile, name: &str, takes: bool) -> Self {
        match (file.value_named(name), file.demo(name)) {
            (Some(v), _) => Self::value(v),
            (None, Some(d)) if d.mark.is_none() => Self::AXIS,
            _ if takes => Self {
                button: true,
                axis: true,
            },
            _ => Self::BUTTON,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickState {
    Addable,
    /// In the user's catalogue already: ticked.
    Here,
    /// It takes a value we haven't measured, to an add-on that takes none of the user's own (before format 11): grayed.
    Later,
    /// Another name for a value the add-on has: grayed, "the same as FLAPS_SET".
    Same,
}

/// The window, while open.
#[derive(Debug, Clone)]
pub struct Window {
    pub device: DeviceId,
    /// What was there as it opened: the rest is striped, "added since".
    seen: BTreeSet<String>,
    pub search: String,
    /// The categories folded.
    shut: BTreeSet<String>,
    /// "Add a control…": the add-on's list is open beside.
    pub picking: bool,
    pub pick_search: String,
    pub page: Option<usize>,
    /// "Select multiple".
    pub multi: bool,
    pub selected: BTreeSet<String>,
    /// The control whose settings show under it.
    pub open: Option<String>,
    /// Those of a value of the user's own, while its row is the one open.
    pub own: Option<OwnForm>,
    /// Opened from a button's or an axis's menu: what a value added here is for.
    pub used_for: Option<UsedFor>,
    pub naming: Option<Naming>,
    /// The remove question: the picked ones, and those in use.
    pub question: Option<(Vec<String>, Vec<InUse>)>,
    /// The last click refused, until the next one.
    pub refused: Option<Refusal>,
    /// Scrolled into view once drawn.
    pub show: Option<String>,
    /// The clicks asked, waiting for their answers, in order.
    waiting: Vec<(u32, Edit)>,
    /// "Close" clicked: it closes once every answer is in, so a rename still reaches the editor under it.
    closing: bool,
    /// Asked of the game: does it know this name (typed by hand)?
    trying: Option<String>,
    /// The name last asked of the running add-on ([`Self::asks_game`]).
    asked: Option<String>,
    /// The names the game said it doesn't know.
    unknown: BTreeSet<String>,
    /// The add-on's list as last worked out, by what it depends on.
    picks: Option<(PickKey, Arc<Vec<PickRow>>)>,
}

type PickKey = (String, Option<usize>, Vec<String>);

impl Window {
    pub fn new(view: &CatalogueView) -> Self {
        Self {
            device: view.device,
            seen: view.controls.iter().map(|c| c.id.clone()).collect(),
            search: String::new(),
            shut: BTreeSet::new(),
            picking: false,
            pick_search: String::new(),
            page: None,
            multi: false,
            selected: BTreeSet::new(),
            open: None,
            own: None,
            used_for: None,
            naming: None,
            question: None,
            refused: None,
            show: None,
            waiting: Vec::new(),
            closing: false,
            trying: None,
            asked: None,
            unknown: BTreeSet::new(),
            picks: None,
        }
    }

    /// Opened from an action's editor on one control: its settings open.
    pub fn at(view: &CatalogueView, name: &str) -> Self {
        let mut window = Self::new(view);
        if let Some(c) = view.named(name) {
            window.open = Some(c.id.clone());
            window.show = Some(c.id.clone());
        }
        window
    }

    /// Added since the window opened: striped.
    pub fn is_new(&self, id: &str) -> bool {
        !self.seen.contains(id)
    }

    /// The user's list: each category with its controls, a search opening them all and leaving out the empty ones.
    pub fn rows<'a>(&self, view: &'a CatalogueView) -> Vec<Row<'a>> {
        let searching = !self.search.trim().is_empty();
        let mut rows = Vec::new();
        for category in &view.categories {
            let inside: Vec<&Control> = (view.controls.iter())
                .filter(|c| c.category == category.key && has_words(&c.name, &self.search))
                .collect();
            if searching && inside.is_empty() {
                continue;
            }
            let shut = !searching && self.shut.contains(&category.key);
            let picked = (inside.iter())
                .filter(|c| self.selected.contains(&c.id))
                .count();
            rows.push(Row::Category {
                key: &category.key,
                label: category.label.as_deref(),
                count: inside.len(),
                shut,
                picked: match picked {
                    0 => Picked::None,
                    n if n == inside.len() => Picked::All,
                    _ => Picked::Some,
                },
            });
            if !shut {
                if inside.is_empty() {
                    rows.push(Row::Empty(&category.key));
                }
                rows.extend(inside.into_iter().map(Row::Control));
            }
        }
        rows
    }

    /// A click on a category: folded or open.
    pub fn fold(&mut self, key: &str) {
        if !self.shut.remove(key) {
            self.shut.insert(key.to_string());
        }
    }

    /// A click on a control: picked in "Select multiple", else its settings open or closed.
    pub fn click(&mut self, id: &str) {
        if self.multi {
            if !self.selected.remove(id) {
                self.selected.insert(id.to_string());
            }
            return;
        }
        self.naming = None;
        self.open = match self.open.as_deref() == Some(id) {
            true => None,
            false => Some(id.to_string()),
        };
    }

    /// A category's box: all of it (what the search shows), or none when all of it was.
    pub fn pick_category(&mut self, view: &CatalogueView, key: &str) {
        let inside: Vec<&String> = (view.controls.iter())
            .filter(|c| c.category == key && has_words(&c.name, &self.search))
            .map(|c| &c.id)
            .collect();
        let all = inside.iter().all(|id| self.selected.contains(*id));
        for id in inside {
            match all {
                true => self.selected.remove(id),
                false => self.selected.insert(id.clone()),
            };
        }
    }

    /// "Select multiple", and its "Done".
    pub fn select_multiple(&mut self, on: bool) {
        self.multi = on;
        self.selected.clear();
        self.open = None;
        self.naming = None;
        self.picking &= !on;
    }

    pub fn name(&mut self, what: Named, text: &str) {
        self.refused = None;
        self.naming = Some(Naming {
            what,
            text: text.to_string(),
            first: true,
        });
    }

    /// The name typed, taken (Enter, or the field left): what it asks. An empty or unchanged one asks nothing.
    pub fn named(&mut self, view: &CatalogueView) -> Option<Edit> {
        let naming = self.naming.take()?;
        let text = tidy(&naming.text);
        if text.is_empty() {
            return None;
        }
        match naming.what {
            Named::NewCategory => Some(Edit::NewCategory(text)),
            Named::NewForPicked => Some(Edit::Move {
                ids: self.selected.iter().cloned().collect(),
                to: MoveTo::New(text),
            }),
            Named::Category(key) => {
                let was = view.categories.iter().find(|c| c.key == key)?;
                (was.label.as_ref() != Some(&text))
                    .then_some(Edit::RenameCategory { key, label: text })
            }
            Named::Control(id) => (id != text).then_some(Edit::Rename { id, to: text }),
        }
    }

    /// The field left (`taken`) or given up (Escape), and what was clicked in the same frame: the name first.
    pub fn leaves(&mut self, view: &CatalogueView, taken: bool) -> Option<Edit> {
        match taken {
            true => self.named(view),
            false => {
                self.naming = None;
                None
            }
        }
    }

    /// `edit` as clicked right after `name` went out: on the control just renamed, it's on its new name.
    pub fn after(name: Option<&Edit>, edit: Edit) -> Edit {
        match (name, edit) {
            (Some(Edit::Rename { id, to }), Edit::Mark { id: on, mark }) if *id == on => {
                Edit::Mark {
                    id: to.clone(),
                    mark,
                }
            }
            (_, edit) => edit,
        }
    }

    /// "Close", Escape or a click beside.
    pub fn close(&mut self) {
        self.closing = true;
        self.refused = None;
    }

    /// Whether it closes now: every answer in. One refused, or a question: it stays, to say so.
    pub fn closes(&mut self) -> bool {
        if !self.closing || !self.waiting.is_empty() {
            return false;
        }
        self.closing = self.refused.is_none() && self.question.is_none();
        self.closing
    }

    /// "Remove" on these: the answer says first what's in use.
    pub fn remove(ids: Vec<String>) -> Edit {
        Edit::Remove { ids, sure: false }
    }

    /// The question answered: the removal, or nothing.
    pub fn answer(&mut self, yes: bool) -> Option<Edit> {
        let (ids, _) = self.question.take()?;
        yes.then_some(Edit::Remove { ids, sure: true })
    }

    /// `edit` sent under this number.
    pub fn sent(&mut self, ask: u32, edit: &Edit) {
        self.refused = None;
        self.waiting.push((ask, edit.clone()));
    }

    /// The app's answers to the clicks waiting, each heard once. The controls renamed, the old name and the new: for an
    /// editor open under the window.
    pub fn heard(&mut self, view: &CatalogueView, answers: &[Answer]) -> Vec<(String, String)> {
        let device = self.device;
        let mut renamed = Vec::new();
        for answer in answers.iter().filter(|a| a.device == device) {
            if let Some(at) = self.waiting.iter().position(|(ask, _)| *ask == answer.ask) {
                let (_, edit) = self.waiting.remove(at);
                renamed.extend(self.went(view, edit, &answer.said));
            }
        }
        renamed
    }

    /// How `edit` went. A control renamed: its old name and the new.
    fn went(&mut self, view: &CatalogueView, edit: Edit, said: &Said) -> Option<(String, String)> {
        match said {
            Said::Refused(why) => self.refused = Some(why.clone()),
            Said::InUse(uses) => {
                if let Edit::Remove { ids, .. } = edit {
                    self.question = Some((ids, uses.clone()));
                }
            }
            Said::Done => match edit {
                Edit::Add { name, .. } => {
                    if let Some(c) = view.named(&name) {
                        // It lands in its category, which opens (the sketch).
                        self.shut.remove(&c.category);
                        self.show = Some(c.id.clone());
                        self.search.clear();
                        if c.origin == Origin::ByHand {
                            self.trying = Some(c.id.clone());
                        }
                        // A value to set up: its settings open, "What is it for?" first (the sketch).
                        if matches!(c.kind, ControlKind::Own(_)) {
                            self.open = Some(c.id.clone());
                        }
                    }
                }
                Edit::Rename { id, to } => {
                    let new = view.named(&to).map_or(to, |c| c.id.clone());
                    // Renamed, not added.
                    if self.seen.remove(&id) {
                        self.seen.insert(new.clone());
                    }
                    self.unknown.remove(&id);
                    // Its settings closed meanwhile, or another's open: left so.
                    if self.open.as_ref() == Some(&id) {
                        self.open = Some(new.clone());
                    }
                    self.trying = Some(new.clone());
                    return Some((id, new));
                }
                Edit::Move { to, .. } => {
                    self.selected.clear();
                    if let MoveTo::There(key) = to {
                        self.shut.remove(&key);
                    }
                }
                Edit::Remove { .. } => self.selected.clear(),
                _ => {}
            },
        }
        None
    }

    /// What's gone from the catalogue (removed, an undo) gone from here too.
    pub fn follow(&mut self, view: &CatalogueView) {
        let there = |id: &String| view.control(id).is_some();
        self.selected.retain(there);
        self.open = self.open.take().filter(there);
        let own = self
            .open
            .as_deref()
            .and_then(|id| match &view.control(id)?.kind {
                ControlKind::Own(v) => Some(v),
                _ => None,
            });
        match (&mut self.own, own) {
            // A field just left is on its way: the app's numbers aren't the last ones yet.
            (Some(form), Some(v)) if form.name() == v.name => {
                if self.waiting.is_empty() {
                    form.follow(v);
                }
            }
            (form, own) => *form = own.map(|v| OwnForm::of(v, &view.file)),
        }
        if let Some(Naming {
            what: Named::Control(id),
            ..
        }) = &self.naming
            && !there(id)
        {
            self.naming = None;
        }
    }

    /// The name the game is asked about, `None` for none: the one just typed, or the one whose settings are open. Only a
    /// name typed by hand: the add-on's list is the game's own.
    pub fn trial(&self, view: &CatalogueView) -> Option<TypedName> {
        // Not a variable: a game makes one the first time it's named (MSFS's `L:`), it can't say.
        let by_hand = |id: &&String| {
            (view.control(id)).is_some_and(|c| c.origin == Origin::ByHand)
                && !view.file.is_variable(id)
        };
        let id = (self.open.as_ref().filter(by_hand)).or(self.trying.as_ref().filter(by_hand))?;
        Some(TypedName::new(id, None, TypedKind::Command(Mark::OneShot)))
    }

    /// What to ask the add-on now, once per change: a name, or none any more (`open`: the window closes). Its game not
    /// connected: nothing, asked again once it is.
    pub fn asks_game(
        &mut self,
        view: &CatalogueView,
        connected: bool,
        open: bool,
    ) -> Option<Option<TypedName>> {
        if !connected {
            self.asked = None;
            return None;
        }
        let def = self.trial(view).filter(|_| open);
        let name = def.as_ref().map(|d| d.name.clone());
        if name == self.asked {
            return None;
        }
        self.asked = name;
        Some(def)
    }

    /// What the game says of a name: kept, the add-on is asked one at a time.
    pub fn game_says(&mut self, trial: Option<&(String, Option<String>, TrialNow)>) {
        if let Some((name, _, now)) = trial {
            match now {
                TrialNow::Unknown => {
                    self.unknown.insert(name.clone());
                }
                // Its game started again: asked again.
                TrialNow::Asked | TrialNow::Reading(_) => {
                    self.unknown.remove(name);
                }
            }
        }
    }

    /// "MSFS doesn't know this name": `running` is what it said of the running profile's.
    pub fn is_unknown(&self, id: &str, running: Option<&BTreeSet<String>>) -> bool {
        let said = |names: &BTreeSet<String>| names.iter().any(|n| n.eq_ignore_ascii_case(id));
        said(&self.unknown) || running.is_some_and(said)
    }

    /// The add-on's list: its pages, one open at a time, or what the search finds. Worked out when something changes only
    /// (1,838 names).
    pub fn pick_rows(&mut self, view: &CatalogueView) -> Arc<Vec<PickRow>> {
        let here: Vec<String> = view.controls.iter().map(|c| c.id.clone()).collect();
        let key = (self.pick_search.clone(), self.page, here);
        if let Some((was, rows)) = &self.picks
            && *was == key
        {
            return rows.clone();
        }
        let rows = Arc::new(self.picked_rows(view));
        self.picks = Some((key, rows.clone()));
        rows
    }

    fn picked_rows(&self, view: &CatalogueView) -> Vec<PickRow> {
        let file = &view.file;
        let state = |name: &str, value: bool| match () {
            _ if view.named(name).is_some() => PickState::Here,
            // Another of the game's names for one of the add-on's values: that one is the control.
            _ if file.value_named(name).is_some_and(|v| v.is_twin(name)) => PickState::Same,
            // One of the add-on's own that was removed: an axis's too.
            _ if value && file.demo(name).is_none() && file.typed_values.is_none() => {
                PickState::Later
            }
            _ => PickState::Addable,
        };
        let mut rows = Vec::new();
        let typed = tidy(&self.pick_search);
        // The add-on's own creations ("Brakes") aren't in the game's list: offered first once removed.
        for d in (file.demos()).filter(|d| d.event.is_none() && !d.hidden) {
            if view.control(&d.id()).is_none() && has_words(d.name, &typed) {
                rows.push(PickRow::Name {
                    add: d.id(),
                    name: d.name.to_string(),
                    fits: Fits::listed(file, &d.id(), false),
                    state: PickState::Addable,
                    page: None,
                });
            }
        }
        let list = view.list.as_deref();
        let name = |hit, page| {
            let list = list?;
            let e = list.entry(hit);
            Some(PickRow::Name {
                add: e.name.clone(),
                name: e.name.clone(),
                fits: Fits::listed(file, &e.name, e.value),
                state: state(&e.name, e.value),
                page,
            })
        };
        if typed.is_empty() {
            for (i, c) in list.iter().flat_map(|l| l.categories.iter().enumerate()) {
                if c.side != Side::Sends || c.entries.is_empty() {
                    continue;
                }
                let open = self.page == Some(i);
                rows.push(PickRow::Page { page: i, open });
                if open {
                    rows.extend((0..c.entries.len()).filter_map(|entry| {
                        let hit = sidestick_core::game::catalogue::Hit { category: i, entry };
                        name(hit, None)
                    }));
                }
            }
            return rows;
        }
        if let Some(list) = list {
            let hits = |side| list.search(&typed, side);
            rows.extend(
                (hits(Side::Sends).into_iter())
                    .chain(hits(Side::Values))
                    .filter_map(|hit| name(hit, Some(hit.category))),
            );
        }
        let listed = list.is_some_and(|l| {
            l.find(&typed, Side::Sends).is_some() || l.find(&typed, Side::Values).is_some()
        });
        if !listed && view.named(&typed).is_none() {
            let takes = file.takes_value(&typed, list);
            rows.push(PickRow::AsTyped {
                state: state(&typed, takes),
                fits: Fits::listed(file, &typed, takes),
                name: typed,
            });
        } else if rows.is_empty() {
            rows.push(PickRow::Nothing);
        }
        rows
    }
}

/// A command renamed (in its settings) while an action's editor is open under the window: the editor's copies follow, a
/// macro's steps and a cycle's rows too, as every button did, so neither Done nor Cancel puts the old name back.
pub fn follow_rename(
    action: &mut sidestick_core::profile::Action,
    game: &str,
    old: &str,
    new: &str,
) -> bool {
    use sidestick_core::macros::Target;
    use sidestick_core::profile::ActionKind;
    let mut followed = false;
    let mut follow = |c: &mut sidestick_core::game::command::GameCommand| {
        if c.typed && c.game == game && c.name.eq_ignore_ascii_case(old) {
            c.name = new.to_string();
            followed = true;
        }
    };
    let mut step = |t: &mut Target| {
        if let Target::Game(c, _) = t {
            follow(c);
        }
    };
    match &mut action.kind {
        ActionKind::Macro { steps, .. } => steps.edit_targets(&mut step),
        ActionKind::Cycle { rows } => {
            for row in rows {
                row.steps.edit_targets(&mut step);
            }
        }
        ActionKind::Game { command, .. } => follow(command),
        _ => {}
    }
    followed
}

/// How a control acts, in words; None for a plain press, which its row doesn't say.
pub fn mark_words(w: &Words, mark: Mark) -> String {
    w.get(
        match mark {
            Mark::OneShot => "catalogue.once",
            Mark::Holdable => "catalogue.held",
            Mark::WhileHeld => "catalogue.while_held",
        },
        &[],
    )
}

/// Whether its name can be typed again: a command's typed by hand. A value of the user's own is removed and added again.
pub fn can_rename(c: &Control) -> bool {
    c.origin == Origin::ByHand && matches!(c.kind, ControlKind::Button(_))
}

/// What a control's row says after its name, and whether in orange: nothing for a plain press, what's left to set up on a
/// value of the user's own.
pub fn row_note(w: &Words, c: &Control, file: &AddonFile) -> Option<(String, bool)> {
    match &c.kind {
        ControlKind::Button(mark) if mark.is_held() => {
            Some((mark_words(w, *mark).to_lowercase(), false))
        }
        ControlKind::Own(v) => Some(crate::own_form::row_note(w, v, file)),
        _ => None,
    }
}

/// A category's name as shown.
pub fn category_words(w: &Words, label: Option<&str>) -> String {
    label.map_or_else(|| w.get("catalogue.other_category", &[]), str::to_string)
}

/// Whether a category can be renamed or binned: "Other" is SideStick's.
pub fn is_theirs(key: &str) -> bool {
    key != OTHER
}

/// "A320 · Throttle, Button 12".
pub fn use_words(w: &Words, u: &ControlUse) -> String {
    let at = match &u.at {
        UseAt::Input(control) => crate::describe::input(w, *control),
        UseAt::Zone(name) => w.get("catalogue.use_zone", &[("name", name)]),
        UseAt::Merge(name) => w.get("catalogue.use_merge", &[("name", name)]),
        UseAt::Stepped(name) => name.clone(),
        UseAt::Parked => w.get("catalogue.use_parked", &[]),
    };
    let place = match u.device.is_empty() {
        true => at,
        false => format!("{}, {at}", u.device),
    };
    format!("{} · {place}", u.profile)
}

/// A refusal in words.
pub fn refusal_words(w: &Words, game: &str, why: &Refusal) -> String {
    use crate::model::TypedRefusal as R;
    let typed = |r: R| crate::typed_form::refusal_words(w, game, &Default::default(), "", &r);
    match why {
        Refusal::Control(TypedProblem::Taken) => w.get("catalogue.taken", &[]),
        Refusal::Control(p) => typed(R::Problems(vec![p.clone()])),
        Refusal::Category(CategoryProblem::NoName) => w.get("catalogue.no_name", &[]),
        Refusal::Category(CategoryProblem::TooLong) => w.get(
            "catalogue.too_long",
            &[("n", &sidestick_core::game::controls::MAX_LABEL.to_string())],
        ),
        Refusal::Category(CategoryProblem::Taken) => w.get("catalogue.category_taken", &[]),
        Refusal::Clash { profile, clash } => typed(R::Clash {
            profile: profile.clone(),
            clash: clash.clone(),
        }),
        Refusal::Switching => typed(R::Switching),
        Refusal::AddonGone => typed(R::AddonGone),
        Refusal::Failed(why) => typed(R::Failed(why.clone())),
    }
}

#[cfg(test)]
mod tests;
