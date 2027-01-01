//! A key's picture, and a strip's with its parts, as the device wants them: [`sidestick_draw`]'s, in its 16-bit colors, each corrected for
//! its screen ([`shown`]). Pure.

use sidestick_core::led::Color;
use sidestick_core::screen::layout::HEIGHT;
use sidestick_draw::Look;

use super::bar;
use super::panel::shown;
use super::strips::StripLook;

/// `look` on a screen `width` wide, RGB565, a row after the other.
pub fn picture(look: &Look, width: u16) -> Vec<u16> {
    let picture = sidestick_draw::whole(look, width, shown);
    picture.colors().map(rgb565).collect()
}

/// A whole strip, its parts over its bar: never a part alone ([`bar`]).
pub fn strip(look: &StripLook) -> Vec<u16> {
    let mut all = bar::picture(look.level);
    let size = usize::from(bar::WIDTH) * HEIGHT as usize;
    for (rows, part) in all.chunks_mut(size).zip(&look.parts) {
        if let Some(p) = part {
            rows.copy_from_slice(&picture(p, bar::WIDTH));
        }
    }
    all
}

fn rgb565(c: Color) -> u16 {
    let [r, g, b] = [c.r, c.g, c.b].map(u16::from);
    (r >> 3) << 11 | (g >> 2) << 5 | b >> 3
}

#[cfg(test)]
mod tests {
    use sidestick_core::screen::Face;

    use super::*;

    const WHITE: Color = Color::rgb(255, 255, 255);
    const BLUE: Color = Color::rgb(0, 0, 170);

    fn look(text: &str) -> Look {
        Look {
            face: Face::Text(text.into()),
            color: WHITE,
            background: BLUE,
            data: None,
            ring: None,
            trace: None,
            picture: None,
        }
    }

    #[test]
    fn colors() {
        assert_eq!(rgb565(WHITE), 0xFFFF);
        assert_eq!(rgb565(Color::rgb(255, 0, 0)), 0xF800);
        assert_eq!(rgb565(Color::rgb(0, 255, 0)), 0x07E0);
        assert_eq!(rgb565(Color::rgb(0, 0, 255)), 0x001F);
        assert_eq!(bar::FILLED, rgb565(shown(WHITE)), "one white");
    }

    /// A key's every color is this screen's: a red sent as it is would show as orange.
    #[test]
    fn a_key_is_corrected_for_its_screen() {
        let red = Color::rgb(255, 0, 0);
        let mut lit = look("");
        lit.ring = Some(red);
        let p = picture(&lit, 90);
        assert_eq!((p.len(), p[0]), (90 * 90, rgb565(shown(red))));
        assert_eq!(p[45 * 90 + 45], rgb565(shown(BLUE)));
        assert_ne!(rgb565(shown(red)), rgb565(red));
    }

    /// Its own third covered to its edges, the bar everywhere else.
    #[test]
    fn a_part_covers_its_third_of_the_bar() {
        let bar = bar::picture(200);
        let whole = |parts| StripLook { level: 200, parts };
        assert_eq!(strip(&whole([None, None, None])), bar);
        let p = strip(&whole([None, Some(look("Zoom")), None]));
        let (first, last) = (90 * 60, 180 * 60);
        assert_eq!(p.len(), bar.len());
        assert!(p[..first] == bar[..first] && p[last..] == bar[last..]);
        assert_eq!((p[first], p[last - 1]), (rgb565(BLUE), rgb565(BLUE)));
        // The words are in Windows' fonts.
        #[cfg(windows)]
        assert!(p[first..last].contains(&bar::FILLED), "its words");
    }
}
