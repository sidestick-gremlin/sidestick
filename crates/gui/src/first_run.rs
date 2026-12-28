//! First run in the doctor's window (DESIGN.md "The doctor (Valentino)", point 9, step 3): when it opens by itself,
//! what its button is, and the Startup line's words. Pure: tested anywhere; the
//! window itself is `doctor_window.rs`.

use sidestick_core::setup::Problem;
use sidestick_doctor::Report;
use sidestick_doctor::report::Status;

use crate::i18n::Words;
use crate::model::Startup;

/// The window's button, bottom right in the footer: "Done", or the first run's in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Bottom {
    /// Not first run.
    Done,
    /// First run with something red: closes it, first run again at the next launch.
    CloseForNow,
    /// First run, nothing red: first run ends, "+ New" next (its tip).
    Continue,
}

/// The checklist passes: nothing red (orange shows but doesn't block), and the devices not on
/// their way (just whitelisted: their setup cards come a few seconds later).
pub fn passes(report: &Report) -> bool {
    report.lines().iter().all(|l| l.status != Status::Red)
        && !(report.findings()).any(|(_, f)| f.problem == Problem::DevicesArriving)
}

/// As [`passes`], a device not hidden aside: during first run's hard stops it waits for the pre-map (a device just added
/// isn't hidden yet, DESIGN.md "The doctor", first run, "How it ends").
pub fn passes_but_hiding(report: &Report) -> bool {
    let hiding = |p: &Problem| matches!(p, Problem::NotHidden { .. });
    let red_elsewhere = (report.findings())
        .any(|(_, f)| f.level == sidestick_doctor::Level::Red && !hiding(&f.problem));
    !red_elsewhere && !(report.findings()).any(|(_, f)| f.problem == Problem::DevicesArriving)
}

/// Where first run stands on home (DESIGN.md "The doctor", first run, "How it ends").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stand {
    /// No mark yet in `settings.toml`.
    pub first_run: bool,
    /// The doctor's "Continue" clicked this launch.
    pub continued: bool,
    /// The profile is pre-mapped (the chain's "mapped").
    pub mapped: bool,
}

impl Stand {
    /// First run is over now: the mark is written (once: the caller remembers it asked).
    pub fn ends(self) -> bool {
        self.first_run && self.continued && self.mapped
    }

    /// "+ New" then the pre-map: the tips hold home, a device not hidden waits.
    pub fn hard_stops(self) -> bool {
        self.first_run && self.continued && !self.mapped
    }

    /// No tip before Continue.
    pub fn holds_tips(self) -> bool {
        self.first_run && !self.continued
    }
}

pub fn bottom(first_run: bool, report: &Report) -> Bottom {
    match first_run {
        false => Bottom::Done,
        true if passes(report) => Bottom::Continue,
        true => Bottom::CloseForNow,
    }
}

/// The window opens by itself on first run: once per launch, Off only, once the first light check is in.
pub fn opens_by_itself(first_run: bool, opened_already: bool, on: bool) -> bool {
    first_run && !opened_already && !on
}

/// One of the startup choices, as the tray menu's Startup items name them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    StartOn,
    StartInTray,
    Tray,
}

/// The choices with one of them flipped (a tray menu item clicked).
pub fn flip(mut s: Startup, choice: Choice) -> Startup {
    let field = match choice {
        Choice::StartOn => &mut s.start_on,
        Choice::StartInTray => &mut s.start_in_tray,
        Choice::Tray => &mut s.tray,
    };
    *field = !*field;
    s
}

/// The Startup line's short state: "starts Off, window open", "switches on as it starts", "starts in the tray,
/// switched on", each followed by ", hides to the tray when switched on" when it does.
pub fn startup_state(w: &Words, s: Startup) -> String {
    let start = match (s.start_in_tray, s.start_on) {
        (true, _) => w.get("doctor.startup.tray_start", &[]),
        (false, true) => w.get("doctor.startup.on_start", &[]),
        (false, false) => w.get("doctor.startup.off_start", &[]),
    };
    match s.tray {
        true => w.get("doctor.startup.and_hides", &[("what", &start)]),
        false => start,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doctor_words::tests::report;

    #[test]
    fn red_keeps_first_run_on_its_checklist_with_a_way_out() {
        // Device 1 required and offline: red.
        let red = report(&[1], &[1]);
        assert!(!passes(&red));
        assert_eq!(bottom(true, &red), Bottom::CloseForNow);
        let ok = report(&[], &[1]);
        assert!(passes(&ok));
        assert_eq!(bottom(true, &ok), Bottom::Continue);
        assert_eq!(bottom(false, &red), Bottom::Done, "not first run: Done");
    }

    #[test]
    fn a_device_not_hidden_waits_during_the_hard_stops_only() {
        // A device just added isn't hidden yet: the pre-map comes first.
        let mut f = crate::doctor_words::tests::facts();
        f.devices.used[0].hidden = Some(false);
        let r = Report::evaluate(&f, &sidestick_doctor::VjoyNeeds::default());
        assert!(!passes(&r), "red: a device not hidden");
        assert!(passes_but_hiding(&r));
        // Any other red still holds.
        f.devices.used[0].online = false;
        f.devices.used[0].plugged_in = false;
        let r = Report::evaluate(&f, &sidestick_doctor::VjoyNeeds::default());
        assert!(!passes_but_hiding(&r));
    }

    #[test]
    fn first_run_ends_by_state_after_continue() {
        let s = |continued, mapped| Stand {
            first_run: true,
            continued,
            mapped,
        };
        // A tester with a pre-mapped profile: over at Continue, not before (a red would hold Continue back).
        assert!(!s(false, true).ends());
        assert!(s(true, true).ends());
        // Continue, no profile yet: the hard stops, the tips on.
        assert!(s(true, false).hard_stops());
        assert!(!s(true, false).holds_tips());
        // Before Continue: no tip.
        assert!(s(false, false).holds_tips());
        // Not first run: none of it.
        let done = Stand {
            first_run: false,
            ..s(true, true)
        };
        assert!(!done.ends() && !done.hard_stops() && !done.holds_tips());
    }

    #[test]
    fn orange_doesnt_block_first_run() {
        // Device 3 optional and offline: orange only.
        let orange = report(&[3], &[1, 3]);
        assert!(passes(&orange));
    }

    #[test]
    fn it_opens_by_itself_once_and_never_while_on() {
        assert!(opens_by_itself(true, false, false));
        assert!(!opens_by_itself(true, true, false), "once per launch");
        assert!(!opens_by_itself(true, false, true), "never while On");
        assert!(!opens_by_itself(false, false, false), "first run over");
    }

    #[test]
    fn a_tray_item_flips_its_choice_only() {
        let s = Startup {
            start_on: true,
            ..Default::default()
        };
        assert_eq!(
            flip(s, Choice::Tray),
            Startup {
                start_on: true,
                tray: true,
                ..Default::default()
            }
        );
        assert_eq!(flip(s, Choice::StartOn), Startup::default());
        assert!(flip(s, Choice::StartInTray).start_in_tray);
    }

    #[test]
    fn the_startup_line_says_how_the_app_starts() {
        let w = Words::english();
        let s = |start_on, start_in_tray, tray| {
            startup_state(
                &w,
                Startup {
                    start_on,
                    start_in_tray,
                    tray,
                },
            )
        };
        assert_eq!(s(false, false, false), "starts Off, window open");
        assert_eq!(s(true, false, false), "switches on as it starts");
        assert_eq!(s(true, true, false), "starts in the tray, switched on");
        assert_eq!(
            s(false, false, true),
            "starts Off, window open · hides to the tray when switched on"
        );
    }
}
