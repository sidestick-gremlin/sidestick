//! A command sent to a game through its add-on (IDEAS.md "Output to the game: the planning pass"): a button's output, its
//! press (any, short, long) turning it on and off; the command goes out on the "on" (the default), the "off" ("on
//! release") or both ("on press and release": a two-way switch's toggle). Its editor has no "How it acts"; a hand-written
//! toggle or pulse still plays as a vJoy button's. A command is an **event, not a level**: two actions sending one
//! command send twice, never merged as vJoy's buttons are (the review's point 2).
//!
//! This first step: one-shot commands from a button action. Held commands (holdable, "while held"), values, steps,
//! axes and commands in macros and cycles come next (the build order in the PR).

use super::value::{Amount, HoldAt, StepAct};

/// What a button sends: the add-on (its signature, as a game input names it: `game = "msfs"`) and the command, by
/// its key in the add-on's list (`[[command]]` in its `addon.toml`), or **typed**: by the game's own name, one of the
/// user's names that sends (`sends = "event"`, [`super::typed::TypedKind::Command(crate::game::addon::Mark::OneShot)`]; `to = { game = "msfs", name =
/// "GEAR_TOGGLE" }`), its wire key SideStick's (`command-3`, the link's).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameCommand {
    pub game: String,
    pub name: String,
    pub typed: bool,
}

impl GameCommand {
    /// A command of the user's, by the game's own name (tidied as a typed name is; what the wire carries, at most
    /// [`super::typed::MAX_NAME`]).
    pub fn typed(game: &str, name: &str) -> Result<Self, String> {
        super::link::key(game)
            .map_err(|_| format!("game \"{game}\": a key is 1 to 64 of a-z 0-9 _ - ."))?;
        let def = super::typed::TypedName::new(
            name,
            None,
            super::typed::TypedKind::Command(super::addon::Mark::OneShot),
        );
        if let Some(p) = def.problems().first() {
            return Err(format!("command \"{name}\": {p:?}"));
        }
        Ok(Self {
            game: game.into(),
            name: def.name,
            typed: true,
        })
    }

    /// A listed command's line on the add-on's stdin ([`super::link`]'s wire). A typed one goes under the key its link
    /// gave it ([`super::link::GameLink::command_key`]).
    pub fn send_line(&self) -> String {
        format!("send {}", self.name)
    }

    /// Its key on the wire: its own, or the one its link gave a typed one (None: not mapped there).
    fn wire_key(&self, link: &super::link::GameLink) -> Option<(String, bool)> {
        if self.typed {
            link.command_key(&self.name)
                .map(|(k, unknown)| (k.to_string(), unknown))
        } else {
            Some((
                self.name.clone(),
                link.unknown_commands().contains(&self.name),
            ))
        }
    }

    /// Both a key (1 to 64 of `a-z 0-9 _ - .`), as the wire takes them.
    pub fn new(game: &str, name: &str) -> Result<Self, String> {
        for (what, word) in [("game", game), ("command", name)] {
            super::link::key(word)
                .map_err(|_| format!("{what} \"{word}\": a key is 1 to 64 of a-z 0-9 _ - ."))?;
        }
        Ok(Self {
            game: game.into(),
            name: name.into(),
            typed: false,
        })
    }
}

/// A game's axis an axis action drives (output to the game, its axes): the add-on (its signature) and the axis, by its
/// key in the add-on's list (`[[axis]]` in its `addon.toml`). Its value goes out as a level, -1 to 1, the add-on owning
/// its game's range and direction (`axis <key> <value>`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameAxis {
    pub game: String,
    pub name: String,
}

impl GameAxis {
    /// Both a key (1 to 64 of `a-z 0-9 _ - .`), as the wire takes them.
    pub fn new(game: &str, name: &str) -> Result<Self, String> {
        for (what, word) in [("game", game), ("axis", name)] {
            super::link::key(word)
                .map_err(|_| format!("{what} \"{word}\": a key is 1 to 64 of a-z 0-9 _ - ."))?;
        }
        Ok(Self {
            game: game.into(),
            name: name.into(),
        })
    }

