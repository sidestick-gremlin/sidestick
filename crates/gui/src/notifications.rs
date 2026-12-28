//! The notifications as the GUI keeps them (DESIGN.md "GUI", views and navigation, point 7): the column's list
//! (repeats merged, "×3"), what's unread and its worst level (the bell), and the toasts. Pure: tested anywhere.

use std::time::Duration;

use sidestick_core::notice::{Home, MERGE_WINDOW, Notice};

use sidestick_core::level::Level;

/// How long a toast stays before it goes to its home (a red flag stays until clicked): time it's seen, not time
/// passing ("Toasts that stack", point 2).
pub const TOAST_FOR: Duration = Duration::from_secs(6);
/// The most toasts shown at once: the newest, the front one and two tucked behind it.
pub const MAX_TOASTS: usize = 3;
/// The most waiting behind the shown ones: past it, the oldest that aren't red go straight to
/// their home (the bell for an event).
pub const MAX_WAITING: usize = 3;

/// The most one look charges: the window draws at least 4 times a second while a toast shows, so a longer gap (a
/// stalled frame, a hung GPU) wasn't time anyone could see the toast.
pub const MAX_CHARGE: Duration = Duration::from_secs(1);

/// A wait's safety net: this long in view, its end not come, it gets its clock.
pub const WAIT_LIMIT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct Entry {
    pub notice: Notice,
    pub level: Level,
    pub title: String,
    pub detail: String,
    /// Local time it came, "22:41".
    pub clock: String,
    /// How many times in a row (merged repeats).
    pub count: u32,
    /// When it last came (time since the window opened).
    pub at: Duration,
    /// Shown as a toast until then (None: not a toast, or gone); a red flag until it's clicked.
    pub toast: Toast,
    /// Its place in the stack: a story's next turn takes the place of the toast it replaces (point 7: a wait changes
    /// in place).
    pub slot: u64,
}

impl Entry {
    /// A line in the notifications' column: an event, the bell's (DESIGN.md "The doctor", "Every toast has a home"). The
    /// doctor's and a device's health only toast: their home already shows them, so they go once their toast does.
    pub fn listed(&self) -> bool {
        self.notice.home() == Home::Bell
    }

    /// Its detail is drawn struck through: a doctor's finding fixed, its old title.
    pub fn struck(&self) -> bool {
        matches!(
            self.notice,
            Notice::Setup {
                change: sidestick_core::setup::Change::Fixed,
                ..
            }
        )
    }
}

/// Said by the doctor: a setup finding (a device offline while Off too) or a device dropping out. A click on its toast
/// opens the doctor, and the doctor's window open hushes them. Who says it, not where it goes
/// ([`Entry::listed`]): the doctor's offline is the bell's.
pub fn doctors(notice: &Notice) -> bool {
    matches!(notice, Notice::Setup { .. } | Notice::Dropouts { .. })
}

/// The column's clear button, in its three stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClearStage {
    /// "Clear": the yellow ones and lower.
    Some,
    /// "Clear all": everything.
    All,
    /// "Close": the column empty, the button closes it.
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Toast {
    None,
    /// Its time left, counted down only while it can be seen.
    Timed(Duration),
    UntilClicked,
    /// A wait ([`Notice::waits`]): no clock until its story's next notice, only the time it's been seen (the safety
    /// net, [`WAIT_LIMIT`]).
    Waits(Duration),
}

#[derive(Debug, Default)]
pub struct Notifications {
    /// Oldest first: the column's lines ([`Entry::listed`]) and the other toasts still up.
    pub entries: Vec<Entry>,
    /// How many of the column's lines came since it was last open (the last ones listed).
    unread: usize,
    /// How many orange or red notices came, repeats included: the silent open behind the game watches it.
    serious: u64,
    /// "Clear" was clicked: the button now says "Clear all", until the column closes.
    armed: bool,
    /// The last look at the stack, and whether it could be seen then: the time since is charged to the shown toasts
    /// only if it could. None: no look yet in this window.
    looked: Option<(Duration, bool)>,
    /// The bell's toasts sent straight to it by a long queue: the stack's "+N in the bell". Back to 0 when the
    /// column opens or the stack empties.
    in_bell: usize,
    /// The next new toast's place in the stack.
    next_slot: u64,
}

/// The stack, as shown now (by index in `entries`).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Stack {
    /// The toasts shown, oldest first: the last is the front one.
    pub shown: Vec<usize>,
    /// How many wait their turn behind them.
    pub waiting: usize,
    /// "+N in the bell".
    pub in_bell: usize,
}

