//! What a device's screens show (DESIGN.md "The Screen action"): an action in any input's stack, showing that input (its value
//! or a text) on the screen it points at. Here: the action, what a screen is told to show and the number that doesn't tremble.
//! Which action shows on a screen: [`crate::eval`].
//!
//! Almost nothing here names a device ([`DeviceScreen::light`]): a device lists its screens ([`crate::brand::screens`]), its own thread draws a [`ScreenShow`].

use std::fmt;
use std::sync::Arc;
use std::time::Duration;

use crate::input::{Control, DeviceId, InputRef};
use crate::led::{Color, DeviceLed, LedId, LoupedeckLed};
use crate::merge_edit::same_axis;
use crate::modifier::ModifierKind;
use crate::preset_store::PresetLink;
use crate::profile::{Action, ActionKind, LedLine, ModeId, Profile};

pub mod layout;
pub mod look;
pub mod picture;

pub use look::{Ends, Icon, Scale, Turned, ValueLook};
pub use picture::OwnPicture;

/// The most lines a text has on a screen.
pub const LINES: usize = 3;
/// The longest text and the longest name, in characters: far more than a screen holds, so a file can't carry a book.
pub const TEXT_MOST: usize = 120;
pub const NAME_MOST: usize = 40;
/// The most decimals a game's number shows.
pub const DECIMALS_MOST: u8 = 3;

/// How far back a graph goes.
pub const GRAPH: Duration = Duration::from_secs(30);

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

    /// The LED behind its words, a touch key's. None: a strip's part has none. Only a Loupedeck has screens today.
    pub fn light(self) -> Option<DeviceLed> {
        let led = LoupedeckLed::Key(self.screen.number().and_then(|n| u8::try_from(n).ok())?);
        led.index().map(|_| DeviceLed {
            device: self.device,
            led: LedId::Loupedeck(led),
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

/// What a Screen action shows of its input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shows {
    /// Up to [`LINES`] lines, as big as they fit. Empty: the key's number; on a strip, nothing (its bar).
    Text(String),
    /// An icon, this name small on top of it (empty: none).
    Icon { icon: Icon, name: String },
    /// A picture of the user's own, in the same way. The second text may have another (None: the same one).
    Picture {
        picture: OwnPicture,
        second: Option<OwnPicture>,
        name: String,
    },
    /// Its value: an axis's, a game's value or number.
    Value {
        /// Small on top.
        name: String,
        /// An axis where it is, before its curve; else what the game gets.
        raw: bool,
        /// A game's number only.
        decimals: u8,
        look: ValueLook,
        /// A game's number only, whose range nobody knows.
        ends: Ends,
    },
}

impl Shows {
    /// Its value as a plain number, this name above it.
    pub fn value(name: impl Into<String>, raw: bool) -> Self {
        Self::Value {
            name: name.into(),
            raw,
            decimals: 0,
            look: ValueLook::Number,
            ends: Ends::default(),
        }
    }

    pub fn is_value(&self) -> bool {
        matches!(self, Self::Value { .. })
    }

    pub fn is_graph(&self) -> bool {
        let graph = ValueLook::Graph;
        matches!(self, Self::Value { look, .. } if *look == graph)
    }

    /// Whether a data light has something to light: a number or an icon. Nothing inside a user's own picture is recolored.
    pub fn has_data(&self) -> bool {
        !matches!(self, Self::Text(_) | Self::Picture { .. })
    }

    /// The user's own pictures it shows.
    pub fn pictures(&self) -> impl Iterator<Item = &OwnPicture> {
        let (first, second) = match self {
            Self::Picture {
                picture, second, ..
            } => (Some(picture), second.as_ref()),
            _ => (None, None),
        };
        first.into_iter().chain(second)
    }
}

/// A Screen action: its words, and its light behind them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Screen {
    /// None: not picked yet, it shows nowhere.
    pub on: Option<DeviceScreen>,
    pub shows: Shows,
    /// A second text (empty: it says the same as the first, only the light changes). On a button or a hat each press shows the other
    /// one; on a zone or a game's state, it's there while that's on. None: one text.
    pub again: Option<String>,
    pub light: ScreenLight,
    /// On a strip, which has no light: the plain color behind its words. None: black.
    pub background: Option<Color>,
    /// On a strip: how long it stays after its last change (None: this PC's default). On a key, kept for when it's pointed at
    /// a strip.
    pub stays: Option<Duration>,
}

/// A Screen's LED (DESIGN.md "The Screen action", point 8): an LED action's two lists, the Screen deciding which one plays. Empty: none,
/// what's under shows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScreenLight {
    /// While the second text shows.
    pub lines: Vec<LedLine>,
    /// While the first one does, the only one when there's no second.
    pub off: Vec<LedLine>,
    /// Linked to an LED preset, its lists mounted at load.
    pub preset: Option<PresetLink>,
    pub was_preset: Option<String>,
}

