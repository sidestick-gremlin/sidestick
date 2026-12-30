//! LED backends (DESIGN.md "LED control"), one per brand behind [`LedBackend`] ([`crate::brand`] picks it by the
//! device's USB vendor ID), and the [`LedPlanner`] they share: what to send, and when.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::time::Duration;

use sidestick_core::brightness::Level;
use sidestick_core::input::DeviceId;
use sidestick_core::led::{Color, DeviceLed, LedId, LedState};

#[derive(Debug, Clone, PartialEq)]
pub enum LedError {
    /// No such device (unplugged, or not one whose LEDs we know).
    NotFound,
    /// Windows refused the report: the device is gone, or its firmware doesn't take it.
    Refused(String),
    /// An LED of another brand than the device's.
    WrongBrand(LedId),
}

impl fmt::Display for LedError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LedError::NotFound => write!(f, "device not found"),
            LedError::Refused(e) => write!(f, "the device refused the LED report ({e})"),
            LedError::WrongBrand(led) => write!(f, "LED {led} is another brand's"),
        }
    }
}

impl std::error::Error for LedError {}

/// Something that sets the LEDs of one device.
pub trait LedBackend {
    /// Sets these LEDs, all at once where the device can; the others stay as they are.
    fn set(&mut self, changes: &[(LedId, Color)]) -> Result<(), LedError>;

    /// Every LED back to the device's own default.
    fn reset(&mut self) -> Result<(), LedError>;
}

/// What the LED thread sends, worked out from the engine's outputs and the baselines (DESIGN.md "LED
/// control"): the color each LED should show now, and only what changed since the last write, per device.
/// Pure (no thread, no device): the LED thread drives it.
///
/// An LED shows, in order: what the engine says (an action's color or `off` color), else its baseline,
/// else nothing is sent while no action ever drove it (left as the device has it), and off once one did (G6).
#[derive(Debug, Default)]
pub struct LedPlanner {
    baseline: BTreeMap<DeviceLed, Color>,
    /// What each LED shows, and since when (a blink keeps its rhythm while its state doesn't change).
    wanted: BTreeMap<DeviceLed, (LedState, Duration)>,
    /// What each LED was last sent.
    sent: BTreeMap<DeviceLed, Color>,
    /// The LEDs an action drove at some point: off, not left alone, when nothing drives them any more.
    driven: BTreeSet<DeviceLed>,
    /// What's under an LED that blinks with no second-half color of its own (the engine's `led_under`): shown in
    /// that half before its baseline.
    under: BTreeMap<DeviceLed, Color>,
    /// What an app signal covers, with its start: what the signal's blink shows in its other half ([`LedPlanner::cover_with`]).
    covered: BTreeMap<DeviceLed, (LedState, Duration)>,
    /// The cockpit's brightness (DESIGN.md "Brightness"), applied last, to the LEDs that follow it.
    level: Level,
}