impl Notifications {
    /// A new notice, worded. Merged with the last one when it's the same event, within [`MERGE_WINDOW`].
    pub fn push(
        &mut self,
        notice: Notice,
        (title, detail): (String, String),
        clock: String,
        now: Duration,
    ) {
        let level = notice.level();
        // Blue: the session log only (DESIGN.md GUI "Levels").
        if !level.notifies() {
            return;
        }
        if level >= Level::Orange {
            self.serious += 1;
        }
        // What the level says (core, DESIGN.md GUI "Levels"): red sticks, blue and gray only go to the column.
        let toast = if !level.toasts() {
            Toast::None
        } else if notice.sticks() || asks(&notice).is_some() {
            // A red flag, or a toast that asks: until it's clicked or answered.
            Toast::UntilClicked
        } else if notice.waits() {
            Toast::Waits(Duration::ZERO)
        } else {
            Toast::Timed(TOAST_FOR)
        };
        // One toast per story: "gone" replaces that device's "offline" toast, "back"
        // too, a finding's "fixed" its finding; the column keeps them all as history. The next turn takes the replaced
        // toast's place (point 7, a wait changes in place); one already clicked away or in the bell: a new arrival.
        let mut slot = None;
        if let Some(story) = notice.story() {
            for e in &mut self.entries {
                if e.notice.story().as_ref() == Some(&story) {
                    if e.toast != Toast::None {
                        slot = Some(e.slot);
                    }
                    e.toast = Toast::None;
                }
            }
        }
        if let Some(last) = self.entries.last_mut()
            && last.notice.same_event(&notice)
            && now.saturating_sub(last.at) < MERGE_WINDOW
        {
            last.count += 1;
            last.at = now;
            last.detail = detail;
            last.clock = clock;
            last.notice = notice;
            if toast != Toast::None {
                last.toast = toast;
            }
            self.overflow();
            return;
        }
        let listed = notice.home() == Home::Bell;
        self.entries.push(Entry {
            notice,
            level,
            title,
            detail,
            clock,
            count: 1,
            at: now,
            toast,
            slot: slot.unwrap_or_else(|| {
                self.next_slot += 1;
                self.next_slot
            }),
        });
        if listed {
            self.unread += 1;
        }
        self.overflow();
    }

    /// How many orange or red notices came since the start, repeats included.
    pub fn serious(&self) -> u64 {
        self.serious
    }

    pub fn unread(&self) -> usize {
        self.unread
    }

    /// The column's lines, oldest first.
    pub fn listed(&self) -> impl DoubleEndedIterator<Item = &Entry> {
        self.entries.iter().filter(|e| e.listed())
    }

    /// The worst level among the unread ones: the bell's color.
    pub fn worst_unread(&self) -> Option<Level> {
        self.listed().rev().take(self.unread).map(|e| e.level).max()
    }

    /// The column was opened: everything is read, "+N in the bell" too.
    pub fn read_all(&mut self) {
        self.unread = 0;
        self.in_bell = 0;
    }

    /// Whether "Clear" has anything to clear: a yellow, blue or gray one (green ones aren't listed).
    pub fn clearable(&self) -> bool {
        self.listed().any(|e| e.level <= Level::Yellow)
    }

    /// "Clear": the yellow ones and lower go for good (the session log keeps them); red and
    /// orange stay, to be read. The unread count keeps only the ones that stay.
    pub fn clear(&mut self) {
        self.unread = (self.listed().rev().take(self.unread))
            .filter(|e| e.level > Level::Yellow)
            .count();
        self.entries
            .retain(|e| !e.listed() || e.level > Level::Yellow);
    }

    /// The column's button: "Clear" first (the yellow ones and lower), then "Clear all" (two stages;
    /// "Clear all" at once when only red and orange are left), then "Close" once empty.
    pub fn clear_button(&self) -> ClearStage {
        match () {
            _ if self.clearable() && !self.armed => ClearStage::Some,
            _ if self.listed().next().is_some() => ClearStage::All,
            _ => ClearStage::Close,
        }
    }

    /// The button clicked: "Clear" clears and turns it into "Clear all"; "Clear all" empties the column, red and orange
    /// too (what's still wrong shows in the footer, the doctor and the cards; the column is history), and
    /// turns it into "Close". `true`: "Close", the column closes.
    pub fn press_clear(&mut self) -> bool {
        match self.clear_button() {
            ClearStage::Some => {
                self.clear();
                self.armed = true;
            }
            ClearStage::All => {
                // The column only: a doctor's toast still up stays (an asking one waits for its answer).
                self.entries.retain(|e| !e.listed());
                self.unread = 0;
                self.armed = false;
            }
            ClearStage::Close => return true,
        }
        false
    }

    /// The column closed: its button starts at "Clear" again.
    pub fn disarm(&mut self) {
        self.armed = false;
    }

    /// The doctor's window is open: its toasts go (its cards say the same); the column keeps those that are events.
    /// "Not hidden from games" toasts: none during first run's hard stops (it would frighten a new
    /// user; a device just added isn't hidden yet, the pre-map comes first). Still in the column.
    pub fn hush_not_hidden(&mut self) {
        for e in &mut self.entries {
            if matches!(
                &e.notice,
                sidestick_core::notice::Notice::Setup {
                    problem: sidestick_core::setup::Problem::NotHidden { .. },
                    ..
                }
            ) {
                e.toast = Toast::None;
            }
        }
    }

    pub fn hush_doctors(&mut self) {
        for e in &mut self.entries {
            if doctors(&e.notice) {
                e.toast = Toast::None;
            }
        }
    }

