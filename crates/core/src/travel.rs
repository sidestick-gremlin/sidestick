//! Device space (DESIGN.md "Device space", EDGE_CASES Z2): every place on an axis (a zone, an axis condition's
//! range, a split's part) is stored as [`Travel`], **% of the axis's travel, 0 at its low stop to 100 at its high
//! stop**, the same for every axis. How the axis reads (centered -100 … 0 … 100, one-sided 0 % at rest) is only how
//! the GUI shows it ([`Reading`]), converted at the view like a translation: changing an axis's reading moves
//! nothing (Z10). Once calibration exists, the travel is the calibrated one.
//!
//! A type of its own, so the compiler refuses a shown % where a stored one is meant.

use std::fmt;

/// A place on an axis in device space: % of its travel, 0 (low stop) ..= 100 (high stop).
#[derive(Debug, Clone, Copy, PartialEq, PartialOrd, Default)]
pub struct Travel(pub f64);

/// How an axis reads, for showing places on it: `None` centered, `Some(rest_high)` one-sided, resting at the low
/// stop or, inverted, at the high one (O4).
pub type Reading = Option<bool>;

impl Travel {
    pub const LOW: Travel = Travel(0.0);
    pub const HIGH: Travel = Travel(100.0);

    /// On the device's -1 … 1.
    pub fn raw(self) -> f64 {
        self.0 / 50.0 - 1.0
    }

    pub fn from_raw(raw: f64) -> Self {
        Self((raw + 1.0) * 50.0)
    }

    /// Inside 0 ..= 100.
    pub fn is_valid(self) -> bool {
        (0.0..=100.0).contains(&self.0)
    }

    /// As the GUI shows it in this reading: centered -100 … 100, one-sided 0 % at rest … 100 % at full.
    pub fn shown(self, reading: Reading) -> f64 {
        match reading {
            None => self.0 * 2.0 - 100.0,
            Some(false) => self.0,
            Some(true) => 100.0 - self.0,
        }
    }

    /// A % shown in this reading, back in device space.
    pub fn from_shown(p: f64, reading: Reading) -> Self {
        Self(match reading {
            None => (p + 100.0) / 2.0,
            Some(false) => p,
            Some(true) => 100.0 - p,
        })
    }
}

impl fmt::Display for Travel {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} %", self.0)
    }
}

/// A range on an axis, `low ..= high` in device space, as the device's -1 … 1, low to high.
pub fn raw_range(low: Travel, high: Travel) -> (f64, f64) {
    let (a, b) = (low.raw(), high.raw());
    (a.min(b), a.max(b))
}

/// A range shown in a reading, low to high (an inverted lever turns it round).
pub fn shown_range((low, high): (Travel, Travel), reading: Reading) -> (f64, f64) {
    let (a, b) = (low.shown(reading), high.shown(reading));
    (a.min(b), a.max(b))
}

/// A shown range back in device space, low to high.
pub fn from_shown_range((low, high): (f64, f64), reading: Reading) -> (Travel, Travel) {
    let (a, b) = (
        Travel::from_shown(low, reading),
        Travel::from_shown(high, reading),
    );
    if a.0 <= b.0 { (a, b) } else { (b, a) }
}

/// "Edge here" (DESIGN.md "Hold inputs"): the whole zone moves, keeping its length, its nearest
/// edge on the held position; kept inside the travel (a zone pushed past a stop slides back against it, so that
/// edge lands a little off: dragged by hand then).
pub fn edge_here((low, high): (Travel, Travel), held: Travel) -> (Travel, Travel) {
    let (low, high) = if low.0 <= high.0 {
        (low.0, high.0)
    } else {
        (high.0, low.0)
    };
    // Never longer than the travel: the clamp below would panic (min above max). Can't happen with zones inside
    // 0-100, but the GUI thread would die on it.
    let length = (high - low).min(Travel::HIGH.0 - Travel::LOW.0);
    let low = if (held.0 - low).abs() <= (held.0 - high).abs() {
        held.0
    } else {
        held.0 - length
    };
    let low = low.clamp(Travel::LOW.0, Travel::HIGH.0 - length);
    (Travel(low), Travel(low + length))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edge_here_moves_the_whole_zone_its_nearest_edge_on_the_hand() {
        let lean_right = (Travel(80.0), Travel(100.0));
        assert_eq!(
            edge_here(lean_right, Travel(75.0)),
            (Travel(75.0), Travel(95.0)),
            "the low edge was nearer: the zone keeps its length"
        );
        let middle = (Travel(60.0), Travel(75.0));
        assert_eq!(
            edge_here(middle, Travel(80.0)),
            (Travel(65.0), Travel(80.0))
        );
        assert_eq!(
            edge_here(lean_right, Travel(90.0)),
            (Travel(80.0), Travel(100.0)),
            "past the stop: slides back against it"
        );
        assert_eq!(
            edge_here((Travel(0.0), Travel(20.0)), Travel(25.0)),
            (Travel(5.0), Travel(25.0))
        );
        assert_eq!(
            edge_here((Travel(20.0), Travel(10.0)), Travel(30.0)),
            (Travel(20.0), Travel(30.0)),
            "a range given high to low"
        );
        assert_eq!(
            edge_here((Travel(-10.0), Travel(120.0)), Travel(50.0)),
            (Travel(0.0), Travel(100.0)),
            "longer than the travel: the whole travel, no panic"
        );
    }

    #[test]
    fn one_place_reads_three_ways_and_comes_back() {
        // The last 5 % of the stroke, at the high stop.
        let (low, high) = (Travel(95.0), Travel(100.0));
        assert_eq!(shown_range((low, high), None), (90.0, 100.0));
        assert_eq!(shown_range((low, high), Some(false)), (95.0, 100.0));
        assert_eq!(shown_range((low, high), Some(true)), (0.0, 5.0));
        for reading in [None, Some(false), Some(true)] {
            let shown = shown_range((low, high), reading);
            assert_eq!(from_shown_range(shown, reading), (low, high), "{reading:?}");
        }
        let (a, b) = raw_range(low, high);
        assert!((a - 0.9).abs() < 1e-9 && b == 1.0, "{a} {b}");
        assert!((Travel::from_raw(0.9).0 - 95.0).abs() < 1e-9);
        assert!(Travel(100.0).is_valid() && !Travel(-1.0).is_valid());
    }
}
