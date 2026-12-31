//! While On, which modes the device view looks through, without egui (tested anywhere): the devices', again at each mode switch (DESIGN.md
//! "Which mode the editing view shows"). Held still while a Screen's window is open: another mode's stacks under it would take a light
//! being edited for gone (EDGE_CASES G34).

use sidestick_core::profile::ItemId;

use crate::model::Look;

/// What the view remembers of the modes between frames.
#[derive(Debug, Clone, Default)]
pub struct ModeFollow {
    /// The active modes last seen while On: a change is a mode switch, the view follows the devices again.
    pub seen: Vec<ItemId>,
    /// A switch while the view was held: followed once it's let go.
    missed: bool,
}

impl ModeFollow {
    /// Each frame: `active` the engine's modes (none while Off), `hold` whether the view stays put, `shown` the mode it shows. Some: the
    /// look to send, even when it's the same one (already following): the view is rebuilt on the new modes at once, not at the
    /// controller's next second.
    pub fn next(
        &mut self,
        active: Vec<ItemId>,
        hold: bool,
        look: Look,
        shown: Option<ItemId>,
    ) -> Option<Look> {
        let switched = active != self.seen;
        self.seen = active;
        if hold {
            self.missed |= switched;
            return (!look.held).then_some(Look { held: true, ..look });
        }
        // Let go by going somewhere else (a link of the window): that's where the view stays.
        let missed = std::mem::take(&mut self.missed) && look.held;
        if !switched && !missed {
            return look.held.then_some(Look {
                held: false,
                ..look
            });
        }
        Some(if self.seen.is_empty() {
            // Off (or no modes): it stays where it is, as a mode picked.
            Look {
                live: false,
                held: false,
                mode: shown.or(look.mode),
                ..look
            }
        } else {
            Look {
                live: true,
                held: false,
                ..look
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEFAULT: ItemId = ItemId(0);
    const COMBAT: ItemId = ItemId(1);

    /// The view as the window keeps it: each look sent is the one asked next.
    struct View {
        follow: ModeFollow,
        look: Look,
    }

    impl View {
        /// On in Default, following the devices.
        fn on() -> Self {
            let mut v = Self {
                follow: ModeFollow::default(),
                look: Look::default(),
            };
            assert!(v.frame(&[DEFAULT], false));
            assert!(v.look.live && !v.look.held);
            v
        }

        /// A frame; whether a look was sent.
        fn frame(&mut self, active: &[ItemId], hold: bool) -> bool {
            let sent = (self.follow).next(active.to_vec(), hold, self.look, Some(DEFAULT));
            self.look = sent.unwrap_or(self.look);
            sent.is_some()
        }
    }

    #[test]
    fn a_mode_switch_is_followed_again_after_a_mode_picked() {
        let mut v = View::on();
        assert!(!v.frame(&[DEFAULT], false), "nothing changed");
        v.look = Look {
            mode: Some(COMBAT),
            live: false,
            ..v.look
        };
        assert!(!v.frame(&[DEFAULT], false) && !v.look.live);
        // Sent though it follows already: the view is built on the new modes at once.
        assert!(v.frame(&[COMBAT, DEFAULT], false) && v.look.live);
        assert!(v.frame(&[DEFAULT], false) && v.look.live);
        // Off: it stays on the mode shown.
        assert!(v.frame(&[], false));
        assert_eq!((v.look.live, v.look.mode), (false, Some(DEFAULT)));
    }

    /// A Screen's window open (EDGE_CASES G34): held once, no switch moves the view, followed when it closes.
    #[test]
    fn a_switch_under_a_screens_window_waits_for_it_to_close() {
        let mut v = View::on();
        assert!(v.frame(&[DEFAULT], true) && v.look.held && v.look.live);
        let held = v.look;
        for active in [&[COMBAT, DEFAULT][..], &[DEFAULT], &[], &[COMBAT, DEFAULT]] {
            assert!(!v.frame(active, true));
            assert_eq!(v.look, held);
            assert_eq!(v.follow.seen, active, "the tree lights the modes meanwhile");
        }
        assert!(v.frame(&[COMBAT, DEFAULT], false));
        assert!(v.look.live && !v.look.held);
        assert!(!v.frame(&[COMBAT, DEFAULT], false), "once");
    }

    /// No switch meanwhile: a mode picked stays picked.
    #[test]
    fn a_window_closed_with_no_switch_leaves_the_mode_picked() {
        let mut v = View::on();
        v.look = Look {
            mode: Some(COMBAT),
            live: false,
            ..v.look
        };
        let picked = v.look;
        assert!(v.frame(&[DEFAULT], true) && v.look.held);
        assert!(v.frame(&[DEFAULT], false));
        assert_eq!(v.look, picked);
    }

    /// Switched off under the window: Off once it closes, on the mode it showed.
    #[test]
    fn switched_off_under_the_window() {
        let mut v = View::on();
        v.frame(&[DEFAULT], true);
        assert!(!v.frame(&[], true) && v.look.live);
        assert!(v.frame(&[], false));
        assert_eq!((v.look.live, v.look.held), (false, false));
        assert_eq!(v.look.mode, Some(DEFAULT));
    }

    /// A link of the window goes to another mode's input: a switch missed meanwhile doesn't take the view away from it.
    #[test]
    fn a_link_out_of_the_window_wins_over_a_switch_missed() {
        let mut v = View::on();
        v.frame(&[DEFAULT], true);
        v.frame(&[COMBAT, DEFAULT], true);
        v.look = Look {
            mode: Some(DEFAULT),
            ..Look::default()
        };
        assert!(!v.frame(&[COMBAT, DEFAULT], false));
        assert_eq!((v.look.live, v.look.mode), (false, Some(DEFAULT)));
        assert!(v.frame(&[DEFAULT], false) && v.look.live, "the next switch");
    }
}
