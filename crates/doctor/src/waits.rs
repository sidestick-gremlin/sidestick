//! A wait that keeps coming becomes a finding (DESIGN.md "The doctor", "A wait that keeps coming becomes a finding"):
//! the doctor counts its own waits (vJoy, HidHide or the devices not answering, Windows not listing the devices) from
//! one report to the next, On and Off; past [`Wait::TIMES`] times or [`Wait::SECS`] seconds in a session, an orange
//! card on its line until "Got it" ([`Waits::kept`]). Once its card is up, that wait's own toasts stop ([`Waits::hush`]);
//! the card itself is said once Off, like the dropouts ([`Waits::to_say`]). Pure: the app holds one for the session.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use sidestick_core::check::Check;
use sidestick_core::notice::{Notice, Story};
use sidestick_core::setup::{Change, Problem, Wait};

use crate::report::{Outcome, Report};

/// The waits running in a report: what its checks found now, not what a waiting check carried from before (a
/// carried finding isn't a wait running).
pub fn running(report: &Report) -> BTreeSet<Wait> {
    (report.results.iter())
        .flat_map(|r| match &r.outcome {
            Outcome::Checked(found) => found.as_slice(),
            Outcome::Waits(_) => &[],
        })
        .filter_map(|f| Wait::of(&f.problem))
        .collect()
}

/// The check a wait's card is on: its line (vJoy, HidHide, Devices).
pub fn check_of(wait: Wait) -> Check {
    match wait {
        Wait::VjoyNoAnswer => Check::VjoySteady,
        Wait::HidHideNoAnswer => Check::HidHideSteady,
        Wait::DevicesUnlisted | Wait::DevicesNoAnswer => Check::DevicesSteady,
    }
}

/// A wait that ended: for the session log, so the next read of the logs has numbers to tune [`Wait::TIMES`] and
/// [`Wait::SECS`] with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ended {
    pub wait: Wait,
    pub lasted: Duration,
    pub times: u32,
    pub in_all: Duration,
}

#[derive(Debug, Clone, Default)]
struct Count {
    times: u32,
    /// The ended waits' time, added up.
    in_all: Duration,
    /// Running since.
    since: Option<Instant>,
    /// "Got it" at this many times: cleared until it comes again.
    got_it: Option<u32>,
    /// Said once Off at this many times: said again only when it came again.
    said: u32,
}

impl Count {
    fn card(&self) -> bool {
        let past =
            self.times >= Wait::TIMES || self.in_all >= Duration::from_secs(Wait::SECS.into());
        past && self.got_it.is_none_or(|g| self.times > g)
    }
}

/// The session's waits.
#[derive(Debug, Default)]
pub struct Waits {
    counts: BTreeMap<Wait, Count>,
    /// The stories whose toast is up for a setup finding (its start said): its next turns are said too. By story, as a
    /// toast is: both devices' waits share one, a device's own offline finding on the same check is another.
    started: Vec<Story>,
}

impl Waits {
    pub const fn new() -> Self {
        Self {
            counts: BTreeMap::new(),
            started: Vec::new(),
        }
    }

    /// A report came at `now` with these waits running: each one new is counted, each one gone adds its time.
    pub fn seen(&mut self, running: &BTreeSet<Wait>, now: Instant) -> Vec<Ended> {
        let mut ended = Vec::new();
        for wait in Wait::ALL {
            let c = self.counts.entry(wait).or_default();
            match (c.since, running.contains(&wait)) {
                (None, true) => {
                    c.times += 1;
                    c.since = Some(now);
                }
                (Some(since), false) => {
                    let lasted = now.saturating_duration_since(since);
                    c.in_all += lasted;
                    c.since = None;
                    ended.push(Ended {
                        wait,
                        lasted,
                        times: c.times,
                        in_all: c.in_all,
                    });
                }
                _ => {}
            }
        }
        ended
    }

    /// The waits whose card is up: past the numbers, not "Got it" since (the doctor's facts).
    pub fn kept(&self) -> Vec<(Wait, u32, u32)> {
        (self.counts.iter())
            .filter(|(_, c)| c.card())
            .map(|(&w, c)| (w, c.times, secs(c.in_all)))
            .collect()
    }

    /// "Got it" on its card: cleared until it comes again.
    pub fn got_it(&mut self, wait: Wait) {
        let c = self.counts.entry(wait).or_default();
        c.got_it = Some(c.times);
    }

