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
        trace: None,
        picture: None,
    }
}

fn text(t: &str) -> Face {
    Face::Text(t.into())
}

fn value(name: &str, unit: &str, number: i64, widest: (i64, i64)) -> Face {
    Face::Value {
        source: sidestick_core::screen::Source::Input(sidestick_core::input::InputRef {
            device: sidestick_core::input::DeviceId::ZONES,
            control: sidestick_core::input::Control::Number(0),
        }),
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
        // Its inside corners are round.
        let corner = [x, y].iter().all(|n| !(15..73).contains(n));
        if ring || !corner {
            assert_eq!(c, if ring { GREEN } else { BLUE }, "{x}, {y}");
        }
    }
    let at = |x: usize, y: usize| p[y * 90 + x];
    for (x, y) in [(8, 8), (79, 8), (8, 79), (79, 79)] {
        assert_eq!(at(x, y), GREEN, "{x}, {y}");
    }
    assert_eq!(at(11, 11), BLUE, "a bit");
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
            render(
                &drawing,
                Pixmap::new(90, 90).unwrap(),
                Transform::identity()
            )
            .is_some(),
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

/// The looks past the words.
mod looks {
    use sidestick_core::screen::{Scale, Turned, ValueLook};

    use super::*;

    const DIALS: [ValueLook; 4] = [
        ValueLook::Dial(Turned::Up),
        ValueLook::Dial(Turned::Right),
        ValueLook::Dial(Turned::Down),
        ValueLook::Dial(Turned::Left),
    ];

    fn all() -> impl Iterator<Item = ValueLook> {
        let others = [ValueLook::Ring, ValueLook::Bar, ValueLook::Graph];
        others.into_iter().chain(DIALS)
    }

    /// On black, its needle or its bar in red, its ring in green, its words out of the way: no name, no unit, no number's color.
    fn lit(to: ValueLook, number: Option<i64>, ends: (i64, i64)) -> Look {
        let mut face = value("", "", 0, ends);
        if let Face::Value {
            look,
            number: n,
            scale,
            ..
        } = &mut face
        {
            (*look, *n, *scale) = (to, number, Scale::of(ends));
        }
        let mut look = look(face, Color::OFF);
        (look.data, look.ring) = (Some(RED), Some(GREEN));
        look
    }

    /// Where a color is, in what's seen of the key.
    fn middle(look: &Look, color: Color) -> Option<(f32, f32)> {
        let p: Vec<Color> = in_sight(look, 90, 80).colors().collect();
        let at: Vec<usize> = (0..p.len()).filter(|&i| p[i] == color).collect();
        let n = at.len() as f32;
        let sum = |f: fn(usize) -> usize| at.iter().map(|&i| f(i) as f32).sum::<f32>() / n;
        (!at.is_empty()).then(|| (sum(|i| i % 80), sum(|i| i / 80)))
    }

    /// A ring fills from the top: to the right above zero, to the left under it. Nothing at zero.
    #[test]
    fn a_centered_ring_fills_both_ways() {
        let of = |n| middle(&lit(ValueLook::Ring, Some(n), (-30, 30)), GREEN);
        let (right, left) = (of(10).unwrap(), of(-10).unwrap());
        assert!(right.0 > 50.0 && left.0 < 30.0, "{right:?} {left:?}");
        assert!((right.1 - left.1).abs() < 1.0);
        assert_eq!(of(0), None);
        // From an end: half of it is its right half.
        let half = middle(&lit(ValueLook::Ring, Some(50), (0, 100)), GREEN).unwrap();
        assert!(half.0 > 55.0 && (half.1 - 40.0).abs() < 2.0, "{half:?}");
    }

    /// The low end by the side it's turned to: on the left up and down, at the top to the right (flaps), at the bottom to the left (a trim).
    #[test]
    fn a_dials_low_end_is_by_its_side() {
        let ends = DIALS.map(|d| {
            // Its needle alone: the number has its color too, and doesn't move.
            [0, 100].map(|n| {
                let mut look = lit(d, Some(n), (0, 100));
                look.data = None;
                middle(&look, gauge::OWN).unwrap()
            })
        });
        let [up, right, down, left] = ends;
        assert!(
            up[0].0 < up[1].0 && down[0].0 < down[1].0,
            "{up:?} {down:?}"
        );
        assert!(right[0].1 < right[1].1, "{right:?}");
        assert!(left[0].1 > left[1].1, "{left:?}");
    }

    /// Its value away: no needle, no fill, whatever the look.
    #[test]
    fn nothing_moves_with_no_value() {
        for to in all() {
            let mut look = lit(to, None, (0, 100));
            (look.data, look.ring) = (None, None);
            assert_eq!(middle(&look, gauge::OWN), None, "{to:?}");
        }
    }

    /// Nothing under the cover but a frame, on a key with everything on it, in any color.
    #[test]
    fn a_look_stays_in_sight() {
        for to in all() {
            for (back, n) in [(BLUE, -30), (BLUE, 30), (Color::rgb(0x24, 0xBD, 0x8D), 12)] {
                let mut look = lit(to, Some(n), (-30, 30));
                (look.background, look.ring, look.data) = (back, None, None);
                if let Face::Value {
                    name, unit, marks, ..
                } = &mut look.face
                {
                    (*name, *unit) = ("Elevator trim".into(), "feet per minute".into());
                    *marks = [(-30, -10), (20, i64::MAX)].into();
                }
                let p = pixels(&look, 90);
                let [l, t, r, b] = place(&p, 90, |c| c != back);
                assert!(
                    l >= 4 && t >= 4 && r < 84 && b < 84,
                    "{to:?}: {l} {t} {r} {b}"
                );
            }
        }
    }

    /// A strip's part, narrower, has a bar that fits.
    #[test]
    fn a_bar_fits_a_strips_part() {
        let bar = |n| {
            let p = pixels(&lit(ValueLook::Bar, Some(n), (0, 100)), 60);
            // Under its number.
            let under: Vec<Color> = p[60 * 66..].to_vec();
            place(&under, 60, |c| c == RED)
        };
        let (half, full) = (bar(50), bar(100));
        assert!(half[0] >= 4 && full[2] < 56, "{half:?} {full:?}");
        let wide = |b: [usize; 4]| b[2] - b[0] + 1;
        assert!(
            wide(full).abs_diff(2 * wide(half)) <= 2,
            "{half:?} {full:?}"
        );
    }

    /// Its past from left to right; a hole where its value was away.
    #[test]
    fn a_graph_goes_from_then_to_now() {
        let of = |columns: Vec<Option<i64>>, ends| {
            let mut look = lit(ValueLook::Graph, None, ends);
            (look.trace, look.data, look.ring) = (Some(columns.into()), None, None);
            let p: Vec<Color> = in_sight(&look, 90, 80).colors().collect();
            p
        };
        let line = |p: &[Color], x: usize| (0..80).find(|y| p[y * 80 + x] == gauge::OWN);
        let climb = of((0..66).map(|n| Some(n * 100 / 65)).collect(), (0, 100));
        let (start, end) = (line(&climb, 12).unwrap(), line(&climb, 68).unwrap());
        assert!(start > end + 15, "{start} {end}");
        let holed = (0..66).map(|n| (!(20..40).contains(&n)).then_some(50));
        let holed = of(holed.collect(), (0, 100));
        assert!(line(&holed, 15).is_some() && line(&holed, 70).is_some());
        assert_eq!(line(&holed, 38), None);
    }

    /// Nobody knows its range: its height is what's on it, but a steady number stays flat.
    #[test]
    fn a_graph_fits_its_height() {
        let fitted = |all: &[i64]| {
            let s = gauge::fitted(&all.iter().map(|n| Some(*n)).collect::<Vec<_>>());
            (s.low, s.high)
        };
        assert_eq!(fitted(&[3200, 3400, 3560]), (3200, 3560));
        // 2 ft of trembling at 3,560: a fiftieth of it at least.
        let (low, high) = fitted(&[3560, 3562, 3561]);
        assert!(
            high - low == 71 && low < 3560 && high > 3562,
            "{low} {high}"
        );
        assert_eq!(fitted(&[0, 0]), (-5, 5));
        assert!(gauge::fitted(&[None]).low < 0);
        fitted(&[i64::MIN, i64::MAX]);
    }

    /// An icon in its data's color in its ring; one this version doesn't have: its name, in a frame.
    #[test]
    fn an_icon_is_drawn() {
        let of = |icon: &str| {
            let face = Face::Icon {
                icon: icon.parse().unwrap(),
                name: "".into(),
            };
            let mut look = look(face, Color::OFF);
            (look.data, look.ring) = (Some(RED), Some(GREEN));
            look
        };
        let known = of("airplane-landing");
        let (x, y) = middle(&known, RED).unwrap();
        assert!((30.0..50.0).contains(&x) && (30.0..50.0).contains(&y));
        assert_eq!(pixels(&known, 90)[0], Color::OFF, "a circle");
        assert_eq!(pixels(&of("nothing-here"), 90)[0], GREEN, "a frame");
    }

    /// Every ready-made icon is one: a name the file takes, once, and something drawn inside its ring.
    #[test]
    fn every_icon_is_there() {
        let mut names = std::collections::BTreeSet::new();
        for (name, path) in icons::ALL {
            assert!(names.insert(name), "{name}: twice");
            let svg = format!(
                r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path d="{path}"/></svg>"#
            );
            name.parse::<sidestick_core::screen::Icon>().unwrap();
            let p = render(&svg, Pixmap::new(24, 24).unwrap(), Transform::identity()).unwrap();
            let inked = p.as_chunks::<4>().0.iter().filter(|c| c[3] > 128).count();
            assert!(inked > 30, "{name}: {inked}");
        }
    }
}

/// What's under the pointer on a round look: its ring, what's in it, else the key. The others have a frame.
#[test]
fn the_parts_of_a_look() {
    use sidestick_core::led::KeyPart::{Background, Data, Ring};
    use sidestick_core::screen::{Shows, Turned, ValueLook};
    let of = |to| {
        let mut shows = Shows::value("Trim", false);
        if let Shows::Value { look, .. } = &mut shows {
            *look = to;
        }
        shows
    };
    let at = |shows: &Shows, x, y| part_at(shows, x, y).unwrap();
    let ring = of(ValueLook::Ring);
    let parts = [(40.0, 46.0), (65.0, 46.0), (40.0, 9.0), (3.0, 78.0)];
    assert_eq!(
        parts.map(|(x, y)| at(&ring, x, y)),
        [Data, Ring, Background, Background]
    );
    let gear = Shows::Icon {
        icon: "airplane-landing".parse().unwrap(),
        name: "".into(),
    };
    assert_eq!(at(&gear, 40.0, 40.0), Data);
    assert_eq!(at(&gear, 73.0, 40.0), Ring);
    for (turned, arc) in [
        (Turned::Up, (40.0, 18.0)),
        (Turned::Right, (49.0, 46.0)),
        (Turned::Down, (40.0, 54.0)),
        (Turned::Left, (31.0, 46.0)),
    ] {
        let dial = of(ValueLook::Dial(turned));
        assert_eq!(at(&dial, arc.0, arc.1), Ring, "{turned:?}");
        assert_eq!(at(&dial, 40.0, 5.0), Background, "{turned:?}: its name");
    }
    for framed in [ValueLook::Number, ValueLook::Bar, ValueLook::Graph] {
        assert_eq!(part_at(&of(framed), 40.0, 40.0), None);
    }
    assert_eq!(part_at(&Shows::Text("a".into()), 40.0, 40.0), None);
}

#[test]
fn an_icon_alone() {
    let p = icon("bomb", 48, WHITE, BLUE).unwrap();
    assert_eq!((p.width, p.height), (48, 48));
    let all: Vec<Color> = p.colors().collect();
    assert!(all[0] == BLUE && all.contains(&WHITE));
    assert_eq!(icon("nothing-here", 48, WHITE, BLUE), None);
}

/// A picture of the user's own on a key: a red one, black on its left half.
fn pictured(name: &str, background: Color) -> Look {
    let mut image = image::RgbaImage::from_pixel(80, 80, image::Rgba([255, 0, 0, 255]));
    for (x, _, p) in image.enumerate_pixels_mut() {
        if x < 40 {
            *p = image::Rgba([0, 0, 0, 255]);
        }
    }
    let face = Face::Picture {
        picture: OwnPicture::of("arm.png", b""),
        name: name.into(),
    };
    Look {
        picture: Some(pictures::Own(std::sync::Arc::new(pictures::Ready::of(
            image,
        )))),
        ..look(face, background)
    }
}

/// With no name it fills what's seen of the key, its light in place of its black, under the ring. With one it's under it.
#[test]
fn a_picture_fills_its_key() {
    let mut lit = pictured("", BLUE);
    let p = pixels(&lit, 90);
    assert_eq!(place(&p, 90, |c| c == RED), [44, 4, 83, 83]);
    assert!(p.iter().all(|c| *c != Color::OFF), "no black left");
    lit.ring = Some(GREEN);
    let p = pixels(&lit, 90);
    assert_eq!(place(&p, 90, |c| c == RED), [44, 8, 79, 79]);
    assert_eq!(p[0], GREEN);
    // No light: as it was made.
    assert_eq!(
        pixels(&pictured("", Color::OFF), 90)[45 * 90 + 20],
        Color::OFF
    );
    let named = pixels(&pictured("Arm", BLUE), 90);
    assert_eq!(place(&named, 90, |c| c == RED), [45, 21, 74, 82]);
    // No fonts anywhere else, no words.
    if cfg!(windows) {
        assert!(place(&named, 90, |c| c == WHITE)[1] < 20, "its name on top");
    }
}

/// The window's is the device's, its hidden edges left out. Every color of it is corrected for the device.
#[test]
fn a_picture_is_one_drawing_too() {
    for name in ["", "Arm"] {
        let lit = pictured(name, BLUE);
        let device = pixels(&lit, 90);
        for (i, c) in in_sight(&lit, 90, 80).colors().enumerate() {
            assert_eq!(c, device[(i / 80 + 4) * 90 + i % 80 + 4], "{name} {i}");
        }
    }
    let p = whole(&pictured("", BLUE), 90, |_| GREEN);
    assert!(p.colors().all(|c| c == GREEN));
}

/// One this PC doesn't have: its key's words, or the picture's, never blank. No part of it is lit as data.
#[test]
fn a_picture_gone_is_its_words() {
    let of = |name: &str| ScreenShow {
        face: Face::Picture {
            picture: OwnPicture::of("Gear up.png", b"not here"),
            name: name.into(),
        },
        background: None,
        stays: None,
    };
    let light = KeyLight {
        background: Some(BLUE),
        data: Some(RED),
        ring: None,
    };
    for (name, words) in [("", "Gear up"), ("Flaps", "Flaps")] {
        let gone = Look::of(&of(name), light);
        assert_eq!((gone.picture.clone(), gone.data), (None, None));
        let same = Look::of(
            &ScreenShow {
                face: text(words),
                ..of(name)
            },
            light,
        );
        assert_eq!(pixels(&gone, 90), pixels(&same, 90));
    }
}
