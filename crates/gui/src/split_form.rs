//! The Split creator's state and rules, without egui (tested anywhere): sketch `docs/gui/merges-and-splits.html`
//! view 4, DESIGN.md "Merged and split axes" (T1, T7). Four handles on the axis's travel, in device space (0 at
//! its low stop, 100 at its high one): the low part's two ends, then the high part's. The two middle ones are the
//! split point (a small gap between the parts is fine); the outer ones trim each part.

use sidestick_core::output::VJoyAxis;
use sidestick_core::stack_edit::{SplitStart, SplitTakes, StackAt, StackEdit};
use sidestick_core::travel::{Reading, Travel};

use crate::i18n::Words;

/// The smallest part, in % of the travel.
pub const MIN_PART: f64 = 2.0;

/// The Split creator, open on one axis.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SplitForm {
    pub at: StackAt,
    /// How the axis reads: the values are shown that way (stored in device space).
    pub reading: Reading,
    /// The handles, device space, low to high.
    pub ends: [f64; 4],
    /// The parts' outputs, low part first, changed in the part cards.
    pub to: [VJoyAxis; 2],
    /// The axis's output the parts replace (EDGE_CASES T15).
    pub takes: Option<SplitTakes>,
}

impl SplitForm {
    /// Split in the middle, with a small gap (the sketch's 0-48 and 52-100).
    pub fn new(at: StackAt, reading: Reading, start: SplitStart) -> Self {
        Self {
            at,
            reading,
            ends: [0.0, 48.0, 52.0, 100.0],
            to: start.to,
            takes: start.takes,
        }
    }

    /// The vJoy axes shown as taken in the parts' menus: those the profile drives, but the one this split frees.
    pub fn taken(&self, driven: &[VJoyAxis]) -> Vec<VJoyAxis> {
        let freed = self.takes.map(|t| t.from);
        (driven.iter().copied())
            .filter(|a| Some(*a) != freed)
            .collect()
    }

    /// What goes with the output replaced, said only when there's something to lose: "Replaces vJoy 1 Z and its 2 curves."
    pub fn loses(&self, w: &Words) -> Option<String> {
        let t = self.takes.filter(|t| t.shaped)?;
        let output = crate::describe::target(w, &crate::model::Target::VJoyAxis(t.from));
        Some(w.count("split.replaces", t.curves, &[("output", &output)]))
    }

    /// Handle `n` dragged to `to` (device space), kept in order: each part at least [`MIN_PART`], the split
    /// handles never crossing (they may meet: no gap).
    pub fn drag(&mut self, n: usize, to: f64) {
        let e = self.ends;
        let to = to.clamp(0.0, 100.0);
        self.ends[n] = match n {
            0 => to.min(e[1] - MIN_PART),
            1 => to.max(e[0] + MIN_PART).min(e[2]),
            2 => to.min(e[3] - MIN_PART).max(e[1]),
            _ => to.max(e[2] + MIN_PART),
        }
        .round();
    }

    /// Handle `n` as the axis reads (centered -100 … 100, one-sided 0 at rest).
    pub fn shown(&self, n: usize) -> f64 {
        Travel(self.ends[n]).shown(self.reading)
    }

    /// What "Split" sends.
    pub fn edit(&self) -> (StackAt, StackEdit) {
        let t = |n: usize| Travel(self.ends[n]);
        (
            self.at,
            StackEdit::Split {
                low: (t(0), t(1)),
                high: (t(2), t(3)),
                to: self.to,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::{Axis, Control, DeviceId, InputRef};
    use sidestick_core::profile::ModeId;

    fn form(reading: Reading) -> SplitForm {
        let at = StackAt {
            mode: ModeId::DEFAULT,
            input: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(1)),
                control: Control::Axis(Axis::Z),
            },
            block: 0,
        };
        let v = |axis| VJoyAxis {
            device: sidestick_core::output::VJoyId(1),
            axis,
        };
        let start = SplitStart {
            to: [v(Axis::Rx), v(Axis::Z)],
            takes: Some(SplitTakes {
                from: v(Axis::Z),
                curves: 2,
                shaped: true,
                low: false,
            }),
        };
        SplitForm::new(at, reading, start)
    }

    #[test]
    fn the_axis_replaced_is_free_to_pick_and_its_curves_are_said_to_go() {
        let mut f = form(None);
        let [free, freed] = f.to;
        assert_eq!(f.taken(&[freed, free]), [free]);
        let (en, fr) = (Words::english(), Words::french());
        let said = |f: &SplitForm, w| f.loses(w);
        assert_eq!(
            said(&f, &en).as_deref(),
            Some("Replaces vJoy 1 Z and its 2 curves.")
        );
        f.takes.as_mut().unwrap().curves = 1;
        assert_eq!(
            said(&f, &en).as_deref(),
            Some("Replaces vJoy 1 Z and its curve.")
        );
        assert!(said(&f, &fr).unwrap().contains("sa courbe"));
        // One plain straight curve: nothing to lose, nothing said.
        f.takes.as_mut().unwrap().shaped = false;
        assert_eq!(said(&f, &en), None);
        f.takes = None;
        assert_eq!((said(&f, &en), f.taken(&[freed])), (None, vec![freed]));
    }

    #[test]
    fn the_handles_stay_in_order() {
        let mut f = form(Some(false));
        f.drag(1, 70.0);
        assert_eq!(
            f.ends,
            [0.0, 52.0, 52.0, 100.0],
            "the split handles meet, no further"
        );
        f.drag(0, 60.0);
        assert_eq!(f.ends[0], 50.0, "a part keeps 2 %");
        f.drag(3, -5.0);
        assert_eq!(f.ends[3], 54.0);
        f.drag(2, 20.0);
        assert_eq!(f.ends[2], 52.0);
    }

    #[test]
    fn values_show_in_the_axis_reading_and_go_out_in_device_space() {
        let f = form(None);
        assert_eq!((f.shown(0), f.shown(1), f.shown(3)), (-100.0, -4.0, 100.0));
        let lever = form(Some(true));
        assert_eq!(
            lever.shown(0),
            100.0,
            "a lever resting high: its low stop is full"
        );
        let (_, edit) = f.edit();
        assert_eq!(
            edit,
            StackEdit::Split {
                low: (Travel(0.0), Travel(48.0)),
                high: (Travel(52.0), Travel(100.0)),
                to: f.to,
            }
        );
    }
}
