//! Axis presets (DESIGN.md "Axis presets"): a named axis setup, each in its own file, that profiles use by
//! reference, like a plugin. A preset is only edited as a whole; an axis that needs something else gets a
//! copy of it ([`crate::preset_store::detach_all`]), and a copy can become a preset again ([`link_same`] links the
//! identical ones back). What every kind of preset shares (the ID, mount, "used by", Load / Detach / Save as, an edit
//! for all, delete, rename) is in [`crate::preset_store`]; only what's a curve's own is here.

use crate::axis::AxisSetup;
use crate::led_preset::LedPreset;
use crate::macro_preset::MacroPreset;
use crate::preset_store::{self, PresetError, PresetId, PresetKind, PresetLink, Store};
use crate::profile::{Action, ActionKind, Profile};
use crate::saturation::SaturationPreset;

#[derive(Debug, Clone, PartialEq)]
pub struct Preset {
    /// Fixed for life ([`PresetId`]); the nil one only between reading a file with none and [`Store::load`].
    pub id: PresetId,
    pub name: String,
    pub setup: AxisSetup,
}

impl Preset {
    /// A new preset (a new ID).
    pub fn new(name: impl Into<String>, setup: AxisSetup) -> Self {
        Self {
            id: preset_store::new_id(),
            name: name.into(),
            setup,
        }
    }
}

impl PresetKind for Preset {
    const WHAT: &'static str = "preset";
    const KIND: &'static str = "curves";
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
        action.preset.as_ref()
    }
    fn slots(action: &mut Action) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        matches!(action.kind, ActionKind::Axis { .. })
            .then_some((&mut action.preset, &mut action.was_preset))
    }
    fn put(&self, profile: &mut Profile, s: usize, a: usize) {
        if let Some(ActionKind::Axis { setup, .. }) = (profile.stacks.get_mut(s))
            .and_then(|st| st.actions.get_mut(a))
            .map(|a| &mut a.kind)
        {
            *setup = self.setup.clone();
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
            Some(ActionKind::Axis { setup, .. }) => Ok(Self {
                id,
                name: name.to_string(),
                setup: setup.clone(),
            }),
            _ => Err(PresetError::WrongAction),
        }
    }
}

/// The presets of this PC, one store per kind, each with its deleted ones still archived (DESIGN.md "The LED
/// canvas", point 16; "The stack editor", point 9): their own names, their own folders.
#[derive(Debug, Clone, Default)]
pub struct Presets {
    pub curves: Store<Preset>,
    pub leds: Store<LedPreset>,
    pub macros: Store<MacroPreset>,
    pub saturations: Store<SaturationPreset>,
}

/// A file name from a preset name: "Soft pitch (SC)" → "soft-pitch-sc".
pub fn file_stem(name: &str) -> String {
    let mut stem = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            stem.extend(c.to_lowercase());
        } else if !stem.ends_with('-') && !stem.is_empty() {
            stem.push('-');
        }
    }
    safe_stem(&stem, "preset")
}

/// The longest file stem we make, in letters: room left under Windows' 260 for the folder and a `-12.toml.bak10`.
pub const MAX_STEM: usize = 64;

/// A file stem Windows takes as a file (a name now reachable from someone else's file): cut to [`MAX_STEM`], `word` when
/// nothing's left, and `-word` after a device's name (Con, Prn, Aux, Nul, Com0 to Com9, Lpt0 to Lpt9, any case: Windows
/// reads `con.toml` as the console). The name inside stays the user's.
pub fn safe_stem(stem: &str, word: &str) -> String {
    let cut: String = stem.chars().take(MAX_STEM).collect();
    let stem = cut.trim_matches('-');
    if stem.is_empty() {
        return word.to_string();
    }
    match reserved(stem) {
        true => format!("{stem}-{word}"),
        false => stem.to_string(),
    }
}

