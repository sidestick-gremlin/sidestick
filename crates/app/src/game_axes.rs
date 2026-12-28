//! Game axes on an add-on's writer (IDEAS.md "Axes: a slot, not a queue"): one latest value per axis, the writer thread
//! taking what changed when it wakes. A stick at 600 updates a second is never 600 lines: the run loop only replaces
//! the value, the writer writes the last one; nothing waits on the hot path. The add-on paces the sends to its game
//! (MSFS: at most once a sim frame), the last value always sent.

use sidestick_core::game::command::GameAxis;

/// The wire's step: 5 decimals (`axis <key> <value>`). A change smaller than this is no change: noise in the last bits of
/// a value never goes out.
const STEPS: f64 = 100_000.0;

fn quantize(value: f64) -> i64 {
    if value.is_nan() {
        0
    } else {
        (value.clamp(-1.0, 1.0) * STEPS).round() as i64
    }
}

/// One axis's slot.
#[derive(Debug, Clone)]
struct Slot {
    axis: GameAxis,
    /// Its value now, quantized; None until the engine gives one.
    want: Option<i64>,
    /// What the writer last wrote; None: nothing yet (or the add-on started again).
    sent: Option<i64>,
    /// Its rest (K11): where it goes when the add-ons end (Off).
    rest: i64,
    /// Where a glide to its rest started (Off), None when none runs.
    from: Option<i64>,
    /// Whether the profile now drives it.
    by: By,
    /// Gave way to another axis on the same thing in the game (K16): never sent, let free at once where it is.
    yields: bool,
}

/// Who drives an axis.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum By {
    #[default]
    Profile,
    /// An earlier profile did: on its way to its rest.
    Leaving,
    /// Told `free` to the add-on, at its rest: the game's again, never told again by itself. A mixture an earlier profile drove
    /// would else stop the engine at each new flight.
    Nobody,
}

impl Slot {
    /// No profile drives it and it's at its rest: the add-on to be told.
    fn is_freed(&self) -> bool {
        match self.yields {
            // Told only if the add-on knows a value of it.
            true => self.sent.is_some(),
            false => self.by == By::Leaving && self.want == Some(self.rest),
        }
    }

    /// Whether its value is for the add-on.
    fn is_sent(&self) -> bool {
        self.by != By::Nobody && !self.yields
    }
}

/// One add-on's game axes: shared by the run loop (which sets values) and its writer thread (which takes them).
#[derive(Debug, Default)]
pub struct AxisSlots {
    slots: Vec<Slot>,
    /// A wake is on its way to the writer: no other is sent until it takes the values (one message per batch, never one
    /// per value).
    pending: bool,
}

impl AxisSlots {
    /// Its place for `axis`, made on first sight: the run loop keeps it (worked out after a switch or an edit), so a step
    /// writes by place, no name compared.
    pub fn place(&mut self, axis: &GameAxis) -> usize {
        match self.slots.iter().position(|s| s.axis == *axis) {
            Some(at) => at,
            None => {
                self.slots.push(Slot {
                    axis: axis.clone(),
                    want: None,
                    sent: None,
                    rest: 0,
                    from: None,
                    by: By::default(),
                    yields: false,
                });
                self.slots.len() - 1
            }
        }
    }

    fn slot(&mut self, axis: &GameAxis) -> &mut Slot {
        let at = match self.slots.iter().position(|s| s.axis == *axis) {
            Some(at) => at,
            None => {
                self.slots.push(Slot {
                    axis: axis.clone(),
                    want: None,
                    sent: None,
                    rest: 0,
                    from: None,
                    by: By::default(),
                    yields: false,
                });
                self.slots.len() - 1
            }
        };
        &mut self.slots[at]
    }

    /// The engine's value for `axis` now. True when the writer must be woken (a change and no wake on its way).
    #[cfg(test)]
    pub fn set(&mut self, axis: &GameAxis, value: f64) -> bool {
        let at = self.place(axis);
        self.set_at(at, value)
    }

    /// The engine's value for the axis at `at` ([`Self::place`]) now. True when the writer must be woken (a change and
    /// no wake on its way); then, if no wake could be sent (no writer yet, or a dead one), [`Self::wake_lost`].
    pub fn set_at(&mut self, at: usize, value: f64) -> bool {
        let q = quantize(value);
        let Some(slot) = self.slots.get_mut(at) else {
            return false;
        };
        if slot.want == Some(q) && !slot.yields {
            return false;
        }
        slot.want = Some(q);
        slot.yields = false;
        self.wake_if_needed()
    }

    /// The axis at `at` gives way to another on the same thing in the game (K16): no value of it goes any more, the add-on is
    /// told `free <key>` once, with no way to its rest first; the next value ([`Self::set_at`]) takes it back. True: wake the
    /// writer.
    pub fn give_way(&mut self, at: usize) -> bool {
        match self.slots.get_mut(at) {
            Some(slot) if !slot.yields => slot.yields = true,
            _ => return false,
        }
        self.wake_if_needed()
    }

