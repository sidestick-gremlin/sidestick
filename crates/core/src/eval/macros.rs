//! Macro runs (DESIGN.md "Macros, as built"): started by macro actions, repeated, stopped. A wait linked to the game
//! (IDEAS.md "The waits on the game") holds a run where it is: frozen while the game talks without answering, its time
//! (the fallback) running while the game is away, over when the game answers.

use std::collections::HashSet;
use std::time::Duration;

use super::prepare::Inputs;
use super::waits::{WaitCheck, WaitClock, WaitNow};
use super::{Evaluator, MacroRun, Outputs, Repeating};
use crate::game::command::GameSend;
use crate::game::value::play;
use crate::input::InputRef;
use crate::macros::{Macro, Repeat, RepeatStop, Target};
use crate::profile::Profile;
use crate::times::TimeOf;

impl MacroRun {
    /// Where it is on its timeline at `now`, moving (not frozen).
    pub(super) fn at(&self, now: Duration) -> Duration {
        self.base + now.saturating_sub(self.start)
    }

    /// Whether it stands at a wait linked to the game now (frozen, or its fallback running).
    fn waiting(&self, now: Duration) -> bool {
        self.frozen.is_some()
            || (self.steps.game_waits().get(self.passed))
                .is_some_and(|w| now >= self.start && self.at(now) >= w.start)
    }

    /// Moves the run to `now` through its waits linked to the game: returns where it stands on its timeline. A late step
    /// never carries it past a wait's start, nor past its end while the game talks; a wait answered at its start, or two
    /// in a row, pass in one step.
    fn advance(&mut self, now: Duration, inputs: Inputs) -> Duration {
        let mut at = self.frozen.unwrap_or_else(|| self.at(now));
        while let Some(w) = self.steps.game_waits().get(self.passed) {
            if at < w.start {
                break;
            }
            // Its first look (a step late maybe): its time, if it runs, from when the run got there.
            let first = !self.clock.looked;
            let from = if first { now - (at - w.start) } else { now };
            let what = (self.waits.get(self.passed)).map_or(WaitNow::Runs, |c| c.now(inputs));
            let fallback = w.end - w.start;
            match self.clock.step(what, fallback, from, now) {
                Some(over) => {
                    // Past it: at its end, as long after it as the step came late.
                    self.passed += 1;
                    self.clock = WaitClock::default();
                    self.frozen = None;
                    at = w.end + now.saturating_sub(over);
                    self.start = now;
                    self.base = at;
                }
                None => {
                    at = w.start + self.clock.ran_by(now).min(fallback);
                    if what == WaitNow::Runs {
                        self.frozen = None;
                        self.start = now;
                        self.base = at;
                    } else {
                        self.frozen = Some(at);
                    }
                    break;
                }
            }
        }
        at
    }
}

impl Evaluator {
    /// A macro action got a press: starts its macro, or stops a repeat that's toggled by its button. A macro
    /// already running doesn't start again (Q1): its own button's, or a preset's from any button. A run frozen at a wait on
    /// the game (the game there, not answering) is ended by its own button's next press, which starts it anew (Q12), or
    /// stops it for good when it's a repeat that press toggles (Q13); its fallback running (the game away), a plain wait.
    #[allow(clippy::too_many_arguments)] // a press's parts, and the profile its waits read
    pub(super) fn press_macro(
        &mut self,
        profile: &Profile,
        action: (usize, usize),
        steps: &Macro,
        preset: Option<&str>,
        repeat: Option<Repeat>,
        now: Duration,
    ) {
        if self.away {
            return;
        }
        if let Some(i) = self.runs.iter().position(|r| r.action == action) {
            let run = &mut self.runs[i];
            let toggled = run
                .repeat
                .is_some_and(|r| r.repeat.stop == RepeatStop::Toggle);
            // Frozen on a game that's there (with the game away it's a plain wait, a press does nothing).
            if run.frozen.is_some() {
                // Lets go of what it held, as a stop (Q9).
                self.runs.remove(i);
                self.touched += 1;
                if toggled {
                    return;
                }
            } else {
                if let Some(r) = &mut run.repeat
                    && toggled
                {
                    r.stopping = true;
                }
                return;
            }
        }
        let preset = preset.map(str::to_lowercase);
        if preset.is_some() && self.runs.iter().any(|r| r.preset == preset) {
            return;
        }
        // The times of now, to the end of the run: a default changed meanwhile is the next press's.
        let steps = steps.timed(&self.times);
        let waits = (steps.game_waits().iter())
            .map(|w| WaitCheck::new(profile, &w.until))
            .collect();
        self.runs.push(MacroRun {
            action,
            steps,
            preset,
            start: now,
            base: Duration::ZERO,
            began: now,
            waits,
            passed: 0,
            frozen: None,
            clock: WaitClock::default(),
            last: None,
            held: true,
            repeat: repeat.map(|repeat| Repeating {
                repeat,
                runs: 0,
                stopping: false,
            }),
        });
    }

