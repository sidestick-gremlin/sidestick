//! The looks past the words and the number (DESIGN.md "The Screen action", point 11): an icon, a ring, a dial, a bar, a graph, in SideStick's own
//! design. Places are in what's seen of a key, 80 x 80, from its top left corner; a bar also fits a strip's part, 60 x 90.

use std::f32::consts::PI;
use std::fmt::Write;

use sidestick_core::led::{Color, KeyPart};
use sidestick_core::screen::layout::{NAME, Numbers, Seen, Words, cut, small};
use sidestick_core::screen::{Face, Scale, Shows, Turned, ValueLook};

use super::{FONTS, Sheet, icons};

/// The design's own color: a ring, a needle or a bar that nobody lights.
pub const OWN: Color = Color::rgb(0x24, 0xBD, 0x8D);
/// The middle of what's seen of a key, and the room its words have across it.
const MIDDLE: f32 = 40.0;
const ROOM: f32 = 72.0;

/// A round look's title: smaller than the other looks' and higher, which leaves the middle of the key to what's round.
const TITLE: f32 = 12.0;
const TITLE_AT: f32 = 9.0;
/// Under this contrast with what's behind it, a line or an icon gets a thin edge in the words' ink.
const FADES: f32 = 1.9;
/// How round a bar's corners are.
const ROUND: f32 = 3.0;
/// A graph's least height, in last digits and as a part of its value: a steady number stays flat, its trembling is no mountain.
const FLAT: (i64, i64) = (10, 50);

type Point = (f32, f32);

/// The face drawn, when it has a look of its own here. False: its words and its frame are to draw.
pub fn draw(sheet: &mut Sheet) -> bool {
    let look = sheet.look;
    match &look.face {
        Face::Icon { icon, name } => match icons::path(icon.name()) {
            Some(path) => {
                an_icon(sheet, path, name);
                true
            }
            None => false,
        },
        Face::Value {
            source: _,
            name,
            unit,
            number,
            plus,
            decimals,
            widest,
            look: value_look,
            scale,
            marks,
        } => {
            let value = Value {
                name,
                unit,
                numbers: Numbers {
                    number: *number,
                    plus: *plus,
                    decimals: *decimals,
                    widest: *widest,
                },
                scale: *scale,
                marks,
            };
            match value_look {
                ValueLook::Ring => ring(sheet, &value),
                ValueLook::Dial(turned) => dial(sheet, &value, *turned),
                ValueLook::Bar => bar(sheet, &value),
                ValueLook::Graph => graph(sheet, &value),
                ValueLook::Number => return false,
            }
            true
        }
        // The picture itself is under the drawing already.
        Face::Picture { name, .. } if look.picture.is_some() => {
            sheet.frame();
            sheet.title(name);
            true
        }
        Face::Text(_) | Face::Picture { .. } => false,
    }
}

struct Value<'a> {
    name: &'a str,
    unit: &'a str,
    numbers: Numbers,
    scale: Scale,
    marks: &'a [(i64, i64)],
}