    /// Its rest, as the add-on declares it (read again after a switch or an edit).
    pub fn set_rest(&mut self, axis: &GameAxis, rest: f64) {
        self.slot(axis).rest = quantize(rest);
    }

    /// Whether the profile now drives the axis at `at` (after a switch or an edit): one no longer driven goes to its rest as the
    /// engine eases it there, then the add-on is told `free <key>`; driven again, its value goes again. True: wake the writer.
    pub fn set_driven(&mut self, at: usize, drives: bool) -> bool {
        let Some(slot) = self.slots.get_mut(at) else {
            return false;
        };
        match (drives, slot.by) {
            (true, By::Nobody) => (slot.by, slot.sent) = (By::Profile, None),
            (true, _) => slot.by = By::Profile,
            (false, By::Profile) => slot.by = By::Leaving,
            (false, _) => {}
        }
        self.wake_if_needed()
    }

    /// A clean Off: every axis driven so far starts a glide to its rest from where it is ([`Self::glide`]), as vJoy's
    /// axes do (without it they snap). False when none is away from its rest.
    pub fn begin_glide(&mut self) -> bool {
        let mut any = false;
        for s in &mut self.slots {
            s.from = s.want.filter(|&w| w != s.rest && !s.yields);
            any |= s.from.is_some();
        }
        any
    }

    /// The glide at `t` (0 to 1, eased as a handover): each gliding axis between where it started and its rest, exactly
    /// at rest at 1. True when the writer must be woken.
    pub fn glide(&mut self, t: f64) -> bool {
        let t = t.clamp(0.0, 1.0);
        let eased = t * t * (3.0 - 2.0 * t);
        for s in &mut self.slots {
            if let Some(from) = s.from {
                s.want = Some(if t >= 1.0 {
                    s.rest
                } else {
                    from + ((s.rest - from) as f64 * eased).round() as i64
                });
            }
        }
        self.wake_if_needed()
    }

    /// The add-on started (again): nothing sent to it yet, so every value goes again. True when the writer must be woken.
    pub fn restarted(&mut self) -> bool {
        for s in &mut self.slots {
            s.sent = None;
        }
        // A wake meant for the writer before it (none yet, or a dead one) never reached it.
        self.pending = false;
        self.wake_if_needed()
    }

    /// The wake [`Self::set_at`] or [`Self::glide`] asked for couldn't be sent (no writer): the next change asks
    /// again, and the writer's next start sends everything ([`Self::restarted`]).
    pub fn wake_lost(&mut self) {
        self.pending = false;
    }

    fn wake_if_needed(&mut self) -> bool {
        let wake = !self.pending
            && self.slots.iter().any(|s| {
                (s.is_sent() && s.want.is_some() && s.want != s.sent)
                    || (s.by != By::Nobody && s.is_freed())
            });
        self.pending |= wake;
        wake
    }

