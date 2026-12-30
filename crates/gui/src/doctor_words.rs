//! The doctor's window in words (DESIGN.md "The doctor (Valentino)", points 5 and 6; sketch `docs/gui/doctor.html`):
//! the summary line, each group's line, the status bar's words, the buttons and the helpers shown. Pure: tested
//! anywhere; the window itself is `doctor_window.rs`.

use sidestick_core::input::DeviceId;
use sidestick_doctor::facts::{HidHideFacts, VjoyFacts};
use sidestick_doctor::report::{Button, Line, Status};
use sidestick_doctor::{Check, Group, Helper, Level, Problem, Report};

use crate::i18n::Words;
use crate::model::TurnVjoyOn;

/// The summary at the window's top and the icon's hover: "2 things to fix · 2 notes", "All good · 2 notes".
pub fn summary(w: &Words, report: &Report) -> String {
    let s = report.summary();
    let head = match s.to_fix {
        0 => w.get("doctor.all_good", &[]),
        n => w.count("doctor.to_fix", n, &[]),
    };
    match s.notes {
        0 => head,
        n => join(w, &head, &w.count("doctor.notes", n, &[])),
    }
}

/// "a · b".
fn join(w: &Words, a: &str, b: &str) -> String {
    w.get("doctor.and_then", &[("a", a), ("b", b)])
}

pub fn group_name(w: &Words, group: Group) -> String {
    let key = match group {
        Group::Bindings => "bindings",
        Group::Vjoy => "vjoy",
        Group::HidHide => "hidhide",
        Group::Devices => "devices",
        Group::Leds => "leds",
        Group::Addons => "addons",
        Group::Administrator => "administrator",
        Group::LastSession => "last_session",
        Group::Checkup => "checkup",
    };
    w.get(&format!("doctor.group.{key}"), &[])
}

/// What a waiting line waits for: "vJoy", "the vJoy change".
fn waits_for(w: &Words, check: Check) -> String {
    match check {
        Check::VjoyChanging => w.get("doctor.vjoy_change", &[]),
        c => group_name(w, c.group()),
    }
}

/// The group's devices are on their way (just whitelisted): its line waits, a gray dashed circle, not a check mark.
pub fn arriving(report: &Report, group: Group) -> bool {
    (report.findings()).any(|(c, f)| {
        c.group() == group && f.problem == sidestick_core::setup::Problem::DevicesArriving
    })
}

/// A vJoy change runs: its line spins like the devices on their way, no Fix badge, its card gray: a state not known yet is
/// gray until it is. Drawn only: the report keeps it red, which holds Switch on back.
pub fn changing(report: &Report, group: Group) -> bool {
    group == Group::Vjoy
        && (report.findings())
            .any(|(_, f)| f.problem == sidestick_core::setup::Problem::VjoyChanging)
}

/// Any devices on their way: the whole window waits for them.
pub fn arriving_any(report: &Report) -> bool {
    (report.findings()).any(|(_, f)| f.problem == sidestick_core::setup::Problem::DevicesArriving)
}

/// The longest the veil stays up, in seconds since it first showed: the devices' own wait is 10 s, the app's safety
/// net past it (the veil never outlives its wait).
pub const VEIL_AT_MOST: f64 = 12.0;

/// The veil is up: the devices are arriving, for [`VEIL_AT_MOST`] at most since it first showed. `since`: when it first
/// showed (the window's clock), forgotten once the report no longer says arriving, so a later wait gets its own.
pub fn veil_up(arriving: bool, since: &mut Option<f64>, now: f64) -> bool {
    if !arriving {
        *since = None;
        return false;
    }
    now - *since.get_or_insert(now) < VEIL_AT_MOST
}

