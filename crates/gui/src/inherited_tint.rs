//! An inherited input's color in the inputs list (DESIGN.md "Device view", the inputs; sketch
//! `docs/gui/inherited-tint.html`): the color of the mode its stack lives in,
//! mixed into the faint gray, then scaled back to the faint gray's brightness. Dimmed, never the mode's full color, so
//! the shown mode's own rows (white) stay the ones that stand out. Pure, tested anywhere.

/// The faint gray of the dark theme (`theme::DARK.faint`): the brightness an inherited row keeps.
pub const FAINT: [u8; 3] = [0x88, 0x87, 0x80];

/// How much of the mode's color goes in.
pub const STRENGTH: f32 = 0.54;

fn lum([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// The sketch's `tint()`: `mode` mixed toward [`FAINT`] by `t`, then scaled to [`FAINT`]'s luminance.
pub fn tint(mode: [u8; 3], t: f32) -> [u8; 3] {
    let faint = FAINT.map(f32::from);
    let mixed: [f32; 3] = std::array::from_fn(|i| faint[i] * (1.0 - t) + f32::from(mode[i]) * t);
    let k = lum(faint) / lum(mixed).max(1.0);
    mixed.map(|v| (v * k).round().min(255.0) as u8)
}

/// An inherited row's color at [`STRENGTH`].
pub fn inherited(mode: [u8; 3]) -> [u8; 3] {
    tint(mode, STRENGTH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tint_keeps_the_faint_grays_brightness_and_leans_to_the_mode() {
        let pink = [0xe8, 0x4a, 0x8f];
        let c = inherited(pink);
        let l = |c: [u8; 3]| lum(c.map(f32::from));
        assert!((l(c) - l(FAINT)).abs() < 1.5, "{c:?}");
        assert!(c[0] > c[1], "pinkish: {c:?}");
        assert_eq!(tint(pink, 0.0), FAINT, "none of it: the gray");
        // The sketch's own numbers: Default's purple at 54 %.
        assert_eq!(inherited([0x70, 0x62, 0xeb]), [136, 127, 205]);
    }

    #[test]
    fn black_or_white_never_breaks_it() {
        let _ = inherited([0, 0, 0]);
        let w = inherited([255, 255, 255]);
        assert!(w.iter().all(|&v| v > 0x60));
    }
}