    /// The writer's side: the lines for what changed since it last wrote, marked sent; the next change wakes it again. The
    /// `free`s last: what one lets go of, another's value just took.
    pub fn take_lines(&mut self) -> Vec<String> {
        self.pending = false;
        let (mut lines, mut freed) = (Vec::new(), Vec::new());
        for s in &mut self.slots {
            if s.by == By::Nobody {
                continue;
            }
            if s.is_sent()
                && let Some(want) = s.want
                && s.sent != Some(want)
            {
                lines.push(s.axis.axis_line(want as f64 / STEPS));
                s.sent = Some(want);
            }
            if s.is_freed() {
                freed.push(format!("free {}", s.axis.name));
                match s.yields {
                    // Its next value goes, whatever it is.
                    true => s.sent = None,
                    false => s.by = By::Nobody,
                }
            }
        }
        lines.append(&mut freed);
        lines
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(name: &str) -> GameAxis {
        GameAxis::new("msfs", name).unwrap()
    }

    /// Many values before the writer runs: one wake, one line per axis, the last value.
    #[test]
    fn the_latest_value_only() {
        let mut s = AxisSlots::default();
        assert!(s.set(&axis("throttle"), 0.1), "the first change wakes");
        assert!(!s.set(&axis("throttle"), 0.2), "a wake is on its way");
        assert!(!s.set(&axis("elevator"), -0.5));
        assert!(!s.set(&axis("throttle"), 0.3));
        assert_eq!(
            s.take_lines(),
            ["axis throttle 0.30000", "axis elevator -0.50000"]
        );
        assert!(s.take_lines().is_empty(), "nothing new");
        assert!(!s.set(&axis("throttle"), 0.3), "the same: nothing");
        assert!(
            !s.set(&axis("throttle"), 0.300_001),
            "below the wire's step: nothing"
        );
        assert!(s.set(&axis("throttle"), 0.4), "a change wakes again");
        assert_eq!(s.take_lines(), ["axis throttle 0.40000"]);
    }

    /// A value changed and back before the writer ran: no line (it was never sent away from it).
    #[test]
    fn back_to_the_sent_value_writes_nothing() {
        let mut s = AxisSlots::default();
        s.set(&axis("rudder"), 0.5);
        s.take_lines();
        assert!(s.set(&axis("rudder"), 0.6));
        s.set(&axis("rudder"), 0.5);
        assert!(s.take_lines().is_empty());
    }

    /// The first values come before the writer exists (Switch on): the wake is lost, the writer's start sends them; a later
    /// change wakes again (a stuck wake would never send anything).
    #[test]
    fn a_wake_with_no_writer_is_not_stuck() {
        let mut s = AxisSlots::default();
        assert!(s.set(&axis("throttle"), 0.1));
        s.wake_lost();
        assert!(s.set(&axis("throttle"), 0.2), "asks again");
        assert!(!s.set(&axis("throttle"), 0.3), "on its way");
        assert!(
            s.restarted(),
            "the start wakes it, the earlier wake lost with the dead writer"
        );
        assert_eq!(s.take_lines(), ["axis throttle 0.30000"]);
    }

    /// Off: every driven axis glides to its rest, the one never driven left alone; a restart sends everything again.
    #[test]
    fn rests_at_off_and_a_restart_sends_again() {
        let mut s = AxisSlots::default();
        s.set_rest(&axis("throttle"), -1.0);
        s.set_rest(&axis("flaps"), -1.0);
        s.set(&axis("throttle"), 0.7);
        s.set(&axis("ailerons"), 0.2);
        s.take_lines();
        assert!(s.restarted());
        assert_eq!(
            s.take_lines(),
            ["axis throttle 0.70000", "axis ailerons 0.20000"]
        );
        assert!(s.begin_glide());
        assert!(s.glide(0.5));
        assert_eq!(
            s.take_lines(),
            ["axis throttle -0.15000", "axis ailerons 0.10000"],
            "halfway, eased (0.5 is the middle)"
        );
        s.glide(1.0);
        assert_eq!(
            s.take_lines(),
            ["axis throttle -1.00000", "axis ailerons 0.00000"],
            "the flaps, never driven, stay the game's"
        );
        assert!(!s.begin_glide(), "all at rest");
    }

    /// An axis giving way to another on the same thing (K16): the other's value first, then `free`, where it is, once, whichever
    /// has the first slot; nothing more of it (an edit, a restart, Off), then its next value takes it back.
    #[test]
    fn an_axis_giving_way_is_freed_where_it_is() {
        for order in [["throttle", "throttle1"], ["throttle1", "throttle"]] {
            let mut s = AxisSlots::default();
            for name in order {
                s.set_rest(&axis(name), -1.0);
            }
            let (all, one) = (s.place(&axis("throttle")), s.place(&axis("throttle1")));
            // Switch on: the engine's own never sent, not even at its rest.
            s.set_at(all, 0.6);
            s.give_way(one);
            assert_eq!(s.take_lines(), ["axis throttle 0.60000"]);
            // The other mode, another profile: the same.
            assert!(s.set_at(one, 0.6));
            s.give_way(all);
            assert_eq!(s.take_lines(), ["axis throttle1 0.60000", "free throttle"]);
            assert!(!s.give_way(all) && !s.set_driven(all, false));
            assert!(s.restarted());
            assert_eq!(s.take_lines(), ["axis throttle1 0.60000"]);
            assert!(s.begin_glide());
            s.glide(1.0);
            assert_eq!(s.take_lines(), ["axis throttle1 -1.00000"]);
            // Back, at the very value it left at.
            s.set_driven(all, true);
            assert!(s.set_at(all, 0.6));
            s.give_way(one);
            assert_eq!(s.take_lines(), ["axis throttle 0.60000", "free throttle1"]);
        }
    }

    /// Another profile: the axis to its rest, then `free`, once; not told again to an add-on that starts again; driven again, sent
    /// again.
    #[test]
    fn an_axis_no_profile_drives_is_freed() {
        let mut s = AxisSlots::default();
        let mixture = axis("mixture_set");
        s.set_rest(&mixture, -1.0);
        let at = s.place(&mixture);
        s.set_at(at, 0.5);
        s.take_lines();
        assert!(!s.set_driven(at, false), "not at its rest yet");
        assert!(s.set_at(at, -0.5));
        assert_eq!(s.take_lines(), ["axis mixture_set -0.50000"]);
        assert!(s.set_at(at, -1.0));
        assert_eq!(
            s.take_lines(),
            ["axis mixture_set -1.00000", "free mixture_set"]
        );
        assert!(!s.restarted(), "the add-on started again: the game's own");
        assert!(s.take_lines().is_empty() && !s.begin_glide());
        assert!(s.set_driven(at, true));
        assert_eq!(s.take_lines(), ["axis mixture_set -1.00000"]);
        // At its rest already as the profile leaves: told at once.
        assert!(s.set_driven(at, false));
        assert_eq!(s.take_lines(), ["free mixture_set"]);
    }
}
