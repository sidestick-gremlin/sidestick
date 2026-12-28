//! Offline devices (D15, D16, M12): a brief dropout (a VPC save, a USB hiccup) freezes what a device's inputs
//! drive, its outputs neutral but every state kept; past [`GRACE`] the device is gone, and that state resets.

use std::time::Duration;

use super::Evaluator;
use super::modes::effective_stacks;
use crate::input::{DeviceId, InputRef};
use crate::profile::{ActionKind, ModeId, Profile, Switch, merge_input, zone_input};
use crate::stepped::stepped_input;

/// How long a device may be offline before it counts as gone (D15).
pub const GRACE: Duration = Duration::from_secs(9);

/// A device that just counted as gone: offline for [`GRACE`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gone {
    pub device: DeviceId,
    /// The base mode it leaves stuck: it alone could switch out of it (M12). The mode stays put.
    pub stuck_in: Option<ModeId>,
}

/// A game device that counted as gone (M15): its own news, never a stick's red flag ([`Gone`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GameGone {
    pub device: DeviceId,
    pub why: GameGoneWhy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameGoneWhy {
    /// No heartbeat from its add-on past [`GRACE`]: a dropout like a stick's (D15), then gone.
    Silent,
    /// The game closed ([`Evaluator::game_closed`]): gone at once.
    Closed,
}

impl Evaluator {
    /// The devices an input comes from: its own, or for a zone its axis's, for a merge its two axes', for a stepped axis
    /// the ones that move it.
    pub(super) fn devices<'a>(&'a self, input: &'a InputRef) -> &'a [DeviceId] {
        self.virtual_sources
            .get(input)
            .map_or(std::slice::from_ref(&input.device), Vec::as_slice)
    }

    /// Whether an input's device is briefly offline: what it drives is frozen, not reset (D15).
    pub(super) fn frozen(&self, input: InputRef) -> bool {
        // Nearly always: no device away.
        if self.missing.is_empty() {
            return false;
        }
        !self.own.contains(&input)
            && self
                .devices(&input)
                .iter()
                .any(|d| self.missing.contains_key(d))
    }

    /// Where each stepped axis's, merge's and zone's inputs come from, once per profile.
    pub(super) fn find_sources(&mut self, profile: &Profile) {
        self.virtual_sources.clear();
        self.own.clear();
        for (i, a) in profile.stepped.iter().enumerate() {
            let devices = vec![a.up.device, a.down.device];
            self.virtual_sources.insert(stepped_input(i), devices);
            self.own.insert(stepped_input(i));
        }
        for (i, m) in profile.merges.iter().enumerate() {
            let devices = (m.from.iter()).flat_map(|s| self.devices(s).to_vec());
            let devices = devices.collect();
            self.virtual_sources.insert(merge_input(i), devices);
        }
        for stack in &profile.stacks {
            for action in &stack.actions {
                if let ActionKind::Zone(zone) = action.kind {
                    let devices = self.devices(&stack.input).to_vec();
                    if self.own.contains(&stack.input) {
                        self.own.insert(zone_input(zone.zone));
                    }
                    self.virtual_sources
                        .entry(zone_input(zone.zone))
                        .or_insert(devices);
                }
            }
        }
    }

    /// Before a step: which devices left, came back, or are gone by now. A device counts as present when
    /// any of its inputs is there.
    pub(super) fn track_devices(&mut self, profile: &Profile, present: &[DeviceId], now: Duration) {
        self.returned.clear();
        // Nearly always: none.
        if !self.closing.is_empty() {
            self.close_games(profile);
        }
        for &d in self.seen.iter().filter(|d| !present.contains(d)) {
            self.missing.entry(d).or_insert(now);
        }
        let back: Vec<DeviceId> = self
            .missing
            .keys()
            .filter(|d| present.contains(d))
            .copied()
            .collect();
        for d in back {
            self.missing.remove(&d);
            self.returned.insert(d);
        }
        self.seen.clear();
        self.seen.extend_from_slice(present);
        let expired: Vec<DeviceId> = self
            .missing
            .iter()
            .filter(|&(_, &since)| now.saturating_sub(since) >= GRACE)
            .map(|(&d, _)| d)
            .collect();
        for d in expired {
            // Back after this, it starts afresh, held = pressed (M11).
            self.missing.remove(&d);
            self.reset_device(profile, d);
            if d.is_game() {
                // The add-on's heartbeat lost past the grace (M15): the game's own news. No modes on a game input.
                self.game_news.push(GameGone {
                    device: d,
                    why: GameGoneWhy::Silent,
                });
                continue;
            }
            let stuck_in = self.stuck_in(profile, d);
            self.gone_news.push(Gone {
                device: d,
                stuck_in,
            });
        }
    }

