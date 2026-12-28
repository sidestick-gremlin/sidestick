//! A Loupedeck Live as a joystick: what its messages make of its 38 buttons and 2 axes (IDEAS.md "The Loupedeck as an
//! input device"). Pure: messages and the time in, a [`Snapshot`] out.
//!
//! **The numbers are forever** (a profile stores "button 5"): the round buttons 8, 1, 2 … 7 from the left, as printed on
//! them with 8 for the 0, the touch keys 9 to 20 (the number each one shows), the knobs' presses 21 to 26, their turns 27
//! to 38 (knob 1 left, knob 1 right, …). The knobs count down the left column, then down the right one.

use std::time::Duration;

use sidestick_core::input::Axis;
use sidestick_core::screen::{ScreenId, Side, Third};

use super::wire::Message;
use crate::{Clicks, Landed, Snapshot};

pub const BUTTONS: u16 = 38;
/// The left strip, then the right one.
pub const AXES: [Axis; 2] = [Axis::Slider0, Axis::Slider1];

pub const KEYS: usize = 12;
const KNOBS: usize = 6;
/// The first of each kind's places in the button list (the button's number less one).
const ROUND: usize = 0;
const KEY: usize = 8;
const PRESS: usize = 20;
const TURN: usize = 26;

/// The screen: 480 x 270, the keys 4 across and 3 down between the two strips.
pub const KEYS_LEFT: u16 = 60;
const KEYS_RIGHT: u16 = 420;
pub const KEY_SIDE: u16 = 90;
pub const HEIGHT: u16 = 270;
pub const WIDTH: u16 = 480;
/// Where each strip starts.
pub const STRIP_LEFT: [u16; 2] = [0, KEYS_RIGHT];
/// A strip's ends, this far from the screen's (pixels): a fingertip's middle never quite reaches the edge.
const END: u16 = 20;

/// A knob's click as a press: this long down, then this long up before the next one (the device only says "a click").
/// Games look at the buttons 30 to 60 times a second.
pub const CLICK_DOWN: Duration = Duration::from_millis(30);
pub const CLICK_UP: Duration = Duration::from_millis(20);
/// A touch on a strip glides from where it was to the finger, over this long.
pub const GLIDE: Duration = Duration::from_millis(150);
const GLIDE_STEP: Duration = Duration::from_millis(10);

/// A touch key's button number (0: the top left one): what it shows.
pub fn key_number(key: usize) -> usize {
    KEY + key + 1
}

/// The corner of a touch key on the screen (0: the top left one).
pub fn key_corner(key: usize) -> (u16, u16) {
    let (row, column) = ((key / 4) as u16, (key % 4) as u16);
    (KEYS_LEFT + column * KEY_SIDE, row * KEY_SIDE)
}

/// Where a finger landed. It keeps it until it lifts, wherever it slides (as on a phone): a sloppy press never
/// presses two keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Key(usize),
    Strip(usize),
}

fn spot(x: u16, y: u16) -> Spot {
    if x < KEYS_LEFT {
        Spot::Strip(0)
    } else if x >= KEYS_RIGHT {
        Spot::Strip(1)
    } else {
        let (column, row) = ((x - KEYS_LEFT) / KEY_SIDE, (y / KEY_SIDE).min(2));
        Spot::Key(usize::from(row * 4 + column))
    }
}

/// The part of a strip a finger lands on.
fn part(strip: usize, y: u16) -> ScreenId {
    ScreenId::Strip(
        Side::ALL[strip],
        Third::ALL[usize::from((y / KEY_SIDE).min(2))],
    )
}

/// A finger's height on a strip: -1 at the bottom, 1 at the top.
fn height(y: u16) -> f64 {
    let travel = f64::from(HEIGHT - 2 * END);
    let down = f64::from(y.clamp(END, HEIGHT - END) - END);
    1.0 - 2.0 * down / travel
}

#[derive(Debug, Clone, Copy)]
struct Strip {
    value: f64,
    /// The finger's place, and the glide to it: since when and from where.
    target: f64,
    glide: Option<(Duration, f64)>,
}

