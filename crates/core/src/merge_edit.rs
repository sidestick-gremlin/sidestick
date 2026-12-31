//! Making, changing and undoing merges from the GUI (DESIGN.md "Merges in the GUI and in modes", EDGE_CASES
//! T8, T9): a merge is shown on its sources and its stack replaces theirs, one stack per input per mode, a source
//! counting with its merge. Each call is one change to the profile (checked, saved, Ctrl+Z like any other edit).

use std::fmt;

use crate::axis::AxisRange;
use crate::calibration::Rest;
use crate::input::{Control, InputRef};
use crate::profile::{
    ActionKind, Merge, MergeHow, ModeId, Profile, Stack, ZoneName, merge_input, merge_of,
    zone_input,
};
use crate::stack_edit::ThisPc;
use crate::stepped::{set_switch, stepped_input, stepped_of, switched};

/// A merge as the GUI's dialog sets it: its name, its two axes and how they combine.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeSpec {
    pub name: String,
    pub from: [InputRef; 2],
    pub how: MergeHow,
}

/// A merge looking through some modes ([`Profile::merge_state`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeState {
    /// Its stack runs; its axes' own don't.
    Merged,
    /// Its axes run their own stacks; its stack doesn't.
    Unmerged,
}

/// Why a merge edit couldn't be made. On an error, the profile is as it was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeError {
    NoSuchMerge,
    NoSuchMode,
    /// A name empty, or another merge's.
    BadName,
    /// A source that isn't a device's axis nor one moved by steps (a button, a zone, another merge).
    NotAnAxis,
    /// The same axis twice.
    SameAxis,
    /// An axis already in another merge.
    InAnotherMerge,
}

impl fmt::Display for MergeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NoSuchMerge => "that merge isn't in the profile any more",
            Self::NoSuchMode => "that mode isn't in the profile any more",
            Self::BadName => "a merge needs a name of its own",
            Self::NotAnAxis => "a merge reads two device axes",
            Self::SameAxis => "a merge reads two different axes",
            Self::InAnotherMerge => "that axis is in another merge already",
        })
    }
}

impl std::error::Error for MergeError {}

/// Whether two inputs are one axis to the user: the same one, or a merge and an axis it's made of. Two axes of one merge aren't.
pub(crate) fn same_axis(merges: &[Merge], a: InputRef, b: InputRef) -> bool {
    let made_of = |m: InputRef, axis: InputRef| {
        (merge_of(m).and_then(|i| merges.get(i))).is_some_and(|m| m.from.contains(&axis))
    };
    a == b || made_of(a, b) || made_of(b, a)
}

impl Profile {
    /// The input whose stack a merged axis shows in `mode`: its merge's where merged there, itself otherwise; a button that
    /// steps an axis there, that axis's (then its merge's). "New
    /// stack" and "Copy" on a merged axis go to the merge, no question (T9).
    pub fn shown_input(&self, input: InputRef, mode: ModeId) -> InputRef {
        let order = self.lens(mode);
        let input = match self.stepped_by(input) {
            Some(i) if self.stepped_on(i, &order) => stepped_input(i),
            _ => input,
        };
        match self.merged_into(input) {
            Some(m) if self.merge_state(m, &order) == MergeState::Merged => merge_input(m),
            _ => input,
        }
    }

    /// `input` and what counts as one axis with it for a trim's knob (T17): the merges it's in, the axes it's made of.
    pub fn same_axes(&self, input: InputRef) -> Vec<InputRef> {
        let made = (0..self.merges.len()).map(merge_input);
        let from = merge_of(input).and_then(|i| self.merges.get(i));
        (made.chain(from.into_iter().flat_map(|m| m.from)))
            .filter(|&other| other != input && same_axis(&self.merges, input, other))
            .chain([input])
            .collect()
    }

    /// [`Profile::create_merge_here`] with nothing known of this PC's calibrations.
    pub fn create_merge(
        &mut self,
        spec: MergeSpec,
        keep: Option<InputRef>,
    ) -> Result<usize, MergeError> {
        self.create_merge_here(spec, keep, &ThisPc::default())
    }

