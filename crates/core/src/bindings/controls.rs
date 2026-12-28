//! The controls catalogue's edits on this PC's bindings ([`crate::game::controls`]), one per click of its window: each
//! says whether it changed anything, so home writes and undoes only what did.

use super::Bindings;
use crate::game::addon::{AddonFile, Mark};
use crate::game::catalogue::{Catalogue, Side};
use crate::game::controls::{
    CategoryShown, Control, ControlKind, Controls, MAX_LABEL, OTHER, Origin, USER_PREFIX,
    UserCategory,
};
use crate::game::own::{MAX_OWN, UsedFor, UserValue};
use crate::game::typed::{TypedKind, TypedName, TypedProblem, tidy};

/// Why a category can't have a name: the GUI words it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CategoryProblem {
    /// Nothing typed.
    NoName,
    /// Past [`MAX_LABEL`].
    TooLong,
    /// Another category has it.
    Taken,
}

impl Bindings {
    /// The catalogue's controls, A to Z: the add-on's own few but the removed ones, and this PC's commands.
    pub fn controls(&self, file: &AddonFile, catalogue: Option<&Catalogue>) -> Vec<Control> {
        let mine = self.addon_controls.get(&file.signature);
        let typed = || self.commands_of(&file.signature);
        let mark_of = |id: &str| {
            (typed().find(|t| t.name.eq_ignore_ascii_case(id))).and_then(|t| match t.kind {
                TypedKind::Command(m) => Some(m),
                _ => None,
            })
        };
        let own = || (self.addon_values.get(&file.signature).into_iter()).flatten();
        // One we measured since stays the user's, in their numbers, until they remove theirs.
        let is_own = |d: &crate::game::controls::Demo| own().any(|v| d.is(&v.name));
        let demos = (file.demos())
            .filter(|d| d.is_in(mine) && !is_own(d))
            .map(|d| Control {
                id: d.id(),
                name: d.event.unwrap_or(d.name).into(),
                kind: match (d.mark, d.value) {
                    (Some(mark), _) => ControlKind::Button(mark_of(&d.id()).unwrap_or(mark)),
                    (None, None) => ControlKind::Axis(d.key.into()),
                    (None, Some(_)) => ControlKind::Value(d.key.into()),
                },
                origin: match d.value {
                    Some(v) if !v.start => Origin::Listed,
                    _ => Origin::Demo,
                },
                category: self.category_of(file, catalogue, &d.id()),
            });
        let from_list = |name: &str, side| match catalogue {
            Some(c) if c.find(name, side).is_some() => Origin::Listed,
            _ => Origin::ByHand,
        };
        let values = own().map(|v| Control {
            id: v.name.clone(),
            name: v.name.clone(),
            kind: ControlKind::Own(v.clone()),
            origin: from_list(&v.name, Side::Values),
            category: self.category_of(file, catalogue, &v.name),
        });
        // A line left beside a value of the same name (a hand edit): the value's.
        let is_value = |name: &str| own().any(|v| v.name.eq_ignore_ascii_case(name));
        let plain = |t: &&TypedName| file.demo(&t.name).is_none() && !is_value(&t.name);
        let commands = typed().filter(plain).map(|t| Control {
            id: t.name.clone(),
            name: t.name.clone(),
            kind: ControlKind::Button(mark_of(&t.name).unwrap_or_default()),
            origin: from_list(&t.name, Side::Sends),
            category: self.category_of(file, catalogue, &t.name),
        });
        let mut all: Vec<Control> = demos.chain(values).chain(commands).collect();
        all.sort_by_cached_key(|c| (c.name.to_lowercase(), c.id.clone()));
        all
    }

    /// The categories shown, A to Z by their names, "Other" last: those with a control among `controls`
    /// ([`Self::controls`]), and those the user made, renamed or emptied.
    pub fn control_categories(&self, file: &AddonFile, controls: &[Control]) -> Vec<CategoryShown> {
        let none = Controls::default();
        let mine = self.addon_controls.get(&file.signature).unwrap_or(&none);
        let kept = (mine.categories.iter())
            .filter(|(k, c)| !c.binned && self.label_of(file, k).is_some())
            .map(|(k, _)| k);
        let keys: std::collections::BTreeSet<&String> =
            kept.chain(controls.iter().map(|c| &c.category)).collect();
        let mut shown: Vec<CategoryShown> = (keys.into_iter())
            .map(|key| CategoryShown {
                key: key.clone(),
                label: self.label_of(file, key),
            })
            .collect();
        shown.sort_by_cached_key(|c| {
            let name = c.label.as_deref().unwrap_or_default().to_lowercase();
            (c.key == OTHER, name)
        });
        shown
    }

