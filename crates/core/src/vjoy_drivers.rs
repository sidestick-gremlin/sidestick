//! Which real devices drive each vJoy device in the active modes (DESIGN.md "Live output display", point 3: the
//! segmented line on top of each card). Worked out when the modes change (or the window opens), never per
//! update.
//!
//! What counts: the stacks in charge in the active modes, their enabled actions sending to a vJoy device (an
//! axis, a button, a hat, or a macro pressing a vJoy button). Conditions don't count (they change with the
//! inputs, the line only with the modes). A merge counts as its real devices, never the virtual one (as in the editor); a
//! zone as the devices of the axes defining it, in charge.

use std::collections::{BTreeMap, BTreeSet};

use crate::input::{DeviceId, InputRef};
use crate::macros::Target;
use crate::output::{Output, VJoyId};
use crate::profile::{ActionKind, ModeId, Profile, zone_of};

impl Profile {
    /// The real devices driving each vJoy device, with `in_charge[s]` telling whether `stacks[s]` is in charge
    /// in the active modes. A vJoy device nothing drives now isn't in the map.
    pub fn vjoy_drivers(&self, in_charge: &[bool]) -> BTreeMap<VJoyId, BTreeSet<DeviceId>> {
        let live = |s: usize| in_charge.get(s).copied().unwrap_or(false);
        let mut out: BTreeMap<VJoyId, BTreeSet<DeviceId>> = BTreeMap::new();
        for (_, stack) in self.stacks.iter().enumerate().filter(|&(s, _)| live(s)) {
            let targets: BTreeSet<VJoyId> = (stack.actions.iter())
                .filter(|a| a.enabled)
                .flat_map(|a| self.vjoy_targets(&a.kind))
                .collect();
            if targets.is_empty() {
                continue;
            }
            let devices = self.real_devices(stack.input, in_charge, 0);
            for target in targets {
                out.entry(target).or_default().extend(&devices);
            }
        }
        out.retain(|_, d| !d.is_empty());
        out
    }

    /// The vJoy devices an action sends to.
    fn vjoy_targets(&self, kind: &ActionKind) -> Vec<VJoyId> {
        match kind {
            ActionKind::Axis { target, .. } => target.vjoy_device().into_iter().collect(),
            ActionKind::Button { target, .. } => vec![target.device],
            ActionKind::Hat { target } => vec![target.device],
            k @ (ActionKind::Macro { .. } | ActionKind::Cycle { .. }) => (k.step_lists())
                .flat_map(crate::macros::Macro::targets)
                .filter_map(|t| match t {
                    Target::VJoy(b) => Some(b.device),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The real devices behind an input: itself, a merge's two sources, a stepped axis's buttons, or the axes defining a zone (in charge).
    fn real_devices(&self, input: InputRef, in_charge: &[bool], depth: u8) -> BTreeSet<DeviceId> {
        // A game never drives vJoy: its inputs send nothing.
        if input.device.is_game() {
            return BTreeSet::new();
        }
        if !input.device.is_virtual() {
            return BTreeSet::from([input.device]);
        }
        // A zone on a merge's axis: two steps; never more, whatever a broken file says.
        if depth > 2 {
            return BTreeSet::new();
        }
        if zone_of(input).is_none() {
            return (self.sources(input).into_iter())
                .flat_map(|from| self.real_devices(from, in_charge, depth + 1))
                .collect();
        }
        let Some(zone) = zone_of(input) else {
            return BTreeSet::new();
        };
        (self.stacks.iter().enumerate())
            .filter(|&(s, _)| in_charge.get(s).copied().unwrap_or(false))
            .filter(|(_, stack)| {
                (stack.actions.iter())
                    .any(|a| a.enabled && matches!(a.kind, ActionKind::Zone(z) if z.zone == zone))
            })
            .flat_map(|(_, stack)| self.real_devices(stack.input, in_charge, depth + 1))
            .collect()
    }
}

impl Profile {
    /// Per vJoy output (axis, button, hat), where it's driven from with `in_charge`: the mode of the stack and its
    /// real input, what Ctrl + click on the live output jumps to. The last enabled action in
    /// profile order wins (C10 for an axis; for a button, one of the inputs that can press it); conditions aren't
    /// looked at. A merge is shown at its first source, a zone at the axis defining it (in charge).
    pub fn vjoy_output_places(&self, in_charge: &[bool]) -> BTreeMap<Output, (ModeId, InputRef)> {
        let live = |s: usize| in_charge.get(s).copied().unwrap_or(false);
        let mut out = BTreeMap::new();
        for (s, stack) in self.stacks.iter().enumerate().filter(|&(s, _)| live(s)) {
            let Some(place) = self.place_of(s, in_charge, 0) else {
                continue;
            };
            for action in stack.actions.iter().filter(|a| a.enabled) {
                for target in self.outputs_of(&action.kind) {
                    out.insert(target, place);
                }
            }
        }
        out
    }

    /// The vJoy outputs an action sends to.
    fn outputs_of(&self, kind: &ActionKind) -> Vec<Output> {
        match kind {
            ActionKind::Axis { target, .. } => {
                target.vjoy().map(Output::VJoyAxis).into_iter().collect()
            }
            ActionKind::Button { target, .. } => vec![Output::VJoyButton(*target)],
            ActionKind::Hat { target } => vec![Output::VJoyHat(*target)],
            k @ (ActionKind::Macro { .. } | ActionKind::Cycle { .. }) => (k.step_lists())
                .flat_map(crate::macros::Macro::targets)
                .filter_map(|t| match t {
                    Target::VJoy(b) => Some(Output::VJoyButton(*b)),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    /// Where stack `s` shows in the editor: its mode and its real input (a merge's first source, a stepped axis's "up", a zone's axis).
    fn place_of(&self, s: usize, in_charge: &[bool], depth: u8) -> Option<(ModeId, InputRef)> {
        let stack = self.stacks.get(s)?;
        let input = stack.input;
        if input.device.is_game() {
            return None;
        }
        if !input.device.is_virtual() {
            return Some((stack.mode, input));
        }
        if zone_of(input).is_none() {
            let from = *self.sources(input).first()?;
            return (!from.device.is_virtual()).then_some((stack.mode, from));
        }
        // A zone: the axis stack defining it, in charge (a zone on a merge's axis: one step more, never more).
        let zone = zone_of(input)?;
        if depth > 1 {
            return None;
        }
        let defining = (0..self.stacks.len()).find(|&d| {
            in_charge.get(d).copied().unwrap_or(false)
                && (self.stacks[d].actions.iter())
                    .any(|a| a.enabled && matches!(a.kind, ActionKind::Zone(z) if z.zone == zone))
        })?;
        self.place_of(defining, in_charge, depth + 1)
    }
}