/// A line's short state, right of its name: the worst finding's title when there's something to fix, what's fine
/// when not ("3 vJoy devices, maintained version", "3 online"), notes counted ("3 online · 1 note").
pub fn line_state(
    w: &Words,
    report: &Report,
    line: &Line,
    label: &dyn Fn(DeviceId) -> String,
) -> String {
    let cards = report.cards(line.group);
    let notes = |text: String| match line.notes {
        0 => text,
        n => join(w, &text, &w.count("doctor.notes", n, &[])),
    };
    match line.status {
        Status::Waits(dep) => w.get("doctor.waits", &[("what", &waits_for(w, dep))]),
        Status::Red | Status::Orange | Status::Yellow => {
            let worst = crate::wording::setup(w, &cards[0].finding.problem, label).0;
            let text = match line.problems {
                0 | 1 => worst,
                n => w.get(
                    "doctor.more",
                    &[("what", &worst), ("n", &(n - 1).to_string())],
                ),
            };
            notes(text)
        }
        // The checkup's only finding is a note ("not done yet"), the last session's too (seen, or ended badly): said as it
        // is, never "ended normally".
        Status::Note if matches!(line.group, Group::Checkup | Group::LastSession) => {
            crate::wording::setup(w, &cards[0].finding.problem, label).0
        }
        // The devices on their way: said as it is, never "all fine" in green.
        Status::Note if arriving(report, line.group) => {
            crate::wording::setup(w, &sidestick_core::setup::Problem::DevicesArriving, label).0
        }
        Status::Note | Status::Ok => notes(fine(w, report, line.group)),
    }
}

/// What's fine in a group that has nothing to fix.
fn fine(w: &Words, report: &Report, group: Group) -> String {
    let facts = &report.facts;
    match group {
        Group::Vjoy => match &facts.vjoy {
            VjoyFacts::Ready { devices, .. } => w.count("doctor.ok.vjoy", devices.len(), &[]),
            _ => w.get("doctor.ok.plain", &[]),
        },
        Group::HidHide => match facts.hidhide {
            HidHideFacts::Read { .. } => w.get("doctor.ok.hidhide", &[]),
            _ => w.get("doctor.ok.plain", &[]),
        },
        Group::Devices => {
            let used = &facts.devices.used;
            // Out of our sight: an orange line of its own, "N out of sight: see HidHide".
            match used.iter().filter(|d| d.online).count() {
                _ if used.is_empty() => w.get("doctor.ok.no_devices", &[]),
                n => w.count("doctor.ok.devices", n, &[]),
            }
        }
        Group::Leds => w.get("doctor.ok.leds", &[]),
        // The doctor opens Off only: an add-on runs while On, so its connection isn't checked.
        Group::Addons => match facts.addons.used.is_empty() {
            // Only a folder not run: its row says it.
            true => w.get("doctor.ok.addons_none", &[]),
            false => w.get("doctor.ok.addons_off", &[]),
        },
        Group::Administrator => w.get("doctor.ok.administrator", &[]),
        Group::LastSession => w.get("doctor.ok.last_session", &[]),
        // Shown only while it doesn't load.
        Group::Bindings => w.get("doctor.ok.plain", &[]),
        Group::Checkup => w.get("doctor.ok.checkup", &[]),
    }
}

/// The footer's setup words and their level (short, the doctor has the list): "setup OK", "setup
/// needs your attention", "setup broken: needs a fix". What's wrong now: fixed is fixed.
pub fn footer(w: &Words, view: &crate::model::DoctorView) -> (Level, String) {
    let level = view.report.summary().level;
    let key = match level {
        Level::Red => "status.setup_broken",
        l if l.to_fix() => "status.setup_attention",
        _ => "status.setup_ok",
    };
    let level = if level.to_fix() { level } else { Level::Green };
    (level, w.get(key, &[]))
}

pub fn button_word(w: &Words, button: Button) -> String {
    w.get(badge(button).1, &[])
}

/// The checkup hasn't run (or was put off).
fn not_run(report: &Report) -> bool {
    (report.cards(Group::Checkup).iter()).any(|c| {
        matches!(
            c.finding.problem,
            sidestick_core::setup::Problem::CheckupNotRun
                | sidestick_core::setup::Problem::CheckupLater
        )
    })
}

