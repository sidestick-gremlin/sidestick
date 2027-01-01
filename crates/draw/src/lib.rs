//! A device screen's picture (DESIGN.md "The Screen action"): what it says and its lights, as an SVG that resvg draws. **One drawing**: the
//! device shows it pixel for pixel, the window the same as big as it wants. Pure but the fonts, read from Windows' folder ([`fonts`]).

use std::fmt;
use std::fmt::Write;
use std::sync::LazyLock;

use resvg::tiny_skia::{IntSize, Pixmap, Transform};
use resvg::usvg::{Options, Resolvers, Tree};
use sidestick_core::led::Color;
use sidestick_core::screen::layout::{HEIGHT, RING, Seen, Words, layout, seen};
use sidestick_core::screen::{Face, OwnPicture, ScreenShow, contrast};

mod fonts;
mod gauge;
pub mod icons;
pub mod pictures;
mod trace;

use fonts::Fonts;
pub use gauge::part_at;
pub use trace::{Columns, Trace};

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
    /// The number's own color, its needle's, its icon's. None: as the other words.
    pub data: Option<Color>,
    /// The frame's color, or a look's own ring's. None: no frame.
    pub ring: Option<Color>,
    /// A graph's past ([`Trace`]), whoever draws it keeps it. None: its number now alone.
    pub trace: Option<Columns>,
    /// The user's own picture it shows. None: this PC doesn't have it, its words are drawn.
    pub picture: Option<pictures::Own>,
}

impl Look {
    /// On its key's `light` (a strip's part has none).
    pub fn of(show: &ScreenShow, light: KeyLight) -> Self {
        let (color, background) = show.colors(light.background);
        Self::lit(show.face.clone(), color, background, light)
    }

    /// Its data's light is a value's or an icon's (EDGE_CASES G32): kept off a text, it asks for no picture there.
    pub fn lit(face: Face, color: Color, background: Color, light: KeyLight) -> Self {
        let on = |c: Option<Color>| c.filter(|c| *c != Color::OFF);
        Self {
            data: on(light.data).filter(|_| !matches!(face, Face::Text(_) | Face::Picture { .. })),
            ring: on(light.ring),
            picture: match &face {
                Face::Picture { picture, .. } => pictures::get(picture),
                _ => None,
            },
            face,
            color,
            background,
            trace: None,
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

/// A ready-made icon alone, this many pixels on a side, in one color on another. None: this version doesn't have it.
pub fn icon(name: &str, side: u32, color: Color, background: Color) -> Option<Picture> {
    let path = icons::path(name)?;
    let hex = |c: Color| format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b);
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="24" height="24"><path fill="{}" d="M0 0H24V24H0Z"/><path fill="{}" d="{path}"/></svg>"#,
        hex(background),
        hex(color)
    );
    let scale = side as f32 / 24.0;
    Some(Picture {
        width: side,
        height: side,
        rgba: render(
            &svg,
            Pixmap::new(side, side)?,
            Transform::from_scale(scale, scale),
        )?,
    })
}

/// A picture of the user's own alone, this many pixels on a side, on a color. None: this PC doesn't have it.
pub fn own(picture: &OwnPicture, side: u32, background: Color) -> Option<Picture> {
    let pictures::Own(ready) = pictures::get(picture)?;
    let Color { r, g, b } = background;
    let mut rgba = [r, g, b, 255].repeat((side * side) as usize);
    ready.draw(&mut rgba, side, (0, 0), side, background, |c| c);
    Some(Picture {
        width: side,
        height: side,
        rgba,
    })
}

fn draw(look: &Look, width: f32, part: Seen, scale: f32, shown: fn(Color) -> Color) -> Picture {
    let [w, h] = [part.width, part.height].map(|n| ((n * scale).round() as u32).max(1));
    let back = shown(look.background);
    let mut rgba = [back.r, back.g, back.b, 255].repeat((w * h) as usize);
    if let Some(pictures::Own(ready)) = &look.picture {
        // Its square, where the drawing has it.
        let (x, y, side) = gauge::picture_place(&look.face);
        let seen = seen(width);
        let [x, y] = [seen.x + x - part.x, seen.y + y - part.y].map(|n| (n * scale).round() as i32);
        let side = ((side * scale).round() as u32).max(1);
        ready.draw(&mut rgba, w, (x, y), side, look.background, shown);
    }
    let at = Transform::from_translate(-part.x, -part.y).post_scale(scale, scale);
    let size = IntSize::from_wh(w, h);
    let under = size.and_then(|size| Pixmap::from_vec(rgba.clone(), size));
    let rgba =
        (under.and_then(|under| render(&svg(look, width, shown), under, at))).unwrap_or(rgba);
    Picture {
        width: w,
        height: h,
        rgba,
    }
}

static FONTS: LazyLock<Fonts> = LazyLock::new(Fonts::of_windows);

/// Over these pixels. None: an SVG that isn't one.
fn render(svg: &str, mut pixels: Pixmap, at: Transform) -> Option<Vec<u8>> {
    let resolvers = Resolvers {
        font: &*FONTS,
        ..Default::default()
    };
    let tree = Tree::from_str(svg, &Options::default(), &resolvers).ok()?;
    resvg::render(&tree, at, &mut pixels.as_mut());
    Some(pixels.take())
}

/// The drawing over its light, in the screen's own pixels.
fn svg(look: &Look, width: f32, shown: fn(Color) -> Color) -> String {
    let mut sheet = Sheet {
        look,
        shown,
        seen: seen(width),
        out: String::with_capacity(2048),
    };
    sheet.add(format_args!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{HEIGHT}">"#
    ));
    // A look is drawn in what's seen.
    let (x, y) = (sheet.seen.x, sheet.seen.y);
    sheet.add(format_args!(r#"<g transform="translate({x} {y})">"#));
    let drawn = gauge::draw(&mut sheet);
    if !drawn {
        sheet.frame();
    }
    sheet.out.push_str("</g>");
    if !drawn {
        let words = layout(&look.face, width, |text, size| FONTS.width(text, size));
        for (i, w) in words.into_iter().enumerate() {
            // Its data is a value's number, the first of its words.
            sheet.words(w, look.data.filter(|_| i == 0));
        }
    }
    sheet.out.push_str("</svg>");
    sheet.out
}

/// How round a frame's inside corners are.
const ROUND: f32 = 7.0;
/// Under this contrast with its background a number is hard to read.
const READS: f32 = 3.0;

/// A drawing under way.
struct Sheet<'a> {
    look: &'a Look,
    shown: fn(Color) -> Color,
    seen: Seen,
    out: String,
}

impl Sheet<'_> {
    fn add(&mut self, what: fmt::Arguments) {
        // To a string: never fails.
        let _ = self.out.write_fmt(what);
    }

