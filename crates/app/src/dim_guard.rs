//! A crash with a Loupedeck dimmed (DESIGN.md "Brightness"): the device keeps its level when a program lets go of it, so it
//! would stay dim with nothing to raise it. `run`'s notifier hands back the devices whose lights it set, On only. This guard
//! covers the rest: while a Loupedeck is held below full, On or Off, a helper process (`sidestick notifier`, told the
//! device) waits on a pipe. The pipe closed without a goodbye, the app died: the helper puts the screen back to full.
//!
//! Looked at by the device map's thread, never the engine's. At full, or with no Loupedeck: no helper.

use std::collections::BTreeSet;
use std::io::Write;
use std::process::Child;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sidestick_core::brightness::Level;
use sidestick_input::loupedeck::hub;

use crate::notify::{Message, spawn_notifier};

const LOOK_EVERY: Duration = Duration::from_millis(250);
/// The helper goes this long after nothing is dim: a slider played with at the top doesn't start one each time.
const LINGER: Duration = Duration::from_secs(10);
/// A helper that didn't start, or died: tried again this long after.
const AGAIN: Duration = Duration::from_secs(10);

/// What to do about the helper now.
#[derive(Debug, PartialEq, Eq)]
enum Do {
    Nothing,
    /// Tell it these devices, started first if there's none.
    Tell(Vec<String>),
    /// Its goodbye.
    End,
}

/// The rule, apart from the process it drives.
#[derive(Debug, Default)]
struct Rule {
    /// The devices the helper was told.
    told: BTreeSet<String>,
    /// Since when nothing is dim.
    clear: Option<Instant>,
    /// Not before (a helper that failed).
    not_before: Option<Instant>,
}

impl Rule {
    fn look(&mut self, level: Level, connected: Vec<String>, now: Instant) -> Do {
        if level == Level::FULL || connected.is_empty() {
            if self.told.is_empty() {
                return Do::Nothing;
            }
            let since = *self.clear.get_or_insert(now);
            if now.saturating_duration_since(since) < LINGER {
                return Do::Nothing;
            }
            *self = Self::default();
            return Do::End;
        }
        self.clear = None;
        if self.not_before.is_some_and(|t| now < t) {
            return Do::Nothing;
        }
        let new: Vec<String> = (connected.into_iter())
            .filter(|d| !self.told.contains(d))
            .collect();
        if new.is_empty() {
            return Do::Nothing;
        }
        self.told.extend(new.iter().cloned());
        Do::Tell(new)
    }

    /// The helper didn't start or is gone: everything told again, a while later.
    fn failed(&mut self, now: Instant) {
        *self = Self {
            not_before: Some(now + AGAIN),
            ..Self::default()
        };
    }
}

#[derive(Debug, Default)]
struct Guard {
    rule: Rule,
    helper: Option<Child>,
    looked: Option<Instant>,
}

static GUARD: Mutex<Option<Guard>> = Mutex::new(None);

/// The device map's thread, at each turn.
pub fn look() {
    let mut guard = GUARD.lock().unwrap_or_else(PoisonError::into_inner);
    let g = guard.get_or_insert_default();
    let now = Instant::now();
    if g.looked
        .is_some_and(|t| now.saturating_duration_since(t) < LOOK_EVERY)
    {
        return;
    }
    g.looked = Some(now);
    // Killed from outside: another one.
    if (g.helper.as_mut()).is_some_and(|h| !matches!(h.try_wait(), Ok(None))) {
        g.helper = None;
        g.rule.failed(now);
    }
    match g.rule.look(crate::brightness::get(), hub::connected(), now) {
        Do::Nothing => {}
        Do::Tell(devices) => {
            if g.helper.is_none() {
                g.helper = spawn_notifier();
            }
            let told = devices
                .into_iter()
                .all(|d| say(&mut g.helper, &Message::Dim(d)));
            if !told {
                crate::session_log::quiet("brightness: no helper for a crash, tried again soon");
                g.helper = None;
                g.rule.failed(now);
            }
        }
        Do::End => goodbye(g),
    }
}

/// The app ends, its Loupedecks let go at full already: the helper has nothing to do.
pub fn end() {
    if let Some(mut g) = (GUARD.lock().unwrap_or_else(PoisonError::into_inner)).take() {
        goodbye(&mut g);
    }
}

fn goodbye(g: &mut Guard) {
    say(&mut g.helper, &Message::Bye);
    g.helper = None;
}

fn say(helper: &mut Option<Child>, message: &Message) -> bool {
    (helper.as_mut().and_then(|h| h.stdin.as_mut()))
        .is_some_and(|pipe| writeln!(pipe, "{}", message.line()).is_ok() && pipe.flush().is_ok())
}

/// In the helper, once the app died: each device's screen back to full. Its port may be held a moment longer than the pipe;
/// still held after that, another SideStick has it and sends its own level.
pub fn hand_back(devices: &[String]) {
    for d in devices {
        for _ in 0..20 {
            if hub::hand_back(d) {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn deck(names: &[&str]) -> Vec<String> {
        names.iter().map(|n| n.to_string()).collect()
    }

    #[test]
    fn a_helper_stands_by_only_while_a_loupedeck_is_dim() {
        let mut r = Rule::default();
        let t = Instant::now();
        let s = Duration::from_secs;
        let two = Level::from(2);
        assert_eq!(r.look(Level::FULL, deck(&["a"]), t), Do::Nothing, "full");
        assert_eq!(r.look(two, deck(&[]), t), Do::Nothing, "none there");
        assert_eq!(r.look(two, deck(&["a"]), t), Do::Tell(deck(&["a"])));
        assert_eq!(r.look(two, deck(&["a"]), t), Do::Nothing, "told once");
        assert_eq!(
            r.look(two, deck(&["a", "b"]), t),
            Do::Tell(deck(&["b"])),
            "a second one"
        );
        // Full, then dim again soon: the same helper.
        assert_eq!(
            r.look(Level::FULL, deck(&["a", "b"]), t + s(1)),
            Do::Nothing
        );
        assert_eq!(r.look(two, deck(&["a", "b"]), t + s(5)), Do::Nothing);
        assert_eq!(
            r.look(Level::FULL, deck(&["a", "b"]), t + s(6)),
            Do::Nothing
        );
        assert_eq!(
            r.look(Level::FULL, deck(&["a", "b"]), t + s(15)),
            Do::Nothing
        );
        assert_eq!(r.look(Level::FULL, deck(&["a", "b"]), t + s(16)), Do::End);
        assert_eq!(
            r.look(Level::FULL, deck(&["a", "b"]), t + s(17)),
            Do::Nothing
        );
        assert_eq!(r.look(two, deck(&["a"]), t + s(18)), Do::Tell(deck(&["a"])));
    }

    #[test]
    fn a_helper_that_failed_is_tried_again_later() {
        let mut r = Rule::default();
        let t = Instant::now();
        let two = Level::from(2);
        assert_eq!(r.look(two, deck(&["a"]), t), Do::Tell(deck(&["a"])));
        r.failed(t);
        assert_eq!(r.look(two, deck(&["a"]), t + AGAIN / 2), Do::Nothing);
        assert_eq!(r.look(two, deck(&["a"]), t + AGAIN), Do::Tell(deck(&["a"])));
    }
}
