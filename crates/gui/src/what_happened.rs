//! The doctor's "What happened" block (DESIGN.md "The doctor" point 9, step 5): which one shows and when it opens the
//! window by itself. Pure, tested anywhere; the drawing is `doctor_window.rs`.

use sidestick_core::notice::StopCause;
use sidestick_core::setup::LastSession;

/// What the block shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Block {
    /// `run` switched off by itself in this session (case 2, live).
    Live(StopCause),
    /// The last session's crash or stop, not seen yet.
    Last(LastSession),
}

/// A stop in this session and what the window did with it.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct Live {
    /// The cause, for the block and the Off reason's words: until switched on again.
    pub cause: Option<StopCause>,
    /// Its block shows ("Got it" takes it away).
    block: bool,
    /// The block opened the window by itself already: once per stop, once per launch for the last session.
    opened: bool,
    /// On at the last frame: a stop is over at the Off-to-On edge only (its notice comes while the state still says On).
    was_on: bool,
}

impl Live {
    /// `run` switched off by itself: once Off, the window opens with its cause. The window's own give-up isn't one
    /// (the app ends then: the next start says it).
    pub fn stopped(&mut self, cause: StopCause) {
        if matches!(cause, StopCause::WindowCrashes | StopCause::WindowWontOpen) {
            return;
        }
        self.cause = Some(cause);
        self.block = true;
        self.opened = false;
    }

    /// Each frame, whether the engine is Starting or On: switching on again (Off to Starting), the stop is over, even
    /// if that Switch on then fails (its own reason shows, not the old stop's).
    pub fn follow(&mut self, on: bool) {
        if on && !self.was_on {
            self.cause = None;
            self.block = false;
        }
        self.was_on = on;
    }

    /// "Got it" on a live stop's block.
    pub fn got_it(&mut self) {
        self.block = false;
    }

    /// What the block shows: this session's stop first (the newest), else the last session's crash or stop not seen.
    pub fn block(&self, last: Option<LastSession>) -> Option<Block> {
        match (self.block, self.cause) {
            (true, Some(cause)) => Some(Block::Live(cause)),
            _ => last.filter(LastSession::has_block).map(Block::Last),
        }
    }

    /// The block opens the window by itself: once Off, once per stop, never on first run (its own doctor opens). True
    /// once, when it should open now.
    pub fn opens(&mut self, last: Option<LastSession>, on: bool, first_run: bool) -> bool {
        let open = !on && !first_run && !self.opened && self.block(last).is_some();
        self.opened |= open;
        open
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::setup::LastEnd;

    fn crash(seen: bool) -> Option<LastSession> {
        Some(LastSession {
            end: LastEnd::Crashed {
                cause: None,
                more: 0,
            },
            seen,
        })
    }

    #[test]
    fn a_stop_while_on_shows_once_off_and_ends_at_the_next_switch_on() {
        let mut live = Live::default();
        live.follow(true);
        // The notice comes while the state still says On: kept.
        live.stopped(StopCause::VJoyWrite);
        live.follow(true);
        assert_eq!(live.cause, Some(StopCause::VJoyWrite));
        assert!(!live.opens(None, true, false));
        live.follow(false);
        assert!(live.opens(None, false, false));
        // Once.
        assert!(!live.opens(None, false, false));
        assert_eq!(live.block(None), Some(Block::Live(StopCause::VJoyWrite)));
        // Switched on again: over.
        live.follow(true);
        assert_eq!((live.cause, live.block(None)), (None, None));
    }

    #[test]
    fn a_switch_on_that_fails_drops_the_old_stop() {
        let mut live = Live::default();
        live.stopped(StopCause::VJoyWrite);
        live.follow(false);
        // Starting (anything but Off), then back Off with its own failure: the old cause is gone.
        live.follow(true);
        live.follow(false);
        assert_eq!(live.cause, None);
    }

    #[test]
    fn got_it_takes_the_block_but_keeps_the_off_reason() {
        let mut live = Live::default();
        live.stopped(StopCause::VJoyWrite);
        live.got_it();
        assert_eq!(live.block(None), None);
        assert_eq!(live.cause, Some(StopCause::VJoyWrite));
    }

    #[test]
    fn the_last_session_s_block_opens_once_off_never_on_first_run() {
        let mut live = Live::default();
        assert!(!live.opens(crash(false), false, true));
        assert!(!live.opens(crash(false), true, false));
        assert!(!live.opens(crash(true), false, false));
        assert!(live.opens(crash(false), false, false));
        assert!(!live.opens(crash(false), false, false));
        // A stop now wins over the last session's crash, and opens again.
        live.stopped(StopCause::VJoyWrite);
        assert_eq!(
            live.block(crash(false)),
            Some(Block::Live(StopCause::VJoyWrite))
        );
        assert!(live.opens(crash(false), false, false));
        live.got_it();
        assert!(matches!(live.block(crash(false)), Some(Block::Last(_))));
    }

    #[test]
    fn the_window_s_own_give_up_isn_t_a_live_stop() {
        let mut live = Live::default();
        live.stopped(StopCause::WindowCrashes);
        assert_eq!((live.cause, live.block(None)), (None, None));
    }
}
