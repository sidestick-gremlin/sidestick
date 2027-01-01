//! A device screen's picture (DESIGN.md "The Screen action"): what it says and its lights, as an SVG that resvg draws. **One drawing**: the
//! device shows it pixel for pixel, the window the same as big as it wants. Pure but the fonts, read from Windows' folder ([`fonts`]).

use std::fmt;
use std::fmt::Write;
use std::sync::LazyLock;

use resvg::tiny_skia::{Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};
use sidestick_core::led::Color;
use sidestick_core::screen::layout::{HEIGHT, RING, Seen, layout, seen};
use sidestick_core::screen::{Face, ScreenShow};

mod fonts;

use fonts::Fonts;

/// A key's lights. None: nobody lights it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct KeyLight {
    /// None: black.
    pub background: Option<Color>,
    /// Its number's. None or black: not lit, as the other words.
    pub data: Option<Color>,
    /// A frame's. None or black: no frame.
    pub ring: Option<Color>,
}

/// What a key or a strip's part shows, its colors worked out.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub face: Face,
    pub color: Color,
    pub background: Color,
    /// The number's own color. None: as the other words.
    pub data: Option<Color>,
    /// The frame's color. None: no frame.
    pub ring: Option<Color>,
}

impl Look {
    /// On its key's `light` (a strip's part has none).
    pub fn of(show: &ScreenShow, light: KeyLight) -> Self {
        let (color, background) = show.colors(light.background);
        Self::lit(show.face.clone(), color, background, light)
    }

    /// Its data's light is a value's only (EDGE_CASES G32): kept off a text, it asks for no picture there.
    pub fn lit(face: Face, color: Color, background: Color, light: KeyLight) -> Self {
        let on = |c: Option<Color>| c.filter(|c| *c != Color::OFF);
        Self {
            data: on(light.data).filter(|_| matches!(face, Face::Value { .. })),
            ring: on(light.ring),
            face,
            color,
            background,
        }
    }

    pub fn colors(&self) -> [Option<Color>; 4] {
        [
            Some(self.color),
            Some(self.background),
            self.data,
            self.ring,
        ]
    }
}

/// A picture's pixels, red, green, blue and 255 each, a row after the other.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl fmt::Debug for Picture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Picture({} x {})", self.width, self.height)
    }
}

impl Picture {
    pub fn colors(&self) -> impl Iterator<Item = Color> {
        let (pixels, _) = self.rgba.as_chunks();
        pixels.iter().map(|&[r, g, b, _]| Color::rgb(r, g, b))
    }
}

/// The whole of a screen `width` wide, a pixel each of its own, every color as `shown` says: a device's screen may show some wrong.
pub fn whole(look: &Look, width: u16, shown: fn(Color) -> Color) -> Picture {
    let all = Seen {
        x: 0.0,
        y: 0.0,
        width: f32::from(width),
        height: HEIGHT,
    };
    draw(look, f32::from(width), all, 1.0, shown)
}

/// What the device's cover leaves in sight of it ([`seen`]), this many pixels high.
pub fn in_sight(look: &Look, width: u16, high: u32) -> Picture {
    let seen = seen(f32::from(width));
    let scale = high as f32 / seen.height;
    draw(look, f32::from(width), seen, scale, |c| c)
}

fn draw(look: &Look, width: f32, part: Seen, scale: f32, shown: fn(Color) -> Color) -> Picture {
    let [w, h] = [part.width, part.height].map(|n| ((n * scale).round() as u32).max(1));
    let back = shown(look.background);
    let plain = || {
        let pixel = [back.r, back.g, back.b, 255];
        pixel.repeat((w * h) as usize)
    };
    let at = Transform::from_translate(-part.x, -part.y).post_scale(scale, scale);
    let rgba = render(&svg(look, width, shown), w, h, at).unwrap_or_else(plain);
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

static FONTS: LazyLock<Fonts> = LazyLock::new(Fonts::of_windows);

/// None: an SVG that isn't one.
fn render(svg: &str, width: u32, height: u32, at: Transform) -> Option<Vec<u8>> {
    let resolvers = Resolvers {
        font: &*FONTS,
        ..Default::default()
    };
    let tree = Tree::from_str(svg, &Options::default(), &resolvers).ok()?;
    let mut pixels = Pixmap::new(width, height)?;
    resvg::render(&tree, at, &mut pixels.as_mut());
    Some(pixels.take())
}

/// The drawing, in the screen's own pixels.
fn svg(look: &Look, width: f32, shown: fn(Color) -> Color) -> String {
    let ink = |c: Color| {
        let c = shown(c);
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    };
    let mut out = String::with_capacity(1024);
    // To a string: never fails.
    let _ = write!(
        out,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{HEIGHT}"><path fill="{}" d="M0 0H{width}V{HEIGHT}H0Z"/>"#,
        ink(look.background)
    );
    if let Some(ring) = look.ring {
        // Along the edges of what's seen, and on under the cover.
        let seen = seen(width);
        let [left, top] = [seen.x + RING, seen.y + RING];
        let [right, bottom] = [seen.x + seen.width - RING, seen.y + seen.height - RING];
        let _ = write!(
            out,
            r#"<path fill="{}" fill-rule="evenodd" d="M0 0H{width}V{HEIGHT}H0ZM{left} {top}H{right}V{bottom}H{left}Z"/>"#,
            ink(ring)
        );
    }
    let baseline = FONTS.baseline();
    let words = layout(&look.face, width, |text, size| FONTS.width(text, size));
    for (i, w) in words.iter().enumerate() {
        // Its data is a value's number, the first of its words.
        let color = look.data.filter(|_| i == 0).unwrap_or(look.color);
        let _ = write!(
            out,
            r#"<text text-anchor="middle" x="{}" y="{}" font-size="{}" fill="{c}" stroke="{c}" stroke-width="{}">"#,
            w.x,
            w.y + baseline * w.size,
            w.size,
            thicker(w.size),
            c = ink(color),
        );
        escape(&w.text, &mut out);
        out.push_str("</text>");
    }
    out.push_str("</svg>");
    out
}

/// The outline that keeps small words readable, in pixels: at 15 a letter's lines are thinner than two pixels, and fade.
fn thicker(size: f32) -> f32 {
    ((30.0 - size) / 15.0).clamp(0.0, 1.0) * 0.6
}

/// A text of the user's inside the SVG, without the characters XML refuses.
fn escape(text: &str, out: &mut String) {
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\u{FFFE}' | '\u{FFFF}' => {}
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests;
