//! LEDs on the devices (DESIGN.md "LED control"): which LED, and what color.
//!
//! Colors are the same for every brand; the address of an LED is each brand's own ([`LedId`]): Virpil, the
//! first, uses a board on the device and the LED's number on that board, as Virpil's own LED tool numbers
//! them. A new brand is a new variant, with its own backend (DESIGN.md "LED control").

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;
use std::time::Duration;

use crate::input::DeviceId;
use crate::times::{Period, Times};

/// A color, 0 ..= 255 per channel. A device shows what it can of it (Virpil: 4 levels per channel).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

impl Color {
    pub const OFF: Color = Color::rgb(0, 0, 0);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Color {
        Color { r, g, b }
    }

    /// The colors with a name, for profiles and the command line.
    pub const NAMED: [(&str, Color); 10] = [
        ("off", Color::OFF),
        ("red", Color::rgb(255, 0, 0)),
        ("green", Color::rgb(0, 255, 0)),
        ("blue", Color::rgb(0, 0, 255)),
        ("yellow", Color::rgb(255, 255, 0)),
        ("cyan", Color::rgb(0, 255, 255)),
        ("magenta", Color::rgb(255, 0, 255)),
        ("white", Color::rgb(255, 255, 255)),
        ("orange", Color::rgb(255, 128, 0)),
        ("purple", Color::rgb(128, 0, 255)),
    ];

    /// How bright a named color can be, from the brightest (the 10 colors, 3 levels each).
    pub const BRIGHTNESS: [Brightness; 3] = [Brightness::Full, Brightness::Medium, Brightness::Dim];

    /// This color at a brightness: each channel scaled, so Virpil's 4 levels per channel show it exactly
    /// (255 → 170 → 85 for full, medium, dim).
    pub const fn at(self, brightness: Brightness) -> Color {
        let l = brightness.level();
        Color::rgb(scale(self.r, l), scale(self.g, l), scale(self.b, l))
    }

    /// The brightness levels the GUI offers for a named color: 3, but 2 for orange and purple (dim, Virpil's
    /// 4 levels per channel make them plain red and blue) and 1 for off.
    pub fn brightness_levels(name: &str) -> &'static [Brightness] {
        match name {
            "off" => &Color::BRIGHTNESS[..1],
            "orange" | "purple" => &Color::BRIGHTNESS[..2],
            _ => &Color::BRIGHTNESS,
        }
    }

    /// The named color and brightness this is, if it's one (`red`, `medium red`, `dim red`).
    pub fn named(self) -> Option<(&'static str, Brightness)> {
        Color::BRIGHTNESS.iter().find_map(|&b| {
            Color::NAMED
                .iter()
                .find(|(n, c)| c.at(b) == self && (*n != "off" || b == Brightness::Full))
                .map(|(n, _)| (*n, b))
        })
    }
}

/// A channel at `level` out of 3, rounded so 255 gives 170 and 85.
const fn scale(v: u8, level: u8) -> u8 {
    ((v as u16 * level as u16 + 1) / 3) as u8
}

/// How bright a named color shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Brightness {
    Full,
    Medium,
    Dim,
}

impl Brightness {
    /// Out of 3.
    pub const fn level(self) -> u8 {
        match self {
            Brightness::Full => 3,
            Brightness::Medium => 2,
            Brightness::Dim => 1,
        }
    }

    /// The word before a color's name in a profile: none for full, `medium`, `dim`.
    pub fn word(self) -> Option<&'static str> {
        match self {
            Brightness::Full => None,
            Brightness::Medium => Some("medium"),
            Brightness::Dim => Some("dim"),
        }
    }
}

impl FromStr for Color {
    type Err = String;

