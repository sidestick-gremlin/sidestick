//! A key's look (DESIGN.md "The Screen action", point 11): which picture shows a value, and what its needle, its bar or its ring goes
//! over. Pure; the drawing is `sidestick-draw`'s.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

/// How a value is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ValueLook {
    #[default]
    Number,
    /// A full circle. Centered, it fills both ways from the top.
    Ring,
    /// A needle.
    Dial(Turned),
    Bar,
    /// Its last [`GRAPH`](super::GRAPH).
    Graph,
}

impl ValueLook {
    /// Its word in a profile.
    pub fn word(self) -> &'static str {
        match self {
            Self::Number => "number",
            Self::Ring => "ring",
            Self::Dial(_) => "dial",
            Self::Bar => "bar",
            Self::Graph => "graph",
        }
    }

    /// Whether a strip's part, narrower, has it.
    pub fn on_strip(self) -> bool {
        matches!(self, Self::Number | Self::Bar)
    }

    /// Whether a zone shows as a mark on it: one with a scale to read it on.
    pub fn has_marks(self) -> bool {
        matches!(self, Self::Ring | Self::Dial(_) | Self::Bar)
    }
}

/// The side a dial is turned to, and so where its low end is: on the left, but at the top turned to the right (flaps go down), at the
/// bottom turned to the left (a pitch trim).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Turned {
    #[default]
    Up,
    Right,
    Down,
    Left,
}

impl Turned {
    pub const ALL: [Turned; 4] = [Turned::Up, Turned::Right, Turned::Down, Turned::Left];

    /// Its word in a profile.
    pub fn word(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Right => "right",
            Self::Down => "down",
            Self::Left => "left",
        }
    }
}

/// An icon by its name ("airplane-landing"). One this version doesn't have is no error: the key shows its words alone.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Icon(Arc<str>);

impl Icon {
    pub fn name(&self) -> &str {
        &self.0
    }
}

impl FromStr for Icon {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        match (1..=40).contains(&s.len()) && s.chars().all(plain) {
            true => Ok(Self(s.into())),
            false => Err(format!("{s:?} isn't an icon's name (\"airplane-landing\")")),
        }
    }
}

impl fmt::Display for Icon {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// The two ends the user typed for a game's number, in its unit.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Ends {
    pub from: Option<f64>,
    pub to: Option<f64>,
}

// Finite numbers only (`is_valid`): equality is total.
impl Eq for Ends {}

impl Ends {
    /// None typed.
    pub fn is_empty(&self) -> bool {
        self.from.is_none() && self.to.is_none()
    }

    /// Whether the file takes them: finite, the low one under the high one.
    pub fn is_valid(&self) -> bool {
        let finite = [self.from, self.to]
            .into_iter()
            .flatten()
            .all(f64::is_finite);
        finite && !matches!((self.from, self.to), (Some(a), Some(b)) if a >= b)
    }

    /// The scale they make, in last digits. None: one is missing, nobody knows the range.
    pub fn scale(&self, decimals: u8) -> Option<Scale> {
        let digits = |v: f64| (v * 10f64.powi(i32::from(decimals))).round() as i64;
        let (low, high) = (digits(self.from?), digits(self.to?));
        (low < high).then_some(Scale {
            low,
            high,
            known: true,
        })
    }
}

/// What a gauge goes over, in last digits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Scale {
    pub low: i64,
    pub high: i64,
    /// Nobody knows the range: it grew to hold what was read ([`Self::grown`]). A graph then fits its own.
    pub known: bool,
}

impl Scale {
    pub fn of((low, high): (i64, i64)) -> Self {
        Self {
            low,
            high,
            known: true,
        }
    }

    /// The one that holds all that was read: to 100, then 200, 500, 1000… in the number's unit, and as far under zero once it went there.
    pub fn grown((low, high): (i64, i64), decimals: u8) -> Self {
        let far = low.unsigned_abs().max(high.unsigned_abs());
        let far = if low < 0 { far } else { high.unsigned_abs() };
        let mut top = 100 * 10i64.pow(u32::from(decimals));
        // 1, 2, 5, 10: twice, two and a half times, twice.
        for step in [(2, 1), (5, 2), (2, 1)].into_iter().cycle() {
            if top.unsigned_abs() >= far {
                break;
            }
            match (top / step.1).checked_mul(step.0) {
                Some(next) => top = next,
                None => break,
            }
        }
        Self {
            low: if low < 0 { -top } else { 0 },
            high: top,
            known: false,
        }
    }

    /// Where a number is on it, 0 at its low end to 1 at its high one.
    pub fn place(&self, number: i64) -> f64 {
        let (low, high) = (self.low as f64, self.high as f64);
        if low >= high {
            return 0.0;
        }
        ((number as f64 - low) / (high - low)).clamp(0.0, 1.0)
    }

    /// Where a ring or a bar fills from: zero's place, else the low end.
    pub fn zero(&self) -> f64 {
        self.place(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_scale_grows_by_steps() {
        let top = |read, decimals| {
            let s = Scale::grown(read, decimals);
            assert!(!s.known);
            (s.low, s.high)
        };
        for (high, to) in [
            (0, 100),
            (100, 100),
            (101, 200),
            (320, 500),
            (501, 1000),
            (11_800, 20_000),
            (41_000, 50_000),
        ] {
            assert_eq!(top((0, high), 0), (0, to), "{high}");
        }
        assert_eq!(top((0, 1423), 1), (0, 2000), "142.3: to 200");
        // Under zero once: as far on both sides, zero in the middle.
        assert_eq!(top((-3, 100), 0), (-100, 100));
        assert_eq!(top((-1800, 700), 0), (-2000, 2000));
        // A number out of all sense: no panic.
        assert!(top((0, i64::MAX), 3).1 > 1 << 60);
        assert!(top((i64::MIN, 0), 0).0 < 0);
    }

    #[test]
    fn a_place_on_a_scale() {
        let centered = Scale::of((-30, 30));
        assert_eq!(
            [-30, 0, 15, 30, 99].map(|n| centered.place(n)),
            [0.0, 0.5, 0.75, 1.0, 1.0]
        );
        assert_eq!(centered.zero(), 0.5);
        assert_eq!(Scale::of((0, 100)).zero(), 0.0);
        // From 60 to 200: zero is under it, it fills from its low end.
        assert_eq!(Scale::of((60, 200)).zero(), 0.0);
        assert_eq!(Scale::of((5, 5)).place(5), 0.0);
        assert!(Scale::of((i64::MIN, i64::MAX)).place(0) > 0.4);
    }

    #[test]
    fn both_ends_typed_make_a_scale() {
        let ends = |from, to| Ends { from, to };
        let scale = ends(Some(-20.0), Some(99.95)).scale(1).unwrap();
        assert_eq!((scale.low, scale.high, scale.known), (-200, 1000, true));
        assert_eq!(ends(Some(0.0), None).scale(0), None);
        // Under a digit apart: no scale to draw.
        assert_eq!(ends(Some(0.1), Some(0.2)).scale(0), None);
        assert!(ends(None, None).is_empty() && ends(None, None).is_valid());
        assert!(!ends(Some(5.0), Some(5.0)).is_valid());
        assert!(!ends(Some(f64::NAN), None).is_valid());
    }

    #[test]
    fn an_icons_name() {
        assert_eq!(
            "airplane-landing".parse::<Icon>().unwrap().name(),
            "airplane-landing"
        );
        for wrong in ["", "Gear", "../gear", "a b", &"a".repeat(41)] {
            assert!(wrong.parse::<Icon>().is_err(), "{wrong}");
        }
    }
}
