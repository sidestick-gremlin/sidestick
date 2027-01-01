//! The merge dialog's state and rules, without egui (tested anywhere): creating or editing a merge (DESIGN.md
//! "Merges in the GUI and in modes"; sketch `docs/gui/merges-and-splits.html`, views 2 and 3).

use sidestick_core::input::InputRef;
use sidestick_core::merge_edit::MergeSpec;
use sidestick_core::profile::MergeHow;
use sidestick_core::stepped::stepped_input;

use crate::model::{DeviceView, MergeCommand};

/// The three methods, in the dialog's order: "One each way", "The one pushed furthest", "Both added".
pub const HOWS: [MergeHow; 2] = [MergeHow::CenterSplit, MergeHow::Max];

/// The merge dialog, open.
#[derive(Debug, Clone, PartialEq)]
pub struct MergeForm {
    /// The merge edited (its place); None: a new one.
    pub editing: Option<usize>,
    pub name: String,
    pub from: [Option<InputRef>; 2],
    /// The axis recording, the blue one (its place): Ctrl + move fills it (as the axis moved by steps').
    pub waiting: Option<usize>,
    /// The merge that has the last axis moved: why it didn't fill the blue one.
    pub refused: Option<String>,
    pub how: MergeHow,
    /// A new merge starts with a copy of this axis's stack (the one it's opened from, or the one that drives);
    /// both axes keep their own, overridden while merged.
    pub keep: Option<InputRef>,
    /// "Unmerge" clicked: the dialog asks first.
    pub confirm_unmerge: bool,
    /// Asked straight from the "Delete merge…" menu: Cancel closes it, not back to the edit dialog.
    pub unmerge_only: bool,
    /// "Done" on a new merge started from an axis with no actions while this one has some: the dialog asks
    /// "start from its stack instead?".
    pub ask_start: Option<InputRef>,
}

/// Why "Done" is grayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FormProblem {
    NoName,
    NameTaken,
    /// An axis not picked yet.
    Missing,
}

impl MergeForm {
    /// "Merge with another axis…" on `first`: a free name made of `base` and a number ("Merge 1"), the second
    /// axis to pick, "One each way" (two toe brakes as a rudder: the usual case).
    pub fn create(view: &DeviceView, first: InputRef, base: &str) -> Self {
        Self {
            editing: None,
            name: free_name(view, base),
            from: [Some(first), None],
            waiting: Some(1),
            refused: None,
            how: MergeHow::CenterSplit,
            keep: Some(first),
            confirm_unmerge: false,
            unmerge_only: false,
            ask_start: None,
        }
    }

    /// "Merge them?" from the yellow warning: the two axes driving one output, the one pushed furthest (C10);
    /// the merge takes the stack of `winner`, the one that drives today.
    pub fn both(view: &DeviceView, from: [InputRef; 2], winner: InputRef, base: &str) -> Self {
        Self {
            from: [Some(from[0]), Some(from[1])],
            waiting: None,
            how: MergeHow::Max,
            keep: Some(winner),
            ..Self::create(view, from[0], base)
        }
    }

    /// "Edit merge…" on merge `index`.
    pub fn edit(view: &DeviceView, index: usize) -> Option<Self> {
        let m = view.merges.get(index)?;
        Some(Self {
            editing: Some(index),
            name: m.name.clone(),
            from: [Some(m.from[0]), Some(m.from[1])],
            waiting: None,
            refused: None,
            how: m.how,
            keep: None,
            confirm_unmerge: false,
            unmerge_only: false,
            ask_start: None,
        })
    }

    /// Its record button: that axis records, or stops.
    pub fn record(&mut self, n: usize) {
        self.waiting = (self.waiting != Some(n)).then_some(n);
        self.refused = None;
    }

    /// Its delete button.
    pub fn clear(&mut self, n: usize) {
        self.from[n] = None;
        self.refused = None;
    }

    /// Ctrl + move on `input`: the blue field takes it. A button moving an axis by steps stands for that axis (a knob turned);
    /// any other button is let by (a lever's detent presses one on its way), as the axis the other field has.
    pub fn touched(&mut self, view: &DeviceView, input: InputRef) {
        let Some(n) = self.waiting else { return };
        let axis = (view.stepped.iter())
            .position(|a| a.moved_by(input))
            .map_or(input, stepped_input);
        if self.from.contains(&Some(axis)) || !view.axes.iter().any(|a| a.input == axis) {
            return;
        }
        self.refused = (view.merges.iter().enumerate())
            .find(|(i, m)| Some(*i) != self.editing && m.from.contains(&axis))
            .map(|(_, m)| m.name.clone());
        if self.refused.is_some() {
            return;
        }
        self.from[n] = Some(axis);
        // The other one if it's still to record.
        self.waiting = self.from.iter().position(Option::is_none);
    }

