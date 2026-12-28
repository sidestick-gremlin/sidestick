//! The controls catalogue (IDEAS.md "The controls catalogue", "The window's pass"): the user's own list of what SideStick
//! sends to a game, by category. It starts with the add-on's own few (**a demo, not a requirement**: one removed stays
//! gone) and grows from the add-on's `catalogue.toml` or from a name typed by hand.
//!
//! **One event, one control**: a demo has a key (`gear_toggle`) and an event (`GEAR_TOGGLE`); it is known by its event, or
//! by its key when it has none ("Brakes", `key:brakes`: the SDK's `BRAKES` is another one). Names are compared case aside,
//! as the game does.
//!
//! **Where a control sits**: the add-on's file says the rule ([`AddonFile::rule`]: its ordered words, then the docs' page),
//! looked at when a control is added; from there the user's place wins, through updates too. The user may rename a category
//! (its label only: new controls still file there), make one, or bin one: a category of the add-on's binned stays gone,
//! what would file there going to "Other", until "New category" with its name brings it back.
//!
//! This PC's part ([`Controls`]) is in `bindings.toml`; its edits are [`crate::bindings::Bindings`]'s. What a profile
//! sends never needs it: a control removed here keeps working on its buttons (the profile has its own copy).
//! Never on the hot path.

use std::collections::BTreeMap;

use super::addon::{AddonFile, Mark};
use super::catalogue::{Catalogue, Side};
use super::command::GameCommand;

/// The category where nothing files a control: SideStick's own, worded by the GUI, always last.
pub const OTHER: &str = "other";
/// The keys of the user's own categories (`user-1`): an add-on declares none of its own so.
pub const USER_PREFIX: &str = "user-";
/// Before the add-on's key, the ID of one of its own creation (`key:brakes`): MSFS has a `BRAKES` event too, another control.
pub const KEY_PREFIX: &str = "key:";
/// The longest category name, in characters.
pub const MAX_LABEL: usize = 40;

/// This PC's part of one add-on's catalogue, beside its typed commands (`[[addon.typed]]`, `sends = "event"`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Controls {
    /// Each control's category, by the control's ID ([`Control::id`]): written when it's added or moved.
    pub placed: BTreeMap<String, String>,
    /// The categories the user made, renamed, emptied (it stays until binned) or binned, by their key.
    pub categories: BTreeMap<String, UserCategory>,
    /// The add-on's own controls removed from the catalogue, by their ID.
    pub removed: std::collections::BTreeSet<String>,
}

/// A category the user touched.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct UserCategory {
    /// Its name; None: the add-on's own.
    pub label: Option<String>,
    /// Gone: only one of the add-on's keeps a line for it (one the user made just goes).
    pub binned: bool,
}

impl Controls {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the add-on's own control `id` was removed.
    pub fn is_removed(&self, id: &str) -> bool {
        self.removed.iter().any(|r| r.eq_ignore_ascii_case(id))
    }

    /// [`Self::is_removed`], by any name it goes by: one removed as `AXIS_THROTTLE_SET` stays gone once it's another event's
    /// twin.
    pub fn has_removed(&self, demo: &Demo) -> bool {
        self.removed.iter().any(|r| demo.is(r))
    }

    /// The category written for `id`, if any.
    pub fn place_of(&self, id: &str) -> Option<&str> {
        self.place_where(|k| k.eq_ignore_ascii_case(id))
    }

    /// The category written for a control that may go by several names: `is` says whether one is its own.
    pub fn place_where(&self, is: impl Fn(&str) -> bool) -> Option<&str> {
        (self.placed.iter())
            .find(|(k, _)| is(k))
            .map(|(_, c)| c.as_str())
    }

    /// `id` written in `category`.
    pub fn place(&mut self, id: &str, category: &str) {
        self.unplace(id);
        self.placed.insert(id.into(), category.into());
    }

    /// Nothing written for `id` any more.
    pub fn unplace(&mut self, id: &str) {
        self.placed.retain(|k, _| !k.eq_ignore_ascii_case(id));
    }
}

/// What a control is for: a button (and how it acts) or an axis.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ControlKind {
    Button(Mark),
    /// The add-on's key for it (`throttle`), what a profile's axis names.
    Axis(String),
    /// One that takes a number ([`super::value::ValueCommand`], by its key): a button's and an axis's (a light: a button's).
    Value(String),
    /// A value of the user's own, as set up so far ([`super::own::UserValue::not_ready`] says what's left).
    Own(super::own::UserValue),
}

/// Where a control comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// One of the add-on's own few.
    Demo,
    /// Added from the add-on's list.
    Listed,
    /// Its name typed by hand: the only one with a rename (a typo's way out; planning pass, point 3).
    ByHand,
}

/// One control of the user's catalogue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Control {
    /// Its event, or [`KEY_PREFIX`] and the add-on's key for one of its own creation.
    pub id: String,
    /// As shown: its event, else the add-on's name for it ("Brakes").
    pub name: String,
    pub kind: ControlKind,
    pub origin: Origin,
    /// Its category's key, one of [`categories`]'.
    pub category: String,
}