    /// A name (`red`), at a brightness (`medium red`, `dim red`), or `#RRGGBB`.
    fn from_str(s: &str) -> Result<Color, String> {
        let lower = s.trim().to_ascii_lowercase();
        let (brightness, name) = match lower.split_once(' ') {
            Some(("medium", n)) => (Brightness::Medium, n.trim()),
            Some(("dim", n)) => (Brightness::Dim, n.trim()),
            _ => (Brightness::Full, lower.as_str()),
        };
        if let Some(&(_, c)) = Color::NAMED.iter().find(|(n, _)| *n == name) {
            return Ok(c.at(brightness));
        }
        let bad = || {
            let names: Vec<&str> = Color::NAMED.iter().map(|(n, _)| *n).collect();
            format!(
                "unknown color `{s}`: use {} (`medium red`, `dim red` for less bright) or #RRGGBB",
                names.join(", ")
            )
        };
        let hex = lower.strip_prefix('#').ok_or_else(bad)?;
        if hex.len() != 6 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(bad());
        }
        let channel = |i: usize| u8::from_str_radix(&hex[i..i + 2], 16).map_err(|_| bad());
        Ok(Color::rgb(channel(0)?, channel(2)?, channel(4)?))
    }
}

impl fmt::Display for Color {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.named() {
            Some((name, b)) => match b.word() {
                Some(word) => write!(f, "{word} {name}"),
                None => f.write_str(name),
            },
            None => write!(f, "#{:02X}{:02X}{:02X}", self.r, self.g, self.b),
        }
    }
}

/// A Virpil board: where an LED sits on the device (or on a device chained to it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Board {
    /// LEDs 1 ..= 4.
    AddOn,
    /// LEDs 1 ..= 20.
    OnBoard,
    /// LEDs 1 ..= 20.
    Slave,
    /// LEDs 1 ..= 10.
    Extra,
}

impl Board {
    pub const ALL: [Board; 4] = [Board::AddOn, Board::OnBoard, Board::Slave, Board::Extra];

    pub fn name(self) -> &'static str {
        match self {
            Board::AddOn => "addon",
            Board::OnBoard => "onboard",
            Board::Slave => "slave",
            Board::Extra => "extra",
        }
    }

    /// How many LEDs the board can have.
    pub fn leds(self) -> u8 {
        match self {
            Board::AddOn => 4,
            Board::OnBoard | Board::Slave => 20,
            Board::Extra => 10,
        }
    }
}

/// One LED of a device, in its brand's own addressing (DESIGN.md "LED control", Brands): the type keeps one brand's
/// address from reaching another's module.
#[non_exhaustive]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LedId {
    Virpil(VirpilLed),
    Sony(SonyLed),
    Loupedeck(LoupedeckLed),
}

/// What an LED can show (DESIGN.md "LED control", Brands): the canvas and the picker follow it. Colors stay shared
/// (RGB): each device shows what it can.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LedShows {
    /// Any color (a Virpil LED's 4 levels a channel, a lightbar's 256).
    AnyColor,
    /// On or off, in its own color: any color but black is on.
    OnOff,
}

impl LedId {
    pub fn shows(self) -> LedShows {
        match self {
            LedId::Virpil(_) | LedId::Sony(SonyLed::Lightbar) | LedId::Loupedeck(_) => {
                LedShows::AnyColor
            }
            LedId::Sony(SonyLed::Player(_)) => LedShows::OnOff,
        }
    }
}

impl LedId {
    /// Whether it's a part drawn on a key (its data, its ring), not a light of the device: not on the LED canvas, in no group, so a
    /// mode's colors, the device's own and the app signals never reach it (DESIGN.md "The Screen action", point 8).
    pub fn is_part(self) -> bool {
        matches!(
            self,
            LedId::Loupedeck(LoupedeckLed::Data(_) | LoupedeckLed::Ring(_))
        )
    }

    /// The address of a light of the device, where a part of a key has no place.
    pub fn parse_whole(s: &str) -> Result<LedId, String> {
        s.parse::<LedId>()?.whole()
    }

    /// Itself, a light of the device. An error: a part of a key.
    pub fn whole(self) -> Result<LedId, String> {
        match self.is_part() {
            true => Err(format!(
                "`{self}` is a part of a key: only an LED action, a condition's light or a Screen can light it"
            )),
            false => Ok(self),
        }
    }

