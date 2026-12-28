//! The button setup: how a button action turns its input into presses (DESIGN.md "Composable inputs and
//! actions", "Timing").
//!
//! - **held** (the default): pressed while the input is pressed;
//! - **inverted**: pressed while the input is released, for a switch that rests "on" (EDGE_CASES O7);
//! - **pulse**: a press of fixed length on a change of the input: on press, on release or on both (a click).
//!   Main use: a latching switch driving an in-game toggle that expects a press, both ways (O5, O6);
//! - **toggle**: each press turns the output on, the next one off (O11).
//!
//! Which presses an action reacts to is its [`Press`]: any, short or long (O9, O10). Mode switches use it too.

use std::time::Duration;

use crate::times::{TimeOf, Times};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ButtonSetup {
    /// Pressed while the input is released. Applies before the pulse: "on press" then means "on release of
    /// the physical button".
    pub invert: bool,
    /// None: held, the output follows the input.
    pub pulse: Option<Pulse>,
    /// Each press flips the output, which stays until the next one (never with a pulse).
    pub toggle: bool,
}

/// Which presses of its button an action reacts to (button and mode-switch actions).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Press {
    /// Every press, at once.
    #[default]
    Any,
    /// A press released before this long: a click on the release (O10). None: the default long press.
    Short(Option<Duration>),
    /// A press held this long: from then until the release (O9). None: the default long press.
    Long(Option<Duration>),
}

impl Press {
    /// With its time filled in: the engine's.
    pub fn timed(self, times: &Times) -> Self {
        match self {
            Self::Any => Self::Any,
            Self::Short(t) => Self::Short(Some(times.or(t, TimeOf::LongPress))),
            Self::Long(t) => Self::Long(Some(times.or(t, TimeOf::LongPress))),
        }
    }
}

/// A press's time as filled in ([`Press::timed`]); the app's own for one nobody filled in.
fn threshold(t: Option<Duration>) -> Duration {
    t.unwrap_or(TimeOf::LongPress.built_in())
}

/// What a button did at one step, as one action sees it (its [`Press`] applied).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Edges {
    /// Pressed now, as the action sees it (for a long press: held past the threshold).
    pub on: bool,
    /// Just turned on.
    pub rose: bool,
    /// `rose`, and a real press: not one already held at the start or when the device came back (X8, D17).
    pub rose_real: bool,
    /// Just turned off, by a real change (not the device going or coming back).
    pub fell_real: bool,
    /// A short press just ended (released before the threshold).
    pub short: bool,
    /// For a short press: a real press just ended after the threshold (a cycle's hold, DESIGN.md "The cycle").
    pub long: bool,
}

/// The memory one action keeps about its button, to see presses and how long they last.
#[derive(Debug, Clone, Copy, Default)]
pub struct PressTracker {
    /// The button at the last step; None when it was missing (offline, or before the first step).
    was: Option<bool>,
    /// When the current press started.
    since: Duration,
    /// The current press started by a real change.
    real: bool,
    /// `Edges::on` at the last step.
    on: bool,
    /// The press kind it was last stepped with.
    press: Press,
    /// Its device just came back from a brief dropout: what changed meanwhile is no real change (D16, D17).
    back: bool,
}

impl PressTracker {
    /// The button now (None: missing), at `now`, for an action reacting to `press`.
    pub fn step(&mut self, button: Option<bool>, press: Press, now: Duration) -> Edges {
        let Some(pressed) = button else {
            // Missing: off, and its return is no real change.
            *self = PressTracker::default();
            return Edges::default();
        };
        // The first step, or the one after a brief dropout: nothing it shows is a real change (X8, D17).
        let first = self.was.is_none();
        let quiet = first || std::mem::take(&mut self.back);
        let was = self.was == Some(true);
        if pressed && !was {
            self.since = now;
            self.real = !quiet;
        }
        let held = now.saturating_sub(self.since);
        let on = match press {
            Press::Any => pressed,
            Press::Long(t) => pressed && held >= threshold(t),
            Press::Short(_) => false,
        };
        let short = matches!(press, Press::Short(t) if !pressed && was && self.real && !quiet && held < threshold(t));
        let edges = Edges {
            on,
            rose: on && !self.on,
            rose_real: on && !self.on && self.real,
            fell_real: !on && self.on && !quiet,
            short,
            long: matches!(press, Press::Short(t) if !pressed && was && self.real && !quiet && held >= threshold(t)),
        };
        self.was = Some(pressed);
        self.on = on;
        self.press = press;
        edges
    }

    /// Its device is back from a brief dropout, the state kept meanwhile (D15): at the next step, a button
    /// that didn't change does nothing (D16), and one that did follows, but fires no pulse or toggle (D17).
    pub fn back(&mut self) {
        self.back = true;
    }

