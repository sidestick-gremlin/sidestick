//! When each strip is drawn again (DESIGN.md "The Screen action", point 7): its bar, over which each of its three parts shows what
//! it's told as it changes and some seconds more. A finger on the strip brings the whole bar back. Pure, as [`super::keys`]; the
//! picture, always the whole strip, is [`super::draw`]'s.

use std::time::Duration;

use sidestick_core::screen::{ScreenId, ScreenShow, Side, Third};
use sidestick_core::times::TimeOf;

use super::keys::{Look, Panel, REDRAW, blinked, half_after};

/// The strips are drawn this often at most, both together: a finger moves 70 times a second.
const BARS: Duration = Duration::from_millis(15);

/// What a strip shows: its bar's filled rows, and each part over it (None: the bar).
#[derive(Debug, Clone, PartialEq)]
pub struct StripLook {
    pub level: u16,
    pub parts: [Option<Look>; 3],
}

#[derive(Debug, Default)]
struct Part {
    /// What it was last told.
    told: Option<ScreenShow>,
    /// It shows until then.
    until: Duration,
}

#[derive(Debug, Default)]
struct Strip {
    parts: [Part; 3],
    /// A finger is on it.
    down: bool,
    /// None: never drawn since the connection.
    drawn: Option<StripLook>,
    /// When its parts were last drawn anew.
    parts_at: Duration,
}

/// The strips of one connection, the left one first.
#[derive(Debug, Default)]
pub struct Strips {
    strips: [Strip; 2],
    /// The one drawn last: the other goes first.
    last: usize,
    /// When one may be drawn again.
    next_at: Duration,
}

impl Strips {
    /// The next strip to draw and what it shows, if one is due. `levels`: their bars; `down`: a finger on them. One at a time, so
    /// a touch never waits for two.
    pub fn next(
        &mut self,
        panel: &Panel,
        levels: [u16; 2],
        down: [bool; 2],
        now: Duration,
    ) -> Option<(usize, StripLook)> {
        self.hear(panel, down, now);
        let due = (0..2).filter(|&n| self.due(n, levels[n], now).is_some_and(|at| at <= now));
        let n = due.max_by_key(|&n| n != self.last)?;
        let look = self.strips[n].look(levels[n], now);
        let strip = &mut self.strips[n];
        if strip.drawn.as_ref().is_none_or(|d| d.parts != look.parts) {
            strip.parts_at = now;
        }
        strip.drawn = Some(look.clone());
        (self.last, self.next_at) = (n, now + BARS);
        Some((n, look))
    }

    /// When [`Self::next`] has a strip to draw, if nothing changes before: a part's end and a blink's half included.
    pub fn wake(
        &mut self,
        panel: &Panel,
        levels: [u16; 2],
        down: [bool; 2],
        now: Duration,
    ) -> Option<Duration> {
        self.hear(panel, down, now);
        let due = (0..2).filter_map(|n| self.due(n, levels[n], now));
        let parts = (self.strips.iter()).flat_map(|s| s.showing(now));
        let ends = parts.clone().map(|(p, _)| p.until);
        let blinks = parts
            .filter_map(|(_, s)| s.blink)
            .map(|b| half_after(b, now));
        due.chain(ends).chain(blinks).min()
    }

    /// What the parts are told now: one that changes, or starts to say something, shows from now on. A finger landing ends them
    /// all; one that changes under it shows once it's off.
    fn hear(&mut self, panel: &Panel, down: [bool; 2], now: Duration) {
        for ((side, strip), down) in (Side::ALL.into_iter()).zip(&mut self.strips).zip(down) {
            let was = std::mem::replace(&mut strip.down, down);
            let landed = down && !was;
            for (third, part) in (Third::ALL.into_iter()).zip(&mut strip.parts) {
                if landed {
                    part.until = now;
                }
                let told = panel.screens.get(&ScreenId::Strip(side, third));
                if part.told.as_ref() == told {
                    continue;
                }
                match (told, &part.told) {
                    (Some(new), Some(old)) if new.says_as(old) => {}
                    (Some(new), _) => {
                        part.until = now + new.stays.unwrap_or(TimeOf::Strip.built_in())
                    }
                    (None, _) => part.until = now,
                }
                part.told = told.cloned();
            }
        }
    }

