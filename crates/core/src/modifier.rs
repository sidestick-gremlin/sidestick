//! What an output's modifiers share, a saturation ([`crate::saturation`]) and a trim ([`crate::trim`]): each acts on one
//! output of its stack, under its curves, moved by another axis. It follows its output, goes with the last curve there and
//! stays, moved by nothing, when its knob's axis is deleted.

use crate::input::{DeviceId, InputRef};
use crate::profile::{Action, ActionKind, AxisTarget, Profile, ProfileDevice};
use crate::saturation::Saturation;
use crate::trim::Trim;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ModifierKind {
    Saturation,
    Trim,
}

impl ModifierKind {
    pub const ALL: [Self; 2] = [Self::Saturation, Self::Trim];

    /// As a file's problem says it.
    pub fn word(self) -> &'static str {
        match self {
            Self::Saturation => "saturation",
            Self::Trim => "trim",
        }
    }
}

/// An action's modifier, if it is one.
#[derive(Debug, Clone, Copy)]
pub struct Modifier<'a> {
    pub kind: ModifierKind,
    pub target: &'a AxisTarget,
    pub by: Option<InputRef>,
    /// What the knob's end makes, in %.
    pub max: u8,
}

impl<'a> Modifier<'a> {
    pub fn of(action: &'a Action) -> Option<Self> {
        let (kind, target, by, max) = match &action.kind {
            ActionKind::Saturation(s) => (ModifierKind::Saturation, &s.target, s.by, s.max),
            ActionKind::Trim(t) => (ModifierKind::Trim, &t.target, t.by, t.max),
            _ => return None,
        };
        Some(Self {
            kind,
            target,
            by,
            max,
        })
    }
}

/// What moves an action's modifier, to change.
pub fn by_mut(action: &mut Action) -> Option<&mut Option<InputRef>> {
    parts_mut(action).map(|(_, by)| by)
}

/// The output it acts on and what moves it, to change.
fn parts_mut(action: &mut Action) -> Option<(&mut AxisTarget, &mut Option<InputRef>)> {
    match &mut action.kind {
        ActionKind::Saturation(Saturation { target, by, .. })
        | ActionKind::Trim(Trim { target, by, .. }) => Some((target, by)),
        _ => None,
    }
}

/// The first kind there twice on one output of a stack, with that output (T16): one of each, whatever their conditions.
pub(crate) fn twice(actions: &[Action]) -> Option<(ModifierKind, &AxisTarget)> {
    let mut seen: Vec<Modifier> = Vec::new();
    for m in actions.iter().filter_map(Modifier::of) {
        if seen
            .iter()
            .any(|x| x.kind == m.kind && x.target == m.target)
        {
            return Some((m.kind, m.target));
        }
        seen.push(m);
    }
    None
}

impl Profile {
    /// The axes that move a modifier, in the profile's order.
    pub(crate) fn movers(&self) -> impl Iterator<Item = InputRef> {
        (self.stacks.iter().flat_map(|s| &s.actions)).filter_map(|a| Modifier::of(a)?.by)
    }

    /// The modifiers `input` moves, (stack, action) in the profile's order: the knob's card.
    pub fn moved_by(&self, input: InputRef) -> Vec<(usize, usize)> {
        let mut found = Vec::new();
        for (s, stack) in self.stacks.iter().enumerate() {
            for (a, action) in stack.actions.iter().enumerate() {
                if Modifier::of(action).is_some_and(|m| m.by == Some(input)) {
                    found.push((s, a));
                }
            }
        }
        found
    }

    /// The device just picked to move a modifier stays in the profile once its own stacks went, as a merge's do. Only then:
    /// one removed from the profile never comes back by another edit.
    pub(crate) fn keep_new_mover(&mut self, s: usize, a: usize, old: &Action) {
        let by = |action: &Action| Modifier::of(action).and_then(|m| m.by);
        if let Some(new) = by(&self.stacks[s].actions[a])
            && by(old) != Some(new)
        {
            self.keep_mover_listed(new.device);
        }
    }

    fn keep_mover_listed(&mut self, id: DeviceId) {
        if id.is_physical() && !self.members().contains(&id) {
            self.device_list.push(ProfileDevice {
                id,
                optional: false,
                mapped_by_hand: false,
            });
        }
    }

    /// The `s`-th stack's modifiers left with no curve on their output go with the last one.
    pub(crate) fn drop_lone_modifiers(&mut self, s: usize) {
        let games = &self.games;
        let actions = &mut self.stacks[s].actions;
        let driven: Vec<AxisTarget> = actions
            .iter()
            .filter_map(|a| axis_target(a, games))
            .collect();
        actions.retain(|a| Modifier::of(a).is_none_or(|x| driven.contains(&x.target.one(games))));
    }

    /// An axis action of the `s`-th stack went from `from` to `to`: with none left on `from`, its modifiers follow, but for
    /// a kind `to` has already.
    pub(crate) fn follow_output(&mut self, s: usize, from: &AxisTarget, to: &AxisTarget) {
        let games = &self.games;
        let (from, to) = (from.one(games), to.one(games));
        let actions = &mut self.stacks[s].actions;
        let left = (actions.iter()).any(|a| axis_target(a, games).as_ref() == Some(&from));
        if from != to && !left {
            for kind in ModifierKind::ALL {
                let on = |a: &Action, t: &AxisTarget| {
                    Modifier::of(a).is_some_and(|x| x.kind == kind && x.target.one(games) == *t)
                };
                if actions.iter().any(|a| on(a, &to)) {
                    continue;
                }
                for a in actions.iter_mut().filter(|a| on(a, &from)) {
                    if let Some((target, _)) = parts_mut(a) {
                        *target = to.clone();
                    }
                }
            }
        }
        self.drop_lone_modifiers(s);
    }

    /// A stepped axis was deleted: what it moved is moved by nothing; `shift` renumbers those after it.
    pub(crate) fn renumber_movers(&mut self, gone: InputRef, shift: impl Fn(&mut InputRef)) {
        let actions = self.stacks.iter_mut().flat_map(|s| &mut s.actions);
        for (_, by) in actions.filter_map(parts_mut) {
            if *by == Some(gone) {
                *by = None;
            }
            if let Some(by) = by {
                shift(by);
            }
        }
    }
}

fn axis_target(a: &Action, games: &[crate::game::GameInputs]) -> Option<AxisTarget> {
    match &a.kind {
        ActionKind::Axis { target, .. } => Some(target.one(games)),
        _ => None,
    }
}