fn an_icon(sheet: &mut Sheet, path: &str, name: &str) {
    sheet.title(name);
    // With no name it has the whole key.
    let (at, radius, side) = icon_places(name.is_empty());
    let edge = sheet.look.ring.unwrap_or(OWN);
    sheet.line(&arc(at, radius, 0.0, 360.0), 3.4, edge);
    let color = sheet.look.data.unwrap_or(sheet.look.color);
    let [fill, ink] = [color, sheet.look.color].map(|c| sheet.ink(c));
    let edge = match sheet.fades(color, FADES) {
        true => format!(r#" stroke="{ink}" stroke-width="0.6""#),
        false => String::new(),
    };
    let (x, y, scale) = (at.0 - side / 2.0, at.1 - side / 2.0, side / 24.0);
    sheet.add(format_args!(
        r#"<path transform="translate({x} {y}) scale({scale})" fill="{fill}"{edge} d="{path}"/>"#
    ));
}

/// The part of a look at (`x`, `y`), in what's seen of a key. None: a look whose ring is a frame around the key.
pub fn part_at(shows: &Shows, x: f32, y: f32) -> Option<KeyPart> {
    let far = |(a, b): Point| (x - a).hypot(y - b);
    // Easier to point at than they're thick.
    let round = |at: Point, inside: f32, outside: f32| {
        let far = far(at);
        match far {
            _ if far > outside + 3.0 => KeyPart::Background,
            _ if far > inside - 2.0 => KeyPart::Ring,
            _ => KeyPart::Data,
        }
    };
    Some(match shows {
        Shows::Icon { icon, name } => {
            icons::path(icon.name())?;
            let (at, radius, _) = icon_places(name.is_empty());
            round(at, radius - 1.7, radius + 1.7)
        }
        Shows::Value { name, look, .. } => match look {
            ValueLook::Ring => {
                let (at, radius, thick) = ring_places(name.is_empty());
                round(at, radius - thick / 2.0, radius + thick / 2.0)
            }
            ValueLook::Dial(turned) => {
                let (at, radius, half, number) = dial_places(*turned, name.is_empty());
                let (dx, dy) = (x - at.0, y - at.1);
                let angle = dx.atan2(-dy) * 180.0 / PI - dial_middle(*turned);
                let aside = ((angle + 540.0).rem_euclid(360.0) - 180.0).abs();
                match far(at) {
                    _ if (x - number.0).abs() < 20.0 && (y - number.1).abs() < 9.0 => KeyPart::Data,
                    _ if aside > half + 8.0 => KeyPart::Background,
                    far if far > radius + 6.0 => KeyPart::Background,
                    far if far > radius - 6.0 => KeyPart::Ring,
                    _ => KeyPart::Data,
                }
            }
            ValueLook::Number | ValueLook::Bar | ValueLook::Graph => return None,
        },
        Shows::Text(_) | Shows::Picture { .. } => return None,
    })
}

/// Where an icon's circle is, how wide, and how big the icon.
fn icon_places(alone: bool) -> (Point, f32, f32) {
    match alone {
        true => ((MIDDLE, MIDDLE), 33.0, 40.0),
        false => ((MIDDLE, 46.0), 26.0, 31.0),
    }
}

/// Where a user's own picture is, and how big: with no name it has the whole key, as its name is often in it.
pub fn picture_place(face: &Face) -> (f32, f32, f32) {
    match face {
        Face::Picture { name, .. } if !name.is_empty() => (9.0, 17.0, 62.0),
        _ => (0.0, 0.0, 80.0),
    }
}

/// Where a ring is, how wide and how thick.
fn ring_places(alone: bool) -> (Point, f32, f32) {
    match alone {
        true => ((MIDDLE, MIDDLE), 35.0, 7.0),
        false => ((MIDDLE, 46.0), 25.0, 6.0),
    }
}

/// A full circle, filled from the top: zero's place.
fn ring(sheet: &mut Sheet, v: &Value) {
    sheet.title(v.name);
    let (at, radius, thick) = ring_places(v.name.is_empty());
    let angle = |place: f64| (360.0 * (place - v.scale.zero())) as f32;
    sheet.faint(&arc(at, radius, 0.0, 360.0), thick, 0.24);
    if let Some(n) = v.numbers.number {
        let to = angle(v.scale.place(n));
        if to.abs() > 1.0 {
            let color = sheet.look.ring.unwrap_or(OWN);
            sheet.line(&arc(at, radius, 0.0, to), thick, color);
        }
    }
    let inside = radius - thick / 2.0;
    for (low, high) in v.marks {
        let [from, to] = [low, high].map(|n| angle(v.scale.place(*n)));
        sheet.mark(&arc(at, inside - 2.0, from, to), 2.0);
    }
    let top = at.1 - radius;
    sheet.mark(
        &line((at.0, top - thick / 2.0), (at.0, top + thick / 2.0)),
        1.5,
    );
    let room = 2.0 * inside - if v.marks.is_empty() { 7.0 } else { 11.0 };
    let big = if v.name.is_empty() { 27.0 } else { 20.0 };
    let lift = if v.unit.is_empty() { 0.0 } else { big * 0.17 };
    sheet.number(v.numbers, at.0, at.1 - lift, big, room);
    let unit = sheet.small(v.unit, at.0, at.1 + big * 0.62, room - 6.0);
    sheet.words(unit, None);
}

/// Where a dial's needle turns, how long it is, how far it goes on each side and where its number is.
fn dial_places(turned: Turned, alone: bool) -> (Point, f32, f32, Point) {
    let (at, radius, half, number) = match turned {
        Turned::Up => ((MIDDLE, 48.5), 30.0, 72.0, (MIDDLE, 65.0)),
        Turned::Right => ((12.0, 46.0), 37.0, 42.0, (62.0, 66.0)),
        Turned::Down => ((MIDDLE, 23.5), 30.0, 62.0, (MIDDLE, 65.0)),
        Turned::Left => ((68.0, 46.0), 37.0, 42.0, (18.0, 66.0)),
    };
    // With no title, in the middle.
    let up = if alone { 4.0 } else { 0.0 };
    ((at.0, at.1 - up), radius, half, (number.0, number.1 - up))
}

/// The angle a dial's middle is at.
fn dial_middle(turned: Turned) -> f32 {
    match turned {
        Turned::Up => 0.0,
        Turned::Right => 90.0,
        Turned::Down => 180.0,
        Turned::Left => 270.0,
    }
}

/// A needle. Its low end is on the left; turned to the right, at the top; to the left, at the bottom.
fn dial(sheet: &mut Sheet, v: &Value, turned: Turned) {
    sheet.title(v.name);
    let (at, radius, half, (x, y)) = dial_places(turned, v.name.is_empty());
    let middle = dial_middle(turned);
    // Down, the left is past the middle.
    let way = if turned == Turned::Down { -1.0 } else { 1.0 };
    let angle = |place: f64| middle + way * half * (2.0 * place as f32 - 1.0);
    for n in 0..=4 {
        let to = angle(f64::from(n) / 4.0);
        let tick = line(point(at, radius - 7.0, to), point(at, radius, to));
        sheet.faint(&tick, 1.6, 0.7);
    }
    let all = |radius| arc(at, radius, middle - half, middle + half);
    match sheet.look.ring {
        Some(color) => sheet.line(&all(radius + 1.0), 3.6, color),
        None => sheet.faint(&all(radius), 2.4, 0.3),
    }
    for (low, high) in v.marks {
        let [from, to] = [low, high].map(|n| angle(v.scale.place(*n)));
        sheet.mark(&arc(at, radius - 3.0, from, to), 3.2);
    }
    let zero = v.scale.zero();
    if zero > 0.0 && zero < 1.0 {
        let to = angle(zero);
        sheet.mark(
            &line(point(at, radius - 10.0, to), point(at, radius + 2.0, to)),
            2.0,
        );
    }
    if let Some(n) = v.numbers.number {
        let to = point(at, radius - 3.0, angle(v.scale.place(n)));
        let color = sheet.look.data.unwrap_or(OWN);
        sheet.line(&line(at, to), 3.6, color);
    }
    let ink = sheet.ink(sheet.look.color);
    let (hub_x, hub_y) = at;
    sheet.add(format_args!(
        r#"<circle cx="{hub_x}" cy="{hub_y}" r="4.2" fill="{ink}"/>"#
    ));
    let (big, room) = match turned {
        Turned::Up | Turned::Down => (19.0, 50.0),
        Turned::Right | Turned::Left => (17.0, 32.0),
    };
    sheet.number(v.numbers, x, y, big, room);
}

/// Its number over a bar, which fills from zero's place. On a strip's part too.
fn bar(sheet: &mut Sheet, v: &Value) {
    sheet.frame();
    sheet.name(v.name);
    let Seen { width, height, .. } = sheet.seen;
    let (left, long) = (width * 0.14, width * 0.72);
    let y = height - 18.0;
    let at = |place: f64| left + long * place as f32;
    sheet.strip((left, left + long), y, 8.0, sheet.look.color, 0.24);
    if let Some(n) = v.numbers.number {
        let (from, to) = (at(v.scale.zero()), at(v.scale.place(n)));
        if (to - from).abs() > 0.5 {
            let color = sheet.look.data.unwrap_or(OWN);
            let ends = (from.min(to), from.max(to));
            if sheet.fades(color, FADES) {
                let (from, to) = (ends.0 - 1.1, ends.1 + 1.1);
                sheet.strip((from, to), y, 10.2, sheet.look.color, 1.0);
            }
            sheet.strip(ends, y, 8.0, color, 1.0);
        }
    }
    let zero = v.scale.zero();
    if zero > 0.0 && zero < 1.0 {
        sheet.mark(&line((at(zero), y - 6.0), (at(zero), y + 6.0)), 1.5);
    }
    for (low, high) in v.marks {
        let [from, to] = [low, high].map(|n| at(v.scale.place(*n)));
        sheet.mark(&line((from, y + 8.0), (to, y + 8.0)), 2.5);
    }
    let middle = (NAME + y) / 2.0 + 1.0;
    sheet.number(v.numbers, width / 2.0, middle, 34.0, width - 10.0);
}

/// Its number over its last 30 seconds.
fn graph(sheet: &mut Sheet, v: &Value) {
    sheet.frame();
    sheet.name(v.name);
    sheet.number(v.numbers, MIDDLE, 31.0, 23.0, ROOM - 8.0);
    let now = [v.numbers.number];
    let columns = sheet.look.trace.clone();
    let columns = columns.as_deref().unwrap_or(&now);
    let scale = match v.scale.known {
        true => v.scale,
        false => fitted(columns),
    };
    let (top, bottom, right) = (45.0, 71.0, 73.0);
    let y = |n: i64| bottom - (bottom - top) * scale.place(n) as f32;
    let first = right + 1.0 - columns.len() as f32;
    let zero = scale.zero();
    if scale.known && zero > 0.0 && zero < 1.0 {
        sheet.faint(&line((right - 65.0, y(0)), (right, y(0))), 1.5, 0.35);
    }
    let color = sheet.look.data.unwrap_or(OWN);
    let fill = sheet.ink(color);
    // A line for each stretch where its value was there.
    let mut at = first;
    for stretch in columns.split(|c| c.is_none()) {
        let points: Vec<Point> = (stretch.iter().flatten().zip(0..))
            .map(|(n, i)| (at + i as f32, y(*n)))
            .collect();
        at += stretch.len() as f32 + 1.0;
        let (Some(start), Some(end)) = (points.first(), points.last()) else {
            continue;
        };
        let mut path = String::new();
        for (i, (x, y)) in points.iter().enumerate() {
            // To a string: never fails.
            let _ = write!(path, "{}{x:.1} {y:.1}", if i == 0 { 'M' } else { 'L' });
        }
        let (from, to, floor) = (start.0, end.0, bottom + 3.0);
        sheet.add(format_args!(
            r#"<path fill="{fill}" fill-opacity="0.22" d="{path}L{to:.1} {floor}L{from:.1} {floor}Z"/>"#
        ));
        sheet.line(&path, 2.6, color);
    }
    if let Some(n) = v.numbers.number {
        let (ink, y) = (sheet.ink(sheet.look.color), y(n));
        sheet.add(format_args!(
            r#"<circle cx="{right}" cy="{y:.1}" r="3" fill="{ink}"/>"#
        ));
    }
}

/// The scale that holds what's on a graph, when nobody knows its range.
pub fn fitted(columns: &[Option<i64>]) -> Scale {
    let all = || columns.iter().flatten().copied();
    let (low, high) = (all().min().unwrap_or(0), all().max().unwrap_or(0));
    let least = (high.saturating_abs().max(low.saturating_abs()) / FLAT.1).max(FLAT.0);
    let more = (least - high.saturating_sub(low)).max(0);
    Scale {
        low: low.saturating_sub(more / 2),
        high: high.saturating_add(more - more / 2),
        known: false,
    }
}

impl Sheet<'_> {
    /// A round look's name.
    fn title(&mut self, name: &str) {
        let words = self.sized(name, TITLE, MIDDLE, TITLE_AT, ROOM);
        self.words(words, None);
    }

    /// Small on top.
    fn name(&mut self, name: &str) {
        let words = self.small(name, self.seen.width / 2.0, NAME, self.seen.width - 8.0);
        self.words(words, None);
    }

    fn small(&self, text: &str, x: f32, y: f32, room: f32) -> Words {
        self.sized(text, small(self.seen.width), x, y, room)
    }

    fn sized(&self, text: &str, size: f32, x: f32, y: f32, room: f32) -> Words {
        let mut measure = |t: &str, size| FONTS.width(t, size);
        Words {
            text: cut(text, size, room, &mut measure),
            x,
            y,
            size,
        }
    }

    /// The value's number, in its data's color.
    fn number(&mut self, n: Numbers, x: f32, y: f32, most: f32, room: f32) {
        let mut measure = |t: &str, size| FONTS.width(t, size);
        let words = n.words(x, y, most, room, &mut measure);
        self.words(words, self.look.data);
    }

    /// A lit line: on a light close to its color, a thin edge in the words' ink keeps it readable.
    fn line(&mut self, path: &str, width: f32, color: Color) {
        if self.fades(color, FADES) {
            self.stroke(path, width + 2.2, self.look.color, 1.0, true);
        }
        self.stroke(path, width, color, 1.0, true);
    }

    /// A bar from left to right, `thick` around `y`, its corners a bit round.
    fn strip(&mut self, (from, to): Point, y: f32, thick: f32, color: Color, much: f32) {
        let (color, top, long) = (self.ink(color), y - thick / 2.0, to - from);
        self.add(format_args!(
            r#"<rect x="{from:.2}" y="{top}" width="{long:.2}" height="{thick}" rx="{ROUND}" fill="{color}" fill-opacity="{much}"/>"#
        ));
    }

    /// In the words' ink, seen through: what a needle or a ring moves over.
    fn faint(&mut self, path: &str, width: f32, much: f32) {
        self.stroke(path, width, self.look.color, much, false);
    }

    fn mark(&mut self, path: &str, width: f32) {
        self.stroke(path, width, self.look.color, 1.0, false);
    }

    fn stroke(&mut self, path: &str, width: f32, color: Color, much: f32, round: bool) {
        let color = self.ink(color);
        let cap = if round { "round" } else { "butt" };
        self.add(format_args!(
            r#"<path fill="none" stroke="{color}" stroke-opacity="{much}" stroke-width="{width}" stroke-linecap="{cap}" d="{path}"/>"#
        ));
    }
}

/// At this angle from `at`, 0 up then clockwise.
fn point((x, y): Point, radius: f32, angle: f32) -> Point {
    let a = (angle - 90.0) * PI / 180.0;
    (x + radius * a.cos(), y + radius * a.sin())
}

fn line((x, y): Point, (to_x, to_y): Point) -> String {
    format!("M{x:.2} {y:.2}L{to_x:.2} {to_y:.2}")
}

/// Part of a circle, either way round; a whole one in two halves.
fn arc(at: Point, radius: f32, from: f32, to: f32) -> String {
    let (from, to) = if to < from { (to, from) } else { (from, to) };
    let to = to.min(from + 360.0);
    let half = (from + to) / 2.0;
    let (x, y) = point(at, radius, from);
    let mut out = format!("M{x:.2} {y:.2}");
    for end in [half, to] {
        let (x, y) = point(at, radius, end);
        // To a string: never fails.
        let _ = write!(out, "A{radius} {radius} 0 0 1 {x:.2} {y:.2}");
    }
    out
}
