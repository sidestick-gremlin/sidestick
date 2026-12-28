//! The active modes (DESIGN.md "Mode switching"): a **base layer** set by hard switches, and **overlays** on
//! top from temporary and toggle switches, like keyboard firmware layers.
//!
//! - Overlays pile up: a new one covers what's under it, a mode at its level included, which comes back once the new
//!   one ends if its own input still holds it (M14: Alt held over a latched Missiles). A covered
//!   mode stays active; its stacks apply where the ones over it have none, like inheritance.
//! - The parent is master: ending an overlay ends the overlays of its descendants (EDGE_CASES M3).
//! - A hard switch only changes the base layer and ends no overlay (M4, X1).
//! - The input that started an overlay always ends it: its release for a temporary one, its next press for a
//!   toggle one, whatever the active modes say about that input by then (X2). The evaluator calls
//!   [`ModeState::released`] and [`ModeState::pressed_again`] for that.
//! - "Go to parent" goes to the active mode under the current one, never the tree parent (M9); with nothing
//!   to go back to it does nothing (M8).

use std::time::Duration;

use crate::input::InputRef;
use crate::profile::{ModeId, Profile};

/// How many past base modes "go to parent" can go back through.
const HISTORY: usize = 16;

/// How long the game's pick of a config must hold before it's taken (EDGE_CASES M17): an aircraft changing passes
/// through other rows for a moment (MSFS: its engine data and its category 0 to 2 ms apart in a recorded flight). Ample,
/// and unfelt on a seat change.
pub const GAME_STATE_SETTLE: Duration = Duration::from_millis(250);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverlayKind {
    Temporary,
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Overlay {
    mode: ModeId,
    kind: OverlayKind,
    /// The inputs holding it, the one that started it first; only they end it (X2). A toggle has one. A temporary one
    /// switched on again by another input while on keeps both, and ends when the last lets go (X13:
    /// Precision held by two zones ended when one left).
    inputs: Vec<InputRef>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModeState {
    base: ModeId,
    /// Earlier base modes, for "go to parent" (newest last).
    history: Vec<ModeId>,
    /// Bottom to top.
    overlays: Vec<Overlay>,
    /// The game state's config in charge (IDEAS.md "The game state layer"), picked by the game at each step.
    game_state: Option<ModeId>,
    /// Another pick waiting for [`GAME_STATE_SETTLE`], and since when: a half-updated game passes through other rows
    /// (EDGE_CASES M17).
    game_state_next: Option<(Option<ModeId>, Duration)>,
}

impl ModeState {
    /// The profile was edited (Live edit): every mode renumbered (a deleted one already mapped to its parent by
    /// `mode`), and the overlays' inputs (zones renumbered too; gone: the overlay ends).
    pub fn remap(
        &mut self,
        mode: impl Fn(ModeId) -> ModeId,
        input: impl Fn(InputRef) -> Option<InputRef>,
    ) {
        self.base = mode(self.base);
        // A config deleted (mapped to the default mode) is none: the next step picks again anyway.
        self.game_state = self.game_state.map(&mode).filter(|m| m.is_game_state());
        // A pick waiting: numbers may have moved; the next step's pick waits afresh.
        self.game_state_next = None;
        for h in &mut self.history {
            *h = mode(*h);
        }
        let mut active = vec![self.base];
        self.overlays.retain_mut(|o| {
            o.mode = mode(o.mode);
            // Fallen back on a mode active already (its parent, usually): it just ends.
            if active.contains(&o.mode) {
                return false;
            }
            active.push(o.mode);
            // Each holder renumbered; one gone lets go; the overlay ends with its last.
            o.inputs = o.inputs.iter().filter_map(|&i| input(i)).collect();
            !o.inputs.is_empty()
        });
    }

    pub fn new(start: ModeId) -> Self {
        Self {
            base: start,
            history: Vec::new(),
            overlays: Vec::new(),
            game_state: None,
            game_state_next: None,
        }
    }

    /// The active modes, base first, then the overlays bottom to top.
    pub fn active(&self) -> Vec<ModeId> {
        std::iter::once(self.base)
            .chain(self.overlays.iter().map(|o| o.mode))
            .collect()
    }

    /// Whether this mode is active (as [`ModeState::active`] would say, without making the list), or this game
    /// state's config is the one in charge ("mode is active" reads both: IDEAS.md "The game state layer").
    pub fn is_active(&self, mode: ModeId) -> bool {
        self.base == mode
            || self.overlays.iter().any(|o| o.mode == mode)
            || self.game_state == Some(mode)
    }

    /// The game state's config in charge, if one is.
    pub fn game_state(&self) -> Option<ModeId> {
        self.game_state
    }

    /// The game picked this config (or none). True if it changed.
    pub fn set_game_state(&mut self, config: Option<ModeId>) -> bool {
        self.game_state_next = None;
        std::mem::replace(&mut self.game_state, config) != config
    }

    /// The game's pick at `now`, taken once it has held for [`GAME_STATE_SETTLE`] (`at_once`: a game closed, nothing
    /// half-updated to wait for). True if the config in charge changed.
    pub fn pick_game_state(
        &mut self,
        picked: Option<ModeId>,
        now: Duration,
        at_once: bool,
    ) -> bool {
        if picked == self.game_state {
            self.game_state_next = None;
            return false;
        }
        let since = match self.game_state_next {
            Some((next, since)) if next == picked => since,
            _ => now,
        };
        if at_once || now >= since + GAME_STATE_SETTLE {
            return self.set_game_state(picked);
        }
        self.game_state_next = Some((picked, since));
        false
    }

    /// When a waiting pick is taken, if one waits.
    pub fn game_state_due(&self) -> Option<Duration> {
        self.game_state_next
            .map(|(_, since)| since + GAME_STATE_SETTLE)
    }

    /// The modes an input's stack is looked for in, first match wins: the overlays top to bottom (each with
    /// its own stacks only), then the base mode and its parents, then the game state's config in charge, then the
    /// default mode (IDEAS.md "The game state layer", point 1: a user's mode beats the config).
    pub fn search_order(&self, profile: &Profile) -> Vec<ModeId> {
        let mut order: Vec<ModeId> = self.overlays.iter().rev().map(|o| o.mode).collect();
        let mut current = Some(self.base);
        for _ in 0..=profile.modes.len() {
            let Some(m) = current else { break };
            if !order.contains(&m) {
                order.push(m);
            }
            current = profile.mode_parent(m);
        }
        if let Some(config) = self.game_state {
            let at = (order.iter())
                .position(|&m| m == ModeId::DEFAULT)
                .unwrap_or(order.len());
            order.insert(at, config);
        }
        order
    }

    /// Hard switch: the base layer becomes `mode`. Overlays stay (M4, X1).
    pub fn hard(&mut self, mode: ModeId) {
        if mode != self.base {
            self.history.push(self.base);
            if self.history.len() > HISTORY {
                self.history.remove(0);
            }
            self.base = mode;
        }
    }

    /// A temporary or toggle switch turned `mode` on, from `input`.
    pub fn start_overlay(
        &mut self,
        profile: &Profile,
        mode: ModeId,
        kind: OverlayKind,
        input: InputRef,
    ) {
        // Held temporarily already, again temporarily by another input: one more holder, nothing else changes (X13:
        // the mode stays where it is in the pile, its child overlays with it).
        if kind == OverlayKind::Temporary
            && let Some(o) = (self.overlays.iter_mut())
                .find(|o| o.mode == mode && o.kind == OverlayKind::Temporary)
        {
            if !o.inputs.contains(&input) {
                o.inputs.push(input);
            }
            return;
        }
        // The pile (M14): what's there stays, covered. The same mode on again (another kind) moves to the top, its new
        // input now the one that ends it (X2).
        if self.overlays.iter().any(|o| o.mode == mode) {
            self.end(profile, mode);
        }
        self.overlays.push(Overlay {
            mode,
            kind,
            inputs: vec![input],
        });
    }

    /// A toggle switch for `mode`: on if it's off, off if it's on.
    pub fn toggle(&mut self, profile: &Profile, mode: ModeId, input: InputRef) {
        if self.overlays.iter().any(|o| o.mode == mode) {
            self.end(profile, mode);
        } else {
            self.start_overlay(profile, mode, OverlayKind::Toggle, input);
        }
    }

    /// "Go to parent": the top overlay ends; with none, the previous base mode comes back (M9); else nothing (M8).
    pub fn parent(&mut self, profile: &Profile) {
        if let Some(top) = self.overlays.last().map(|o| o.mode) {
            self.end(profile, top);
        } else if let Some(previous) = self.history.pop() {
            self.base = previous;
        }
    }

    /// `input` was released (or went offline): it lets go of the temporary overlays it holds, and those it was the last
    /// to hold end (X2, X13).
    pub fn released(&mut self, profile: &Profile, input: InputRef) {
        self.let_go(profile, input, |o| o.kind == OverlayKind::Temporary);
    }

    /// `input` lets go of the overlays `which` picks; those left with no holder end (and their descendants, M3).
    fn let_go(&mut self, profile: &Profile, input: InputRef, which: impl Fn(&Overlay) -> bool) {
        let mut ended = Vec::new();
        for o in self.overlays.iter_mut().filter(|o| which(o)) {
            if let Some(i) = o.inputs.iter().position(|&h| h == input) {
                o.inputs.remove(i);
                if o.inputs.is_empty() {
                    ended.push(o.mode);
                }
            }
        }
        for m in ended {
            self.end(profile, m);
        }
    }

    /// `input` was pressed: the toggle overlays it started end (X2). True if one did: that press is used up,
    /// so it doesn't also switch something on.
    pub fn pressed_again(&mut self, profile: &Profile, input: InputRef) -> bool {
        let ended: Vec<ModeId> = self
            .overlays
            .iter()
            .filter(|o| o.kind == OverlayKind::Toggle && o.inputs.contains(&input))
            .map(|o| o.mode)
            .collect();
        for &m in &ended {
            self.end(profile, m);
        }
        !ended.is_empty()
    }

    /// The base mode.
    pub fn base(&self) -> ModeId {
        self.base
    }

    /// The inputs that started the overlays on now, of either kind.
    pub fn started_by(&self) -> Vec<InputRef> {
        self.overlays
            .iter()
            .flat_map(|o| o.inputs.iter().copied())
            .collect()
    }

    /// `input`'s device is gone (D15): it lets go of the overlays it holds, of either kind; those it was the last to
    /// hold end.
    pub fn gone(&mut self, profile: &Profile, input: InputRef) {
        self.let_go(profile, input, |_| true);
    }

    /// The inputs holding temporary overlays now, to watch for their release.
    pub fn held_by(&self) -> Vec<InputRef> {
        self.overlays
            .iter()
            .filter(|o| o.kind == OverlayKind::Temporary)
            .flat_map(|o| o.inputs.iter().copied())
            .collect()
    }

    /// Ends the overlay of `mode`, and the overlays of its descendants (M3).
    fn end(&mut self, profile: &Profile, mode: ModeId) {
        self.overlays
            .retain(|o| o.mode != mode && !profile.mode_is_within(o.mode, mode));
    }
}

#[cfg(test)]
mod tests {
    use uuid::Uuid;

    use super::*;
    use crate::input::{Control, DeviceId};
    use crate::profile::Mode;

    /// The tree of DESIGN.md: Default → Flight, Default → Combat → Missile.
    fn profile() -> Profile {
        let mode = |name: &str, parent| Mode {
            id: crate::profile::ItemId::default(), // not read by the mode switching
            name: name.into(),
            parent,
            color: None,
        };
        Profile {
            modes: vec![
                mode("Flight", ModeId::DEFAULT),
                mode("Combat", ModeId::DEFAULT),
                mode("Missile", ModeId(2)),
            ],
            ..Profile::default()
        }
    }
    const FLIGHT: ModeId = ModeId(1);
    const COMBAT: ModeId = ModeId(2);
    const MISSILE: ModeId = ModeId(3);

    fn button(n: u16) -> InputRef {
        InputRef {
            device: DeviceId(Uuid::from_u128(1)),
            control: Control::Button(n),
        }
    }

    #[test]
    fn a_hard_switch_keeps_the_overlay_of_another_branch() {
        // DESIGN.md reference example: in Combat, Missile on (toggle); hard switch to Flight: Missile stays.
        let p = profile();
        let mut s = ModeState::new(COMBAT);
        s.toggle(&p, MISSILE, button(5));
        assert_eq!(s.active(), [COMBAT, MISSILE]);
        s.hard(FLIGHT);
        assert_eq!(s.active(), [FLIGHT, MISSILE]);
        // Its stacks come first, then Flight's, then the default mode's.
        assert_eq!(s.search_order(&p), [MISSILE, FLIGHT, ModeId::DEFAULT]);
        // The input that started it ends it (X2).
        assert!(s.pressed_again(&p, button(5)));
        assert_eq!(s.active(), [FLIGHT]);
    }

    #[test]
    fn a_temporary_overlay_ends_on_release_only_of_its_own_input() {
        let p = profile();
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
        s.released(&p, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT]);
        s.released(&p, button(1));
        assert_eq!(s.active(), [ModeId::DEFAULT]);
    }

    /// X13: Precision switched on temporarily by two zones ended when the one that came last left,
    /// the other still holding it.
    #[test]
    fn a_temporary_mode_held_by_two_inputs_ends_with_the_last() {
        let p = profile();
        for (first, last) in [(button(1), button(2)), (button(2), button(1))] {
            let mut s = ModeState::new(ModeId::DEFAULT);
            s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
            s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(3));
            s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(2));
            assert_eq!(
                s.active(),
                [ModeId::DEFAULT, COMBAT, MISSILE],
                "one more holder: nothing moves, its child stays"
            );
            assert_eq!(s.held_by(), [button(1), button(2), button(3)]);
            s.released(&p, first);
            assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT, MISSILE]);
            s.released(&p, last);
            assert_eq!(
                s.active(),
                [ModeId::DEFAULT],
                "the last let go: Missile with it (M3)"
            );
        }
        // A holder's device gone (D15) lets go the same way.
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(2));
        s.gone(&p, button(1));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT]);
        // Renumbered with one holder gone (an edit while On): the other still holds it.
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
        s.remap(|m| m, |i| (i != button(2)).then_some(i));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT]);
        s.released(&p, button(1));
        assert_eq!(s.active(), [ModeId::DEFAULT]);
        // A toggle stays one input's: a temporary switch on a toggled mode takes it over, as before (X2).
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.toggle(&p, COMBAT, button(1));
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(2));
        s.released(&p, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT]);
    }

    #[test]
    fn the_parent_overlay_is_master() {
        // M3: hold X → Combat, hold Y → Missile (its child), release X first: both end.
        let p = profile();
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
        s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT, MISSILE]);
        s.released(&p, button(1));
        assert_eq!(s.active(), [ModeId::DEFAULT]);
        // Y released later: nothing left to end, nothing breaks.
        s.released(&p, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT]);
    }

    #[test]
    fn an_overlay_covers_its_level_and_uncovers_it_on_release() {
        // M14: Combat held, Missile held over it (its child); Flight, on Combat's level, covers both.
        let p = profile();
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.start_overlay(&p, COMBAT, OverlayKind::Temporary, button(1));
        s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(2));
        s.start_overlay(&p, FLIGHT, OverlayKind::Temporary, button(3));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT, MISSILE, FLIGHT]);
        // Flight's stacks first; where it has none, Missile's, then Combat's: covered, still active.
        assert_eq!(
            s.search_order(&p),
            [FLIGHT, MISSILE, COMBAT, ModeId::DEFAULT]
        );
        assert!(s.is_active(MISSILE));
        // Flight let go: Missile and Combat are back, their buttons still held.
        s.released(&p, button(3));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT, MISSILE]);
        // A covered one ends by its own input, unseen under the one on top.
        s.start_overlay(&p, FLIGHT, OverlayKind::Temporary, button(3));
        s.released(&p, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT, COMBAT, FLIGHT]);
        // The parent is master, covered or not (M3): Combat let go ends nothing but itself here.
        s.released(&p, button(1));
        assert_eq!(s.active(), [ModeId::DEFAULT, FLIGHT]);
    }

    #[test]
    fn the_same_mode_on_again_moves_to_the_top() {
        let p = profile();
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.toggle(&p, MISSILE, button(5));
        s.start_overlay(&p, FLIGHT, OverlayKind::Temporary, button(3));
        s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT, FLIGHT, MISSILE]);
        // Its new input ends it now (X2); the toggle's press does nothing to it.
        assert!(!s.pressed_again(&p, button(5)));
        s.released(&p, button(2));
        assert_eq!(s.active(), [ModeId::DEFAULT, FLIGHT]);
    }

    #[test]
    fn go_to_parent_follows_what_is_active() {
        // M9: Missile over Flight: "go to parent" ends Missile, back to Flight (not Combat).
        let p = profile();
        let mut s = ModeState::new(COMBAT);
        s.toggle(&p, MISSILE, button(5));
        s.hard(FLIGHT);
        s.parent(&p);
        assert_eq!(s.active(), [FLIGHT]);
        // Then back through the hard switches: Combat, before Flight.
        s.parent(&p);
        assert_eq!(s.active(), [COMBAT]);
        // M8: nothing more to go back to: nothing happens.
        s.parent(&p);
        assert_eq!(s.active(), [COMBAT]);
        // M9, odd case: Missile by a hard switch from Default; go to parent: Default, not Combat.
        let mut s = ModeState::new(ModeId::DEFAULT);
        s.hard(MISSILE);
        s.parent(&p);
        assert_eq!(s.active(), [ModeId::DEFAULT]);
    }

    #[test]
    fn a_base_mode_inherits_from_its_parents() {
        let p = profile();
        let s = ModeState::new(MISSILE);
        assert_eq!(s.search_order(&p), [MISSILE, COMBAT, ModeId::DEFAULT]);
        // An overlay brings only its own stacks: Missile over Flight doesn't bring Combat's.
        let mut s = ModeState::new(FLIGHT);
        s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(1));
        assert_eq!(s.search_order(&p), [MISSILE, FLIGHT, ModeId::DEFAULT]);
    }

    /// The game state layer (IDEAS.md): the config in charge comes after the base and its parents, before the default
    /// mode; "mode is active" reads it.
    #[test]
    fn the_game_states_config_sits_above_the_default_mode() {
        let p = profile();
        let config = ModeId::game_state(0);
        let mut s = ModeState::new(MISSILE);
        assert!(s.set_game_state(Some(config)));
        assert!(!s.set_game_state(Some(config)), "the same: no change");
        assert_eq!(
            s.search_order(&p),
            [MISSILE, COMBAT, config, ModeId::DEFAULT]
        );
        assert!(s.is_active(config));
        assert_eq!(s.active(), [MISSILE], "the tree's modes only");
        // Deleted by a live edit (mapped to the default mode): none.
        s.remap(
            |m| {
                if m.is_game_state() {
                    ModeId::DEFAULT
                } else {
                    m
                }
            },
            Some,
        );
        assert_eq!(s.game_state(), None);
        assert_eq!(s.search_order(&p), [MISSILE, COMBAT, ModeId::DEFAULT]);
    }

    #[test]
    fn a_held_overlay_stays_while_the_base_changes() {
        // Missile held (temporary) in Combat, then a hard switch to Flight underneath.
        let p = profile();
        let mut s = ModeState::new(COMBAT);
        s.start_overlay(&p, MISSILE, OverlayKind::Temporary, button(25));
        s.hard(FLIGHT);
        assert_eq!(s.active(), [FLIGHT, MISSILE]);
        assert_eq!(s.search_order(&p), [MISSILE, FLIGHT, ModeId::DEFAULT]);
        // Released: Flight alone, the base chosen meanwhile.
        s.released(&p, button(25));
        assert_eq!(s.active(), [FLIGHT]);
    }
}