    /// As a profile names it: the add-on's key (`throttle`), or the game's own name of a value (`FLAPS_SET`, format 10).
    /// [`super::GameInputs::one_axis`] makes them one.
    pub fn named(game: &str, name: &str) -> Result<Self, String> {
        if super::link::key(name).is_ok() {
            return Self::new(game, name);
        }
        let event = GameCommand::typed(game, name)?;
        Ok(Self {
            game: event.game,
            name: event.name,
        })
    }

    /// Its line on the add-on's stdin: the value to 5 decimals (MSFS's finest step is 1/16384), -0 written 0.
    pub fn axis_line(&self, value: f64) -> String {
        // NaN (never from the engine) is the middle.
        let v = if value.is_nan() {
            0.0
        } else {
            value.clamp(-1.0, 1.0)
        };
        let v = if v.abs() < 0.000_005 { 0.0 } else { v };
        format!("axis {} {v:.5}", self.name)
    }
}

/// When a button sends its command (on by default).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SendOn {
    /// When the output turns on: a press, a toggle turned on, a pulse's start.
    #[default]
    On,
    /// When it turns on and when it turns off (`send = "on-and-off"`).
    OnAndOff,
    /// When it turns off only (`send = "on-release"`, replacing "How it acts" for a command).
    OnRelease,
}

impl SendOn {
    /// Its word in a profile (`send = "on-and-off"`); the default isn't written.
    pub fn word(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::OnAndOff => "on-and-off",
            Self::OnRelease => "on-release",
        }
    }

    pub fn parse(word: &str) -> Option<Self> {
        match word {
            "on" => Some(Self::On),
            "on-and-off" => Some(Self::OnAndOff),
            "on-release" => Some(Self::OnRelease),
            _ => None,
        }
    }
}

/// One command going out at a step: its place in the profile's commands ([`crate::eval::Evaluator::commands`],
/// worked out at load: no name copied on a step), and whether the output turned on (else off, "on and off" only).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameSend {
    pub command: u32,
    pub on: bool,
    /// What a value does (its number fitted to its range); a plain command: sent.
    pub act: StepAct,
}

/// A held command's line: from the press to the release ([`held_verdict`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeldLine {
    /// With a value's number ("Hold at"): said again with another one, the number changes, never let go between.
    Start(Option<HoldAt>),
    Stop,
}

/// Why a command didn't go out (output to the game): dropped and counted, never queued.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dropped {
    /// No add-on of that game on this PC (or none at all).
    NoAddon,
    /// Its add-on doesn't list it (an older one would ignore the line).
    NotListed,
    /// Its game said it doesn't know it (`unknown <key>`, at connect).
    Unknown,
    /// A value with no number: never sent (it would be 0), or a number to a command that takes none.
    NoNumber,
    /// A held command (holdable, "while held") sent as a one-shot, its mark not read yet: a start with no stop (K11).
    Held,
    /// The add-on can't take it now: gone, silent or closed ([`super::link::GameLink::takes_commands`]). Quiet takes it
    /// (K12).
    NotConnected,
}

impl Dropped {
    /// For the session log.
    pub fn why(self) -> &'static str {
        match self {
            Self::NoAddon => "no such add-on here",
            Self::NotListed => "not in its list",
            Self::Unknown => "its game doesn't know it",
            Self::NoNumber => "it takes a number and has none, or the other way round",
            Self::Held => "it's held while pressed, its list not read yet",
            Self::NotConnected => "not connected",
        }
    }
}

