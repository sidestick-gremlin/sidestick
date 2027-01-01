//! The basic remap (DESIGN.md "Setup wizard", step 4): every control of each device straight to a vJoy
//! device the user picked. The result is an ordinary profile, to edit or extend afterwards.
//!
//! - Axes keep their name when that axis is free on the vJoy device (Z → Z), otherwise they take the next
//!   free one (EDGE_CASES R4: a rudder sharing a vJoy device).
//! - Buttons and hats keep their number when it's free, otherwise they take the lowest free one.
//! - What doesn't fit is left out and reported (R2, R3).

use std::collections::{BTreeMap, BTreeSet};

use crate::calibration::Rests;
use crate::input::{Axis, Control, DeviceId, InputRef};
use crate::output::{VJoyAxis, VJoyButton, VJoyHat, VJoyId};
use crate::profile::{Action, ActionKind, AxisTarget, LedTarget, Profile, Stack};

/// The controls of a device, physical or vJoy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub axes: Vec<Axis>,
    pub buttons: u16,
    pub hats: u8,
}

/// One physical device and the vJoy device it goes to.
#[derive(Debug, Clone)]
pub struct Source {
    pub device: DeviceId,
    /// For the report.
    pub label: String,
    pub layout: Layout,
    /// Where its axes rest: each one's Range.
    pub rests: Rests,
    pub target: VJoyId,
}

/// The profile, and what didn't fit (one line per device and kind of control).
#[derive(Debug)]
pub struct Passthrough {
    pub profile: Profile,
    pub left_out: Vec<String>,
}

/// The outputs of one vJoy device taken so far.
#[derive(Debug, Default, Clone)]
pub(crate) struct Used {
    pub axes: BTreeSet<Axis>,
    pub buttons: BTreeSet<u16>,
    pub hats: BTreeSet<u8>,
}

/// What [`map_device`] couldn't map: the axes, and how many buttons and hats of how many.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(crate) struct Missing {
    pub axes: Vec<Axis>,
    pub buttons: (usize, usize),
    pub hats: (usize, usize),
}