impl Strip {
    /// Before the first touch the device can't say where it is: at the bottom.
    const START: Strip = Strip {
        value: -1.0,
        target: -1.0,
        glide: None,
    };

    fn advance(&mut self, now: Duration) {
        let Some((since, from)) = self.glide else {
            self.value = self.target;
            return;
        };
        let done = now.saturating_sub(since).as_secs_f64() / GLIDE.as_secs_f64();
        if done >= 1.0 {
            self.glide = None;
            self.value = self.target;
        } else {
            self.value = from + (self.target - from) * done;
        }
    }
}

/// A knob's clicks, played one after the other as presses of its two "turn" buttons.
#[derive(Debug, Clone, Copy, Default)]
struct Knob {
    /// Clicks not played yet, all the same way.
    waiting: u32,
    right: bool,
    playing: Play,
    /// Every click so far, left then right, and the one played last each way: what a stepped axis counts, never behind the
    /// hand (DESIGN.md "Encoder to axis").
    total: [u32; 2],
    played: [u32; 2],
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
enum Play {
    #[default]
    Idle,
    Down {
        right: bool,
        until: Duration,
    },
    Up {
        until: Duration,
    },
}

impl Knob {
    fn click(&mut self, right: bool, now: Duration) {
        // The other way: what's left of the first way's clicks is dropped, the hand has changed its mind.
        if self.right != right {
            self.right = right;
            self.waiting = 0;
        }
        self.waiting += 1;
        self.total[usize::from(right)] += 1;
        self.advance(now);
    }

    fn advance(&mut self, now: Duration) {
        self.playing = match self.playing {
            Play::Down { until, .. } if now >= until => Play::Up {
                until: now + CLICK_UP,
            },
            Play::Up { until } if now >= until => Play::Idle,
            other => other,
        };
        if self.playing == Play::Idle && self.waiting > 0 {
            self.waiting -= 1;
            // Those waiting are the last ones of its way.
            let way = usize::from(self.right);
            self.played[way] = self.total[way] - self.waiting;
            self.playing = Play::Down {
                right: self.right,
                until: now + CLICK_DOWN,
            };
        }
    }

    fn next(&self) -> Option<Duration> {
        match self.playing {
            Play::Idle => None,
            Play::Down { until, .. } | Play::Up { until } => Some(until),
        }
    }
}

/// How far a finger goes between two messages, in pixels: a swipe with its number unchanged (62 at most, measured), and
/// as its number changes (8 at most: it rolls in place). Farther: another finger. Wide on
/// purpose: two fingers taken for one miss a press, one taken for two would leave a key down.
const SWIPE: u16 = 120;
const ROLL: u16 = 30;
/// One that slides says where it is about every 14 ms: later than this, it rests.
const SLIDES: Duration = Duration::from_millis(40);

/// A finger on the screen, where it was last seen: that's what tells it from another, its number doesn't.
#[derive(Debug, Clone, Copy)]
struct Finger {
    mark: u8,
    x: u16,
    y: u16,
    /// When it was seen there, and how far it had come since the time before.
    at: Duration,
    step: (i32, i32),
    landed: Spot,
}

impl Finger {
    /// How far (`x`, `y`) is from where it was last seen.
    fn far(&self, x: u16, y: u16) -> u16 {
        self.x.abs_diff(x).max(self.y.abs_diff(y))
    }