    /// The key a part is on, and which part it is; any other light: itself, its background.
    pub fn key_and_part(self) -> (LedId, KeyPart) {
        match self {
            LedId::Loupedeck(LoupedeckLed::Data(n)) => {
                (LedId::Loupedeck(LoupedeckLed::Key(n)), KeyPart::Data)
            }
            LedId::Loupedeck(LoupedeckLed::Ring(n)) => {
                (LedId::Loupedeck(LoupedeckLed::Key(n)), KeyPart::Ring)
            }
            light => (light, KeyPart::Background),
        }
    }

    /// That part of the key this light is. None: it has no such part (a round button's data).
    pub fn part(self, part: KeyPart) -> Option<LedId> {
        match (part, self) {
            (KeyPart::Background, _) => Some(self),
            (KeyPart::Data, LedId::Loupedeck(LoupedeckLed::Key(n))) => {
                Some(LedId::Loupedeck(LoupedeckLed::Data(n)))
            }
            (KeyPart::Ring, LedId::Loupedeck(LoupedeckLed::Key(n))) => {
                Some(LedId::Loupedeck(LoupedeckLed::Ring(n)))
            }
            _ => None,
        }
    }
}

/// The parts of a touch key, each lit on its own (DESIGN.md "The Screen action", point 8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
pub enum KeyPart {
    /// The whole square, behind the words.
    #[default]
    Background,
    /// The number it shows.
    Data,
    /// A frame around it.
    Ring,
}

impl KeyPart {
    pub const ALL: [KeyPart; 3] = [KeyPart::Background, KeyPart::Data, KeyPart::Ring];

    /// Its word in a file. None: the background, the light itself.
    pub fn word(self) -> Option<&'static str> {
        match self {
            KeyPart::Background => None,
            KeyPart::Data => Some("data"),
            KeyPart::Ring => Some("ring"),
        }
    }
}

impl FromStr for LedId {
    type Err = String;

    /// Virpil's `onboard:5`; Sony's `lightbar`, `player:1`; the Loupedeck's `round:1`, `key:9`, `key:9:data`.
    fn from_str(s: &str) -> Result<LedId, String> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("lightbar")
            || t.split_once(':')
                .is_some_and(|(k, _)| k.trim().eq_ignore_ascii_case("player"))
        {
            return t.parse().map(LedId::Sony);
        }
        if t.split_once(':')
            .is_some_and(|(k, _)| ["round", "key"].contains(&&*k.trim().to_ascii_lowercase()))
        {
            return t.parse().map(LedId::Loupedeck);
        }
        t.parse().map(LedId::Virpil)
    }
}

impl fmt::Display for LedId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedId::Virpil(led) => led.fmt(f),
            LedId::Sony(led) => led.fmt(f),
            LedId::Loupedeck(led) => led.fmt(f),
        }
    }
}

/// A Sony pad's LED: the lightbar (any color), or one of the DualSense's five white player LEDs, from the left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum SonyLed {
    Lightbar,
    /// 1 ..= 5.
    Player(u8),
}

impl SonyLed {
    pub const PLAYERS: u8 = 5;
    /// The player LED a DualSense lights with this one (its firmware mirrors them, seen on a real pad 2026-11-22: 1 with
    /// 5, 2 with 4; 3 alone): its on / off is set with it. None for the lightbar and the middle one.
    pub fn mirror(self) -> Option<SonyLed> {
        match self {
            SonyLed::Player(n) if n != 3 && (1..=SonyLed::PLAYERS).contains(&n) => {
                Some(SonyLed::Player(SonyLed::PLAYERS + 1 - n))
            }
            _ => None,
        }
    }

    /// A DualSense's LEDs, in its own order: the lightbar, then the player LEDs from the left.
    pub const DUALSENSE: [SonyLed; 6] = [
        SonyLed::Lightbar,
        SonyLed::Player(1),
        SonyLed::Player(2),
        SonyLed::Player(3),
        SonyLed::Player(4),
        SonyLed::Player(5),
    ];
}

impl FromStr for SonyLed {
    type Err = String;