    /// When this action's view of the button changes next by itself (a long press reaching its threshold).
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        match self.press {
            Press::Long(t) if self.was == Some(true) && !self.on => {
                Some((self.since + threshold(t)).max(now))
            }
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pulse {
    pub on: PulseOn,
    /// How long each press lasts; a pulse queued behind another one also waits this long after it (O6). None: the default
    /// button press.
    pub length: Option<Duration>,
}

/// Which changes of the input make a pulse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PulseOn {
    Press,
    Release,
    Both,
}

impl PulseOn {
    /// Whether a change of the input to `pressed` makes a pulse.
    pub fn fires(self, pressed: bool) -> bool {
        match self {
            PulseOn::Press => pressed,
            PulseOn::Release => !pressed,
            PulseOn::Both => true,
        }
    }
}

/// The pulses of one action: the one running and the ones queued behind it (O6), by start time.
#[derive(Debug, Clone, Default)]
pub struct PulseTrain {
    length: Duration,
    starts: Vec<Duration>,
}

impl PulseTrain {
    /// A new pulse at `now`, `length` long, or after the last one and a gap as long as a pulse, if one is still going: those
    /// still to come take its length (a default time changed meanwhile).
    pub fn add(&mut self, now: Duration, length: Duration) {
        self.length = length;
        let start = match self.starts.last() {
            Some(&last) => now.max(last + length * 2),
            None => now,
        };
        self.starts.push(start);
    }

    /// Whether the output is pressed at `now`; forgets the pulses that are over.
    pub fn pressed(&mut self, now: Duration) -> bool {
        let length = self.length;
        self.starts.retain(|&s| s + length > now);
        self.starts.first().is_some_and(|&s| s <= now)
    }

    pub fn is_empty(&self) -> bool {
        self.starts.is_empty()
    }

    /// When the output changes next (a pulse starts or ends), if anything is left. A pulse already over is skipped (one
    /// not trimmed yet, its device offline a moment): a past time would wake the engine at once, again and again.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        let &first = self.starts.iter().find(|&&s| s + self.length > now)?;
        Some(if first > now {
            first
        } else {
            first + self.length
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: Duration = Duration::from_millis(1);
    const PULSE: Duration = Duration::from_millis(90);
    const LONG_PRESS: Option<Duration> = Some(Duration::from_millis(300));

    #[test]
    fn a_press_at_the_default_takes_this_pcs_time_and_its_own_stays() {
        let mut times = Times::default();
        times.set(TimeOf::LongPress, 700 * MS);
        assert_eq!(Press::Long(None).timed(&times), Press::Long(Some(700 * MS)));
        assert_eq!(
            Press::Short(LONG_PRESS).timed(&times),
            Press::Short(LONG_PRESS)
        );
    }

    #[test]
    fn a_pulse_lasts_its_length() {
        let mut train = PulseTrain::default();
        train.add(100 * MS, PULSE);
        assert!(train.pressed(100 * MS));
        assert!(train.pressed(189 * MS));
        assert!(!train.pressed(190 * MS));
        assert!(train.is_empty());
    }

    #[test]
    fn a_pulse_during_another_one_is_queued_after_a_gap() {
        let mut train = PulseTrain::default();
        train.add(Duration::ZERO, PULSE);
        train.add(30 * MS, PULSE);
        assert_eq!(train.next_change(30 * MS), Some(90 * MS));
        assert!(!train.pressed(100 * MS), "the gap");
        assert_eq!(train.next_change(100 * MS), Some(180 * MS));
        assert!(train.pressed(180 * MS), "the second press");
        assert!(!train.pressed(270 * MS));
    }

    #[test]
    fn a_pulse_after_the_gap_starts_at_once() {
        let mut train = PulseTrain::default();
        train.add(Duration::ZERO, PULSE);
        assert!(!train.pressed(500 * MS));
        train.add(500 * MS, PULSE);
        assert!(train.pressed(500 * MS));
    }

    #[test]
    fn a_long_press_turns_on_at_its_threshold_and_off_on_release() {
        let long = Press::Long(LONG_PRESS);
        let mut t = PressTracker::default();
        t.step(Some(false), long, Duration::ZERO);
        assert!(!t.step(Some(true), long, 100 * MS).on);
        assert_eq!(t.next_change(100 * MS), Some(400 * MS));
        let e = t.step(Some(true), long, 400 * MS);
        assert!(e.on && e.rose_real);
        assert_eq!(t.next_change(400 * MS), None);
        let e = t.step(Some(false), long, 500 * MS);
        assert!(!e.on && e.fell_real);
    }

    #[test]
    fn a_short_press_ends_on_its_release_and_a_long_one_is_not_short() {
        let short = Press::Short(LONG_PRESS);
        let mut t = PressTracker::default();
        t.step(Some(false), short, Duration::ZERO);
        assert!(
            !t.step(Some(true), short, 100 * MS).on,
            "never on while held"
        );
        assert!(t.step(Some(false), short, 250 * MS).short);
        t.step(Some(true), short, 300 * MS);
        assert!(
            !t.step(Some(false), short, 700 * MS).short,
            "held 400 ms: long"
        );
    }

    #[test]
    fn presses_held_at_the_start_or_on_a_return_are_not_real() {
        let mut t = PressTracker::default();
        let e = t.step(Some(true), Press::Any, Duration::ZERO);
        assert!(
            e.on && e.rose && !e.rose_real,
            "M11: on, but no pulse or toggle (X8)"
        );
        assert_eq!(t.step(None, Press::Any, 10 * MS), Edges::default());
        let e = t.step(Some(true), Press::Any, 20 * MS);
        assert!(e.rose && !e.rose_real, "D17");
        assert!(!t.step(Some(false), Press::Short(LONG_PRESS), 30 * MS).short);
    }
}