    /// Whether a touch there now may be this finger. Its number changed: near where its slide takes it, the wider the faster.
    fn may_be(&self, mark: u8, x: u16, y: u16, now: Duration) -> bool {
        if self.mark == mark {
            return self.far(x, y) <= SWIPE;
        }
        let slides = now.saturating_sub(self.at) <= SLIDES;
        let (dx, dy) = if slides { self.step } else { (0, 0) };
        let off = |to: u16, was: u16, by: i32| (i32::from(to) - i32::from(was) - by).abs();
        let room = i32::from(ROLL) + dx.abs().max(dy.abs());
        off(x, self.x, dx).max(off(y, self.y, dy)) <= room && self.far(x, y) <= SWIPE
    }
}

/// The device's state, from its messages.
#[derive(Debug, Clone)]
pub struct Pad {
    /// The round buttons and the knobs' presses, held down.
    held: [bool; TURN],
    fingers: Vec<Finger>,
    strips: [Strip; 2],
    knobs: [Knob; KNOBS],
    /// The last finger to land on a strip.
    landed: Option<Landed>,
}

impl Default for Pad {
    fn default() -> Self {
        Self {
            held: [false; TURN],
            fingers: Vec::new(),
            strips: [Strip::START; 2],
            knobs: [Knob::default(); KNOBS],
            landed: None,
        }
    }
}

impl Pad {
    /// A message, `now` on the caller's clock (the same one as [`Self::advance`]).
    pub fn take(&mut self, message: Message, now: Duration) {
        self.advance(now);
        match message {
            // A knob's press: ids 1 to 6; the round buttons: 7 to 14, left to right, printed 0 to 7.
            Message::Button { id, down } => match usize::from(id) {
                k @ 1..=KNOBS => self.held[PRESS + k - 1] = down,
                7 => self.held[ROUND + 7] = down,
                r @ 8..=14 => self.held[ROUND + r - 8] = down,
                _ => {}
            },
            Message::Turn { id, right } => {
                if let Some(k) = usize::from(id).checked_sub(1)
                    && let Some(knob) = self.knobs.get_mut(k)
                {
                    knob.click(right, now);
                }
            }
            Message::Touch { mark, x, y } => {
                let known = self.nearest(x, y, |f| f.may_be(mark, x, y, now));
                let was = known.map(|i| self.fingers[i]);
                let landed = was.map_or_else(|| spot(x, y), |f| f.landed);
                let step = was.map_or((0, 0), |f| {
                    (i32::from(x) - i32::from(f.x), i32::from(y) - i32::from(f.y))
                });
                let finger = Finger {
                    mark,
                    x,
                    y,
                    at: now,
                    step,
                    landed,
                };
                match known {
                    Some(i) => self.fingers[i] = finger,
                    None => self.fingers.push(finger),
                }
                if let Spot::Strip(s) = landed {
                    let strip = &mut self.strips[s];
                    if known.is_none() {
                        strip.glide = Some((now, strip.value));
                        self.landed = Some(Landed {
                            count: self.landed.map_or(0, |l| l.count) + 1,
                            on: part(s, y),
                        });
                    }
                    strip.target = height(y);
                    strip.advance(now);
                }
            }
            Message::Lift { x, y } => {
                // Whatever else landed there goes with it: two fingers never share a key, one taken for two would stay down.
                if let Some(i) = self.nearest(x, y, |_| true) {
                    let landed = self.fingers[i].landed;
                    self.fingers.retain(|f| f.landed != landed);
                }
            }
        }
    }

    /// The finger last seen closest to there, of those that `may` be the one.
    fn nearest(&self, x: u16, y: u16, may: impl Fn(&Finger) -> bool) -> Option<usize> {
        (self.fingers.iter().enumerate())
            .filter(|(_, f)| may(f))
            .min_by_key(|(_, f)| f.far(x, y))
            .map(|(i, _)| i)
    }

    /// The glides and the knobs' presses brought to `now`.
    pub fn advance(&mut self, now: Duration) {
        for s in &mut self.strips {
            s.advance(now);
        }
        for k in &mut self.knobs {
            k.advance(now);
        }
    }

    /// When [`Self::advance`] has something to do next, if nothing comes from the device before.
    pub fn next(&self, now: Duration) -> Option<Duration> {
        let gliding = self.strips.iter().any(|s| s.glide.is_some());
        (self.knobs.iter().filter_map(Knob::next))
            .chain(gliding.then_some(now + GLIDE_STEP))
            .min()
    }