    /// "Add a control…": a name of the add-on's list or one typed by hand, once per press, in the category its name files it
    /// in. One of the add-on's own that was removed comes back as it was ("Brakes" by its ID). One that takes a number and that
    /// we haven't measured is a value of the user's own, to set up. Refused: its name's problems, already there, or a value
    /// to an add-on that takes none of the user's (before format 11).
    pub fn add_control(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        name: &str,
    ) -> Result<(), Vec<TypedProblem>> {
        self.add_control_for(file, catalogue, name, None)
    }

    /// [`Self::add_control`] from a button's or an axis's menu (`used_for`): a value of the user's own is set up for it already.
    /// For an axis, a name typed by hand is one, whatever its rule says: a plain command drives no axis.
    pub fn add_control_for(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        name: &str,
        used_for: Option<UsedFor>,
    ) -> Result<(), Vec<TypedProblem>> {
        let name = tidy(name);
        if self.own_value(&file.signature, &name).is_some() {
            return Err(vec![TypedProblem::Taken]);
        }
        if let Some(d) = file.demo(&name) {
            // In the catalogue already, or one for old profiles only.
            if d.hidden || d.is_in(self.addon_controls.get(&file.signature)) {
                return Err(vec![TypedProblem::Taken]);
            }
            let mine = self.controls_mut(file);
            mine.removed.retain(|r| !d.is(r));
            self.file_by_rule(file, catalogue, &d.id());
            return Ok(());
        }
        let command = catalogue.is_some_and(|c| c.find(&name, Side::Sends).is_some());
        let for_axis = used_for == Some(UsedFor::Axis) && file.typed_values.is_some() && !command;
        if file.takes_value(&name, catalogue) || for_axis {
            let value = UserValue {
                used_for,
                ..UserValue::new(&name)
            };
            return self.add_own_value(file, catalogue, value);
        }
        // As the add-on's list spells it.
        let listed =
            catalogue.and_then(|c| Some(c.entry(c.find(&name, Side::Sends)?).name.clone()));
        let name = listed.unwrap_or(name);
        let typed = TypedName::new(&name, None, TypedKind::Command(Mark::OneShot));
        self.put_typed(file, typed, None)?;
        self.file_by_rule(file, catalogue, &name);
        Ok(())
    }