/// Builds the passthrough profile. Fails if a target vJoy device doesn't exist.
pub fn passthrough(
    name: &str,
    sources: &[Source],
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> Result<Passthrough, String> {
    let mut used: BTreeMap<VJoyId, Used> = BTreeMap::new();
    let mut stacks = Vec::new();
    let mut left_out = Vec::new();
    for source in sources {
        let room = room(vjoy, source)?;
        let used = used.entry(source.target).or_default();
        map_device(
            source,
            room,
            used,
            &BTreeSet::new(),
            &mut stacks,
            &mut left_out,
        );
    }
    Ok(Passthrough {
        profile: Profile {
            name: name.to_string(),
            executables: Vec::new(),
            stacks,
            ..Profile::default()
        },
        left_out,
    })
}

/// A device as it is now, to map what's new on it.
#[derive(Debug, Clone)]
pub struct Current {
    pub device: DeviceId,
    pub label: String,
    pub layout: Layout,
    /// As [`Source::rests`].
    pub rests: Rests,
}

/// What [`add_new`] did.
#[derive(Debug)]
pub struct AddNew {
    pub profile: Profile,
    /// One line per input added: `"rudder: button 1 → vJoy 1 button 36"`.
    pub added: Vec<String>,
    pub left_out: Vec<String>,
    /// Devices whose new inputs weren't mapped, and why.
    pub skipped: Vec<String>,
}

/// Maps the inputs of these devices that the profile doesn't use yet, the passthrough way, each on the vJoy
/// device its device already goes to, and only there: a device that goes to several isn't touched. Every
/// vJoy output the profile already uses stays as it is, and nothing else in the profile changes.
pub fn add_new(
    profile: &Profile,
    devices: &[Current],
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> Result<AddNew, String> {
    let mut used: BTreeMap<VJoyId, Used> = BTreeMap::new();
    for kind in profile
        .stacks
        .iter()
        .flat_map(|s| &s.actions)
        .map(|a| &a.kind)
    {
        match kind {
            ActionKind::Axis {
                target: AxisTarget::VJoy(target),
                ..
            } => {
                used.entry(target.device)
                    .or_default()
                    .axes
                    .insert(target.axis);
            }
            ActionKind::Button { target, .. } => {
                used.entry(target.device)
                    .or_default()
                    .buttons
                    .insert(target.button);
            }
            ActionKind::Hat { target } => {
                used.entry(target.device)
                    .or_default()
                    .hats
                    .insert(target.hat);
            }
            ActionKind::Axis {
                target: AxisTarget::Game(_),
                ..
            }
            | ActionKind::Switch(_)
            | ActionKind::Zone(_)
            | ActionKind::Key { .. }
            | ActionKind::Game { .. }
            | ActionKind::Mouse { .. }
            | ActionKind::Macro { .. }
            | ActionKind::Brightness { .. }
            | ActionKind::SetAxis(_)
            | ActionKind::Saturation(_)
            | ActionKind::Trim(_)
            | ActionKind::Screen(_)
            | ActionKind::Led { .. } => {}
            // A cycle's vJoy buttons are taken too.
            ActionKind::Cycle { rows } => {
                for t in (rows.iter().filter_map(|r| r.steps())).flat_map(|m| m.targets()) {
                    if let crate::macros::Target::VJoy(b) = t {
                        used.entry(b.device).or_default().buttons.insert(b.button);
                    }
                }
            }
        }
    }

    let mut result = profile.clone();
    let mut added = Vec::new();
    let mut left_out = Vec::new();
    let mut skipped = Vec::new();
    for current in devices {
        let stacks: Vec<&Stack> = profile
            .stacks
            .iter()
            .filter(|s| s.input.device == current.device)
            .collect();
        let targets: BTreeSet<VJoyId> = stacks
            .iter()
            .flat_map(|s| &s.actions)
            .filter_map(|a| target_device(&a.kind))
            .collect();
        let target = match targets.iter().collect::<Vec<_>>()[..] {
            [] => {
                skipped.push(format!("{}: not in this profile", current.label));
                continue;
            }
            [&only] => only,
            _ => {
                let list: Vec<String> = targets.iter().map(|v| v.0.to_string()).collect();
                skipped.push(format!(
                    "{}: goes to several vJoy devices ({}), map its new inputs by hand",
                    current.label,
                    list.join(", ")
                ));
                continue;
            }
        };
        let source = Source {
            device: current.device,
            label: current.label.clone(),
            layout: current.layout.clone(),
            rests: current.rests.clone(),
            target,
        };
        let skip: BTreeSet<Control> = stacks.iter().map(|s| s.input.control).collect();
        let mut new_stacks = Vec::new();
        map_device(
            &source,
            room(vjoy, &source)?,
            used.entry(target).or_default(),
            &skip,
            &mut new_stacks,
            &mut left_out,
        );
        for s in &new_stacks {
            added.push(format!(
                "{}: {} → {}",
                current.label,
                control_name(s.input.control),
                target_name(&s.actions[0].kind)
            ));
        }
        result.stacks.extend(new_stacks);
    }
    Ok(AddNew {
        profile: result,
        added,
        left_out,
        skipped,
    })
}

fn room<'a>(vjoy: &'a BTreeMap<VJoyId, Layout>, source: &Source) -> Result<&'a Layout, String> {
    vjoy.get(&source.target).ok_or_else(|| {
        format!(
            "{}: vJoy device {} isn't configured",
            source.label, source.target.0
        )
    })
}

/// Maps every control of `source` not in `skip` onto free outputs of its vJoy device.
fn map_device(
    source: &Source,
    room: &Layout,
    used: &mut Used,
    skip: &BTreeSet<Control>,
    stacks: &mut Vec<Stack>,
    left_out: &mut Vec<String>,
) {
    let missing = map_inputs(source, room, used, skip, stacks);
    let device = source.target;
    if !missing.axes.is_empty() {
        let names: Vec<&str> = missing
            .axes
            .iter()
            .map(|&a| crate::config::axis_name(a))
            .collect();
        left_out.push(format!(
            "{}: no free axis left on vJoy {} for {}",
            source.label,
            device.0,
            names.join(", ")
        ));
    }
    for (kind, (dropped, wanted)) in [("buttons", missing.buttons), ("hats", missing.hats)] {
        if dropped > 0 {
            left_out.push(format!(
                "{}: {dropped} of its {wanted} {kind} don't fit on vJoy {}",
                source.label, device.0
            ));
        }
    }
}

