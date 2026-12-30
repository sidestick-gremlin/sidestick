//! The waits on the game (IDEAS.md "The waits on the game: the planning pass"): a macro's or an LED action's wait linked
//! to what an add-on reports, "Until Gear is down, or 3 s".
//!
//! A link is kept by name ([`Until`]), so a macro or LED preset mounted in another profile still means it: here it's
//! found in the profile (numbered, [`Profile::number_waits`]), and the game whose silence runs its fallback found with it.
//! The evaluator plays it ([`crate::eval`]): the game answering passes it, quiet freezes it, lost or gone runs its time.

use crate::game::GameInput;
use crate::input::{DeviceId, InputRef};
use crate::macros::{Until, UntilReads};
use crate::profile::{ActionKind, LedLine, Profile, merge_of, zone_input, zone_of};

impl Profile {
    /// The input a wait's link reads in this profile: a game state's value it numbers, a zone of that name (case aside).
    /// None: nothing to read (a name the profile doesn't number yet, a zone it hasn't); the wait's time runs.
    pub fn until_input(&self, until: &Until) -> Option<InputRef> {
        match &until.reads {
            UntilReads::State { game, state, is } => (self.games.iter())
                .find(|g| g.signature == *game)?
                .input_of(&GameInput::State { state, is }),
            UntilReads::Zone(name) => self.zone_named(name).map(zone_input),
        }
    }

    /// The game whose news (alive, quiet, lost or gone) a wait's link follows: its add-on, or the add-on under a zone's axis
    /// (a merge's first game axis). None: no game under it (a zone on a stick), so its time just runs, a plain wait.
    pub fn until_game(&self, until: &Until) -> Option<DeviceId> {
        match &until.reads {
            UntilReads::State { game, .. } => Some(DeviceId::game(game)),
            UntilReads::Zone(_) => self.game_under(self.until_input(until)?, 0),
        }
    }

    /// The game device an input comes from, through zones and merges.
    fn game_under(&self, input: InputRef, depth: u8) -> Option<DeviceId> {
        if input.device.is_game() {
            return Some(input.device);
        }
        // A zone reads its axis, a merge its axes: never deep, but a broken file mustn't loop.
        if depth > 8 {
            return None;
        }
        if let Some(m) = merge_of(input).and_then(|m| self.merges.get(m)) {
            return (m.from.iter()).find_map(|i| self.game_under(*i, depth + 1));
        }
        let z = zone_of(input)?;
        let stack = self.stacks.iter().find(|s| {
            (s.actions.iter()).any(|a| matches!(&a.kind, ActionKind::Zone(d) if d.zone == z))
        })?;
        self.game_under(stack.input, depth + 1)
    }

    /// Every wait linked to the game, in its macros (a button's own, a preset's mounted copy; not a cycle's rows, which
    /// never offer one) and its LED actions' two lists.
    pub fn waits(&self) -> impl Iterator<Item = &Until> {
        (self.stacks.iter().flat_map(|s| &s.actions)).flat_map(|a| action_waits(&a.kind))
    }

    /// The inputs its waits read, for the masked feed ([`Profile::game_reads`]: a name read only by a wait is fed too).
    pub fn wait_reads(&self) -> impl Iterator<Item = InputRef> + '_ {
        self.waits().filter_map(|u| self.until_input(u))
    }

    /// Every wait's link, to change (a zone renamed, a name of the user's renamed): its own macros and LED lists, and the
    /// mounted copies of presets (the preset itself isn't changed: a link reads the preset again at the next load, as a
    /// command renamed in a macro preset).
    pub(crate) fn edit_waits(&mut self, mut edit: impl FnMut(&mut Until)) {
        for a in self.stacks.iter_mut().flat_map(|s| &mut s.actions) {
            match &mut a.kind {
                ActionKind::Macro { steps, .. } if !steps.game_waits().is_empty() => {
                    steps.edit_waits(&mut edit);
                }
                kind => {
                    let Some((lines, off)) = kind.led_lists_mut() else {
                        continue;
                    };
                    for l in lines.iter_mut().chain(off) {
                        if let LedLine::Wait(_, Some(u)) = l {
                            edit(u);
                        }
                    }
                }
            }
        }
    }

    /// Numbers every game state its waits read, as a condition's are when the file is read: a preset mounted, a link made in
    /// the editor. Already numbered: nothing changes.
    pub fn number_waits(&mut self) {
        let names: Vec<(String, String, String)> = (self.waits())
            .filter_map(|u| match &u.reads {
                UntilReads::State { game, state, is } => {
                    Some((game.clone(), state.clone(), is.clone()))
                }
                UntilReads::Zone(_) => None,
            })
            .collect();
        for (game, state, is) in names {
            crate::game::game_inputs(&mut self.games, &game).state(&state, &is);
        }
    }
}

/// The waits linked to the game in one action: a macro's, an LED action's two lists, a Screen's light's.
pub fn action_waits(kind: &ActionKind) -> Box<dyn Iterator<Item = &Until> + '_> {
    match kind {
        ActionKind::Macro { steps, .. } => Box::new(steps.game_waits().iter().map(|w| &w.until)),
        _ => {
            let (lines, off) = kind.led_lists();
            Box::new(lines.iter().chain(off).filter_map(|l| match l {
                LedLine::Wait(_, Some(u)) => Some(u),
                _ => None,
            }))
        }
    }
}

#[cfg(test)]
mod tests;