impl LedPlanner {
    pub fn new(baseline: BTreeMap<DeviceLed, Color>) -> Self {
        let mut planner = Self {
            baseline,
            ..Self::default()
        };
        planner.update(
            &BTreeMap::new(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            Duration::ZERO,
        );
        planner
    }

    /// The engine's latest LED outputs (`Outputs::leds`), at `now`. LEDs missing from it (another profile)
    /// count as not driven. `since`: when an action's look started, on this clock (`Outputs::led_since`): a blink
    /// or a sequence counts from there, so a whole action plays in step (G15); the others from when they changed.
    /// `under`: what a blink's second half shows (DESIGN.md "The LED canvas", point 16).
    pub fn update(
        &mut self,
        leds: &BTreeMap<DeviceLed, Option<LedState>>,
        since: &BTreeMap<DeviceLed, Duration>,
        under: &BTreeMap<DeviceLed, Color>,
        now: Duration,
    ) {
        self.under.clone_from(under);
        for (&led, state) in leds {
            if state.is_some() {
                self.driven.insert(led);
            }
        }
        let all: BTreeSet<DeviceLed> = self
            .baseline
            .keys()
            .chain(&self.driven)
            .chain(leds.keys())
            .copied()
            .collect();
        for led in all {
            let state = match leds.get(&led).cloned().flatten() {
                Some(s) => Some(s),
                None => match self.baseline.get(&led) {
                    Some(&c) => Some(LedState::Solid(c)),
                    None => self
                        .driven
                        .contains(&led)
                        .then_some(LedState::Solid(Color::OFF)),
                },
            };
            match state {
                Some(s) => {
                    let given = since.get(&led).copied();
                    let same = self
                        .wanted
                        .get(&led)
                        .is_some_and(|(old, t)| *old == s && given.is_none_or(|g| g == *t));
                    if !same {
                        self.wanted.insert(led, (s, given.unwrap_or(now)));
                    }
                }
                None => {
                    self.wanted.remove(&led);
                }
            }
        }
    }

    /// The looks an app signal covers from now on: a blink of its own shows their color in its other half, a blink under it its
    /// lit one (the two in step would hide it), a sequence the step it's at.
    pub fn cover_with(&mut self, covered: BTreeMap<DeviceLed, (LedState, Duration)>) {
        self.covered = covered;
    }

    /// The cockpit's brightness from now on: the next [`LedPlanner::changes`] sends each LED that follows it and shows
    /// something else for it, no other.
    pub fn set_level(&mut self, level: Level) {
        self.level = level;
    }

    /// The colors to send now, per device: only LEDs whose color changed since they were last sent. They
    /// count as sent; a device that refused them gets [`LedPlanner::resend`].
    pub fn changes(&mut self, now: Duration) -> BTreeMap<DeviceId, Vec<(LedId, Color)>> {
        let mut out: BTreeMap<DeviceId, Vec<(LedId, Color)>> = BTreeMap::new();
        for (&led, (state, since)) in &self.wanted {
            let covered = (self.covered.get(&led))
                .map(|(state, since)| state.own_color_at(now.saturating_sub(*since)));
            let fallback = covered
                .or_else(|| self.under.get(&led).copied())
                .or_else(|| self.baseline.get(&led).copied())
                .unwrap_or(Color::OFF);
            let color = state.color_at(now.saturating_sub(*since), fallback);
            let color = match crate::brand::least(led.led) {
                Some(least) => self.level.apply(color, least),
                None => color,
            };
            if self.sent.get(&led) != Some(&color) {
                self.sent.insert(led, color);
                out.entry(led.device).or_default().push((led.led, color));
            }
        }
        out
    }

    /// When an LED changes next by itself (a blink), so the LED thread wakes in time.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        (self.wanted.values().chain(self.covered.values()))
            .filter_map(|(state, since)| {
                let since = *since;
                state
                    .next_change(now.saturating_sub(since))
                    .map(|d| since + d)
            })
            .min()
    }

    /// A new baseline (the device's own colors edited while On): shown from the next [`LedPlanner::update`]. An LED it
    /// no longer lists that no action ever drove is left alone again ([`LedPlanner::forget`]); returned, so the LED
    /// thread hands its device back to its own colors.
    pub fn set_baseline(&mut self, baseline: BTreeMap<DeviceLed, Color>) -> Vec<DeviceLed> {
        let gone: Vec<DeviceLed> = (self.baseline.keys())
            .filter(|l| !baseline.contains_key(l) && !self.driven.contains(l))
            .copied()
            .collect();
        for &led in &gone {
            self.forget(led);
        }
        self.baseline = baseline;
        gone
    }

    /// The device didn't get its LEDs (gone, or it came back, G4): everything of it is sent again next time.
    pub fn resend(&mut self, device: DeviceId) {
        self.sent.retain(|led, _| led.device != device);
    }

    /// The LED canvas's cover left an LED nothing else drives (DESIGN.md "The LED canvas", point 9): it's left
    /// alone again, as if never driven (the LED thread hands its device back to its own colors, then sends the
    /// rest again).
    pub fn forget(&mut self, led: DeviceLed) {
        self.driven.remove(&led);
        self.wanted.remove(&led);
        self.sent.remove(&led);
    }

    /// A device left alone again, all its LEDs (it left the active profile): as if never driven.
    pub fn forget_device(&mut self, device: DeviceId) {
        self.driven.retain(|l| l.device != device);
        self.wanted.retain(|l, _| l.device != device);
        self.sent.retain(|l, _| l.device != device);
        self.baseline.retain(|l, _| l.device != device);
        self.covered.retain(|l, _| l.device != device);
    }