/// A line's status row circle (style.html "Status row"): the devices on their way spin (their check runs), a line
/// that waits its turn (for vJoy, the checkup not run) is a gray ring, the rest their level's sign (notes only:
/// green, counted in its text).
pub fn row_sign(report: &Report, line: &Line) -> crate::look::RowSign {
    use crate::look::RowSign;
    match line.status {
        _ if arriving(report, line.group) || changing(report, line.group) => RowSign::Running,
        Status::Waits(_) => RowSign::Waiting,
        // Not run yet (or put off): waiting; run, a note of its own (a device that doesn't signal) is a note.
        Status::Note if line.group == Group::Checkup && not_run(report) => RowSign::Waiting,
        Status::Ok | Status::Note => RowSign::Level(Level::Green),
        Status::Yellow => RowSign::Level(Level::Yellow),
        Status::Orange => RowSign::Level(Level::Orange),
        Status::Red => RowSign::Level(Level::Red),
    }
}

/// A line's badge: its button's word on its level's tint (Fix red, Review orange, See and Run the quiet gray); a line
/// with no button has none. The badge opens the row.
pub fn badge(button: Button) -> (Option<Level>, &'static str) {
    let key = match button {
        Button::Fix => "doctor.fix",
        Button::Review => "doctor.review",
        Button::See => "doctor.see",
        Button::Run => "doctor.run",
    };
    (button_level(button), key)
}

/// Every badge's word, for the column they share.
pub fn badge_words(w: &Words) -> Vec<String> {
    [Button::Fix, Button::Review, Button::See, Button::Run]
        .map(|b| w.get(badge(b).1, &[]))
        .to_vec()
}

/// The button's outline: red for Fix, orange for Review, quiet otherwise.
pub fn button_level(button: Button) -> Option<Level> {
    match button {
        Button::Fix => Some(Level::Red),
        Button::Review => Some(Level::Orange),
        Button::See | Button::Run => None,
    }
}

/// The helpers a card shows in step 2 (the ones whose flow comes later are hidden, the checkup's
/// Run stays on its line, grayed). "Open the guide" only with the guide beside the exe (the release zip).
pub fn shown(helpers: &[Helper], guide: bool) -> Vec<Helper> {
    (helpers.iter())
        .filter(|h| {
            (guide && matches!(h, Helper::OpenGuide(_)))
                || matches!(
                    h,
                    Helper::OpenVjoyControl
                        | Helper::TurnVjoyOn
                        | Helper::OpenHidHide
                        | Helper::CopyPathAndOpenHidHide
                        | Helper::OpenGameControllers
                        | Helper::ShowCrashFile
                        | Helper::ShowFile(_)
                        | Helper::LastSessionSeen
                        | Helper::GotIt(_)
                        | Helper::GotItWait(_)
                        | Helper::NotNeeded(_)
                        | Helper::CalibrateAxes(_)
                        | Helper::SetUpLeds(_)
                        | Helper::TellApart(_)
                        | Helper::NoThanksLed(..)
                        | Helper::ShareLed(..)
                        | Helper::SendReport
                        | Helper::AddonStartAgain(_)
                        | Helper::AddonFindFile(_)
                        | Helper::OpenAddonsFolder
                        | Helper::OpenReleases
                        | Helper::DeleteAddonFolder(_)
                )
        })
        .cloned()
        .collect()
}

