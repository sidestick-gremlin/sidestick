//! "Set an axis to…", without egui (tested anywhere): what fills its field, its words and its card's warning (DESIGN.md "Set an
//! axis"; sketch `docs/gui/set-an-axis.html`). The same in an action's editor and in a cycle's row. Drawn by
//! `crate::set_axis_ui`.

use sidestick_core::cycle::CycleRow;
use sidestick_core::input::{Control, InputRef};
use sidestick_core::profile::ActionKind;
use sidestick_core::set_axis::{PLACES, SetAxis};
use sidestick_core::stepped::stepped_input;

use crate::i18n::Words;
use crate::model::{DeviceView, LineWarning};

/// What its two settings remember between frames.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SetAxisState {
    /// The field is blue: Ctrl + turn fills it.
    pub recording: bool,
    /// Why the last input didn't fill it.
    pub refused: Option<Refused>,
}

/// Why an input didn't fill the blue field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// An axis a hand moves: it's where the hand puts it.
    Held,
    /// A knob or a button that isn't an axis yet: "Make it an axis with another button…" makes one.
    NotAnAxis,
}

impl SetAxisState {
    /// Its settings open: with no axis yet, the field records at once.
    pub fn open(set: &SetAxis) -> Self {
        Self {
            recording: set.axis.is_none(),
            refused: None,
        }
    }

    /// The record button.
    pub fn record(&mut self) {
        self.recording = !self.recording;
        self.refused = None;
    }

    /// Ctrl + turn on `input`: a button moving an axis by steps stands for that axis, anything else is refused.
    pub fn touched(&mut self, view: &DeviceView, input: InputRef, set: &mut SetAxis) {
        if !self.recording {
            return;
        }
        if let Some(i) = view.stepped.iter().position(|a| a.moved_by(input)) {
            set.axis = Some(stepped_input(i));
            *self = Self::default();
            return;
        }
        self.refused = match input.control {
            Control::Axis(_) => Some(Refused::Held),
            Control::Button(_) if input.device.is_physical() => Some(Refused::NotAnAxis),
            _ => return,
        };
    }
}

/// A cycle's new row that sets an axis: as the last one that does, so only its number is left to type.
pub fn new_row(rows: &[CycleRow]) -> CycleRow {
    let last = rows.iter().rev().find_map(|r| r.set_axis().copied());
    last.unwrap_or_default().into()
}

/// A place typed or dragged, to a tenth of a %.
pub fn place(typed: f64) -> f64 {
    let typed = (typed * 10.0).round() / 10.0;
    typed.clamp(*PLACES.start(), *PLACES.end())
}

/// What a card says it sets: the axis by its name (None: it has none), its place in tenths of a %.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Said {
    pub axis: Option<String>,
    pub tenths: i32,
}

impl Said {
    pub fn of(set: &SetAxis, name: impl Fn(InputRef) -> Option<String>) -> Self {
        Self {
            axis: set.axis.and_then(name),
            tenths: (set.to * 10.0).round() as i32,
        }
    }

    /// "21 %", "-15.5 %".
    pub fn place(&self, w: &Words) -> String {
        let n = crate::describe::number(w, f64::from(self.tenths) / 10.0);
        w.get("stepped.percent", &[("n", &n)])
    }

    /// The action's card: "Saturation knob to 0 %".
    pub fn card(&self, w: &Words) -> String {
        match &self.axis {
            Some(axis) => w.get(
                "set_axis.card",
                &[("axis", axis), ("place", &self.place(w))],
            ),
            None => w.get("set_axis.add", &[]),
        }
    }

    /// The axis's name; "No axis" while there's none.
    pub fn name(&self, w: &Words) -> String {
        (self.axis.clone()).unwrap_or_else(|| w.get("set_axis.none", &[]))
    }

    /// A cycle's row: "Saturation knob 21 %".
    pub fn row(&self, w: &Words) -> String {
        format!("{} {}", self.name(w), self.place(w))
    }
}