    /// The merge an axis is a source of, if any.
    pub fn merged_into(&self, input: InputRef) -> Option<usize> {
        self.merges.iter().position(|m| m.from.contains(&input))
    }

    /// A new merge (the last one), merged in every mode (no switch said yet). **One stack, in Default**: a copy of
    /// `keep`'s stack there, right after its original (the one that drives, so the game sees no change); the child
    /// modes inherit it as usual, no copy per mode. The axes keep their own stacks, overridden
    /// while merged and back on unmerge. `keep` is the user's choice, honored as given: an
    /// axis with no stack in Default gives the merge an empty one (the GUI asks first when the other has
    /// actions). None: the stack of whichever axis has one there, else empty.
    ///
    /// `here`: where the axes rest by their calibration, for those the profile doesn't map yet: two throttle levers merged
    /// rest at their low end (E8).
    pub fn create_merge_here(
        &mut self,
        spec: MergeSpec,
        keep: Option<InputRef>,
        here: &ThisPc,
    ) -> Result<usize, MergeError> {
        self.check_spec(&spec, None)?;
        let i = self.merges.len();
        let one_sided = self.sources_one_sided(&spec, here);
        let target = merge_input(i);
        let in_default = |s: &Stack, i: InputRef| s.input == i && s.mode == ModeId::DEFAULT;
        let has = |i: &InputRef| self.stacks.iter().any(|s| in_default(s, *i));
        let keep = match keep.filter(|k| spec.from.contains(k)) {
            Some(k) => Some(k).filter(has),
            None => spec.from.iter().find(|i| has(i)).copied(),
        };
        if keep.is_none() {
            self.stacks.push(Stack {
                input: target,
                mode: ModeId::DEFAULT,
                actions: Vec::new(),
                when: Default::default(),
            });
        }
        if let Some(keep) = keep {
            // The copy's zones are its own copies, with their stacks: "Hard (Rudder)". Shared with the axis's
            // own stack, a zone would be defined twice once the axis runs its stack again (an edited merge).
            let mut zones: Vec<(usize, usize)> = Vec::new();
            let mut at = 0;
            while at < self.stacks.len() {
                if in_default(&self.stacks[at], keep) {
                    let mut copy = self.stacks[at].clone();
                    copy.input = target;
                    for a in &mut copy.actions {
                        if let ActionKind::Zone(z) = &mut a.kind {
                            z.zone = match zones.iter().find(|(old, _)| *old == z.zone) {
                                Some(&(_, new)) => new,
                                None => {
                                    let new = self.zones.len();
                                    let name =
                                        self.free_zone_name(&self.zones[z.zone].name, &spec.name);
                                    let id = self.new_id();
                                    let unit = self.zones[z.zone].unit.clone();
                                    self.zones.push(ZoneName { id, name, unit });
                                    zones.push((z.zone, new));
                                    new
                                }
                            };
                        }
                    }
                    self.stacks.insert(at + 1, copy);
                    at += 1;
                }
                at += 1;
            }
            for (old, new) in zones {
                let copies: Vec<Stack> = self
                    .stacks
                    .iter()
                    .filter(|s| s.input == zone_input(old))
                    .map(|s| Stack {
                        input: zone_input(new),
                        ..s.clone()
                    })
                    .collect();
                self.stacks.extend(copies);
            }
        }
        let id = self.new_id();
        self.merges.push(Merge {
            id,
            name: spec.name,
            from: spec.from,
            how: spec.how,
            one_sided,
            modes: Vec::new(),
        });
        self.keep_listed(i);
        self.fit_ranges(i);
        self.relink();
        Ok(i)
    }

