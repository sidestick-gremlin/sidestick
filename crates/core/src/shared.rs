//! A preset's condition, shared in a profile (DESIGN.md "A preset's condition, shared in a profile"; EDGE_CASES A7):
//! a precision curve, one preset on six axes, each live "while A or B is held", set up once.
//!
//! **How it's kept** (the engine's internals): the condition lives once in the profile
//! ([`Profile::shared`]), with its own hidden ID, and each linked action holds that ID ([`Action::shared`]) **and a
//! copy of its list in its own `when`**, kept the same by [`Profile::sync_shared`] after every edit. So the
//! evaluator, the checks (C10, go / no-go, the zones a condition reads) and the GUI's reading all read `when` as for
//! any action: nothing else had to learn about links. The file holds only the link.
//!
//! **The position only picks the default, once**: a preset added after another action on the same output is linked at
//! that moment ([`Profile::link_if_override`]); from then on the link is saved, so reordering or deleting actions never
//! changes it. A linked action left alone ([`Profile::alone_linked`]) is the yellow A7, never fixed by itself.

use crate::condition::Conditions;
use crate::preset::Preset;
use crate::preset_store::PresetLink;
use crate::profile::{Action, ActionKind, ItemId, Profile};

/// One preset's condition in one profile: never shown or named.
#[derive(Debug, Clone, PartialEq)]
pub struct SharedCondition {
    /// Its hidden ID (`"c5"` in a file), from the profile's counter (Z11 a).
    pub id: ItemId,
    /// The preset it belongs to in this profile: how it's found when that preset is added after another action.
    /// By its ID (`preset = { id = "…", name = "…" }` in a file), as an action links it.
    /// None once the preset is deleted (the actions keep their link: it doesn't depend on the preset).
    pub preset: Option<PresetLink>,
    /// Never empty: emptied, it goes, and its actions with it become unconditional.
    pub when: Conditions,
}

/// What the shared-condition lines of the GUI do to one action ([`crate::stack_edit::StackEdit::Shared`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharedEdit {
    /// "Same as the other 6 axes" (an action using the preset, added alone or first): linked to its preset's shared
    /// condition, its own conditions dropped (one or the other, never both).
    Link,
    /// "Use its own condition" (the card's "···"): a copy of the shared list becomes its own, the link goes.
    OwnCopy,
    /// "Use no condition" (A7's fix): the link goes, the action is unconditional.
    Unlink,
}

impl Profile {
    /// The shared condition with that ID.
    pub fn shared_condition(&self, id: ItemId) -> Option<&SharedCondition> {
        self.shared.iter().find(|s| s.id == id)
    }

    /// The shared condition of the preset an action links, in this profile.
    pub fn shared_of_preset(&self, preset: &PresetLink) -> Option<&SharedCondition> {
        (self.shared.iter()).find(|s| s.preset.as_ref() == Some(preset))
    }

