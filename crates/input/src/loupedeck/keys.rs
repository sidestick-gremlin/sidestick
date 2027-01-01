//! When each touch key is drawn again (DESIGN.md "The Screen action"): what it's told to show on its light, words and light.
//! Pure: the pictures are [`super::draw`]'s, the port the hub's.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use sidestick_core::led::Color;
use sidestick_core::screen::{Face, ScreenId, ScreenShow, readable_on};
use sidestick_draw::{KeyLight, Look, Trace};

use super::pad::{KEYS, key_number};

/// A key's words or its number change this often at most: 20 times a second (10 are a bit few). Its light doesn't wait.
pub const REDRAW: Duration = Duration::from_millis(50);

/// The keys' lights, as the LED thread sets them.
pub type KeyLights = [KeyLight; KEYS];

/// What the engine asks of a device's screens, until it asks for something else. Nothing: every key its number, each strip its bar.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Panel {
    /// The ones that show something of the user's.
    pub screens: BTreeMap<ScreenId, ScreenShow>,
    /// A short hum under the finger as a key is pressed.
    pub buzz: bool,
}

#[derive(Debug, Clone, Default)]
struct Key {
    /// None: never drawn since the connection.
    drawn: Option<Look>,
    at: Duration,
    /// A graph's last seconds.
    trace: Trace,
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
        self.hear(panel, now);
        let due = (0..KEYS)
            .filter_map(|k| Some((self.due(k, panel, lights, now)?, k)))
            .filter(|((at, _), _)| *at <= now)
            .min_by_key(|((_, colors), k)| (!colors, self.keys[*k].at, *k));
        let (_, k) = due?;
        let look = self.look(panel, lights, k);
        let key = &mut self.keys[k];
        (key.drawn, key.at) = (Some(look.clone()), now);
        Some((k, look))
    }

    /// When [`Self::next`] has a key to draw, if nothing changes before.
    pub fn wake(&mut self, panel: &Panel, lights: &KeyLights, now: Duration) -> Option<Duration> {
        self.hear(panel, now);
        let due = (0..KEYS).filter_map(|k| self.due(k, panel, lights, now).map(|d| d.0));
        let graphs = self.keys.iter().filter_map(|k| k.trace.wake(now));
        due.chain(graphs).min()
    }

    /// The graphs' numbers now.
    fn hear(&mut self, panel: &Panel, now: Duration) {
        for (k, key) in self.keys.iter_mut().enumerate() {
            key.trace.hear(screen(panel, k), now);
        }
    }

    fn look(&self, panel: &Panel, lights: &KeyLights, k: usize) -> Look {
        Look {
            trace: self.keys[k].trace.columns(),
            ..look(panel, lights, k)
        }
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
        let look = self.look(panel, lights, k);
        // Before its words' turn: a light never waits for a number that runs.
        if look.colors() != drawn.colors() {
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

fn screen(panel: &Panel, key: usize) -> Option<&ScreenShow> {
    (panel.screens).get(&ScreenId::Button(key_number(key) as u16))
}

/// What a key shows: its words, else its number, on its light.
fn look(panel: &Panel, lights: &KeyLights, key: usize) -> Look {
    let light = lights[key];
    match screen(panel, key) {
        Some(s) => Look::of(s, light),
        None => {
            let background = light.background.unwrap_or(Color::OFF);
            let number = Face::Text(Arc::from(key_number(key).to_string()));
            Look::lit(number, readable_on(background), background, light)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NONE: KeyLights = [KeyLight {
        background: None,
        data: None,
        ring: None,
    }; KEYS];
    const WHITE: Color = Color::rgb(255, 255, 255);
    const RED: Color = Color::rgb(255, 0, 0);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn text(t: &str) -> ScreenShow {
        ScreenShow {
            face: Face::Text(t.into()),
            background: None,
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

    /// Every key drawn that's due at `now`: (its number, its text).
    fn drawn(keys: &mut Keys, p: &Panel, lights: KeyLights, now: Duration) -> Vec<(usize, String)> {
        let mut out = Vec::new();
        while let Some((k, look)) = keys.next(p, &lights, now) {
            let Face::Text(t) = look.face else { panic!() };
            out.push((key_number(k), t.to_string()));
            assert!(out.len() <= KEYS, "each once: {out:?}");
        }
        out
    }

    #[test]
    fn a_connection_draws_every_key_once() {
        let mut keys = Keys::default();
        let p = panel(&[(12, text("Trim"))]);
        assert_eq!(keys.wake(&p, &NONE, ms(0)), Some(ms(0)));
        let all = drawn(&mut keys, &p, NONE, ms(0));
        assert_eq!(all.len(), 12);
        assert_eq!(all[0], (9, "9".into()), "the top left one first");
        assert_eq!(all[3], (12, "Trim".into()));
        assert_eq!(keys.wake(&p, &NONE, ms(1)), None, "nothing more to do");
        // Off: its number again.
        assert_eq!(
            drawn(&mut keys, &Panel::default(), NONE, ms(500)),
            [(12, "12".into())]
        );
    }

    #[test]
    fn a_number_that_runs_is_drawn_twenty_times_a_second() {
        let mut keys = Keys::default();
        drawn(&mut keys, &Panel::default(), NONE, ms(0));
        let mut count = 0;
        for t in 1000..2000 {
            let p = panel(&[(9, text(&t.to_string()))]);
            count += drawn(&mut keys, &p, NONE, ms(t)).len();
        }
        assert_eq!(count, 20);
        // The last one always comes, at its turn.
        let p = panel(&[(9, text("end"))]);
        let at = keys.wake(&p, &NONE, ms(2000)).unwrap();
        assert!(at <= ms(2050), "{at:?}");
        assert_eq!(drawn(&mut keys, &p, NONE, at), [(9, "end".into())]);
    }

    #[test]
    fn a_press_lands_once() {
        let mut keys = Keys::default();
        let up = [false; KEYS];
        let mut down = up;
        (down[1], down[2]) = (true, true);
        assert!(keys.landed(down) && !keys.landed(down) && !keys.landed(up) && keys.landed(down));
    }

    /// A key's light is behind its number or its words, which read on it. Gone: black again.
    #[test]
    fn a_key_shows_its_light() {
        let mut keys = Keys::default();
        let p = panel(&[(10, text("Gear"))]);
        while keys.next(&p, &NONE, ms(0)).is_some() {}
        let mut lights = NONE;
        for l in &mut lights[..2] {
            l.background = Some(Color::rgb(255, 255, 0));
        }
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
        let number = |t: &str| panel(&[(9, text(t))]);
        drawn(&mut keys, &number("1"), NONE, ms(0));
        assert!(drawn(&mut keys, &number("2"), NONE, ms(10)).is_empty());
        let mut lights = NONE;
        lights[0].background = Some(RED);
        let now = drawn(&mut keys, &number("2"), lights, ms(20));
        assert_eq!(now, [(9, "2".into())]);
        // Its frame's the same.
        lights[0].ring = Some(WHITE);
        let now = drawn(&mut keys, &number("3"), lights, ms(30));
        assert_eq!(now, [(9, "3".into())]);
    }

    /// Its data's light is its number's, its ring's a frame; the words' ink follows the background alone. Black is not lit. A text or a
    /// key with no Screen has no data to light, and isn't drawn for it (G32).
    #[test]
    fn a_keys_parts_are_lit_on_their_own() {
        let value = ScreenShow {
            face: Face::Value {
                source: sidestick_core::screen::Source::Input(sidestick_core::input::InputRef {
                    device: sidestick_core::input::DeviceId::ZONES,
                    control: sidestick_core::input::Control::Number(0),
                }),
                name: "Speed".into(),
                unit: "knots".into(),
                number: Some(120),
                plus: false,
                decimals: 0,
                widest: (0, 300),
                look: sidestick_core::screen::ValueLook::Number,
                scale: sidestick_core::screen::Scale::of((0, 300)),
                marks: Default::default(),
            },
            background: None,
            stays: None,
        };
        let p = panel(&[(9, value), (10, text("Gear"))]);
        let light = |data, ring| KeyLight {
            background: Some(Color::rgb(255, 255, 0)),
            data,
            ring,
        };
        let parts = |k: usize, l: KeyLight| {
            let look = look(&p, &[l; KEYS], k);
            assert_eq!(look.color, Color::OFF, "black on yellow");
            (look.data, look.ring)
        };
        let both = light(Some(RED), Some(WHITE));
        assert_eq!(parts(0, both), (Some(RED), Some(WHITE)));
        assert_eq!(parts(1, both), (None, Some(WHITE)), "a text");
        assert_eq!(parts(2, both), (None, Some(WHITE)), "its number");
        let off = light(Some(Color::OFF), Some(Color::OFF));
        assert_eq!(parts(0, off), (None, None));

        let mut keys = Keys::default();
        let mut lights = NONE;
        while keys.next(&p, &lights, ms(0)).is_some() {}
        lights[1].data = Some(RED);
        assert_eq!(keys.wake(&p, &lights, ms(5)), None, "nothing to draw");
        lights[0].data = Some(RED);
        assert_eq!(keys.wake(&p, &lights, ms(5)), Some(ms(5)));
    }

    /// A graph moves on by itself, its value still or not, until it's a flat line; its own past only, gone with its Screen.
    #[test]
    fn a_graph_goes_on_by_itself() {
        let graph = |n| {
            let face = Face::Value {
                source: sidestick_core::screen::Source::Input(sidestick_core::input::InputRef {
                    device: sidestick_core::input::DeviceId::ZONES,
                    control: sidestick_core::input::Control::Number(0),
                }),
                name: "Altitude".into(),
                unit: "ft".into(),
                number: Some(n),
                plus: false,
                decimals: 0,
                widest: (0, 100),
                look: sidestick_core::screen::ValueLook::Graph,
                scale: sidestick_core::screen::Scale::of((0, 100)),
                marks: Default::default(),
            };
            let show = ScreenShow {
                face,
                background: None,
                stays: None,
            };
            panel(&[(9, show)])
        };
        let mut keys = Keys::default();
        while keys.next(&graph(10), &NONE, ms(1000)).is_some() {}
        while keys.next(&graph(50), &NONE, ms(1100)).is_some() {}
        let (mut now, mut drawn) = (ms(1100), 0);
        while let Some(at) = keys.wake(&graph(50), &NONE, now) {
            now = at;
            while let Some((k, look)) = keys.next(&graph(50), &NONE, now) {
                assert_eq!(k, 0);
                assert_eq!(look.trace.unwrap().last(), Some(&Some(50)));
                drawn += 1;
            }
            assert!(now < ms(40_000) && drawn < 100, "{now:?}");
        }
        // About 66 columns in 30 seconds: twice a second, never 20 times.
        assert!((60..=70).contains(&drawn), "{drawn}");
        assert!(now > ms(30_000));
        // Its number again, then the graph: it starts anew.
        while keys.next(&Panel::default(), &NONE, now).is_some() {}
        let (_, look) = keys.next(&graph(50), &NONE, now + ms(100)).unwrap();
        assert_eq!(look.trace.unwrap().len(), 1);
    }
}
