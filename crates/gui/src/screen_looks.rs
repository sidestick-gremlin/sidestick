//! Which looks a Screen's window offers and what a click on one keeps (DESIGN.md "The Screen action", point 11). Pure: the row of pictures is
//! [`crate::screen_looks_ui`]'s.

use std::sync::Arc;

use sidestick_core::input::Control;
use sidestick_core::screen::{Ends, Icon, NAME_MOST, Screen, Shows, Turned, ValueLook};
use sidestick_core::stack_edit::StackAt;

use crate::i18n::Words;
use crate::model::{DeviceView, ScreenValue, UnitCheck};
use crate::number_zone::{self, Typed};

/// A look, as the window offers it: what there's to set besides is the Screen's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pick {
    Number,
    Ring,
    Dial,
    Bar,
    Graph,
    Text,
    Icon,
}

impl Pick {
    pub const ALL: [Pick; 7] = [
        Pick::Number,
        Pick::Ring,
        Pick::Dial,
        Pick::Bar,
        Pick::Graph,
        Pick::Text,
        Pick::Icon,
    ];

    pub fn of(shows: &Shows) -> Self {
        match shows {
            Shows::Text(_) => Self::Text,
            Shows::Icon { .. } | Shows::Picture { .. } => Self::Icon,
            Shows::Value { look, .. } => match look {
                ValueLook::Number => Self::Number,
                ValueLook::Ring => Self::Ring,
                ValueLook::Dial(_) => Self::Dial,
                ValueLook::Bar => Self::Bar,
                ValueLook::Graph => Self::Graph,
            },
        }
    }

    /// Its word under its picture.
    pub fn key(self) -> &'static str {
        match self {
            Self::Number => "screen.looks.number",
            Self::Ring => "screen.looks.ring",
            Self::Dial => "screen.looks.dial",
            Self::Bar => "screen.looks.bar",
            Self::Graph => "screen.looks.graph",
            Self::Text => "screen.looks.text",
            Self::Icon => "screen.looks.icon",
        }
    }

    fn is_value(self) -> bool {
        !matches!(self, Self::Text | Self::Icon)
    }
}

/// Those its input can feed and its place has room for. `built_in`: a saturation's or a trim's, which always says its amount.
pub fn offered(control: Control, strip: bool, built_in: bool) -> Vec<Pick> {
    let value = built_in || control.reads_as_axis();
    let fits = |p: &Pick| match p {
        Pick::Text => !built_in,
        Pick::Icon => !built_in && !strip,
        Pick::Number | Pick::Bar => value,
        Pick::Ring | Pick::Dial | Pick::Graph => value && !strip,
    };
    Pick::ALL.into_iter().filter(fits).collect()
}

/// What a look left aside had, for when it's picked again before the window closes.
#[derive(Debug, Clone, Default)]
pub struct Aside {
    text: Option<String>,
    /// An icon or pictures of the user's own.
    icon: Option<Shows>,
    value: Option<Shows>,
    turned: Turned,
}

impl Aside {
    fn keep(&mut self, shows: &Shows) {
        match shows {
            Shows::Text(t) => self.text = Some(t.clone()),
            Shows::Icon { .. } | Shows::Picture { .. } => self.icon = Some(shows.clone()),
            Shows::Value { look, .. } => {
                if let ValueLook::Dial(turned) = look {
                    self.turned = *turned;
                }
                self.value = Some(shows.clone());
            }
        }
    }