    /// "Edit merge": a new name, axes or method. The merge's stack stays; an axis's own stack is kept as always.
    pub fn edit_merge(&mut self, i: usize, spec: MergeSpec) -> Result<(), MergeError> {
        if i >= self.merges.len() {
            return Err(MergeError::NoSuchMerge);
        }
        self.check_spec(&spec, Some(i))?;
        // A merge made already: never changed by a calibration.
        let one_sided = self.sources_one_sided(&spec, &ThisPc::default());
        let old = self.merges[i].from;
        self.merges[i] = Merge {
            id: self.merges[i].id,
            name: spec.name,
            from: spec.from,
            how: spec.how,
            one_sided: one_sided || self.merges[i].one_sided && old == spec.from,
            modes: std::mem::take(&mut self.merges[i].modes),
        };
        self.keep_listed(i);
        self.fit_ranges(i);
        self.settle_trims();
        self.relink();
        Ok(())
    }

    /// "Unmerge": the merge and its stacks go (edits made to them too: Ctrl+Z); both axes run their own stacks
    /// again. **Never refused** (C13): a condition reading one of its zones becomes broken, with the name.
    pub fn unmerge(&mut self, i: usize) -> Result<(), MergeError> {
        if i >= self.merges.len() {
            return Err(MergeError::NoSuchMerge);
        }
        let input = merge_input(i);
        self.drop_stacks(|s| s.input == input);
        self.merges.remove(i);
        let shift = |input: &mut InputRef| {
            if let Some(m) = merge_of(*input)
                && m > i
            {
                *input = merge_input(m - 1);
            }
        };
        self.condition_inputs_mut(shift);
        for s in &mut self.stacks {
            shift(&mut s.input);
        }
        Ok(())
    }

    /// "Not merged in this mode" / "Merge in this mode" on the input's status button (DESIGN.md "Merges in the GUI
    /// and in modes"): merge `i`'s switch in `mode`. Only a difference is stored: set back to what
    /// the parent says, the entry goes (as "use parent's stack"). The child modes keep what they said, as a copied
    /// stack stays when it equals its parent's. One change (Ctrl+Z).
    pub fn set_merged(&mut self, i: usize, mode: ModeId, on: bool) -> Result<(), MergeError> {
        if !self.mode_known(mode) {
            return Err(MergeError::NoSuchMode);
        }
        if i >= self.merges.len() {
            return Err(MergeError::NoSuchMerge);
        }
        let parent = self
            .mode_parent(mode)
            .is_none_or(|p| self.merge_state(i, &self.lens(p)) == MergeState::Merged);
        set_switch(&mut self.merges[i].modes, mode, parent, on);
        Ok(())
    }

    /// Whether merge `m` is merged looking through `order` (modes, nearest first): **the first mode that says**
    /// (its switch), merged when none does. The one rule the engine (the active modes), the check and the device view
    /// (one mode's lens) all use; read when the modes change, never per update.
    pub fn merge_state(&self, m: usize, order: &[ModeId]) -> MergeState {
        if switched(&self.merges[m].modes, order) {
            MergeState::Merged
        } else {
            MergeState::Unmerged
        }
    }

    /// The stacks that don't run looking through `mode` because of a merge ([`Profile::merge_state`]): its axes'
    /// own while merged, the merge's while unmerged; or of a stepped axis ([`Profile::stepped_on`]), its buttons' or its own. The engine skips them the same way ([`crate::eval`]).
    pub fn overridden(&self, mode: ModeId) -> Vec<usize> {
        let order = self.lens(mode);
        let in_charge = |input: InputRef| self.inherited_from(input, mode).map(|(_, at)| at);
        let mut out = Vec::new();
        for (m, merge) in self.merges.iter().enumerate() {
            match self.merge_state(m, &order) {
                MergeState::Merged => {
                    for source in merge.from {
                        out.extend(in_charge(source).into_iter().flatten());
                    }
                }
                MergeState::Unmerged => out.extend(in_charge(merge_input(m)).into_iter().flatten()),
            }
        }
        for (i, axis) in self.stepped.iter().enumerate() {
            if self.stepped_on(i, &order) {
                for button in axis.buttons() {
                    out.extend(in_charge(button).into_iter().flatten());
                }
            } else {
                out.extend(in_charge(stepped_input(i)).into_iter().flatten());
            }
        }
        out
    }