/// Maps every control of `source` not in `skip` onto free outputs of its vJoy device; what doesn't fit, counted.
pub(crate) fn map_inputs(
    source: &Source,
    room: &Layout,
    used: &mut Used,
    skip: &BTreeSet<Control>,
    stacks: &mut Vec<Stack>,
) -> Missing {
    let device = source.target;
    let mut stack = |control: Control, kind: ActionKind| {
        stacks.push(Stack {
            when: Default::default(),
            mode: Default::default(),
            input: InputRef {
                device: source.device,
                control,
            },
            actions: vec![Action::new(kind)],
        });
    };

    let mut missing = Missing::default();
    for &axis in &source.layout.axes {
        if skip.contains(&Control::Axis(axis)) {
            continue;
        }
        let free = |a: &Axis| room.axes.contains(a) && !used.axes.contains(a);
        let target = if free(&axis) {
            Some(axis)
        } else {
            Axis::ALL.into_iter().find(|a| free(a))
        };
        match target {
            Some(t) => {
                used.axes.insert(t);
                stack(
                    Control::Axis(axis),
                    ActionKind::Axis {
                        setup: (source.rests.get(&axis))
                            .map_or_else(Default::default, |r| r.setup()),
                        target: VJoyAxis { device, axis: t }.into(),
                    },
                );
            }
            None => missing.axes.push(axis),
        }
    }

    let mut dropped = 0;
    let mut wanted = 0;
    for button in (1..=source.layout.buttons).filter(|&b| !skip.contains(&Control::Button(b))) {
        wanted += 1;
        match pick(button, room.buttons, &mut used.buttons) {
            Some(t) => stack(
                Control::Button(button),
                ActionKind::Button {
                    setup: Default::default(),
                    target: VJoyButton { device, button: t },
                },
            ),
            None => dropped += 1,
        }
    }
    missing.buttons = (dropped, wanted);

    let mut dropped = 0;
    let mut wanted = 0;
    for hat in (1..=source.layout.hats).filter(|&h| !skip.contains(&Control::Hat(h))) {
        wanted += 1;
        match pick(hat, room.hats, &mut used.hats) {
            Some(t) => stack(
                Control::Hat(hat),
                ActionKind::Hat {
                    target: VJoyHat { device, hat: t },
                },
            ),
            None => dropped += 1,
        }
    }
    missing.hats = (dropped, wanted);
    missing
}

fn target_device(kind: &ActionKind) -> Option<VJoyId> {
    match kind {
        ActionKind::Axis { target, .. } => target.vjoy_device(),
        ActionKind::Button { target, .. } => Some(target.device),
        ActionKind::Hat { target } => Some(target.device),
        ActionKind::Switch(_)
        | ActionKind::Zone(_)
        | ActionKind::Key { .. }
        | ActionKind::Game { .. }
        | ActionKind::Mouse { .. }
        | ActionKind::Macro { .. }
        | ActionKind::Cycle { .. }
        | ActionKind::Brightness { .. }
        | ActionKind::SetAxis(_)
        | ActionKind::Saturation(_)
        | ActionKind::Trim(_)
        | ActionKind::Screen(_)
        | ActionKind::Led { .. } => None,
    }
}

/// "button 1", "axis rz", "hat 2"
pub fn control_name(control: Control) -> String {
    match control {
        Control::Axis(a) => format!("axis {}", crate::config::axis_name(a)),
        Control::Button(b) => format!("button {b}"),
        Control::Hat(h) => format!("hat {h}"),
        Control::Value(v) => format!("value {v}"),
        Control::Number(n) => format!("number {n}"),
        Control::Clicks(n) => format!("clicks of button {n}"),
    }
}

/// "vJoy 1 axis x"
pub(crate) fn axis_output_name(target: &AxisTarget) -> String {
    match target {
        AxisTarget::VJoy(a) => {
            let axis = crate::config::axis_name(a.axis);
            format!("vJoy {} axis {axis}", a.device.0)
        }
        AxisTarget::Game(g) => format!("{} axis {}", g.game, g.name),
    }
}