/// A name Windows keeps for a device, as a file's stem (before its first dot).
pub fn reserved(stem: &str) -> bool {
    let s = stem.to_lowercase();
    let mut chars = s.chars();
    let head: String = chars.by_ref().take(3).collect();
    let rest: String = chars.collect();
    match head.as_str() {
        "con" | "prn" | "aux" | "nul" => rest.is_empty(),
        "com" | "lpt" => {
            let mut r = rest.chars();
            let digit = r
                .next()
                .is_some_and(|c| c.is_ascii_digit() || "¹²³".contains(c));
            digit && r.next().is_none()
        }
        _ => false,
    }
}

/// Mounts the curve presets a profile uses ([`preset_store::mount`]): each linked axis gets its preset's setup, and
/// each shared condition's link to its preset its ID too. Returns what's missing, with where.
pub fn mount(profile: &mut Profile, presets: &Presets) -> Vec<String> {
    let problems = preset_store::mount(profile, &presets.curves);
    for shared in &mut profile.shared {
        if let Some(p) = shared.preset.as_ref().and_then(|l| presets.curves.find(l)) {
            shared.preset = Some(PresetLink::of(p));
        }
    }
    problems
}

/// The names beside every link as the presets are called now ([`preset_store::refresh_names`]), a shared
/// condition's too: after a rename, in memory only.
pub fn refresh_names(profile: &mut Profile, presets: &Presets) {
    preset_store::refresh_names(profile, &presets.curves);
    preset_store::refresh_names(profile, &presets.leds);
    preset_store::refresh_names(profile, &presets.macros);
    preset_store::refresh_names(profile, &presets.saturations);
    for shared in &mut profile.shared {
        if let Some(link) = &mut shared.preset
            && let Some(p) = presets.curves.find(link)
        {
            link.name = p.name.clone();
        }
    }
}

/// The presets a mounted profile links to that aren't there (a deleted one was mounted as a copy: not
/// missing), each with its places (mode, input) in the profile's order, once each.
pub fn missing(profile: &Profile, presets: &Presets) -> Vec<crate::go::MissingPreset> {
    let mut found: Vec<(PresetLink, crate::go::MissingPreset)> = Vec::new();
    for stack in &profile.stacks {
        for link in stack.actions.iter().filter_map(|a| a.preset.as_ref()) {
            if presets.curves.find(link).is_some() {
                continue;
            }
            let place = (stack.mode, stack.input);
            match found.iter_mut().find(|(l, _)| l == link) {
                Some((_, m)) if m.places.contains(&place) => {}
                Some((_, m)) => m.places.push(place),
                None => found.push((
                    link.clone(),
                    crate::go::MissingPreset {
                        name: link.name.clone(),
                        places: vec![place],
                    },
                )),
            }
        }
    }
    found.into_iter().map(|(_, m)| m).collect()
}

/// One action in one profile: (profile, stack, action), all by position.
pub type Place = (usize, usize, usize);

/// A preset deleted ([`preset_store::delete`]): every axis using it keeps its setup as its own
/// copy, marked with the preset's name; its shared condition belongs to no preset any more. Run on every profile
/// using it before its file goes. Returns how many.
pub fn delete(profile: &mut Profile, preset: &Preset) -> usize {
    crate::shared::forget_preset(profile, preset);
    preset_store::delete(profile, preset)
}

/// The axis actions with their own setup exactly like the preset's: (stack, action).
pub fn same_setup(profile: &Profile, preset: &Preset) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    for (s, stack) in profile.stacks.iter().enumerate() {
        for (a, action) in stack.actions.iter().enumerate() {
            if let ActionKind::Axis { setup, .. } = &action.kind
                && action.preset.is_none()
                && *setup == preset.setup
            {
                found.push((s, a));
            }
        }
    }
    found
}

/// Links back to the preset every axis action whose own setup is exactly the preset's (the retrofit).
/// Returns how many.
pub fn link_same(profile: &mut Profile, preset: &Preset) -> usize {
    let found = same_setup(profile, preset);
    for &(s, a) in &found {
        profile.stacks[s].actions[a].preset = Some(PresetLink::of(preset));
    }
    found.len()
}

#[cfg(test)]
mod tests;
