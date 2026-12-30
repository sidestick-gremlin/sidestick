//! What a device's screens show (DESIGN.md "The Screen action"): an action in any input's stack, showing that input (its value
//! or a text) on the screen it points at. Here: the action, what a screen is told to show and the number that doesn't tremble.
//! Which action shows on a screen: [`crate::eval`].
//!
//! Nothing here names a device: a device lists its screens ([`crate::brand::screens`]), its own thread draws a [`ScreenShow`].

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::input::{Control, DeviceId, InputRef};
use crate::led::Color;
use crate::profile::{Action, ActionKind, ModeId, Profile};
use crate::times::{TimeOf, Times};

pub mod layout;

/// The most lines a text has on a screen.
pub const LINES: usize = 3;
/// The longest text and the longest name, in characters: far more than a screen holds, so a file can't carry a book.
pub const TEXT_MOST: usize = 120;
pub const NAME_MOST: usize = 40;
/// The most decimals a game's number shows.
pub const DECIMALS_MOST: u8 = 3;

/// The number drawn stays until the value is this far from it, in its last digit (DESIGN.md "The Screen action", the display's
/// margin): 12 stays from 11.1 to 12.9. Under 1, so every number still shows, both ends too.
pub const MARGIN: f64 = 0.9;

/// One screen of a device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ScreenId {
    /// A button's own: a touch key.
    Button(u16),
    /// A third of a touch strip, which has a bar of its own to go back to: it shows for a while only ([`Screen::stays`]).
    Strip(Side, Third),
}

/// Which of a device's two strips.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Side {
    Left,
    Right,
}

impl Side {
    pub const ALL: [Side; 2] = [Side::Left, Side::Right];

    /// Its word in a profile.
    pub fn word(self) -> &'static str {
        match self {
            Self::Left => "left",
            Self::Right => "right",
        }
    }
}

/// Which third of a strip, one beside each knob.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Third {
    Top,
    Middle,
    Bottom,
}

impl Third {
    pub const ALL: [Third; 3] = [Third::Top, Third::Middle, Third::Bottom];

    /// Its word in a profile.
    pub fn word(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Middle => "middle",
            Self::Bottom => "bottom",
        }
    }
}

impl ScreenId {
    /// What it shows with nothing of the user's: a key's number. None: a strip's part, its bar.
    pub fn number(self) -> Option<u16> {
        match self {
            Self::Button(n) => Some(n),
            Self::Strip(..) => None,
        }
    }

    /// Whether what it shows goes after a while, for something of the device's own.
    pub fn is_strip(self) -> bool {
        matches!(self, Self::Strip(..))
    }
}

/// A screen, on which device: what a Screen action shows on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceScreen {
    pub device: DeviceId,
    pub screen: ScreenId,
}

impl DeviceScreen {
    /// The input this screen is on: a key's own stack is the base of what it shows. None: a strip's part, which has no stack.
    pub fn input(self) -> Option<InputRef> {
        self.screen.number().map(|n| InputRef {
            device: self.device,
            control: Control::Button(n),
        })
    }
}

impl fmt::Display for ScreenId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Button(n) => write!(f, "button {n}"),
            Self::Strip(side, third) => write!(f, "{} strip, {}", side.word(), third.word()),
        }
    }
}

/// A blink's speed, the LEDs' two (one default time for both): the text's color and the background's swap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Blink {
    Slow,
    Fast,
}

impl Blink {
    pub fn length(self, times: &Times) -> Duration {
        match self {
            Self::Slow => times.get(TimeOf::SlowBlink),
            Self::Fast => times.get(TimeOf::FastBlink),
        }
    }

    /// Its word in a profile.
    pub fn word(self) -> &'static str {
        match self {
            Self::Slow => "slow",
            Self::Fast => "fast",
        }
    }
}

/// What a Screen action shows of its input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    /// Up to [`LINES`] lines, as big as they fit. Empty: the key's number; on a strip, nothing (its bar).
    Text(String),
    /// Its value: an axis's, a game's value or number.
    Value {
        /// Small on top.
        name: String,
        /// An axis where it is, before its curve; else what the game gets.
        raw: bool,
        /// A game's number only.
        decimals: u8,
    },
}