    /// A color as the device is to be told it.
    fn ink(&self, c: Color) -> String {
        let c = (self.shown)(c);
        format!("#{:02x}{:02x}{:02x}", c.r, c.g, c.b)
    }

    /// Whether `color` is hard to tell from the background: under this contrast. The words' own never is.
    fn fades(&self, color: Color, least: f32) -> bool {
        color != self.look.color && contrast(color, self.look.background) < f64::from(least)
    }

    /// Its ring on a look with none of its own: along the edges of what's seen, and on under the cover.
    fn frame(&mut self) {
        let Some(ring) = self.look.ring.map(|c| self.ink(c)) else {
            return;
        };
        let Seen { width, height, .. } = self.seen;
        // Its inside, the corners a bit round.
        let (right, bottom, r) = (width - RING, height - RING, ROUND);
        let (near, wide, high) = (RING + r, right - r, bottom - r);
        // Wider than any cover.
        let (out, far, low) = (-20, width + 20.0, height + 20.0);
        self.add(format_args!(
            r#"<path fill="{ring}" fill-rule="evenodd" d="M{out} {out}H{far}V{low}H{out}ZM{near} {RING}H{wide}A{r} {r} 0 0 1 {right} {near}V{high}A{r} {r} 0 0 1 {wide} {bottom}H{near}A{r} {r} 0 0 1 {RING} {high}V{near}A{r} {r} 0 0 1 {near} {RING}Z"/>"#
        ));
    }

    /// A line of words, in this color (None: their own).
    fn words(&mut self, w: Words, color: Option<Color>) {
        if w.text.is_empty() {
            return;
        }
        let color = color.unwrap_or(self.look.color);
        let (x, size, thick) = (w.x, w.size, thicker(w.size));
        let y = w.y + FONTS.baseline() * size;
        // A color hard to read on its background: an edge in the words' ink around it.
        if self.fades(color, READS) {
            let (ink, edge) = (self.ink(self.look.color), thick + 2.0);
            self.add(format_args!(
                r#"<text text-anchor="middle" x="{x}" y="{y}" font-size="{size}" stroke="{ink}" stroke-width="{edge}" stroke-linejoin="round">"#
            ));
            escape(&w.text, &mut self.out);
            self.out.push_str("</text>");
        }
        let color = self.ink(color);
        self.add(format_args!(
            r#"<text text-anchor="middle" x="{x}" y="{y}" font-size="{size}" fill="{color}" stroke="{color}" stroke-width="{thick}">"#
        ));
        escape(&w.text, &mut self.out);
        self.out.push_str("</text>");
    }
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
