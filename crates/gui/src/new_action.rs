//! Where an action just added is, as the view shows its stack: what the editor then opens on. An output's saturation and trim
//! are in the stack too ([`crate::model::Group::modifiers`]): left out, the editor opens on one of them.

use sidestick_core::modifier::{Modifier, ModifierKind};
use sidestick_core::profile::Action;
use sidestick_core::stack_edit::StackAt;

use crate::model::{DeviceView, StackBlock};

/// Where the next action lands in a stack (as core places it): before the mode switch, or at the end for a
/// new switch. Lets the editor open on an action just added.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Next {
    pub action: usize,
    pub switch: usize,
}

pub fn next_of(block: Option<&StackBlock>) -> Next {
    let Some(b) = block else {
        return Next::default();
    };
    let last = b
        .groups
        .iter()
        .flat_map(|g| g.actions.iter().chain(&g.modifiers).map(|a| a.index))
        .chain(b.zones.iter().map(|z| z.action))
        .chain(b.leds.iter().map(|a| a.index))
        .chain(b.switch.iter().map(|s| s.action))
        .max();
    let len = last.map_or(0, |l| l + 1);
    Next {
        action: b.switch.as_ref().map_or(len, |s| s.action),
        switch: len,
    }
}

/// The `index`-th action of the stack `at` (a zone's too), as the view shows it.
pub fn shown_action(view: &DeviceView, at: StackAt, index: usize) -> Option<Action> {
    view.stack.iter().flat_map(|s| &s.blocks).find_map(|b| {
        let full = |b: &StackBlock| {
            b.groups
                .iter()
                .flat_map(|g| g.actions.iter().chain(&g.modifiers))
                .find(|a| a.index == index)
                .map(|a| a.full.clone())
                .or_else(|| {
                    (b.leds.iter())
                        .find(|a| a.index == index)
                        .map(|a| a.full.clone())
                })
                .or_else(|| {
                    b.switch
                        .as_ref()
                        .filter(|s| s.action == index)
                        .map(|s| s.full.clone())
                })
        };
        if b.at == Some(at) {
            return full(b);
        }
        b.zones
            .iter()
            .flat_map(|z| &z.blocks)
            .find(|zb| zb.at == Some(at))
            .and_then(full)
    })
}

/// The action just added at `index`, once the view shows it: something else than what was there when it was added (`was`). A mode
/// switch has that place until then, or the action under a Screen.
pub fn added(view: &DeviceView, at: StackAt, index: usize, was: Option<&Action>) -> Option<Action> {
    shown_action(view, at, index).filter(|a| Some(a) != was)
}

/// The saturation or the trim just added to the output of the `curve`-th action, once the view shows it. Found by its kind, one
/// of each per output (EDGE_CASES T16) and none before: right after the curve there may be the other one.
pub fn modifier(view: &DeviceView, at: StackAt, curve: usize, kind: ModifierKind) -> Option<usize> {
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    let group = (blocks.filter(|b| b.at == Some(at)))
        .flat_map(|b| &b.groups)
        .find(|g| g.actions.iter().any(|a| a.index == curve))?;
    (group.modifiers.iter())
        .find(|a| Modifier::of(&a.full).is_some_and(|m| m.kind == kind))
        .map(|a| a.index)
}