    /// The devices with LEDs to show: the ones the LED thread needs open.
    pub fn devices(&self) -> BTreeSet<DeviceId> {
        self.wanted.keys().map(|l| l.device).collect()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::times::Period;

    fn device_led(device: u128, s: &str) -> DeviceLed {
        DeviceLed {
            device: DeviceId(uuid::Uuid::from_u128(device)),
            led: s.parse().unwrap(),
        }
    }

    /// A signal's blink: what it covers in its other half, the step a sequence is at, its device's own color under nothing.
    #[test]
    fn a_signals_blink_shows_what_it_covers() {
        use sidestick_core::led::{LedSequence, LedStep};
        let ms = Duration::from_millis;
        let (red, green, orange) = (
            Color::rgb(255, 0, 0),
            Color::rgb(0, 255, 0),
            Color::rgb(170, 85, 0),
        );
        let (gear, blinks, own) = (
            device_led(1, "onboard:1"),
            device_led(1, "onboard:2"),
            device_led(1, "onboard:3"),
        );
        let blink = |color, length| LedState::Blink {
            color,
            period: Period::Own(ms(length)),
            between: None,
        };
        let step = |color, length| LedStep {
            show: LedState::Solid(color),
            length,
        };
        let going_down = LedState::Sequence(std::sync::Arc::new(LedSequence {
            name: String::new(),
            steps: vec![step(red, Some(ms(700))), step(green, None)],
        }));
        let mut p = LedPlanner::new([(own, green)].into());
        let signal = [gear, blinks, own].map(|l| (l, Some(blink(orange, 1000))));
        p.update(&signal.into(), &BTreeMap::new(), &BTreeMap::new(), ms(0));
        p.cover_with(
            [
                (gear, (going_down, ms(0))),
                (blinks, (blink(red, 1000), ms(0))),
            ]
            .into(),
        );
        let first = p.changes(ms(0));
        assert!(first[&gear.device].iter().all(|(_, c)| *c == orange));
        assert_eq!(p.next_change(ms(10)), Some(ms(500)));
        let half = p.changes(ms(500));
        assert_eq!(
            half[&gear.device],
            [(gear.led, red), (blinks.led, red), (own.led, green)]
        );
        // The gear is down meanwhile: seen as it comes, not at the next blink.
        assert_eq!(p.next_change(ms(510)), Some(ms(700)));
        assert_eq!(p.changes(ms(700))[&gear.device], [(gear.led, green)]);
        assert!(
            p.changes(ms(1000))[&gear.device]
                .iter()
                .all(|(_, c)| *c == orange)
        );
    }

    /// The level applies last (point 4) to the LEDs that follow it, and a new one sends those only.
    #[test]
    fn the_brightness_scales_the_leds_that_follow_and_sends_only_those() {
        let red = Color::rgb(255, 0, 0);
        let white = Color::rgb(255, 255, 255);
        let (virpil, round, dark) = (
            device_led(1, "onboard:1"),
            device_led(2, "round:3"),
            device_led(2, "round:4"),
        );
        let (bar, player) = (device_led(3, "lightbar"), device_led(3, "player:1"));
        let baseline = [
            (virpil, red),
            (round, red),
            (dark, Color::OFF),
            (bar, red),
            (player, white),
        ];
        let mut p = LedPlanner::new(baseline.into());
        p.set_level(Level::from(5));
        let half = Color::rgb(128, 0, 0);
        let first = p.changes(Duration::ZERO);
        assert_eq!(first[&virpil.device], [(virpil.led, red)]);
        assert_eq!(
            first[&round.device],
            [(round.led, half), (dark.led, Color::OFF)]
        );
        assert_eq!(
            first[&bar.device],
            [(bar.led, half), (player.led, white)],
            "a player LED is on or off"
        );
        assert!(p.changes(Duration::ZERO).is_empty());
        p.set_level(Level::FULL);
        let after = p.changes(Duration::ZERO);
        let sent: Vec<_> = after.values().flatten().copied().collect();
        assert_eq!(sent, [(round.led, red), (bar.led, red)]);
    }

    #[test]
    fn a_new_baseline_shows_and_one_left_out_is_handed_back() {
        let green = Color::rgb(0, 255, 0);
        let red = Color::rgb(255, 0, 0);
        let (l1, l2, l3) = (
            device_led(1, "onboard:1"),
            device_led(1, "onboard:2"),
            device_led(1, "onboard:3"),
        );
        let mut p = LedPlanner::new([(l1, green), (l2, green)].into());
        let _ = p.changes(Duration::ZERO);
        // LED 2 driven once: off when it leaves the baseline, not handed back.
        p.update(
            &[(l2, Some(LedState::Solid(red)))].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            Duration::ZERO,
        );
        p.update(
            &[(l2, None)].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            Duration::ZERO,
        );
        let _ = p.changes(Duration::ZERO);
        let gone = p.set_baseline([(l1, red), (l3, green)].into());
        assert_eq!(
            gone,
            Vec::<DeviceLed>::new(),
            "LED 2 was driven: it goes off"
        );
        p.update(
            &[(l2, None)].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            Duration::ZERO,
        );
        let ch = &p.changes(Duration::ZERO)[&l1.device];
        assert!(ch.contains(&(l1.led, red)) && ch.contains(&(l3.led, green)));
        assert!(ch.contains(&(l2.led, Color::OFF)));
        // LED 3 never driven, left out: handed back.
        assert_eq!(p.set_baseline([(l1, red)].into()), vec![l3]);
    }

    #[test]
    fn the_planner_sends_the_baseline_then_only_changes() {
        let green = Color::rgb(0, 255, 0);
        let red = Color::rgb(255, 0, 0);
        let (l1, l2, l3) = (
            device_led(1, "onboard:1"),
            device_led(1, "onboard:2"),
            device_led(2, "onboard:1"),
        );
        let ms = Duration::from_millis;
        let mut p = LedPlanner::new([(l1, green)].into());
        let first = p.changes(ms(0));
        assert_eq!(
            first.len(),
            1,
            "only the baseline: LED 2 and the other device are left alone"
        );
        assert_eq!(first[&l1.device], vec![(l1.led, green)]);
        assert!(p.changes(ms(1)).is_empty(), "nothing changed");

        // The engine drives LED 1 red and LED 2 (no baseline) red, on one device: one list, one write.
        p.update(
            &[
                (l1, Some(LedState::Solid(red))),
                (l2, Some(LedState::Solid(red))),
            ]
            .into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(10),
        );
        let c = p.changes(ms(10));
        assert_eq!(c[&l1.device], vec![(l1.led, red), (l2.led, red)]);
        // Released: LED 1 back to its baseline, LED 2 (driven once, no baseline) off.
        p.update(
            &[(l1, None), (l2, None)].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(20),
        );
        let c = p.changes(ms(20));
        assert_eq!(c[&l1.device], vec![(l1.led, green), (l2.led, Color::OFF)]);
        // An LED of another profile, not in the outputs any more: like released. The third LED was never
        // driven: still nothing.
        p.update(&BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), ms(30));
        assert!(p.changes(ms(30)).is_empty());
        assert!(!p.devices().contains(&l3.device));
    }

