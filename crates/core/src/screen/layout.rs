//! Where a screen's words go and how big (DESIGN.md "The Screen action"): the same on the device and in the window's preview. Pure:
//! the caller measures its own font.

use super::{Face, LINES, digits};

/// Every screen's height, in its pixels: a key is as wide.
pub const HEIGHT: f32 = 90.0;
/// A new key's number, and the biggest a text gets.
const BIG: f32 = 44.0;
/// Under this a text is cut.
const SMALL: f32 = 15.0;
/// What a device's cover hides of a key (the Loupedeck's plastic borders, measured on a photo of one, from straight above): this much on its left and on its
/// top, more on its right and on its bottom. No word goes there, only the background and the ring. Not on a strip's part, narrower: it
/// needs none, and every pixel counts there.
const HIDDEN: f32 = 4.0;
const HIDDEN_FAR: f32 = 6.0;
/// A number too long for its place gets this small, no less; in a gauge, where it starts smaller, a little under.
const LEAST: f32 = 13.0;
/// The room left on each side of the words.
const SIDE: f32 = 4.0;
/// How wide a key's ring is, from the edge of what's seen: up to where the words may start.
pub const RING: f32 = SIDE;

/// The part of a screen its device's cover leaves in sight, in its pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seen {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

/// What's seen of a screen this wide: a key's, less than it has; a strip's part, all of it.
pub fn seen(width: f32) -> Seen {
    let (near, hidden) = match width < HEIGHT {
        true => (0.0, 0.0),
        false => (HIDDEN, HIDDEN + HIDDEN_FAR),
    };
    Seen {
        x: near,
        y: near,
        width: width - hidden,
        height: HEIGHT - hidden,
    }
}

/// A name's middle, under the top of what's seen.
pub const NAME: f32 = 13.0;
/// How big a value's name and its unit are on a screen this wide.
pub fn small(width: f32) -> f32 {
    if width < HEIGHT - HIDDEN - HIDDEN_FAR {
        13.0
    } else {
        SMALL
    }
}

/// One line of words, its middle at (`x`, `y`), `size` high (the font's em).
#[derive(Debug, Clone, PartialEq)]
pub struct Words {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size: f32,
}

/// `face` on a screen this wide. A value's number comes first: the words a key's data light colors.
/// `measure`: how wide a text is at a size.
pub fn layout(face: &Face, width: f32, mut measure: impl FnMut(&str, f32) -> f32) -> Vec<Words> {
    let seen = seen(width);
    let (middle, room) = (seen.x + seen.width / 2.0, seen.width - 2.0 * SIDE);
    let center = seen.y + seen.height / 2.0;
    match face {
        // Drawn as its words until its icon is: never blank.
        Face::Icon { icon, name } => {
            let text = if name.is_empty() { icon.name() } else { name };
            layout(&Face::Text(text.into()), width, measure)
        }
        Face::Picture { picture, name } => {
            let text = if name.is_empty() {
                picture.words()
            } else {
                name
            };
            layout(&Face::Text(text.into()), width, measure)
        }
        Face::Text(text) => {
            let (size, lines) = fit(text, room, seen.height - 6.0, &mut measure);
            let first = (lines.len() as f32 - 1.0) / 2.0;
            (lines.into_iter().enumerate())
                .map(|(i, text)| Words {
                    text,
                    x: middle,
                    y: center + (i as f32 - first) * size * 1.12,
                    size,
                })
                .collect()
        }
        Face::Value {
            name,
            unit,
            number,
            plus,
            decimals,
            widest: (low, high),
            ..
        } => {
            let (y, most) = match name.is_empty() {
                true => (center - 6.0, 46.0),
                false => (center, 40.0),
            };
            let n = Numbers {
                number: *number,
                plus: *plus,
                decimals: *decimals,
                widest: (*low, *high),
            };
            let n = n.words(middle, y, most, room, &mut measure);
            let small = small(width);
            let mut words = vec![n];
            for (text, y) in [(name, seen.y + NAME), (unit, seen.y + seen.height - 14.0)] {
                if !text.is_empty() {
                    words.push(Words {
                        text: cut(text, small, room, &mut measure),
                        x: middle,
                        y,
                        size: small,
                    });
                }
            }
            words
        }
    }
}

/// A value's number, wherever a look puts it.
#[derive(Debug, Clone, Copy)]
pub struct Numbers {
    pub number: Option<i64>,
    pub plus: bool,
    pub decimals: u8,
    pub widest: (i64, i64),
}