    /// One side's toasts waiting or shown, oldest first (by their place in the stack), by index in `entries`.
    fn active(&self, right: bool) -> Vec<usize> {
        let mut active: Vec<usize> = (0..self.entries.len())
            .filter(|&i| self.entries[i].toast != Toast::None)
            .filter(|&i| on_the_right(&self.entries[i].notice) == right)
            .collect();
        active.sort_by_key(|&i| self.entries[i].slot);
        active
    }

    /// The toasts shown: each side's newest, the left one's first. A side never takes the other's places.
    fn shown(&self) -> Vec<usize> {
        let newest = |right| {
            let mut side = self.active(right);
            side.split_off(side.len().saturating_sub(MAX_TOASTS))
        };
        let mut shown = newest(false);
        shown.extend(newest(true));
        shown
    }

    /// A long queue: past [`MAX_WAITING`] waiting behind the shown ones, the oldest that aren't red go straight to their
    /// home, waits included (a hub's hiccup); a red one
    /// never does (with reds, the stack may grow past 6).
    fn overflow(&mut self) {
        let active = self.active(false);
        let mut waiting = active.len().saturating_sub(MAX_TOASTS);
        let waiters = active[..waiting].to_vec();
        for i in waiters {
            if waiting <= MAX_WAITING {
                break;
            }
            if matches!(self.entries[i].toast, Toast::Timed(_) | Toast::Waits(_)) {
                self.entries[i].toast = Toast::None;
                // To its home: "+N in the bell" counts only the bell's.
                if self.entries[i].listed() {
                    self.in_bell += 1;
                }
                waiting -= 1;
            }
        }
    }

    /// A look at the stack at `now` (each frame); `seen`: it can be seen now (the window in front and not minimized, no
    /// tutorial's shade over it, the mouse not over the stack). The time since the last look is charged to the shown timed toasts only if the
    /// stack could be seen then too (point 2: one is never missed behind the game); those out of time go.
    pub fn look(&mut self, now: Duration, seen: bool) -> Stack {
        // A toast gone whose home isn't the bell leaves nothing behind (before the indexes are handed out: the window
        // holds them until its next look).
        self.entries
            .retain(|e| e.listed() || e.toast != Toast::None);
        if let Some((then, true)) = self.looked {
            let spent = now.saturating_sub(then).min(MAX_CHARGE);
            for i in self.shown() {
                self.entries[i].toast = match self.entries[i].toast {
                    Toast::Timed(left) => match left.saturating_sub(spent) {
                        left if left.is_zero() => Toast::None,
                        left => Toast::Timed(left),
                    },
                    // The safety net: a wait whose end never comes gets its clock.
                    Toast::Waits(seen) => match seen + spent {
                        seen if seen >= WAIT_LIMIT => Toast::Timed(TOAST_FOR),
                        seen => Toast::Waits(seen),
                    },
                    other => other,
                };
            }
        }
        self.looked = Some((now, seen));
        let left = self.active(false).len();
        if left == 0 {
            self.in_bell = 0;
        }
        Stack {
            waiting: left.saturating_sub(MAX_TOASTS),
            shown: self.shown(),
            in_bell: self.in_bell,
        }
    }

    /// The window closed (to the tray): the next window's first look charges nothing.
    pub fn unseen(&mut self) {
        self.looked = None;
    }

    /// A toast clicked: it goes to its home (a line in the column for an event).
    pub fn dismiss(&mut self, index: usize) {
        if let Some(e) = self.entries.get_mut(index) {
            e.toast = Toast::None;
        }
    }

    /// How long until a shown toast runs out, while seen: to redraw then (an idle window wouldn't).
    pub fn next_end(&self) -> Option<Duration> {
        (self.shown().into_iter())
            .filter_map(|i| match self.entries[i].toast {
                Toast::Timed(left) => Some(left),
                Toast::Waits(seen) => Some(WAIT_LIMIT.saturating_sub(seen)),
                _ => None,
            })
            .min()
    }
}

/// Its toast on the right, apart from what the footer's left part tells (the setup, the profile, the devices), where nothing
/// covers it: Hold inputs' key (said at each Switch on, or taken by another app; both, so it doesn't change side as the one
/// replaces the other) and what an update of SideStick did.
pub fn on_the_right(notice: &Notice) -> bool {
    matches!(
        notice,
        Notice::HoldKeyReady { .. }
            | Notice::HoldKeyTaken { .. }
            | Notice::AppUpdated { .. }
            | Notice::AppNotUpdated { .. }
    )
}

