//! Editing the mode tree from the GUI (DESIGN.md "GUI", the mode tree editor; EDGE_CASES M13): add a mode
//! (a sibling or a child), rename it, move it under another parent, make it the start mode, pick its color,
//! delete it. Each call is one change to the profile: the controller checks, saves and keeps it for Ctrl+Z, as
//! any other edit. The counts the side panel shows ("Changes 5 inputs on 2 devices", "Switched by 2 inputs")
//! and what a delete takes with it are read here too.
//!
//! Modes are numbered by their place (`ModeId(i + 1)` is `modes[i]`): adding one in the middle or deleting one
//! renumbers every reference (stacks, switches, conditions, LEDs, merges, parents, the start mode). The engine
//! follows a live edit by the modes' hidden IDs (`eval::edit`), so it needs nothing more.

use std::collections::BTreeSet;
use std::fmt;

use crate::condition::Test;
use crate::input::{DeviceId, InputRef};
use crate::led::Color;
use crate::profile::{ActionKind, MODE_PALETTE, Mode, ModeId, Profile, Switch, zone_of};

/// Why a mode edit couldn't be made. On an error, the profile is as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ModeError {
    NoSuchMode,
    /// The default mode is the root: it can't be moved, deleted or given a sibling.
    IsDefault,
    /// A name empty, or another mode's (case aside), "Default" included.
    BadName,
    /// Onto itself or one of its descendants: the tree would loop.
    Loop,
    /// A game state's config where only a mode of the tree goes: it has no place in the tree (flat, its parent the
    /// default mode).
    GameState,
    /// A config's entry that isn't there.
    NoSuchEntry,
    /// An entry that can't be told: an input that isn't a game state's value, two games, a state twice.
    BadEntry,
}

impl fmt::Display for ModeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchMode => "no such mode",
            Self::IsDefault => "the default mode is the root of the tree",
            Self::BadName => "a mode needs a name of its own",
            Self::Loop => "a mode can't go under itself or one of its own modes",
            Self::GameState => "a game state isn't in the mode tree",
            Self::NoSuchEntry => "no such entry",
            Self::BadEntry => "an entry holds one game's states, each at most once",
        })
    }
}

impl std::error::Error for ModeError {}

/// What deleting a mode takes with it, for the question (EDGE_CASES M13). Read before with
/// [`Profile::delete_report`], returned again by [`Profile::delete_mode`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeleteReport {
    /// Its children, moving up to `parent`.
    pub children: Vec<ModeId>,
    pub parent: ModeId,
    /// The inputs it has stacks for (they go).
    pub inputs: usize,
    /// The zones defined only in it (they go, with their stacks in every mode).
    pub zones: usize,
    /// The switch actions to it, in any stack.
    pub switches: usize,
    /// The "mode is active" conditions on it.
    pub conditions: usize,
    /// The LED colors it paints.
    pub leds: usize,
    /// It was the start mode: its parent starts instead.
    pub was_start: bool,
}

impl Profile {
    /// A mode of the tree or a game state's config (a config is a mode: rename, color, delete apply the same).
    fn mode(&self, id: ModeId) -> Result<&Mode, ModeError> {
        if id == ModeId::DEFAULT {
            return Err(ModeError::IsDefault);
        }
        self.mode_entry(id).ok_or(ModeError::NoSuchMode)
    }

    fn mode_mut(&mut self, id: ModeId) -> Result<&mut Mode, ModeError> {
        self.mode(id)?;
        Ok(if id.is_game_state() {
            &mut self.game_states[id.0 - ModeId::game_state(0).0].mode
        } else {
            &mut self.modes[id.0 - 1]
        })
    }

    /// A mode of the tree, not a config: the tree's own edits (move, a sibling).
    fn tree_mode(&self, id: ModeId) -> Result<&Mode, ModeError> {
        if id.is_game_state() {
            return Err(ModeError::GameState);
        }
        self.mode(id)
    }

    fn mode_exists(&self, id: ModeId) -> bool {
        id.0 <= self.modes.len()
    }

    /// A mode's children, in the profile's order (the tree's left to right).
    pub fn mode_children(&self, id: ModeId) -> Vec<ModeId> {
        (0..self.modes.len())
            .filter(|&i| self.modes[i].parent == id)
            .map(|i| ModeId(i + 1))
            .collect()
    }