/// Whether `command` goes out now through this add-on (None: no add-on of its game here): its line for the add-on's
/// stdin, or why not. A typed one goes under the key its link gave it (`send typed-4`): not mapped there (the add-on
/// takes no commands of the user's, or this PC doesn't have the name), it's "not in its list".
pub fn verdict(
    addon: Option<(&super::addon::AddonFile, &super::link::GameLink)>,
    command: &GameCommand,
    act: StepAct,
    now: std::time::Duration,
) -> Result<String, Dropped> {
    let Some((file, link)) = addon else {
        return Err(Dropped::NoAddon);
    };
    let value = value_of(file, link, command);
    let line = if value.is_some() != (act != StepAct::Send) {
        return Err(Dropped::NoNumber);
    } else if let Some(OnWire { key, unknown, .. }) = value {
        // Only a format 10 add-on lists one: an older one is never told a `put` or a `step`.
        if unknown {
            return Err(Dropped::Unknown);
        }
        match act {
            StepAct::Step { by, wrap: false } => format!("step {key} {by}"),
            StepAct::Step { by, wrap: true } => format!("step {key} {by} wrap"),
            StepAct::Set(to) => format!("put {key} {to}"),
            StepAct::Send => return Err(Dropped::NoNumber),
        }
    } else if command.typed {
        match link.command_key(&command.name) {
            None => return Err(Dropped::NotListed),
            Some((_, true)) => return Err(Dropped::Unknown),
            Some((key, false)) => format!("send {key}"),
        }
    } else if let listed = file.commands.iter().find(|c| c.key == command.name)
        && listed.is_none_or(|c| c.mark.is_held())
    {
        return Err(listed.map_or(Dropped::NotListed, |_| Dropped::Held));
    } else if link.unknown_commands().contains(&command.name) {
        return Err(Dropped::Unknown);
    } else {
        command.send_line()
    };
    match link.takes_commands(now) {
        true => Ok(line),
        false => Err(Dropped::NotConnected),
    }
}

/// A value as its add-on knows it.
struct OnWire<'a> {
    key: &'a str,
    /// Its game said it doesn't know it.
    unknown: bool,
    /// One of the user's: told where to let go as it's held.
    own: bool,
}

/// The value `command` is: one of the user's named to the link (the engine says one by its name only while its numbers are
/// raw: [`super::GameInputs::one_control`]), else the add-on's own, by its key or its event (a twin's).
fn value_of<'a>(
    file: &'a super::addon::AddonFile,
    link: &'a super::link::GameLink,
    command: &GameCommand,
) -> Option<OnWire<'a>> {
    if let Some((key, unknown)) = link.own_key(&command.name).filter(|_| command.typed) {
        return Some(OnWire {
            key,
            unknown,
            own: true,
        });
    }
    (file.value_commands.iter())
        .find(|v| match command.typed {
            true => v.is_named(&command.name),
            false => v.key == command.name,
        })
        .map(|v| OnWire {
            key: &v.key,
            unknown: link.unknown_commands().contains(&v.key),
            own: false,
        })
}

