//! When closing the window asks first (DESIGN.md GUI "Quitting"): the window's ✕ and
//! Alt+F4 while On ask "You're about to quit SideStick, are you sure?" (Go to the tray, Quit, Cancel); Off they
//! quit at once. The app's own closes never ask: going to the tray, the dot's Quit, Windows shutting down (E5).
//!
//! eframe hands the app's own `ViewportCommand::Close` back through the same "close requested" as the ✕, so the
//! app says "we close ourselves" ([`Closing::ours`]) before each of its own closes. Pure, tested anywhere.

use crate::model::EngineState;

/// What a close request does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnClose {
    /// The window closes (the app ends, or goes to the tray when that's what the app asked).
    Close,
    /// Cancelled, the question shows.
    Ask,
    /// Cancelled, nothing new: the question shows already (a second ✕ or Alt+F4 while it asks).
    Keep,
}

/// The close requests, as a window sees them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Closing {
    /// The app closes the window itself (set just before its own `Close`), taken by the next request.
    ours: bool,
    /// The question shows.
    asking: bool,
}

impl Closing {
    /// The app closes the window itself now (Go to the tray, the dot's Quit, shutdown): the next request goes ahead.
    pub fn ours(&mut self) {
        self.ours = true;
        self.asking = false;
    }

    /// The question shows.
    pub fn asking(&self) -> bool {
        self.asking
    }

    /// Cancel or Escape: the question goes, the window stays.
    pub fn cancel(&mut self) {
        self.asking = false;
    }

    /// A close request came (the ✕, Alt+F4, the taskbar's "Close window", or the app's own): what it does.
    /// "Switching on…" counts as On; "switching off" as Off (on its way, nothing to lose).
    pub fn requested(&mut self, state: EngineState) -> OnClose {
        if std::mem::take(&mut self.ours) {
            return OnClose::Close;
        }
        if self.asking {
            return OnClose::Keep;
        }
        match state {
            EngineState::Off | EngineState::Stopping => OnClose::Close,
            EngineState::Starting | EngineState::On => {
                self.asking = true;
                OnClose::Ask
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn off_quits_at_once() {
        let mut c = Closing::default();
        assert_eq!(c.requested(EngineState::Off), OnClose::Close);
        assert_eq!(c.requested(EngineState::Stopping), OnClose::Close);
        assert!(!c.asking());
    }

    #[test]
    fn on_and_switching_on_ask() {
        for state in [EngineState::On, EngineState::Starting] {
            let mut c = Closing::default();
            assert_eq!(c.requested(state), OnClose::Ask);
            assert!(c.asking());
            // A second ✕ while it asks: the question stays.
            assert_eq!(c.requested(state), OnClose::Keep);
            c.cancel();
            assert!(!c.asking());
            assert_eq!(c.requested(state), OnClose::Ask);
        }
    }

    #[test]
    fn our_own_close_never_asks_and_only_once() {
        let mut c = Closing::default();
        // Go to the tray or Quit from the question: it goes, the question with it.
        assert_eq!(c.requested(EngineState::On), OnClose::Ask);
        c.ours();
        assert!(!c.asking());
        assert_eq!(c.requested(EngineState::On), OnClose::Close);
        // The flag is taken: the next ✕ asks again (a close cancelled elsewhere doesn't leave it set for good).
        assert_eq!(c.requested(EngineState::On), OnClose::Ask);
    }

    #[test]
    fn the_dots_quit_while_on_never_asks() {
        let mut c = Closing::default();
        c.ours();
        assert_eq!(c.requested(EngineState::On), OnClose::Close);
    }
}