impl Screen {
    /// A new one on `input`: its value if it has one, else a text.
    pub fn new(input: InputRef, on: Option<DeviceScreen>) -> Self {
        Self {
            on,
            shows: match input.control.reads_as_axis() {
                true => Shows::value("", false),
                false => Shows::Text(String::new()),
            },
            again: None,
            light: ScreenLight::default(),
            background: None,
            stays: None,
        }
    }

    /// A saturation's or a trim's own (DESIGN.md "A built-in screen"): its real amount on that key, this name above it.
    pub fn built_in(on: DeviceScreen, name: impl Into<String>) -> Self {
        Self {
            on: Some(on),
            shows: Shows::value(name, false),
            again: None,
            light: ScreenLight::default(),
            background: None,
            stays: None,
        }
    }

    /// An action's: a Screen action, or the one built into a saturation or a trim.
    pub fn of(action: &Action) -> Option<&Self> {
        action.kind.screen()
    }

    /// Whether it can sit on an input: a value on one that has a value, a second text on one that's pressed, two ends on a game's number.
    pub fn fits(&self, input: InputRef) -> bool {
        let value = input.control.reads_as_axis();
        match &self.shows {
            Shows::Value { ends, .. } => {
                let number = matches!(input.control, Control::Number(_));
                value && self.again.is_none() && (number || ends.is_empty())
            }
            Shows::Text(_) | Shows::Icon { .. } | Shows::Picture { .. } => {
                !(value && self.again.is_some())
            }
        }
    }

    /// Its key's own light, "This key" in its lists. None: a strip's part has none, nor a screen not picked yet.
    pub fn key_light(&self) -> Option<DeviceLed> {
        self.on.and_then(DeviceScreen::light)
    }

    /// Takes off what its place or its words have no use for: a strip has no light and not every look, a key no plain background, one
    /// text no second list and no second picture.
    pub fn tidy(&mut self) {
        if self.shows.is_value() {
            self.again = None;
        }
        match self.on.map(|on| on.screen.is_strip()) {
            Some(true) => {
                self.light = ScreenLight::default();
                match &mut self.shows {
                    Shows::Icon { name, .. } | Shows::Picture { name, .. } => {
                        self.shows = Shows::Text(std::mem::take(name));
                    }
                    Shows::Value { look, .. } if !look.on_strip() => *look = ValueLook::Number,
                    Shows::Text(_) | Shows::Value { .. } => {}
                }
            }
            Some(false) => self.background = None,
            None => {}
        }
        if self.again.is_none() {
            self.light.lines.clear();
            if let Shows::Picture { second, .. } = &mut self.shows {
                *second = None;
            }
        }
    }
}

/// What a screen shows now.
#[derive(Debug, Clone, PartialEq)]
pub struct ScreenShow {
    pub face: Face,
    /// A strip's part: the color behind its words (None: black). A key's is its light.
    pub background: Option<Color>,
    /// It goes this long after its last change (a strip's part). None: it's there as long as it holds.
    pub stays: Option<Duration>,
}

