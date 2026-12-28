//! When each touch key is drawn again (DESIGN.md "The Screen action"): what it's told to show, its colors swapped under a finger and
//! on a blink's second half. Pure: the pictures are [`super::draw`]'s, the port the hub's.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use sidestick_core::led::Color;
use sidestick_core::screen::{Face, ScreenId, ScreenShow};

use super::pad::{KEYS, key_number};

/// A key's words or its number change this often at most: 20 times a second (10 are a bit few). A finger's swap and a
/// blink's don't wait.
pub const REDRAW: Duration = Duration::from_millis(50);

const WHITE: Color = Color::rgb(255, 255, 255);

/// What the engine asks of a device's screens, until it asks for something else. Nothing: every key its number, each strip its bar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Panel {
    /// The ones that show something of the user's.
    pub screens: BTreeMap<ScreenId, ScreenShow>,
    /// A short hum under the finger as a key is pressed.
    pub buzz: bool,
}

/// What a key or a strip's part shows.
#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub face: Face,
    pub color: Color,
    pub background: Color,
}

impl Look {
    /// `swapped`: its text in the background's color, on the text's.
    pub fn of(show: &ScreenShow, swapped: bool) -> Self {
        let (color, background) = match swapped {
            true => (show.background, show.color),
            false => (show.color, show.background),
        };
        Self {
            face: show.face.clone(),
            color,
            background,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Key {
    /// What it was last told, and whether its colors were swapped. None: never drawn since the connection.
    drawn: Option<(Option<ScreenShow>, bool)>,
    at: Duration,
}

/// The keys of one connection.
#[derive(Debug, Default)]
pub struct Keys {
    keys: [Key; KEYS],
    /// The fingers seen last, to tell a press.
    down: [bool; KEYS],
}

impl Keys {
    /// The next key to draw and what it shows, if one is due: the longest waiting first, a swap before the rest. One at a time,
    /// so a touch never waits for twelve.
    pub fn next(
        &mut self,
        panel: &Panel,
        down: [bool; KEYS],
        now: Duration,
    ) -> Option<(usize, Look)> {
        let due = (0..KEYS)
            .filter_map(|k| Some((self.due(k, panel, down[k], now)?, k)))
            .filter(|((at, _), _)| *at <= now)
            // Its swap alone changes: at once.
            .min_by_key(|((_, swap), k)| (!swap, self.keys[*k].at, *k));
        let (_, k) = due?;
        let show = show(panel, k);
        let swapped = down[k] || blinked(show, now);
        self.keys[k] = Key {
            drawn: Some((show.cloned(), swapped)),
            at: now,
        };
        let number = || ScreenShow {
            face: Face::Text(Arc::from(key_number(k).to_string())),
            color: WHITE,
            background: Color::OFF,
            blink: None,
            stays: None,
        };
        let look = match show {
            Some(s) => Look::of(s, swapped),
            None => Look::of(&number(), swapped),
        };
        Some((k, look))
    }

    /// When [`Self::next`] has a key to draw, if nothing changes before; a blink's half included.
    pub fn wake(&self, panel: &Panel, down: [bool; KEYS], now: Duration) -> Option<Duration> {
        let due = (0..KEYS).filter_map(|k| self.due(k, panel, down[k], now).map(|d| d.0));
        let blinks = (0..KEYS)
            .filter_map(|k| show(panel, k)?.blink)
            .map(|b| half_after(b, now));
        due.chain(blinks).min()
    }

    /// When key `k` is to be drawn (now or its turn), and whether only its colors swap. None: it shows what it should.
    fn due(&self, k: usize, panel: &Panel, down: bool, now: Duration) -> Option<(Duration, bool)> {
        let show = show(panel, k);
        let Some((drawn, swapped)) = &self.keys[k].drawn else {
            return Some((now, false));
        };
        // Before its words' turn: a finger never waits for a number that runs.
        if *swapped != (down || blinked(show, now)) {
            return Some((now, true));
        }
        (drawn.as_ref() != show).then(|| ((self.keys[k].at + REDRAW).max(now), false))
    }

    /// Whether a finger just landed on a key: once per press.
    pub fn landed(&mut self, down: [bool; KEYS]) -> bool {
        let was = std::mem::replace(&mut self.down, down);
        (0..KEYS).any(|k| down[k] && !was[k])
    }
}

fn show(panel: &Panel, key: usize) -> Option<&ScreenShow> {
    (panel.screens).get(&ScreenId::Button(key_number(key) as u16))
}

/// On a blink's second half: every screen on one clock, so they blink together.
pub(super) fn blinked(show: Option<&ScreenShow>, now: Duration) -> bool {
    show.and_then(|s| s.blink).is_some_and(|b| {
        let period = b.as_nanos().max(1);
        now.as_nanos() % period >= period / 2
    })
}

/// The blink's next half after `now`.
pub(super) fn half_after(period: Duration, now: Duration) -> Duration {
    let half = (period / 2).as_nanos();
    Duration::from_nanos(((now.as_nanos() / half + 1) * half) as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: [bool; KEYS] = [false; KEYS];
    const BLUE: Color = Color::rgb(0, 0, 170);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn text(t: &str, blink: Option<Duration>) -> ScreenShow {
        ScreenShow {
            face: Face::Text(t.into()),
            color: WHITE,
            background: BLUE,
            blink,
            stays: None,
        }
    }

    fn panel(keys: &[(u16, ScreenShow)]) -> Panel {
        Panel {
            screens: (keys.iter().cloned())
                .map(|(n, s)| (ScreenId::Button(n), s))
                .collect(),
            buzz: false,
        }
    }

    /// Every key drawn that's due at `now`: (its number, its text, swapped).
    fn drawn(
        keys: &mut Keys,
        p: &Panel,
        down: [bool; KEYS],
        now: Duration,
    ) -> Vec<(usize, String, bool)> {
        let mut out = Vec::new();
        while let Some((k, look)) = keys.next(p, down, now) {
            let Face::Text(t) = look.face else { panic!() };
            let swapped = look.color == Color::OFF || look.color == BLUE;
            out.push((key_number(k), t.to_string(), swapped));
            assert!(out.len() <= KEYS, "each once: {out:?}");
        }
        out
    }

    #[test]
    fn a_connection_draws_every_key_once() {
        let mut keys = Keys::default();
        let p = panel(&[(12, text("Trim", None))]);
        assert_eq!(keys.wake(&p, UP, ms(0)), Some(ms(0)));
        let all = drawn(&mut keys, &p, UP, ms(0));
        assert_eq!(all.len(), 12);
        assert_eq!(all[0], (9, "9".into(), false), "the top left one first");
        assert_eq!(all[3], (12, "Trim".into(), false));
        assert_eq!(keys.wake(&p, UP, ms(1)), None, "nothing more to do");
        // Off: its number again.
        assert_eq!(
            drawn(&mut keys, &Panel::default(), UP, ms(500)),
            [(12, "12".into(), false)]
        );
    }

    #[test]
    fn a_number_that_runs_is_drawn_twenty_times_a_second() {
        let mut keys = Keys::default();
        drawn(&mut keys, &Panel::default(), UP, ms(0));
        let mut count = 0;
        for t in 1000..2000 {
            let p = panel(&[(9, text(&t.to_string(), None))]);
            count += drawn(&mut keys, &p, UP, ms(t)).len();
        }
        assert_eq!(count, 20);
        // The last one always comes, at its turn.
        let p = panel(&[(9, text("end", None))]);
        let at = keys.wake(&p, UP, ms(2000)).unwrap();
        assert!(at <= ms(2050), "{at:?}");
        assert_eq!(drawn(&mut keys, &p, UP, at), [(9, "end".into(), false)]);
    }

    /// The finger's swap comes at once, on a key drawn a moment ago too, and goes with it.
    #[test]
    fn a_finger_swaps_the_colors_at_once() {
        let mut keys = Keys::default();
        let p = panel(&[(10, text("Fire", None))]);
        drawn(&mut keys, &p, UP, ms(0));
        let mut down = UP;
        (down[1], down[2]) = (true, true);
        let both = [(10, "Fire".into(), true), (11, "11".into(), true)];
        assert_eq!(drawn(&mut keys, &p, down, ms(5)), both);
        assert!(drawn(&mut keys, &p, down, ms(6)).is_empty());
        assert_eq!(drawn(&mut keys, &p, UP, ms(9)).len(), 2);
        assert!(keys.landed(down) && !keys.landed(down) && !keys.landed(UP) && keys.landed(down));
    }

    /// Even while its number runs.
    #[test]
    fn a_finger_never_waits_for_the_words() {
        let mut keys = Keys::default();
        drawn(&mut keys, &panel(&[(9, text("1", None))]), UP, ms(0));
        let mut down = UP;
        down[0] = true;
        let p = panel(&[(9, text("2", None))]);
        assert!(drawn(&mut keys, &p, UP, ms(10)).is_empty());
        assert_eq!(drawn(&mut keys, &p, down, ms(20)), [(9, "2".into(), true)]);
    }

    #[test]
    fn a_blink_swaps_every_half_and_wakes_for_it() {
        let mut keys = Keys::default();
        let p = panel(&[
            (9, text("Gear", Some(ms(1000)))),
            (10, text("Fuel", Some(ms(1000)))),
        ]);
        drawn(&mut keys, &p, UP, ms(0));
        assert_eq!(keys.wake(&p, UP, ms(10)), Some(ms(500)));
        let on = drawn(&mut keys, &p, UP, ms(500));
        assert_eq!(
            on,
            [(9, "Gear".into(), true), (10, "Fuel".into(), true)],
            "together"
        );
        assert_eq!(keys.wake(&p, UP, ms(500)), Some(ms(1000)));
        assert!(drawn(&mut keys, &p, UP, ms(1000)).iter().all(|k| !k.2));
        // A finger on it: swapped, it stays so.
        let mut down = UP;
        down[0] = true;
        assert!(drawn(&mut keys, &p, down, ms(1010))[0].2);
        let half = drawn(&mut keys, &p, down, ms(1500));
        assert_eq!(half, [(10, "Fuel".into(), true)]);
    }
}