impl Control {
    /// What a button sending it says in a profile: its event, or the add-on's key when it has none. None: an axis's, or one
    /// that takes a number (never sent without one).
    pub fn command(&self, file: &AddonFile) -> Option<GameCommand> {
        if !matches!(self.kind, ControlKind::Button(_)) {
            return None;
        }
        match file.demo(&self.id) {
            Some(d) if d.event.is_none() => GameCommand::new(&file.signature, d.key).ok(),
            _ => GameCommand::typed(&file.signature, &self.id).ok(),
        }
    }

    /// Whether the user picks how it acts: a button's with an event ("Brakes" is held, nothing to pick).
    pub fn picks_its_mark(&self, file: &AddonFile) -> bool {
        matches!(self.kind, ControlKind::Button(_))
            && file.demo(&self.id).is_none_or(|d| d.event.is_some())
    }
}

/// A category as the window and the menus show it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CategoryShown {
    pub key: String,
    /// None: [`OTHER`], worded by the GUI.
    pub label: Option<String>,
}

/// What a control answers to in a profile, whatever its spelling: its event, and the add-on's key for it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ControlId {
    event: Option<String>,
    command_key: Option<String>,
    axis_key: Option<String>,
    /// The game's other names for it (a value's twins).
    same: Vec<String>,
}

impl ControlId {
    /// A value of the add-on's list, by any name of its own.
    pub fn value(v: &super::value::ValueCommand) -> Self {
        Self {
            event: Some(v.event.clone()),
            command_key: Some(v.key.clone()),
            axis_key: Some(v.key.clone()),
            same: v.same.clone(),
        }
    }

    /// A value of the user's own: by its name only, a button's and an axis's.
    pub fn own(name: &str) -> Self {
        Self {
            axis_key: Some(name.into()),
            ..Self::event(name)
        }
    }

    /// A command by its event only.
    pub fn event(name: &str) -> Self {
        Self {
            event: Some(name.into()),
            ..Self::default()
        }
    }

    /// A command by the add-on's key only.
    pub fn key(key: &str) -> Self {
        Self {
            command_key: Some(key.into()),
            ..Self::default()
        }
    }

    pub fn is_event(&self, name: &str) -> bool {
        (self.event.iter().chain(&self.same)).any(|e| e.eq_ignore_ascii_case(name))
    }

    pub fn is_command_key(&self, key: &str) -> bool {
        self.command_key.as_deref() == Some(key)
    }

    /// An axis's in a profile: the add-on's key, or the event (a value's, since format 10).
    pub fn is_axis_key(&self, key: &str) -> bool {
        self.axis_key.as_deref() == Some(key) || (self.axis_key.is_some() && self.is_event(key))
    }

    /// Its game left to the caller.
    pub fn is_command(&self, command: &GameCommand) -> bool {
        match command.typed {
            true => self.is_event(&command.name),
            false => self.is_command_key(&command.name),
        }
    }
}

/// One of the add-on's own: a `[[command]]`, an `[[axis]]` or a `[[value_command]]`.
#[derive(Debug, Clone, Copy)]
pub struct Demo<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub event: Option<&'a str>,
    /// None: an axis, or a value.
    pub mark: Option<Mark>,
    pub value: Option<&'a super::value::ValueCommand>,
    /// Taken for old profiles only: in no catalogue.
    pub hidden: bool,
    category: Option<&'a str>,
}

impl Demo<'_> {
    /// Its [`Control::id`].
    pub fn id(&self) -> String {
        self.event
            .map_or_else(|| format!("{KEY_PREFIX}{}", self.key), str::to_string)
    }

    /// Whether `id` is this one: its ID, or one of a value's twins.
    pub fn is(&self, id: &str) -> bool {
        self.id().eq_ignore_ascii_case(id) || self.value.is_some_and(|v| v.is_twin(id))
    }

    /// Whether the catalogue shows it: not hidden, not removed, and a value outside the starting list once the user added it
    /// (its category written: the only trace, so an older SideStick never takes it for a plain command).
    pub fn is_in(&self, controls: Option<&Controls>) -> bool {
        !self.hidden
            && !controls.is_some_and(|c| c.has_removed(self))
            && (self.value.is_none_or(|v| v.start)
                || controls.is_some_and(|c| c.place_where(|k| self.is(k)).is_some()))
    }
}