/// "vJoy 1 button 36"
fn target_name(kind: &ActionKind) -> String {
    match kind {
        ActionKind::Axis { target, .. } => axis_output_name(target),
        ActionKind::Button { target, .. } => {
            format!("vJoy {} button {}", target.device.0, target.button)
        }
        ActionKind::Hat { target } => format!("vJoy {} hat {}", target.device.0, target.hat),
        ActionKind::Switch(_) => "a mode switch".into(),
        ActionKind::Zone(_) => "a zone".into(),
        ActionKind::Key { keys, .. } => format!("key {keys}"),
        ActionKind::Mouse { button, .. } => format!("mouse {}", button.name()),
        ActionKind::Game { command, .. } => format!("{} command {}", command.game, command.name),
        ActionKind::Macro { .. } => "a macro".into(),
        ActionKind::Cycle { .. } => "a cycle".into(),
        ActionKind::Brightness { turn } => format!("brightness {}", turn.word()),
        ActionKind::SetAxis(_) => "an axis set".into(),
        ActionKind::Saturation(_) => "a saturation".into(),
        ActionKind::Trim(_) => "a trim".into(),
        ActionKind::Screen(_) => "a screen".into(),
        k @ ActionKind::Led { .. } => format!("LED {}", LedTarget::list_text(k.led_targets())),
    }
}

/// The same number if it's free, else the lowest free one, among `1..=count`.
pub(crate) fn pick<N>(wanted: N, count: N, used: &mut BTreeSet<N>) -> Option<N>
where
    N: Copy + Ord + From<u8> + std::ops::Add<Output = N>,
{
    let one = N::from(1);
    let free = |n: N, used: &BTreeSet<N>| n >= one && n <= count && !used.contains(&n);
    let target = if free(wanted, used) {
        Some(wanted)
    } else {
        let mut n = one;
        loop {
            if n > count {
                break None;
            }
            if free(n, used) {
                break Some(n);
            }
            n = n + one;
        }
    }?;
    used.insert(target);
    Some(target)
}

#[cfg(test)]
mod tests {
    use super::*;
    use uuid::Uuid;

    fn id(n: u128) -> DeviceId {
        DeviceId(Uuid::from_u128(n))
    }

    fn full_vjoy(buttons: u16) -> Layout {
        Layout {
            axes: Axis::ALL.to_vec(),
            buttons,
            hats: 0,
        }
    }

    fn targets(p: &Passthrough, device: DeviceId) -> Vec<(Control, String)> {
        p.profile
            .stacks
            .iter()
            .filter(|s| s.input.device == device)
            .map(|s| {
                let to = match &s.actions[0].kind {
                    ActionKind::Axis {
                        target: AxisTarget::VJoy(target),
                        ..
                    } => {
                        format!(
                            "{} {}",
                            target.device.0,
                            crate::config::axis_name(target.axis)
                        )
                    }
                    ActionKind::Button { target, .. } => {
                        format!("{} b{}", target.device.0, target.button)
                    }
                    ActionKind::Hat { target } => format!("{} h{}", target.device.0, target.hat),
                    ActionKind::Switch(_) => "switch".into(),
                    ActionKind::Zone(_) => "zone".into(),
                    ActionKind::Key { keys, .. } => format!("key {keys}"),
                    ActionKind::Mouse { button, .. } => format!("mouse {}", button.name()),
                    ActionKind::Macro { .. } => "macro".into(),
                    ActionKind::Axis {
                        target: AxisTarget::Game(g),
                        ..
                    } => format!("game axis {}", g.name),
                    ActionKind::Game { command, .. } => format!("game {}", command.name),
                    ActionKind::Cycle { .. } => "cycle".into(),
                    ActionKind::Brightness { turn } => format!("brightness {}", turn.word()),
                    ActionKind::SetAxis(_) => "set axis".into(),
                    ActionKind::Saturation(_) => "saturation".into(),
                    ActionKind::Trim(_) => "trim".into(),
                    ActionKind::Screen(_) => "screen".into(),
                    k @ ActionKind::Led { .. } => {
                        format!("led {}", LedTarget::list_text(k.led_targets()))
                    }
                };
                (s.input.control, to)
            })
            .collect()
    }