    /// The actions linked to the shared condition `id`, (stack, action) in the profile's order: the card's "same on
    /// 6 axes" counts them.
    pub fn linked_to(&self, id: ItemId) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                if action.shared == Some(id) {
                    found.push((s, a));
                }
            }
        }
        found
    }

    /// Every linked action's `when` made its shared condition's again, a link to nothing dropped, and a shared
    /// condition no action links any more gone (DESIGN.md: "The shared condition goes when no action links it any
    /// more"). After every edit that can touch one ([`Profile::edit_stack`]), and at load.
    pub(crate) fn sync_shared(&mut self) {
        let Self { stacks, shared, .. } = self;
        for action in stacks.iter_mut().flat_map(|s| &mut s.actions) {
            let Some(id) = action.shared else {
                continue;
            };
            match shared.iter().find(|s| s.id == id) {
                // Emptied by a cleanup (a mode deleted, its only entry "mode X active"): it goes below, so its
                // actions become unconditional now, not linked to nothing in the file.
                Some(s) if s.when.is_empty() => {
                    action.shared = None;
                    action.when = Conditions::default();
                }
                Some(s) => {
                    if action.when != s.when {
                        action.when = s.when.clone();
                    }
                }
                None => action.shared = None,
            }
        }
        shared.retain(|s| {
            !s.when.is_empty()
                && (stacks.iter())
                    .flat_map(|st| &st.actions)
                    .any(|a| a.shared == Some(s.id))
        });
    }

    /// The linked actions **left alone in their stack** (A7): live, with no live axis action before them in their stack
    /// on the same output (the normal curve deleted, disabled or moved after it). The axis then eases to center whenever
    /// the condition is false: the stick seems dead. A yellow line on that stack ("centered unless A or B is held", "Use
    /// no condition") and a yellow finding in the profile's list. (stack, action), in the profile's order.
    pub fn alone_linked(&self) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                let ActionKind::Axis { target, .. } = &action.kind else {
                    continue;
                };
                if !action.enabled || action.shared.is_none() {
                    continue;
                }
                let covered = stack.actions[..a].iter().any(|b| {
                    b.enabled
                        && matches!(&b.kind, ActionKind::Axis { target: t, .. } if t == target)
                });
                if !covered {
                    found.push((s, a));
                }
            }
        }
        found
    }

    /// The preset was just added to the `a`-th action of the `s`-th stack: **after another action** on the same
    /// output (the override spot, the last live action wins), with no conditions of its own and its preset holding a
    /// shared condition here, it's linked to it at once. Added alone or first, it stays unconditional (the GUI offers
    /// "Same as the other 6 axes"). The only time a position decides anything.
    pub(crate) fn link_if_override(&mut self, s: usize, a: usize) {
        let stack = &self.stacks[s];
        let action = &stack.actions[a];
        let ActionKind::Axis { target, .. } = &action.kind else {
            return;
        };
        let after_another = (stack.actions[..a].iter())
            .any(|b| matches!(&b.kind, ActionKind::Axis { target: t, .. } if t == target));
        if action.shared.is_some() || !action.when.is_empty() || !after_another {
            return;
        }
        let Some(id) = (action.preset.as_ref())
            .and_then(|p| self.shared_of_preset(p))
            .map(|c| c.id)
        else {
            return;
        };
        self.stacks[s].actions[a].shared = Some(id);
        self.sync_shared();
    }

    /// The `a`-th action of the `s`-th stack gets `when` from the conditions editor, when shared conditions are
    /// involved; Some(the list it replaced, for the dead zones) when it handled it, None when it's an action's own
    /// list as usual. A linked action edits the shared condition, for every action linked (one Ctrl+Z); emptied, the
    /// shared condition goes and they all become unconditional. **The first condition** given to an action using a
    /// preset with no shared condition here yet becomes that preset's shared condition, this action linked.
    pub(crate) fn set_shared_when(
        &mut self,
        s: usize,
        a: usize,
        when: &Conditions,
    ) -> Option<Conditions> {
        let action = &self.stacks[s].actions[a];
        if let Some(id) = action.shared {
            let i = self.shared.iter().position(|c| c.id == id)?;
            let old = std::mem::replace(&mut self.shared[i].when, when.clone());
            if when.is_empty() {
                self.shared.remove(i);
                for action in self.stacks.iter_mut().flat_map(|s| &mut s.actions) {
                    if action.shared == Some(id) {
                        action.shared = None;
                        action.when = Conditions::default();
                    }
                }
            }
            self.sync_shared();
            return Some(old);
        }
        let first = action.when.is_empty()
            && !when.is_empty()
            && matches!(action.kind, ActionKind::Axis { .. });
        let preset = action.preset.clone()?;
        if !first || self.shared_of_preset(&preset).is_some() {
            return None;
        }
        let id = self.new_id();
        self.shared.push(SharedCondition {
            id,
            preset: Some(preset),
            when: when.clone(),
        });
        self.stacks[s].actions[a].shared = Some(id);
        self.sync_shared();
        Some(Conditions::default())
    }

    /// One of [`SharedEdit`] on the `a`-th action of the `s`-th stack. None when it doesn't apply (not linked, no
    /// shared condition for its preset): nothing changed. Some(the list it replaced, for the dead zones).
    pub(crate) fn edit_shared(
        &mut self,
        s: usize,
        a: usize,
        edit: SharedEdit,
    ) -> Option<Conditions> {
        let action = &self.stacks[s].actions[a];
        match edit {
            SharedEdit::Link => {
                if !matches!(action.kind, ActionKind::Axis { .. }) || action.shared.is_some() {
                    return None;
                }
                let id = self.shared_of_preset(action.preset.as_ref()?)?.id;
                let action = &mut self.stacks[s].actions[a];
                action.shared = Some(id);
                let old = std::mem::take(&mut action.when);
                self.sync_shared();
                Some(old)
            }
            SharedEdit::OwnCopy => {
                action.shared?;
                self.stacks[s].actions[a].shared = None;
                self.sync_shared();
                // Its `when` was the copy: it stays, its own now.
                Some(Conditions::default())
            }
            SharedEdit::Unlink => {
                action.shared?;
                let action = &mut self.stacks[s].actions[a];
                action.shared = None;
                let old = std::mem::take(&mut action.when);
                self.sync_shared();
                Some(old)
            }
        }
    }

    /// The `a`-th action of the `s`-th stack becomes `action` from an editor: the editor never changes the link
    /// (a live edit's copy may be older than a link just made), so it keeps the one it had; a preset just put on it
    /// may link it ([`Profile::link_if_override`]).
    pub(crate) fn replace_keeping_link(&mut self, s: usize, a: usize, mut action: Action) {
        let current = &self.stacks[s].actions[a];
        action.shared = current.shared;
        let added = match (&action.preset, &current.preset) {
            (Some(new), Some(old)) => new != old,
            (Some(_), None) => true,
            (None, _) => false,
        };
        self.stacks[s].actions[a] = action;
        self.sync_shared();
        if added {
            self.link_if_override(s, a);
        }
    }

    /// The action as it was when its editor opened (Cancel): its link too. A link whose shared condition went
    /// meanwhile is dropped, its copy of the list kept as its own (the same behavior on the stick).
    pub(crate) fn restore(&mut self, s: usize, a: usize, mut action: Action) {
        if action
            .shared
            .is_some_and(|id| self.shared_condition(id).is_none())
        {
            action.shared = None;
        }
        self.stacks[s].actions[a] = action;
        self.sync_shared();
    }
}

/// The preset deleted: its shared condition belongs to no preset any more, its links kept.
pub(crate) fn forget_preset(profile: &mut Profile, preset: &Preset) {
    for s in &mut profile.shared {
        if s.preset.as_ref().is_some_and(|l| l.is(preset)) {
            s.preset = None;
        }
    }
}

#[cfg(test)]
mod tests;
