//! The cycle (DESIGN.md "The cycle"): one button stepping through rows, one row per press, in turn (a three-position
//! gear lever: UP, OFF, DOWN). Row 1 is armed at load; a press played on its release sends the armed row and arms the
//! next; a hold re-arms row 1, sending nothing.
//!
//! A row is a container, as a macro is: its steps, from day one in the file. Until the cycle grows, a row is a single
//! tap of a vJoy button, a key or a mouse button ([`check_rows`]): the file never says more than the engine plays. Or it
//! sets an axis moved by steps ([`crate::set_axis`]): a kind of its own, since a macro never does.

use std::time::Duration;

use crate::input::{Control, InputRef};
use crate::macros::{Macro, Step, Target};
use crate::set_axis::SetAxis;
use crate::times::{TimeOf, Times};

/// The fewest rows a cycle has: one row would be a plain click.
pub const MIN_ROWS: usize = 2;

/// What a hold does to a cycle, from its stack's actions (O13): it re-arms row 1 after [`TimeOf::CycleReset`] (600 ms by
/// default: a slow gear press isn't a hold; the cycle's own, not `press_ms`), or a long-press
/// action on the same button takes it, its threshold then the cycle's limit. A disabled one doesn't; one whose
/// conditions are off does (they're read at the press, the limit at load). The engine and the editor's note both
/// read it here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hold {
    /// Held this long or more: back to row 1, nothing sent.
    Resets(Duration),
    /// A long-press action takes a press this long or more: the cycle stays where it is.
    GivenWay(Duration),
}

impl Hold {
    pub fn of<'a>(
        actions: impl IntoIterator<Item = &'a crate::profile::Action>,
        times: &Times,
    ) -> Self {
        let long = (actions.into_iter())
            .filter(|a| a.enabled)
            .filter_map(|a| match a.press {
                crate::button::Press::Long(t) => Some(times.or(t, TimeOf::LongPress)),
                _ => None,
            })
            .min();
        long.map_or(Self::Resets(times.get(TimeOf::CycleReset)), Self::GivenWay)
    }

    /// A release before this long steps the cycle.
    pub fn limit(self) -> Duration {
        match self {
            Self::Resets(t) | Self::GivenWay(t) => t,
        }
    }
}

/// One row of a cycle: what one press sends, and the game state it produces if tagged (step 5, synced to the game).
#[derive(Debug, Clone, PartialEq)]
pub struct CycleRow {
    pub plays: Plays,
    /// The game state's value this row produces (the gear handle is Down): when the game turns to it, the row after it
    /// is armed (IDEAS.md "The cycle", step 5). Every row tagged or none ([`check_rows`]).
    pub sets: Option<crate::input::InputRef>,
}

/// What a row does on its press.
#[derive(Debug, Clone, PartialEq)]
pub enum Plays {
    Steps(Macro),
    /// Puts an axis moved by steps at a place.
    SetAxis(SetAxis),
}

impl From<SetAxis> for CycleRow {
    fn from(set: SetAxis) -> Self {
        Self {
            plays: Plays::SetAxis(set),
            sets: None,
        }
    }
}

impl CycleRow {
    /// A row tapping `target`, held the app's default.
    pub fn tap(target: Target) -> Self {
        Self {
            plays: Plays::Steps(Macro::new(vec![Step::tap(target)])),
            sets: None,
        }
    }

    /// Its steps; None for one that sets an axis.
    pub fn steps(&self) -> Option<&Macro> {
        match &self.plays {
            Plays::Steps(m) => Some(m),
            Plays::SetAxis(_) => None,
        }
    }

    pub fn steps_mut(&mut self) -> Option<&mut Macro> {
        match &mut self.plays {
            Plays::Steps(m) => Some(m),
            Plays::SetAxis(_) => None,
        }
    }

    /// The axis it sets, if that's what it does.
    pub fn set_axis(&self) -> Option<&SetAxis> {
        match &self.plays {
            Plays::SetAxis(s) => Some(s),
            Plays::Steps(_) => None,
        }
    }

    pub fn set_axis_mut(&mut self) -> Option<&mut SetAxis> {
        match &mut self.plays {
            Plays::SetAxis(s) => Some(s),
            Plays::Steps(_) => None,
        }
    }

    /// The tap this row plays, and how long it holds it (None: the default macro tap): None unless the row is a single tap.
    pub fn click(&self) -> Option<(&Target, Option<Duration>)> {
        match self.steps()?.steps() {
            [Step::Tap { target, hold }] => Some((target, *hold)),
            _ => None,
        }
    }
}

/// Why these rows aren't a cycle the engine plays (for now: at least two, each a single tap of a vJoy button, a key or
/// a mouse button, or an axis set; no wheel step, no device button). The message names the row, counted from 1. None at all: a new
/// one whose editor isn't done yet, it does nothing.
pub fn check_rows(rows: &[CycleRow]) -> Result<(), String> {
    if rows.is_empty() {
        return Ok(());
    }
    if rows.len() < MIN_ROWS {
        return Err(format!("a cycle has at least {MIN_ROWS} rows"));
    }
    for (i, row) in rows.iter().enumerate() {
        let n = i + 1;
        if let Some(set) = row.set_axis() {
            if !set.is_valid() {
                return Err(format!(
                    "row {n}: a place from -100 to 100 %, of an axis moved by steps"
                ));
            }
            continue;
        }
        let Some((target, _)) = row.click() else {
            return Err(format!(
                "row {n}: a row is a single tap for now (one vJoy button, key or mouse button)"
            ));
        };
        match target {
            Target::VJoy(_) | Target::Key(_) => {}
            Target::Mouse(m) if !m.is_wheel() => {}
            Target::Mouse(_) => {
                return Err(format!("row {n}: no wheel step in a cycle for now"));
            }
            Target::Device(_) => {
                return Err(format!("row {n}: no device button in a cycle for now"));
            }
            // A held one plays as a tap there, start and stop (K14): its line says so in orange.
            Target::Game(..) => {}
        }
    }
    // Synced to the game (step 5): every row tagged or none, each one value of a game state, never one value on two rows
    // (which would be armed?).
    let tags: Vec<InputRef> = rows.iter().filter_map(|r| r.sets).collect();
    if !tags.is_empty() {
        if tags.len() != rows.len() {
            return Err("every row says the game state it sets, or none does".into());
        }
        for (i, t) in tags.iter().enumerate() {
            if !(t.device.is_game() && matches!(t.control, Control::Button(_))) {
                return Err(format!(
                    "row {}: `sets` is one value of a game state",
                    i + 1
                ));
            }
            if tags[..i].contains(t) {
                return Err(format!(
                    "row {}: another row sets the same game state",
                    i + 1
                ));
            }
        }
    }
    Ok(())
}