impl ScreenShow {
    /// The text's color and the background's on `light`, its key's own (None: no light, black): the text black or white, whichever
    /// reads best on it, so a light never eats the words.
    pub fn colors(&self, light: Option<Color>) -> (Color, Color) {
        let background = self.background.or(light).unwrap_or(Color::OFF);
        (readable_on(background), background)
    }

    /// Whether the user would see a change from `old`: what brings a strip's part back. The size a number is made for says nothing.
    pub fn says_as(&self, old: &Self) -> bool {
        let face = match (&self.face, &old.face) {
            (
                Face::Value {
                    source: _,
                    name,
                    unit,
                    number,
                    plus: _,
                    decimals,
                    widest: _,
                    look: _,
                    scale: _,
                    marks: _,
                },
                Face::Value {
                    source: _,
                    name: old_name,
                    unit: old_unit,
                    number: old_number,
                    plus: _,
                    decimals: old_decimals,
                    widest: _,
                    look: _,
                    scale: _,
                    marks: _,
                },
            ) => (name, unit, number, decimals) == (old_name, old_unit, old_number, old_decimals),
            (new, old) => new == old,
        };
        face && self.background == old.background
    }
}

/// What a number is of, whatever the words beside it: a graph's past is this one's only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Source {
    /// An axis where it is or a game's value: the same one in every mode.
    Input(InputRef),
    /// What a mode makes of an input: what the game gets from it, or the amount of its saturation or its trim.
    Made(ModeId, InputRef, Option<ModifierKind>),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Face {
    Text(Arc<str>),
    Icon {
        icon: Icon,
        name: Arc<str>,
    },
    /// A picture of the user's own: its words when this PC doesn't have it.
    Picture {
        picture: OwnPicture,
        name: Arc<str>,
    },
    Value {
        source: Source,
        name: Arc<str>,
        unit: Arc<str>,
        /// In last digits (12.5 with 1 decimal: 125). None: its device or its game is away.
        number: Option<i64>,
        /// Above zero it says its "+": a saturation's or a trim's amount.
        plus: bool,
        decimals: u8,
        /// The lowest and the highest it can read, or has read since On when that isn't known, in last digits: what the number's
        /// size is made for, once. The lowest under zero: the minus always has its place.
        widest: (i64, i64),
        look: ValueLook,
        /// What its needle, its bar or its ring goes over. They follow the number drawn, so they don't tremble either.
        scale: Scale,
        /// Its zones, low and high ends on that scale and past it: a mark each.
        marks: Arc<[(i64, i64)]>,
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
    match luminance(background) > 0.179 {
        true => Color::OFF,
        false => Color::rgb(255, 255, 255),
    }
}

/// How far apart two colors look (WCAG 2): 1, the same, to 21, black on white.
pub fn contrast(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(a), luminance(b));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// How bright a color looks, 0 to 1.
fn luminance(c: Color) -> f64 {
    let channel = |v: u8| {
        let v = f64::from(v) / 255.0;
        match v <= 0.04045 {
            true => v / 12.92,
            false => ((v + 0.055) / 1.055).powf(2.4),
        }
    };
    0.2126 * channel(c.r) + 0.7152 * channel(c.g) + 0.0722 * channel(c.b)
}

/// Several Screens on one screen in one mode (by hand, an import: the window makes one per key and mode): the last one shows, the
/// others never do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScreenClash {
    pub screen: DeviceScreen,
    pub mode: ModeId,
    /// Their inputs, in the profile's order: the last one's shows.
    pub inputs: Vec<InputRef>,
}

impl ActionKind {
    /// What it shows on a device's screen: a Screen action's, or the one built into a saturation or a trim.
    pub fn screen(&self) -> Option<&Screen> {
        match self {
            Self::Screen(s) => Some(s),
            Self::Saturation(s) => s.screen.as_deref(),
            Self::Trim(t) => t.screen.as_deref(),
            _ => None,
        }
    }

    /// [`Self::screen`], to change.
    pub fn screen_mut(&mut self) -> Option<&mut Screen> {
        match self {
            Self::Screen(s) => Some(s),
            Self::Saturation(s) => s.screen.as_deref_mut(),
            Self::Trim(t) => t.screen.as_deref_mut(),
            _ => None,
        }
    }