pub fn helper_word(w: &Words, helper: &Helper) -> String {
    let key = match helper {
        Helper::OpenVjoyControl => "doctor.helper.vjoy_control",
        Helper::TurnVjoyOn => "doctor.helper.turn_vjoy_on",
        Helper::OpenHidHide => "doctor.helper.hidhide",
        Helper::OpenGameControllers => "doctor.helper.game_controllers",
        Helper::CopyPathAndOpenHidHide => "doctor.helper.copy_and_hidhide",
        Helper::ShowCrashFile | Helper::ShowFile(_) => "doctor.helper.crash_file",
        Helper::LastSessionSeen => "doctor.helper.got_it",
        Helper::GotIt(_) => "doctor.helper.got_it",
        Helper::GotItWait(_) => "doctor.helper.got_it",
        Helper::NotNeeded(_) => "doctor.helper.not_needed",
        Helper::CalibrateAxes(_) => "doctor.helper.calibrate",
        Helper::SetUpLeds(_) => "doctor.helper.set_up",
        Helper::TellApart(_) => "doctor.helper.tell_apart",
        Helper::NoThanksLed(..) => "doctor.helper.no_thanks",
        Helper::ShareLed(..) => "doctor.helper.share_led",
        Helper::SendReport => "doctor.helper.send_report",
        Helper::OpenGuide(_) => "doctor.helper.guide",
        Helper::RunCheckup => "doctor.helper.later",
        Helper::AddonStartAgain(_) => "doctor.helper.addon_start_again",
        Helper::AddonFindFile(_) => "doctor.helper.addon_find_file",
        Helper::OpenAddonsFolder => "doctor.helper.addons_folder",
        Helper::OpenReleases => "doctor.helper.releases",
        Helper::DeleteAddonFolder(_) => "doctor.helper.delete_addon_folder",
    };
    w.get(key, &[])
}

/// A helper's button as its card shows it, and whether it can be clicked: "Turn vJoy on" grayed as "Turning vJoy on…"
/// while it runs (a second click would be a second admin prompt).
pub fn helper_button(w: &Words, helper: &Helper, turn_on: Option<&TurnVjoyOn>) -> (String, bool) {
    match (helper, turn_on) {
        (Helper::TurnVjoyOn, Some(TurnVjoyOn::Running | TurnVjoyOn::StillRunning)) => {
            (w.get("doctor.helper.turning_vjoy_on", &[]), false)
        }
        // A linked game runs: grayed before any click, the card says why.
        (Helper::TurnVjoyOn, Some(TurnVjoyOn::GameRunning(_))) => (helper_word(w, helper), false),
        _ => (helper_word(w, helper), true),
    }
}

/// The helpers a card shows ([`shown`]), but "Turn vJoy on" once it failed: the card then says to tick Enable vJoy by
/// hand, a button doing it would contradict it. A declined prompt keeps it (try again).
pub fn card_helpers(helpers: &[Helper], turn_on: Option<&TurnVjoyOn>, guide: bool) -> Vec<Helper> {
    let mut shown = shown(helpers, guide);
    if turn_on == Some(&TurnVjoyOn::Failed) {
        shown.retain(|h| *h != Helper::TurnVjoyOn);
    }
    shown
}

/// The card grays while a vJoy change runs: nothing to do but wait ("vJoy is being changed" gray,
/// not red). Drawn only: its level stays red in the report, which holds Switch on back.
pub fn card_waits(problem: &Problem, turn_on: Option<&TurnVjoyOn>) -> bool {
    *problem == Problem::VjoyChanging
        || (*problem == Problem::VjoyDisabled
            && matches!(
                turn_on,
                Some(TurnVjoyOn::Running | TurnVjoyOn::StillRunning)
            ))
}

/// A card's text: the "vJoy disabled" card says, after its sentence, why vJoy is still off when "Turn vJoy on" didn't
/// do it (DESIGN.md "The missing helpers' planning pass": the card keeps its sentence).
pub fn card_detail(
    w: &Words,
    problem: &Problem,
    detail: String,
    turn_on: Option<&TurnVjoyOn>,
) -> String {
    let line = match (problem, turn_on) {
        (Problem::VjoyDisabled, Some(TurnVjoyOn::Declined)) => {
            w.get("doctor.turn_vjoy_on.declined", &[])
        }
        (Problem::VjoyDisabled, Some(TurnVjoyOn::Failed)) => {
            w.get("doctor.turn_vjoy_on.failed", &[])
        }
        (Problem::VjoyDisabled, Some(TurnVjoyOn::GameRunning(game))) => {
            w.get("doctor.turn_vjoy_on.game", &[("game", game)])
        }
        // The pre-map's own words for a vJoy change past a minute.
        (Problem::VjoyDisabled, Some(TurnVjoyOn::StillRunning)) => {
            w.get("pre_map.busy_still_running", &[])
        }
        _ => return detail,
    };
    format!("{detail} {line}")
}

