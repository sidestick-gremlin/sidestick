//! Who drives a vJoy axis (EDGE_CASES C10, DESIGN.md "One vJoy axis, several drivers"): the last live axis
//! action in profile order wins. An action a later one always beats (on the same output, with no conditions on
//! it or its stack) never drives: the GUI's yellow "driven by …" with "Merge them?". Only where it's certain:
//! looking through one mode, with the stacks in charge there (a merge's overridden axes left out).

use crate::input::InputRef;
use crate::profile::{ActionKind, AxisTarget, ModeId, Profile};

/// An axis action that never drives its output looking through a mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NeverDrives {
    /// Its place: `Profile::stacks[stack].actions[action]`.
    pub stack: usize,
    pub action: usize,
    /// A game's axis by its add-on's key ([`AxisTarget::one`]).
    pub target: AxisTarget,
    /// The input whose action always wins (a merge's input for a merge).
    pub by: InputRef,
}

impl Profile {
    /// The axis actions that never drive their output looking through `mode`, beaten by another input's.
    pub fn never_drives(&self, mode: ModeId) -> Vec<NeverDrives> {
        let overridden = self.overridden(mode);
        let mut in_charge: Vec<usize> = Vec::new();
        let inputs: std::collections::BTreeSet<InputRef> =
            self.stacks.iter().map(|s| s.input).collect();
        for input in inputs {
            if let Some((_, at)) = self.inherited_from(input, mode) {
                in_charge.extend(at.into_iter().filter(|s| !overridden.contains(s)));
            }
        }
        in_charge.sort_unstable();
        // Every enabled axis action in charge, in profile order: (stack, action, target, always live).
        // A game's axis by the one it is: a profile may say one by its key here and by its event there.
        let actions: Vec<(usize, usize, AxisTarget, bool)> = in_charge
            .iter()
            .flat_map(|&s| {
                let games = &self.games;
                let stack = &self.stacks[s];
                stack
                    .actions
                    .iter()
                    .enumerate()
                    .filter(|(_, a)| a.enabled)
                    .filter_map(move |(i, a)| match &a.kind {
                        ActionKind::Axis { target, .. } => Some((
                            s,
                            i,
                            target.one(games),
                            stack.when.is_empty() && a.when.is_empty(),
                        )),
                        _ => None,
                    })
            })
            .collect();
        let mut out = Vec::new();
        for (n, (s, i, target, _)) in actions.iter().enumerate() {
            let winner = actions[n + 1..]
                .iter()
                .rev()
                .find(|(ws, _, t, always)| *always && t == target && ws != s)
                .filter(|(ws, ..)| self.stacks[*ws].input != self.stacks[*s].input);
            if let Some((ws, ..)) = winner {
                out.push(NeverDrives {
                    stack: *s,
                    action: *i,
                    target: target.clone(),
                    by: self.stacks[*ws].input,
                });
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::parse_profile;
    use crate::input::{Axis, Control, DeviceId};
    use crate::merge_edit::MergeSpec;
    use crate::output::VJoyAxis;
    use crate::output::VJoyId;
    use crate::profile::MergeHow;

    const LEFT: &str = "00000000-0000-0000-0000-000000000002";
    const RIGHT: &str = "00000000-0000-0000-0000-000000000003";

    fn brake(dev: &str) -> InputRef {
        InputRef {
            device: DeviceId(dev.parse().unwrap()),
            control: Control::Axis(Axis::Z),
        }
    }

    /// Two toe brakes on vJoy 1 Rz; the right one has a precision curve with a condition before its plain one.
    fn profile(right_when: &str) -> Profile {
        let text = format!(
            r#"
format = 1
[profile]
name = "t"
[[mode]]
id = "m1"
name = "Ground"

[[stack]]
from = {{ device = "{LEFT}", axis = "z" }}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}

[[stack]]
from = {{ device = "{RIGHT}", axis = "z" }}
{right_when}
[[stack.action]]
to = {{ vjoy = 1, axis = "rz" }}
"#
        );
        parse_profile(&text).unwrap()
    }

    #[test]
    fn the_first_of_two_inputs_on_one_axis_never_drives() {
        let p = profile("");
        let rz = VJoyAxis {
            device: VJoyId(1),
            axis: Axis::Rz,
        };
        let found = p.never_drives(ModeId::DEFAULT);
        assert_eq!(
            found,
            vec![NeverDrives {
                stack: 0,
                action: 0,
                target: rz.into(),
                by: brake(RIGHT),
            }]
        );
        // Inherited in Ground: the same.
        assert_eq!(p.never_drives(ModeId(1)), found);
    }

    /// One game axis under two names (its key in an older profile, its event from "+ Add" now): one axis all the same, in
    /// who wins and in an output's own edits.
    #[test]
    fn a_game_axis_is_one_by_its_key_or_its_event() {
        let file = crate::game::addon::AddonFile::parse(
            "format = 10\nsignature = \"fake\"\ngame = \"F\"\nreads = \"1\"\nexe = \"f.exe\"\n\n[[value_command]]\n\
             key = \"throttle\"\nevent = \"THROTTLE_SET\"\nunit = \"%\"\nrange = [0, 100]\n",
        )
        .unwrap();
        let stack = |dev: &str, names: &[&str]| {
            let to = |n: &&str| {
                format!("[[stack.action]]\nto = {{ game = \"fake\", game_axis = \"{n}\" }}\n")
            };
            format!(
                "[[stack]]\nfrom = {{ device = \"{dev}\", axis = \"z\" }}\n{}\n",
                names.iter().map(to).collect::<String>()
            )
        };
        let read = |stacks: String| {
            let text = format!(
                "format = 1\n[profile]\nname = \"t\"\n\n[[game]]\nname = \"fake\"\n\n{stacks}"
            );
            crate::config::parse_profile_seeded(&text, &[file.seed()]).unwrap()
        };
        let p = read(stack(LEFT, &["throttle"]) + &stack(RIGHT, &["THROTTLE_SET"]));
        let found = p.never_drives(ModeId::DEFAULT);
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].stack, found[0].by), (0, brake(RIGHT)));
        let mut p = read(stack(LEFT, &["throttle", "THROTTLE_SET"]));
        let at = crate::stack_edit::StackAt {
            mode: ModeId::DEFAULT,
            input: brake(LEFT),
            block: 0,
        };
        p.edit_stack(at, crate::stack_edit::StackEdit::RemoveOutput(0))
            .unwrap();
        assert!(p.stacks.is_empty(), "both go: {:?}", p.stacks);
    }

    #[test]
    fn a_later_one_with_conditions_isnt_certain() {
        let p = profile(&format!("when = [{{ device = \"{LEFT}\", button = 1 }}]"));
        assert!(p.never_drives(ModeId::DEFAULT).is_empty());
    }

    #[test]
    fn merged_they_drive_together() {
        let mut p = profile("");
        let spec = MergeSpec {
            name: "Brakes".into(),
            from: [brake(LEFT), brake(RIGHT)],
            how: MergeHow::Max,
        };
        p.create_merge(spec, Some(brake(RIGHT))).unwrap();
        assert!(p.never_drives(ModeId::DEFAULT).is_empty());
    }

    #[test]
    fn two_curves_of_one_input_are_its_own_business() {
        let mut p = profile("");
        p.stacks.remove(0);
        let a = p.stacks[0].actions[0].clone();
        p.stacks[0].actions.push(a);
        assert!(p.never_drives(ModeId::DEFAULT).is_empty());
    }
}