    /// A value of the user's own with its settings so far (a profile's copy: "Add to my catalogue"), filed as any control.
    pub fn add_own_value(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        mut value: UserValue,
    ) -> Result<(), Vec<TypedProblem>> {
        if file.typed_values.is_none() {
            return Err(vec![TypedProblem::TakesValue]);
        }
        // As the add-on's list spells it.
        if let Some(c) = catalogue
            && let Some(hit) = c.find(&value.name, Side::Values)
        {
            value.name = c.entry(hit).name.clone();
        }
        let name = &value.name;
        let mut problems = value.name_problems();
        // The add-on's keys, and a command of the user's by this name (a line from before).
        if file.sends_by(name)
            || self
                .commands_of(&file.signature)
                .any(|t| t.name.eq_ignore_ascii_case(name))
        {
            problems.push(TypedProblem::Taken);
        }
        let there = self.addon_values.get(&file.signature).map_or(0, Vec::len);
        if there >= MAX_OWN {
            problems.push(TypedProblem::TooMany);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        self.file_by_rule(file, catalogue, &value.name);
        (self.addon_values.entry(file.signature.clone()))
            .or_default()
            .push(value);
        Ok(())
    }

    /// Controls removed from the catalogue, by their IDs: one of the add-on's own stays gone through its updates. What uses
    /// them keeps working (a profile has its own copy). Their categories stay, emptied.
    pub fn remove_controls(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        ids: &[String],
    ) -> bool {
        let mut changed = false;
        for c in self.picked(file, catalogue, ids) {
            self.keep_category(file, &c.category);
            self.drop_command(&file.signature, &c.id);
            if let Some(list) = self.addon_values.get_mut(&file.signature) {
                list.retain(|v| !v.name.eq_ignore_ascii_case(&c.id));
                if list.is_empty() {
                    self.addon_values.remove(&file.signature);
                }
            }
            self.unplace(file, &c.id);
            let mine = self.controls_mut(file);
            if c.origin == Origin::Demo {
                mine.removed.insert(c.id);
            }
            changed = true;
        }
        changed
    }

    /// "Move to…": controls put in `category`, by the user's hand: they stay there, through updates too.
    pub fn move_controls(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        ids: &[String],
        category: &str,
    ) -> bool {
        if category != OTHER && self.label_of(file, category).is_none() {
            return false;
        }
        let mut changed = false;
        for c in self.picked(file, catalogue, ids) {
            if c.category != category {
                self.keep_category(file, &c.category);
                self.place(file, &c.id, category);
                changed = true;
            }
        }
        if changed {
            self.keep_category(file, category);
        }
        changed
    }

    /// How a control acts, picked in its settings. The add-on's own way again: its line goes, so it follows the add-on's
    /// updates (K14). Not for one with nothing to pick, nor a way its game doesn't take.
    pub fn set_control_mark(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        id: &str,
        mark: Mark,
    ) -> bool {
        let Some(c) = self.picked(file, catalogue, &[id.into()]).pop() else {
            return false;
        };
        if c.kind == ControlKind::Button(mark)
            || !c.picks_its_mark(file)
            || !file.command_ways.contains(&mark)
        {
            return false;
        }
        if file.demo(&c.id).is_some_and(|d| d.mark == Some(mark)) {
            return self.drop_command(&file.signature, &c.id);
        }
        let kind = TypedKind::Command(mark);
        self.addon_color(&file.signature);
        let list = self.addon_typed.entry(file.signature.clone()).or_default();
        let same = |t: &&mut TypedName| t.kind.is_command() && t.name.eq_ignore_ascii_case(&c.id);
        match list.iter_mut().find(same) {
            Some(t) => t.kind = kind,
            None => list.push(TypedName::new(&c.id, None, kind)),
        }
        true
    }

    /// "New category": its key. The name of one of the add-on's that isn't shown (binned, or nothing in it yet) brings that
    /// one back, new controls filing there again; one binned takes back its controls from "Other", those their names file
    /// there (else it comes back empty). `other`: what the GUI calls [`OTHER`], a name taken.
    pub fn new_category(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        label: &str,
        other: &str,
    ) -> Result<String, CategoryProblem> {
        let label = tidy(label);
        self.label_free(file, catalogue, &label, None, other)?;
        let theirs = (file.starting_categories().into_iter())
            .find(|(_, name)| name.eq_ignore_ascii_case(&label))
            // Renamed by the user, it is another one now.
            .filter(|(key, _)| {
                (self.addon_controls.get(&file.signature))
                    .and_then(|m| m.categories.get(key))
                    .is_none_or(|c| c.binned || c.label.is_none())
            });
        if let Some((key, _)) = theirs {
            let mine = self.controls_mut(file);
            let was = (mine.categories).insert(key.clone(), UserCategory::default());
            if was.is_some_and(|c| c.binned) {
                let back: Vec<String> = (self.controls(file, catalogue).into_iter())
                    .filter(|c| c.category == OTHER && file.rule(&c.id, catalogue) == key)
                    .map(|c| c.id)
                    .collect();
                for id in back {
                    self.place(file, &id, &key);
                }
            }
            return Ok(key);
        }
        let mine = self.controls_mut(file);
        let key = (1..)
            .map(|n| format!("{USER_PREFIX}{n}"))
            .find(|k| !mine.categories.contains_key(k) && !mine.placed.values().any(|p| p == k))
            .unwrap_or_default();
        let new = UserCategory {
            label: Some(label),
            binned: false,
        };
        mine.categories.insert(key.clone(), new);
        Ok(key)
    }

    /// A category renamed, its label only: its key stays, so new controls still file there. Whether it changed.
    pub fn rename_category(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        key: &str,
        label: &str,
        other: &str,
    ) -> Result<bool, CategoryProblem> {
        let label = tidy(label);
        let was = self.label_of(file, key);
        // "Other" is SideStick's word, in the user's language.
        if key == OTHER || was.is_none() || was.as_ref() == Some(&label) {
            return Ok(false);
        }
        self.label_free(file, catalogue, &label, Some(key), other)?;
        let theirs = (file.starting_categories().iter()).any(|(k, n)| k == key && *n == label);
        let new = UserCategory {
            label: (!theirs).then_some(label),
            binned: false,
        };
        self.controls_mut(file).categories.insert(key.into(), new);
        Ok(true)
    }

    /// A category binned: its controls go back to the one their name files them in, or to "Other" when that's this one.
    pub fn bin_category(
        &mut self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        key: &str,
    ) -> bool {
        if key == OTHER || self.label_of(file, key).is_none() {
            return false;
        }
        let inside: Vec<String> = (self.controls(file, catalogue).into_iter())
            .filter(|c| c.category == key)
            .map(|c| c.id)
            .collect();
        let theirs = file.starting_categories().iter().any(|(k, _)| k == key);
        let mine = self.controls_mut(file);
        match theirs {
            true => {
                let gone = UserCategory {
                    label: None,
                    binned: true,
                };
                mine.categories.insert(key.into(), gone);
            }
            false => {
                mine.categories.remove(key);
            }
        }
        for id in inside {
            self.file_by_rule(file, catalogue, &id);
        }
        true
    }

    /// Its category now: the one written for it while it's there, else its rule's.
    fn category_of(&self, file: &AddonFile, catalogue: Option<&Catalogue>, id: &str) -> String {
        let demo = file.demo(id);
        let is = |k: &str| k.eq_ignore_ascii_case(id) || demo.is_some_and(|d| d.is(k));
        let written = (self.addon_controls.get(&file.signature)).and_then(|m| m.place_where(is));
        match written {
            Some(c) if c == OTHER || self.label_of(file, c).is_some() => c.into(),
            _ => self.rule_of(file, catalogue, id),
        }
    }

    /// The category a control's name files it in on this PC: the add-on's rule, "Other" for a binned one.
    fn rule_of(&self, file: &AddonFile, catalogue: Option<&Catalogue>, id: &str) -> String {
        let key = file.rule(id, catalogue);
        match self.label_of(file, &key) {
            Some(_) => key,
            None => OTHER.into(),
        }
    }

    /// `id` written in its rule's category, which shows from now on.
    fn file_by_rule(&mut self, file: &AddonFile, catalogue: Option<&Catalogue>, id: &str) {
        let key = self.rule_of(file, catalogue, id);
        self.keep_category(file, &key);
        self.place(file, id, &key);
    }

    /// `id` written in `category`, nothing left under another name of its own.
    fn place(&mut self, file: &AddonFile, id: &str, category: &str) {
        self.unplace(file, id);
        let mine = self.controls_mut(file);
        mine.placed.insert(id.into(), category.into());
    }

    /// Nothing written for `id` any more, by any name it goes by.
    fn unplace(&mut self, file: &AddonFile, id: &str) {
        let demo = file.demo(id);
        let is = |k: &str| k.eq_ignore_ascii_case(id) || demo.is_some_and(|d| d.is(k));
        self.controls_mut(file).placed.retain(|k, _| !is(k));
    }

    /// A category's name now; None: [`OTHER`], binned, or one nobody knows (a hand edit, an add-on's update).
    fn label_of(&self, file: &AddonFile, key: &str) -> Option<String> {
        let mine = (self.addon_controls.get(&file.signature)).and_then(|m| m.categories.get(key));
        if mine.is_some_and(|c| c.binned) || key == OTHER {
            return None;
        }
        (mine.and_then(|c| c.label.clone())).or_else(|| {
            (file.starting_categories().into_iter())
                .find(|(k, _)| k == key)
                .map(|(_, name)| name)
        })
    }

    /// Whether a category shown may take this name (`but`: itself, renamed).
    fn label_free(
        &self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        label: &str,
        but: Option<&str>,
        other: &str,
    ) -> Result<(), CategoryProblem> {
        if label.is_empty() {
            return Err(CategoryProblem::NoName);
        }
        if label.chars().count() > MAX_LABEL {
            return Err(CategoryProblem::TooLong);
        }
        let shown = self.control_categories(file, &self.controls(file, catalogue));
        let mut names = (shown.iter())
            .filter(|c| Some(c.key.as_str()) != but)
            .filter_map(|c| c.label.as_deref())
            .chain([other]);
        // One of the add-on's not shown yet: a control filing there later would make two of one name.
        let theirs = file.starting_categories();
        let hidden = but.is_some()
            && (theirs.iter()).any(|(k, n)| Some(k.as_str()) != but && same_label(n, label));
        match hidden || names.any(|n| same_label(n, label)) {
            true => Err(CategoryProblem::Taken),
            false => Ok(()),
        }
    }

    /// A category that shows even with nothing in it, until it's binned.
    fn keep_category(&mut self, file: &AddonFile, key: &str) {
        if key != OTHER {
            let mine = self.controls_mut(file);
            mine.categories.entry(key.into()).or_default();
        }
    }

    /// The controls of these IDs.
    fn picked(
        &self,
        file: &AddonFile,
        catalogue: Option<&Catalogue>,
        ids: &[String],
    ) -> Vec<Control> {
        (self.controls(file, catalogue).into_iter())
            .filter(|c| ids.iter().any(|id| id.eq_ignore_ascii_case(&c.id)))
            .collect()
    }

    /// This PC's commands of an add-on.
    fn commands_of(&self, signature: &str) -> impl Iterator<Item = &TypedName> {
        (self.addon_typed.get(signature).into_iter().flatten()).filter(|t| t.kind.is_command())
    }

    /// A command's line gone; whether it had one.
    fn drop_command(&mut self, signature: &str, id: &str) -> bool {
        let name = (self.commands_of(signature))
            .find(|t| t.name.eq_ignore_ascii_case(id))
            .map(|t| t.name.clone());
        name.is_some_and(|n| self.remove_typed(signature, &n))
    }

    /// An add-on's part of the catalogue, its table given a color if it has none (so it's written).
    fn controls_mut(&mut self, file: &AddonFile) -> &mut Controls {
        self.addon_color(&file.signature);
        (self.addon_controls.entry(file.signature.clone())).or_default()
    }
}

/// Two names the user would read as one.
fn same_label(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

#[cfg(test)]
mod tests;
