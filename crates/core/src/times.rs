//! The default times: how long a press, a wait, a blink… lasts when its action doesn't say. This PC's, not a profile's:
//! `settings.toml`, `[times]` (DESIGN.md "Default times").
//!
//! An action at the default holds no time of its own (`None`, [`Period::Slow`]…), so it follows a change of the setting. The
//! evaluator gets this PC's times ([`crate::eval::Evaluator::set_times`]) and fills them in as it prepares or plays; a
//! place nobody gave any falls back to the app's own ([`Times::default`]).

use std::collections::BTreeMap;
use std::ops::RangeInclusive;
use std::time::Duration;

use serde::Deserialize;

use crate::limits;

/// One of the default times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TimeOf {
    /// A pulse, a short press's click, and the gap before the next queued one (O5, O6, O10).
    ButtonPress,
    /// How long a press must last to be long; a short one is released before (O9).
    LongPress,
    /// A macro step's tap (a cycle's row too) and the release after it.
    MacroTap,
    MacroWait,
    /// From the start of a macro's run to the start of the next.
    MacroRepeat,
    LedWait,
    /// Holding a cycle's button this long re-arms its first row (O13).
    CycleReset,
    /// A Loupedeck strip's part stays this long after its last change.
    Strip,
    /// An axis's smoothing, switched on.
    Smoothing,
    SlowBlink,
    FastBlink,
    /// An axis output going from one mapping's value to the next one's (C2, C12).
    Handover,
    /// A "Step" held down: before it repeats, then between two.
    StepPause,
    StepEvery,
    /// Between two levels of a "Brightness" held down.
    BrightnessEvery,
    /// How long the start screen stays once every check is in. The window's, no action's.
    StartScreen,
}

impl TimeOf {
    pub const ALL: [Self; 16] = [
        Self::ButtonPress,
        Self::LongPress,
        Self::MacroTap,
        Self::MacroWait,
        Self::MacroRepeat,
        Self::LedWait,
        Self::CycleReset,
        Self::Strip,
        Self::Smoothing,
        Self::SlowBlink,
        Self::FastBlink,
        Self::Handover,
        Self::StepPause,
        Self::StepEvery,
        Self::BrightnessEvery,
        Self::StartScreen,
    ];

    /// Its key in `settings.toml`, `[times]`: in milliseconds.
    pub const fn key(self) -> &'static str {
        match self {
            Self::ButtonPress => "button_press_ms",
            Self::LongPress => "long_press_ms",
            Self::MacroTap => "macro_tap_ms",
            Self::MacroWait => "macro_wait_ms",
            Self::MacroRepeat => "macro_repeat_ms",
            Self::LedWait => "led_wait_ms",
            Self::CycleReset => "cycle_reset_ms",
            Self::Strip => "strip_ms",
            Self::Smoothing => "smoothing_ms",
            Self::SlowBlink => "slow_blink_ms",
            Self::FastBlink => "fast_blink_ms",
            Self::Handover => "axis_handover_ms",
            Self::StepPause => "step_pause_ms",
            Self::StepEvery => "step_every_ms",
            Self::BrightnessEvery => "brightness_every_ms",
            Self::StartScreen => "start_screen_ms",
        }
    }

    /// The app's own, until the user sets another.
    pub const fn built_in(self) -> Duration {
        Duration::from_millis(match self {
            Self::ButtonPress | Self::MacroTap => 90,
            Self::LongPress => 300,
            Self::MacroWait => 200,
            Self::MacroRepeat => 500,
            Self::LedWait | Self::SlowBlink => 1000,
            Self::CycleReset => 600,
            Self::Strip => 1500,
            Self::Smoothing | Self::Handover => 150,
            Self::FastBlink | Self::StepPause => 400,
            Self::StepEvery => 100,
            Self::BrightnessEvery => 200,
            Self::StartScreen => 2100,
        })
    }

    /// What it can be, in milliseconds: never what an action's own time couldn't.
    pub const fn range_ms(self) -> RangeInclusive<u64> {
        match self {
            Self::ButtonPress | Self::MacroTap => limits::TAP_HOLD_MS,
            Self::LongPress | Self::CycleReset => 100..=10_000,
            Self::MacroWait => limits::MACRO_WAIT_MS,
            Self::MacroRepeat => limits::REPEAT_EVERY_MS,
            Self::LedWait => limits::LED_WAIT_MS,
            Self::Strip => limits::STRIP_MS,
            Self::Smoothing | Self::Handover => 10..=1000,
            Self::SlowBlink | Self::FastBlink => 100..=10_000,
            Self::StepPause | Self::BrightnessEvery => 50..=5000,
            Self::StepEvery => 20..=5000,
            // Never so short that the last row's green isn't seen.
            Self::StartScreen => 1200..=10_000,
        }
    }
}