    #[test]
    fn each_control_goes_to_the_same_one() {
        let stick = Source {
            rests: Rests::new(),
            device: id(1),
            label: "stick".into(),
            layout: Layout {
                axes: vec![Axis::X, Axis::Y, Axis::Slider0],
                buttons: 2,
                hats: 0,
            },
            target: VJoyId(1),
        };
        let vjoy = BTreeMap::from([(VJoyId(1), full_vjoy(125))]);
        let p = passthrough("Passthrough", &[stick], &vjoy).unwrap();
        assert!(p.left_out.is_empty());
        assert_eq!(
            targets(&p, id(1)),
            [
                (Control::Axis(Axis::X), "1 x".to_string()),
                (Control::Axis(Axis::Y), "1 y".to_string()),
                (Control::Axis(Axis::Slider0), "1 slider0".to_string()),
                (Control::Button(1), "1 b1".to_string()),
                (Control::Button(2), "1 b2".to_string()),
            ]
        );
        assert!(p.profile.validate().is_empty());
    }

    #[test]
    fn a_shared_vjoy_device_moves_what_collides() {
        // R1 / R4: the rudder's Z joins the throttle's vJoy device, where Z is taken.
        let throttle = Source {
            rests: Rests::new(),
            device: id(1),
            label: "throttle".into(),
            layout: Layout {
                axes: vec![Axis::X, Axis::Z],
                buttons: 2,
                hats: 0,
            },
            target: VJoyId(2),
        };
        let rudder = Source {
            rests: Rests::new(),
            device: id(2),
            label: "rudder".into(),
            layout: Layout {
                axes: vec![Axis::Z],
                buttons: 1,
                hats: 0,
            },
            target: VJoyId(2),
        };
        let vjoy = BTreeMap::from([(VJoyId(2), full_vjoy(126))]);
        let p = passthrough("p", &[throttle, rudder], &vjoy).unwrap();
        assert_eq!(
            targets(&p, id(2)),
            [
                (Control::Axis(Axis::Z), "2 y".to_string()),
                (Control::Button(1), "2 b3".to_string()),
            ]
        );
    }

    #[test]
    fn what_doesnt_fit_is_reported() {
        // R2: too many buttons, and an axis the vJoy device doesn't have room for.
        let big = Source {
            rests: Rests::new(),
            device: id(1),
            label: "big".into(),
            layout: Layout {
                axes: vec![Axis::X, Axis::Y],
                buttons: 5,
                hats: 1,
            },
            target: VJoyId(1),
        };
        let small = Layout {
            axes: vec![Axis::X],
            buttons: 3,
            hats: 0,
        };
        let p = passthrough("p", &[big], &BTreeMap::from([(VJoyId(1), small)])).unwrap();
        assert_eq!(
            p.left_out,
            [
                "big: no free axis left on vJoy 1 for y",
                "big: 2 of its 5 buttons don't fit on vJoy 1",
                "big: 1 of its 1 hats don't fit on vJoy 1",
            ]
        );
        assert_eq!(p.profile.stacks.len(), 4);
    }

    #[test]
    fn a_missing_vjoy_device_is_an_error() {
        let s = Source {
            rests: Rests::new(),
            device: id(1),
            label: "stick".into(),
            layout: full_vjoy(1),
            target: VJoyId(5),
        };
        let err = passthrough("p", &[s], &BTreeMap::new()).unwrap_err();
        assert_eq!(err, "stick: vJoy device 5 isn't configured");
    }

    fn rudder_profile() -> (Profile, BTreeMap<VJoyId, Layout>) {
        // A real setup: left stick (x, z, 35 buttons) and rudder (z) share vJoy 1.
        let stick = Source {
            rests: Rests::new(),
            device: id(1),
            label: "stick".into(),
            layout: Layout {
                axes: vec![Axis::X, Axis::Z],
                buttons: 35,
                hats: 0,
            },
            target: VJoyId(1),
        };
        let rudder = Source {
            rests: Rests::new(),
            device: id(2),
            label: "rudder".into(),
            layout: Layout {
                axes: vec![Axis::Z],
                buttons: 0,
                hats: 0,
            },
            target: VJoyId(1),
        };
        let vjoy = BTreeMap::from([(VJoyId(1), full_vjoy(125)), (VJoyId(2), full_vjoy(126))]);
        let p = passthrough("p", &[stick, rudder], &vjoy).unwrap();
        (p.profile, vjoy)
    }

