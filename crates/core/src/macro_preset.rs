//! Macro presets (DESIGN.md "The stack editor", point 9): a macro is its button's own by default; "Save as preset" names
//! it and shares it **on this PC** (one file each in the presets folder's `macros\`), "Load preset" picks one in any
//! profile, a linked macro follows every edit of its preset, "Detach" makes it the button's own again. The repeat stays
//! the button's.
//!
//! **How it's kept**: as every kind, in [`crate::preset_store`] (a linked action holds the preset's ID,
//! [`ActionKind::Macro`]'s `preset`, and once mounted at load a copy of its steps, so the evaluator and the checks
//! read a macro as before; a deleted preset's file goes to `macros\deleted\`, a link to it still loads from there).
//! A macro's own: a preset missing at load leaves its buttons doing nothing (an orange finding, Switch on not
//! refused), and a loop through a preset is only seen once its steps are in.

use crate::macros::Macro;
use crate::preset::Presets;
use crate::preset_store::{self, PresetError, PresetId, PresetKind, PresetLink};
use crate::profile::{Action, ActionKind, Profile};

/// A named macro: its steps. The repeat stays each button's.
#[derive(Debug, Clone, PartialEq)]
pub struct MacroPreset {
    /// Fixed for life ([`PresetId`]); the nil one only between reading a file with none and the store's load.
    pub id: PresetId,
    /// Unique on this PC, case aside.
    pub name: String,
    pub steps: Macro,
}

impl PresetKind for MacroPreset {
    const WHAT: &'static str = "macro preset";
    const KIND: &'static str = "macros";
    fn id(&self) -> PresetId {
        self.id
    }
    fn name(&self) -> &str {
        &self.name
    }
    fn set_id(&mut self, id: PresetId) {
        self.id = id;
    }
    fn set_name(&mut self, name: String) {
        self.name = name;
    }
    fn link(action: &Action) -> Option<&PresetLink> {
        match &action.kind {
            ActionKind::Macro { preset, .. } => preset.as_ref(),
            _ => None,
        }
    }
    fn slots(action: &mut Action) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        match &mut action.kind {
            ActionKind::Macro {
                preset, was_preset, ..
            } => Some((preset, was_preset)),
            _ => None,
        }
    }
    /// Its steps; the repeat stays the button's.
    fn put(&self, profile: &mut Profile, s: usize, a: usize) {
        if let Some(ActionKind::Macro { steps, .. }) = (profile.stacks.get_mut(s))
            .and_then(|st| st.actions.get_mut(a))
            .map(|a| &mut a.kind)
        {
            *steps = self.steps.clone();
        }
    }
    fn from_action(
        profile: &Profile,
        s: usize,
        a: usize,
        id: PresetId,
        name: &str,
    ) -> Result<Self, PresetError> {
        match (profile.stacks.get(s))
            .and_then(|st| st.actions.get(a))
            .map(|a| &a.kind)
        {
            Some(ActionKind::Macro { steps, .. }) => Ok(Self {
                id,
                name: name.to_string(),
                steps: steps.clone(),
            }),
            _ => Err(PresetError::WrongAction),
        }
    }
    /// Missing: the button does nothing (no steps of its own run in its place).
    fn when_missing(action: &mut Action) {
        if let ActionKind::Macro { steps, .. } = &mut action.kind {
            *steps = Macro::default();
        }
    }
}

/// Mounts the macro presets a profile uses ([`preset_store::mount`]). Returns what's missing, with where (those buttons
/// do nothing), and a loop through a preset: it shows only once its steps are in (the parse saw none); said, never
/// run forever (a macro already running doesn't start again, Q1).
pub fn mount(profile: &mut Profile, presets: &Presets) -> Vec<String> {
    let mut problems = preset_store::mount(profile, &presets.macros);
    // A preset's waits linked to the game, read in this profile (IDEAS.md "The waits on the game").
    profile.number_waits();
    problems.extend(
        (profile.validate().into_iter())
            .filter(|e| matches!(e, crate::profile::ProfileError::MacroLoop { .. }))
            .map(|e| e.to_string()),
    );
    problems
}

#[cfg(test)]
mod tests;