    /// `lightbar`, `player:1` … `player:5`.
    fn from_str(s: &str) -> Result<SonyLed, String> {
        let t = s.trim();
        if t.eq_ignore_ascii_case("lightbar") {
            return Ok(SonyLed::Lightbar);
        }
        let bad = || format!("unknown LED `{s}`: use lightbar or player:1 to player:5");
        let (kind, number) = t.split_once(':').ok_or_else(bad)?;
        if !kind.trim().eq_ignore_ascii_case("player") {
            return Err(bad());
        }
        let n: u8 = number.trim().parse().map_err(|_| bad())?;
        if !(1..=SonyLed::PLAYERS).contains(&n) {
            return Err(bad());
        }
        Ok(SonyLed::Player(n))
    }
}

impl fmt::Display for SonyLed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SonyLed::Lightbar => f.write_str("lightbar"),
            SonyLed::Player(n) => write!(f, "player:{n}"),
        }
    }
}

/// A Loupedeck Live's light: a round button, by the digit printed on it, or a touch key, the whole square behind its words, or a
/// part drawn on that key (DESIGN.md "The Screen action"). On a part, off (black) is not lit: what the key draws without it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LoupedeckLed {
    /// 0 ..= 7, left to right, as printed on them. Its button's number is the same, 8 for the 0.
    Round(u8),
    /// 9 ..= 20, its button's number: four in a row, from the top left.
    Key(u8),
    /// The number a touch key shows.
    Data(u8),
    /// A frame around a touch key.
    Ring(u8),
}

impl LoupedeckLed {
    /// The round buttons, first in [`LoupedeckLed::every`]; the touch keys follow, then their data, then their rings.
    pub const ROUNDS: usize = 8;
    pub const KEYS: usize = 12;
    pub const COUNT: usize = LoupedeckLed::ROUNDS + 3 * LoupedeckLed::KEYS;

    /// Its lights and the parts of its keys.
    pub fn every() -> impl Iterator<Item = LoupedeckLed> {
        LoupedeckLed::all()
            .chain((9..=20).map(LoupedeckLed::Data))
            .chain((9..=20).map(LoupedeckLed::Ring))
    }

    /// Its lights, those on the LED canvas: the round buttons left to right, then the touch keys by their numbers.
    pub fn all() -> impl Iterator<Item = LoupedeckLed> {
        (0..8)
            .map(LoupedeckLed::Round)
            .chain((9..=20).map(LoupedeckLed::Key))
    }

    /// The light of the Loupedeck's own button `n`: a round one, 1 to 8 (8 is the 0), or a touch key. None: a knob's push.
    pub fn of_button(n: u16) -> Option<LoupedeckLed> {
        match u8::try_from(n).ok()? {
            8 => Some(LoupedeckLed::Round(0)),
            n @ 1..8 => Some(LoupedeckLed::Round(n)),
            n @ 9..=20 => Some(LoupedeckLed::Key(n)),
            _ => None,
        }
    }

    /// The button this light is on, a key's parts too: [`LoupedeckLed::of_button`] the other way.
    pub fn button(self) -> u16 {
        match self {
            LoupedeckLed::Round(0) => 8,
            LoupedeckLed::Round(n)
            | LoupedeckLed::Key(n)
            | LoupedeckLed::Data(n)
            | LoupedeckLed::Ring(n) => u16::from(n),
        }
    }

    /// Its place in [`LoupedeckLed::every`]. None: a number it doesn't have.
    pub fn index(self) -> Option<usize> {
        let key = |n: u8, before: usize| {
            (9..=20)
                .contains(&n)
                .then(|| LoupedeckLed::ROUNDS + before * LoupedeckLed::KEYS + usize::from(n) - 9)
        };
        match self {
            LoupedeckLed::Round(n) => (n < 8).then_some(usize::from(n)),
            LoupedeckLed::Key(n) => key(n, 0),
            LoupedeckLed::Data(n) => key(n, 1),
            LoupedeckLed::Ring(n) => key(n, 2),
        }
    }
}

impl FromStr for LoupedeckLed {
    type Err = String;