    /// The device went away: everything let go, the strips where they were. The clicks counted stay, a count only grows.
    pub fn let_go(&mut self) {
        let strips = self.strips.map(|s| Strip {
            target: s.value,
            glide: None,
            ..s
        });
        let knobs = self.knobs.map(|k| Knob {
            total: k.total,
            played: k.total,
            ..Knob::default()
        });
        *self = Self {
            strips,
            knobs,
            landed: self.landed,
            ..Self::default()
        };
    }

    /// The touch keys with a finger on them.
    pub fn keys_down(&self) -> [bool; KEYS] {
        let mut down = [false; KEYS];
        for finger in &self.fingers {
            if let Spot::Key(k) = finger.landed {
                down[k] = true;
            }
        }
        down
    }

    /// The strips with a finger on them.
    pub fn strips_down(&self) -> [bool; 2] {
        [0, 1].map(|s| self.fingers.iter().any(|f| f.landed == Spot::Strip(s)))
    }

    /// Where the left strip is, then the right one.
    pub fn strips(&self) -> [f64; 2] {
        self.strips.map(|s| s.value)
    }

    pub fn snapshot(&self) -> Snapshot {
        let mut buttons = vec![false; usize::from(BUTTONS)];
        buttons[..TURN].copy_from_slice(&self.held);
        buttons[KEY..KEY + KEYS].copy_from_slice(&self.keys_down());
        let mut clicks = Vec::with_capacity(2 * KNOBS);
        for (k, knob) in self.knobs.iter().enumerate() {
            if let Play::Down { right, .. } = knob.playing {
                buttons[TURN + 2 * k + usize::from(right)] = true;
            }
            for way in 0..2 {
                clicks.push(Clicks {
                    button: (TURN + 2 * k + way + 1) as u16,
                    total: knob.total[way],
                    played: knob.played[way],
                });
            }
        }
        Snapshot {
            axes: AXES
                .into_iter()
                .zip(self.strips.iter().map(|s| s.value))
                .collect(),
            buttons,
            hats: Vec::new(),
            clicks,
            landed: self.landed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// The buttons held, by their numbers.
    fn down(p: &Pad) -> Vec<usize> {
        let s = p.snapshot();
        (1..).zip(s.buttons).filter(|b| b.1).map(|b| b.0).collect()
    }

    fn strip(p: &Pad, n: usize) -> f64 {
        p.snapshot().axes[n].1
    }

    fn touch(mark: u8, x: u16, y: u16) -> Message {
        Message::Touch { mark, x, y }
    }

    fn lift(x: u16, y: u16) -> Message {
        Message::Lift { x, y }
    }

    /// The part is where the finger lands, once per finger, wherever it slides.
    #[test]
    fn a_finger_on_a_strip_says_which_part_it_landed_on() {
        let mut p = Pad::default();
        assert_eq!((p.snapshot().landed, p.strips_down()), (None, [false; 2]));
        let on = |p: &Pad| p.snapshot().landed.map(|l| (l.count, l.on.to_string()));
        p.take(touch(1, 30, 20), ms(0));
        assert_eq!(on(&p), Some((1, "left strip, top".into())));
        assert_eq!(p.strips_down(), [true, false]);
        p.take(touch(1, 30, 100), ms(20));
        assert_eq!(on(&p).unwrap().0, 1, "it slides");
        p.take(lift(30, 100), ms(40));
        assert_eq!(p.strips_down(), [false; 2]);
        p.take(touch(1, 450, 269), ms(500));
        assert_eq!(on(&p), Some((2, "right strip, bottom".into())));
        p.take(lift(450, 269), ms(540));
        p.take(touch(1, 100, 100), ms(900));
        p.let_go();
        assert_eq!(
            on(&p).unwrap().0,
            2,
            "a key is none, a cable pulled neither"
        );
    }

    #[test]
    fn every_input_has_its_number() {
        for id in 1..=14u8 {
            let mut p = Pad::default();
            p.take(Message::Button { id, down: true }, ms(0));
            let n = usize::from(id);
            let number = match n {
                1..=6 => 20 + n,
                7 => 8,
                _ => n - 7,
            };
            assert_eq!(down(&p), [number]);
            p.take(Message::Button { id, down: false }, ms(1));
            assert!(down(&p).is_empty());
        }
        for id in 1..=6u8 {
            for right in [false, true] {
                let mut p = Pad::default();
                p.take(Message::Turn { id, right }, ms(0));
                let n = 27 + 2 * (usize::from(id) - 1) + usize::from(right);
                assert_eq!(down(&p), [n]);
            }
        }
        for key in 0..KEYS {
            let (x, y) = key_corner(key);
            for (dx, dy) in [(0, 0), (89, 89)] {
                let mut p = Pad::default();
                p.take(touch(1, x + dx, y + dy), ms(0));
                assert_eq!(down(&p), [key_number(key)]);
            }
        }
        // Ids it doesn't have, the screen's last row and beyond: no panic.
        let mut p = Pad::default();
        for id in [0, 7, 15, 255] {
            p.take(Message::Turn { id, right: true }, ms(0));
        }
        for id in [0, 15, 255] {
            p.take(Message::Button { id, down: true }, ms(0));
        }
        assert!(down(&p).is_empty());
        p.take(touch(1, 100, 270), ms(0));
        assert_eq!(down(&p), [17]);
        assert_eq!(p.snapshot().buttons.len(), usize::from(BUTTONS));
    }

    #[test]
    fn a_finger_keeps_the_key_it_landed_on() {
        let mut p = Pad::default();
        // Slid over the other keys then onto a strip, as fast as the fastest swipe measured (62 pixels a message).
        for (n, x) in (100..=450).step_by(62).enumerate() {
            p.take(touch(1, x, 40), ms(n as u64 * 14));
        }
        assert_eq!(down(&p), [9]);
        assert_eq!(strip(&p, 1), -1.0);
        // A second finger on the same key: the first one up lets it go.
        p.take(touch(2, 110, 50), ms(130));
        assert_eq!(down(&p), [9]);
        p.take(lift(410, 40), ms(140));
        assert!(down(&p).is_empty());
        p.take(lift(110, 50), ms(150));
        assert!(down(&p).is_empty());
    }

    /// The device's own messages under one finger: its number changed five times.
    #[test]
    fn a_number_that_changes_never_leaves_a_key_down() {
        let mut p = Pad::default();
        let touches = [
            (38, 195, 112),
            (46, 197, 117),
            (47, 199, 125),
            (50, 200, 131),
            (51, 200, 133),
            (52, 198, 129),
        ];
        for (n, (mark, x, y)) in (0..).zip(touches) {
            p.take(touch(mark, x, y), ms(n * 14));
            assert_eq!(down(&p), [14]);
        }
        p.take(lift(198, 129), ms(200));
        assert!(down(&p).is_empty());
        // On a strip: still the same finger, no second glide.
        p.take(touch(40, 20, 260), ms(1000));
        p.take(touch(40, 20, 200), ms(1200));
        let before = strip(&p, 0);
        p.take(touch(38, 20, 196), ms(1214));
        assert!(strip(&p, 0) > before, "it follows at once");
    }

    /// A fast slide whose number changes on the way is still one finger: 31, 45 and 62 pixels a message.
    #[test]
    fn a_fast_slide_whose_number_changes_is_one_finger() {
        for step in [12, 28, 31, 45, 62, 90] {
            let mut p = Pad::default();
            let mut x = 70;
            for (n, mark) in (0..).zip([35, 35, 40, 41]) {
                p.take(touch(mark, x, 40), ms(n * 14));
                assert_eq!(down(&p), [9], "{step} pixels a message");
                x += step;
            }
            p.take(lift(x - step, 40), ms(100));
            assert!(down(&p).is_empty(), "{step} pixels a message");
        }
    }

    /// The first finger slid there, then rests: one landing beside it is another, as it always was.
    #[test]
    fn a_finger_that_rests_after_a_slide_isnt_the_next_one() {
        let mut p = Pad::default();
        p.take(touch(35, 70, 40), ms(0));
        p.take(touch(35, 110, 40), ms(14));
        p.take(touch(49, 192, 58), ms(300));
        assert_eq!(down(&p), [9, 10]);
        p.take(lift(192, 58), ms(400));
        assert_eq!(down(&p), [9]);
        p.take(lift(110, 40), ms(500));
        assert!(down(&p).is_empty());
    }

    /// A flick from the very landing whose number changes at once can't be told from two fingers: whatever stayed down goes with
    /// the next tap there, on a key as on a strip.
    #[test]
    fn a_key_left_down_goes_with_the_next_tap_on_it() {
        let mut p = Pad::default();
        p.take(touch(35, 75, 15), ms(0));
        p.take(touch(40, 135, 15), ms(14));
        p.take(lift(135, 15), ms(28));
        // The tap, at the key's other end.
        p.take(touch(50, 140, 80), ms(900));
        assert_eq!(down(&p), [9]);
        p.take(lift(140, 80), ms(950));
        assert!(down(&p).is_empty());
        let mut p = Pad::default();
        p.take(touch(35, 20, 250), ms(0));
        p.take(touch(40, 20, 190), ms(14));
        p.take(lift(20, 190), ms(28));
        p.take(touch(50, 20, 20), ms(900));
        p.take(lift(20, 20), ms(950));
        assert!(p.fingers.is_empty());
    }

    #[test]
    fn two_fingers_are_two_keys() {
        // Keys 1 and 2 together, let go in either order.
        for first_up in [0, 1] {
            let mut p = Pad::default();
            let at = [(109, 63), (192, 58)];
            p.take(touch(35, at[0].0, at[0].1), ms(0));
            p.take(touch(49, at[1].0, at[1].1), ms(2));
            assert_eq!(down(&p), [9, 10]);
            p.take(lift(at[first_up].0, at[first_up].1), ms(300));
            assert_eq!(down(&p), [10 - first_up]);
            p.take(lift(at[1 - first_up].0, at[1 - first_up].1), ms(302));
            assert!(down(&p).is_empty());
        }
        // The same number by chance: two keys far apart, and nothing stays down wherever they are.
        for second in [(357, 64), (192, 58)] {
            let mut p = Pad::default();
            p.take(touch(48, 94, 71), ms(0));
            p.take(touch(48, second.0, second.1), ms(600));
            if second.0 > 300 {
                assert_eq!(down(&p), [9, 12]);
            }
            p.take(lift(94, 71), ms(900));
            p.take(lift(second.0, second.1), ms(950));
            assert!(down(&p).is_empty());
        }
    }

    #[test]
    fn a_strip_starts_at_the_bottom_glides_then_follows() {
        let mut p = Pad::default();
        assert_eq!((strip(&p, 0), strip(&p, 1)), (-1.0, -1.0));
        p.take(touch(1, 20, 0), ms(1000)); // the top
        assert_eq!(strip(&p, 0), -1.0, "no jump");
        assert_eq!(p.next(ms(1000)), Some(ms(1010)));
        p.advance(ms(1075));
        assert!(strip(&p, 0).abs() < 1e-9, "half way");
        p.advance(ms(1150));
        assert_eq!(strip(&p, 0), 1.0);
        assert_eq!(p.next(ms(1150)), None, "nothing left to do");
        // From there, one to one.
        p.take(touch(1, 20, 70), ms(1186));
        p.take(touch(1, 20, 135), ms(1200));
        assert!(strip(&p, 0).abs() < 1e-9);
        p.take(touch(1, 20, 200), ms(1205));
        p.take(touch(1, 20, 269), ms(1210));
        assert_eq!(strip(&p, 0), -1.0);
        p.take(lift(20, 269), ms(1220));
        assert_eq!(strip(&p, 0), -1.0, "it stays where the finger left it");
        assert_eq!(strip(&p, 1), -1.0);
    }

    #[test]
    fn a_tap_on_a_strip_still_glides_there() {
        let mut p = Pad::default();
        p.take(touch(1, 450, 135), ms(0));
        p.take(lift(450, 135), ms(20));
        assert!(strip(&p, 1) < -0.5);
        p.advance(ms(150));
        assert!(strip(&p, 1).abs() < 1e-9);
    }

    /// Plays the pad as its thread does and counts each button's presses.
    fn presses(p: &mut Pad, from: Duration) -> (Vec<usize>, Duration) {
        let (mut now, mut seen, mut was) = (from, Vec::new(), Vec::new());
        loop {
            let held = down(p);
            seen.extend(held.iter().filter(|b| !was.contains(*b)));
            was = held;
            let Some(at) = p.next(now) else {
                return (seen, now);
            };
            now = at;
            p.advance(now);
        }
    }

    #[test]
    fn a_fast_spin_loses_no_click() {
        let mut p = Pad::default();
        // The probe's: 17 clicks, 20 ms apart.
        let right = Message::Turn { id: 1, right: true };
        let (mut seen, mut was) = (0, false);
        for t in 0..340 {
            if t % 20 == 0 {
                p.take(right, ms(t));
            }
            p.advance(ms(t));
            let now = down(&p) == [28];
            seen += usize::from(now && !was);
            was = now;
        }
        let (rest, end) = presses(&mut p, ms(340));
        // The one under way at the cut is counted on both sides, when it is.
        assert_eq!(seen + rest.len() - usize::from(was), 17);
        assert!(end <= ms(860), "all played by {end:?}");
    }

    #[test]
    fn a_turn_the_other_way_drops_the_rest() {
        let mut p = Pad::default();
        for _ in 0..10 {
            p.take(Message::Turn { id: 2, right: true }, ms(0));
        }
        p.take(
            Message::Turn {
                id: 2,
                right: false,
            },
            ms(5),
        );
        // Knob 2 right (30) under way ends, then one left (29).
        assert_eq!(presses(&mut p, ms(5)).0, [30, 29]);
    }

    /// A button's count: its clicks so far, the one it played last.
    fn count(p: &Pad, button: u16) -> (u32, u32) {
        let clicks = p.snapshot().clicks;
        let c = clicks.iter().find(|c| c.button == button).unwrap();
        (c.total, c.played)
    }

    /// The count follows the hand, the presses come after; each press says which click it is.
    #[test]
    fn the_clicks_are_counted_as_they_come() {
        let mut p = Pad::default();
        assert_eq!(p.snapshot().clicks.len(), 12);
        for _ in 0..5 {
            p.take(Message::Turn { id: 1, right: true }, ms(0));
        }
        assert_eq!((count(&p, 28), count(&p, 27)), ((5, 1), (0, 0)));
        p.advance(ms(30));
        p.advance(ms(50));
        assert_eq!(count(&p, 28), (5, 2));
        // The other way: the waiting ones are dropped, not their count; the next press is its own click's.
        let left = Message::Turn {
            id: 1,
            right: false,
        };
        p.take(left, ms(55));
        presses(&mut p, ms(55));
        assert_eq!((count(&p, 28), count(&p, 27)), ((5, 2), (1, 1)));
        p.take(Message::Turn { id: 1, right: true }, ms(500));
        assert_eq!(count(&p, 28), (6, 6));
        // Gone and back: it only grows, nothing left to play.
        p.take(Message::Turn { id: 1, right: true }, ms(501));
        p.let_go();
        assert_eq!((count(&p, 28), count(&p, 27)), ((7, 7), (1, 1)));
    }

    #[test]
    fn gone_lets_everything_go_but_the_strips() {
        let mut p = Pad::default();
        p.take(Message::Button { id: 7, down: true }, ms(0));
        p.take(touch(1, 100, 40), ms(0));
        p.take(touch(2, 20, 0), ms(0));
        for _ in 0..3 {
            p.take(Message::Turn { id: 1, right: true }, ms(0));
        }
        p.advance(ms(75));
        p.let_go();
        assert!(down(&p).is_empty());
        assert_eq!(p.next(ms(75)), None);
        assert!(strip(&p, 0).abs() < 1e-9, "where it was");
        p.advance(ms(500));
        assert!(strip(&p, 0).abs() < 1e-9);
    }
}