#[cfg(test)]
pub(crate) mod tests {
    /// The add-ons' fixes show on their cards (a refused folder has its button).
    #[test]
    fn the_add_ons_helpers_show() {
        use super::Helper;
        let d = sidestick_core::input::DeviceId(uuid::Uuid::from_u128(1));
        let all = [
            Helper::AddonStartAgain(d),
            Helper::AddonFindFile(d),
            Helper::OpenAddonsFolder,
            Helper::OpenReleases,
            Helper::DeleteAddonFolder("x".into()),
        ];
        assert_eq!(super::shown(&all, false), all);
    }

    #[test]
    fn turn_vjoy_on_grays_while_it_runs_and_says_why_vjoy_is_still_off() {
        use super::{Helper, Problem, TurnVjoyOn, card_detail, helper_button};
        let w = crate::i18n::Words::english();
        let on = Helper::TurnVjoyOn;
        assert_eq!(helper_button(&w, &on, None), ("Turn vJoy on".into(), true));
        let (word, clickable) = helper_button(&w, &on, Some(&TurnVjoyOn::Running));
        assert_eq!((word.as_str(), clickable), ("Turning vJoy on…", false));
        // Another card's button never grays for it.
        let send = Helper::SendReport;
        assert!(helper_button(&w, &send, Some(&TurnVjoyOn::Running)).1);
        assert!(super::shown(std::slice::from_ref(&on), false).contains(&Helper::TurnVjoyOn));
        let base = || "Off.".to_string();
        let off = Problem::VjoyDisabled;
        assert_eq!(card_detail(&w, &off, base(), None), "Off.");
        assert_eq!(
            card_detail(&w, &off, base(), Some(&TurnVjoyOn::Running)),
            "Off."
        );
        let failed = card_detail(&w, &off, base(), Some(&TurnVjoyOn::Failed));
        assert!(failed.starts_with("Off. ") && failed.contains("tick \"Enable vJoy\""));
        let declined = card_detail(&w, &off, base(), Some(&TurnVjoyOn::Declined));
        assert!(declined.starts_with("Off. ") && declined.contains("declined"));
        // Past a minute (vJoyConfig hung): still grayed, the card says it waits.
        let slow = Some(&TurnVjoyOn::StillRunning);
        assert!(!helper_button(&w, &on, slow).1);
        assert!(super::card_waits(&off, slow));
        let still = card_detail(&w, &off, base(), slow);
        assert!(
            still.starts_with("Off. ") && still.contains("after a minute"),
            "{still}"
        );
        // A linked game runs: grayed before any click, the card names it.
        let game = TurnVjoyOn::GameRunning("StarCitizen.exe".into());
        assert_eq!(
            helper_button(&w, &on, Some(&game)),
            ("Turn vJoy on".into(), false)
        );
        let close = card_detail(&w, &off, base(), Some(&game));
        assert!(close.starts_with("Off. ") && close.contains("StarCitizen.exe"));
        // Failed: the card says to do it by hand, so the button goes; declined keeps it.
        let both = [
            on.clone(),
            Helper::OpenGuide(sidestick_doctor::Check::VjoyInstalled),
        ];
        let has = |t| super::card_helpers(&both, t, false).contains(&Helper::TurnVjoyOn);
        assert!(has(None) && has(Some(&TurnVjoyOn::Declined)));
        assert!(!has(Some(&TurnVjoyOn::Failed)));
        // Gray while it runs, the vJoy disabled card only.
        assert!(super::card_waits(&off, Some(&TurnVjoyOn::Running)));
        assert!(
            super::card_waits(&Problem::VjoyChanging, None),
            "any vJoy change, the pre-map's too"
        );
        assert!(!super::card_waits(&off, Some(&TurnVjoyOn::Failed)));
        assert!(!super::card_waits(
            &Problem::VjoyMissing,
            Some(&TurnVjoyOn::Running)
        ));
        // Only the vJoy disabled card.
        let other = Problem::VjoyMissing;
        assert_eq!(
            card_detail(&w, &other, base(), Some(&TurnVjoyOn::Failed)),
            "Off."
        );
    }

