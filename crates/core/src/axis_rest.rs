//! Where the profile's axes rest, by this PC's calibrations (DESIGN.md "Engine states: Off / On", EDGE_CASES E8): slipped into
//! the profile at load and whenever a calibration changes, as the devices' LED groups are. The calibration is the only
//! place that says it: a copy in the profile would go stale at the next Apply.
//!
//! - **The rest** of every mapping follows, a curve or not: what goes out at Off, for a lost device, in a crash.
//! - **Its Range** follows where it changes nothing in what the game gets ([`Profile::range_followed`]): a mapping with a curve
//!   or a deadzone keeps the Range they were drawn on.

use std::collections::BTreeMap;

use crate::axis::{AxisRange, AxisSetup};
use crate::bindings::Bindings;
use crate::calibration::{Rest, rests};
use crate::input::{Control, InputRef};
use crate::modifier::Modifier;
use crate::profile::{Action, ActionKind, MergeHow, Profile, merge_of};

/// What this PC's devices say, slipped into a profile: their LED groups, where their axes rest and whose buttons are lit. Called at load and
/// whenever the bindings change.
pub fn mount(profile: &mut Profile, bindings: &Bindings) {
    crate::led_layout::mount_groups(profile, bindings);
    profile.follow_calibration(bindings);
    profile.lit_buttons = (bindings.devices.iter())
        .filter(|b| crate::brand::buttons_lit(b.fingerprint.vid, b.fingerprint.pid))
        .map(|b| b.id)
        .collect();
}

/// Where each calibrated axis of this PC rests: what [`mount`] slips in, for who needs to know that it changed.
pub fn calibrated_rests(bindings: &Bindings) -> BTreeMap<InputRef, Rest> {
    let of = |device, axis| InputRef {
        device,
        control: Control::Axis(axis),
    };
    (bindings.devices.iter())
        .flat_map(|b| (rests(&b.calibration).into_iter()).map(|(axis, r)| (of(b.id, axis), r)))
        .collect()
}

/// The low end of an output: 0 %.
const LOW_END: f64 = -1.0;

/// Where an output several mappings drive rests: the place nearest the middle (a stick's beside a lever's: the middle), the
/// lower one when two are as near.
pub(crate) fn nearest_middle(a: f64, b: f64) -> f64 {
    if a.abs() == b.abs() {
        a.min(b)
    } else if a.abs() < b.abs() {
        a
    } else {
        b
    }
}

impl Profile {
    /// Every axis's rest from its device's calibration, and the Range of the mappings that follow it.
    pub fn follow_calibration(&mut self, bindings: &Bindings) {
        self.axis_rests = calibrated_rests(bindings);
        let follow: Vec<Option<AxisRange>> = (self.stacks.iter())
            .map(|s| self.range_followed(s.input))
            .collect();
        for (stack, range) in self.stacks.iter_mut().zip(follow) {
            let Some(range) = range else { continue };
            for action in &mut stack.actions {
                let own = action.preset.is_none() && action.part.is_none();
                if let ActionKind::Axis { setup, .. } = &mut action.kind
                    && own
                    && setup.is_plain()
                {
                    setup.range = range;
                }
            }
        }
    }

    /// Where an axis rests, by its calibration. None: it says nothing (not calibrated), each mapping's Range does then.
    ///
    /// A merge rests where its levers do together: at an end when both do, in the middle when both do and it counts from
    /// there. "One each way" is centered by its Range already.
    pub fn rest_at(&self, input: InputRef) -> Option<Rest> {
        let Some(i) = merge_of(input) else {
            return self.axis_rests.get(&input).copied();
        };
        let merge = self.merges.get(i)?;
        if merge.how == MergeHow::CenterSplit {
            return None;
        }
        let rest = |i: InputRef| self.axis_rests.get(&i).copied();
        if Self::rest_together(merge.from, |i| {
            matches!(rest(i), Some(Rest::Low | Rest::High))
        }) {
            Some(Rest::Low)
        } else if !self.merge_one_sided(i)
            && Self::rest_together(merge.from, |i| rest(i) == Some(Rest::Middle))
        {
            Some(Rest::Middle)
        } else {
            None
        }
    }

    /// The Range a plain mapping of this axis follows ([`AxisSetup::is_plain`]), by its calibration. None: not calibrated,
    /// or something else counts from its Range and would move with it (a merge it's in, a saturation or a trim on it).
    pub fn range_followed(&self, input: InputRef) -> Option<AxisRange> {
        let rest = self.axis_rests.get(&input)?;
        self.range_is_free(input).then(|| rest.setup().range)
    }

    /// Nothing but its own mappings counts from this axis's Range.
    pub(crate) fn range_is_free(&self, input: InputRef) -> bool {
        !self.merges.iter().any(|m| m.from.contains(&input))
            && !(self.stacks.iter())
                .filter(|s| s.input == input)
                .flat_map(|s| &s.actions)
                .any(|a| Modifier::of(a).is_some())
    }