impl AddonFile {
    /// Its own, its commands, its axes, then its values, in its file's order.
    pub fn demos(&self) -> impl Iterator<Item = Demo<'_>> {
        let commands = self.commands.iter().map(|c| Demo {
            key: &c.key,
            name: &c.name,
            event: c.event.as_deref(),
            mark: Some(c.mark),
            value: None,
            hidden: c.hidden,
            category: c.category.as_deref(),
        });
        let is_value = |key: &str| self.value_commands.iter().any(|v| v.key == key);
        let axes = (self.axes.iter().filter(move |a| !is_value(&a.key))).map(|a| Demo {
            key: &a.key,
            name: &a.name,
            event: a.event.as_deref(),
            mark: None,
            value: None,
            hidden: false,
            category: a.category.as_deref(),
        });
        let values = self.value_commands.iter().map(|v| Demo {
            key: &v.key,
            name: &v.event,
            event: Some(&v.event),
            mark: None,
            value: Some(v),
            hidden: false,
            category: v.category.as_deref(),
        });
        commands.chain(axes).chain(values)
    }

    /// Its own control of this ID, or that this is a twin of.
    pub fn demo(&self, id: &str) -> Option<Demo<'_>> {
        self.demos().find(|d| d.is(id))
    }

    /// The [`Control::id`] of the control `command` is (its game left to the caller). None: a key this add-on doesn't have.
    pub fn id_of(&self, command: &GameCommand) -> Option<String> {
        match command.typed {
            true => Some(command.name.clone()),
            false => (self.demos())
                .find(|d| d.mark.is_some() && d.key == command.name)
                .map(|d| d.id()),
        }
    }

    /// What `id` answers to in a profile ([`crate::profile::Profile::control_uses`]).
    pub fn control_id(&self, id: &str) -> ControlId {
        match self.demo(id) {
            // The user's: a command's, or a value's, which an axis may name too.
            None => ControlId::own(id),
            Some(d) => {
                let key = Some(d.key.to_string());
                let (command_key, axis_key) = match (d.mark, d.value) {
                    (Some(_), _) => (key, None),
                    (None, None) => (None, key),
                    (None, Some(_)) => (key.clone(), key),
                };
                ControlId {
                    event: d.event.map(str::to_string),
                    command_key,
                    axis_key,
                    same: d.value.map(|v| v.same.clone()).unwrap_or_default(),
                }
            }
        }
    }

    /// Its starting categories, key and name: its `[[control_category]]`; from an add-on before format 9, its own controls'.
    pub fn starting_categories(&self) -> Vec<(String, String)> {
        if !self.control_categories.is_empty() {
            return (self.control_categories.iter())
                .map(|c| (c.key.clone(), c.name.clone()))
                .collect();
        }
        let mut found: Vec<(String, String)> = Vec::new();
        for name in self.demos().filter_map(|d| d.category) {
            if !found.iter().any(|(_, n)| n == name) {
                found.push((slug(name), name.into()));
            }
        }
        found
    }

    /// The category a control's name files it in: the first whose words match, else its page's in the catalogue, else
    /// [`OTHER`]. One of the add-on's own says its category itself.
    pub fn rule(&self, name: &str, catalogue: Option<&Catalogue>) -> String {
        let own = self.demo(name).and_then(|d| d.category);
        if let Some(own) = own
            && let Some((key, _)) =
                (self.starting_categories().into_iter()).find(|(_, n)| n.eq_ignore_ascii_case(own))
        {
            return key;
        }
        let by_word =
            (self.control_categories.iter()).find(|c| c.words.iter().any(|w| has_part(name, w)));
        let page = || {
            let c = catalogue?;
            let hit = (c.find(name, Side::Sends)).or_else(|| c.find(name, Side::Values))?;
            let page = &c.categories[hit.category].name;
            (self.control_categories.iter()).find(|c| c.pages.contains(page))
        };
        by_word.or_else(page).map_or(OTHER, |c| &c.key).to_string()
    }

    /// Whether a name takes a value, so it can't be a plain command: one of ours or a variable does, else the catalogue says
    /// it, else the add-on's rule on its name (`AXIS_…`, `…_SET`; the window's pass, point 14).
    pub fn takes_value(&self, name: &str, catalogue: Option<&Catalogue>) -> bool {
        if self.value_named(name).is_some() || self.is_variable(name) {
            return true;
        }
        if let Some(c) = catalogue {
            if c.find(name, Side::Values).is_some() {
                return true;
            }
            if c.find(name, Side::Sends).is_some() {
                return false;
            }
        }
        let first = name.split('_').next().unwrap_or_default();
        (self.value_names.starts.iter()).any(|s| s.eq_ignore_ascii_case(first))
            || self.value_names.parts.iter().any(|p| has_part(name, p))
    }
}

/// Whether `word` is a whole part of `name`, between underscores: a plural and a number after it allowed (`LIGHTS`,
/// `COM1`), never the start of another word (`FLIGHT`, `COMPLETE`). `AP_`: the first part only.
fn has_part(name: &str, word: &str) -> bool {
    let is = |part: &str| {
        let bare = part.trim_end_matches(|c: char| c.is_ascii_digit());
        let word = word.trim_end_matches('_');
        bare.eq_ignore_ascii_case(word)
            || (bare.strip_suffix(['S', 's'])).is_some_and(|b| b.eq_ignore_ascii_case(word))
    };
    let mut parts = name.split('_');
    match word.ends_with('_') {
        true => parts.next().is_some_and(is),
        false => parts.any(is),
    }
}

/// A category's key from its name ("Flight controls": `flight-controls`).
fn slug(name: &str) -> String {
    (name.trim().chars())
        .map(|c| match c.is_ascii_alphanumeric() {
            true => c.to_ascii_lowercase(),
            false => '-',
        })
        .take(64)
        .collect()
}

#[cfg(test)]
mod tests;