    #[test]
    fn the_veil_never_outlives_its_wait() {
        let mut since = None;
        assert!(!super::veil_up(false, &mut since, 5.0));
        assert!(super::veil_up(true, &mut since, 5.0), "shows");
        assert!(super::veil_up(true, &mut since, 16.9));
        assert!(
            !super::veil_up(true, &mut since, 17.0),
            "12 s after it first showed"
        );
        assert!(!super::veil_up(false, &mut since, 18.0));
        assert!(
            super::veil_up(true, &mut since, 30.0),
            "a later wait gets its own 12 s"
        );
    }

    use std::collections::BTreeMap;

    use sidestick_core::output::VJoyId;
    use sidestick_doctor::facts::{
        AdminFacts, DeviceFacts, Facts, LedFacts, UsedDevice, VjoyDevice, VjoyUse,
    };
    use sidestick_doctor::{CheckupState, VjoyNeeds};

    use super::*;

    fn id(n: u128) -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(n))
    }

    pub(crate) fn facts() -> Facts {
        let devices = (1..=3)
            .map(|n| (VJoyId(n), VjoyDevice::default()))
            .collect::<BTreeMap<_, _>>();
        Facts {
            bindings: None,
            waits_kept: Vec::new(),
            addons: Default::default(),
            vjoy: VjoyFacts::Ready {
                driver: 0x222,
                devices,
            },
            vjoy_changing: false,
            hidhide: HidHideFacts::Read {
                active: true,
                whitelisted: true,
            },
            hidhide_busy: false,
            devices: DeviceFacts {
                used: (1..=3)
                    .map(|n| UsedDevice {
                        doubt: false,
                        panel: false,
                        busy: None,
                        id: id(n),
                        required: n != 3,
                        online: true,
                        plugged_in: true,
                        hidden: Some(true),
                        recent: false,
                    })
                    .collect(),
                ..DeviceFacts::default()
            },
            leds: LedFacts::default(),
            admin: AdminFacts::default(),
            last_session: None,
            checkup: CheckupState::NeverRun,
            checkup_found: vec![],
        }
    }

    /// A report: device 1 and 2 required, 3 optional; `offline` those not plugged in; vJoy 1-3 set up, the
    /// profile drives `drives`.
    pub(crate) fn report(offline: &[u128], drives: &[u8]) -> Report {
        let mut f = facts();
        for d in &mut f.devices.used {
            if offline.iter().any(|&n| id(n) == d.id) {
                d.online = false;
                d.plugged_in = false;
            }
        }
        let needs = VjoyNeeds(
            (drives.iter())
                .map(|&n| (VJoyId(n), VjoyUse::default()))
                .collect(),
        );
        Report::evaluate(&f, &needs)
    }

    fn label(d: DeviceId) -> String {
        format!("Device {}", d.0.as_u128())
    }

    #[test]
    fn the_summary_counts_what_to_fix_and_the_notes() {
        let w = Words::english();
        assert_eq!(summary(&w, &report(&[], &[1])), "All good · 1 note");
        // Device 3 is optional: missing, a note, not a thing to fix.
        assert_eq!(
            summary(&w, &report(&[1, 3], &[1])),
            "1 thing to fix · 2 notes"
        );
    }

    #[test]
    fn each_line_says_its_worst_or_whats_fine() {
        let w = Words::english();
        let r = report(&[3], &[1]);
        let state = |g| line_state(&w, &r, &r.line(g), &label);
        assert_eq!(state(Group::Vjoy), "3 vJoy devices, maintained version");
        assert_eq!(state(Group::Devices), "2 online · 1 note");
        assert_eq!(
            line_state(
                &w,
                &report(&[1], &[1]),
                &report(&[1], &[1]).line(Group::Devices),
                &label
            ),
            "Device 1 missing"
        );
        assert_eq!(state(Group::Checkup), "The checkup hasn't run");
        // vJoy missing: its line red, the checkup waits for it.
        let mut f = facts();
        f.vjoy = VjoyFacts::NotInstalled;
        let r = Report::evaluate(&f, &VjoyNeeds::default());
        assert_eq!(
            line_state(&w, &r, &r.line(Group::Checkup), &label),
            "waits for vJoy"
        );
        assert_eq!(r.line(Group::Checkup).button, None);
    }

    #[test]
    fn each_row_shows_its_circle_and_badge() {
        use crate::look::RowSign;
        let r = report(&[3], &[1]);
        let sign = |g| row_sign(&r, &r.line(g));
        assert_eq!(sign(Group::Vjoy), RowSign::Level(Level::Green));
        // An optional device missing: a note, the row stays green.
        assert_eq!(sign(Group::Devices), RowSign::Level(Level::Green));
        // The checkup not run waits its turn: a gray ring, not a check mark.
        assert_eq!(sign(Group::Checkup), RowSign::Waiting);
        let mut f = facts();
        f.vjoy = VjoyFacts::NotInstalled;
        let r = Report::evaluate(&f, &VjoyNeeds::default());
        assert_eq!(row_sign(&r, &r.line(Group::Checkup)), RowSign::Waiting);
        // A vJoy change runs: its line spins, a state not known yet.
        let mut f = facts();
        f.vjoy_changing = true;
        let r = Report::evaluate(&f, &VjoyNeeds::default());
        assert!(changing(&r, Group::Vjoy) && !changing(&r, Group::HidHide));
        assert_eq!(row_sign(&r, &r.line(Group::Vjoy)), RowSign::Running);
        // Every badge has its word, the red and orange ones their level.
        let w = Words::english();
        for b in [Button::Fix, Button::Review, Button::See, Button::Run] {
            let (level, key) = badge(b);
            assert_ne!(w.get(key, &[]), key, "{key} has its words");
            assert_eq!(level, button_level(b));
        }
    }

    #[test]
    fn the_footer_says_whats_wrong_now() {
        let w = Words::english();
        let view = |r: Report| crate::model::DoctorView {
            report: r,
            crash_file: None,
            exe: String::new(),
            guide: false,
            first_run: false,
            startup: Default::default(),
            pretend: Vec::new(),
            led_shares: Vec::new(),
            turn_vjoy_on: None,
            checkup: Default::default(),
        };
        let ok = view(report(&[], &[1]));
        assert_eq!(footer(&w, &ok), (Level::Green, "setup OK".into()));
        let broken = view(report(&[1], &[1]));
        assert_eq!(footer(&w, &broken).1, "setup broken: needs a fix");
        // The device back: green at once, nothing kept until the doctor is opened.
        assert_eq!(footer(&w, &view(report(&[], &[1]))).0, Level::Green);
    }

    #[test]
    fn only_the_helpers_with_a_flow_show() {
        let helpers = [
            Helper::CopyPathAndOpenHidHide,
            Helper::OpenGuide(Check::Whitelisted),
            Helper::SendReport,
            Helper::ShowCrashFile,
        ];
        // The guide beside the exe: its helper shows too.
        assert!(shown(&helpers, true).contains(&Helper::OpenGuide(Check::Whitelisted)));
        let shown = shown(&helpers, false);
        assert_eq!(
            shown,
            [
                Helper::CopyPathAndOpenHidHide,
                Helper::SendReport,
                Helper::ShowCrashFile
            ]
        );
    }
}
