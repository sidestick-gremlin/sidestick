//! The launch's waiter (DESIGN.md "GUI", "Loading at launch"; sketch `docs/gui/spool-up-doctor.html`): the turbine
//! gauge beside one list of status rows, the launch's steps and the doctor's groups merged. Each row lands as its facts
//! come in (the light check's [`sidestick_doctor::landing`]); the gauge follows the rows that landed. They turn one at a time, [`PACE`] apart, in the order they landed. Once
//! all landed, [`TimeOf::StartScreen`] to look ("Click to go on": a click or a key goes on at once). A row past [`SLOW_AFTER`] says
//! what's slow. The start's caps passed (a probe hanging), the rows not in say
//! "still checking" and the hold starts anyway. The first run replays the launch once the opening words close: the
//! rows in the order they landed, a [`BEAT`] each. Pure timing, tested anywhere; drawn in `window.rs`.

use std::time::Duration;

use sidestick_core::times::TimeOf;
use sidestick_doctor::Group;

/// Past this, the line under the gauge says what's slow: it never just spins.
pub const SLOW_AFTER: Duration = Duration::from_secs(5);
/// Live, at most one row turns green per pace, in the order they landed: a slight sequence to follow.
pub const PACE: Duration = Duration::from_millis(150);
/// The first run's replay: one row landing per beat (tuned in testing).
pub const BEAT: Duration = Duration::from_millis(220);

/// One row, in the sketch's display order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Row {
    Devices,
    Vjoy,
    HidHide,
    /// The profile's load and its findings (not a doctor group: the footer's profile part).
    Profile,
    Leds,
    Administrator,
    LastSession,
}

impl Row {
    pub const ALL: [Row; 7] = [
        Row::Devices,
        Row::Vjoy,
        Row::HidHide,
        Row::Profile,
        Row::Leds,
        Row::Administrator,
        Row::LastSession,
    ];

    /// Its doctor group (the profile has none).
    pub fn group(self) -> Option<Group> {
        match self {
            Row::Devices => Some(Group::Devices),
            Row::Vjoy => Some(Group::Vjoy),
            Row::HidHide => Some(Group::HidHide),
            Row::Profile => None,
            Row::Leds => Some(Group::Leds),
            Row::Administrator => Some(Group::Administrator),
            Row::LastSession => Some(Group::LastSession),
        }
    }

    /// The row of a doctor group (the checkup has none at launch).
    pub fn of(group: Group) -> Option<Row> {
        Row::ALL.into_iter().find(|r| r.group() == Some(group))
    }

    /// Its probe runs before the device map's first look is in (the rest wait for it: the profile's load comes
    /// with the first home, the LEDs read the devices).
    pub fn runs_at_once(self) -> bool {
        !matches!(self, Row::Profile | Row::Leds)
    }
}

/// What a row shows now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shown {
    /// Its turn hasn't come (a gray ring).
    Waiting,
    /// Its check runs (a spinner).
    Running,
    /// Its result (a probe past its time limit lands too, as "didn't answer").
    Landed,
}

/// What the controller says so far: the rows landed, in the order they did.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    pub order: Vec<Row>,
    /// The device map's first look is in (or its wait is over).
    pub listed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// The waiter. `slow`: the row past [`SLOW_AFTER`], said under the gauge; `hold`: all in, "Click to go on".
    Waiter { slow: Option<Row>, hold: bool },
    /// Home.
    Ready,
}

/// The waiter's clock. `now` is the window's time since it opened.
#[derive(Debug, Default)]
pub struct Waiter {
    /// The first run's replay: when it started.
    replay_from: Option<Duration>,
    /// How many of the landed rows show landed (in the order they landed), and when the last one turned.
    revealed: usize,
    revealed_at: Option<Duration>,
    /// When everything was in.
    held_at: Option<Duration>,
    done: bool,
}

impl Waiter {
    /// The first run: the opening words just closed, the launch replays from here.
    pub fn replay(&mut self, now: Duration) {
        if self.replay_from.is_none() {
            self.replay_from = Some(now);
            self.revealed = 0;
            self.revealed_at = Some(now);
        }
    }

