//! What "Add without them" takes with it, in the question on a removed device (EDGE_CASES P25): the axes made from its buttons, what
//! they moved, the buttons that set them and the merges that read one.

use sidestick_core::modifier::ModifierKind;

use crate::i18n::Words;
use crate::model::OwnAxes;

/// A line each; the conditions it breaks are listed after the last one. `parked`: its stacks are what's asked about, so the axes are
/// named here, else the title does.
pub fn lines(w: &Words, own: &OwnAxes, parked: bool) -> Vec<String> {
    let names = w.list(&own.names);
    let mut out = Vec::new();
    if parked {
        out.push(w.count("home.without_axes", own.names.len(), &[("names", &names)]));
    }
    for kind in ModifierKind::ALL {
        let mut places: Vec<String> = (own.moves.iter().filter(|l| l.kind == kind))
            .map(|l| crate::used_list::line(w, &l.place))
            .collect();
        // On two outputs of one axis.
        places.dedup();
        if places.is_empty() {
            continue;
        }
        let key = match kind {
            ModifierKind::Saturation => "home.without_saturates",
            ModifierKind::Trim => "home.without_trims",
        };
        out.push(w.get(key, &[("places", &w.list(&places))]));
    }
    if own.set_by > 0 {
        out.push(w.count("home.without_sets", own.set_by, &[]));
    }
    if !own.merges.is_empty() {
        let names = w.list(&own.merges);
        out.push(w.count(
            "home.without_merges",
            own.merges.len(),
            &[("names", &names)],
        ));
    }
    out.push(w.get("home.without_undo", &[]));
    if !own.breaks.is_empty() {
        out.push(w.get("home.without_breaks", &[]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{MovedLine, Target, UseInput, UseLine};
    use sidestick_core::input::{Axis, Control, DeviceId, InputRef};
    use sidestick_core::output::{VJoyAxis, VJoyId};

    #[test]
    fn the_question_says_what_goes_and_what_waits() {
        let w = Words::english();
        let moved = |kind, axis| MovedLine {
            kind,
            place: UseLine {
                profile: None,
                device: "WarBRD".into(),
                input: UseInput::Control(Control::Axis(axis)),
                mode: None,
            },
            target: Target::VJoyAxis(VJoyAxis {
                device: VJoyId(2),
                axis,
            }),
            mode: Default::default(),
            at: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(1)),
                control: Control::Axis(axis),
            },
        };
        let mut own = OwnAxes {
            names: vec!["Zoom".into()],
            moves: Vec::new(),
            set_by: 0,
            merges: Vec::new(),
            breaks: Vec::new(),
        };
        let said = lines(&w, &own, true);
        assert_eq!(said.len(), 2);
        assert!(said[0].ends_with("takes out the axis made from its buttons: Zoom."));
        assert!(said[1].starts_with("Ctrl+Z"));
        own.names = vec!["Axis".into(), "Axis 2".into()];
        own.moves = vec![
            moved(ModifierKind::Trim, Axis::Y),
            moved(ModifierKind::Saturation, Axis::X),
            moved(ModifierKind::Saturation, Axis::Y),
        ];
        own.set_by = 1;
        own.merges = vec!["Both".into()];
        let said = lines(&w, &own, true);
        assert!(said[0].ends_with("the axes made from its buttons: Axis and Axis 2."));
        assert!(said[1].starts_with("The saturation of WarBRD › X axis and WarBRD › Y axis "));
        assert!(said[2].starts_with("The trim of WarBRD › Y axis "));
        assert!(said[3].starts_with("1 button sets "));
        assert!(said[4].contains("Both"));
        assert_eq!(said.len(), 6);
        // Nothing parked: the title has named them.
        assert_eq!(lines(&w, &own, false), said[1..]);
    }
}