    /// Where an axis action leaves its vJoy axis when nothing moves it: at 0 % for a lever that rests at an end, at what it
    /// gives in the middle for one that rests there. Not calibrated: by its Range. A part of an axis: its low end (T1).
    pub(crate) fn action_rest(&self, input: InputRef, action: &Action, setup: &AxisSetup) -> f64 {
        if action.part.is_some() {
            return LOW_END;
        }
        match self.rest_at(input) {
            Some(Rest::Low | Rest::High) => LOW_END,
            Some(Rest::Middle) => setup.apply(0.0),
            None if setup.range == AxisRange::OneSided => LOW_END,
            None => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::axis::{Curve, Deadzone};
    use crate::bindings::Fingerprint;
    use crate::calibration::{AxisCalibration, AxisKind, AxisSetupState};
    use crate::eval::{Evaluator, InputState};
    use crate::input::{Axis, DeviceId, InputValue};
    use crate::output::{VJoyAxis, VJoyId};
    use crate::profile::{Merge, Stack, merge_input};
    use std::time::Duration;

    fn bindings() -> (Bindings, DeviceId) {
        let mut b = Bindings::default();
        let id = b.add(
            "throttle".into(),
            Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: "throttle".into(),
                serial: None,
                interface: None,
                path: None,
                axes: vec![Axis::X, Axis::Y],
                buttons: 0,
                hats: 0,
            },
        );
        (b, id)
    }

    /// Calibrated as a lever that stays where it's left, its rest zone here (none: no zone).
    fn lever(b: &mut Bindings, axis: Axis, zone: Option<(f64, f64)>) {
        let zone = zone.unwrap_or((-1.0, -1.0));
        let c = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), zone, 0.0).unwrap();
        b.devices[0]
            .calibration
            .insert(axis, AxisSetupState::Calibrated(c));
    }

    const MIDDLE: Option<(f64, f64)> = Some((-0.06, 0.0));

    fn at(device: DeviceId, axis: Axis) -> InputRef {
        InputRef {
            device,
            control: Control::Axis(axis),
        }
    }

    fn to(axis: Axis) -> VJoyAxis {
        VJoyAxis {
            device: VJoyId(1),
            axis,
        }
    }

    fn stack(input: InputRef, setup: AxisSetup, axis: Axis) -> Stack {
        Stack {
            input,
            mode: Default::default(),
            when: Default::default(),
            actions: vec![Action::new(ActionKind::Axis {
                setup,
                target: to(axis).into(),
            })],
        }
    }

    fn range(p: &Profile, stack: usize) -> AxisRange {
        match &p.stacks[stack].actions[0].kind {
            ActionKind::Axis { setup, .. } => setup.range,
            other => panic!("{other:?}"),
        }
    }

    /// What goes out at Off, as the app reads it.
    fn off(p: &Profile, axis: Axis) -> f64 {
        let mut e = Evaluator::default();
        e.step(p, &InputState::default(), Duration::ZERO);
        e.axis_rests()[&to(axis)]
    }

    fn one_sided() -> AxisSetup {
        AxisSetup {
            range: AxisRange::OneSided,
            ..AxisSetup::default()
        }
    }

    /// The owner's case: a lever mapped, then a rest zone added in its middle. The mapping made before follows, and back.
    #[test]
    fn a_mapping_already_made_follows_the_calibration() {
        let (mut b, id) = bindings();
        let mut p = Profile {
            stacks: vec![stack(at(id, Axis::X), AxisSetup::default(), Axis::X)],
            ..Profile::default()
        };
        mount(&mut p, &b);
        assert_eq!(
            (range(&p, 0), off(&p, Axis::X)),
            (AxisRange::Centered, 0.0),
            "not calibrated: as its Range says"
        );
        lever(&mut b, Axis::X, None);
        mount(&mut p, &b);
        assert_eq!(
            (range(&p, 0), off(&p, Axis::X)),
            (AxisRange::OneSided, -1.0),
            "a throttle mapped as centered before: 0 % at Off"
        );
        lever(&mut b, Axis::X, MIDDLE);
        mount(&mut p, &b);
        assert_eq!((range(&p, 0), off(&p, Axis::X)), (AxisRange::Centered, 0.0));
    }

    /// A curve or a deadzone keeps the Range it was drawn on, so what the game gets doesn't change; its rest follows.
    #[test]
    fn a_tuned_mapping_keeps_its_range_and_its_rest_follows() {
        let (mut b, id) = bindings();
        let tuned = [
            AxisSetup {
                curve: Curve::expo(0.5).unwrap(),
                ..AxisSetup::default()
            },
            AxisSetup {
                deadzone: Deadzone::new(0.0, 0.1, 0.0).unwrap(),
                ..AxisSetup::default()
            },
        ];
        lever(&mut b, Axis::X, None);
        for setup in tuned {
            let mut p = Profile {
                stacks: vec![stack(at(id, Axis::X), setup, Axis::X)],
                ..Profile::default()
            };
            mount(&mut p, &b);
            assert_eq!(
                (range(&p, 0), off(&p, Axis::X)),
                (AxisRange::Centered, -1.0)
            );
        }
        // One-sided with a curve, resting in the middle: what its curve gives there.
        let setup = AxisSetup {
            curve: Curve::expo(1.0).unwrap(),
            ..one_sided()
        };
        lever(&mut b, Axis::X, MIDDLE);
        let mut p = Profile {
            stacks: vec![stack(at(id, Axis::X), setup.clone(), Axis::X)],
            ..Profile::default()
        };
        mount(&mut p, &b);
        assert_eq!(range(&p, 0), AxisRange::OneSided);
        assert_eq!(off(&p, Axis::X), setup.apply(0.0));
    }

    /// Following never changes what the game gets: a plain mapping gives the same at both Ranges, turned round or not.
    #[test]
    fn a_plain_mapping_gives_the_same_whatever_its_range() {
        for invert in [false, true] {
            let centered = AxisSetup {
                invert,
                ..AxisSetup::default()
            };
            let one_sided = AxisSetup {
                invert,
                ..one_sided()
            };
            for i in -100..=100 {
                let v = f64::from(i) / 100.0;
                assert!(
                    (centered.apply(v) - one_sided.apply(v)).abs() < 1e-12,
                    "{v}"
                );
            }
        }
    }

    /// A merge counts from its sources' Range: theirs stays as it is, the merge's rest is its levers'.
    #[test]
    fn a_merge_keeps_how_it_adds_up_and_rests_with_its_levers() {
        let (mut b, id) = bindings();
        lever(&mut b, Axis::X, None);
        lever(&mut b, Axis::Y, None);
        let mut p = Profile {
            stacks: vec![
                stack(at(id, Axis::X), AxisSetup::default(), Axis::X),
                stack(merge_input(0), AxisSetup::default(), Axis::Z),
            ],
            merges: vec![Merge {
                id: Default::default(),
                name: "both".into(),
                how: MergeHow::Max,
                from: [at(id, Axis::X), at(id, Axis::Y)],
                one_sided: false,
                modes: Vec::new(),
            }],
            ..Profile::default()
        };
        mount(&mut p, &b);
        assert_eq!(
            range(&p, 0),
            AxisRange::Centered,
            "the merge counts from it"
        );
        assert_eq!((off(&p, Axis::X), off(&p, Axis::Z)), (-1.0, -1.0));
        // One lever only calibrated to rest in the middle: the two don't agree, the merge's own Range says it.
        lever(&mut b, Axis::Y, MIDDLE);
        mount(&mut p, &b);
        assert_eq!(off(&p, Axis::Z), 0.0);
        lever(&mut b, Axis::X, MIDDLE);
        mount(&mut p, &b);
        assert_eq!(off(&p, Axis::Z), 0.0);
    }

    /// Two mappings on one output: a lever's and a stick's rest in the middle, as before.
    #[test]
    fn an_output_shared_with_a_centered_axis_rests_in_the_middle() {
        assert_eq!(nearest_middle(-1.0, 0.0), 0.0);
        assert_eq!(nearest_middle(-1.0, -0.8), -0.8);
        assert_eq!(nearest_middle(1.0, -1.0), -1.0);
        assert_eq!(nearest_middle(-1.0, -1.0), -1.0);
    }

    /// A device lost while On: its output goes to the calibrated rest, not to the one its Range says.
    #[test]
    fn a_lost_lever_goes_to_its_calibrated_rest() {
        let (mut b, id) = bindings();
        lever(&mut b, Axis::X, None);
        let setup = AxisSetup {
            curve: Curve::expo(0.5).unwrap(),
            ..AxisSetup::default()
        };
        let mut p = Profile {
            stacks: vec![stack(at(id, Axis::X), setup, Axis::X)],
            ..Profile::default()
        };
        mount(&mut p, &b);
        let mut e = Evaluator::default();
        let up: InputState = [(at(id, Axis::X), InputValue::Axis(1.0))]
            .into_iter()
            .collect();
        let ms = Duration::from_millis;
        assert_eq!(e.step(&p, &up, ms(0)).axes[&to(Axis::X)], 1.0);
        e.step(&p, &InputState::default(), ms(10));
        let gone = e.step(&p, &InputState::default(), ms(1000));
        assert_eq!(gone.axes[&to(Axis::X)], -1.0);
    }
}