impl Shows {
    pub fn is_value(&self) -> bool {
        matches!(self, Self::Value { .. })
    }
}

/// A Screen action.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// None: not picked yet, it shows nowhere.
    pub on: Option<DeviceScreen>,
    pub shows: Shows,
    /// None: what's under ([`colors`]).
    pub color: Option<Color>,
    pub background: Option<Color>,
    pub blink: Option<Blink>,
    /// On a button, a zone, a hat or a game's state: only while it's pressed. Else as long as its mode and conditions hold.
    pub held: bool,
    /// On a strip: how long it stays after its last change (None: this PC's default). On a key, kept for when it's pointed at
    /// a strip.
    pub stays: Option<Duration>,
}

impl Screen {
    /// A new one on `input`: its value if it has one, else a text; on a key's own screen always there, elsewhere while pressed.
    pub fn new(input: InputRef, on: Option<DeviceScreen>) -> Self {
        let value = input.control.reads_as_axis();
        Self {
            on,
            shows: match value {
                true => Shows::Value {
                    name: String::new(),
                    raw: false,
                    decimals: 0,
                },
                false => Shows::Text(String::new()),
            },
            color: None,
            background: None,
            blink: None,
            held: !value && on.is_none_or(|s| s.input() != Some(input)),
            stays: None,
        }
    }

    /// An action's, if it is one.
    pub fn of(action: &Action) -> Option<&Self> {
        match &action.kind {
            ActionKind::Screen(s) => Some(s),
            _ => None,
        }
    }

    /// Whether it can sit on an input: a value on one that has a value, "while held" on one that's pressed.
    pub fn fits(&self, input: InputRef) -> bool {
        let value = input.control.reads_as_axis();
        match self.shows.is_value() {
            true => value && !self.held,
            false => !(value && self.held),
        }
    }
}

/// What a screen shows now: the text swaps with the background on the blink's second half, the device's thread's to time.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenShow {
    pub face: Face,
    /// As the user set them ([`colors`]); what's drawn: [`ScreenShow::colors`].
    pub color: Option<Color>,
    pub background: Option<Color>,
    /// One blink's length, on and off.
    pub blink: Option<Duration>,
    /// It goes this long after its last change (a strip's part). None: it's there as long as it holds.
    pub stays: Option<Duration>,
}

impl ScreenShow {
    /// The text's color and the background's on `light`, its key's own (None: no light, black). A background of its own covers the
    /// light; without one the text is black or white, whichever reads best on it, so a light never eats the words.
    pub fn colors(&self, light: Option<Color>) -> (Color, Color) {
        let light = light.filter(|l| *l != Color::OFF);
        let background = self.background.or(light).unwrap_or(Color::OFF);
        let color = (self.color).filter(|_| self.background.is_some() || light.is_none());
        (color.unwrap_or_else(|| readable_on(background)), background)
    }

    /// Whether the user would see a change from `old`: what brings a strip's part back. The size a number is made for says nothing.
    pub fn says_as(&self, old: &Self) -> bool {
        let face = match (&self.face, &old.face) {
            (
                Face::Value {
                    name,
                    unit,
                    number,
                    decimals,
                    widest: _,
                },
                Face::Value {
                    name: old_name,
                    unit: old_unit,
                    number: old_number,
                    decimals: old_decimals,
                    widest: _,
                },
            ) => (name, unit, number, decimals) == (old_name, old_unit, old_number, old_decimals),
            (new, old) => new == old,
        };
        face && (self.color, self.background, self.blink) == (old.color, old.background, old.blink)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    Text(Arc<str>),
    Value {
        name: Arc<str>,
        unit: Arc<str>,
        /// In last digits (12.5 with 1 decimal: 125). None: its device or its game is away.
        number: Option<i64>,
        decimals: u8,
        /// The lowest and the highest it can read, or has read since On when that isn't known, in last digits: what the number's
        /// size is made for, once. The lowest under zero: the minus always has its place.
        widest: (i64, i64),
    },
}

/// The number as written, without its sign (its place is the screen's to keep): 125 with 1 decimal is "12.5".
pub fn digits(number: i64, decimals: u8) -> String {
    let (n, d) = (number.unsigned_abs(), usize::from(decimals));
    match d {
        0 => n.to_string(),
        _ => {
            let ten = 10u64.pow(d as u32);
            format!("{}.{:0d$}", n / ten, n % ten)
        }
    }
}

/// The number to draw for `value`, both in last digits: the one drawn until the value is [`MARGIN`] away, then the value rounded.
pub fn steady(drawn: Option<i64>, value: f64) -> i64 {
    match drawn {
        Some(n) if (value - n as f64).abs() < MARGIN => n,
        _ => value.round() as i64,
    }
}

/// Black or white, whichever reads best on `background` (the two contrasts of WCAG 2 are equal at 0.179).
pub fn readable_on(background: Color) -> Color {
    let channel = |v: u8| {
        let v = f64::from(v) / 255.0;
        match v <= 0.04045 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        }
    };
    let light = 0.2126 * channel(background.r)
        + 0.7152 * channel(background.g)
        + 0.0722 * channel(background.b);
    match light > 0.179 {
        true => Color::OFF,
        false => Color::rgb(255, 255, 255),
    }
}

