//! "Set an axis to…" (DESIGN.md "Set an axis"): a button puts an axis moved by steps ([`crate::stepped`]) at a place, as an
//! action of its own or a cycle's row. Only such an axis: SideStick holds its value, a stick is where the hand puts it. The
//! place is the axis's own, never what it makes of a saturation or a trim. When it moves: [`crate::eval`].

use std::ops::RangeInclusive;

use crate::input::InputRef;
use crate::profile::ActionKind;
use crate::stepped::stepped_of;

/// Where an axis can be put, in %.
pub const PLACES: RangeInclusive<f64> = -100.0..=100.0;

/// The axis and its place.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct SetAxis {
    /// An axis moved by steps, by its input. None: not picked yet, or deleted since: it does nothing (EDGE_CASES T21).
    pub axis: Option<InputRef>,
    /// In %, from -100 to 100.
    pub to: f64,
}

impl SetAxis {
    /// Whether the editor and the file take it: an axis moved by steps or none yet, a place inside its travel.
    pub fn is_valid(&self) -> bool {
        self.axis.is_none_or(|a| stepped_of(a).is_some()) && PLACES.contains(&self.to)
    }

    /// Its place as the axis holds it, -1 … 1.
    pub fn value(&self) -> f64 {
        (self.to / 100.0).clamp(-1.0, 1.0)
    }
}

impl ActionKind {
    /// What it sets: an action's own, each of a cycle's rows'.
    pub fn axes_set(&self) -> impl Iterator<Item = &SetAxis> {
        let (own, rows) = match self {
            Self::SetAxis(s) => (Some(s), &[][..]),
            Self::Cycle { rows } => (None, rows.as_slice()),
            _ => (None, &[][..]),
        };
        own.into_iter()
            .chain(rows.iter().filter_map(|r| r.set_axis()))
    }

    /// [`Self::axes_set`], to change.
    pub fn axes_set_mut(&mut self) -> impl Iterator<Item = &mut SetAxis> {
        let (own, rows) = match self {
            Self::SetAxis(s) => (Some(s), &mut [][..]),
            Self::Cycle { rows } => (None, rows.as_mut_slice()),
            _ => (None, &mut [][..]),
        };
        own.into_iter()
            .chain(rows.iter_mut().filter_map(|r| r.set_axis_mut()))
    }
}