    /// Whether a name can be given to `mode` (None: a new one): not empty, no other mode's, a config's included (one
    /// set of names: they're listed together, "is active", home, the session log).
    pub fn mode_name_free(&self, name: &str, mode: Option<ModeId>) -> bool {
        let tree = (self.modes.iter().enumerate()).map(|(i, m)| (ModeId(i + 1), m));
        let configs =
            (self.game_states.iter().enumerate()).map(|(i, g)| (ModeId::game_state(i), &g.mode));
        let others = (tree.chain(configs))
            .filter(|&(id, _)| Some(id) != mode)
            .map(|(_, m)| m.name.as_str());
        crate::name_free(name, others.chain([crate::profile::DEFAULT_MODE_NAME]))
    }

    /// `base` if no mode has it, else `base 2`, `base 3`, … (a new mode's name, from the GUI's own words).
    pub fn free_mode_name(&self, base: &str) -> String {
        (1..)
            .map(|n| match n {
                1 => base.to_string(),
                n => format!("{base} {n}"),
            })
            .find(|name| self.mode_name_free(name, None))
            .unwrap_or_default()
    }

    /// The first palette color no mode shows (the default mode and the configs included), else the next by count.
    pub fn free_mode_color(&self) -> Color {
        let used: Vec<Color> = (0..=self.modes.len())
            .map(ModeId)
            .chain(self.game_state_ids())
            .map(|m| self.mode_color(m))
            .collect();
        let count = self.modes.len() + self.game_states.len() + 1;
        MODE_PALETTE
            .iter()
            .copied()
            .find(|c| !used.contains(c))
            .unwrap_or(MODE_PALETTE[count % MODE_PALETTE.len()])
    }

    /// Writes down every mode's and config's color still taken from the palette by place, before a change of
    /// places would shift it.
    pub(crate) fn keep_colors(&mut self) {
        for i in 0..self.modes.len() {
            if self.modes[i].color.is_none() {
                self.modes[i].color = Some(self.mode_color(ModeId(i + 1)));
            }
        }
        for i in 0..self.game_states.len() {
            if self.game_states[i].mode.color.is_none() {
                self.game_states[i].mode.color = Some(self.mode_color(ModeId::game_state(i)));
            }
        }
    }

    /// Adds a mode under `parent`, placed right after `after` (a sibling's "+"), else after `parent`'s last child
    /// (a child's "+"). Its color is the first free one, written down so a delete never shifts it.
    pub fn add_mode(
        &mut self,
        parent: ModeId,
        after: Option<ModeId>,
        name: &str,
    ) -> Result<ModeId, ModeError> {
        if !self.mode_exists(parent) {
            return Err(ModeError::NoSuchMode);
        }
        if !self.mode_name_free(name, None) {
            return Err(ModeError::BadName);
        }
        let after = match after {
            Some(a) => {
                if self.tree_mode(a)?.parent != parent {
                    return Err(ModeError::NoSuchMode);
                }
                a
            }
            None => self.mode_children(parent).last().copied().unwrap_or(parent),
        };
        // `after` is ModeId(k): the new mode goes to modes[k], ModeId(k + 1); those from there shift by one.
        let new = ModeId(after.0 + 1);
        let color = self.free_mode_color();
        // Keep the others' colors too: those from the palette by place would shift.
        self.keep_colors();
        self.renumber_modes(|m| if m >= new { ModeId(m.0 + 1) } else { m });
        let id = self.new_id();
        self.modes.insert(
            new.0 - 1,
            Mode {
                id,
                name: name.trim().to_string(),
                parent,
                color: Some(color),
            },
        );
        Ok(new)
    }

    pub fn rename_mode(&mut self, mode: ModeId, name: &str) -> Result<(), ModeError> {
        self.mode(mode)?;
        if !self.mode_name_free(name, Some(mode)) {
            return Err(ModeError::BadName);
        }
        self.mode_mut(mode)?.name = name.trim().to_string();
        Ok(())
    }

    /// Whether `mode` can be dropped onto `parent` (the drop target lights up): not the default mode, not onto
    /// itself or its descendants, not onto its own parent (nothing would change).
    pub fn can_move_mode(&self, mode: ModeId, parent: ModeId) -> bool {
        self.tree_mode(mode).is_ok_and(|m| m.parent != parent)
            && self.mode_exists(parent)
            && !self.mode_is_within(parent, mode)
    }