    /// The doctor's notices, a wait's start left out once its card is up (twenty toasts and a card is noise). A story's
    /// next turns (worse, better, fixed) are said only when its start was: an end out of nowhere would be noise, and an
    /// end left out would leave its toast up.
    pub fn hush(&mut self, notices: Vec<Notice>) -> Vec<Notice> {
        notices
            .into_iter()
            .filter(|n| {
                let (
                    Notice::Setup {
                        problem, change, ..
                    },
                    Some(story),
                ) = (n, n.story())
                else {
                    return true;
                };
                let wait = Wait::of(problem);
                let keep = match (change, wait) {
                    (Change::Found, Some(w)) => !self.counts.get(&w).is_some_and(Count::card),
                    (Change::Found, None) => true,
                    // Its end: only after its start.
                    (Change::Fixed, Some(_)) => self.started.contains(&story),
                    // Worse or better: a turn of a story said, or a start of its own when its card isn't up (a hushed
                    // wait turning into another, red one).
                    (_, Some(w)) => {
                        self.started.contains(&story)
                            || !self.counts.get(&w).is_some_and(Count::card)
                    }
                    (_, None) => true,
                };
                if keep {
                    match change {
                        Change::Found | Change::Worse | Change::Better => {
                            if !self.started.contains(&story) {
                                self.started.push(story);
                            }
                        }
                        Change::Fixed => self.started.retain(|s| *s != story),
                    }
                }
                keep
            })
            .collect()
    }

    /// Once Off: the cards up, each said once, again only when its wait came again.
    pub fn to_say(&mut self) -> Vec<Notice> {
        (self.counts.iter_mut())
            .filter(|(_, c)| c.card() && c.times > c.said)
            .map(|(&wait, c)| {
                c.said = c.times;
                Notice::Setup {
                    check: check_of(wait),
                    problem: Problem::WaitsKeepComing {
                        wait,
                        times: c.times,
                        secs: secs(c.in_all),
                    },
                    level: sidestick_core::level::Level::Orange,
                    change: Change::Found,
                }
            })
            .collect()
    }
}