impl Numbers {
    /// Its middle at (`x`, `y`), `most` high if it fits in `room`. Sized once for the widest it can be, the minus's place kept when it can
    /// be under zero.
    pub fn words(
        self,
        x: f32,
        y: f32,
        most: f32,
        room: f32,
        measure: &mut impl FnMut(&str, f32) -> f32,
    ) -> Words {
        let (low, high) = self.widest;
        let signed = low < 0;
        let widest = [low, high].map(|n| {
            let sign = match (self.plus && n > 0, signed) {
                (true, _) => "+",
                (false, true) => "−",
                (false, false) => "",
            };
            format!("{sign}{}", digits(n, self.decimals))
        });
        let least = LEAST.min(most * 0.6);
        let mut size = most;
        while size > least && widest.iter().any(|w| measure(w, size) > room) {
            size -= 1.0;
        }
        let (text, x) = match self.number {
            None => ("—".to_string(), x),
            Some(n) if n < 0 => (format!("−{}", digits(n, self.decimals)), x),
            // Its digits where a minus would leave them.
            Some(n) if n > 0 && self.plus => {
                let shift = (measure("−", size) - measure("+", size)) / 2.0;
                (format!("+{}", digits(n, self.decimals)), x + shift)
            }
            // Beside the place of a minus: where it is when there's one.
            Some(n) if signed => (digits(n, self.decimals), x + measure("−", size) / 2.0),
            Some(n) => (digits(n, self.decimals), x),
        };
        Words { text, x, y, size }
    }
}

/// A text over [`LINES`] lines at most, as big as it fits: its own lines, a long one broken between its words.
fn fit(
    text: &str,
    room: f32,
    high: f32,
    measure: &mut impl FnMut(&str, f32) -> f32,
) -> (f32, Vec<String>) {
    let mut size = BIG;
    loop {
        let mut lines = broken(text, size, room, measure);
        let fits = lines.len() <= LINES
            && lines.len() as f32 * size * 1.15 <= high
            && lines.iter().all(|l| measure(l, size) <= room);
        if fits {
            return (size, lines);
        }
        if size <= SMALL {
            // The last line takes what's left, cut.
            if lines.len() > LINES {
                let rest = lines.split_off(LINES - 1).join(" ");
                lines.push(rest);
            }
            let lines = (lines.iter())
                .map(|l| cut(l, size, room, measure))
                .collect();
            return (size, lines);
        }
        size -= 1.0;
    }
}

fn broken(
    text: &str,
    size: f32,
    room: f32,
    measure: &mut impl FnMut(&str, f32) -> f32,
) -> Vec<String> {
    let mut lines = Vec::new();
    for own in text.lines() {
        let mut line = String::new();
        for word in own.split_whitespace() {
            if line.is_empty() {
                line = word.to_string();
                continue;
            }
            let longer = format!("{line} {word}");
            if measure(&longer, size) > room {
                lines.push(std::mem::replace(&mut line, word.to_string()));
            } else {
                line = longer;
            }
        }
        lines.push(line);
    }
    lines
}