    /// `s` with this look, its words kept. `raw`: a value it never had is where its input is.
    pub fn with(&self, s: &Screen, pick: Pick, raw: bool) -> Shows {
        if Pick::of(&s.shows) == pick {
            return s.shows.clone();
        }
        let mut aside = self.clone();
        aside.keep(&s.shows);
        let words = match &s.shows {
            Shows::Text(t) => t,
            Shows::Icon { name, .. } | Shows::Picture { name, .. } | Shows::Value { name, .. } => {
                name
            }
        };
        let name = one_line(words);
        match pick {
            // Its lines are back, if its words are still the same.
            Pick::Text => Shows::Text(match aside.text {
                Some(t) if one_line(&t) == name => t,
                _ => name,
            }),
            Pick::Icon => match aside.icon {
                Some(Shows::Picture {
                    picture, second, ..
                }) => Shows::Picture {
                    picture,
                    second: second.filter(|_| s.again.is_some()),
                    name,
                },
                Some(Shows::Icon { icon, .. }) => Shows::Icon { icon, name },
                _ => Shows::Icon {
                    icon: first_icon(),
                    name,
                },
            },
            _ => {
                let mut shows = (aside.value).unwrap_or_else(|| Shows::value("", raw));
                if let Shows::Value { name: n, look, .. } = &mut shows {
                    *n = name;
                    *look = match pick {
                        Pick::Ring => ValueLook::Ring,
                        Pick::Dial => ValueLook::Dial(aside.turned),
                        Pick::Bar => ValueLook::Bar,
                        Pick::Graph => ValueLook::Graph,
                        _ => ValueLook::Number,
                    };
                }
                shows
            }
        }
    }

    /// A click on a look.
    pub fn pick(&mut self, s: &mut Screen, pick: Pick, raw: bool) {
        let shows = self.with(s, pick, raw);
        self.keep(&s.shows);
        s.shows = shows;
        if let (Pick::Icon, Some(again)) = (pick, &mut s.again) {
            *again = one_line(again);
        }
        debug_assert!(pick.is_value() == s.shows.is_value());
    }
}

/// Up to three lines as a name, which has one.
fn one_line(text: &str) -> String {
    let words: Vec<&str> = text.split_whitespace().collect();
    words.join(" ").chars().take(NAME_MOST).collect()
}

/// What a new Icon look starts with.
fn first_icon() -> Icon {
    let (name, _) = sidestick_draw::icons::ALL[0];
    name.parse().expect("a ready-made icon's name is one")
}

/// An icon in the user's words. One this version doesn't have: its name in the file.
pub fn icon_words(w: &Words, name: &str) -> String {
    match sidestick_draw::icons::path(name) {
        Some(_) => w.get(&format!("icon.{name}"), &[]),
        None => name.to_string(),
    }
}

/// The ready-made icons whose words have what's typed, whatever the case: in the user's language, or in the file's.
pub fn found(w: &Words, typed: &str) -> Vec<&'static str> {
    let typed = typed.trim().to_lowercase();
    (sidestick_draw::icons::ALL.iter().map(|(name, _)| *name))
        .filter(|name| {
            icon_words(w, name).to_lowercase().contains(&typed)
                || name.replace('-', " ").contains(&typed)
        })
        .collect()
}

/// "From" and "To" as typed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EndsFields {
    pub from: String,
    pub to: String,
    /// The ends they were read from, or last gave.
    of: Ends,
}

/// What's wrong with them, in the order it's said.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndsNote {
    /// One isn't a number.
    Bad,
    /// "From" isn't under "To".
    Order,
    /// One alone says nothing.
    One,
}

impl EndsNote {
    pub fn key(self) -> &'static str {
        match self {
            Self::Bad => "screen.ends_bad",
            Self::Order => "screen.ends_order",
            Self::One => "screen.ends_one",
        }
    }
}

impl EndsFields {
    /// The fields for these ends: as they're typed, unless the ends changed elsewhere (an undo).
    pub fn follow(&mut self, ends: Ends) {
        if self.of != ends {
            let text = number_zone::field_text;
            (self.from, self.to, self.of) = (text(ends.from), text(ends.to), ends);
        }
    }