/// A toast that asks (DESIGN.md point 7, step 3): a setup finding with a setup of
/// its own (axes to calibrate, LEDs to set up) asks in its toast, "Later" or its setup, and waits for the answer (no clock,
/// never sent to the bell); its devices, for the setup.
pub fn asks(
    notice: &Notice,
) -> Option<(
    crate::setup_flow::Part,
    Vec<sidestick_core::input::DeviceId>,
)> {
    use crate::setup_flow::Part;
    use sidestick_core::setup::{Change, Problem};
    match notice {
        Notice::Setup {
            change: Change::Fixed,
            ..
        } => None,
        Notice::Setup {
            problem: Problem::AxesToCalibrate { devices },
            ..
        } => Some((Part::Axes, devices.clone())),
        Notice::Setup {
            problem: Problem::LedsToSetUp { devices },
            ..
        } => Some((Part::Leds, devices.clone())),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::DeviceId;
    use uuid::Uuid;

    use super::*;

    fn s(secs: f64) -> Duration {
        Duration::from_secs_f64(secs)
    }

    fn offline() -> Notice {
        Notice::DeviceOffline {
            device: DeviceId(Uuid::from_u128(1)),
            grace: s(9.0),
        }
    }

    fn words() -> (String, String) {
        ("t".into(), "d".into())
    }

    #[test]
    fn clear_then_clear_all_empties_the_column_then_close() {
        // Two stages, the second takes red and orange too.
        let mut n = Notifications::default();
        assert_eq!(n.clear_button(), ClearStage::Close);
        n.push(
            Notice::ZonesDropped { zones: Vec::new() },
            words(),
            String::new(),
            s(0.0),
        );
        n.push(offline(), words(), String::new(), s(0.0));
        assert_eq!(n.clear_button(), ClearStage::Some);
        n.press_clear();
        assert_eq!(n.entries.len(), 1, "the orange one stays");
        assert_eq!(n.clear_button(), ClearStage::All);
        n.press_clear();
        assert!(n.entries.is_empty());
        assert_eq!(n.unread(), 0);
        // Empty: "Close", which only closes the column.
        assert_eq!(n.clear_button(), ClearStage::Close);
        assert!(n.press_clear());
        // Only orange left from the start: "Clear all" at once.
        n.push(offline(), words(), String::new(), s(0.0));
        assert_eq!(n.clear_button(), ClearStage::All);
    }

    #[test]
    fn clear_takes_yellow_and_lower_and_keeps_red_and_orange_unread() {
        let mut n = Notifications::default();
        assert!(!n.clearable(), "nothing to clear");
        n.push(
            Notice::GameInFront { game: "g".into() },
            words(),
            String::new(),
            s(0.0),
        );
        n.push(offline(), words(), String::new(), s(0.0));
        n.push(gone_optional(), words(), String::new(), s(0.0));
        n.push(
            Notice::RunStopped {
                cause: sidestick_core::notice::StopCause::VJoyWrite,
                detail: "w".into(),
            },
            words(),
            String::new(),
            s(0.0),
        );
        n.push(
            Notice::ZonesDropped { zones: Vec::new() },
            words(),
            String::new(),
            s(0.0),
        );
        assert!(n.clearable());
        n.clear();
        assert!(n.entries.iter().all(|e| e.level >= Level::Orange));
        assert!(n.entries.iter().any(|e| e.level == Level::Red));
        assert!(n.entries.iter().any(|e| e.level == Level::Orange));
        assert_eq!(n.unread(), n.entries.len(), "the ones kept stay unread");
        assert!(!n.clearable());
    }

    #[test]
    fn repeats_merge_and_count_once_as_unread() {
        let mut n = Notifications::default();
        n.push(offline(), words(), "22:41".into(), s(0.0));
        n.push(offline(), words(), "22:41".into(), s(1.0));
        n.push(offline(), words(), "22:41".into(), s(2.0));
        assert_eq!(n.entries.len(), 1);
        assert_eq!(n.entries[0].count, 3);
        assert_eq!(n.unread(), 1);
        // Past the merge window: a new line.
        n.push(offline(), words(), "22:42".into(), s(9.0));
        assert_eq!(n.entries.len(), 2);
        assert_eq!(n.unread(), 2);
    }

    #[test]
    fn the_bell_shows_the_worst_unread() {
        let mut n = Notifications::default();
        n.push(
            Notice::GameInFront { game: "g".into() },
            words(),
            String::new(),
            s(0.0),
        );
        assert_eq!(
            n.worst_unread(),
            None,
            "blue: the session log only, never the bell"
        );
        assert!(n.entries.is_empty());
        n.push(
            Notice::RunStopped {
                cause: sidestick_core::notice::StopCause::VJoyWrite,
                detail: "w".into(),
            },
            words(),
            String::new(),
            s(1.0),
        );
        assert_eq!(n.worst_unread(), Some(Level::Red));
        n.read_all();
        assert_eq!(n.worst_unread(), None);
        n.push(
            Notice::Setup {
                check: sidestick_core::check::Check::HidHideInstalled,
                problem: sidestick_core::setup::Problem::HidHideMissing,
                level: Level::Red,
                change: sidestick_core::setup::Change::Found,
            },
            words(),
            String::new(),
            s(2.0),
        );
        assert_eq!(
            n.worst_unread(),
            None,
            "the doctor's: its toast only (every toast has a home)"
        );
        assert_eq!(n.unread(), 0);
        n.push(gone_optional(), words(), String::new(), s(3.0));
        assert_eq!(n.worst_unread(), Some(Level::Orange));
    }

    #[test]
    fn one_toast_per_story() {
        let d = DeviceId(Uuid::from_u128(1));
        let mut n = Notifications::default();
        n.push(offline(), words(), String::new(), s(0.0));
        let gone = Notice::DeviceGone {
            device: d,
            grace: s(9.0),
            optional: false,
        };
        n.push(gone, words(), String::new(), s(9.0));
        assert_eq!(
            n.look(s(9.5), true).shown,
            [1],
            "gone replaced offline's toast"
        );
        assert_eq!(n.entries.len(), 2, "both kept in the column");
    }

    /// An add-on's story (3b, PR 3): its trouble told as it connects (names the profile reads it doesn't have), then its
    /// outage: the outage takes the toast's place, one toast for that add-on; the column keeps both.
    #[test]
    fn an_add_ons_next_turn_replaces_its_toast() {
        use sidestick_core::notice::AddonLostWhy;
        use sidestick_core::setup::AddonProblem;
        let mut n = Notifications::default();
        let trouble = Notice::AddonTrouble {
            device: DeviceId::game("star-citizen"),
            game: "Star Citizen".into(),
            what: AddonProblem::Missing(vec!["hul".into()]),
            required: true,
        };
        // Not the doctor's: a click doesn't send to it (it says Off only what it finds Off).
        assert!(!doctors(&trouble));
        n.push(trouble, words(), String::new(), s(0.0));
        assert_eq!(
            n.look(s(0.5), true).shown,
            [0],
            "the missing names, toasted"
        );
        let lost = Notice::AddonLost {
            game: "Star Citizen".into(),
            why: AddonLostWhy::Silent,
            again: false,
        };
        n.push(lost, words(), String::new(), s(9.0));
        assert_eq!(n.look(s(9.5), true).shown, [1], "lost replaced its toast");
        assert_eq!(n.entries.len(), 2);
    }

    #[test]
    fn a_fixed_finding_takes_its_toast_away() {
        use sidestick_core::level::Level;
        use sidestick_core::setup::{Change, Problem};
        let setup = |problem: Problem, level, change| Notice::Setup {
            // Each its own check, as the doctor finds them.
            check: match problem {
                Problem::VjoyChanging => sidestick_core::check::Check::VjoyChanging,
                _ => sidestick_core::check::Check::AppElevated,
            },
            problem,
            level,
            change,
        };
        let mut n = Notifications::default();
        n.push(
            setup(Problem::VjoyChanging, Level::Red, Change::Found),
            words(),
            String::new(),
            s(0.0),
        );
        n.push(
            setup(Problem::AppElevated, Level::Red, Change::Found),
            words(),
            String::new(),
            s(1.0),
        );
        assert_eq!(n.look(s(2.0), true).shown, [0, 1], "both red, stuck");
        n.push(
            setup(Problem::VjoyChanging, Level::Red, Change::Fixed),
            words(),
            String::new(),
            s(3.0),
        );
        // The red flag fixed goes; the other stays; "Fixed" shows for a while, in the red flag's place.
        assert_eq!(n.look(s(3.5), true).shown, [1, 0]);
        assert_eq!(
            n.entries.len(),
            2,
            "the doctor's leave nothing behind once their toast is gone"
        );
        assert_eq!(n.listed().count(), 0, "not in the column");
    }

    /// Hold inputs' key goes right, taken or ready (one toast, it never changes side); nothing else does.
    #[test]
    fn only_hold_inputs_key_goes_right() {
        let key = || "Ctrl+Shift+A".to_string();
        assert!(on_the_right(&Notice::HoldKeyReady { key: key() }));
        assert!(on_the_right(&Notice::HoldKeyTaken {
            key: key(),
            why: None
        }));
        assert!(!on_the_right(&Notice::ZonesDropped { zones: Vec::new() }));
    }

    #[test]
    fn toasts_go_by_themselves_but_a_red_flag_stays_until_clicked() {
        let mut n = Notifications::default();
        n.push(gone_optional(), words(), String::new(), s(0.0));
        n.push(
            Notice::RunStopped {
                cause: sidestick_core::notice::StopCause::VJoyWrite,
                detail: "w".into(),
            },
            words(),
            String::new(),
            s(0.0),
        );
        n.look(s(0.0), true);
        assert_eq!(n.look(s(1.0), true).shown, [0, 1]);
        assert_eq!(n.next_end(), Some(TOAST_FOR - s(1.0)));
        assert_eq!(watched(&mut n, 1.0, 60.0).shown, [1], "the red flag stays");
        n.dismiss(1);
        assert!(n.look(s(61.0), true).shown.is_empty());
    }

    /// An orange event, the bell's, with a clock: an optional device gone.
    fn gone_optional() -> Notice {
        Notice::DeviceGone {
            device: DeviceId(Uuid::from_u128(2)),
            grace: s(9.0),
            optional: true,
        }
    }

    /// A timed toast: a device back (green), one per device.
    fn device_back(n: u128) -> Notice {
        Notice::DeviceOnline {
            device: DeviceId(Uuid::from_u128(n)),
            away: Some(s(1.0)),
        }
    }

    /// Timed toasts, one per device (no story merges them), pushed at `at`.
    fn timed(n: &mut Notifications, count: u128, at: f64) {
        for d in 0..count {
            n.push(device_back(100 + d), words(), String::new(), s(at));
        }
    }

    /// The window in front from `from` to `to`, looking 4 times a second as it does; the last look.
    fn watched(n: &mut Notifications, from: f64, to: f64) -> Stack {
        let mut t = from;
        loop {
            t = (t + 0.25).min(to);
            let stack = n.look(s(t), true);
            if t >= to {
                return stack;
            }
        }
    }

    fn offline_n(n: u128) -> Notice {
        Notice::DeviceOffline {
            device: DeviceId(Uuid::from_u128(n)),
            grace: s(9.0),
        }
    }

    fn push(n: &mut Notifications, notice: Notice, at: f64) {
        n.push(notice, words(), String::new(), s(at));
    }

    #[test]
    fn a_wait_keeps_no_clock_then_changes_in_place() {
        let mut n = Notifications::default();
        push(&mut n, offline_n(1), 0.0);
        timed(&mut n, 2, 0.0);
        assert_eq!(n.entries[0].toast, Toast::Waits(Duration::ZERO));
        // 1 s seen: the timed ones run, the wait only counts its time in view.
        n.look(s(0.0), true);
        watched(&mut n, 0.0, 1.0);
        assert_eq!(n.entries[0].toast, Toast::Waits(s(1.0)));
        // Back: the same place, at the back of the stack, a fresh 6 s.
        push(&mut n, device_back(1), 1.0);
        let stack = n.look(s(1.0), true);
        assert_eq!(stack.shown, [3, 1, 2], "in the offline toast's place");
        assert_eq!(n.entries[3].slot, n.entries[0].slot);
        assert_eq!(n.entries[3].toast, Toast::Timed(TOAST_FOR));
        assert_eq!(n.entries[0].toast, Toast::None, "the column keeps it");
    }

    #[test]
    fn a_wait_whose_end_never_comes_gets_its_clock_after_30_s_in_view() {
        let mut n = Notifications::default();
        push(&mut n, offline_n(1), 0.0);
        // Unseen time doesn't count.
        n.look(s(0.0), false);
        n.look(s(100.0), true);
        assert_eq!(n.entries[0].toast, Toast::Waits(Duration::ZERO));
        assert_eq!(n.next_end(), Some(WAIT_LIMIT));
        watched(&mut n, 100.0, 130.0);
        assert_eq!(n.entries[0].toast, Toast::Timed(TOAST_FOR));
        assert!(watched(&mut n, 130.0, 136.0).shown.is_empty());
    }

    #[test]
    fn a_hub_s_hiccup_sends_the_oldest_waits_to_the_bell() {
        let mut n = Notifications::default();
        for d in 1..=7 {
            push(&mut n, offline_n(d), 0.0);
        }
        let stack = n.look(s(0.0), true);
        assert_eq!(stack.shown, [4, 5, 6]);
        assert_eq!((stack.waiting, stack.in_bell), (3, 1));
    }

    #[test]
    fn a_wait_clicked_away_ends_as_a_new_arrival() {
        let mut n = Notifications::default();
        push(&mut n, offline_n(1), 0.0);
        timed(&mut n, 1, 0.0);
        n.dismiss(0);
        push(&mut n, device_back(1), 1.0);
        assert_eq!(
            n.look(s(1.0), true).shown,
            [1, 2],
            "in front, not in its old place"
        );
    }

    #[test]
    fn a_red_wait_still_stays_until_clicked_and_ends_in_place() {
        use sidestick_core::setup::{Change, Problem};
        let no_answer = |change| Notice::Setup {
            check: sidestick_core::check::Check::VjoyInstalled,
            problem: Problem::VjoyNoAnswer,
            level: Level::Red,
            change,
        };
        let mut n = Notifications::default();
        push(&mut n, no_answer(Change::Found), 0.0);
        timed(&mut n, 1, 0.0);
        assert_eq!(n.entries[0].toast, Toast::UntilClicked);
        watched(&mut n, 0.0, 60.0);
        assert_eq!(n.look(s(60.0), true).shown, [0], "still there");
        let slot = n.entries[0].slot;
        push(&mut n, no_answer(Change::Fixed), 60.0);
        // The red one gone, left nothing behind: the fixed one is second, after the device back.
        assert_eq!(n.look(s(60.0), true).shown, [1]);
        assert_eq!(n.entries[1].slot, slot);
        assert_eq!(
            n.entries[1].toast,
            Toast::Timed(TOAST_FOR),
            "green, with its clock"
        );
    }

    #[test]
    fn an_asking_toast_waits_for_its_answer_and_never_goes_to_the_bell() {
        use sidestick_core::setup::{Change, Problem};
        let calibrate = |change| Notice::Setup {
            check: sidestick_core::check::Check::DevicesSetUp,
            problem: Problem::AxesToCalibrate {
                devices: vec![DeviceId(Uuid::from_u128(1))],
            },
            level: Level::Yellow,
            change,
        };
        let mut n = Notifications::default();
        push(&mut n, calibrate(Change::Found), 0.0);
        assert!(asks(&n.entries[0].notice).is_some());
        assert_eq!(n.entries[0].toast, Toast::UntilClicked);
        // A burst after it: it stays, the others go to the bell past 3 waiting.
        for d in 1..=7 {
            push(&mut n, offline_n(d), 1.0);
        }
        let stack = watched(&mut n, 1.0, 60.0);
        assert!(n.entries[0].toast == Toast::UntilClicked, "{stack:?}");
        // Calibrated meanwhile: "fixed" in its place, with its clock; a fixed one doesn't ask.
        push(&mut n, calibrate(Change::Fixed), 60.0);
        let fixed = n.entries.len() - 1;
        assert_eq!(n.entries[fixed].slot, n.entries[0].slot);
        assert!(asks(&n.entries[fixed].notice).is_none());
        assert_eq!(n.entries[fixed].toast, Toast::Timed(TOAST_FOR));
    }

    /// A doctor's finding, orange, timed (not a wait): device `d`'s not hidden from games.
    fn not_hidden(d: u128) -> Notice {
        Notice::Setup {
            check: sidestick_core::check::Check::DevicesHidden,
            problem: sidestick_core::setup::Problem::NotHidden {
                device: DeviceId(Uuid::from_u128(d)),
            },
            level: Level::Orange,
            change: sidestick_core::setup::Change::Found,
        }
    }

    #[test]
    fn the_doctor_s_toasts_leave_no_line_in_the_bell() {
        let mut n = Notifications::default();
        push(&mut n, not_hidden(1), 0.0);
        assert_eq!(watched(&mut n, 0.0, 1.0).shown, [0], "it toasts");
        assert_eq!((n.unread(), n.worst_unread()), (0, None), "no line");
        assert_eq!(n.clear_button(), ClearStage::Close, "the column is empty");
        // A long queue: the doctor's sent past the stack go home, not to "+N in the bell".
        for d in 2..=8 {
            push(&mut n, not_hidden(d), 1.0);
        }
        let stack = n.look(s(1.0), true);
        assert_eq!((stack.waiting, stack.in_bell), (3, 0));
        // Timed out: nothing left behind.
        watched(&mut n, 1.0, 120.0);
        assert!(n.entries.is_empty(), "{:?}", n.entries.len());
    }

    #[test]
    fn clear_all_keeps_a_doctor_s_toast_still_up() {
        use sidestick_core::setup::{Change, Problem};
        let mut n = Notifications::default();
        push(&mut n, gone_optional(), 0.0);
        push(
            &mut n,
            Notice::Setup {
                check: sidestick_core::check::Check::DevicesSetUp,
                problem: Problem::AxesToCalibrate {
                    devices: vec![DeviceId(Uuid::from_u128(1))],
                },
                level: Level::Yellow,
                change: Change::Found,
            },
            0.0,
        );
        assert_eq!(
            n.clear_button(),
            ClearStage::All,
            "orange: straight to Clear all"
        );
        n.press_clear();
        assert_eq!(n.clear_button(), ClearStage::Close, "the column emptied");
        assert_eq!(
            n.look(s(1.0), true).shown.len(),
            1,
            "the asking toast still waits for its answer"
        );
    }

    #[test]
    fn the_doctor_s_offline_while_off_and_its_back_are_the_bell_s() {
        use sidestick_core::setup::{Change, Problem};
        let off = |change| Notice::Setup {
            check: sidestick_core::check::Check::DevicesOnline,
            problem: Problem::DeviceOffline {
                device: DeviceId(Uuid::from_u128(1)),
                required: true,
                doubt: false,
            },
            level: Level::Red,
            change,
        };
        let mut n = Notifications::default();
        push(&mut n, off(Change::Found), 0.0);
        push(&mut n, off(Change::Fixed), 5.0);
        let stack = n.look(s(5.0), true);
        assert_eq!(stack.shown, [1], "back, in its place");
        assert_eq!(n.entries[1].slot, n.entries[0].slot);
        assert_eq!(n.listed().count(), 2, "both in the column: events");
        assert_eq!(n.worst_unread(), Some(Level::Red));
    }

    fn red(n: &mut Notifications, at: f64) {
        n.push(
            Notice::RunStopped {
                cause: sidestick_core::notice::StopCause::VJoyWrite,
                detail: format!("w{at}"),
            },
            words(),
            String::new(),
            s(at),
        );
    }

    #[test]
    fn the_clock_runs_only_while_seen() {
        let mut n = Notifications::default();
        timed(&mut n, 1, 0.0);
        n.look(s(0.0), false);
        // A minute behind the game (or minimized, or the mouse over the stack): nothing charged.
        assert_eq!(
            n.look(s(60.0), true).shown,
            [0],
            "still there after a minute unseen"
        );
        assert_eq!(n.next_end(), Some(TOAST_FOR));
        assert_eq!(watched(&mut n, 60.0, 63.0).shown, [0], "3 s seen");
        assert!(
            watched(&mut n, 63.0, 66.5).shown.is_empty(),
            "6 s seen: to the bell"
        );
        assert_eq!(n.unread(), 1, "unread in the bell");
    }

    #[test]
    fn a_new_window_charges_nothing_for_the_tray() {
        let mut n = Notifications::default();
        timed(&mut n, 1, 0.0);
        n.look(s(0.0), true);
        // Closed to the tray while seen, a new window an hour later.
        n.unseen();
        assert_eq!(n.look(s(3600.0), true).shown, [0]);
        assert_eq!(n.next_end(), Some(TOAST_FOR));
    }

    #[test]
    fn a_stalled_frame_charges_at_most_a_second() {
        let mut n = Notifications::default();
        timed(&mut n, 1, 0.0);
        n.look(s(0.0), true);
        n.look(s(30.0), true);
        assert_eq!(n.next_end(), Some(TOAST_FOR - MAX_CHARGE));
    }

    #[test]
    fn a_waiting_toast_keeps_its_time() {
        let mut n = Notifications::default();
        timed(&mut n, 4, 0.0);
        n.look(s(0.0), true);
        let stack = watched(&mut n, 0.0, 5.0);
        assert_eq!((stack.shown, stack.waiting), (vec![1, 2, 3], 1));
        // The three shown run out; the waiting one comes forward with its full time.
        let stack = watched(&mut n, 5.0, 6.0);
        assert_eq!(stack.shown, [0]);
        assert_eq!(n.next_end(), Some(TOAST_FOR));
        watched(&mut n, 6.0, 6.5);
        assert_eq!(
            n.next_end(),
            Some(TOAST_FOR - s(0.5)),
            "its clock runs from there"
        );
    }

    /// The launch after an update: whatever the left side has to say, the update's message is seen, its whole time.
    #[test]
    fn a_full_left_side_never_hides_what_the_update_did() {
        let mut n = Notifications::default();
        let updated = Notice::AppUpdated {
            version: "0.9.2".into(),
        };
        n.push(updated.clone(), words(), String::new(), s(0.0));
        for d in 1..=9 {
            let device = DeviceId(Uuid::from_u128(d));
            let grace = s(9.0);
            let offline = Notice::DeviceOffline { device, grace };
            n.push(offline, words(), String::new(), s(0.0));
        }
        let seen = |n: &Notifications, stack: &Stack| {
            (stack.shown.iter()).any(|&i| n.entries[i].notice == updated)
        };
        // Shaded by a tutorial's tip: its time waits.
        for t in 0..20 {
            let stack = n.look(s(f64::from(t)), false);
            assert!(seen(&n, &stack));
            assert_eq!(stack.shown.len(), MAX_TOASTS + 1);
            assert_eq!(stack.waiting, MAX_WAITING);
        }
        for t in 20..26 {
            let stack = n.look(s(f64::from(t)), true);
            assert!(seen(&n, &stack), "at {t}");
        }
        let stack = n.look(s(26.1), true);
        assert!(!seen(&n, &stack));
        assert_eq!(stack.shown.len(), MAX_TOASTS);
    }

    #[test]
    fn a_long_queue_sends_the_oldest_timed_to_the_bell() {
        let mut n = Notifications::default();
        // A USB hub's hiccup: 9 at once. 3 shown, 3 waiting, the 3 oldest to the bell.
        timed(&mut n, 9, 0.0);
        let stack = n.look(s(0.0), true);
        assert_eq!(stack.shown, [6, 7, 8]);
        assert_eq!((stack.waiting, stack.in_bell), (3, 3));
        assert_eq!(n.unread(), 9, "all in the column");
        // The column opened: "+N in the bell" read too.
        n.read_all();
        assert_eq!(n.look(s(0.1), true).in_bell, 0);
    }

    #[test]
    fn a_red_one_never_goes_to_the_bell_by_itself() {
        let mut n = Notifications::default();
        for i in 0..5 {
            red(&mut n, f64::from(i));
        }
        timed(&mut n, 4, 6.0);
        let stack = n.look(s(6.0), true);
        // 9 in all: the 4 timed are the newest, 3 shown; the 5 reds and 1 timed wait; only timed ones could go,
        // and the one waiting is the only timed one behind: it goes, the reds stay (6 waiting with reds).
        assert_eq!(stack.shown.len(), 3);
        assert_eq!(stack.in_bell, 1);
        assert_eq!(stack.waiting, 5, "the reds stay, past 3 waiting");
    }

    #[test]
    fn the_bell_count_resets_once_the_stack_is_empty() {
        let mut n = Notifications::default();
        timed(&mut n, 7, 0.0);
        n.look(s(0.0), true);
        assert_eq!(n.look(s(0.0), true).in_bell, 1);
        for i in n.active(false) {
            n.dismiss(i);
        }
        assert_eq!(n.look(s(1.0), true).in_bell, 0);
        timed(&mut n, 1, 2.0);
        assert_eq!(n.look(s(2.0), true).in_bell, 0, "a new toast starts from 0");
    }
}