    pub fn problem(&self, view: &DeviceView) -> Option<FormProblem> {
        if self.name.trim().is_empty() {
            return Some(FormProblem::NoName);
        }
        let others = (view.merges.iter().enumerate())
            .filter(|&(i, _)| Some(i) != self.editing)
            .map(|(_, m)| m.name.as_str());
        if !sidestick_core::name_free(&self.name, others) {
            return Some(FormProblem::NameTaken);
        }
        match self.from {
            [Some(_), Some(_)] => None,
            _ => Some(FormProblem::Missing),
        }
    }

    /// "Done" on a new merge: the other axis, when the merge would start from an axis with no actions and the
    /// other has some (then the dialog asks first). The user's choice of axis stands otherwise: no other safeguard.
    pub fn start_question(&self, view: &DeviceView) -> Option<InputRef> {
        if self.editing.is_some() || self.problem(view).is_some() {
            return None;
        }
        let [Some(a), Some(b)] = self.from else {
            return None;
        };
        let keep = self.keep.filter(|k| *k == a || *k == b)?;
        let other = if keep == a { b } else { a };
        let has = |i: InputRef| view.axes.iter().any(|x| x.input == i && x.has_actions);
        (!has(keep) && has(other)).then_some(other)
    }

    /// What "Done" sends (None while there's a problem).
    pub fn done(&self, view: &DeviceView) -> Option<MergeCommand> {
        if self.problem(view).is_some() {
            return None;
        }
        let [Some(a), Some(b)] = self.from else {
            return None;
        };
        let spec = MergeSpec {
            name: self.name.trim().to_string(),
            from: [a, b],
            how: self.how,
        };
        Some(match self.editing {
            Some(index) => MergeCommand::Edit { index, spec },
            None => MergeCommand::Create {
                spec,
                // The kept axis only if it's still one of the two.
                keep: self.keep.filter(|k| *k == a || *k == b),
            },
        })
    }
}