    /// Moves every macro run to `now`: what they hold goes into `out` (released targets stay at neutral), wheel
    /// steps too; returns the device buttons they press. A finished run ends, or starts again if it repeats.
    /// With `only_new`, only the runs started during this step (after the stacks ran), so a macro answers its
    /// press at once. `charge`: the stacks in charge: a run frozen at a wait on the game whose
    /// stack is out (a mode change, at once or after it, when the run reaches its wait) ends, letting go of what it held,
    /// for its button now runs another action and nothing else could end it (Q12). One moving, or its
    /// fallback running (the game away), goes on as before; the runs just started (`only_new`) are in charge.
    pub(super) fn run_macros(
        &mut self,
        now: Duration,
        out: &mut Outputs,
        only_new: bool,
        charge: Option<&[bool]>,
        inputs: Inputs,
    ) -> HashSet<InputRef> {
        // Everything a macro can press starts at neutral in `out` (Evaluator::prepare).
        let mut simulated = HashSet::new();
        let mut ended = 0;
        let (tap, every) = (
            self.times.get(TimeOf::MacroTap),
            self.times.get(TimeOf::MacroRepeat),
        );
        self.runs.retain_mut(|run| {
            let length = run.steps.length();
            // A repeat stopped while it waited for its time doesn't start at all.
            let stopped_repeat = run.repeat.is_some_and(|r| r.stopping && r.runs > 0);
            if stopped_repeat && run.last.is_none() {
                return false;
            }
            if now < run.start && run.frozen.is_none() {
                return true; // a repeat waiting for its time
            }
            if only_new && run.last.is_some() {
                return true;
            }
            let at = run.advance(now, inputs);
            // Frozen at this step (not the last one's): a game answering or lost now isn't cut short.
            let out_of_charge =
                charge.is_some_and(|c| !c.get(run.action.0).copied().unwrap_or(false));
            if run.frozen.is_some() && out_of_charge {
                ended += 1;
                return false;
            }
            let (held, wheel, started) = run.steps.at_with_games(run.last, at);
            run.last = Some(at);
            out.wheel += wheel;
            // A one-shot sends once at its step's start (never merged: two steps, two sends); a held one is held below, for its
            // step (IDEAS.md "Held commands", call 3). An add-on away has no place: nothing sent.
            for (command, act) in started {
                let Some(at) = super::place_of(&self.command_places, command) else {
                    continue;
                };
                if self.command_held[at] {
                    // Its whole step passed since the last one (a late wake): a tap, never skipped (as K14).
                    let on = |t: &Target| matches!(t, Target::Game(c, _) if c == command);
                    if !held.iter().any(on) {
                        self.late_taps.push((at as u32, now + tap));
                    }
                } else if let Ok(act) = play(self.command_value[at].as_ref(), act.into()) {
                    out.game.push(GameSend {
                        command: at as u32,
                        on: true,
                        act: act.into(),
                    });
                }
            }
            for target in held {
                match target {
                    Target::VJoy(b) => {
                        out.buttons.insert(b, true);
                    }
                    Target::Key(k) => {
                        out.keys.insert(k, true);
                    }
                    Target::Mouse(b) => {
                        out.mouse.insert(b, true);
                    }
                    Target::Device(input) => {
                        simulated.insert(input);
                    }
                    Target::Game(command, _) => {
                        if let Some(at) = super::place_of(&self.command_places, &command)
                            && self.command_held[at]
                        {
                            out.game_held.insert(at as u32, None);
                        }
                    }
                }
            }
            if at < length {
                return true;
            }
            // Over: again, or done.
            let Some(r) = &mut run.repeat else {
                return false;
            };
            r.runs += 1;
            let again = !r.stopping
                && match r.repeat.stop {
                    RepeatStop::Toggle => true,
                    RepeatStop::Held => run.held,
                    RepeatStop::Runs(n) => r.runs < n,
                };
            if again {
                // From start to start, but never before this run is over (no overlap): a wait on the game lengthens it.
                // When this run reached its end: `base` may be past `length` (a linked wait, its last step, run out and
                // the step come late), so `length - base` would panic.
                let ended = (run.start + length).saturating_sub(run.base);
                run.start = (run.began + r.repeat.every.unwrap_or(every)).max(ended);
                run.base = Duration::ZERO;
                run.began = run.start;
                run.last = None;
                run.passed = 0;
                run.frozen = None;
                run.clock = WaitClock::default();
            }
            again
        });
        self.touched += ended;
        simulated
    }

    /// The game lost the focus: every macro stops and lets go of what it held, a repeat included (Q11), like a
    /// profile switch (Q9). The rest stays: a button still held doesn't start its macro again. Returns whether
    /// any was running.
    pub fn stop_macros(&mut self) -> bool {
        let any = !self.runs.is_empty();
        self.runs.clear();
        self.touched += u64::from(any || !self.late_taps.is_empty());
        self.late_taps.clear();
        any
    }

    /// Whether the profile's game is away (not in front): while it is, a press starts no macro and none is
    /// queued for when the game comes back (Q11). A profile linked to no game is never away.
    pub fn set_away(&mut self, away: bool) {
        self.touched += u64::from(self.away != away);
        self.away = away;
    }

    /// How many macro runs stand at a wait linked to the game now (`run --stats`: a stuck one shows).
    pub fn waiting_macros(&self, now: Duration) -> usize {
        self.runs.iter().filter(|r| r.waiting(now)).count()
    }

    /// The macros repeating now, by the action that started them (stack, action), with what stops each one (for `run` to say so: a repeat is a
    /// warning, Q6).
    pub fn repeating_macros(&self) -> Vec<((usize, usize), RepeatStop)> {
        self.runs
            .iter()
            .filter_map(|r| r.repeat.map(|rep| (r.action, rep.repeat.stop)))
            .collect()
    }
}
