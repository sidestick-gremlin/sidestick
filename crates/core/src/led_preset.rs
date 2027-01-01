//! LED presets (DESIGN.md "The LED canvas", point 16: curve presets' rules): an LED action is its button's own by
//! default; "Save as preset" names it and shares it **on this PC** (one file each in the presets folder's `leds\`, as
//! curves have theirs), "Load preset" picks one in any profile, a linked action follows every edit of its preset,
//! "Detach" makes it the button's own again.
//!
//! **How it's kept** (the engine's internals, as curve presets): what every kind shares is in
//! [`crate::preset_store`] (a linked action holds the preset's ID, [`ActionKind::Led`]'s `preset`, and once mounted at
//! load a copy of its lists and toggle, so the evaluator, the checks and the GUI read an LED action as before; a
//! deleted preset's file goes to `leds\deleted\` and a link to it still loads from there, as the button's own copy
//! marked with its name). What's an LED preset's own is here: a preset names the device's own LEDs and groups (from
//! "Setup LEDs", PC-wide too); a profile with its own copy of a device's groups gets the copies instead (each knows
//! the device group it came from).

use crate::condition::Conditions;
use crate::input::DeviceId;
use crate::preset::Presets;
use crate::preset_store::{self, PresetError, PresetId, PresetKind, PresetLink};
use crate::profile::{Action, ActionKind, ItemId, LedLine, LedTarget, Profile};

/// A named LED action: both lists and the toggle tick; the conditions stay each button's.
#[derive(Debug, Clone, PartialEq)]
pub struct LedPreset {
    /// Fixed for life ([`PresetId`]); the nil one only between reading a file with none and the store's load.
    pub id: PresetId,
    /// Unique on this PC, case aside.
    pub name: String,
    pub lines: Vec<LedLine>,
    pub off: Vec<LedLine>,
    pub toggle: bool,
    /// Not a toggle: "On each press" (plays to its end, stays) rather than while held.
    pub on_press: bool,
}

impl LedPreset {
    /// A device's group deleted (G14): it leaves the preset's lines. True when the preset names nothing any more (its
    /// file goes, and its buttons keep nothing to show).
    pub fn forget_group(&mut self, device: DeviceId, id: ItemId) -> bool {
        crate::led_layout::drop_target(&mut self.lines, &mut self.off, |t| {
            *t == LedTarget::Group { device, id }
        })
    }

    /// Whether its lines (or its `off` lines) name that device's group: its delete rewrites this preset (G17).
    pub fn names_group(&self, device: DeviceId, id: ItemId) -> bool {
        let gone = LedTarget::Group { device, id };
        (self.lines.iter().chain(&self.off)).any(|l| l.targets().contains(&gone))
    }
}

impl PresetKind for LedPreset {
    const WHAT: &'static str = "LED preset";
    const KIND: &'static str = "leds";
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
            ActionKind::Led { preset, .. } => preset.as_ref(),
            kind => kind.screen()?.light.preset.as_ref(),
        }
    }
    fn slots(action: &mut Action) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        match &mut action.kind {
            ActionKind::Led {
                preset, was_preset, ..
            } => Some((preset, was_preset)),
            kind => {
                let light = &mut kind.screen_mut()?.light;
                Some((&mut light.preset, &mut light.was_preset))
            }
        }
    }
    /// Its lists and toggle on one action, its groups as this profile reads them. On a Screen, which decides itself when each plays: its
    /// "Press" goes with the second text and its "Press again" with the first; with one text, its "Press" only.
    fn put(&self, profile: &mut Profile, s: usize, a: usize) {
        let lines = profile_groups(profile, &self.lines);
        let off = profile_groups(profile, &self.off);
        match kind_mut(profile, s, a) {
            Some(ActionKind::Led {
                setup,
                lines: l,
                off: o,
                on_press,
                ..
            }) => {
                *l = lines;
                *o = off;
                setup.toggle = self.toggle;
                *on_press = self.on_press;
            }
            Some(kind) => {
                if let Some(screen) = kind.screen_mut() {
                    (screen.light.lines, screen.light.off) = match screen.again {
                        Some(_) => (lines, off),
                        None => (Vec::new(), lines),
                    };
                }
            }
            None => {}
        }
    }
    fn light_link(when: &Conditions) -> Option<&PresetLink> {
        when.light_preset.as_ref()
    }
    fn light_slots(
        when: &mut Conditions,
    ) -> Option<(&mut Option<PresetLink>, &mut Option<String>)> {
        Some((&mut when.light_preset, &mut when.light_was_preset))
    }
    /// Only its "Press" list (DESIGN.md "A condition's light": a light has no press to answer; its `off`, toggle and "On
    /// each press" are ignored), its groups as this profile reads them.
    fn light_lines(&self, profile: &Profile) -> Vec<LedLine> {
        profile_groups(profile, &self.lines)
    }
    /// The groups as the device's.
    fn from_action(
        profile: &Profile,
        s: usize,
        a: usize,
        id: PresetId,
        name: &str,
    ) -> Result<Self, PresetError> {
        let kind = (profile.stacks.get(s))
            .and_then(|st| st.actions.get(a))
            .map(|a| &a.kind);
        let (lines, off, toggle, on_press) = match kind {
            Some(ActionKind::Led {
                setup,
                lines,
                off,
                on_press,
                ..
            }) => (lines.as_slice(), off.as_slice(), setup.toggle, *on_press),
            // The other way round from [`Self::put`].
            kind => match kind.and_then(ActionKind::screen) {
                Some(s) if s.again.is_some() => (
                    s.light.lines.as_slice(),
                    s.light.off.as_slice(),
                    true,
                    false,
                ),
                Some(s) => (s.light.off.as_slice(), &[][..], false, false),
                None => return Err(PresetError::WrongAction),
            },
        };
        Ok(Self {
            id,
            name: name.to_string(),
            lines: device_groups(profile, lines)?,
            off: device_groups(profile, off)?,
            toggle,
            on_press,
        })
    }
}