/// "Merge 1", "Merge 2"…: the first not taken.
fn free_name(view: &DeviceView, base: &str) -> String {
    (1..)
        .map(|n| format!("{base} {n}"))
        .find(|name| {
            !view
                .merges
                .iter()
                .any(|m| sidestick_core::same_name(&m.name, name))
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AxisChoice, MergeLine};
    use sidestick_core::input::{Axis, Control, DeviceId};

    fn axis(dev: u128, a: Axis) -> InputRef {
        InputRef {
            device: DeviceId(uuid::Uuid::from_u128(dev)),
            control: Control::Axis(a),
        }
    }

    fn view() -> DeviceView {
        let choice = |input, has_actions: bool| AxisChoice {
            input,
            device: "Pedals".into(),
            color: sidestick_core::profile::MODE_PALETTE[0],
            has_actions,
        };
        DeviceView {
            merges: vec![MergeLine {
                name: "Merge 1".into(),
                how: MergeHow::Max,
                from: [axis(1, Axis::X), axis(1, Axis::Y)],
                breaks: Vec::new(),
                rest: None,
                readings: [None, None],
            }],
            axes: vec![
                choice(axis(1, Axis::X), false),
                choice(axis(1, Axis::Y), false),
                choice(axis(2, Axis::Z), true),
                choice(axis(3, Axis::Z), true),
            ],
            ..DeviceView::default()
        }
    }

    #[test]
    fn a_new_merge_gets_a_free_name_and_keeps_its_first_axis() {
        let v = view();
        let mut f = MergeForm::create(&v, axis(2, Axis::Z), "Merge");
        assert_eq!(f.name, "Merge 2");
        assert_eq!(f.problem(&v), Some(FormProblem::Missing));
        // The first is there, the second records: not an axis of another merge (said why), nor the first again, nor a button.
        assert_eq!(f.waiting, Some(1));
        f.touched(&v, axis(1, Axis::X));
        assert_eq!(f.refused.as_deref(), Some("Merge 1"));
        let button = InputRef {
            control: Control::Button(3),
            ..axis(3, Axis::Z)
        };
        for input in [axis(2, Axis::Z), button] {
            f.touched(&v, input);
            assert_eq!((f.from[1], f.waiting), (None, Some(1)));
        }
        f.touched(&v, axis(3, Axis::Z));
        assert_eq!((f.waiting, &f.refused), (None, &None));
        let Some(MergeCommand::Create { spec, keep }) = f.done(&v) else {
            panic!()
        };
        assert_eq!(spec.from, [axis(2, Axis::Z), axis(3, Axis::Z)]);
        assert_eq!(keep, Some(axis(2, Axis::Z)));
        // The first axis changed: nothing kept (the core copies the stack of whichever has one).
        f.from[0] = Some(axis(1, Axis::Z));
        assert_eq!(f.done(&v), {
            let mut s = spec.clone();
            s.from[0] = axis(1, Axis::Z);
            Some(MergeCommand::Create {
                spec: s,
                keep: None,
            })
        });
    }

    #[test]
    fn names_are_checked() {
        let v = view();
        let mut f = MergeForm::create(&v, axis(2, Axis::Z), "Merge");
        f.name = "merge 1".into();
        assert_eq!(f.problem(&v), Some(FormProblem::NameTaken));
        f.name = "  ".into();
        assert_eq!(f.problem(&v), Some(FormProblem::NoName));
        assert_eq!(f.done(&v), None);
    }

    #[test]
    fn editing_keeps_its_own_name_and_axes() {
        let v = view();
        let mut f = MergeForm::edit(&v, 0).unwrap();
        assert_eq!(f.problem(&v), None);
        f.clear(1);
        assert_eq!(f.problem(&v), Some(FormProblem::Missing));
        f.record(1);
        f.touched(&v, axis(3, Axis::Z));
        // Both cleared: one recorded, the other follows.
        let mut both = f.clone();
        both.clear(0);
        both.clear(1);
        both.record(0);
        both.touched(&v, axis(1, Axis::Y));
        assert_eq!(
            (both.from[0], both.waiting),
            (Some(axis(1, Axis::Y)), Some(1))
        );
        assert!(matches!(
            f.done(&v),
            Some(MergeCommand::Edit { index: 0, .. })
        ));
    }

    /// A trimmed stick: the knob moving an axis by steps, turned, stands for that axis.
    #[test]
    fn a_knob_turned_picks_the_axis_it_moves() {
        let mut v = view();
        let turn = |n| InputRef {
            device: DeviceId(uuid::Uuid::from_u128(9)),
            control: Control::Button(n),
        };
        v.stepped = vec![crate::model::SteppedLine {
            spec: sidestick_core::stepped::SteppedSpec {
                name: "Trim".into(),
                up: turn(28),
                down: turn(27),
                reset: None,
                clicks: 100,
            },
            breaks: Vec::new(),
            merge: None,
            moves: Vec::new(),
            set_by: 0,
        }];
        v.axes.push(AxisChoice {
            input: stepped_input(0),
            device: String::new(),
            color: sidestick_core::profile::MODE_PALETTE[0],
            has_actions: false,
        });
        let mut f = MergeForm::create(&v, axis(2, Axis::Z), "Merge");
        f.touched(&v, turn(27));
        assert_eq!(f.from[1], Some(stepped_input(0)));
    }

    #[test]
    fn merge_them_takes_the_winner() {
        let v = view();
        let f = MergeForm::both(
            &v,
            [axis(2, Axis::Z), axis(3, Axis::Z)],
            axis(3, Axis::Z),
            "Merge",
        );
        assert_eq!(f.how, MergeHow::Max);
        assert_eq!(f.keep, Some(axis(3, Axis::Z)));
        assert_eq!(f.start_question(&v), None);
    }

    /// Started from an axis with no actions, the other with some: asked first; either answer is a Create.
    #[test]
    fn an_empty_start_asks_when_the_other_has_actions() {
        let mut v = view();
        v.axes[3].has_actions = false; // 3·Z empty, 2·Z with actions
        let mut f = MergeForm::create(&v, axis(3, Axis::Z), "Merge");
        f.from[1] = Some(axis(2, Axis::Z));
        assert_eq!(f.start_question(&v), Some(axis(2, Axis::Z)));
        // "Start empty": as picked.
        assert!(matches!(
            f.done(&v),
            Some(MergeCommand::Create { keep: Some(k), .. }) if k == axis(3, Axis::Z)
        ));
        // "Start from …": the other one.
        f.keep = Some(axis(2, Axis::Z));
        assert_eq!(f.start_question(&v), None);
        // Both empty: nothing to ask.
        v.axes[2].has_actions = false;
        let mut f = MergeForm::create(&v, axis(3, Axis::Z), "Merge");
        f.from[1] = Some(axis(2, Axis::Z));
        assert_eq!(f.start_question(&v), None);
    }
}