    pub fn replaying(&self) -> bool {
        self.replay_from.is_some()
    }

    /// One more landed row turns, at most one per [`PACE`] ([`BEAT`] in the first run's replay).
    fn advance(&mut self, now: Duration, landed: usize) {
        let pace = match self.replay_from {
            Some(_) => BEAT,
            None => PACE,
        };
        if self.revealed < landed && self.revealed_at.is_none_or(|t| now >= t + pace) {
            self.revealed += 1;
            // On the pace's own clock, so the frames' timing doesn't stretch it; from now after a pause.
            self.revealed_at = Some(match self.revealed_at {
                Some(t) if now < t + pace * 2 => t + pace,
                _ => now,
            });
        }
    }

    /// Each row as it shows now, in [`Row::ALL`]'s order.
    pub fn rows(&self, p: &Progress) -> [(Row, Shown); 7] {
        let count = self.revealed.min(p.order.len());
        let (shown, pending) = p.order.split_at(count);
        Row::ALL.map(|row| {
            let state = match () {
                _ if shown.contains(&row) => Shown::Landed,
                // Landed, its turn not come: the next one spins; in the replay the others wait theirs.
                _ if pending.first() == Some(&row) => Shown::Running,
                _ if pending.contains(&row) && self.replaying() => Shown::Waiting,
                _ if pending.contains(&row) => Shown::Running,
                _ if self.replaying() && !pending.is_empty() => Shown::Waiting,
                _ if p.listed || row.runs_at_once() => Shown::Running,
                _ => Shown::Waiting,
            };
            (row, state)
        })
    }

    /// The gauge's target: the share of the rows shown landed (0 to 1).
    pub fn target(&self, p: &Progress) -> f32 {
        let landed = (self.rows(p).iter())
            .filter(|(_, s)| *s == Shown::Landed)
            .count();
        landed as f32 / Row::ALL.len() as f32
    }

    /// What to draw. `clicked`: a click or a key this frame; `home_ready`: the first home is built (the profile's
    /// row lands with it, and nothing goes on without it).
    pub fn phase(&mut self, now: Duration, p: &Progress, home_ready: bool, clicked: bool) -> Phase {
        let hold = crate::default_times::of(TimeOf::StartScreen);
        self.phase_held(hold, now, p, home_ready, clicked)
    }

    /// [`Self::phase`], `hold` to look once everything is in.
    fn phase_held(
        &mut self,
        hold: Duration,
        now: Duration,
        p: &Progress,
        home_ready: bool,
        clicked: bool,
    ) -> Phase {
        if self.done {
            return Phase::Ready;
        }
        self.advance(now, p.order.len());
        let rows = self.rows(p);
        let all_in = rows.iter().all(|(_, s)| *s == Shown::Landed);
        let settled = home_ready && all_in;
        if settled {
            self.held_at.get_or_insert(now);
        }
        // Never during the replay (its beats are short), never once all is in.
        let since = now.saturating_sub(self.replay_from.unwrap_or_default());
        let slow = (!settled && since >= SLOW_AFTER)
            .then(|| rows.iter().find(|(_, s)| *s != Shown::Landed).map(|r| r.0))
            .flatten();
        let held = self.held_at.is_some_and(|at| now >= at + hold);
        // A click goes on once all is in: every row always lands, a probe past its limit as "didn't answer",
        // so no click is needed before.
        if held || (clicked && settled) {
            self.done = true;
            return Phase::Ready;
        }
        Phase::Waiter {
            slow,
            hold: settled,
        }
    }
}

/// The gauge's needle and fan, eased towards the rows landed (the sketch's feel: the arc catches up, the fan winds up
/// with it). Only how it moves, never what it says.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Gauge {
    /// The arc, 0 to 1.
    pub shown: f32,
    /// The fan's speed, in turns a second.
    pub speed: f32,
    /// The fan's angle, in turns.
    pub spin: f32,
}