    /// `round:0` … `round:7`, `key:9` … `key:20`, a key's parts `key:9:data` and `key:9:ring`. `round:8` is read as the 0, button 8: an early build saved it, and an LED
    /// unknown would make the whole file unreadable.
    fn from_str(s: &str) -> Result<LoupedeckLed, String> {
        let bad = || {
            format!(
                "unknown LED `{s}`: use round:0 to round:7 or key:9 to key:20 (a key's parts: key:9:data, key:9:ring)"
            )
        };
        let (kind, rest) = s.trim().split_once(':').ok_or_else(bad)?;
        let (number, part) = match rest.split_once(':') {
            Some((number, part)) => (number, Some(part.trim().to_ascii_lowercase())),
            None => (rest, None),
        };
        let number = number.trim().parse().map_err(|_| bad())?;
        let led = match (kind.trim().to_ascii_lowercase().as_str(), part.as_deref()) {
            ("round", None) if number == 8 => LoupedeckLed::Round(0),
            ("round", None) => LoupedeckLed::Round(number),
            ("key", None) => LoupedeckLed::Key(number),
            ("key", Some("data")) => LoupedeckLed::Data(number),
            ("key", Some("ring")) => LoupedeckLed::Ring(number),
            _ => return Err(bad()),
        };
        led.index().map(|_| led).ok_or_else(bad)
    }
}

impl fmt::Display for LoupedeckLed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoupedeckLed::Round(n) => write!(f, "round:{n}"),
            LoupedeckLed::Key(n) => write!(f, "key:{n}"),
            LoupedeckLed::Data(n) => write!(f, "key:{n}:data"),
            LoupedeckLed::Ring(n) => write!(f, "key:{n}:ring"),
        }
    }
}

/// A Virpil LED: its board and its number there, from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct VirpilLed {
    pub board: Board,
    pub number: u8,
}

impl FromStr for VirpilLed {
    type Err = String;

    /// `onboard:5`, `slave:2`, `addon:1`, `extra:3`.
    fn from_str(s: &str) -> Result<VirpilLed, String> {
        let bad = || {
            format!(
                "unknown LED `{s}`: use board:number, e.g. onboard:5 (boards: addon, onboard, slave, extra)"
            )
        };
        let (board, number) = s.trim().split_once(':').ok_or_else(bad)?;
        let board = Board::ALL
            .into_iter()
            .find(|b| b.name().eq_ignore_ascii_case(board.trim()))
            .ok_or_else(bad)?;
        let number: u8 = number.trim().parse().map_err(|_| bad())?;
        if !(1..=board.leds()).contains(&number) {
            return Err(format!(
                "LED `{s}`: the {} board has LEDs 1 to {}",
                board.name(),
                board.leds()
            ));
        }
        Ok(VirpilLed { board, number })
    }
}

impl VirpilLed {
    /// Every address a Virpil device may have (addon 4, onboard 20, slave 20, extra 10): it doesn't say which are real.
    pub fn all() -> Vec<VirpilLed> {
        Board::ALL
            .into_iter()
            .flat_map(|board| (1..=board.leds()).map(move |number| VirpilLed { board, number }))
            .collect()
    }
}

impl fmt::Display for VirpilLed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}:{}", self.board.name(), self.number)
    }
}

/// An LED of a bound device: what an LED action drives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DeviceLed {
    pub device: DeviceId,
    pub led: LedId,
}

/// What an LED shows: one color; blinking: `color` for the first half of each period, `between` for the
/// second (like a release, the user's color if set, else the LED's baseline, else off); or a
/// sequence of steps (step 4), the last one staying. The LED thread times blinks and sequences, not the
/// evaluator (G3); a new state starts from its beginning, so a press mid-sequence starts the other one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LedState {
    Solid(Color),
    Blink {
        color: Color,
        period: Period,
        /// The second half's color; None: the baseline, else off.
        between: Option<Color>,
    },
    /// Shared, not copied: the evaluator hands it over on every update.
    Sequence(Arc<LedSequence>),
}

/// A named list of LED steps, like a macro for an LED (DESIGN.md "LED sequences"): e.g. blink red 4 s, then
/// green. Every step but the last has a length; the last one stays.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedSequence {
    pub name: String,
    pub steps: Vec<LedStep>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedStep {
    /// Solid or blinking, never a sequence.
    pub show: LedState,
    /// None: the last step, which stays.
    pub length: Option<Duration>,
}

