//! The macro editor's pure parts (DESIGN.md "The stack editor", point 9; the editor: [`crate::macro_editor`]): its
//! steps are a tree, a "held while" group holding the steps nested under it, so a list is found by its path (the
//! groups' places, outermost first); the new steps; a preset edited for every button, with the editor's own undo.

use sidestick_core::macros::Step;

/// The list at `path` (the groups' places from the top): the macro's own for an empty path.
pub fn list_mut<'a>(steps: &'a mut Vec<Step>, path: &[usize]) -> Option<&'a mut Vec<Step>> {
    let Some((&first, rest)) = path.split_first() else {
        return Some(steps);
    };
    match steps.get_mut(first)? {
        Step::Hold { steps, .. } => list_mut(steps, rest),
        _ => None,
    }
}

/// Every step, a group's own included ("Macro · 6 steps").
pub fn count(steps: &[Step]) -> usize {
    steps
        .iter()
        .map(|s| match s {
            Step::Hold { steps, .. } => 1 + count(steps),
            _ => 1,
        })
        .sum()
}

/// A new wait, at the default. A "held while" is made by dragging a step onto a tap.
pub fn new_wait() -> Step {
    Step::Wait(sidestick_core::macros::Wait::at_default())
}

/// Whether the `i`-th step of the list at `path` may go: never the macro's last one (a macro has a step at least).
pub fn may_delete(steps: &[Step], path: &[usize]) -> bool {
    !path.is_empty() || steps.len() > 1
}

/// Every step's path, top to bottom, a group's steps right under it (the rows as shown).
pub fn rows(steps: &[Step]) -> Vec<Vec<usize>> {
    fn walk(steps: &[Step], at: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
        for (i, s) in steps.iter().enumerate() {
            at.push(i);
            out.push(at.clone());
            if let Step::Hold { steps, .. } = s {
                walk(steps, at, out);
            }
            at.pop();
        }
    }
    let mut out = Vec::new();
    walk(steps, &mut Vec::new(), &mut out);
    out
}

/// The step at `path`.
pub fn step_mut<'a>(steps: &'a mut Vec<Step>, path: &[usize]) -> Option<&'a mut Step> {
    let (&last, parent) = path.split_last()?;
    list_mut(steps, parent)?.get_mut(last)
}

/// Where a dragged step lands: before or after a step (beside it, in its list), into a step (held while it runs: a
/// tap becomes "held while", a group gets it last), or at the macro's end.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Drop {
    Before(Vec<usize>),
    After(Vec<usize>),
    Into(Vec<usize>),
    End,
}

/// Moves the step at `from` to `to`, out of a group or into one ("held while" is made by dragging,
/// one level deep). Nothing moves (false) when it would land in itself, a group in a group, into a wait, or where
/// nothing is. A group left empty is a tap again.
pub fn move_to(steps: &mut Vec<Step>, from: &[usize], to: &Drop) -> bool {
    let Some((&fi, fp)) = from.split_last() else {
        return false;
    };
    let group = matches!(step_mut(steps, from), Some(Step::Hold { .. }));
    let (mut parent, mut index) = match to {
        Drop::Before(p) | Drop::After(p) => {
            let Some((&i, pp)) = p.split_last() else {
                return false;
            };
            // Beside a group's step: inside that group, so never a group there.
            if p.starts_with(from) || (group && !pp.is_empty()) {
                return false;
            }
            let i = if matches!(to, Drop::After(_)) {
                i + 1
            } else {
                i
            };
            (pp.to_vec(), i)
        }
        Drop::Into(p) => {
            if p.len() != 1 || p.starts_with(from) || group {
                return false;
            }
            let n = match step_mut(steps, p) {
                Some(Step::Hold { steps, .. }) => steps.len(),
                Some(Step::Tap { .. }) => 0,
                _ => return false,
            };
            (p.clone(), n)
        }
        Drop::End => (Vec::new(), steps.len()),
    };
    let into = matches!(to, Drop::Into(_));
    if !into && list_mut(steps, &parent).is_none_or(|l| index > l.len()) {
        return false;
    }
    // Taken out first: the places after it in its list move up one.
    let Some(taken) = list_mut(steps, fp)
        .filter(|l| fi < l.len())
        .map(|l| l.remove(fi))
    else {
        return false;
    };
    if parent.len() > fp.len() && parent.starts_with(fp) && parent[fp.len()] > fi {
        parent[fp.len()] -= 1;
    }
    if parent == fp && index > fi {
        index -= 1;
    }
    // Into a tap: it's held while the step runs.
    if let Some(step @ Step::Tap { .. }) = step_mut(steps, &parent).filter(|_| into) {
        let Step::Tap { target, .. } = step.clone() else {
            unreachable!("just matched")
        };
        *step = Step::Hold {
            target,
            steps: Vec::new(),
        };
    }
    let list = list_mut(steps, &parent).expect("checked before the step was taken");
    let index = index.min(list.len());
    list.insert(index, taken);
    // The group it left, if any, found again past the insert (a step put in above it moves it down one).
    let mut left = fp.to_vec();
    if parent.len() < left.len() && left.starts_with(&parent) && left[parent.len()] >= index {
        left[parent.len()] += 1;
    }
    untangle(steps, &left);
    true
}

