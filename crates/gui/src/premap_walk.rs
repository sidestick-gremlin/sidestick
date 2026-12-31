//! "After the pre-map" (DESIGN.md "Each editor's help" point 6): which axis and which
//! button of the device its tips point at, where the view goes for each, and which tips show. Pure: tested anywhere
//! (the GUI drawing it is `device.rs` and `window.rs`).
//!
//! The actions page shows one input's stack at a time, so the walk moves the view (as "Modes on the
//! actions page" does): its first tip to an axis the pre-map put on a vJoy axis, its second to a button it put on a vJoy
//! button, both in Default (where the pre-map writes: the view goes there first, then picks, so a child mode's changes
//! never decide), its third over the whole page.

use sidestick_core::input::Control;
use sidestick_core::profile::{ItemId, ModeId};

use crate::model::{DeviceView, InputLine, Look, Target};

/// The walk's steps: (1) an axis's output, (2) a button's line, (3) the whole page.
pub const AXIS: usize = 0;
pub const BUTTON: usize = 1;
pub const PAGE: usize = 2;

/// Default, the mode the pre-map writes in: its ID and its hidden key.
fn default(view: &DeviceView) -> Option<(ModeId, ItemId)> {
    (view.modes.iter())
        .find(|l| l.parent.is_none())
        .map(|l| (l.mode.id, l.mode.key))
}

/// The view looks through Default.
fn in_default(view: &DeviceView) -> bool {
    default(view).is_some_and(|(id, _)| id == view.mode)
}

/// The device's first input of the kind `wanted` driving what the pre-map writes for it, as the view sees it: an axis
/// a vJoy axis, a button a vJoy button. Final once the view is in Default.
fn pick(view: &DeviceView, wanted: usize) -> Option<&InputLine> {
    (view.inputs.iter()).find(|l| {
        let kind = match (l.control, &l.summary.main) {
            (Control::Axis(_), Some(Target::VJoyAxis(_))) => AXIS,
            (Control::Button(_), Some(Target::VJoyButton(_))) => BUTTON,
            _ => return false,
        };
        kind == wanted && !l.gone && !l.ignored && l.merge.is_none() && l.stepped.is_none()
    })
}

/// The axis the first tip names, and what it drives (the tip's "your X drives vJoy 1 X").
pub fn axis(view: &DeviceView) -> Option<(Control, &Target)> {
    pick(view, AXIS).and_then(|l| Some((l.control, l.summary.main.as_ref()?)))
}

/// The tips shown on this device, in order: one with no axis (or no button) to point at is skipped; nothing to point
/// at, no walk (its last tip alone would show over a page with nothing pre-mapped on it). Through another mode, all
/// three for now: none is skipped before the view is in Default.
pub fn present(view: &DeviceView) -> Vec<usize> {
    if !in_default(view) {
        return vec![AXIS, BUTTON, PAGE];
    }
    let mut steps: Vec<usize> = [AXIS, BUTTON]
        .into_iter()
        .filter(|&s| pick(view, s).is_some())
        .collect();
    if !steps.is_empty() {
        steps.push(PAGE);
    }
    steps
}

/// The walk can show on this device: something the pre-map wrote to point at, as the view sees it.
pub fn up(view: &DeviceView) -> bool {
    [AXIS, BUTTON].into_iter().any(|s| pick(view, s).is_some())
}

