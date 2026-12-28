//! The mode tree editor's pure part (DESIGN.md "GUI", the mode tree editor): where each mode sits in the
//! top-down tree, which mode a "+" makes, and the delete question's words. No egui: tested anywhere.

use sidestick_core::mode_edit::DeleteReport;
use sidestick_core::profile::ModeId;

use crate::i18n::Words;
use crate::model::ModeLine;

/// One mode's place in the tree: its column (in node widths, fractional for a parent over its children) and its
/// row (its depth).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Place {
    pub mode: ModeId,
    pub column: f32,
    pub row: usize,
    pub parent: Option<ModeId>,
}

/// The tree's places, from the view's lines (depth first, children in the profile's order): each leaf takes the
/// next column, a parent sits centered over its first and last children. Also the number of columns.
pub fn layout(lines: &[ModeLine]) -> (Vec<Place>, usize) {
    fn walk(lines: &[ModeLine], i: usize, next: &mut usize, out: &mut Vec<Place>) -> f32 {
        let line = &lines[i];
        let children: Vec<usize> = (0..lines.len())
            .filter(|&c| lines[c].parent.as_ref().map(|p| p.id) == Some(line.mode.id))
            .collect();
        let at = out.len();
        out.push(Place {
            mode: line.mode.id,
            column: 0.0,
            row: line.depth,
            parent: line.parent.as_ref().map(|p| p.id),
        });
        let column = if children.is_empty() {
            *next += 1;
            (*next - 1) as f32
        } else {
            let columns: Vec<f32> = children
                .iter()
                .map(|&c| walk(lines, c, next, out))
                .collect();
            (columns[0] + columns[columns.len() - 1]) / 2.0
        };
        out[at].column = column;
        column
    }
    let mut out = Vec::new();
    let mut next = 0;
    if let Some(root) = lines.iter().position(|l| l.parent.is_none()) {
        walk(lines, root, &mut next, &mut out);
    }
    (out, next.max(1))
}

/// Whether `mode` can be dropped onto `target` (the target lights up): not the root, not onto itself, its own
/// parent or one of its descendants.
pub fn can_drop(lines: &[ModeLine], mode: ModeId, target: ModeId) -> bool {
    let parent_of = |m: ModeId| {
        lines
            .iter()
            .find(|l| l.mode.id == m)
            .and_then(|l| l.parent.as_ref().map(|p| p.id))
    };
    let Some(parent) = parent_of(mode) else {
        return false; // the root, or unknown
    };
    if parent == target {
        return false;
    }
    // Walk up from the target: meeting `mode` means it's one of its descendants (or itself).
    let mut current = Some(target);
    for _ in 0..=lines.len() {
        match current {
            Some(m) if m == mode => return false,
            Some(m) => current = parent_of(m),
            None => return true,
        }
    }
    false
}

/// The delete question: what the mode has, removed with it ("Combat has:" then one bullet each),
/// and the notes: its children moving up, the start mode falling back.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeleteText {
    pub has: Vec<String>,
    pub notes: Vec<String>,
}

pub fn delete_text(w: &Words, lines: &[ModeLine], report: &DeleteReport) -> DeleteText {
    let name = |m: ModeId| {
        lines
            .iter()
            .find(|l| l.mode.id == m)
            .map_or(String::new(), |l| l.mode.name.clone())
    };
    let mut out = DeleteText::default();
    let parent = name(report.parent);
    for child in &report.children {
        out.notes.push(w.get(
            "modes.delete_moves",
            &[("mode", &name(*child)), ("parent", &parent)],
        ));
    }
    let goes = [
        ("modes.delete_inputs", report.inputs),
        ("modes.delete_zones", report.zones),
        ("modes.delete_switches", report.switches),
        ("modes.delete_conditions", report.conditions),
        ("modes.delete_leds", report.leds),
    ];
    for (key, n) in goes {
        if n > 0 {
            out.has.push(w.count(key, n, &[]));
        }
    }
    if report.was_start {
        out.notes
            .push(w.get("modes.delete_start", &[("parent", &parent)]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModeRef;
    use sidestick_core::led::Color;

    fn line(id: usize, depth: usize, parent: Option<usize>) -> ModeLine {
        let r = |i: usize| ModeRef {
            id: ModeId(i),
            key: sidestick_core::profile::ItemId(i as u32),
            name: ["Default", "Combat", "Missile", "Ground", "Torpedo"][i].to_string(),
            color: Color::rgb(0, 0, 0),
        };
        ModeLine {
            mode: r(id),
            depth,
            start: id == 0,
            parent: parent.map(r),
            changes: (0, 0),
            switched_by: 0,
        }
    }

    /// Default → Combat → (Missile, Torpedo), Default → Ground; depth first.
    fn tree() -> Vec<ModeLine> {
        vec![
            line(0, 0, None),
            line(1, 1, Some(0)),
            line(2, 2, Some(1)),
            line(4, 2, Some(1)),
            line(3, 1, Some(0)),
        ]
    }

    #[test]
    fn leaves_take_columns_and_parents_sit_over_their_children() {
        let (places, columns) = layout(&tree());
        let at = |m: usize| *places.iter().find(|p| p.mode == ModeId(m)).unwrap();
        assert_eq!(columns, 3);
        assert_eq!((at(2).column, at(4).column, at(3).column), (0.0, 1.0, 2.0));
        assert_eq!(at(1).column, 0.5);
        assert_eq!(at(0).column, 1.25);
        assert_eq!((at(0).row, at(1).row, at(2).row), (0, 1, 2));
        assert_eq!(at(2).parent, Some(ModeId(1)));
        // Default alone: one column.
        assert_eq!(layout(&[line(0, 0, None)]).1, 1);
    }

    #[test]
    fn drops_never_loop() {
        let t = tree();
        assert!(!can_drop(&t, ModeId(0), ModeId(3)), "the root");
        assert!(!can_drop(&t, ModeId(1), ModeId(2)), "onto its child");
        assert!(!can_drop(&t, ModeId(1), ModeId(1)), "onto itself");
        assert!(!can_drop(&t, ModeId(1), ModeId(0)), "onto its parent");
        assert!(can_drop(&t, ModeId(1), ModeId(3)));
        assert!(can_drop(&t, ModeId(2), ModeId(0)));
    }

    #[test]
    fn the_delete_question_says_what_moves_and_what_goes() {
        let w = Words::english();
        let report = DeleteReport {
            children: vec![ModeId(2)],
            parent: ModeId(0),
            inputs: 2,
            zones: 0,
            switches: 1,
            conditions: 0,
            leds: 0,
            was_start: true,
        };
        assert_eq!(
            delete_text(&w, &tree(), &report),
            DeleteText {
                has: vec!["stacks on 2 inputs".into(), "1 switch to it".into()],
                notes: vec![
                    "Missile will move under Default.".into(),
                    "Default will be the start mode.".into(),
                ],
            }
        );
    }
}