/// The row a cycle's tags say the game is at: the first whose game state is on, None when none is (no telemetry, a
/// lever between two positions). `on`: whether an input is on now.
pub fn game_at(tags: &[InputRef], on: impl Fn(InputRef) -> bool) -> Option<usize> {
    tags.iter().position(|&t| on(t))
}

/// The clicks one cycle sends: the one running and the ones queued behind it, in turn, each held its row's time, a
/// macro tap's gap between two (as queued clicks, O6). A quick double press is never lost, nor two rows held at once.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Clicks {
    /// (start, row, hold), by start.
    queue: Vec<(Duration, usize, Duration)>,
}

impl Clicks {
    /// Row `row`'s click, held `hold`: at `now`, or after the last one and a `gap`.
    pub fn add(&mut self, now: Duration, row: usize, hold: Duration, gap: Duration) {
        let start = match self.queue.last() {
            Some(&(s, _, h)) => now.max(s + h + gap),
            None => now,
        };
        self.queue.push((start, row, hold));
    }

    /// The row whose click is pressed at `now`, if any; forgets the clicks that are over.
    pub fn pressed(&mut self, now: Duration) -> Option<usize> {
        self.queue.retain(|&(s, _, h)| s + h > now);
        self.queue
            .first()
            .and_then(|&(s, row, _)| (s <= now).then_some(row))
    }

    pub fn is_empty(&self) -> bool {
        self.queue.is_empty()
    }

    /// When the output changes next (a click starting or ending), if anything is left. A click already over is skipped
    /// (one not trimmed yet, its device offline a moment): a past time would wake the engine at once, again and again.
    pub fn next_change(&self, now: Duration) -> Option<Duration> {
        let &(s, _, h) = self.queue.iter().find(|&&(s, _, h)| s + h > now)?;
        Some(if s > now { s } else { s + h })
    }

    /// Another queue's clicks joined to this one, in their order (a group's new leader after a live edit).
    pub fn join(&mut self, other: Clicks) {
        self.queue.extend(other.queue);
        self.queue.sort_by_key(|&(s, _, _)| s);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::keys::MouseButton;
    use crate::output::{VJoyButton, VJoyId};

    const MS: Duration = Duration::from_millis(1);

    fn vjoy(button: u16) -> Target {
        Target::VJoy(VJoyButton {
            device: VJoyId(1),
            button,
        })
    }

    #[test]
    fn rows_are_single_taps_two_at_least() {
        let ok = [CycleRow::tap(vjoy(21)), CycleRow::tap(vjoy(22))];
        assert_eq!(check_rows(&ok), Ok(()));
        assert!(check_rows(&ok[..1]).unwrap_err().contains("at least 2"));
        assert_eq!(check_rows(&[]), Ok(()), "a new one");
        let two_taps = CycleRow {
            plays: Plays::Steps(Macro::new(vec![Step::tap(vjoy(1)), Step::tap(vjoy(2))])),
            sets: None,
        };
        let err = check_rows(&[ok[0].clone(), two_taps]).unwrap_err();
        assert!(err.starts_with("row 2: a row is a single tap"), "{err}");
        let wheel = CycleRow::tap(Target::Mouse(MouseButton::WheelUp));
        assert!(
            check_rows(&[wheel, ok[0].clone()])
                .unwrap_err()
                .contains("wheel")
        );
    }

    #[test]
    fn a_row_holds_its_own_time_or_the_default() {
        let row = CycleRow {
            plays: Plays::Steps(Macro::new(vec![Step::Tap {
                target: vjoy(3),
                hold: Some(200 * MS),
            }])),
            sets: None,
        };
        assert_eq!(row.click(), Some((&vjoy(3), Some(200 * MS))));
        assert_eq!(CycleRow::tap(vjoy(3)).click(), Some((&vjoy(3), None)));
    }

    #[test]
    fn clicks_queue_one_after_the_other_never_lost() {
        let mut c = Clicks::default();
        c.add(Duration::ZERO, 0, 90 * MS, 90 * MS);
        // A second press 20 ms later: after the first click and a gap.
        c.add(20 * MS, 1, 90 * MS, 90 * MS);
        assert_eq!(c.pressed(10 * MS), Some(0));
        assert_eq!(c.next_change(10 * MS), Some(90 * MS));
        assert_eq!(c.pressed(100 * MS), None, "the gap");
        assert_eq!(c.next_change(100 * MS), Some(180 * MS));
        assert_eq!(c.pressed(200 * MS), Some(1));
        assert_eq!(c.pressed(270 * MS), None);
        assert!(c.is_empty());
    }
}