/// The text's color and the background's, from what the one that shows sets, then the key's own actions under it, the top one
/// first: each the first that's set. A background set above any text's color leaves it unset (black or white then), never the key's
/// (yellow on yellow otherwise).
pub fn colors(
    from_top: impl Iterator<Item = (Option<Color>, Option<Color>)>,
) -> (Option<Color>, Option<Color>) {
    let (mut color, mut background) = (None, None);
    for (c, b) in from_top {
        if color.is_none() && background.is_none() {
            color = c;
        }
        background = background.or(b);
    }
    (color, background)
}

/// Two inputs showing on one screen in one mode with nothing to tell them apart: one hides the other for good.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenClash {
    pub screen: DeviceScreen,
    pub mode: ModeId,
    /// The inputs, in the profile's order: the last one shows.
    pub inputs: Vec<InputRef>,
}

impl Profile {
    /// Every Screen action, with its stack's place and its own, in the profile's order.
    pub fn screens(&self) -> impl Iterator<Item = (usize, usize, &Screen)> {
        (self.stacks.iter().enumerate()).flat_map(|(s, stack)| {
            (stack.actions.iter().enumerate())
                .filter_map(move |(a, action)| Some((s, a, Screen::of(action)?)))
        })
    }

    /// Whether a Screen action is always there: on, and nothing makes it come and go.
    pub fn screen_always(&self, s: usize, a: usize) -> bool {
        self.stacks[s].actions[a].enabled && !self.screen_comes_and_goes(s, a)
    }

    /// Whether a Screen action comes and goes: "While held", or a condition of its own, of its stack or, on a zone, of what
    /// makes the zone (Z9).
    pub(crate) fn screen_comes_and_goes(&self, s: usize, a: usize) -> bool {
        let stack = &self.stacks[s];
        let action = &stack.actions[a];
        let gated = || {
            crate::profile::zone_of(stack.input).is_some_and(|zone| {
                (self.stacks.iter())
                    .flat_map(|s| s.actions.iter().map(move |a| (s, a)))
                    .filter(|(_, a)| matches!(&a.kind, ActionKind::Zone(z) if z.zone == zone))
                    .any(|(s, a)| !s.when.is_empty() || !a.when.is_empty())
            })
        };
        Screen::of(action).is_some_and(|x| x.held)
            || !stack.when.is_empty()
            || !action.when.is_empty()
            || gated()
    }

    /// The screens two other inputs share for good (neither is the key's own).
    pub fn screen_clashes(&self) -> Vec<ScreenClash> {
        let mut found: Vec<ScreenClash> = Vec::new();
        for (s, a, x) in self.screens() {
            let stack = &self.stacks[s];
            let Some(screen) = x.on.filter(|on| on.input() != Some(stack.input)) else {
                continue;
            };
            if !self.screen_always(s, a) {
                continue;
            }
            match (found.iter_mut()).find(|c| c.screen == screen && c.mode == stack.mode) {
                Some(c) if c.inputs.contains(&stack.input) => {}
                Some(c) => c.inputs.push(stack.input),
                None => found.push(ScreenClash {
                    screen,
                    mode: stack.mode,
                    inputs: vec![stack.input],
                }),
            }
        }
        found.retain(|c| c.inputs.len() > 1);
        found
    }
}

#[cfg(test)]
mod tests;