/// The card's orange line (EDGE_CASES T21): an axis never picked, or deleted since.
pub fn warning(kind: &ActionKind) -> Option<LineWarning> {
    (kind.axes_set().any(|s| s.axis.is_none())).then_some(match kind {
        ActionKind::Cycle { .. } => LineWarning::RowSetsNoAxis,
        _ => LineWarning::SetsNoAxis,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::SteppedLine;
    use sidestick_core::input::{Axis, DeviceId};
    use sidestick_core::stepped::SteppedSpec;

    fn input(device: u128, control: Control) -> InputRef {
        InputRef {
            device: DeviceId(uuid::Uuid::from_u128(device)),
            control,
        }
    }

    fn knob(n: u16) -> InputRef {
        input(1, Control::Button(n))
    }

    /// Buttons 28 and 27 move "Saturation knob".
    fn view() -> DeviceView {
        DeviceView {
            stepped: vec![SteppedLine {
                spec: SteppedSpec {
                    name: "Saturation knob".into(),
                    up: knob(28),
                    down: knob(27),
                    reset: None,
                    clicks: 100,
                },
                breaks: Vec::new(),
                merge: None,
                moves: Vec::new(),
                set_by: 0,
            }],
            ..DeviceView::default()
        }
    }

    fn set(axis: Option<InputRef>, to: f64) -> SetAxis {
        SetAxis { axis, to }
    }

    #[test]
    fn the_blue_field_takes_a_knob_made_an_axis_only() {
        let v = view();
        let mut a = set(None, 21.0);
        let mut s = SetAxisState::open(&a);
        assert!(s.recording, "a new one records at once");
        s.touched(&v, input(2, Control::Axis(Axis::X)), &mut a);
        assert_eq!((s.refused, a.axis), (Some(Refused::Held), None));
        s.touched(&v, knob(21), &mut a);
        assert_eq!((s.refused, a.axis), (Some(Refused::NotAnAxis), None));
        assert!(s.recording, "still waiting");
        s.touched(&v, knob(27), &mut a);
        assert_eq!(a, set(Some(stepped_input(0)), 21.0), "its place kept");
        assert_eq!(s, SetAxisState::default());
        // Not recording: left alone.
        s.touched(&v, input(2, Control::Axis(Axis::X)), &mut a);
        assert_eq!(s, SetAxisState::default());
        assert!(!SetAxisState::open(&a).recording);
    }

    #[test]
    fn a_new_row_starts_from_the_last_one_that_sets_an_axis() {
        use sidestick_core::macros::Target;
        let key = CycleRow::tap(Target::Key(
            sidestick_core::keys::KeyCombo::parse("G").unwrap(),
        ));
        assert_eq!(
            new_row(std::slice::from_ref(&key)),
            SetAxis::default().into()
        );
        let last = set(Some(stepped_input(0)), -15.0);
        let rows = [set(None, 3.0).into(), last.into(), key];
        assert_eq!(new_row(&rows), last.into());
    }

    #[test]
    fn a_place_is_a_tenth_inside_the_travel() {
        assert_eq!(place(21.04), 21.0);
        assert_eq!(place(-15.55), -15.6);
        assert_eq!((place(250.0), place(-101.0)), (100.0, -100.0));
    }

    #[test]
    fn its_cards_words() {
        let w = Words::english();
        let name = |_| Some("Saturation knob".to_string());
        let said = |to| Said::of(&set(Some(stepped_input(0)), to), name);
        assert_eq!(said(0.0).card(&w), "Saturation knob to 0 %");
        assert_eq!(said(-15.5).card(&w), "Saturation knob to -15.5 %");
        assert_eq!(said(21.0).row(&w), "Saturation knob 21 %");
        let none = Said::of(&set(None, 21.0), name);
        assert_eq!(none.card(&w), "Set an axis to…");
        assert_eq!(none.row(&w), "No axis 21 %");
    }

    #[test]
    fn an_axis_gone_is_said() {
        let (there, gone) = (set(Some(stepped_input(0)), 1.0), set(None, 1.0));
        let cycle = |a: SetAxis, b: SetAxis| ActionKind::Cycle {
            rows: vec![a.into(), b.into()],
        };
        assert_eq!(warning(&ActionKind::SetAxis(there)), None);
        assert_eq!(
            warning(&ActionKind::SetAxis(gone)),
            Some(LineWarning::SetsNoAxis)
        );
        assert_eq!(warning(&cycle(there, there)), None);
        assert_eq!(
            warning(&cycle(there, gone)),
            Some(LineWarning::RowSetsNoAxis)
        );
    }
}