impl LedState {
    /// With its blinks' lengths filled in: what goes to the LED thread, which times them.
    pub fn timed(&self, times: &Times) -> LedState {
        match self {
            LedState::Solid(c) => LedState::Solid(*c),
            LedState::Blink {
                color,
                period,
                between,
            } => LedState::Blink {
                color: *color,
                period: period.timed(times),
                between: *between,
            },
            LedState::Sequence(s) => LedState::Sequence(Arc::new(LedSequence {
                name: s.name.clone(),
                steps: (s.steps.iter())
                    .map(|step| LedStep {
                        show: step.show.timed(times),
                        length: step.length,
                    })
                    .collect(),
            })),
        }
    }

    /// The color `since` after the state started; `fallback` is the LED's baseline, or off, for a blink's
    /// second half with no color of its own.
    pub fn color_at(&self, since: Duration, fallback: Color) -> Color {
        match self {
            LedState::Solid(c) => *c,
            LedState::Blink {
                color,
                period,
                between,
            } => {
                let period = period.now().as_nanos().max(1);
                if since.as_nanos() % period < period / 2 {
                    *color
                } else {
                    between.unwrap_or(fallback)
                }
            }
            LedState::Sequence(s) => match s.step_at(since) {
                Some((step, start)) => step.show.color_at(since - start, fallback),
                None => fallback,
            },
        }
    }

    /// Its own color `since` after it started, a blink's lit half (what it shows under another's blink): a
    /// sequence's running step, not its first (an ended red-then-green look stayed red under a
    /// blink).
    pub fn own_color_at(&self, since: Duration) -> Color {
        match self {
            LedState::Solid(c) | LedState::Blink { color: c, .. } => *c,
            LedState::Sequence(s) => s
                .step_at(since)
                .or_else(|| s.steps.last().map(|step| (step, Duration::ZERO)))
                .map_or(Color::OFF, |(step, start)| {
                    step.show.own_color_at(since.saturating_sub(start))
                }),
        }
    }

    /// When the color changes next, after `since` (None: never).
    pub fn next_change(&self, since: Duration) -> Option<Duration> {
        match self {
            LedState::Solid(_) => None,
            LedState::Blink { period, .. } => {
                let half = (period.now().as_nanos() / 2).max(1);
                let next = (since.as_nanos() / half + 1) * half;
                Some(Duration::from_nanos(next as u64))
            }
            LedState::Sequence(s) => {
                let (step, start) = s.step_at(since)?;
                let inside = step.show.next_change(since - start).map(|d| start + d);
                let end = step.length.map(|l| start + l);
                match (inside, end) {
                    (Some(a), Some(b)) => Some(a.min(b)),
                    (a, b) => a.or(b),
                }
            }
        }
    }

    /// Where it ends up: a sequence's last step, anything else itself. What an `off_sequence` shows before
    /// its button was ever on, so a start doesn't play it.
    pub fn settled(&self) -> LedState {
        match self {
            LedState::Sequence(s) => s
                .steps
                .last()
                .map_or(LedState::Solid(Color::OFF), |step| step.show.clone()),
            other => other.clone(),
        }
    }
}