/// Mounts the LED presets a profile uses ([`preset_store::mount`]), the groups as this profile reads them. Returns
/// what's missing, with where: those buttons' LEDs stay dark (an orange finding; Switch on isn't refused).
pub fn mount(profile: &mut Profile, presets: &Presets) -> Vec<String> {
    let problems = preset_store::mount(profile, &presets.leds);
    // A preset's waits linked to the game, read in this profile (IDEAS.md "The waits on the game").
    profile.number_waits();
    problems
}

/// "Save as preset" in a light's editor: these lines (a condition's light, as the profile reads its groups) as a new LED
/// preset `id` named `name`, its "Press" list only (no toggle, no "Press again"); the profile's copies of groups back to
/// the device's. The file is the caller's to write; the editor links its light to it (sent with its conditions).
pub fn from_light(
    profile: &Profile,
    lines: &[LedLine],
    id: PresetId,
    name: &str,
    store: &preset_store::Store<LedPreset>,
) -> Result<LedPreset, PresetError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(PresetError::NoName);
    }
    if !store.name_free(name, None) {
        return Err(PresetError::NameTaken);
    }
    Ok(LedPreset {
        id,
        name: name.to_string(),
        lines: device_groups(profile, lines)?,
        off: Vec::new(),
        toggle: false,
        on_press: false,
    })
}

/// Whether a preset has parts a light ignores (a toggle, "Press again", "On each press"): its editor says "This light
/// shows only the Press list".
pub fn more_than_a_light(preset: &LedPreset) -> bool {
    preset.toggle || preset.on_press || !preset.off.is_empty()
}

fn kind_mut(profile: &mut Profile, s: usize, a: usize) -> Option<&mut ActionKind> {
    Some(&mut profile.stacks.get_mut(s)?.actions.get_mut(a)?.kind)
}

/// A preset's lines as a profile reads them: a device's group becomes the profile's copy of it when the profile has
/// its own copy of that device's groups (the copy it came from); one with no copy stays, and shows as gone (G11).
pub fn profile_groups(profile: &Profile, lines: &[LedLine]) -> Vec<LedLine> {
    map_groups(lines, |device, id| {
        if !profile.owns_groups(device) {
            return Some(id);
        }
        (profile.led_groups.iter())
            .find(|g| g.device == device && g.origin == Some(id))
            .map(|g| g.id)
            .or(Some(id))
    })
    .unwrap_or_default()
}

/// An action's lines as a preset holds them: the profile's copy of a group becomes the device group it came from; a
/// group of the copy alone (made in this profile) can't go in a preset.
pub fn device_groups(profile: &Profile, lines: &[LedLine]) -> Result<Vec<LedLine>, PresetError> {
    map_groups(lines, |device, id| {
        if !profile.owns_groups(device) {
            return Some(id);
        }
        (profile.led_groups.iter())
            .find(|g| g.device == device && g.id == id)
            .and_then(|g| g.origin)
    })
    .ok_or(PresetError::ProfileGroup)
}

/// The lines with each group target's ID mapped; None when one can't be.
fn map_groups(
    lines: &[LedLine],
    map: impl Fn(DeviceId, ItemId) -> Option<ItemId>,
) -> Option<Vec<LedLine>> {
    lines
        .iter()
        .map(|line| match line {
            LedLine::Wait(d) => Some(LedLine::Wait(*d)),
            LedLine::Show { targets, show } => Some(LedLine::Show {
                targets: targets
                    .iter()
                    .map(|t| match *t {
                        LedTarget::Group { device, id } => {
                            map(device, id).map(|id| LedTarget::Group { device, id })
                        }
                        led => Some(led),
                    })
                    .collect::<Option<Vec<_>>>()?,
                show: show.clone(),
            }),
        })
        .collect()
}

#[cfg(test)]
mod tests;