/// Takes the step at `path` out (never the macro's last one). A group left empty is a tap again.
pub fn remove(steps: &mut Vec<Step>, path: &[usize]) -> bool {
    let Some((&i, parent)) = path.split_last() else {
        return false;
    };
    if !may_delete(steps, parent) {
        return false;
    }
    let done = match list_mut(steps, parent) {
        Some(l) if i < l.len() => {
            l.remove(i);
            true
        }
        _ => false,
    };
    untangle(steps, parent);
    done
}

/// The group at `path`, a step just taken out of it, back to a tap when nothing is left in it (its time the default's).
/// Only that one: a hand-written empty `down` / `up` pair elsewhere stays as written.
fn untangle(steps: &mut Vec<Step>, path: &[usize]) {
    if let Some(s @ Step::Hold { .. }) = step_mut(steps, path)
        && let Step::Hold {
            target,
            steps: inner,
        } = s
        && inner.is_empty()
    {
        *s = Step::tap(target.clone());
    }
}

/// A preset's own undo, shared with the curve and LED preset editors.
pub use crate::preset_undo::Undo;

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::keys::KeyCombo;
    use sidestick_core::macros::Target;

    fn tap(k: &str) -> Step {
        Step::tap(Target::Key(KeyCombo::parse(k).unwrap()))
    }

    fn tree() -> Vec<Step> {
        vec![
            tap("G"),
            Step::Hold {
                target: Target::Key(KeyCombo::parse("LShift").unwrap()),
                steps: vec![
                    tap("A"),
                    Step::Hold {
                        target: Target::Key(KeyCombo::parse("LCtrl").unwrap()),
                        steps: vec![tap("B")],
                    },
                ],
            },
            new_wait(),
        ]
    }

    #[test]
    fn a_path_finds_a_groups_list() {
        let mut t = tree();
        assert_eq!(list_mut(&mut t, &[]).unwrap().len(), 3);
        assert_eq!(list_mut(&mut t, &[1]).unwrap()[0], tap("A"));
        assert_eq!(list_mut(&mut t, &[1, 1]).unwrap()[0], tap("B"));
        assert!(list_mut(&mut t, &[0]).is_none(), "a tap holds no list");
        assert!(list_mut(&mut t, &[9]).is_none());
    }

    #[test]
    fn every_step_counts_a_group_included() {
        assert_eq!(count(&tree()), 6);
    }

    #[test]
    fn the_last_step_stays_and_a_groups_may_all_go() {
        assert!(!may_delete(&[tap("G")], &[]));
        assert!(may_delete(&tree(), &[]));
        assert!(may_delete(&[tap("A")], &[1]), "a group may be left empty");
    }

    #[test]
    fn the_rows_go_top_to_bottom_a_groups_steps_under_it() {
        assert_eq!(
            rows(&tree()),
            [
                vec![0],
                vec![1],
                vec![1, 0],
                vec![1, 1],
                vec![1, 1, 0],
                vec![2]
            ]
        );
    }

    #[test]
    fn a_step_moves_into_a_group_and_out_of_it() {
        // G into LShift's group (its last step).
        let mut t = tree();
        assert!(move_to(&mut t, &[0], &Drop::Into(vec![1])));
        assert_eq!(rows(&t).len(), 6);
        assert_eq!(
            list_mut(&mut t, &[0]).unwrap().last(),
            Some(&tap("G")),
            "the group is first now"
        );
        // A out of LShift's group, before the wait.
        let mut t = tree();
        assert!(move_to(&mut t, &[1, 0], &Drop::Before(vec![2])));
        assert_eq!(t[2], tap("A"));
        // After the last step of the top list, and to the end.
        let mut t = tree();
        assert!(move_to(&mut t, &[0], &Drop::After(vec![2])));
        assert_eq!(t.last(), Some(&tap("G")));
        let mut t = tree();
        assert!(move_to(&mut t, &[1, 0], &Drop::End));
        assert_eq!(t.last(), Some(&tap("A")));
    }

    #[test]
    fn a_step_dropped_onto_a_tap_makes_it_held_while() {
        // The wait onto G: "G, held while: wait".
        let mut t = vec![tap("G"), new_wait()];
        assert!(move_to(&mut t, &[1], &Drop::Into(vec![0])));
        assert_eq!(
            t,
            [Step::Hold {
                target: Target::Key(KeyCombo::parse("G").unwrap()),
                steps: vec![new_wait()],
            }]
        );
        // Dragged back out: G is a tap again.
        assert!(move_to(&mut t, &[0, 0], &Drop::End));
        assert_eq!(t, [tap("G"), new_wait()]);
        // From below it, the target's place shifting: still found.
        let mut t = vec![tap("A"), tap("G"), tap("B")];
        assert!(move_to(&mut t, &[0], &Drop::Into(vec![1])));
        assert!(matches!(&t[0], Step::Hold { steps, .. } if steps == &[tap("A")]));
        assert_eq!(t[1], tap("B"));
    }

    #[test]
    fn a_move_in_its_own_list_lands_where_shown() {
        let mut t = tree();
        assert!(
            move_to(&mut t, &[0], &Drop::Before(vec![2])),
            "G down, before the wait"
        );
        assert_eq!(t[1], tap("G"));
        let mut t = tree();
        assert!(move_to(&mut t, &[2], &Drop::Before(vec![0])));
        assert_eq!(t[0], new_wait());
    }

    #[test]
    fn one_level_of_held_while_and_never_into_itself() {
        let mut t = vec![
            tap("G"),
            Step::Hold {
                target: Target::Key(KeyCombo::parse("LShift").unwrap()),
                steps: vec![tap("A")],
            },
            new_wait(),
        ];
        let was = t.clone();
        assert!(
            !move_to(&mut t, &[1], &Drop::Into(vec![0])),
            "a group into a tap"
        );
        assert!(
            !move_to(&mut t, &[1], &Drop::Before(vec![1, 0])),
            "a group beside a group's step"
        );
        assert!(
            !move_to(&mut t, &[0], &Drop::Into(vec![1, 0])),
            "into a group's step"
        );
        assert!(
            !move_to(&mut t, &[0], &Drop::Into(vec![2])),
            "a wait holds nothing"
        );
        assert_eq!(t, was, "nothing moved");
    }

    #[test]
    fn the_last_step_is_never_removed_and_an_emptied_group_is_a_tap() {
        let mut one = vec![tap("G")];
        assert!(!remove(&mut one, &[0]));
        let mut t = tree();
        assert!(remove(&mut t, &[1, 1, 0]));
        assert_eq!(
            list_mut(&mut t, &[1]).unwrap()[1],
            tap("LCtrl"),
            "LCtrl held nothing: a tap"
        );
        assert!(remove(&mut t, &[1]));
        assert_eq!(t.len(), 2);
    }

    #[test]
    fn only_the_group_a_step_left_turns_back_into_a_tap() {
        let empty = Step::Hold {
            target: Target::Key(KeyCombo::parse("LCtrl").unwrap()),
            steps: Vec::new(),
        };
        // A hand-written empty pair (LCtrl) stays through an unrelated move; G's group, emptied, is a tap again.
        let mut t = vec![
            empty.clone(),
            Step::Hold {
                target: Target::Key(KeyCombo::parse("G").unwrap()),
                steps: vec![tap("A")],
            },
        ];
        assert!(move_to(&mut t, &[1, 0], &Drop::Before(vec![0])));
        assert_eq!(t, [tap("A"), empty.clone(), tap("G")]);
        let mut t = vec![empty.clone(), tap("B"), new_wait()];
        assert!(remove(&mut t, &[2]));
        assert_eq!(t, [empty, tap("B")]);
    }

    #[test]
    fn the_editors_undo_goes_back_and_forth_and_cancel_restores() {
        let mut u = Undo::start(1);
        assert_eq!(u.changed(&1, None), None);
        assert_eq!(u.changed(&2, None), Some(2));
        assert_eq!(u.changed(&3, None), Some(3));
        let mut now = 3;
        assert_eq!(u.undo(&mut now), Some(2));
        assert_eq!(now, 2);
        assert_eq!(u.redo(&mut now), Some(3));
        assert_eq!(u.back_to_start(), Some(1));
        assert_eq!(u.back_to_start(), None);
    }
}