impl LedSequence {
    /// The step running `since` after the start, and when it started.
    fn step_at(&self, since: Duration) -> Option<(&LedStep, Duration)> {
        let mut start = Duration::ZERO;
        for step in &self.steps {
            match step.length {
                Some(length) if since >= start + length => start += length,
                _ => return Some((step, start)),
            }
        }
        None
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    /// A key's parts have addresses of their own beside it; the canvas's lights are the 20 they were.
    #[test]
    fn a_keys_parts_have_their_addresses() {
        let all: Vec<LoupedeckLed> = LoupedeckLed::every().collect();
        assert_eq!(
            (all.len(), LoupedeckLed::all().count()),
            (LoupedeckLed::COUNT, 20)
        );
        for (i, led) in all.into_iter().enumerate() {
            assert_eq!(led.index(), Some(i), "{led}");
            assert_eq!(led.to_string().parse(), Ok(led));
            let led = LedId::Loupedeck(led);
            assert_eq!(
                LedId::parse_whole(&led.to_string()).is_err(),
                i >= 20,
                "{led}"
            );
        }
        let part = |s: &str, p| s.parse::<LedId>().unwrap().part(p).map(|l| l.to_string());
        assert_eq!(part("key:9", KeyPart::Data).as_deref(), Some("key:9:data"));
        assert_eq!(part("key:9", KeyPart::Ring).as_deref(), Some("key:9:ring"));
        assert_eq!(
            part("round:1", KeyPart::Background).as_deref(),
            Some("round:1")
        );
        assert_eq!(part("round:1", KeyPart::Data), None);
        assert_eq!(part("onboard:1", KeyPart::Ring), None);
        for bad in [
            "key:8:data",
            "key:21:ring",
            "key:9:dial",
            "key:9:",
            "round:1:data",
            "key:9:data:x",
        ] {
            assert!(bad.parse::<LedId>().is_err(), "{bad}");
        }
    }

    #[test]
    fn colors_by_name_or_hex() {
        assert_eq!("Red".parse(), Ok(Color::rgb(255, 0, 0)));
        assert_eq!("#4080ff".parse(), Ok(Color::rgb(0x40, 0x80, 0xFF)));
        assert!("pink".parse::<Color>().is_err());
        assert!("#12345".parse::<Color>().is_err());
        assert_eq!(Color::rgb(255, 0, 0).to_string(), "red");
        assert_eq!(Color::rgb(1, 2, 3).to_string(), "#010203");
    }

    #[test]
    fn colors_at_three_brightness_levels() {
        // Virpil's 4 levels per channel show each one exactly: 255, 170, 85.
        assert_eq!("medium red".parse(), Ok(Color::rgb(170, 0, 0)));
        assert_eq!("Dim White".parse(), Ok(Color::rgb(85, 85, 85)));
        assert_eq!("medium orange".parse(), Ok(Color::rgb(170, 85, 0)));
        assert_eq!(Color::rgb(170, 0, 0).to_string(), "medium red");
        assert_eq!(Color::rgb(85, 0, 85).to_string(), "dim magenta");
        assert_eq!(Color::OFF.to_string(), "off");
        for (name, c) in Color::NAMED {
            for &b in Color::brightness_levels(name) {
                let text = c.at(b).to_string();
                assert_eq!(text.parse(), Ok(c.at(b)), "{text} reads back");
            }
        }
        assert_eq!(
            Color::brightness_levels("orange").len(),
            2,
            "dim orange shows as red"
        );
        assert_eq!(Color::brightness_levels("purple").len(), 2);
        assert_eq!(Color::brightness_levels("red").len(), 3);
        assert_eq!(Color::brightness_levels("off").len(), 1);
        assert!("bright red".parse::<Color>().is_err());
    }

    #[test]
    fn leds_by_board_and_number() {
        assert_eq!(
            "onboard:5".parse(),
            Ok(LedId::Virpil(VirpilLed {
                board: Board::OnBoard,
                number: 5
            }))
        );
        assert_eq!("Slave:20".parse::<LedId>().unwrap().to_string(), "slave:20");
        assert!("addon:5".parse::<LedId>().is_err());
        assert!("onboard:0".parse::<LedId>().is_err());
        assert!("panel:1".parse::<LedId>().is_err());
        assert!("5".parse::<LedId>().is_err());
    }

    #[test]
    fn sony_leds_by_name() {
        let all: Vec<LoupedeckLed> = LoupedeckLed::all().collect();
        assert_eq!(all.len(), 20);
        for (i, led) in all.into_iter().enumerate() {
            assert_eq!(led.index(), Some(i));
            assert_eq!(led.to_string().parse(), Ok(LedId::Loupedeck(led)));
            assert_eq!(LoupedeckLed::of_button(led.button()), Some(led));
        }
        for bad in [
            "round:9", "round:-1", "round:", "round", "key:8", "key:21", "key",
        ] {
            assert!(bad.parse::<LedId>().is_err(), "{bad}");
        }
        assert_eq!("round:8".parse::<LedId>(), "round:0".parse(), "button 8");
        assert_eq!("lightbar".parse(), Ok(LedId::Sony(SonyLed::Lightbar)));
        assert_eq!(" Player:3 ".parse(), Ok(LedId::Sony(SonyLed::Player(3))));
        for s in ["lightbar", "player:1", "player:5"] {
            assert_eq!(s.parse::<LedId>().unwrap().to_string(), s);
        }
        assert!("player:0".parse::<LedId>().is_err());
        assert!("player:6".parse::<LedId>().is_err());
        assert!("player".parse::<LedId>().is_err());
        assert!("lightbar:1".parse::<LedId>().is_err());
        // Virpil's stay as they were.
        assert!(matches!("onboard:5".parse(), Ok(LedId::Virpil(_))));
        assert_eq!(SonyLed::Player(1).mirror(), Some(SonyLed::Player(5)));
        assert_eq!(SonyLed::Player(4).mirror(), Some(SonyLed::Player(2)));
        assert_eq!(SonyLed::Player(3).mirror(), None);
        assert_eq!(SonyLed::Lightbar.mirror(), None);
        assert_eq!(LedId::Sony(SonyLed::Player(1)).shows(), LedShows::OnOff);
        assert_eq!(LedId::Sony(SonyLed::Lightbar).shows(), LedShows::AnyColor);
        assert_eq!(
            "onboard:1".parse::<LedId>().unwrap().shows(),
            LedShows::AnyColor
        );
    }

    #[test]
    fn blinking() {
        let red = Color::rgb(255, 0, 0);
        let yellow = Color::rgb(255, 255, 0);
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(Duration::from_millis(500)),
            between: None,
        };
        let ms = Duration::from_millis;
        assert_eq!(blink.color_at(ms(0), Color::OFF), red);
        assert_eq!(blink.color_at(ms(249), Color::OFF), red);
        assert_eq!(blink.color_at(ms(250), Color::OFF), Color::OFF);
        assert_eq!(blink.color_at(ms(250), yellow), yellow, "the baseline");
        assert_eq!(blink.color_at(ms(500), yellow), red);
        let own = LedState::Blink {
            color: red,
            period: Period::Own(Duration::from_millis(500)),
            between: Some(Color::rgb(0, 0, 255)),
        };
        assert_eq!(
            own.color_at(ms(250), yellow),
            Color::rgb(0, 0, 255),
            "the user's own"
        );
        assert_eq!(blink.next_change(ms(0)), Some(ms(250)));
        assert_eq!(blink.next_change(ms(250)), Some(ms(500)));
        assert_eq!(LedState::Solid(red).next_change(ms(0)), None);
    }

