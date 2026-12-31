//! "Modes on the actions page" (DESIGN.md "Each editor's help" point 6): where the walk
//! takes the view before its first tip, and the stack its demo shows. Pure: tested anywhere (the GUI drawing it is
//! `device.rs` and `window.rs`).

use sidestick_core::input::Control;
use sidestick_core::profile::ItemId;

use crate::model::{ActionLine, DeviceView, Group, InputLine, Look, StackBlock, StackView};

/// The mode the walk looks through: the newest (the highest hidden ID: IDs come from the profile's counter, never
/// reused). Default never: through it nothing is grayed, nothing to point at.
pub fn newest(view: &DeviceView) -> Option<ItemId> {
    (view.modes.iter())
        .filter(|l| l.parent.is_some())
        .map(|l| l.mode.key)
        .max()
}

/// What the walk asks of the view next, `None` once it's there: first the newest mode, then an input whose stack comes
/// from another mode (one driving an output first, then a button). An input already inherited stays; none at all (the
/// newest mode has its own stack for every input of the device): the view stays and the tips' words do alone.
pub fn next_look(view: &DeviceView) -> Option<Look> {
    let newest = newest(view)?;
    let here = (view.modes.iter())
        .find(|l| l.mode.id == view.mode)
        .map(|l| l.mode.key);
    let look = Look {
        mode: Some(newest),
        device: view.device,
        input: view.input,
        live: false,
        held: false,
    };
    if here != Some(newest) {
        return Some(look);
    }
    if view.stack.as_ref().is_some_and(|s| inherited(view, s)) {
        return None;
    }
    let borrowed = |l: &&InputLine| {
        !l.gone
            && l.merge.is_none()
            && l.stepped.is_none()
            && l.from.as_ref().is_some_and(|m| m.id != view.mode)
    };
    // One that drives something first (its demo has an action to show: a stack of zones, an LED action or a mode switch
    // alone has none), a button before an axis or a hat.
    let rank = |l: &InputLine| {
        (
            l.summary.main.is_none(),
            !matches!(l.control, Control::Button(_)),
        )
    };
    let pick = (view.inputs.iter().filter(borrowed)).min_by_key(|l| rank(l))?;
    Some(Look {
        input: Some(pick.control),
        ..look
    })
}

/// The stack shown comes from another mode, and can be made this mode's own.
pub fn inherited(view: &DeviceView, stack: &StackView) -> bool {
    stack.from.id != view.mode && !stack.gone && stack.merge.is_none() && stack.stepped.is_none()
}