    /// The key a saturation or a trim shows on picked, or taken off. Nothing on any other action.
    pub fn set_built_in(&mut self, screen: Option<Screen>) {
        let screen = screen.map(Box::new);
        match self {
            Self::Saturation(s) => s.screen = screen,
            Self::Trim(t) => t.screen = screen,
            _ => {}
        }
    }
}

impl Profile {
    /// Every screen an action shows on, a saturation's and a trim's own too, with its stack's place and its own, in the profile's order.
    pub fn screens(&self) -> impl Iterator<Item = (usize, usize, &Screen)> {
        (self.stacks.iter().enumerate()).flat_map(|(s, stack)| {
            (stack.actions.iter().enumerate())
                .filter_map(move |(a, action)| Some((s, a, Screen::of(action)?)))
        })
    }

    /// A new Screen on a trim's knob shows where the knob is, whatever else it moves: the trim's amount is its built-in screen's.
    pub(crate) fn screen_on_a_knob(&self, input: InputRef, screen: &mut Screen) {
        if let Shows::Value { raw, .. } = &mut screen.shows
            && !self.trimmed_by(input).is_empty()
        {
            *raw = true;
        }
    }

    /// `knob` was just picked to trim an axis, its first: the Screens on it go on showing where it is, none turns into the trim's.
    pub(crate) fn screens_stay_on(&mut self, knob: InputRef) {
        if self.trimmed_by(knob).len() != 1 {
            return;
        }
        let drives = |a: &Action| a.enabled && matches!(a.kind, ActionKind::Axis { .. });
        for stack in
            (self.stacks.iter_mut()).filter(|s| s.input == knob && !s.actions.iter().any(drives))
        {
            for a in &mut stack.actions {
                if let ActionKind::Screen(s) = &mut a.kind
                    && let Shows::Value { raw, .. } = &mut s.shows
                {
                    *raw = true;
                }
            }
        }
    }

    /// Whether two actions' built-in screens, (stack, action), are one to the user: a saturation preset's, whichever axis says it, or
    /// an axis's and its copy on a merge it's in.
    pub fn one_screen(&self, a: (usize, usize), b: (usize, usize)) -> bool {
        let input = |(s, _): (usize, usize)| self.stacks[s].input;
        let kind = |(s, a): (usize, usize)| &self.stacks[s].actions[a].kind;
        let one_axis = || input(a) != input(b) && same_axis(&self.merges, input(a), input(b));
        match (kind(a), kind(b)) {
            (ActionKind::Saturation(x), ActionKind::Saturation(y)) => {
                (x.preset.is_some() && x.preset == y.preset) || one_axis()
            }
            (ActionKind::Trim(_), ActionKind::Trim(_)) => one_axis(),
            _ => false,
        }
    }

    /// The screens with several Screens in one mode (EDGE_CASES G27), one turned off left out, those that are one counted once.
    pub fn screen_clashes(&self) -> Vec<ScreenClash> {
        let mut found: Vec<(ScreenClash, Vec<(usize, usize)>)> = Vec::new();
        for (s, a, x) in self.screens() {
            let stack = &self.stacks[s];
            let Some(screen) = x.on.filter(|_| stack.actions[a].enabled) else {
                continue;
            };
            match (found.iter_mut()).find(|(c, _)| c.screen == screen && c.mode == stack.mode) {
                Some((c, those)) => {
                    if !those.iter().any(|&o| self.one_screen(o, (s, a))) {
                        c.inputs.push(stack.input);
                        those.push((s, a));
                    }
                }
                None => {
                    let clash = ScreenClash {
                        screen,
                        mode: stack.mode,
                        inputs: vec![stack.input],
                    };
                    found.push((clash, vec![(s, a)]));
                }
            }
        }
        (found.into_iter().map(|(c, _)| c))
            .filter(|c| c.inputs.len() > 1)
            .collect()
    }
}

#[cfg(test)]
mod tests;