/// A held command's `start` or `stop` (IDEAS.md "Held commands"; the output review's point 7): its line for the add-on's stdin, or
/// why not. A start goes as a one-shot does ([`verdict`]); **a stop goes whenever the add-on's process reads its stdin**,
/// lost or closed ([`super::link::GameLink::takes_a_stop`]): never dropped for being lost.
pub fn held_verdict(
    addon: Option<(&super::addon::AddonFile, &super::link::GameLink)>,
    command: &GameCommand,
    line: HeldLine,
    now: std::time::Duration,
) -> Result<String, Dropped> {
    let Some((file, link)) = addon else {
        return Err(Dropped::NoAddon);
    };
    let value = value_of(file, link, command);
    let own = value.as_ref().is_some_and(|v| v.own);
    if let HeldLine::Start(at) = line
        && at.is_some() != value.is_some()
    {
        return Err(Dropped::NoNumber);
    }
    let (key, unknown) = match value {
        Some(v) => (v.key.to_string(), v.unknown),
        None if !command.typed && !file.commands.iter().any(|c| c.key == command.name) => {
            return Err(Dropped::NotListed);
        }
        None => command.wire_key(link).ok_or(Dropped::NotListed)?,
    };
    if unknown {
        return Err(Dropped::Unknown);
    }
    let (takes, line) = match line {
        HeldLine::Start(None) => (link.takes_commands(now), format!("start {key}")),
        // Where it lets go told with the hold: SideStick gone, the add-on already knows it (K11).
        HeldLine::Start(Some(HoldAt { at, then })) if own => (
            link.takes_commands(now),
            format!("start {key} {at} {}", then.unwrap_or(Amount::ZERO)),
        ),
        HeldLine::Start(Some(HoldAt { at, .. })) => {
            (link.takes_commands(now), format!("start {key} {at}"))
        }
        HeldLine::Stop => (link.takes_a_stop(), format!("stop {key}")),
    };
    match takes {
        true => Ok(line),
        false => Err(Dropped::NotConnected),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_is_two_keys() {
        assert!(GameCommand::new("msfs", "gear_toggle").is_ok());
        assert!(
            GameCommand::new("msfs", "GEAR_TOGGLE").is_err(),
            "a key is lower case"
        );
        assert!(GameCommand::new("", "gear").is_err());
        assert!(GameCommand::new("msfs", "gear toggle").is_err());
    }

    /// An axis line: 5 decimals, clamped, -0 and NaN the middle.
    #[test]
    fn an_axis_line() {
        let a = GameAxis::new("msfs", "throttle").unwrap();
        assert_eq!(a.axis_line(0.5), "axis throttle 0.50000");
        assert_eq!(a.axis_line(-1.5), "axis throttle -1.00000");
        assert_eq!(a.axis_line(-0.0), "axis throttle 0.00000");
        assert_eq!(a.axis_line(-0.000_001), "axis throttle 0.00000");
        assert_eq!(a.axis_line(f64::NAN), "axis throttle 0.00000");
        assert!(GameAxis::new("msfs", "Throttle").is_err());
    }

    /// Each outcome: sent, not in its list, unknown, not connected (silent, closed), and quiet still sent (K12).
    #[test]
    fn the_verdict() {
        use super::super::addon::AddonFile;
        use super::super::link::GameLink;
        use std::time::Duration;
        let ms = Duration::from_millis;
        let file = AddonFile::parse(
            "format = 5\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\n\
             [[command]]\nkey = \"lights\"\nname = \"Lights\"\n\n[[command]]\nkey = \"missing\"\nname = \"Missing\"\n",
        )
        .unwrap();
        let mut link = GameLink::default();
        for line in ["hello 1 fake", "unknown missing", "beat"] {
            link.line(line, ms(0)).unwrap();
        }
        let c = |n: &str| GameCommand::new("fake", n).unwrap();
        assert_eq!(
            verdict(Some((&file, &link)), &c("lights"), StepAct::Send, ms(10)),
            Ok("send lights".into())
        );
        assert_eq!(
            verdict(None, &c("lights"), StepAct::Send, ms(10)),
            Err(Dropped::NoAddon)
        );
        assert_eq!(
            verdict(Some((&file, &link)), &c("nope"), StepAct::Send, ms(10)),
            Err(Dropped::NotListed)
        );
        assert_eq!(
            verdict(Some((&file, &link)), &c("missing"), StepAct::Send, ms(10)),
            Err(Dropped::Unknown)
        );
        let silent = ms(10) + super::super::link::LOST;
        assert_eq!(
            verdict(Some((&file, &link)), &c("lights"), StepAct::Send, silent),
            Err(Dropped::NotConnected)
        );
        link.line("quiet paused", ms(20)).unwrap();
        assert_eq!(
            verdict(Some((&file, &link)), &c("lights"), StepAct::Send, ms(30)),
            Ok("send lights".into()),
            "quiet takes it (K12)"
        );
        link.line("closed", ms(40)).unwrap();
        assert_eq!(
            verdict(Some((&file, &link)), &c("lights"), StepAct::Send, ms(50)),
            Err(Dropped::NotConnected)
        );
    }

    /// Held commands (format 8): `start` as a one-shot goes, `stop` whenever the add-on reads its stdin (lost or closed:
    /// never dropped for that); a typed one under its key, its mark told after its map (`mark typed-1 while-held`) and
    /// again when it changes. A held mark in a list before format 8 is refused.
    #[test]
    fn held_commands_start_and_stop() {
        use super::super::addon::{AddonFile, Mark};
        use super::super::link::GameLink;
        use super::super::typed::{TypedKind, TypedName};
        use std::time::Duration;
        let ms = Duration::from_millis;
        let text = |format: u32| {
            format!(
                "format = {format}\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\
                 typed_names = true\ntyped_commands = true\n\n[[command]]\nkey = \"boost\"\nname = \"Boost\"\nmark = \"holdable\"\n"
            )
        };
        assert!(
            AddonFile::parse(&text(7)).is_err(),
            "a held mark needs format 8"
        );
        let file = AddonFile::parse(&text(8)).unwrap();
        let mut link = GameLink::default();
        for line in ["hello 1 fake", "beat"] {
            link.line(line, ms(0)).unwrap();
        }
        let boost = GameCommand::new("fake", "boost").unwrap();
        assert_eq!(
            held_verdict(Some((&file, &link)), &boost, HeldLine::Start(None), ms(10)),
            Ok("start boost".into())
        );
        assert_eq!(
            verdict(Some((&file, &link)), &boost, StepAct::Send, ms(10)),
            Err(Dropped::Held),
            "never as a one-shot: a start with no stop"
        );
        let lost = ms(10) + super::super::link::LOST;
        assert_eq!(
            held_verdict(Some((&file, &link)), &boost, HeldLine::Start(None), lost),
            Err(Dropped::NotConnected),
            "a start to a lost add-on is dropped"
        );
        assert_eq!(
            held_verdict(Some((&file, &link)), &boost, HeldLine::Stop, lost),
            Ok("stop boost".into()),
            "a stop always goes in"
        );
        // A typed one: its mark after its map, then again when it changes.
        let trim = |mark| TypedName::new("ELEV_TRIM_UP", None, TypedKind::Command(mark));
        let lines = link.sync_commands(&[trim(Mark::WhileHeld)]);
        assert_eq!(
            lines,
            ["map typed-1 ELEV_TRIM_UP", "mark typed-1 while-held"]
        );
        assert_eq!(
            link.sync_commands(&[trim(Mark::OneShot)]),
            ["mark typed-1 one-shot"]
        );
        assert!(link.sync_commands(&[trim(Mark::OneShot)]).is_empty());
        let typed = GameCommand::typed("fake", "ELEV_TRIM_UP").unwrap();
        assert_eq!(
            held_verdict(Some((&file, &link)), &typed, HeldLine::Stop, lost),
            Ok("stop typed-1".into())
        );
    }

    /// A command of the user's goes under the key its link gave it; one this PC lacks is "not in its list", one its game
    /// refused "unknown"; a listed key of the same spelling is never taken for it.
    #[test]
    fn a_typed_command() {
        use super::super::addon::AddonFile;
        use super::super::link::GameLink;
        use super::super::typed::{TypedKind, TypedName};
        use std::time::Duration;
        let ms = Duration::from_millis;
        let file = AddonFile::parse(
            "format = 7\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\
             typed_names = true\ntyped_commands = true\n",
        )
        .unwrap();
        let mut link = GameLink::default();
        let names = [
            TypedName::new("L:LEVER", None, TypedKind::Plain),
            TypedName::new(
                "GEAR_TOGGLE",
                Some("bool"),
                TypedKind::Command(crate::game::addon::Mark::OneShot),
            ),
            TypedName::new(
                "NOPE_EVENT",
                None,
                TypedKind::Command(crate::game::addon::Mark::OneShot),
            ),
        ];
        assert_eq!(
            link.sync(&names),
            ["watch typed-1 L:LEVER|"],
            "the readings only"
        );
        assert_eq!(
            link.sync_commands(&names),
            ["map typed-2 GEAR_TOGGLE", "map typed-3 NOPE_EVENT"],
            "the commands only, with no unit"
        );
        for line in ["hello 1 fake", "unknown typed-3", "beat"] {
            link.line(line, ms(0)).unwrap();
        }
        let t = |n: &str| GameCommand::typed("fake", n).unwrap();
        assert_eq!(
            verdict(
                Some((&file, &link)),
                &t(" GEAR_TOGGLE "),
                StepAct::Send,
                ms(10)
            ),
            Ok("send typed-2".into())
        );
        assert_eq!(
            verdict(
                Some((&file, &link)),
                &t("NOPE_EVENT"),
                StepAct::Send,
                ms(10)
            ),
            Err(Dropped::Unknown)
        );
        assert_eq!(
            verdict(Some((&file, &link)), &t("FLAPS_UP"), StepAct::Send, ms(10)),
            Err(Dropped::NotListed)
        );
        // A read name isn't a command.
        assert_eq!(
            verdict(Some((&file, &link)), &t("L:LEVER"), StepAct::Send, ms(10)),
            Err(Dropped::NotListed)
        );
        assert_eq!(link.unknown(), ["NOPE_EVENT"]);
        // In other capitals, the same one (the game's own rule).
        assert_eq!(
            verdict(
                Some((&file, &link)),
                &t("gear_toggle"),
                StepAct::Send,
                ms(10)
            ),
            Ok("send typed-2".into())
        );
        // Another profile's: only added to, never forgotten (a `stop` still finds its key).
        let flaps = TypedName::new(
            "FLAPS_UP",
            None,
            TypedKind::Command(crate::game::addon::Mark::WhileHeld),
        );
        assert_eq!(
            link.sync_commands(std::slice::from_ref(&flaps)),
            ["map typed-4 FLAPS_UP", "mark typed-4 while-held"]
        );
        assert_eq!(link.sync(&[]), ["forget typed-1"], "a reading is");
        assert_eq!(
            held_verdict(
                Some((&file, &link)),
                &t("GEAR_TOGGLE"),
                HeldLine::Stop,
                ms(10)
            ),
            Ok("stop typed-2".into())
        );
        assert_eq!(link.watch_lines().len(), 4, "a new run is told them all");
        assert!(GameCommand::typed("fake", "A|B").is_err());
        assert!(GameCommand::typed("fake", "  ").is_err());
    }

    /// One of the user's goes under its link's key, before one of the add-on's of the same name; its hold says where it lets go.
    #[test]
    fn an_own_value_goes_under_its_links_key() {
        use super::super::addon::AddonFile;
        use super::super::link::GameLink;
        use super::super::own::{UsedFor, UserValue};
        use std::time::Duration;
        let file = AddonFile::parse(
            "format = 11\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\n[typed_values]\n\n\
             [[value_command]]\nkey = \"cowl\"\nevent = \"COWL_SET\"\nunit = \"%\"\nrange = [0, 100]\n",
        )
        .unwrap();
        let mut link = GameLink::default();
        for line in ["hello 1 fake", "beat"] {
            link.line(line, Duration::ZERO).unwrap();
        }
        let now = Duration::from_millis(10);
        let a = |v: f64| Amount::new(v).unwrap();
        let cowl = GameCommand::typed("fake", "COWL_SET").unwrap();
        let put = StepAct::Set(a(8192.0));
        let hold = HeldLine::Start(Some(HoldAt {
            at: a(1.0),
            then: Some(a(0.0)),
        }));
        assert_eq!(
            verdict(Some((&file, &link)), &cowl, put, now),
            Ok("put cowl 8192".into())
        );
        link.sync_own(&[UserValue {
            used_for: Some(UsedFor::Button),
            ..UserValue::new("COWL_SET")
        }]);
        let addon = Some((&file, &link));
        assert_eq!(
            verdict(addon, &cowl, put, now),
            Ok("put typed-1 8192".into())
        );
        assert_eq!(
            held_verdict(addon, &cowl, hold, now),
            Ok("start typed-1 1 0".into())
        );
        assert_eq!(
            held_verdict(addon, &cowl, HeldLine::Stop, now),
            Ok("stop typed-1".into())
        );
        assert_eq!(
            verdict(addon, &cowl, StepAct::Send, now),
            Err(Dropped::NoNumber)
        );
        let ours = GameCommand::new("fake", "cowl").unwrap();
        assert_eq!(verdict(addon, &ours, put, now), Ok("put cowl 8192".into()));
        link.line("unknown typed-1", now).unwrap();
        assert_eq!(
            verdict(Some((&file, &link)), &cowl, put, now),
            Err(Dropped::Unknown)
        );
    }

    #[test]
    fn its_words() {
        for s in [SendOn::On, SendOn::OnAndOff, SendOn::OnRelease] {
            assert_eq!(SendOn::parse(s.word()), Some(s));
        }
        assert_eq!(SendOn::parse("both"), None);
    }

    /// A value's lines (format 10): `put`, `start` with a number, `step`; never a `send`, nor a number to a plain command,
    /// nor any of them to an add-on that doesn't list it.
    #[test]
    fn a_value_goes_out_with_its_number_only() {
        use super::super::addon::AddonFile;
        use super::super::link::GameLink;
        use std::time::Duration;
        let head = "signature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\n[[command]]\nkey = \"gear\"\nname = \"Gear\"\n";
        let file = AddonFile::parse(&format!(
            "format = 10\n{head}\n[[value_command]]\nkey = \"flaps_set\"\nevent = \"FLAPS_SET\"\nunit = \"%\"\nrange = [0, 100]\nsame = [\"AXIS_FLAPS_SET\"]\n"
        ))
        .unwrap();
        let old = AddonFile::parse(&format!("format = 9\n{head}")).unwrap();
        let mut link = GameLink::default();
        for line in ["hello 1 fake", "beat"] {
            link.line(line, Duration::ZERO).unwrap();
        }
        let now = Duration::from_millis(10);
        let a = |v: f64| Amount::new(v).unwrap();
        let flaps = GameCommand::new("fake", "flaps_set").unwrap();
        let gear = GameCommand::new("fake", "gear").unwrap();
        let say = |c: &GameCommand, act| verdict(Some((&file, &link)), c, act, now);
        let hold = |c: &GameCommand, l| held_verdict(Some((&file, &link)), c, l, now);
        assert_eq!(
            say(&flaps, StepAct::Set(a(33.5))),
            Ok("put flaps_set 33.5".into())
        );
        let step = |by, wrap| StepAct::Step { by: a(by), wrap };
        assert_eq!(
            say(&flaps, step(-5.0, false)),
            Ok("step flaps_set -5".into())
        );
        assert_eq!(
            say(&flaps, step(5.0, true)),
            Ok("step flaps_set 5 wrap".into())
        );
        assert_eq!(
            hold(&flaps, HeldLine::Start(Some(a(60.0).into()))),
            Ok("start flaps_set 60".into())
        );
        assert_eq!(hold(&flaps, HeldLine::Stop), Ok("stop flaps_set".into()));
        // By its event or a twin's too, never as a plain command of the user's.
        for name in ["FLAPS_SET", "axis_flaps_set"] {
            let c = GameCommand::typed("fake", name).unwrap();
            assert_eq!(say(&c, StepAct::Send), Err(Dropped::NoNumber), "{name}");
            assert_eq!(say(&c, StepAct::Set(a(1.0))), Ok("put flaps_set 1".into()));
        }
        assert_eq!(say(&flaps, StepAct::Send), Err(Dropped::NoNumber));
        assert_eq!(hold(&flaps, HeldLine::Start(None)), Err(Dropped::NoNumber));
        assert_eq!(say(&gear, StepAct::Set(a(1.0))), Err(Dropped::NoNumber));
        assert_eq!(
            hold(&gear, HeldLine::Start(Some(a(1.0).into()))),
            Err(Dropped::NoNumber)
        );
        let older = Some((&old, &link));
        assert!(verdict(older, &flaps, StepAct::Set(a(1.0)), now).is_err());
        assert!(held_verdict(older, &flaps, HeldLine::Start(Some(a(1.0).into())), now).is_err());
    }
}