/// `text`, its end replaced by "…" when it's too wide.
pub fn cut(text: &str, size: f32, room: f32, measure: &mut impl FnMut(&str, f32) -> f32) -> String {
    if measure(text, size) <= room {
        return text.to_string();
    }
    let mut kept: Vec<char> = text.chars().collect();
    loop {
        let short: String = kept.iter().collect::<String>().trim_end().to_string() + "…";
        if kept.pop().is_none() || measure(&short, size) <= room {
            return short;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A font whose every character is half as wide as it's high.
    fn half(text: &str, size: f32) -> f32 {
        text.chars().count() as f32 * size / 2.0
    }

    fn texts(words: &[Words]) -> Vec<&str> {
        words.iter().map(|w| w.text.as_str()).collect()
    }

    fn text(t: &str) -> Vec<Words> {
        layout(&Face::Text(t.into()), 90.0, half)
    }

    #[test]
    fn a_text_is_as_big_as_it_fits_on_three_lines() {
        let nine = text("9");
        assert_eq!((nine[0].size, nine[0].x, nine[0].y), (44.0, 44.0, 44.0));
        assert_eq!(texts(&text("Trim\noff")), ["Trim", "off"]);
        assert_eq!(text("Trim\noff").len(), 2);
        assert_eq!(texts(&text("Landing lights")), ["Landing", "lights"]);
        for t in [
            "Gear",
            "Landing lights",
            "Master arm on",
            "a b c d e f g h i",
        ] {
            let words = text(t);
            assert!(words.len() <= LINES, "{t}: {words:?}");
            for w in &words {
                assert!(half(&w.text, w.size) <= 72.0, "{t}: {w:?}");
                let (top, bottom) = (w.y - w.size / 2.0, w.y + w.size / 2.0);
                assert!(top >= 4.0 && bottom <= 84.0, "{t}: {w:?}");
            }
        }
    }

    #[test]
    fn a_text_too_long_is_cut_never_smaller() {
        let words = text("Supercalifragilistic expialidocious even though the sound of it");
        assert_eq!(words.len(), LINES);
        assert!(
            words
                .iter()
                .all(|w| w.size == SMALL && half(&w.text, w.size) <= 72.0)
        );
        assert!(
            words[0].text.ends_with('…') && words[2].text.ends_with('…'),
            "{words:?}"
        );
    }

    fn value(number: Option<i64>, widest: (i64, i64)) -> Vec<Words> {
        let face = Face::Value {
            source: crate::screen::Source::Input(crate::input::InputRef {
                device: crate::input::DeviceId::ZONES,
                control: crate::input::Control::Number(0),
            }),
            name: "Trim".into(),
            unit: "%".into(),
            number,
            plus: false,
            decimals: 0,
            widest,
            look: crate::screen::ValueLook::Number,
            scale: crate::screen::Scale::of(widest),
            marks: Default::default(),
        };
        layout(&face, 90.0, half)
    }

    /// An amount says its "+" too, its digits at the same spot as under zero. 0 has none.
    #[test]
    fn an_amount_says_its_plus() {
        let said = |n| {
            let face = Face::Value {
                source: crate::screen::Source::Input(crate::input::InputRef {
                    device: crate::input::DeviceId::ZONES,
                    control: crate::input::Control::Number(0),
                }),
                name: "Trim".into(),
                unit: "%".into(),
                number: Some(n),
                plus: true,
                decimals: 0,
                widest: (-30, 30),
                look: crate::screen::ValueLook::Number,
                scale: crate::screen::Scale::of((-30, 30)),
                marks: Default::default(),
            };
            // A "+" wider than a "−", as in most fonts.
            let measure = |t: &str, size| half(t, size) + t.matches('+').count() as f32;
            let w = layout(&face, 90.0, measure).remove(0);
            (w.text.clone(), w.x + measure(&w.text, w.size) / 2.0)
        };
        let all = [12, -12, 0].map(said);
        assert_eq!(all.each_ref().map(|w| w.0.as_str()), ["+12", "−12", "0"]);
        assert!((all[0].1 - all[1].1).abs() < 1e-3, "{all:?}");
    }

    /// The number never changes size, the minus always keeps its place.
    #[test]
    fn a_number_keeps_its_size_and_the_minus_its_place() {
        let all = [-100, -12, -1, 0, 7, 100].map(|n| value(Some(n), (-100, 100)));
        assert!(all.iter().all(|w| w[0].size == all[0][0].size));
        assert!(half("−100", all[0][0].size) <= 72.0);
        // The digits of 12 and of -12 at the same spot: only the minus comes and goes.
        let (plus, minus) = (&value(Some(12), (-100, 100))[0], &all[1][0]);
        assert_eq!(texts(&all[1]), ["−12", "Trim", "%"]);
        let right = |w: &Words| w.x + half(&w.text, w.size) / 2.0;
        assert_eq!(right(plus), right(minus));
        // Never under zero: in the middle.
        assert_eq!(value(Some(12), (0, 100))[0].x, 44.0);
        assert_eq!(value(None, (0, 100))[0].text, "—");
    }

    #[test]
    fn no_name_no_empty_words() {
        let face = Face::Value {
            source: crate::screen::Source::Input(crate::input::InputRef {
                device: crate::input::DeviceId::ZONES,
                control: crate::input::Control::Number(0),
            }),
            name: "".into(),
            unit: "".into(),
            number: Some(5),
            plus: false,
            decimals: 0,
            widest: (0, 100),
            look: crate::screen::ValueLook::Number,
            scale: crate::screen::Scale::of((0, 100)),
            marks: Default::default(),
        };
        assert_eq!(texts(&layout(&face, 60.0, half)), ["5"]);
    }
}
