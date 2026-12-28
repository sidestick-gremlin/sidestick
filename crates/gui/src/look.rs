//! The style guide's numbers (DESIGN.md "GUI", "The style guide"; [style.html](../../../docs/gui/style.html)), as
//! plain numbers tested anywhere: the four text sizes and each level's sign, its shape and its mark. The theme
//! (`theme.rs`, Windows only) turns them into egui text styles and paint.

use sidestick_core::level::Level;

/// The four named text sizes: every part takes one. Icons drawn as glyphs keep their own sizes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextSize {
    /// A screen's or a window's title, the doctor's summary.
    Title,
    /// A dialog's title, a section, a card's name, the doctor's big buttons.
    Heading,
    /// Everything else: egui's own body size.
    Body,
    /// Labels on drawings (zones, axes, the LED editor), tags, counts.
    Small,
}

impl TextSize {
    pub const ALL: [Self; 4] = [Self::Title, Self::Heading, Self::Body, Self::Small];

    /// Its size in points, before the window's zoom.
    pub const fn px(self) -> f32 {
        match self {
            Self::Title => 18.0,
            Self::Heading => 15.0,
            Self::Body => 12.5,
            Self::Small => 11.0,
        }
    }

    /// The named size an old size in pixels becomes: 17 and up a title, 14 to 16 a heading,
    /// 12 to 13 the body, 11 and under small.
    pub fn of_old(px: f32) -> Self {
        if px >= 17.0 {
            Self::Title
        } else if px >= 14.0 {
            Self::Heading
        } else if px >= 12.0 {
            Self::Body
        } else {
            Self::Small
        }
    }
}

/// How much bigger a level's sign is than its text: readable at a glance.
pub const SIGN_SCALE: f32 = 1.35;
/// The gap between a sign and its text, times the text's size.
pub const SIGN_GAP: f32 = 0.35;
/// The footer's sign, smaller than the 1.35 rule gives its body text (17): 14.
pub const FOOTER_SIGN: f32 = 14.0;

/// What a status row's circle shows (style.html "Status row", "Waiting"): a gray ring while it waits its turn, a
/// spinner only while its check runs, then its level's sign.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RowSign {
    Waiting,
    Running,
    Level(Level),
}

/// A status row's badge tint: its level's color at this strength on the row (style.html "Badge": "a faint tint").
pub const BADGE_TINT: f32 = 0.16;

/// A sign's width (and height) beside a text of `text_px`.
pub fn sign_px(text_px: f32) -> f32 {
    text_px * SIGN_SCALE
}

/// The grid a sign is drawn on (style.html: a 24-unit box), scaled to the sign's size.
pub const GRID: f32 = 24.0;
/// The mark's line width on that grid.
pub const MARK_WIDTH: f32 = 2.6;
/// The mark's color: the window's background, readable on all six level colors (style.html 2b).
pub const INK: (u8, u8, u8) = (0x1f, 0x1e, 0x1c);

/// A sign's filled shape.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Base {
    /// Center and radius.
    Circle((f32, f32), f32),
    /// Three corners: orange's.
    Triangle([(f32, f32); 3]),
}

/// A level's sign on the [`GRID`]: its shape, then its mark as lines (each a polyline of [`MARK_WIDTH`], round ends)
/// and dots (center and radius), all in [`INK`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sign {
    pub base: Base,
    pub lines: &'static [&'static [(f32, f32)]],
    pub dots: &'static [((f32, f32), f32)],
}

const CIRCLE: Base = Base::Circle((12.0, 12.0), 11.0);

