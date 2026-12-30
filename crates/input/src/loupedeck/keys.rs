//! When each touch key is drawn again (DESIGN.md "The Screen action"): what it's told to show on its light, its colors swapped
//! on a blink's second half. Pure: the pictures are [`super::draw`]'s, the port the hub's.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use sidestick_core::led::Color;
use sidestick_core::screen::{Face, ScreenId, ScreenShow, readable_on};

use super::pad::{KEYS, key_number};

/// A key's words or its number change this often at most: 20 times a second (10 are a bit few). Its colors (its light, a blink's
/// swap) don't wait.
pub const REDRAW: Duration = Duration::from_millis(50);

/// The keys' lights, as the LED thread sets them. None: nobody does, black.
pub type KeyLights = [Option<Color>; KEYS];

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
    /// On its key's `light`, at `now`: a blink's second half has its text in the background's color, on the text's.
    pub fn of(show: &ScreenShow, light: Option<Color>, now: Duration) -> Self {
        let (mut color, mut background) = show.colors(light);
        if blinked(show, now) {
            std::mem::swap(&mut color, &mut background);
        }
        Self {
            face: show.face.clone(),
            color,
            background,
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Key {
    /// None: never drawn since the connection.
    drawn: Option<Look>,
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
    /// The next key to draw and what it shows, if one is due: the longest waiting first, new colors before the rest. One at a time,
    /// so a touch never waits for twelve.
    pub fn next(
        &mut self,
        panel: &Panel,
        lights: &KeyLights,
        now: Duration,
    ) -> Option<(usize, Look)> {
        let due = (0..KEYS)
            .filter_map(|k| Some((self.due(k, panel, lights, now)?, k)))
            .filter(|((at, _), _)| *at <= now)
            .min_by_key(|((_, colors), k)| (!colors, self.keys[*k].at, *k));
        let (_, k) = due?;
        let look = look(panel, lights, k, now);
        self.keys[k] = Key {
            drawn: Some(look.clone()),
            at: now,
        };
        Some((k, look))
    }

    /// When [`Self::next`] has a key to draw, if nothing changes before; a blink's half included.
    pub fn wake(&self, panel: &Panel, lights: &KeyLights, now: Duration) -> Option<Duration> {
        let due = (0..KEYS).filter_map(|k| self.due(k, panel, lights, now).map(|d| d.0));
        let blinks = (0..KEYS)
            .filter_map(|k| show(panel, k)?.blink)
            .map(|b| half_after(b, now));
        due.chain(blinks).min()
    }

    /// When key `k` is to be drawn (now or its turn), and whether its colors change. None: it shows what it should.
    fn due(
        &self,
        k: usize,
        panel: &Panel,
        lights: &KeyLights,
        now: Duration,
    ) -> Option<(Duration, bool)> {
        let Some(drawn) = &self.keys[k].drawn else {
            return Some((now, false));
        };
        let look = look(panel, lights, k, now);
        // Before its words' turn: a light never waits for a number that runs.
        if (look.color, look.background) != (drawn.color, drawn.background) {
            return Some((now, true));
        }
        (look != *drawn).then(|| ((self.keys[k].at + REDRAW).max(now), false))
    }

    /// Whether a finger just landed on a key: once per press.
    pub fn landed(&mut self, down: [bool; KEYS]) -> bool {
        let was = std::mem::replace(&mut self.down, down);
        (0..KEYS).any(|k| down[k] && !was[k])
    }
}

/// What a key shows at `now`: its words, else its number, on its light.
fn look(panel: &Panel, lights: &KeyLights, key: usize, now: Duration) -> Look {
    let light = lights[key];
    match show(panel, key) {
        Some(s) => Look::of(s, light, now),
        None => {
            let background = light.unwrap_or(Color::OFF);
            Look {
                face: Face::Text(Arc::from(key_number(key).to_string())),
                color: readable_on(background),
                background,
            }
        }
    }
}

fn show(panel: &Panel, key: usize) -> Option<&ScreenShow> {
    (panel.screens).get(&ScreenId::Button(key_number(key) as u16))
}

/// On a blink's second half: every screen on one clock, so they blink together.
fn blinked(show: &ScreenShow, now: Duration) -> bool {
    show.blink.is_some_and(|b| {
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

    const NONE: KeyLights = [None; KEYS];
    const WHITE: Color = Color::rgb(255, 255, 255);
    const RED: Color = Color::rgb(255, 0, 0);
    const BLUE: Color = Color::rgb(0, 0, 170);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn text(t: &str, blink: Option<Duration>) -> ScreenShow {
        ScreenShow {
            face: Face::Text(t.into()),
            color: Some(WHITE),
            background: Some(BLUE),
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
        lights: KeyLights,
        now: Duration,
    ) -> Vec<(usize, String, bool)> {
        let mut out = Vec::new();
        while let Some((k, look)) = keys.next(p, &lights, now) {
            let Face::Text(t) = look.face else { panic!() };
            let swapped = look.color == BLUE;
            out.push((key_number(k), t.to_string(), swapped));
            assert!(out.len() <= KEYS, "each once: {out:?}");
        }
        out
    }

    #[test]
    fn a_connection_draws_every_key_once() {
        let mut keys = Keys::default();
        let p = panel(&[(12, text("Trim", None))]);
        assert_eq!(keys.wake(&p, &NONE, ms(0)), Some(ms(0)));
        let all = drawn(&mut keys, &p, NONE, ms(0));
        assert_eq!(all.len(), 12);
        assert_eq!(all[0], (9, "9".into(), false), "the top left one first");
        assert_eq!(all[3], (12, "Trim".into(), false));
        assert_eq!(keys.wake(&p, &NONE, ms(1)), None, "nothing more to do");
        // Off: its number again.
        assert_eq!(
            drawn(&mut keys, &Panel::default(), NONE, ms(500)),
            [(12, "12".into(), false)]
        );
    }

    #[test]
    fn a_number_that_runs_is_drawn_twenty_times_a_second() {
        let mut keys = Keys::default();
        drawn(&mut keys, &Panel::default(), NONE, ms(0));
        let mut count = 0;
        for t in 1000..2000 {
            let p = panel(&[(9, text(&t.to_string(), None))]);
            count += drawn(&mut keys, &p, NONE, ms(t)).len();
        }
        assert_eq!(count, 20);
        // The last one always comes, at its turn.
        let p = panel(&[(9, text("end", None))]);
        let at = keys.wake(&p, &NONE, ms(2000)).unwrap();
        assert!(at <= ms(2050), "{at:?}");
        assert_eq!(drawn(&mut keys, &p, NONE, at), [(9, "end".into(), false)]);
    }

    #[test]
    fn a_press_lands_once() {
        let mut keys = Keys::default();
        let up = [false; KEYS];
        let mut down = up;
        (down[1], down[2]) = (true, true);
        assert!(keys.landed(down) && !keys.landed(down) && !keys.landed(up) && keys.landed(down));
    }

    /// A key's light is behind its number or its words, which read on it; a Screen's own background covers it. Gone: black again.
    #[test]
    fn a_key_shows_its_light() {
        let mut keys = Keys::default();
        let words = ScreenShow {
            color: None,
            background: None,
            ..text("Gear", None)
        };
        let p = panel(&[(10, words), (11, text("Fuel", None))]);
        while keys.next(&p, &NONE, ms(0)).is_some() {}
        let mut lights = NONE;
        lights[..3].fill(Some(Color::rgb(255, 255, 0)));
        let mut lit = Vec::new();
        while let Some((k, look)) = keys.next(&p, &lights, ms(5)) {
            lit.push((key_number(k), look.color, look.background));
        }
        let yellow = Color::rgb(255, 255, 0);
        assert_eq!(lit, [(9, Color::OFF, yellow), (10, Color::OFF, yellow)]);
        assert_eq!(keys.wake(&p, &lights, ms(6)), None);
        let (k, look) = keys.next(&p, &NONE, ms(7)).unwrap();
        assert_eq!((k, look.color, look.background), (0, WHITE, Color::OFF));
    }

    /// Even while its number runs.
    #[test]
    fn a_light_never_waits_for_the_words() {
        let mut keys = Keys::default();
        let number = |t: &str| {
            let show = ScreenShow {
                background: None,
                ..text(t, None)
            };
            panel(&[(9, show)])
        };
        drawn(&mut keys, &number("1"), NONE, ms(0));
        assert!(drawn(&mut keys, &number("2"), NONE, ms(10)).is_empty());
        let mut lights = NONE;
        lights[0] = Some(RED);
        let now = drawn(&mut keys, &number("2"), lights, ms(20));
        assert_eq!(now, [(9, "2".into(), false)]);
    }

    #[test]
    fn a_blink_swaps_every_half_and_wakes_for_it() {
        let mut keys = Keys::default();
        let p = panel(&[
            (9, text("Gear", Some(ms(1000)))),
            (10, text("Fuel", Some(ms(1000)))),
        ]);
        drawn(&mut keys, &p, NONE, ms(0));
        assert_eq!(keys.wake(&p, &NONE, ms(10)), Some(ms(500)));
        let on = drawn(&mut keys, &p, NONE, ms(500));
        assert_eq!(
            on,
            [(9, "Gear".into(), true), (10, "Fuel".into(), true)],
            "together"
        );
        assert_eq!(keys.wake(&p, &NONE, ms(500)), Some(ms(1000)));
        assert!(drawn(&mut keys, &p, NONE, ms(1000)).iter().all(|k| !k.2));
    }
}