/// This PC's default times, every one within its range.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(try_from = "BTreeMap<String, u64>")]
pub struct Times([Duration; TimeOf::ALL.len()]);

impl Default for Times {
    fn default() -> Self {
        Self(TimeOf::ALL.map(TimeOf::built_in))
    }
}

impl TryFrom<BTreeMap<String, u64>> for Times {
    type Error = String;

    /// A time out of its range is kept within it, as the scale and the brightness; an unknown one is a mistake.
    fn try_from(read: BTreeMap<String, u64>) -> Result<Self, String> {
        let mut times = Self::default();
        for (key, ms) in read {
            let Some(of) = TimeOf::ALL.into_iter().find(|t| t.key() == key) else {
                return Err(format!("`{key}` isn't one of the default times"));
            };
            times.set(of, Duration::from_millis(ms));
        }
        Ok(times)
    }
}

impl Times {
    pub fn get(&self, of: TimeOf) -> Duration {
        self.0[of as usize]
    }

    /// Sets one, kept within its range.
    pub fn set(&mut self, of: TimeOf, time: Duration) {
        let range = of.range_ms();
        let ms = u64::try_from(time.as_millis()).unwrap_or(u64::MAX);
        self.0[of as usize] = Duration::from_millis(ms.clamp(*range.start(), *range.end()));
    }

    /// Those that aren't as in `before`: what a change of the settings writes, so a line of the file the app hasn't read
    /// yet stays.
    pub fn changed_from(&self, before: &Self) -> Vec<(TimeOf, Duration)> {
        (TimeOf::ALL.into_iter())
            .filter(|of| self.get(*of) != before.get(*of))
            .map(|of| (of, self.get(of)))
            .collect()
    }

    /// An action's own time, else the default.
    pub fn or(&self, own: Option<Duration>, of: TimeOf) -> Duration {
        own.unwrap_or_else(|| self.get(of))
    }
}

/// How long one blink lasts, on and off: one of the two everybody shares, or its own (written by hand).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Period {
    Slow,
    Fast,
    Own(Duration),
}

impl Period {
    pub fn length(self, times: &Times) -> Duration {
        match self {
            Self::Slow => times.get(TimeOf::SlowBlink),
            Self::Fast => times.get(TimeOf::FastBlink),
            Self::Own(d) => d,
        }
    }

    /// Its length filled in: the default times' part is over.
    pub fn timed(self, times: &Times) -> Self {
        Self::Own(self.length(times))
    }

    /// Its length as filled in; the app's own for one nobody filled in.
    pub fn now(self) -> Duration {
        match self {
            Self::Slow => TimeOf::SlowBlink.built_in(),
            Self::Fast => TimeOf::FastBlink.built_in(),
            Self::Own(d) => d,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_time_sits_at_its_place_and_the_apps_own_is_in_its_range() {
        for (i, of) in TimeOf::ALL.into_iter().enumerate() {
            assert_eq!(of as usize, i, "{of:?}");
            let ms = of.built_in().as_millis() as u64;
            assert!(of.range_ms().contains(&ms), "{of:?}");
            assert_eq!(Times::default().get(of), of.built_in());
        }
    }

    #[test]
    fn only_what_changed_is_said() {
        let mut before = Times::default();
        before.set(TimeOf::Handover, Duration::from_millis(300));
        let mut after = before;
        assert_eq!(after.changed_from(&before), []);
        after.set(TimeOf::LongPress, Duration::from_millis(450));
        let long = (TimeOf::LongPress, Duration::from_millis(450));
        assert_eq!(after.changed_from(&before), [long]);
        // Back to the app's own is a change too.
        let back = (TimeOf::LongPress, TimeOf::LongPress.built_in());
        assert_eq!(before.changed_from(&after), [back]);
    }

    #[test]
    fn a_time_out_of_its_range_is_kept_within_it() {
        let mut t = Times::default();
        t.set(TimeOf::Strip, Duration::from_millis(1));
        assert_eq!(t.get(TimeOf::Strip), Duration::from_millis(500));
        t.set(TimeOf::Strip, Duration::MAX);
        assert_eq!(t.get(TimeOf::Strip), Duration::from_secs(60));
        // A 0 kept from when the start screen could be skipped.
        let read = Times::try_from(BTreeMap::from([("start_screen_ms".to_string(), 0)])).unwrap();
        assert_eq!(read.get(TimeOf::StartScreen), Duration::from_millis(1200));
    }
}