    /// When strip `n` is to be drawn. None: it shows what it should.
    fn due(&self, n: usize, level: u16, now: Duration) -> Option<Duration> {
        let strip = &self.strips[n];
        let at = self.next_at.max(now);
        let Some(drawn) = &strip.drawn else {
            return Some(at);
        };
        let look = strip.look(level, now);
        if look == *drawn {
            return None;
        }
        // Only its words changed: their turn. The bar, a part that comes or goes and its colors don't wait for it.
        let same = |(a, b): (&Option<Look>, &Option<Look>)| match (a, b) {
            (Some(a), Some(b)) => (a.color, a.background) == (b.color, b.background),
            (a, b) => a.is_none() && b.is_none(),
        };
        let words = look.level == drawn.level && look.parts.iter().zip(&drawn.parts).all(same);
        Some(match words {
            true => at.max(strip.parts_at + REDRAW),
            false => at,
        })
    }
}

impl Strip {
    /// The parts that show now: none under a finger.
    fn showing(&self, now: Duration) -> impl Iterator<Item = (&Part, &ScreenShow)> + Clone {
        (self.parts.iter())
            .filter(move |p| !self.down && now < p.until)
            .filter_map(|p| Some((p, p.told.as_ref()?)))
    }

    fn look(&self, level: u16, now: Duration) -> StripLook {
        let part = |p: &Part| {
            let show = p.told.as_ref().filter(|_| !self.down && now < p.until)?;
            Some(Look::of(show, blinked(Some(show), now)))
        };
        StripLook {
            level,
            parts: self.parts.each_ref().map(part),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::led::Color;
    use sidestick_core::screen::Face;

    const UP: [bool; 2] = [false; 2];
    const LEFT: [bool; 2] = [true, false];
    const WHITE: Color = Color::rgb(255, 255, 255);
    const TOP: ScreenId = ScreenId::Strip(Side::Left, Third::Top);
    const LOW: ScreenId = ScreenId::Strip(Side::Left, Third::Bottom);

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn text(t: &str) -> ScreenShow {
        ScreenShow {
            face: Face::Text(t.into()),
            color: WHITE,
            background: Color::OFF,
            blink: None,
            stays: Some(ms(3000)),
        }
    }

    fn panel(all: &[(ScreenId, ScreenShow)]) -> Panel {
        Panel {
            screens: all.iter().cloned().collect(),
            buzz: false,
        }
    }

    /// The strips as the hub runs them: woken when they ask and at each change.
    #[derive(Default)]
    struct Deck {
        strips: Strips,
        now: Duration,
        panel: Panel,
        levels: [u16; 2],
        down: [bool; 2],
        /// (When, which, the parts' words, "" for the bar's).
        drawn: Vec<(u64, usize, [String; 3])>,
    }

    impl Deck {
        fn run_to(&mut self, end: u64) {
            loop {
                let (p, l, d) = (&self.panel, self.levels, self.down);
                while let Some((n, look)) = self.strips.next(p, l, d, self.now) {
                    let words = look.parts.map(|p| match p.map(|l| l.face) {
                        Some(Face::Text(t)) => t.to_string(),
                        _ => String::new(),
                    });
                    self.drawn.push((self.now.as_millis() as u64, n, words));
                }
                match self.strips.wake(p, l, d, self.now) {
                    Some(at) if at <= ms(end) => {
                        assert!(at > self.now, "it never spins: {at:?}");
                        self.now = at;
                    }
                    _ => break,
                }
            }
            self.now = ms(end);
        }

        /// What was drawn since the last time.
        fn take(&mut self) -> Vec<(u64, usize, [String; 3])> {
            std::mem::take(&mut self.drawn)
        }
    }

    fn words(a: &str, b: &str, c: &str) -> [String; 3] {
        [a, b, c].map(String::from)
    }

    #[test]
    fn a_connection_draws_both_bars_once() {
        let mut d = Deck::default();
        d.run_to(5000);
        let bar = words("", "", "");
        assert_eq!(d.take(), [(0, 1, bar.clone()), (15, 0, bar)]);
    }

    /// As it starts to hold, then 3 s after its last change; the other parts keep the bar, each on its own time.
    #[test]
    fn a_part_shows_as_it_changes_and_its_seconds_more() {
        let mut d = Deck::default();
        d.run_to(100);
        d.take();
        d.panel = panel(&[(TOP, text("1"))]);
        d.run_to(2000);
        assert_eq!(d.take(), [(100, 0, words("1", "", ""))]);
        let mut low = text("low");
        low.stays = Some(ms(500));
        d.panel = panel(&[(TOP, text("2")), (LOW, low)]);
        d.run_to(9000);
        assert_eq!(
            d.take(),
            [
                (2000, 0, words("2", "", "low")),
                (2500, 0, words("2", "", "")),
                (5000, 0, words("", "", "")),
            ]
        );
        // Told the same again, or made for a wider number: nothing.
        d.panel.screens.get_mut(&TOP).unwrap().stays = Some(ms(9000));
        d.run_to(10_000);
        assert!(d.take().is_empty());
        // It no longer holds while it shows: the bar at once.
        d.panel = panel(&[(TOP, text("3"))]);
        d.run_to(10_100);
        d.panel = Panel::default();
        d.run_to(20_000);
        let all = [
            (10_000, 0, words("3", "", "")),
            (10_100, 0, words("", "", "")),
        ];
        assert_eq!(d.take(), all);
    }

    #[test]
    fn a_finger_brings_the_bar_back_and_a_change_under_it_shows_after() {
        let mut d = Deck {
            panel: panel(&[(TOP, text("1")), (LOW, text("low"))]),
            ..Deck::default()
        };
        d.run_to(1000);
        d.take();
        (d.down, d.levels) = (LEFT, [50, 0]);
        d.run_to(1300);
        assert_eq!(d.take(), [(1000, 0, words("", "", ""))]);
        // Off again: what showed before doesn't come back.
        d.down = UP;
        d.run_to(1400);
        assert!(d.take().is_empty());
        // Changed under the finger: once it's off, for what's left of its time.
        d.down = LEFT;
        d.run_to(1500);
        d.panel = panel(&[(TOP, text("2")), (LOW, text("low"))]);
        d.run_to(2500);
        assert!(d.take().is_empty());
        d.down = UP;
        d.run_to(9000);
        let after = [(2500, 0, words("2", "", "")), (4500, 0, words("", "", ""))];
        assert_eq!(d.take(), after);
        // The right strip's finger is nothing to the left one.
        d.panel = panel(&[(TOP, text("3"))]);
        d.down = [false, true];
        d.run_to(9100);
        assert_eq!(d.take(), [(9000, 0, words("3", "", ""))]);
    }

    /// 20 words a second as on the keys, while the bar follows the finger every 15 ms; the last one always comes.
    #[test]
    fn a_number_that_runs_is_drawn_twenty_times_a_second() {
        let mut d = Deck::default();
        d.run_to(1000);
        d.take();
        for t in 1000..2000 {
            d.panel = panel(&[(TOP, text(&t.to_string()))]);
            d.run_to(t);
        }
        let count = d.take().len();
        assert!((20..=21).contains(&count), "{count}");
        d.panel = panel(&[(TOP, text("end"))]);
        d.run_to(2100);
        assert_eq!(d.take().last().unwrap().2, words("end", "", ""));
        d.run_to(10_000);
        d.take();
        d.down = LEFT;
        for t in 0..150 {
            d.levels[0] = t;
            d.run_to(10_000 + u64::from(t));
        }
        let bars = d.take().len();
        assert!((9..=11).contains(&bars), "{bars}");
    }

    /// Swapped every half, only while it shows.
    #[test]
    fn a_part_blinks_while_it_shows() {
        let mut d = Deck::default();
        let mut gear = text("Gear");
        gear.blink = Some(ms(1000));
        d.panel = panel(&[(TOP, gear)]);
        d.run_to(20_000);
        let left: Vec<u64> = (d.take().iter())
            .filter(|x| x.1 == 0)
            .map(|x| x.0)
            .collect();
        assert_eq!(left, [15, 500, 1000, 1500, 2000, 2500, 3000]);
    }
}