impl Gauge {
    /// `dt` seconds later, aiming at `target`.
    pub fn step(&mut self, target: f32, dt: f32) {
        let dt = dt.clamp(0.0, 0.1);
        self.shown += (target - self.shown) * (1.0 - (-dt * 7.0).exp());
        // Up to ~4.5 turns a second at full speed, as the sketch's 28° a frame.
        self.speed += (target * 4.5 - self.speed) * (1.0 - (-dt * 3.5).exp());
        self.spin = (self.spin + self.speed * dt).fract();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOLD: Duration = TimeOf::StartScreen.built_in();

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    fn progress(order: &[Row], listed: bool) -> Progress {
        Progress {
            order: order.to_vec(),
            listed,
        }
    }

    fn waiting(hold: bool) -> Phase {
        Phase::Waiter { slow: None, hold }
    }

    /// Frames every 16 ms from `from` to `to`, all in and home built; the last phase.
    fn frames(w: &mut Waiter, p: &Progress, from: u64, to: u64) -> Phase {
        let mut last = Phase::Ready;
        for t in (from..=to).step_by(16) {
            last = w.phase(ms(t), p, true, false);
        }
        last
    }

    #[test]
    fn rows_spin_beside_the_listing_then_land() {
        let mut w = Waiter::default();
        let p = progress(&[Row::Administrator], false);
        w.phase(ms(100), &p, false, false);
        let rows = w.rows(&p);
        assert_eq!(rows[0], (Row::Devices, Shown::Running));
        assert_eq!(
            rows[3],
            (Row::Profile, Shown::Waiting),
            "with the first home"
        );
        assert_eq!(rows[4], (Row::Leds, Shown::Waiting), "after the listing");
        assert_eq!(rows[5], (Row::Administrator, Shown::Landed));
        let p = progress(&[Row::Administrator], true);
        assert_eq!(w.rows(&p)[4], (Row::Leds, Shown::Running));
        assert!((w.target(&p) - 1.0 / 7.0).abs() < 1e-6);
    }

    #[test]
    fn rows_landed_together_turn_one_per_pace() {
        let mut w = Waiter::default();
        let p = progress(&[Row::Administrator, Row::LastSession, Row::HidHide], false);
        w.phase(ms(100), &p, false, false);
        let landed = |w: &Waiter| (w.rows(&p).iter()).filter(|r| r.1 == Shown::Landed).count();
        assert_eq!(landed(&w), 1);
        assert_eq!(
            w.rows(&p)[6],
            (Row::LastSession, Shown::Running),
            "its turn next"
        );
        w.phase(ms(249), &p, false, false);
        assert_eq!(landed(&w), 1);
        w.phase(ms(250), &p, false, false);
        assert_eq!(landed(&w), 2);
        w.phase(ms(400), &p, false, false);
        assert_eq!(landed(&w), 3);
    }

    /// Longer, or none at all: home the moment the last row turned, never before.
    #[test]
    fn the_hold_is_the_users() {
        let all = progress(&Row::ALL, true);
        for hold in [0, 5_000] {
            let mut w = Waiter::default();
            let mut at = |t| w.phase_held(ms(hold), ms(t), &all, true, false);
            // Seven rows, one per pace from 300 ms.
            for t in (300..1_200).step_by(150) {
                assert_eq!(at(t), waiting(false), "{hold}: {t}");
            }
            if hold > 0 {
                assert_eq!(at(1_200), waiting(true));
                assert_eq!(at(1_200 + hold - 1), waiting(true));
            }
            assert_eq!(at(1_200 + hold), Phase::Ready, "{hold}");
        }
    }

    #[test]
    fn all_landed_holds_then_goes_home() {
        let mut w = Waiter::default();
        let all = progress(&Row::ALL, true);
        assert_eq!(
            w.phase(ms(300), &all, false, false),
            waiting(false),
            "no home yet"
        );
        // Seven rows, one per pace: the last turns 6 paces after the first.
        assert_eq!(frames(&mut w, &all, 316, 1_190), waiting(false));
        assert_eq!(frames(&mut w, &all, 1_206, 1_206), waiting(true));
        assert_eq!(
            w.phase(ms(1_206) + HOLD - ms(1), &all, true, false),
            waiting(true)
        );
        assert_eq!(w.phase(ms(1_206) + HOLD, &all, true, false), Phase::Ready);
        assert_eq!(
            w.phase(ms(9_000), &progress(&[], false), true, false),
            Phase::Ready
        );
    }

    #[test]
    fn a_click_goes_on_once_all_is_in_never_before() {
        let mut w = Waiter::default();
        let some = progress(&[Row::Vjoy], true);
        assert!(matches!(
            w.phase(ms(500), &some, true, true),
            Phase::Waiter { .. }
        ));
        let all = progress(&Row::ALL, true);
        assert!(
            matches!(w.phase(ms(600), &all, true, true), Phase::Waiter { .. }),
            "not all turned yet"
        );
        frames(&mut w, &all, 616, 1_600);
        assert_eq!(w.phase(ms(1_616), &all, true, true), Phase::Ready);
    }

    #[test]
    fn a_slow_step_says_so() {
        let mut w = Waiter::default();
        let p = progress(&[Row::Vjoy, Row::Administrator, Row::LastSession], false);
        assert_eq!(w.phase(ms(4_999), &p, false, false), waiting(false));
        assert_eq!(
            w.phase(ms(5_000), &p, false, true),
            Phase::Waiter {
                slow: Some(Row::Devices),
                hold: false
            },
            "the click waits for a home to go to"
        );
    }

    #[test]
    fn a_row_not_in_keeps_the_waiter_and_says_so() {
        let mut w = Waiter::default();
        // vJoy hanging: never home before it lands (as "didn't answer" past its limit, the controller's).
        let p = progress(
            &[
                Row::Administrator,
                Row::LastSession,
                Row::HidHide,
                Row::Profile,
            ],
            true,
        );
        assert_eq!(frames(&mut w, &p, 1_300, 4_900), waiting(false));
        assert_eq!(w.rows(&p)[1], (Row::Vjoy, Shown::Running));
        assert_eq!(
            w.phase(ms(5_000), &p, true, true),
            Phase::Waiter {
                slow: Some(Row::Devices),
                hold: false
            }
        );
    }

    #[test]
    fn the_first_run_replays_the_launch_in_its_order() {
        let mut w = Waiter::default();
        let order = [
            Row::Administrator,
            Row::LastSession,
            Row::Vjoy,
            Row::Devices,
            Row::HidHide,
            Row::Leds,
            Row::Profile,
        ];
        let p = progress(&order, true);
        w.replay(ms(10_000));
        w.phase(ms(10_000), &p, true, false);
        let rows = w.rows(&p);
        assert!(rows.contains(&(Row::Administrator, Shown::Running)));
        assert!(rows.contains(&(Row::Vjoy, Shown::Waiting)));
        // Two beats in: two landed, the third spins.
        frames(&mut w, &p, 10_016, 10_016 + 2 * BEAT.as_millis() as u64);
        let rows = w.rows(&p);
        assert!(rows.contains(&(Row::LastSession, Shown::Landed)));
        assert!(rows.contains(&(Row::Vjoy, Shown::Running)));
        let end = 10_000 + 8 * BEAT.as_millis() as u64;
        assert_eq!(
            frames(&mut w, &p, 10_000 + 2 * BEAT.as_millis() as u64, end),
            waiting(true)
        );
        assert_eq!(w.phase(ms(end) + HOLD, &p, true, false), Phase::Ready);
    }

    #[test]
    fn the_gauge_catches_up_and_the_fan_winds_up() {
        let mut g = Gauge::default();
        for _ in 0..120 {
            g.step(1.0, 1.0 / 60.0);
        }
        assert!(g.shown > 0.99 && g.speed > 3.5);
        let before = g;
        g.step(0.5, 0.0);
        assert_eq!(g, before, "no time, no move");
    }
}