    /// The ends they say now, if the file takes them, and what's wrong.
    pub fn read(&mut self) -> (Option<Ends>, Option<EndsNote>) {
        let read = |text: &str| match number_zone::read(text, false) {
            Typed::Empty => Some(None),
            Typed::Number(x) => Some(Some(x)),
            Typed::Bad | Typed::NotWhole => None,
        };
        let (Some(from), Some(to)) = (read(&self.from), read(&self.to)) else {
            return (None, Some(EndsNote::Bad));
        };
        let ends = Ends { from, to };
        if !ends.is_valid() {
            return (None, Some(EndsNote::Order));
        }
        self.of = ends;
        (
            Some(ends),
            (from.is_some() != to.is_some()).then_some(EndsNote::One),
        )
    }
}

/// The zones of the stack's input as marks on its gauge, in last digits, as the engine's. None on what the game gets.
pub fn marks(
    view: &DeviceView,
    at: StackAt,
    of: ScreenValue,
    raw: bool,
    decimals: u8,
) -> Arc<[(i64, i64)]> {
    let moved = matches!(of, ScreenValue::Output) && !raw;
    if moved || matches!(of, ScreenValue::Amount(_) | ScreenValue::State) {
        return Arc::default();
    }
    let digits = |v: f64| (v * 10f64.powi(i32::from(decimals))).round() as i64;
    let blocks = view.stack.iter().flat_map(|s| &s.blocks);
    (blocks.filter(|b| b.at == Some(at)).flat_map(|b| &b.zones))
        .filter(|z| z.enabled)
        .filter_map(|z| match &z.number {
            None => Some((digits(z.low), digits(z.high))),
            Some(n) if matches!(n.check, UnitCheck::Wrong { .. }) => None,
            Some(n) if n.low.is_none() && n.high.is_none() => None,
            Some(n) => Some((
                n.low.map_or(i64::MIN, digits),
                n.high.map_or(i64::MAX, digits),
            )),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::{Axis, DeviceId, InputRef};
    use sidestick_core::screen::OwnPicture;

    use super::*;

    fn screen(control: Control) -> Screen {
        let device = DeviceId(uuid::Uuid::from_u128(1));
        Screen::new(InputRef { device, control }, None)
    }

    #[test]
    fn only_what_its_input_can_feed() {
        use Pick::*;
        let (axis, button) = (Control::Axis(Axis::X), Control::Button(1));
        assert_eq!(offered(axis, false, false), Pick::ALL);
        assert_eq!(offered(Control::Number(3), false, false), Pick::ALL);
        assert_eq!(offered(button, false, false), [Text, Icon]);
        assert_eq!(offered(axis, true, false), [Number, Bar, Text]);
        assert_eq!(offered(button, true, false), [Text]);
        assert_eq!(offered(axis, false, true), [Number, Ring, Dial, Bar, Graph]);
        assert_eq!(offered(axis, true, true), [Number, Bar]);
    }

    /// From a look to another and back: the words follow, what the other one had is back.
    #[test]
    fn a_look_picked_keeps_the_words() {
        let mut aside = Aside::default();
        let mut s = screen(Control::Number(0));
        s.shows = Shows::Value {
            name: "Airspeed".into(),
            raw: false,
            decimals: 1,
            look: ValueLook::Dial(Turned::Left),
            ends: Ends {
                from: Some(0.0),
                to: Some(320.0),
            },
        };
        let dial = s.shows.clone();
        aside.pick(&mut s, Pick::Ring, false);
        assert!(matches!(
            &s.shows,
            Shows::Value { look: ValueLook::Ring, decimals: 1, ends, .. } if !ends.is_empty()
        ));
        aside.pick(&mut s, Pick::Text, false);
        assert_eq!(s.shows, Shows::Text("Airspeed".into()));
        aside.pick(&mut s, Pick::Icon, false);
        assert!(matches!(&s.shows, Shows::Icon { name, .. } if name == "Airspeed"));
        aside.pick(&mut s, Pick::Dial, false);
        assert_eq!(s.shows, dial);
        // Where a knob is, when it never had a value.
        let mut s = screen(Control::Button(1));
        aside = Aside::default();
        aside.pick(&mut s, Pick::Number, true);
        assert_eq!(s.shows, Shows::value("", true));
    }

    /// A name has one line: the text's lines are back with it, unless its words changed meanwhile.
    #[test]
    fn a_texts_lines_come_back() {
        let mut aside = Aside::default();
        let mut s = screen(Control::Button(1));
        s.shows = Shows::Text("Landing\nlights".into());
        s.again = Some("Lights\non".into());
        aside.pick(&mut s, Pick::Icon, false);
        assert!(matches!(&s.shows, Shows::Icon { name, .. } if name == "Landing lights"));
        assert_eq!(s.again.as_deref(), Some("Lights on"));
        aside.pick(&mut s, Pick::Text, false);
        assert_eq!(s.shows, Shows::Text("Landing\nlights".into()));
        aside.pick(&mut s, Pick::Icon, false);
        if let Shows::Icon { name, icon } = &mut s.shows {
            *name = "Taxi".into();
            *icon = "compass".parse().unwrap();
        }
        aside.pick(&mut s, Pick::Text, false);
        assert_eq!(s.shows, Shows::Text("Taxi".into()));
        aside.pick(&mut s, Pick::Icon, false);
        assert!(matches!(&s.shows, Shows::Icon { icon, .. } if icon.name() == "compass"));
    }

    /// The user's pictures are back with their look, as an icon is.
    #[test]
    fn a_picture_comes_back() {
        let [up, down] = ["up.png", "down.png"].map(|f| OwnPicture::of(f, f.as_bytes()));
        let mut s = screen(Control::Button(1));
        s.shows = Shows::Picture {
            picture: up,
            second: Some(down),
            name: "Gear".into(),
        };
        s.again = Some("".into());
        let (was, mut aside) = (s.shows.clone(), Aside::default());
        aside.pick(&mut s, Pick::Text, false);
        assert_eq!(s.shows, Shows::Text("Gear".into()));
        aside.pick(&mut s, Pick::Icon, false);
        assert_eq!(s.shows, was);
    }

    #[test]
    fn the_two_ends_as_typed() {
        let mut f = EndsFields::default();
        let mut typed = |from: &str, to: &str| {
            (f.from, f.to) = (from.into(), to.into());
            f.read()
        };
        let ends = |from, to| Some(Ends { from, to });
        assert_eq!(typed("", ""), (ends(None, None), None));
        assert_eq!(typed("0", "320"), (ends(Some(0.0), Some(320.0)), None));
        assert_eq!(typed("-2", "8.5"), (ends(Some(-2.0), Some(8.5)), None));
        assert_eq!(
            typed("", "320"),
            (ends(None, Some(320.0)), Some(EndsNote::One))
        );
        assert_eq!(typed("320", "0"), (None, Some(EndsNote::Order)));
        assert_eq!(typed("a", "0"), (None, Some(EndsNote::Bad)));
        // What's typed stays while it's wrong; the ends changed elsewhere show.
        f.follow(Ends {
            from: None,
            to: Some(320.0),
        });
        assert_eq!(f.from, "a");
        f.follow(Ends::default());
        assert_eq!((f.from.as_str(), f.to.as_str()), ("", ""));
    }

    /// Every icon has its words in both languages, and is found by them.
    #[test]
    fn icons_are_found_by_their_words() {
        for w in [Words::english(), Words::french()] {
            for (name, _) in sidestick_draw::icons::ALL {
                let words = icon_words(&w, name);
                assert!(!words.starts_with("icon."), "{name}");
                assert!(found(&w, &words.to_uppercase()).contains(&name), "{words}");
            }
            assert_eq!(found(&w, "").len(), sidestick_draw::icons::ALL.len());
            assert!(found(&w, "zzz").is_empty());
        }
        let w = Words::french();
        assert_eq!(found(&w, "parachute"), ["parachute"]);
        assert!(found(&w, "landing").contains(&"airplane-landing"));
        assert_eq!(icon_words(&w, "not-here"), "not-here");
    }
}
