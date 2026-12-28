//! Editing the game state layer from the GUI (IDEAS.md "The game state layer", point 6; sketch
//! `docs/gui/game-states-tab.html`): what only a config has. A config is a mode: its rename,
//! color and delete are the mode tree's own ([`crate::mode_edit`]). Here: a new config, its place in the list (the
//! priority) and its entries (what it's used for). Each call is one change, checked, saved and kept for Ctrl+Z as
//! any other edit.
//!
//! Configs are numbered by their place ([`ModeId::game_state`]): moving or deleting one renumbers every reference.
//! The engine follows a live edit by the modes' hidden IDs (`eval::edit`), so it needs nothing more.

use std::collections::BTreeSet;

use crate::game::GameInput;
use crate::input::InputRef;
use crate::mode_edit::ModeError;
use crate::profile::{GameState, Mode, ModeId, Profile};

impl Profile {
    fn config_index(&self, config: ModeId) -> Result<usize, ModeError> {
        (config.0.checked_sub(ModeId::game_state(0).0))
            .filter(|&i| config.is_game_state() && i < self.game_states.len())
            .ok_or(ModeError::NoSuchMode)
    }

    /// A new config, last in the list (the lowest priority), used for nothing yet: named `name`, or `name 2`, … if
    /// taken; its color the first free one, written down so a move never shifts it.
    pub fn add_game_state(&mut self, name: &str) -> Result<ModeId, ModeError> {
        if name.trim().is_empty() {
            return Err(ModeError::BadName);
        }
        let name = self.free_mode_name(name.trim());
        let color = self.free_mode_color();
        let id = self.new_id();
        self.game_states.push(GameState {
            mode: Mode {
                id,
                name,
                parent: ModeId::DEFAULT,
                color: Some(color),
            },
            used_for: Vec::new(),
        });
        Ok(ModeId::game_state(self.game_states.len() - 1))
    }

    /// Moves a config to place `to` in the list (0: the top, the highest priority; past the end: the last).
    pub fn move_game_state(&mut self, config: ModeId, to: usize) -> Result<(), ModeError> {
        let from = self.config_index(config)?;
        let to = to.min(self.game_states.len() - 1);
        if from == to {
            return Ok(());
        }
        let place = |m: ModeId| m.0 - ModeId::game_state(0).0;
        self.keep_colors();
        let moved = self.game_states.remove(from);
        self.game_states.insert(to, moved);
        self.renumber_configs(|m| {
            let i = place(m);
            ModeId::game_state(match i {
                i if i == from => to,
                i if from < to && i > from && i <= to => i - 1,
                i if to < from && i >= to && i < from => i + 1,
                i => i,
            })
        });
        Ok(())
    }

    /// Where a config's entry is, by its content (any order): the GUI names an entry as it was opened, never by a place
    /// that may have moved meanwhile.
    pub fn find_game_state_entry(&self, config: ModeId, entry: &[InputRef]) -> Option<usize> {
        let c = self.config_index(config).ok()?;
        let mut row = entry.to_vec();
        row.sort();
        row.dedup();
        self.game_states[c].used_for.iter().position(|r| *r == row)
    }

    /// Sets a config's entry `at` (None: a new one, last) to `entry`, the add-on's state values that must all be
    /// true together. An empty `entry` removes entry `at` (the conditions editor's Done with none left). An entry the
    /// same as another of the config's is one: it goes. Refused: an input that isn't a game
    /// state's value, two games in one entry, a state twice (the file couldn't say it; `GameState::used_for`).
    pub fn set_game_state_entry(
        &mut self,
        config: ModeId,
        at: Option<usize>,
        entry: &[InputRef],
    ) -> Result<(), ModeError> {
        let c = self.config_index(config)?;
        if at.is_some_and(|i| i >= self.game_states[c].used_for.len()) {
            return Err(ModeError::NoSuchEntry);
        }
        let mut row: Vec<InputRef> = entry.to_vec();
        row.sort();
        row.dedup();
        let mut games = BTreeSet::new();
        let mut states = BTreeSet::new();
        for &input in &row {
            match self.game_name(input) {
                Some((_, GameInput::State { state, .. })) if states.insert(state) => {
                    games.insert(input.device);
                }
                _ => return Err(ModeError::BadEntry),
            }
        }
        if games.len() > 1 {
            return Err(ModeError::BadEntry);
        }
        let rows = &mut self.game_states[c].used_for;
        match at {
            None if row.is_empty() => {}
            None if rows.contains(&row) => {}
            None => rows.push(row),
            Some(i)
                if row.is_empty() || rows.iter().enumerate().any(|(j, r)| j != i && *r == row) =>
            {
                rows.remove(i);
            }
            Some(i) => rows[i] = row,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