/// The demo's stack (step 3): the inherited one as if "New stack" and one action were done here, a **preview**:
/// its color line this mode's, its first action alone, nothing editable (no place to edit, so no
/// edit can reach the profile, the engine or the undo list).
pub fn preview(view: &DeviceView, stack: &StackView) -> Option<StackView> {
    let here = view.modes.iter().find(|l| l.mode.id == view.mode)?;
    let action: ActionLine = (stack.blocks.iter())
        .flat_map(|b| &b.groups)
        .flat_map(|g| &g.actions)
        .next()?
        .clone();
    let group = (stack.blocks.iter()).flat_map(|b| &b.groups).next()?;
    Some(StackView {
        from: here.mode.clone(),
        blocks: vec![StackBlock {
            at: None,
            groups: vec![Group {
                target: group.target.clone(),
                actions: vec![action],
                saturations: Vec::new(),
                also: Vec::new(),
                always_wins: false,
            }],
            ..StackBlock::default()
        }],
        ..stack.clone()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{How, ModeLine, ModeRef, Summary, Target};
    use sidestick_core::input::{DeviceId, InputRef};
    use sidestick_core::led::Color;
    use sidestick_core::profile::ModeId;

    fn dev() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(1))
    }

    fn mode(id: usize, key: u32, name: &str) -> ModeRef {
        ModeRef {
            id: ModeId(id),
            key: ItemId(key),
            name: name.into(),
            color: Color::default(),
        }
    }

    fn line(m: ModeRef, parent: Option<ModeRef>) -> ModeLine {
        ModeLine {
            depth: usize::from(parent.is_some()),
            mode: m,
            start: false,
            parent,
            changes: (0, 0),
            switched_by: 0,
        }
    }

    fn input(control: Control, from: Option<ModeRef>) -> InputLine {
        InputLine {
            control,
            from,
            summary: Summary::default(),
            merge: None,
            stepped: None,
            gone: false,
            ignored: false,
            saturates: false,
        }
    }

    fn action() -> ActionLine {
        ActionLine {
            index: 0,
            full: sidestick_core::profile::Action::new(
                sidestick_core::profile::ActionKind::Switch(
                    sidestick_core::profile::Switch::Parent,
                ),
            ),
            how: How::Axis {
                curve: crate::model::CurveKind::Linear,
                preset: None,
                invert: false,
                part: None,
                rest: Default::default(),
            },
            enabled: true,
            warning: None,
            driven_by: None,
            shared: None,
        }
    }

    fn stack(control: Control, from: ModeRef) -> StackView {
        StackView {
            control,
            from,
            blocks: vec![StackBlock {
                groups: vec![Group {
                    target: Target::Key("F1".into()),
                    actions: vec![action(), action()],
                    saturations: Vec::new(),
                    also: Vec::new(),
                    always_wins: false,
                }],
                ..StackBlock::default()
            }],
            input: InputRef {
                device: dev(),
                control,
            },
            merge: None,
            stepped: None,
            gone: false,
        }
    }

    /// Default (0), Flight (5) under it, Combat (9) under it: Combat is the newest.
    fn view() -> DeviceView {
        let default = mode(0, 0, "Default");
        DeviceView {
            mode: ModeId(0),
            device: Some(dev()),
            modes: vec![
                line(default.clone(), None),
                line(mode(1, 5, "Flight"), Some(default.clone())),
                line(mode(2, 9, "Combat"), Some(default)),
            ],
            ..DeviceView::default()
        }
    }

    #[test]
    fn the_walk_looks_through_the_newest_mode_first() {
        let v = view();
        assert_eq!(newest(&v), Some(ItemId(9)));
        let look = next_look(&v).expect("to the newest mode");
        assert_eq!(look.mode, Some(ItemId(9)));
        assert!(!look.live);
        assert_eq!(look.device, Some(dev()));
        // Default alone: no walk to look through.
        let alone = DeviceView {
            modes: v.modes[..1].to_vec(),
            ..v
        };
        assert_eq!(newest(&alone), None);
        assert_eq!(next_look(&alone), None);
    }

    #[test]
    fn then_an_inherited_button_or_else_any_inherited_input() {
        let default = mode(0, 0, "Default");
        let combat = mode(2, 9, "Combat");
        let axis = Control::Axis(sidestick_core::input::Axis::X);
        let mut v = DeviceView {
            mode: ModeId(2),
            input: Some(axis),
            inputs: vec![
                input(axis, Some(default.clone())),
                input(Control::Button(3), Some(combat.clone())),
                input(Control::Button(4), Some(default.clone())),
            ],
            ..view()
        };
        // An axis shown with Combat's own stack: the first inherited button.
        v.stack = Some(stack(axis, combat.clone()));
        assert_eq!(
            next_look(&v).and_then(|l| l.input),
            Some(Control::Button(4))
        );
        // An inherited axis that drives something beats a button that drives nothing (its demo has an action).
        v.inputs[0].summary.main = Some(Target::Key("F2".into()));
        assert_eq!(next_look(&v).and_then(|l| l.input), Some(axis));
        v.inputs[0].summary.main = None;
        // No inherited button: the inherited axis.
        v.inputs[2].from = Some(combat.clone());
        assert_eq!(next_look(&v).and_then(|l| l.input), Some(axis));
        // A merged or gone input is never picked; nothing left: the view stays.
        v.inputs[0].gone = true;
        assert_eq!(next_look(&v), None);
        // The stack shown is inherited already: there.
        v.stack = Some(stack(axis, default));
        v.inputs[0].gone = false;
        assert_eq!(next_look(&v), None);
    }

    #[test]
    fn the_demo_is_this_mode_s_own_stack_with_one_action_nothing_editable() {
        let default = mode(0, 0, "Default");
        let v = DeviceView {
            mode: ModeId(2),
            ..view()
        };
        let parent = stack(Control::Button(4), default);
        assert!(inherited(&v, &parent));
        let demo = preview(&v, &parent).expect("a preview");
        assert_eq!(demo.from.name, "Combat");
        assert!(!inherited(&v, &demo));
        assert_eq!(demo.blocks.len(), 1);
        assert_eq!(demo.blocks[0].at, None, "no place to edit");
        assert_eq!(demo.blocks[0].groups[0].actions.len(), 1);
        assert_eq!(demo.control, parent.control);
        // A stack with no action: no demo, the tip's words alone.
        let empty = StackView {
            blocks: Vec::new(),
            ..parent
        };
        assert_eq!(preview(&v, &empty), None);
    }
}