fn secs(d: Duration) -> u32 {
    u32::try_from(d.as_secs()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, secs: f64) -> Instant {
        start + Duration::from_secs_f64(secs)
    }

    fn set(waits: &[Wait]) -> BTreeSet<Wait> {
        waits.iter().copied().collect()
    }

    fn found(wait: Wait, change: Change) -> Notice {
        Notice::Setup {
            check: Check::VjoyInstalled,
            problem: wait.problem(),
            level: sidestick_core::level::Level::Orange,
            change,
        }
    }

    /// One wait, `lasting` seconds, from `from`.
    fn once(w: &mut Waits, t0: Instant, from: f64, lasting: f64) -> Vec<Ended> {
        w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, from));
        w.seen(&set(&[]), at(t0, from + lasting))
    }

    #[test]
    fn the_third_time_puts_its_card_up() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        once(&mut w, t0, 0.0, 1.0);
        once(&mut w, t0, 10.0, 1.0);
        assert!(w.kept().is_empty(), "twice, 2 s: not yet");
        w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, 20.0));
        assert_eq!(w.kept(), [(Wait::VjoyNoAnswer, 3, 2)], "at its start");
    }

    #[test]
    fn nine_seconds_in_all_put_it_up_at_its_end() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        let ended = once(&mut w, t0, 0.0, 5.0);
        assert_eq!(ended[0].lasted, Duration::from_secs(5));
        w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, 10.0));
        assert!(
            w.kept().is_empty(),
            "5 s, still running: counted at its end"
        );
        let ended = w.seen(&set(&[]), at(t0, 14.5));
        assert_eq!(
            ended,
            [Ended {
                wait: Wait::VjoyNoAnswer,
                lasted: Duration::from_secs_f64(4.5),
                times: 2,
                in_all: Duration::from_secs_f64(9.5),
            }]
        );
        assert_eq!(w.kept(), [(Wait::VjoyNoAnswer, 2, 9)]);
    }

    #[test]
    fn each_wait_counts_on_its_own() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        for k in 0..3 {
            let start = f64::from(k) * 10.0;
            w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, start));
            w.seen(&set(&[Wait::DevicesUnlisted]), at(t0, start + 1.0));
            w.seen(&set(&[]), at(t0, start + 2.0));
        }
        assert_eq!(
            w.kept(),
            [(Wait::VjoyNoAnswer, 3, 3), (Wait::DevicesUnlisted, 3, 3)]
        );
        assert_eq!(check_of(Wait::DevicesUnlisted), Check::DevicesSteady);
    }

    #[test]
    fn got_it_clears_it_until_it_comes_again() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        for k in 0..3 {
            once(&mut w, t0, f64::from(k) * 10.0, 1.0);
        }
        w.got_it(Wait::VjoyNoAnswer);
        assert!(w.kept().is_empty());
        once(&mut w, t0, 40.0, 1.0);
        assert_eq!(
            w.kept(),
            [(Wait::VjoyNoAnswer, 4, 4)],
            "back with the next one"
        );
    }

    #[test]
    fn once_its_card_is_up_its_toasts_stop_and_an_end_follows_its_start() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        let toasts = |w: &mut Waits, change| w.hush(vec![found(Wait::VjoyNoAnswer, change)]).len();
        // Twice: toasted, start and end.
        for k in 0..2 {
            w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, f64::from(k) * 10.0));
            assert_eq!(toasts(&mut w, Change::Found), 1);
            w.seen(&set(&[]), at(t0, f64::from(k) * 10.0 + 1.0));
            assert_eq!(toasts(&mut w, Change::Fixed), 1);
        }
        // The third: its card is up, its start and end say nothing.
        w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, 20.0));
        assert_eq!(toasts(&mut w, Change::Found), 0);
        w.seen(&set(&[]), at(t0, 21.0));
        assert_eq!(toasts(&mut w, Change::Fixed), 0);
        // Another kind of notice goes through.
        assert_eq!(w.hush(vec![Notice::SetupOpen]).len(), 1);
    }

    /// Both devices' waits are one story (their check): a turn into the other wait keeps its toast's story going.
    #[test]
    fn a_devices_wait_turning_into_the_other_keeps_its_story() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        let on = |wait: Wait, change| Notice::Setup {
            check: Check::DevicesOnline,
            problem: wait.problem(),
            level: sidestick_core::level::Level::Red,
            change,
        };
        // "Not answering" kept coming: its card is up.
        for k in 0..3 {
            w.seen(&set(&[Wait::DevicesNoAnswer]), at(t0, f64::from(k) * 10.0));
            w.seen(&set(&[]), at(t0, f64::from(k) * 10.0 + 1.0));
        }
        // "Not listed" (its own card not up) toasts, better into "not answering", then fixed: all said.
        w.seen(&set(&[Wait::DevicesUnlisted]), at(t0, 40.0));
        let said = w.hush(vec![on(Wait::DevicesUnlisted, Change::Found)]);
        assert_eq!(said.len(), 1);
        w.seen(&set(&[Wait::DevicesNoAnswer]), at(t0, 41.0));
        assert_eq!(
            w.hush(vec![on(Wait::DevicesNoAnswer, Change::Better)])
                .len(),
            1,
            "the toast's next turn"
        );
        w.seen(&set(&[]), at(t0, 42.0));
        assert_eq!(
            w.hush(vec![on(Wait::DevicesNoAnswer, Change::Fixed)]).len(),
            1,
            "its end, or the toast stays up"
        );
        // "Not answering" alone, hushed, then worse into "not listed": the red one is said, then its end.
        w.seen(&set(&[Wait::DevicesNoAnswer]), at(t0, 50.0));
        assert!(
            w.hush(vec![on(Wait::DevicesNoAnswer, Change::Found)])
                .is_empty()
        );
        w.seen(&set(&[Wait::DevicesUnlisted]), at(t0, 51.0));
        assert_eq!(
            w.hush(vec![on(Wait::DevicesUnlisted, Change::Worse)]).len(),
            1
        );
        assert_eq!(
            w.hush(vec![on(Wait::DevicesUnlisted, Change::Fixed)]).len(),
            1
        );
    }

    /// A device's own finding on the same check (`DevicesOnline`) is another story: its end doesn't drop the devices'
    /// wait's end.
    #[test]
    fn a_device_s_end_on_the_same_check_keeps_the_wait_s_end() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        let on = |problem, change| Notice::Setup {
            check: Check::DevicesOnline,
            problem,
            level: sidestick_core::level::Level::Red,
            change,
        };
        let offline = || Problem::DeviceOffline {
            device: sidestick_core::input::DeviceId(uuid::Uuid::from_u128(7)),
            required: true,
            doubt: false,
        };
        w.seen(&set(&[Wait::DevicesNoAnswer]), at(t0, 0.0));
        let said = w.hush(vec![
            on(Wait::DevicesNoAnswer.problem(), Change::Found),
            on(offline(), Change::Found),
        ]);
        assert_eq!(said.len(), 2);
        assert_eq!(w.hush(vec![on(offline(), Change::Fixed)]).len(), 1);
        w.seen(&set(&[]), at(t0, 1.0));
        assert_eq!(
            w.hush(vec![on(Wait::DevicesNoAnswer.problem(), Change::Fixed)])
                .len(),
            1,
            "the wait's end, or its toast stays up"
        );
    }

    #[test]
    fn a_card_that_comes_up_at_a_wait_s_end_still_says_that_end() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        w.seen(&set(&[Wait::VjoyNoAnswer]), at(t0, 0.0));
        assert_eq!(
            w.hush(vec![found(Wait::VjoyNoAnswer, Change::Found)]).len(),
            1
        );
        w.seen(&set(&[]), at(t0, 12.0));
        assert_eq!(w.kept().len(), 1, "12 s: the card");
        assert_eq!(
            w.hush(vec![found(Wait::VjoyNoAnswer, Change::Fixed)]).len(),
            1,
            "its toast still ends"
        );
    }

    #[test]
    fn the_card_is_said_once_off_and_again_only_when_it_came_again() {
        let t0 = Instant::now();
        let mut w = Waits::new();
        for k in 0..3 {
            once(&mut w, t0, f64::from(k) * 10.0, 1.0);
        }
        let said = w.to_say();
        assert!(
            matches!(
                &said[..],
                [Notice::Setup {
                    check: Check::VjoySteady,
                    problem: Problem::WaitsKeepComing {
                        wait: Wait::VjoyNoAnswer,
                        times: 3,
                        ..
                    },
                    ..
                }]
            ),
            "{said:?}"
        );
        assert!(w.to_say().is_empty(), "said once");
        once(&mut w, t0, 40.0, 1.0);
        assert_eq!(w.to_say().len(), 1, "again: it came again");
    }
}
