//! The cycle (DESIGN.md "The cycle"): one row per press, played on the release, a hold re-arming row 1. Its position
//! and its clicks are shared by the cycles with the same rows on the same input (any mode), worked out at prepare:
//! nothing per step but a counter moved on a release.

use std::time::Duration;

use super::{CycleAt, CycleSlot, Evaluator};
use crate::button::Edges;
use crate::cycle::{CycleRow, Hold};
use crate::input::InputRef;
use crate::profile::{ActionKind, Profile};
use crate::times::TimeOf;

impl Evaluator {
    /// Once per profile: each cycle's peers, its limit and whether a hold resets it; the positions at row 1, no click.
    pub(super) fn prepare_cycles(&mut self, profile: &Profile, slots: usize) {
        self.cycles.clear();
        self.cycles.resize(slots, None);
        self.cycle_at.clear();
        self.cycle_at.resize(slots, CycleAt::default());
        self.cycle_clicks.clear();
        self.cycle_clicks.resize_with(slots, Default::default);
        let mut all: Vec<(usize, InputRef, &[CycleRow])> = Vec::new();
        for (s, stack) in profile.stacks.iter().enumerate() {
            // A long-press action on the same button takes the hold (O13, crate::cycle::Hold).
            let hold = Hold::of(&stack.actions, &self.times);
            for (a, action) in stack.actions.iter().enumerate() {
                if let ActionKind::Cycle { rows } = &action.kind {
                    let slot = self.first[s] + a;
                    all.push((slot, stack.input, rows));
                    self.cycles[slot] = Some(CycleSlot {
                        peers: Vec::new(),
                        leader: slot,
                        limit: hold.limit(),
                        resets: matches!(hold, Hold::Resets(_)),
                    });
                }
            }
        }
        self.cycle_leaders.clear();
        self.cycle_tags.clear();
        // A handful of cycles: each pair looked at once, at load.
        for &(slot, input, rows) in &all {
            let peers: Vec<usize> = (all.iter())
                .filter(|&&(other, i, r)| other != slot && i == input && r == rows)
                .map(|&(other, _, _)| other)
                .collect();
            if let Some(c) = &mut self.cycles[slot] {
                c.leader = peers.iter().copied().fold(slot, usize::min);
                if c.leader == slot {
                    let s = self.first.partition_point(|&f| f <= slot) - 1;
                    self.cycle_leaders.push((slot, s, slot - self.first[s]));
                    // Synced to the game (step 5): every row tagged or none (refused when read otherwise).
                    let tags: Vec<InputRef> = rows.iter().filter_map(|r| r.sets).collect();
                    if !tags.is_empty() && tags.len() == rows.len() {
                        self.cycle_tags.push((slot, tags));
                    }
                }
                c.peers = peers;
            }
        }
    }

    /// After a live edit: a cycle new to the profile (no old one matched, a child mode's copy made while On) takes the
    /// position of a peer that was kept, so a copy made mid-cycle doesn't start at row 1 (O14). A group whose leader
    /// changed (its stacks reordered, a new peer at a lower slot) hands its running and queued clicks to the new one:
    /// only the leader's are played, so they'd be stranded.
    pub(super) fn follow_kept_peers(&mut self, kept: &[Option<usize>]) {
        for slot in 0..self.cycles.len() {
            let Some(c) = &self.cycles[slot] else {
                continue;
            };
            if c.leader != slot && !self.cycle_clicks[slot].is_empty() {
                let leader = c.leader;
                let clicks = std::mem::take(&mut self.cycle_clicks[slot]);
                self.cycle_clicks[leader].join(clicks);
            }
            if kept.get(slot).copied().flatten().is_some() {
                continue;
            }
            if let Some(&p) = (c.peers.iter()).find(|&&p| kept.get(p).copied().flatten().is_some())
            {
                self.cycle_at[slot] = self.cycle_at[p];
            }
        }
    }

    /// A cycle's press, as its tracker saw it: a release before its limit sends the armed row and arms the next, a
    /// longer one re-arms row 1 (when the hold is the cycle's). Its peers follow; one that moved this step already (a
    /// peer in the same stack) doesn't move again. The click queues on the group's leader, so a double press across a
    /// mode switch never holds two rows at once (O15).
    /// A row that sets an axis has no click to queue: it's set at once, the profile's game in front or not, as the action does
    /// (O19). Any other waits for the game, the cycle staying on it: the position never moves without its click going out (as a
    /// macro, Q11).
    pub(super) fn step_cycle(
        &mut self,
        profile: &Profile,
        slot: usize,
        rows: &[CycleRow],
        setup: &CycleSlot,
        e: Edges,
        now: Duration,
    ) {
        if rows.is_empty() || self.cycle_at[slot].moved == Some(now) {
            return;
        }
        let armed = self.cycle_at[slot].row.min(rows.len() - 1);
        if self.away && rows[armed].set_axis().is_none() {
            return;
        }
        let row = if e.short {
            let row = armed;
            if let Some(set) = rows[row].set_axis() {
                self.set_stepped(profile, set);
            } else if let Some((_, hold)) = rows[row].click() {
                let tap = self.times.get(TimeOf::MacroTap);
                self.cycle_clicks[setup.leader].add(now, row, hold.unwrap_or(tap), tap);
            }
            (row + 1) % rows.len()
        } else if e.long && setup.resets {
            0
        } else {
            return;
        };
        let at = CycleAt {
            row,
            moved: Some(now),
            seen: self.cycle_at[slot].seen,
        };
        self.cycle_at[slot] = at;
        for &p in &setup.peers {
            self.cycle_at[p] = at;
        }
    }
}

impl Evaluator {
    /// Cycles synced to the game (IDEAS.md "The cycle", step 5): when the game's state turns to a row's tag (a change only,
    /// never each reading: a quick double press isn't undone while the game catches up), the row after it is armed, in
    /// the group's every peer. None on (no telemetry, a lever between two positions) keeps the plain counter. The first
    /// reading after a load is a change: the cycle starts where the game is. Its press's step isn't marked: a release in
    /// the same step still plays.
    pub(super) fn sync_cycles(&mut self, inputs: super::Inputs<'_>) {
        use crate::input::InputValue;
        let tags = std::mem::take(&mut self.cycle_tags);
        for (leader, tags) in &tags {
            let at = crate::cycle::game_at(tags, |t| {
                matches!(inputs.get(&t), Some(InputValue::Button(true)))
            });
            let now = self.cycle_at[*leader];
            if at == now.seen {
                continue;
            }
            let row = at.map_or(now.row, |i| (i + 1) % tags.len());
            let new = CycleAt {
                row,
                moved: now.moved,
                seen: at,
            };
            self.cycle_at[*leader] = new;
            if let Some(c) = &self.cycles[*leader] {
                for &p in &c.peers {
                    self.cycle_at[p] = new;
                }
            }
        }
        self.cycle_tags = tags;
    }
}