    #[test]
    fn a_sequence_runs_its_steps_and_the_last_stays() {
        let (red, green) = (Color::rgb(255, 0, 0), Color::rgb(0, 255, 0));
        let ms = Duration::from_millis;
        // The landing gear: blink red (400 ms) for 1 s, then green.
        let gear = LedState::Sequence(Arc::new(LedSequence {
            name: "Gear down".into(),
            steps: vec![
                LedStep {
                    show: LedState::Blink {
                        color: red,
                        period: Period::Own(ms(400)),
                        between: None,
                    },
                    length: Some(ms(1000)),
                },
                LedStep {
                    show: LedState::Solid(green),
                    length: None,
                },
            ],
        }));
        assert_eq!(gear.color_at(ms(0), Color::OFF), red);
        assert_eq!(
            gear.color_at(ms(250), Color::OFF),
            Color::OFF,
            "the blink's dark half"
        );
        assert_eq!(gear.color_at(ms(999), Color::OFF), red);
        assert_eq!(gear.color_at(ms(1000), Color::OFF), green);
        assert_eq!(
            gear.color_at(ms(60_000), Color::OFF),
            green,
            "the last step stays"
        );
        assert_eq!(gear.next_change(ms(0)), Some(ms(200)));
        assert_eq!(
            gear.next_change(ms(900)),
            Some(ms(1000)),
            "the step's end comes first"
        );
        assert_eq!(gear.next_change(ms(1000)), None);
        assert_eq!(gear.settled(), LedState::Solid(green));
    }
}