    /// A device is gone (D15): what its inputs drive goes back to its default state, and the overlays they
    /// started end.
    fn reset_device(&mut self, profile: &Profile, device: DeviceId) {
        self.center_stepped(profile, device);
        for (s, stack) in profile.stacks.iter().enumerate() {
            if !self.devices(&stack.input).contains(&device) || self.stays(stack.input) {
                continue;
            }
            self.was_active[s] = false;
            let slots = self.first[s]..self.first[s + 1];
            self.trackers[slots.clone()].fill(None);
            self.toggled[slots.clone()].fill(false);
            // A cycle back to row 1, its clicks let go of (its peers are on the same device).
            self.cycle_at[slots.clone()].fill(Default::default());
            self.cycle_clicks[slots.clone()].fill(Default::default());
            self.pressed[slots.clone()].fill(false);
            self.pulses[slots.clone()].fill(None);
            self.smoothers[slots.clone()].fill(None);
            self.zone_in[slots].fill(false);
            self.runs.retain(|r| r.action.0 != s);
        }
        let mut was_held = std::mem::take(&mut self.was_held);
        let from = |i: &InputRef| self.devices(i).contains(&device) && !self.stays(*i);
        was_held.retain(|i| !from(i));
        let started: Vec<InputRef> = (self.modes.iter())
            .flat_map(crate::modes::ModeState::started_by)
            .filter(from)
            .collect();
        self.was_held = was_held;
        if let Some(state) = self.modes.as_mut() {
            let before = state.active();
            for input in started {
                state.gone(profile, input);
            }
            if state.active() != before {
                self.effective = None;
                self.modes_changed = true;
            }
        }
    }

    /// The base mode a gone device leaves stuck (M12): it had a switch out of it, and no device still
    /// there (online or briefly away) has one.
    fn stuck_in(&self, profile: &Profile, device: DeviceId) -> Option<ModeId> {
        let modes = self.modes.as_ref()?;
        let base = modes.base();
        let effective = effective_stacks(profile, Some(modes));
        let mut on_gone = false;
        for (s, stack) in profile.stacks.iter().enumerate() {
            let leaves = stack.actions.iter().any(|a| {
                matches!(a.kind, ActionKind::Switch(Switch::Hard(m)) if m != base)
                    || matches!(a.kind, ActionKind::Switch(Switch::Parent))
            });
            if !effective[s] || !leaves {
                continue;
            }
            let from = self.devices(&stack.input);
            if from.contains(&device) && !self.stays(stack.input) {
                on_gone = true;
            } else if from
                .iter()
                .any(|d| self.seen.contains(d) || self.missing.contains_key(d))
            {
                return None;
            }
        }
        on_gone.then_some(base)
    }

    /// The devices that counted as gone since this was last asked, for the red flag (D15, M12). Never a game
    /// device: see [`Self::take_game_gone`].
    pub fn take_gone(&mut self) -> Vec<Gone> {
        std::mem::take(&mut self.gone_news)
    }

    /// The game devices that counted as gone since this was last asked (M15).
    pub fn take_game_gone(&mut self) -> Vec<GameGone> {
        std::mem::take(&mut self.game_news)
    }

    /// The game closed (M15, IDEAS.md "The six points, decided", point 6): its device is gone at the next step, no
    /// grace. What its inputs drive goes back to its default state (what they held let go, their overlays ended)
    /// and conditions reading it read off. A dropout under way ends there, with one piece of news. Done at the
    /// step, on the profile it runs (never one passed here that may not be it).
    ///
    /// The caller's part: from that step (the same wake), its inputs are no longer fed. Fed again, even a step
    /// late, the device is back afresh (as a stick plugged in again, M11), then away (a dropout) once they stop.
    pub fn game_closed(&mut self, device: DeviceId) {
        debug_assert!(device.is_game(), "a stick goes through its grace (D15)");
        // The next step must run, whatever the inputs (the step skip).
        self.touched += 1;
        if !self.closing.contains(&device) {
            self.closing.push(device);
        }
    }

    /// The games closed since the last step: gone now.
    fn close_games(&mut self, profile: &Profile) {
        for device in std::mem::take(&mut self.closing) {
            let known = self.seen.contains(&device) || self.missing.contains_key(&device);
            self.seen.retain(|&d| d != device);
            self.missing.remove(&device);
            // Never seen: nothing held, nothing to say.
            if !known {
                continue;
            }
            self.reset_device(profile, device);
            self.game_closed_now = true;
            self.game_news.push(GameGone {
                device,
                why: GameGoneWhy::Closed,
            });
        }
    }
}