    #[test]
    fn a_new_button_goes_to_the_first_free_one_on_the_same_vjoy() {
        let (profile, vjoy) = rudder_profile();
        let now = Current {
            rests: Rests::new(),
            device: id(2),
            label: "rudder".into(),
            layout: Layout {
                axes: vec![Axis::Z],
                buttons: 1,
                hats: 0,
            },
        };
        let r = add_new(&profile, &[now], &vjoy).unwrap();
        assert_eq!(r.added, ["rudder: button 1 → vJoy 1 button 36"]);
        assert!(r.skipped.is_empty() && r.left_out.is_empty());
        // Everything that was there is untouched, the new stack comes last.
        assert_eq!(r.profile.stacks[..profile.stacks.len()], profile.stacks[..]);
        assert_eq!(r.profile.stacks.len(), profile.stacks.len() + 1);
        assert!(r.profile.validate().is_empty());
        // Run again: nothing new.
        let again = add_new(
            &r.profile,
            &[Current {
                rests: Rests::new(),
                device: id(2),
                label: "rudder".into(),
                layout: Layout {
                    axes: vec![Axis::Z],
                    buttons: 1,
                    hats: 0,
                },
            }],
            &vjoy,
        )
        .unwrap();
        assert!(again.added.is_empty());
    }

    #[test]
    fn devices_not_in_the_profile_or_on_several_vjoys_are_left_alone() {
        let (mut profile, vjoy) = rudder_profile();
        // The rudder's z also goes to vJoy 2 now.
        let mut extra = profile.stacks.last().unwrap().clone();
        if let ActionKind::Axis {
            target: AxisTarget::VJoy(target),
            ..
        } = &mut extra.actions[0].kind
        {
            target.device = VJoyId(2);
        }
        profile.stacks.push(extra);
        let devices = [
            Current {
                rests: Rests::new(),
                device: id(2),
                label: "rudder".into(),
                layout: Layout {
                    axes: vec![Axis::Z],
                    buttons: 1,
                    hats: 0,
                },
            },
            Current {
                rests: Rests::new(),
                device: id(9),
                label: "new stick".into(),
                layout: full_vjoy(10),
            },
        ];
        let r = add_new(&profile, &devices, &vjoy).unwrap();
        assert!(r.added.is_empty());
        assert_eq!(
            r.skipped,
            [
                "rudder: goes to several vJoy devices (1, 2), map its new inputs by hand",
                "new stick: not in this profile",
            ]
        );
        assert_eq!(r.profile, profile);
    }

    /// Each axis's Range from where it rests; one nothing says of, centered.
    #[test]
    fn a_levers_mapping_starts_one_sided() {
        use crate::axis::AxisRange::{Centered, OneSided};
        use crate::calibration::Rest;
        let throttle = Source {
            rests: [
                (Axis::X, Rest::Middle),
                (Axis::Y, Rest::Low),
                (Axis::Z, Rest::High),
            ]
            .into(),
            device: id(1),
            label: "throttle".into(),
            layout: Layout {
                axes: vec![Axis::X, Axis::Y, Axis::Z, Axis::Rz],
                buttons: 0,
                hats: 0,
            },
            target: VJoyId(1),
        };
        let vjoy = BTreeMap::from([(VJoyId(1), full_vjoy(8))]);
        let p = passthrough("t", &[throttle], &vjoy).unwrap().profile;
        let starts: Vec<_> = (p.stacks.iter())
            .map(|s| match &s.actions[0].kind {
                ActionKind::Axis { setup, .. } => (setup.range, setup.invert),
                other => panic!("{other:?}"),
            })
            .collect();
        assert_eq!(
            starts,
            [
                (Centered, false),
                (OneSided, false),
                (OneSided, true),
                (Centered, false)
            ]
        );
    }
}