/// Each level's sign (DESIGN.md GUI "Levels", "The signs in shape"; style.html's drawing): red a circle with ✕, orange
/// a triangle with !, yellow a circle with ➜, blue a circle with a dot, gray a circle with i, green a circle with ✓.
pub fn sign(level: Level) -> Sign {
    match level {
        Level::Red => Sign {
            base: CIRCLE,
            lines: &[&[(8.0, 8.0), (16.0, 16.0)], &[(16.0, 8.0), (8.0, 16.0)]],
            dots: &[],
        },
        Level::Orange => Sign {
            base: Base::Triangle([(12.0, 2.2), (23.0, 21.8), (1.0, 21.8)]),
            lines: &[&[(12.0, 9.0), (12.0, 14.5)]],
            dots: &[((12.0, 18.0), 1.5)],
        },
        Level::Yellow => Sign {
            base: CIRCLE,
            lines: &[
                &[(6.5, 12.0), (16.5, 12.0)],
                &[(12.5, 7.5), (17.0, 12.0), (12.5, 16.5)],
            ],
            dots: &[],
        },
        Level::Blue => Sign {
            base: CIRCLE,
            lines: &[],
            dots: &[((12.0, 12.0), 3.6)],
        },
        Level::Gray => Sign {
            base: CIRCLE,
            lines: &[&[(12.0, 11.0), (12.0, 17.0)]],
            dots: &[((12.0, 7.4), 1.5)],
        },
        Level::Green => Sign {
            base: CIRCLE,
            lines: &[&[(7.0, 12.5), (10.5, 16.0), (17.0, 8.5)]],
            dots: &[],
        },
    }
}

/// The record mark ("● Record", the recording line): a plain red disc, smaller than a sign as the old glyph was; not
/// a level's sign (the red level's circle carries its ✕).
pub const RECORD: Sign = Sign {
    base: Base::Circle((12.0, 12.0), 7.0),
    lines: &[],
    dots: &[],
};

impl Base {
    /// Whether a point of the grid is inside the shape, `margin` units in from its edge.
    pub fn holds(&self, (x, y): (f32, f32), margin: f32) -> bool {
        match *self {
            Base::Circle((cx, cy), r) => (x - cx).hypot(y - cy) <= r - margin,
            Base::Triangle(t) => (0..3).all(|i| {
                let (a, b) = (t[i], t[(i + 1) % 3]);
                let c = t[(i + 2) % 3];
                // The signed distance to edge a-b, positive on c's side.
                let side = |p: (f32, f32)| {
                    ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0))
                        / (b.0 - a.0).hypot(b.1 - a.1)
                };
                side((x, y)) * side(c).signum() >= margin
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_sizes_from_big_to_small() {
        let px: Vec<f32> = TextSize::ALL.iter().map(|s| s.px()).collect();
        assert_eq!(px, [18.0, 15.0, 12.5, 11.0]);
        assert_eq!(TextSize::Body.px(), 12.5, "egui's own body size");
    }

    #[test]
    fn the_old_sizes_moved_as_agreed() {
        use TextSize::*;
        for (old, new) in [
            (10.0, Small),
            (11.0, Small),
            (12.0, Body),
            (12.5, Body),
            (13.0, Body),
            (14.0, Heading),
            (15.0, Heading),
            (16.0, Heading),
            (17.0, Title),
            (18.0, Title),
            (20.0, Title),
            (22.0, Title),
        ] {
            assert_eq!(TextSize::of_old(old), new, "{old}");
        }
    }

    #[test]
    fn every_level_has_a_sign_of_its_own() {
        let signs: Vec<Sign> = Level::ALL.iter().map(|&l| sign(l)).collect();
        for (i, a) in signs.iter().enumerate() {
            assert!(
                !a.lines.is_empty() || !a.dots.is_empty(),
                "{:?} has a mark",
                Level::ALL[i]
            );
            for b in &signs[i + 1..] {
                assert_ne!(a, b);
            }
            assert_ne!(*a, RECORD, "the record mark isn't a level's");
        }
        let triangles: Vec<Level> = Level::ALL
            .into_iter()
            .filter(|&l| matches!(sign(l).base, Base::Triangle(_)))
            .collect();
        assert_eq!(
            triangles,
            [Level::Orange],
            "orange alone keeps its triangle"
        );
    }

    #[test]
    fn every_mark_sits_inside_its_shape() {
        for l in Level::ALL {
            let s = sign(l);
            for line in s.lines {
                assert!(line.len() >= 2, "{l:?}");
                for &p in *line {
                    assert!(s.base.holds(p, MARK_WIDTH / 2.0), "{l:?} {p:?}");
                }
            }
            for &(c, r) in s.dots {
                assert!(s.base.holds(c, r), "{l:?} {c:?}");
            }
        }
    }

    #[test]
    fn a_sign_is_a_third_bigger_than_its_text() {
        assert_eq!(sign_px(12.5), 12.5 * 1.35);
        assert!(
            sign_px(TextSize::Small.px()) > 14.0,
            "the smallest still reads"
        );
    }
}
