//! A strip's bar: how far it is, filled from the bottom. Pure: a value in, the strip's picture out.
//!
//! The whole strip each time, never only the rows that change: on the real device a white line stayed behind where the
//! finger had landed.

use super::pad::{HEIGHT, KEYS_LEFT};

/// The strip's width: the bar in its middle.
pub const WIDTH: u16 = KEYS_LEFT;
const MARGIN: u16 = 10;
/// The outline's thickness: it shows how far the bar goes.
const LINE: u16 = 2;

/// RGB565: the filled part, as white as the keys' numbers ([`super::panel`]), the outline, a gray, and the rest, as black as the keys.
pub const FILLED: u16 = 0xFF1A;
const OUTLINE: u16 = 0x52AA;
const BLACK: u16 = 0;

/// How many rows are filled at `value` (-1 to 1): none at the bottom, all of them at the top.
pub fn level(value: f64) -> u16 {
    ((value.clamp(-1.0, 1.0) + 1.0) / 2.0 * f64::from(HEIGHT)).round() as u16
}

/// The strip with this many rows filled, a row after the other from the top.
pub fn picture(level: u16) -> Vec<u16> {
    let bar = MARGIN..WIDTH - MARGIN;
    let inside = MARGIN + LINE..WIDTH - MARGIN - LINE;
    (0..HEIGHT)
        .flat_map(|y| (0..WIDTH).map(move |x| (x, y)))
        .map(|(x, y)| {
            if !bar.contains(&x) {
                BLACK
            } else if y >= HEIGHT - level.min(HEIGHT) {
                FILLED
            } else if inside.contains(&x) && (LINE..HEIGHT - LINE).contains(&y) {
                BLACK
            } else {
                OUTLINE
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_at_the_bottom_full_at_the_top() {
        assert_eq!((level(-1.0), level(0.0), level(1.0)), (0, 135, 270));
        assert_eq!((level(-3.0), level(3.0)), (0, 270));
    }

    #[test]
    fn the_bar_fills_from_the_bottom() {
        for level in [0, 1, 135, 269, 270, 999] {
            let p = picture(level);
            assert_eq!(p.len(), 60 * 270);
            let filled = usize::from(level.min(270));
            assert_eq!(p.iter().filter(|&&c| c == FILLED).count(), 40 * filled);
            let row = |y: usize| &p[y * 60..][..60];
            assert!((270 - filled..270).all(|y| row(y)[10..50].iter().all(|&c| c == FILLED)));
            // Black on each side, as the keys beside it.
            assert!((0..270).all(|y| row(y)[..10] == [BLACK; 10] && row(y)[50..] == [BLACK; 10]));
        }
        let p = picture(100);
        assert_eq!(
            (p[30], p[100 * 60 + 10], p[100 * 60 + 30]),
            (OUTLINE, OUTLINE, BLACK)
        );
    }
}
