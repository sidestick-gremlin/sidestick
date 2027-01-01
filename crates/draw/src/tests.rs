use super::*;

const WHITE: Color = Color::rgb(255, 255, 255);
const BLUE: Color = Color::rgb(0, 0, 170);
const RED: Color = Color::rgb(255, 0, 0);
const GREEN: Color = Color::rgb(0, 255, 0);

/// With no light on its parts.
fn look(face: Face, background: Color) -> Look {
    Look {
        face,
        color: WHITE,
        background,
        data: None,
        ring: None,
    }
}

fn text(t: &str) -> Face {
    Face::Text(t.into())
}

fn value(name: &str, unit: &str, number: i64, widest: (i64, i64)) -> Face {
    Face::Value {
        name: name.into(),
        unit: unit.into(),
        number: Some(number),
        plus: false,
        decimals: 0,
        widest,
        look: sidestick_core::screen::ValueLook::Number,
        scale: sidestick_core::screen::Scale::of(widest),
        marks: Default::default(),
    }
}

fn pixels(look: &Look, width: u16) -> Vec<Color> {
    whole(look, width, |c| c).colors().collect()
}

/// The box of the pixels `which` takes: left, top, right, bottom.
fn place(p: &[Color], width: usize, which: impl Fn(Color) -> bool) -> [usize; 4] {
    let at = (0..p.len()).filter(|&i| which(p[i]));
    at.fold([usize::MAX, usize::MAX, 0, 0], |[l, t, r, b], i| {
        let (x, y) = (i % width, i / width);
        [l.min(x), t.min(y), r.max(x), b.max(y)]
    })
}

/// A frame up to where the words may start, over all that the cover hides.
#[test]
fn a_ring_is_a_frame() {
    let mut lit = look(text(""), BLUE);
    lit.ring = Some(GREEN);
    let p = pixels(&lit, 90);
    assert_eq!(p.len(), 90 * 90);
    for (i, &c) in p.iter().enumerate() {
        let (x, y) = (i % 90, i / 90);
        // As wide on each side once the cover is on: 4 pixels hidden on the left and the top, 6 on the others.
        let ring = !(8..80).contains(&x) || !(8..80).contains(&y);
        assert_eq!(c, if ring { GREEN } else { BLUE }, "{x}, {y}");
    }
}

/// The window's picture is the device's, its hidden edges left out, whatever its size.
#[test]
fn the_window_shows_what_the_cover_leaves() {
    let mut lit = look(text(""), BLUE);
    lit.ring = Some(GREEN);
    let same = in_sight(&lit, 90, 80);
    assert_eq!((same.width, same.height), (80, 80));
    let device = pixels(&lit, 90);
    for (i, c) in same.colors().enumerate() {
        assert_eq!(c, device[(i / 80 + 4) * 90 + i % 80 + 4], "{i}");
    }
    let big = in_sight(&lit, 90, 195);
    assert_eq!((big.width, big.height), (195, 195));
    assert!(big.colors().next() == Some(GREEN) && big.colors().nth(195 * 97 + 97) == Some(BLUE));
    // A strip's part: nothing of it is hidden.
    let part = in_sight(&look(text(""), BLUE), 60, 180);
    assert_eq!((part.width, part.height), (120, 180));
}

/// Every color goes through the device's correction.
#[test]
fn every_color_is_corrected() {
    let mut lit = look(value("Speed", "kt", 888, (0, 888)), BLUE);
    (lit.data, lit.ring) = (Some(RED), Some(GREEN));
    let p = whole(&lit, 90, |_| Color::rgb(99, 99, 99));
    // A letter's edge, two layers blended, is a few units off; a color not corrected is far from it.
    let near = |c: Color| [c.r, c.g, c.b].iter().all(|n| n.abs_diff(99) <= 5);
    let off: Vec<_> = p.colors().filter(|c| !near(*c)).collect();
    assert!(off.is_empty(), "{off:?}");
}

/// What a user types can't break the drawing.
#[test]
fn any_text_is_drawn() {
    for t in [
        "<b>&amp;\"'</text>",
        "a\u{0}b\u{1b}c",
        "\u{FFFF}\u{FFFE}",
        "]]>",
    ] {
        let drawing = svg(&look(text(t), BLUE), 90.0, |c| c);
        assert!(
            render(&drawing, 90, 90, Transform::identity()).is_some(),
            "{t:?}"
        );
    }
}

/// A light's black is "off" (EDGE_CASES G33), a text has no data (G32).
#[test]
fn what_is_lit() {
    let light = |data, ring| KeyLight {
        background: None,
        data: Some(data),
        ring: Some(ring),
    };
    let of = |face, l| {
        let look = Look::lit(face, WHITE, Color::OFF, l);
        (look.data, look.ring)
    };
    let number = || value("", "", 1, (0, 1));
    assert_eq!(of(number(), light(RED, GREEN)), (Some(RED), Some(GREEN)));
    assert_eq!(of(number(), light(Color::OFF, Color::OFF)), (None, None));
    assert_eq!(of(text("Gear"), light(RED, GREEN)), (None, Some(GREEN)));
}

// The words are in Windows' own fonts.
#[cfg(windows)]
mod words {
    use super::*;

    #[test]
    fn a_number_is_in_the_middle_of_whats_seen() {
        let p = pixels(&look(text("12"), Color::OFF), 90);
        let [l, t, r, b] = place(&p, 90, |c| c != Color::OFF);
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        assert!((41..=47).contains(&x) && (40..=49).contains(&y), "{x}, {y}");
        assert!(b - t > 25, "big: {t} to {b}");
    }

    /// Its number alone in its data's color; the name above it and the unit under it keep the words'.
    #[test]
    fn a_keys_data_has_its_own_color() {
        let mut lit = look(value("Speed", "knots", 888, (0, 888)), Color::OFF);
        lit.data = Some(RED);
        let p = pixels(&lit, 90);
        let [_, top, _, bottom] = place(&p, 90, |c| c == RED);
        assert!(top > 20 && bottom < 64, "the number: {top} to {bottom}");
        let [_, first, _, last] = place(&p, 90, |c| c == WHITE);
        assert!(first < top && last > bottom, "{first} to {last}");
    }

    /// Nothing goes under the cover's edges on a key, nor out of a strip's part, whatever it says; the widest number of its range as well.
    #[test]
    fn everything_stays_on_the_key() {
        let long = |n, widest| value("Elevator trim", "feet per minute", n, widest);
        for (face, width) in [
            (text("Landing\nlights"), 90),
            (text("WWWWWWWWWWWWWWWWWWWWWWWW"), 90),
            (text("Ég\nÇj\nQy"), 90),
            (text("速度 \u{2708}"), 90),
            (long(-1000, (-1000, 1000)), 90),
            (long(-123_456, (-123_456, 0)), 90),
            (long(1000, (0, 1000)), 60),
        ] {
            let p = pixels(&look(face.clone(), BLUE), width);
            let wide = usize::from(width);
            let [l, t, r, b] = place(&p, wide, |c| c != BLUE);
            let (edge, far) = if width == 90 { (4, 6) } else { (1, 1) };
            assert!(l < r, "{face:?}: its words");
            assert!(
                l >= edge && r < wide - far && t >= edge && b < 90 - far,
                "{face:?}: {l} {t} {r} {b}"
            );
        }
    }
}