    /// Makes `mode` a child of `parent` (its own children come along). Its place among its new siblings follows
    /// the profile's order, which doesn't change.
    pub fn move_mode(&mut self, mode: ModeId, parent: ModeId) -> Result<(), ModeError> {
        self.tree_mode(mode)?;
        if !self.mode_exists(parent) {
            return Err(ModeError::NoSuchMode);
        }
        if self.mode_is_within(parent, mode) {
            return Err(ModeError::Loop);
        }
        self.modes[mode.0 - 1].parent = parent;
        Ok(())
    }

    pub fn set_start_mode(&mut self, mode: ModeId) -> Result<(), ModeError> {
        if !self.mode_exists(mode) {
            return Err(ModeError::NoSuchMode);
        }
        self.start_mode = mode;
        Ok(())
    }

    pub fn set_mode_color(&mut self, mode: ModeId, color: Color) -> Result<(), ModeError> {
        self.mode_mut(mode)?.color = Some(color);
        Ok(())
    }

    /// "Changes N inputs on M devices": the inputs the mode has its own stacks for, and the physical devices
    /// they're on (a zone on its axis's device, a merge on its two sources').
    pub fn mode_changes(&self, mode: ModeId) -> (usize, usize) {
        let inputs: BTreeSet<InputRef> = self
            .stacks
            .iter()
            .filter(|s| s.mode == mode)
            .map(|s| s.input)
            .collect();
        let devices: BTreeSet<DeviceId> = inputs
            .iter()
            .flat_map(|&i| self.physical_devices(i))
            .collect();
        (inputs.len(), devices.len())
    }

    /// The devices behind an input: its own, a zone's axis's, a merge's sources', a stepped axis's buttons'.
    fn physical_devices(&self, input: InputRef) -> Vec<DeviceId> {
        if !input.device.is_virtual() {
            return vec![input.device];
        }
        if let Some(z) = zone_of(input) {
            return self
                .stacks
                .iter()
                .filter(|s| {
                    s.actions
                        .iter()
                        .any(|a| matches!(&a.kind, ActionKind::Zone(d) if d.zone == z))
                })
                .flat_map(|s| self.physical_devices(s.input))
                .collect();
        }
        (self.sources(input).iter()).map(|i| i.device).collect()
    }

    /// "Switched by N inputs": the inputs with a switch action to the mode (hard, temporary or toggle).
    pub fn mode_switched_by(&self, mode: ModeId) -> usize {
        self.stacks
            .iter()
            .filter(|s| s.actions.iter().any(|a| switches_to(&a.kind, mode)))
            .map(|s| s.input)
            .collect::<BTreeSet<_>>()
            .len()
    }

    /// What deleting `mode` would take with it (the question's counts).
    pub fn delete_report(&self, mode: ModeId) -> Result<DeleteReport, ModeError> {
        let parent = self.mode(mode)?.parent;
        let mut after = self.clone();
        let zones = after.delete_mode_inner(mode, parent);
        Ok(DeleteReport {
            children: self.mode_children(mode),
            parent,
            inputs: self.mode_changes(mode).0,
            zones,
            switches: self
                .stacks
                .iter()
                .flat_map(|s| &s.actions)
                .filter(|a| switches_to(&a.kind, mode))
                .count(),
            conditions: self
                .conditions()
                .filter(|(_, c)| c.test == Test::ModeActive(mode))
                .count(),
            leds: self.mode_leds.iter().filter(|l| l.mode == mode).count(),
            was_start: self.start_mode == mode,
        })
    }

    /// Deletes `mode` (EDGE_CASES M13): its children move up to its parent; its stacks go (a zone defined only there with
    /// them), the switches to it (a stack left empty dies, as any stack), the "mode is active" conditions on it, its LED
    /// colors and its merges' switches; the start mode falls back to its parent. A condition reading a zone that goes
    /// turns broken, as for any zone deleted (C13).
    pub fn delete_mode(&mut self, mode: ModeId) -> Result<DeleteReport, ModeError> {
        let report = self.delete_report(mode)?;
        self.delete_mode_inner(mode, report.parent);
        Ok(report)
    }

