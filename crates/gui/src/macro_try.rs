//! "▶ Try it" in the macro editor (DESIGN.md "The stack editor", point 9; sketch `docs/gui/macro-editor.html`): a dry
//! run, nothing sent anywhere. Each step lights up in its own time: a tap for its hold and its release gap, a wait for
//! its length, a "held while" group while its steps run. One run (the repeat is the button's, not the macro's). The
//! window asks what's lit each frame; this works out when each row starts and ends, from the same times the engine
//! plays ([`sidestick_core::macros`]).

use std::time::Duration;

use sidestick_core::macros::Step;
use sidestick_core::times::{TimeOf, Times};

/// One row's time in the run: its path in the tree (the groups' places from the top, then its own), when it lights
/// up and when it goes dark.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Span {
    pub path: Vec<usize>,
    pub start: Duration,
    pub end: Duration,
}

/// A dry run under way: the rows' times and when it started (the window's clock).
#[derive(Debug, Clone)]
pub struct TryRun {
    spans: Vec<Span>,
    length: Duration,
    started: Duration,
}

impl TryRun {
    /// `times`: this PC's defaults, what a step at its default takes.
    pub fn new(steps: &[Step], now: Duration, times: &Times) -> Self {
        let mut spans = Vec::new();
        let length = timeline(steps, &mut Vec::new(), Duration::ZERO, &mut spans, times);
        Self {
            spans,
            length,
            started: now,
        }
    }

    /// The rows lit `now`: a step and the groups around it.
    pub fn lit(&self, now: Duration) -> Vec<Vec<usize>> {
        let at = now.saturating_sub(self.started);
        (self.spans.iter())
            .filter(|s| s.start <= at && at < s.end)
            .map(|s| s.path.clone())
            .collect()
    }

    /// Played to its end.
    pub fn over(&self, now: Duration) -> bool {
        now.saturating_sub(self.started) >= self.length
    }
}

/// The rows' spans from `start`, in the tree's order; the time the steps take.
fn timeline(
    steps: &[Step],
    path: &mut Vec<usize>,
    start: Duration,
    out: &mut Vec<Span>,
    times: &Times,
) -> Duration {
    let tap = times.get(TimeOf::MacroTap);
    let mut t = start;
    for (i, step) in steps.iter().enumerate() {
        path.push(i);
        let here = out.len();
        out.push(Span {
            path: path.clone(),
            start: t,
            end: t,
        });
        t = match step {
            Step::Tap { hold, .. } => t + hold.unwrap_or(tap) + tap,
            Step::Wait(w) => t + times.or(w.length, TimeOf::MacroWait),
            Step::Hold { steps, .. } => timeline(steps, path, t, out, times),
        };
        out[here].end = t;
        path.pop();
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::keys::KeyCombo;
    use sidestick_core::macros::{Macro, Target};

    fn key(k: &str) -> Target {
        Target::Key(KeyCombo::parse(k).expect("a key"))
    }

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// G (default), wait 200, LShift held while: A (default), B (150 ms).
    fn sample() -> Vec<Step> {
        vec![
            Step::tap(key("G")),
            Step::wait(ms(200)),
            Step::Hold {
                target: key("LShift"),
                steps: vec![
                    Step::tap(key("A")),
                    Step::Tap {
                        target: key("B"),
                        hold: Some(ms(150)),
                    },
                ],
            },
        ]
    }

    #[test]
    fn each_step_lights_in_its_own_time() {
        let gap = TimeOf::MacroTap.built_in();
        let tap = gap * 2;
        let run = TryRun::new(&sample(), ms(1000), &Times::default());
        // The first step lit from the start.
        assert_eq!(run.lit(ms(1000)), vec![vec![0]]);
        assert_eq!(run.lit(ms(1000) + tap - ms(1)), vec![vec![0]]);
        // The wait, right after the tap's release gap.
        assert_eq!(run.lit(ms(1000) + tap), vec![vec![1]]);
        // The group lit with its step.
        let group = ms(1000) + tap + ms(200);
        assert_eq!(run.lit(group), vec![vec![2], vec![2, 0]]);
        assert_eq!(run.lit(group + tap), vec![vec![2], vec![2, 1]]);
        let end = group + tap + ms(150) + gap;
        assert_eq!(run.lit(end - ms(1)), vec![vec![2], vec![2, 1]]);
        assert!(!run.over(end - ms(1)));
        assert!(run.lit(end).is_empty());
        assert!(run.over(end));
    }

    #[test]
    fn the_run_takes_the_engines_time() {
        let mut steps = sample();
        steps.push(Step::Wait(sidestick_core::macros::Wait::at_default()));
        let mut times = Times::default();
        times.set(TimeOf::MacroTap, ms(120));
        times.set(TimeOf::MacroWait, ms(900));
        for times in [Times::default(), times] {
            let run = TryRun::new(&steps, Duration::ZERO, &times);
            assert_eq!(run.length, Macro::new(steps.clone()).timed(&times).length());
        }
    }

    #[test]
    fn an_empty_group_and_a_zero_wait_never_light() {
        let steps = vec![
            Step::Hold {
                target: key("LCtrl"),
                steps: vec![],
            },
            Step::wait(Duration::ZERO),
            Step::tap(key("X")),
        ];
        let run = TryRun::new(&steps, Duration::ZERO, &Times::default());
        assert_eq!(run.lit(Duration::ZERO), vec![vec![2]]);
    }

    #[test]
    fn nothing_to_play_is_over_at_once() {
        let run = TryRun::new(&[], ms(5), &Times::default());
        assert!(run.over(ms(5)));
        assert!(run.lit(ms(5)).is_empty());
    }
}