    #[test]
    fn the_planner_times_blinks_and_resends_to_a_device_back() {
        let red = Color::rgb(255, 0, 0);
        let l1 = device_led(1, "onboard:1");
        let ms = Duration::from_millis;
        let mut p = LedPlanner::new(BTreeMap::new());
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(ms(400)),
            between: None,
        };
        p.update(
            &[(l1, Some(blink.clone()))].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(100),
        );
        assert_eq!(p.changes(ms(100))[&l1.device], vec![(l1.led, red)]);
        assert_eq!(p.next_change(ms(100)), Some(ms(300)));
        // The same state again doesn't restart the blink.
        p.update(
            &[(l1, Some(blink))].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(250),
        );
        assert!(p.changes(ms(250)).is_empty());
        assert_eq!(p.changes(ms(300))[&l1.device], vec![(l1.led, Color::OFF)]);
        assert_eq!(p.next_change(ms(300)), Some(ms(500)));
        // The device came back (G4): its LEDs are sent again.
        p.resend(l1.device);
        assert_eq!(p.changes(ms(310))[&l1.device], vec![(l1.led, Color::OFF)]);
    }

    #[test]
    fn an_led_given_its_actions_start_blinks_in_step_with_its_list() {
        // G14: LEDs 1 and 2 blink from 0 (400 ms: red the first half); LED 2 covered at 100, back at 300.
        let red = Color::rgb(255, 0, 0);
        let white = Color::rgb(255, 255, 255);
        let (l1, l2) = (device_led(1, "onboard:1"), device_led(1, "onboard:2"));
        let ms = Duration::from_millis;
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(ms(400)),
            between: None,
        };
        let since: BTreeMap<_, _> = [(l1, ms(0)), (l2, ms(0))].into();
        let mut p = LedPlanner::new(BTreeMap::new());
        p.update(
            &[(l1, Some(blink.clone())), (l2, Some(blink.clone()))].into(),
            &since,
            &BTreeMap::new(),
            ms(0),
        );
        p.changes(ms(0));
        p.update(
            &[
                (l1, Some(blink.clone())),
                (l2, Some(LedState::Solid(white))),
            ]
            .into(),
            &[(l1, ms(0)), (l2, ms(100))].into(),
            &BTreeMap::new(),
            ms(100),
        );
        p.changes(ms(100));
        p.update(
            &[(l1, Some(blink.clone())), (l2, Some(blink))].into(),
            &since,
            &BTreeMap::new(),
            ms(300),
        );
        // At 300 the list is in its second half (off): LED 2 too, not red as if it started again.
        assert_eq!(
            p.changes(ms(300))[&l2.device],
            vec![(l1.led, Color::OFF), (l2.led, Color::OFF)]
        );
        let at_400 = p.changes(ms(400));
        assert_eq!(
            at_400[&l1.device],
            vec![(l1.led, red), (l2.led, red)],
            "both, in step"
        );
    }

    #[test]
    fn a_blinks_second_half_shows_what_is_under_before_the_baseline() {
        let (red, yellow, green) = (
            Color::rgb(255, 0, 0),
            Color::rgb(255, 255, 0),
            Color::rgb(0, 255, 0),
        );
        let l1 = device_led(1, "onboard:1");
        let ms = Duration::from_millis;
        let mut p = LedPlanner::new([(l1, yellow)].into());
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(ms(400)),
            between: None,
        };
        p.update(
            &[(l1, Some(blink))].into(),
            &BTreeMap::new(),
            &[(l1, green)].into(),
            ms(0),
        );
        assert_eq!(p.changes(ms(0))[&l1.device], vec![(l1.led, red)]);
        assert_eq!(
            p.changes(ms(200))[&l1.device],
            vec![(l1.led, green)],
            "the mode's, not the device's"
        );
    }

    #[test]
    fn a_blinks_second_half_shows_the_baseline() {
        let (red, yellow) = (Color::rgb(255, 0, 0), Color::rgb(255, 255, 0));
        let l1 = device_led(1, "onboard:1");
        let ms = Duration::from_millis;
        let mut p = LedPlanner::new([(l1, yellow)].into());
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(ms(400)),
            between: None,
        };
        p.update(
            &[(l1, Some(blink))].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(0),
        );
        assert_eq!(p.changes(ms(0))[&l1.device], vec![(l1.led, red)]);
        assert_eq!(p.changes(ms(200))[&l1.device], vec![(l1.led, yellow)]);
    }

    #[test]
    fn a_forgotten_led_is_left_alone_again() {
        let ms = Duration::from_millis;
        let l1 = DeviceLed {
            device: DeviceId(uuid::Uuid::from_u128(1)),
            led: "onboard:1".parse().unwrap(),
        };
        let mut p = LedPlanner::new(BTreeMap::new());
        p.update(
            &[(l1, Some(LedState::Solid(Color::rgb(255, 0, 0))))].into(),
            &BTreeMap::new(),
            &BTreeMap::new(),
            ms(0),
        );
        assert_eq!(p.changes(ms(0)).len(), 1);
        p.forget(l1);
        // Not sent off (G6) any more: nothing drives it.
        p.update(&BTreeMap::new(), &BTreeMap::new(), &BTreeMap::new(), ms(1));
        assert!(p.changes(ms(1)).is_empty());
        assert!(p.devices().is_empty());
    }
}
