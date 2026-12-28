//! The cockpit's brightness (DESIGN.md "Brightness: one level for the cockpit"): one level for every device that can
//! follow, moved by hand. The level lives in the app, beside the engine: an action only asks for a step ([`Turn`]), and the
//! level applies last, to the colors as they're sent ([`Level::apply`]).

use serde::{Deserialize, Serialize};

use crate::led::Color;

/// What a "Brightness" action asks for: a step up or down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Turn {
    #[default]
    Up,
    Down,
}

impl Turn {
    /// Its word in a profile: `brightness = "up"`.
    pub fn word(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Down => "down",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        [Self::Up, Self::Down]
            .into_iter()
            .find(|t| t.word() == word)
    }

    /// The steps it asks for: up is positive.
    pub fn steps(self) -> i32 {
        match self {
            Self::Up => 1,
            Self::Down => -1,
        }
    }
}

/// The level, 1 to 10. 10 is full, where a new install starts; never black.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(from = "u8", into = "u8")]
pub struct Level(u8);

impl Default for Level {
    fn default() -> Self {
        Self::FULL
    }
}

/// Kept within its ends: a hand-written 0 is the lowest, never black.
impl From<u8> for Level {
    fn from(n: u8) -> Self {
        Self(n.clamp(Self::LOWEST.0, Self::FULL.0))
    }
}

impl From<Level> for u8 {
    fn from(l: Level) -> u8 {
        l.0
    }
}

impl Level {
    pub const LOWEST: Self = Self(1);
    pub const FULL: Self = Self(10);

    /// 1 to 10.
    pub fn get(self) -> u8 {
        self.0
    }

    /// Moved by this many steps, stopping at the ends.
    pub fn moved(self, steps: i32) -> Self {
        let n = i32::from(self.0).saturating_add(steps);
        Self(n.clamp(i32::from(Self::LOWEST.0), i32::from(Self::FULL.0)) as u8)
    }

    /// A color as it's sent at this level: every channel scaled alike, so its hue stays and a dim one stays dimmer than a
    /// full one. One that's lit stays lit (EDGE_CASES G26): its strongest channel never goes under `least`, the least the
    /// device shows (nor above what it was); a floor per light, not per channel, or a mixed color would change.
    pub fn apply(self, color: Color, least: u8) -> Color {
        let top = u32::from(color.r.max(color.g).max(color.b));
        if top == 0 || self == Self::FULL {
            return color;
        }
        // The strongest channel in tenths, so the floor and the scale are rounded once.
        let wanted = (top * u32::from(self.0))
            .max(u32::from(least) * 10)
            .min(top * 10);
        let scaled = |v: u8| ((u32::from(v) * wanted + top * 5) / (top * 10)) as u8;
        Color::rgb(scaled(color.r), scaled(color.g), scaled(color.b))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::led::Brightness;

    #[test]
    fn the_level_stops_at_its_ends() {
        assert_eq!(Level::default(), Level::FULL);
        assert_eq!(Level::from(0), Level::LOWEST, "never black");
        assert_eq!(Level::from(200), Level::FULL);
        assert_eq!(Level::from(4).moved(1).get(), 5);
        assert_eq!(Level::from(4).moved(-9), Level::LOWEST);
        assert_eq!(Level::from(4).moved(i32::MAX), Level::FULL);
        assert_eq!(Level::LOWEST.moved(0), Level::LOWEST);
    }

    #[test]
    fn full_changes_no_color_and_off_stays_off() {
        for (_, c) in Color::NAMED {
            assert_eq!(Level::FULL.apply(c, 20), c);
        }
        for n in 1..=10 {
            assert_eq!(Level::from(n).apply(Color::OFF, 20), Color::OFF);
        }
    }

    /// G26, and "it's relative" (point 4): at every level what's lit stays lit, and a dim color is never brighter than its
    /// full one.
    #[test]
    fn a_lit_color_stays_lit_at_every_level() {
        for n in 1..=10 {
            let level = Level::from(n);
            for (name, c) in Color::NAMED.iter().filter(|(name, _)| *name != "off") {
                let (full, dim) = (level.apply(*c, 1), level.apply(c.at(Brightness::Dim), 1));
                let top = |c: Color| c.r.max(c.g).max(c.b);
                assert!(top(dim) >= 1, "{name} at {n}");
                assert!(top(dim) < top(full), "{name} at {n}: {dim} under {full}");
            }
            assert_ne!(level.apply(Color::rgb(1, 0, 0), 1), Color::OFF);
        }
    }

    #[test]
    fn a_mixed_color_keeps_its_hue() {
        let orange = Color::rgb(255, 128, 0);
        assert_eq!(Level::from(5).apply(orange, 1), Color::rgb(128, 64, 0));
        assert_eq!(Level::LOWEST.apply(orange, 1), Color::rgb(26, 13, 0));
        // The floor lifts the whole light, not its green alone.
        assert_eq!(Level::LOWEST.apply(orange, 40), Color::rgb(40, 20, 0));
        // A color weaker than the floor already: as it is, never brighter than set.
        assert_eq!(
            Level::LOWEST.apply(Color::rgb(10, 5, 0), 40),
            Color::rgb(10, 5, 0)
        );
    }
}
