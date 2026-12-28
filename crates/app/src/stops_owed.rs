//! The stops owed to an add-on that died while it held something (IDEAS.md "The stops owed"): the game keeps what it
//! was given (the brakes at 60 %), nobody left to let go of it. A button let go while the add-on is away is kept here
//! and its `stop` told once the add-on is back; one still held then is told again by its `start`, as at any connect. An
//! add-on that ends cleanly lets go by itself: nothing owed. Pure.

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::game::command::GameCommand;
use sidestick_core::game::value::HoldAt;

/// A stop written less than this before the add-on's death was seen may never have been read (its pipe takes it anyway): told
/// again.
const MAYBE_LOST: Duration = Duration::from_secs(1);

/// One add-on's.
#[derive(Debug, Default)]
pub struct StopsOwed {
    /// What it was told to hold, a value with its numbers.
    held: BTreeMap<GameCommand, Option<HoldAt>>,
    /// Let go since: when its stop was written, None: it couldn't be (owed); what it was held at.
    stops: BTreeMap<GameCommand, (Option<Duration>, Option<HoldAt>)>,
    /// It died by itself and isn't back yet.
    died: bool,
}

impl StopsOwed {
    /// A `start`, written or not.
    pub fn started(&mut self, command: &GameCommand, at: Option<HoldAt>, written: bool) {
        if written {
            self.stops.remove(command);
            self.held.insert(command.clone(), at);
        }
    }

    /// A `stop`, written or not: owed only for something it was told to hold.
    pub fn stopped(&mut self, command: &GameCommand, written: bool, now: Duration) {
        if let Some(at) = self.held.remove(command) {
            (self.stops).insert(command.clone(), (written.then_some(now), at));
        }
    }

    /// It ended by itself.
    pub fn died(&mut self, now: Duration) {
        self.died = true;
        self.stops.retain(|_, (written, _)| match written {
            Some(at) => now.saturating_sub(*at) <= MAYBE_LOST,
            None => true,
        });
        self.stops
            .values_mut()
            .for_each(|(written, _)| *written = None);
    }

    /// Its stdin closed by us: it let go of everything as it ended.
    pub fn ended(&mut self) {
        *self = Self::default();
    }

    /// It's connected (back, or its game started again): the stops it's owed, once, with what each was held at.
    pub fn connected(&mut self) -> Vec<(GameCommand, Option<HoldAt>)> {
        let stops = std::mem::take(&mut self.stops);
        match std::mem::take(&mut self.died) {
            true => (stops.into_iter())
                .filter_map(|(c, (written, at))| written.is_none().then_some((c, at)))
                .collect(),
            false => Vec::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: fn(u64) -> Duration = Duration::from_secs;

    fn brake() -> GameCommand {
        GameCommand::new("fake", "brake").unwrap()
    }

    #[test]
    fn let_go_while_it_is_away_is_told_when_it_is_back() {
        let mut o = StopsOwed::default();
        o.started(&brake(), None, true);
        o.died(S(10));
        o.stopped(&brake(), false, S(11));
        // Pressed and let go again meanwhile, nothing written: still owed, once.
        o.started(&brake(), None, false);
        o.stopped(&brake(), false, S(12));
        assert_eq!(o.connected(), [(brake(), None)]);
        assert!(o.connected().is_empty());
        // The stop refused before its death was seen (the supervisor's tick).
        o.started(&brake(), None, true);
        o.stopped(&brake(), false, S(20));
        o.died(S(20));
        // It died again before it connected.
        o.died(S(30));
        assert_eq!(o.connected(), [(brake(), None)]);
    }

    /// Written just before it died: maybe never read. Long before: read.
    #[test]
    fn a_stop_written_as_it_died_is_told_again() {
        let mut o = StopsOwed::default();
        for (stop, owed) in [(S(10), true), (S(5), false)] {
            o.started(&brake(), None, true);
            o.stopped(&brake(), true, stop);
            o.died(S(10) + Duration::from_millis(100));
            assert_eq!(o.connected().len(), usize::from(owed), "{stop:?}");
        }
    }

    /// Nothing owed: a clean end, a press it never got, its game only started again, one held again since.
    #[test]
    fn nothing_owed() {
        let mut o = StopsOwed::default();
        o.started(&brake(), None, true);
        o.ended();
        o.stopped(&brake(), false, S(1));
        assert!(o.connected().is_empty());
        o.died(S(2));
        o.started(&brake(), None, false);
        o.stopped(&brake(), false, S(3));
        assert!(o.connected().is_empty(), "it never held it");
        o.started(&brake(), None, true);
        o.stopped(&brake(), true, S(4));
        assert!(o.connected().is_empty(), "no death between");
        o.started(&brake(), None, true);
        o.died(S(5));
        o.stopped(&brake(), false, S(6));
        o.started(&brake(), None, true);
        assert!(o.connected().is_empty(), "held again");
    }

    /// One of the user's own: what it was held at comes back with it, where it lets go too.
    #[test]
    fn a_stop_keeps_what_was_held() {
        use sidestick_core::game::value::Amount;
        let at = Some(HoldAt {
            at: Amount::thousandths(1000),
            then: Some(Amount::ZERO),
        });
        let mut o = StopsOwed::default();
        o.started(&brake(), at, true);
        o.died(S(10));
        o.stopped(&brake(), false, S(11));
        assert_eq!(o.connected(), [(brake(), at)]);
    }
}