    fn check_spec(&self, spec: &MergeSpec, editing: Option<usize>) -> Result<(), MergeError> {
        let others = (self.merges.iter().enumerate())
            .filter(|&(j, _)| Some(j) != editing)
            .map(|(_, m)| m.name.as_str());
        if !crate::name_free(&spec.name, others) {
            return Err(MergeError::BadName);
        }
        for input in spec.from {
            let made_here = input.device.is_virtual() && stepped_of(input).is_none();
            if made_here || !matches!(input.control, Control::Axis(_)) {
                return Err(MergeError::NotAnAxis);
            }
            if self.merged_into(input).is_some_and(|j| Some(j) != editing) {
                return Err(MergeError::InAnotherMerge);
            }
        }
        if spec.from[0] == spec.from[1] {
            return Err(MergeError::SameAxis);
        }
        Ok(())
    }

    /// The stacks matching `gone` go, and with them the zones they define (their own stacks too), as removing
    /// a zone action does: a zone's stack never outlives the zone. A device whose last ones they were
    /// stays while something else reads it ([`Self::keep_read_devices`]).
    pub(crate) fn drop_stacks(&mut self, gone: impl Fn(&Stack) -> bool) {
        let members = self.members();
        let mut zones: Vec<usize> = self
            .stacks
            .iter()
            .filter(|s| gone(s))
            .flat_map(|s| &s.actions)
            .filter_map(|a| match &a.kind {
                ActionKind::Zone(z) => Some(z.zone),
                _ => None,
            })
            .collect();
        self.stacks.retain(|s| !gone(s));
        // Highest first: dropping a zone renumbers those after it.
        zones.sort_unstable();
        zones.dedup();
        for z in zones.into_iter().rev() {
            self.drop_zone_if_unused(z);
        }
        self.keep_read_devices(&members);
    }

    /// "Hard (Rudder)", or "Hard (Rudder) 2"…: a zone name no zone has.
    fn free_zone_name(&self, zone: &str, merge: &str) -> String {
        let taken = |n: &str| self.zones.iter().any(|z| crate::same_name(&z.name, n));
        let base = format!("{zone} ({merge})");
        (1..)
            .map(|n| {
                if n == 1 {
                    base.clone()
                } else {
                    format!("{base} {n}")
                }
            })
            .find(|n| !taken(n))
            .unwrap_or(base)
    }

    /// A merge's sources stay in the profile (`[[device]]`) once their own stacks went: the merge shows on them
    /// in the device view, so their devices are the profile's ([`Profile::members`]).
    fn keep_listed(&mut self, i: usize) {
        let members = self.members();
        for input in self.merges[i].from {
            if input.device.is_physical()
                && !members.contains(&input.device)
                && !self.device_list.iter().any(|d| d.id == input.device)
            {
                self.device_list.push(crate::profile::ProfileDevice {
                    id: input.device,
                    optional: false,
                    mapped_by_hand: false,
                });
            }
        }
    }

    /// Whether the sources read one-sided (toe brakes): always for "one each way", else when both do now (a lever trimmed by
    /// a knob: when the lever does, T13). An axis nothing maps yet: by its calibration, resting low.
    fn sources_one_sided(&self, spec: &MergeSpec, here: &ThisPc) -> bool {
        spec.how == MergeHow::CenterSplit
            || Self::rest_together(spec.from, |i| {
                self.reading(i).is_some()
                    || self.axis_one_sided(i)
                    || self.axis_range(i).is_none() && here.rest(i) == Some(Rest::Low)
            })
    }

    /// The merge's own axis actions read as the merge does: centered for "one each way", one-sided for the
    /// others on one-sided sources. A preset's setup is the preset's: left alone.
    fn fit_ranges(&mut self, i: usize) {
        let merge = &self.merges[i];
        let range = match merge.how {
            MergeHow::CenterSplit => AxisRange::Centered,
            _ if merge.one_sided => AxisRange::OneSided,
            _ => return,
        };
        let input = merge_input(i);
        for s in self.stacks.iter_mut().filter(|s| s.input == input) {
            for a in s.actions.iter_mut().filter(|a| a.preset.is_none()) {
                if let ActionKind::Axis { setup, .. } = &mut a.kind {
                    setup.range = range;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests;