    /// Returns how many zones went.
    fn delete_mode_inner(&mut self, mode: ModeId, parent: ModeId) -> usize {
        let members = self.members();
        for m in &mut self.modes {
            if m.parent == mode {
                m.parent = parent;
            }
        }
        if self.start_mode == mode {
            self.start_mode = parent;
        }
        // The zones its stacks define, before they go.
        let defined: BTreeSet<usize> = self
            .stacks
            .iter()
            .filter(|s| s.mode == mode)
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Zone(z) => Some(z.zone),
                _ => None,
            })
            .collect();
        self.stacks.retain(|s| s.mode != mode);
        // The switches to it: a stack they leave empty dies (one empty on purpose, "New", stays), and a zone left
        // with no stack is a dead zone (DESIGN.md "Editing across modes" (f)).
        let mut candidates = defined;
        let mut emptied = Vec::new();
        for s in &mut self.stacks {
            let before = s.actions.len();
            s.actions.retain(|a| !switches_to(&a.kind, mode));
            let dies = s.actions.len() < before && s.actions.is_empty();
            if dies {
                candidates.extend(zone_of(s.input));
            }
            emptied.push(dies);
        }
        let mut i = 0;
        self.stacks.retain(|_| {
            i += 1;
            !emptied[i - 1]
        });
        // Every list, the shared conditions' too (else a linked action's copy comes back at the next sync, and the
        // renumbering below moves it onto another mode).
        let lists = (self.stacks.iter_mut())
            .flat_map(|s| {
                std::iter::once(&mut s.when).chain(s.actions.iter_mut().map(|a| &mut a.when))
            })
            .chain(self.shared.iter_mut().map(|s| &mut s.when));
        for when in lists {
            when.list.retain(|c| c.test != Test::ModeActive(mode));
            // The light goes with the last condition.
            if when.list.is_empty() {
                when.clear_light();
            }
        }
        self.mode_leds.retain(|l| l.mode != mode);
        for switches in self.mode_switches_mut() {
            switches.retain(|(x, _)| *x != mode);
        }
        // Highest first: dropping a zone renumbers those after it.
        let zones_before = self.zones.len();
        for &z in candidates.iter().rev() {
            self.drop_dead_zone(z);
            self.drop_zone_if_unused(z);
        }
        self.keep_read_devices(&members);
        let zones = zones_before - self.zones.len();
        // The colors from the palette by place would shift: keep them.
        self.keep_colors();
        if mode.is_game_state() {
            self.game_states.remove(mode.0 - ModeId::game_state(0).0);
            self.renumber_configs(|m| if m > mode { ModeId(m.0 - 1) } else { m });
        } else {
            self.modes.remove(mode.0 - 1);
            self.renumber_modes(|m| if m > mode { ModeId(m.0 - 1) } else { m });
        }
        // A shared condition emptied goes, its stacks gone with the mode unlink it.
        self.sync_shared();
        zones
    }

    /// Rewrites every reference to a mode of the tree through `map` (adding or deleting a mode in the middle). A game
    /// state's config keeps its number (numbered apart, `ModeId::game_state`).
    fn renumber_modes(&mut self, map: impl Fn(ModeId) -> ModeId) {
        self.renumber(|m| if m.is_game_state() { m } else { map(m) });
    }

    /// Rewrites every reference to a game state's config through `map` (deleting or moving one: they're numbered by
    /// place, their order the priority). The tree's modes keep theirs.
    pub(crate) fn renumber_configs(&mut self, map: impl Fn(ModeId) -> ModeId) {
        self.renumber(|m| if m.is_game_state() { map(m) } else { m });
    }

    /// Rewrites every mode reference through `map`.
    fn renumber(&mut self, map: impl Fn(ModeId) -> ModeId) {
        for m in &mut self.modes {
            m.parent = map(m.parent);
        }
        self.start_mode = map(self.start_mode);
        for s in &mut self.stacks {
            s.mode = map(s.mode);
            for a in &mut s.actions {
                if let ActionKind::Switch(
                    Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m),
                ) = &mut a.kind
                {
                    *m = map(*m);
                }
            }
        }
        for c in self.conditions_mut() {
            if let Test::ModeActive(m) = &mut c.test {
                *m = map(*m);
            }
        }
        for l in &mut self.mode_leds {
            l.mode = map(l.mode);
        }
        for (x, _) in self.mode_switches_mut().flatten() {
            *x = map(*x);
        }
    }
}

fn switches_to(kind: &ActionKind, mode: ModeId) -> bool {
    matches!(kind, ActionKind::Switch(Switch::Hard(m) | Switch::Temporary(m) | Switch::Toggle(m)) if *m == mode)
}

#[cfg(test)]
mod tests;