/// Where the view goes for `step`, `None` once it's there: Default first (the input kept), then the axis or the button
/// there. The last tip leaves the page as it is.
pub fn next_look(view: &DeviceView, step: usize) -> Option<Look> {
    let (_, key) = default(view)?;
    let look = Look {
        mode: Some(key),
        device: view.device,
        input: view.input,
        live: false,
        held: false,
    };
    if !in_default(view) {
        return Some(look);
    }
    let want = match step {
        AXIS | BUTTON => pick(view, step)?.control,
        _ => return None,
    };
    (view.input != Some(want)).then_some(Look {
        input: Some(want),
        ..look
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{ModeLine, ModeRef, Summary};
    use sidestick_core::input::{Axis, DeviceId};
    use sidestick_core::led::Color;
    use sidestick_core::output::{VJoyAxis, VJoyButton, VJoyId};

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

    fn input(control: Control, from: &ModeRef, main: Option<Target>) -> InputLine {
        InputLine {
            control,
            from: Some(from.clone()),
            summary: Summary {
                main,
                ..Summary::default()
            },
            merge: None,
            stepped: None,
            gone: false,
            ignored: false,
            moves: Vec::new(),
        }
    }

    fn vjoy_axis() -> Target {
        Target::VJoyAxis(VJoyAxis {
            device: VJoyId(1),
            axis: Axis::X,
        })
    }

    fn vjoy_button() -> Target {
        Target::VJoyButton(VJoyButton {
            device: VJoyId(1),
            button: 3,
        })
    }

    /// A pre-mapped stick in Default, looked at through Combat (a child), its button 1 selected.
    fn view() -> DeviceView {
        let default = mode(0, 0, "Default");
        let combat = mode(1, 7, "Combat");
        DeviceView {
            mode: ModeId(1),
            device: Some(dev()),
            input: Some(Control::Button(1)),
            modes: vec![
                ModeLine {
                    depth: 0,
                    mode: default.clone(),
                    start: true,
                    parent: None,
                    changes: (0, 0),
                    switched_by: 0,
                },
                ModeLine {
                    depth: 1,
                    mode: combat.clone(),
                    start: false,
                    parent: Some(default.clone()),
                    changes: (0, 0),
                    switched_by: 0,
                },
            ],
            inputs: vec![
                // An axis Combat changed: not the pre-map's any more.
                input(Control::Axis(Axis::X), &combat, Some(vjoy_axis())),
                input(Control::Axis(Axis::Y), &default, Some(vjoy_axis())),
                input(Control::Button(1), &default, Some(Target::Key("F1".into()))),
                input(Control::Button(2), &default, Some(vjoy_button())),
            ],
            ..DeviceView::default()
        }
    }

    /// The same stick looked at through Default: X is Default's own there (Combat's change doesn't show).
    fn in_default(v: &DeviceView) -> DeviceView {
        let mut d = DeviceView {
            mode: ModeId(0),
            ..v.clone()
        };
        let default = d.modes[0].mode.clone();
        d.inputs[0].from = Some(default);
        d
    }

    #[test]
    fn the_walk_goes_to_default_first_then_a_pre_mapped_axis_then_a_button() {
        let v = view();
        // Through Combat: to Default first, the input kept, nothing skipped yet.
        let look = next_look(&v, AXIS).expect("to Default");
        assert_eq!(
            look.mode,
            Some(ItemId(0)),
            "Default, where the pre-map wrote"
        );
        assert_eq!(look.input, Some(Control::Button(1)));
        assert_eq!(look.device, Some(dev()));
        assert!(!look.live);
        assert_eq!(present(&v), [AXIS, BUTTON, PAGE]);
        // In Default: the first axis on a vJoy axis, X (Combat changed it, but here it's Default's), then a button.
        let d = in_default(&v);
        assert_eq!(present(&d), [AXIS, BUTTON, PAGE]);
        assert_eq!(axis(&d).map(|(c, _)| c), Some(Control::Axis(Axis::X)));
        assert_eq!(
            next_look(&d, AXIS).and_then(|l| l.input),
            Some(Control::Axis(Axis::X))
        );
        assert_eq!(
            next_look(&d, BUTTON).and_then(|l| l.input),
            Some(Control::Button(2)),
            "a key isn't what the pre-map wrote"
        );
        // There: the view stays, so the pick holds once there. The last tip never moves it.
        let there = DeviceView {
            input: Some(Control::Axis(Axis::X)),
            ..d.clone()
        };
        assert_eq!(next_look(&there, AXIS), None);
        assert_eq!(axis(&there).map(|(c, _)| c), Some(Control::Axis(Axis::X)));
        assert_eq!(next_look(&d, PAGE), None);
    }

    #[test]
    fn a_device_with_no_axis_or_no_button_skips_its_tip() {
        let mut d = in_default(&view());
        // A button box: no axis on vJoy.
        d.inputs.retain(|l| matches!(l.control, Control::Button(_)));
        assert_eq!(present(&d), [BUTTON, PAGE]);
        assert_eq!(next_look(&d, AXIS), None);
        // Nothing the pre-map wrote (a gone button, a merged one, an ignored axis): no walk.
        d.inputs[1].gone = true;
        assert!(!up(&d));
        assert!(present(&d).is_empty());
        let mut d = in_default(&view());
        d.inputs.retain(|l| matches!(l.control, Control::Axis(_)));
        assert_eq!(present(&d), [AXIS, PAGE]);
        d.inputs[0].ignored = true;
        d.inputs[1].gone = true;
        assert!(!up(&d));
    }
}
