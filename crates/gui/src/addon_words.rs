//! A game telemetry add-on's card, worded (IDEAS.md "Step 1, PR 3", point 4 and "3b's open points";
//! `docs/gui/addon-card.html`): a device card's lines, each saying the add-on's own thing. Pure: tested anywhere.
//! The card draws what this says (home.rs, Windows).

use sidestick_core::game::addon::{AddonState, FileTrouble, FileWarning};
use sidestick_core::game::link::{Quiet, VERSION};
use sidestick_core::level::Level;
use sidestick_core::setup::AddonProblem;

use crate::i18n::Words;
use crate::model::AddonCard;

/// The fix a band's line opens, when it has one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddonFix {
    /// "Start it again" (stopped after its restarts).
    StartAgain,
    /// The add-ons folder (it can't start: its exe gone, or not ours).
    OpenFolder,
    /// Our releases page (another version), until a live update manager exists.
    WebPage,
    /// "Find it…": a file picker for the file it needs (`[needs]`), then it starts again.
    FindFile,
}

/// Our releases page: "check the web page for updates". Our repo's address is written once, in the workspace's `Cargo.toml`.
pub const RELEASES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/releases");

/// "Get add-ons…" (a zip refused, in a build that has the add-ons' list): each add-on has a release of its own beside ours.
/// The whole list, not GitHub's search: our builds' notes name the add-ons too.
pub const ADDONS_PAGE: &str = RELEASES;

/// The status line's first word and its color: green connected, orange not connected, red stopped (red stays
/// for failures). `None`: the muted gray of an unused card.
pub fn status(w: &Words, card: &AddonCard, used: bool) -> (String, Option<Level>) {
    let (key, level) = match card.state {
        AddonState::Connected { .. } => ("home.addon_connected", Level::Green),
        AddonState::Stopped => ("home.addon_stopped", Level::Red),
        _ => ("home.addon_not_connected", Level::Orange),
    };
    (w.get(key, &[]), used.then_some(level))
}

/// An add-on on the right of the device view's breadcrumb:
/// its short name and one word, "listening" in green while its game sends, "on hold" otherwise: gray in
/// its menus, loading or paused, orange for the game closed or a failure; the card's line says which, on hover. Apart from the card's gray
/// quiet line (a game input's line has no live state).
#[derive(Debug, Clone, PartialEq)]
pub struct Crumb {
    /// "MSFS": its game's short name, else its game.
    pub name: String,
    pub word: String,
    pub level: Level,
    /// The card's line, if it has one ("Microsoft Flight Simulator is in its menus").
    pub why: Option<String>,
}

/// The breadcrumb's part for an add-on, None while it doesn't run (Off, or not in the profile). `required` as for
/// [`band`].
pub fn crumb(w: &Words, card: &AddonCard, required: bool) -> Option<Crumb> {
    let (key, level) = match card.state {
        AddonState::Idle => return None,
        AddonState::Connected { quiet: None } => ("device.addon_listening", Level::Green),
        // Its menus, a loading screen, a pause: normal and frequent, no alarm.
        AddonState::Connected {
            quiet: Some(Quiet::Menu | Quiet::Loading | Quiet::Paused),
        } => ("device.addon_on_hold", Level::Gray),
        _ => ("device.addon_on_hold", Level::Orange),
    };
    Some(Crumb {
        name: card.short.clone().unwrap_or_else(|| card.game.clone()),
        word: w.get(key, &[]),
        level,
        why: band(w, card, required).map(|(_, text, _)| text),
    })
}

/// The band's line: why it's quiet (gray), what it waits for (orange), a failure and its fix (red). `required`: the
/// profile needs it (not optional): no data is red then, orange otherwise; missing names are orange either way. None for an unused card
/// (it doesn't run) and while all is well.
pub fn band(
    w: &Words,
    card: &AddonCard,
    required: bool,
) -> Option<(Level, String, Option<AddonFix>)> {
    let game = card.game.as_str();
    let line = |key: &str| w.get(key, &[("game", game)]);
    // Found while On: it runs from the next Switch on, said before anything else.
    if card.next_on {
        return Some((Level::Gray, w.get("home.addon_next_on", &[]), None));
    }
    // The doctor's problems, at the doctor's levels (one rule: `AddonProblem::level`), but "waits": orange on the card
    // (the sketch), gray in the doctor (the game closed is the usual case there).
    if let Some(problem) = card.state.problem(&card.missing, card.needs.as_deref()) {
        let level = match problem {
            AddonProblem::Waits => Level::Orange,
            ref p => p.level(required),
        };
        let (text, fix) = match &problem {
            AddonProblem::Waits => (line("home.addon_waits"), None),
            AddonProblem::Restarting => (line("home.addon_restarting"), None),
            AddonProblem::Stopped => (line("home.addon_stopped_fix"), Some(AddonFix::StartAgain)),
            AddonProblem::NotWhileAdmin => (line("home.addon_admin"), None),
            AddonProblem::CantStart => (line("home.addon_cant_start"), Some(AddonFix::OpenFolder)),
            AddonProblem::NeedsFile { file, trouble } => {
                let key = match trouble {
                    FileTrouble::NotFound => "home.addon_needs_file",
                    FileTrouble::WontLoad => "home.addon_cant_load_file",
                };
                (w.get(key, &[("file", file)]), Some(AddonFix::FindFile))
            }
            AddonProblem::FileWarning { file, warning } => {
                let key = match warning {
                    FileWarning::PickGone => "home.addon_pick_gone",
                    FileWarning::Last(FileTrouble::NotFound) => "home.addon_last_not_found",
                    FileWarning::Last(FileTrouble::WontLoad) => "home.addon_last_cant_load",
                };
                (w.get(key, &[("file", file)]), Some(AddonFix::FindFile))
            }
            AddonProblem::OtherVersion { theirs } => {
                let key = match *theirs < VERSION {
                    true => "home.addon_too_old",
                    false => "home.addon_too_new",
                };
                (line(key), Some(AddonFix::WebPage))
            }
            AddonProblem::NoData => (line("home.addon_no_data"), None),
            AddonProblem::Missing(names) => {
                // The add-on by its name on the card (renamed, it still said its own).
                let addon = card.name.clone().unwrap_or_else(|| own_name(w, card));
                let text = w.count("home.addon_missing", names.len(), &[("addon", &addon)]);
                (text, None)
            }
        };
        return Some((level, text, fix));
    }
    // Quiet, said in gray: never an alert.
    match card.state {
        AddonState::Connected {
            quiet: Some(Quiet::Loading),
        } => Some((Level::Gray, line("home.addon_loading"), None)),
        AddonState::Connected {
            quiet: Some(Quiet::Paused),
        } => Some((Level::Gray, line("home.addon_paused"), None)),
        AddonState::Connected {
            quiet: Some(Quiet::Menu),
        } => Some((Level::Gray, line("home.addon_menu"), None)),
        _ => None,
    }
}

/// Its own name, "Star Citizen telemetry": the card's until the user renames it (Rename…'s empty field gives it back).
pub fn own_name(w: &Words, card: &AddonCard) -> String {
    w.get("home.addon_name", &[("game", &card.game)])
}

/// The card's name ("Star Citizen telemetry"), its sub line ("Add-on for Star Citizen 4.5": the game kept when the name is changed) and its counts ("4 values · 3
/// states", from its list file: known with the game closed).
pub fn lines(w: &Words, card: &AddonCard) -> (String, String, String) {
    let name = card.name.clone().unwrap_or_else(|| own_name(w, card));
    let sub = w.get(
        "home.addon_for",
        // The short name if its list file gives one ("Add-on for Microsoft Flight Simulator 2020" was cut).
        &[
            ("game", card.short.as_deref().unwrap_or(&card.game)),
            ("version", &card.reads),
        ],
    );
    let mut counts = Vec::new();
    if card.values > 0 {
        counts.push(w.count("home.addon_values", card.values, &[]));
    }
    if card.states > 0 {
        counts.push(w.count("home.addon_states", card.states, &[]));
    }
    if card.numbers > 0 {
        counts.push(w.count("home.addon_numbers", card.numbers, &[]));
    }
    (name, sub, counts.join(" · "))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn card(state: AddonState) -> AddonCard {
        AddonCard {
            name: None,
            game: "Star Citizen".into(),
            short: None,
            reads: "4.5".into(),
            values: 4,
            states: 3,
            numbers: 2,
            state,
            needs: Some("SimConnect".into()),
            missing: Vec::new(),
            own_no_room: Vec::new(),
            next_on: false,
        }
    }

    /// The breadcrumb: "listening" only while its game sends; every other running state "on hold" (gray in its menus,
    /// loading or paused, orange otherwise), the card's line on
    /// hover; nothing while it doesn't run.
    #[test]
    fn the_breadcrumb_says_listening_or_on_hold() {
        let w = Words::english();
        let mut c = card(AddonState::Connected { quiet: None });
        c.short = Some("SC".into());
        let live = crumb(&w, &c, true).unwrap();
        assert_eq!(
            (live.name.as_str(), live.word.as_str(), live.level, live.why),
            ("SC", "listening", Level::Green, None)
        );
        for quiet in [Quiet::Menu, Quiet::Loading, Quiet::Paused] {
            let held = crumb(
                &w,
                &card(AddonState::Connected { quiet: Some(quiet) }),
                true,
            )
            .unwrap();
            assert_eq!(
                (held.word.as_str(), held.level),
                ("on hold", Level::Gray),
                "{quiet:?}"
            );
            assert!(held.why.is_some(), "{quiet:?}: the card's line on hover");
        }
        for s in [
            AddonState::Connected {
                quiet: Some(Quiet::NoData),
            },
            AddonState::Waiting,
            AddonState::Stopped,
            AddonState::Restarting { crashes: 1 },
            AddonState::OtherVersion {
                theirs: VERSION + 1,
            },
            AddonState::NotWhileAdmin,
            AddonState::Broken,
            AddonState::NeedsFile(FileTrouble::NotFound),
            AddonState::FileWarning(FileWarning::PickGone),
        ] {
            let held = crumb(&w, &card(s), true).unwrap();
            assert_eq!(
                (held.word.as_str(), held.level),
                ("on hold", Level::Orange),
                "{s:?}"
            );
            assert_eq!(held.name, "Star Citizen", "its game without a short name");
            assert!(held.why.is_some(), "{s:?}: the card's line on hover");
        }
        assert_eq!(crumb(&w, &card(AddonState::Idle), true), None);
    }

    /// Found by a Refresh while On: its card says it runs from the next Switch on, gray, before anything else.
    #[test]
    fn one_found_while_on_says_it_runs_from_the_next_switch_on() {
        let w = Words::english();
        let mut c = card(AddonState::Idle);
        c.next_on = true;
        let (level, text, fix) = band(&w, &c, true).unwrap();
        assert_eq!((level, fix), (Level::Gray, None));
        assert!(text.contains("next Switch on"), "{text}");
    }

    /// The card counts its numbers too (MSFS's card said "58 states", its 4 numbers left out).
    #[test]
    fn the_card_counts_values_states_and_numbers() {
        let w = Words::english();
        let mut c = card(AddonState::Waiting);
        assert_eq!(lines(&w, &c).2, "4 values · 3 states · 2 numbers");
        (c.values, c.numbers) = (0, 1);
        assert_eq!(lines(&w, &c).2, "3 states · 1 number");
    }

    /// The short name on the card's line when its list file gives one.
    #[test]
    fn the_cards_line_takes_the_short_name() {
        let w = Words::english();
        let mut c = card(AddonState::Waiting);
        assert_eq!(lines(&w, &c).1, "Add-on for Star Citizen 4.5");
        c.short = Some("SC".into());
        assert_eq!(lines(&w, &c).1, "Add-on for SC 4.5");
    }

    /// Every state worded, in both languages, no key left showing.
    #[test]
    fn every_state_is_worded() {
        let states = [
            AddonState::Idle,
            AddonState::Waiting,
            AddonState::Connected { quiet: None },
            AddonState::Connected {
                quiet: Some(Quiet::Loading),
            },
            AddonState::Connected {
                quiet: Some(Quiet::Paused),
            },
            AddonState::Connected {
                quiet: Some(Quiet::Menu),
            },
            AddonState::Connected {
                quiet: Some(Quiet::NoData),
            },
            AddonState::Restarting { crashes: 1 },
            AddonState::Stopped,
            AddonState::OtherVersion { theirs: 0 },
            AddonState::OtherVersion {
                theirs: VERSION + 1,
            },
            AddonState::NotWhileAdmin,
            AddonState::Broken,
            AddonState::NeedsFile(FileTrouble::NotFound),
            AddonState::NeedsFile(FileTrouble::WontLoad),
            AddonState::FileWarning(FileWarning::PickGone),
            AddonState::FileWarning(FileWarning::Last(FileTrouble::NotFound)),
            AddonState::FileWarning(FileWarning::Last(FileTrouble::WontLoad)),
        ];
        for w in [Words::english(), Words::french()] {
            let (name, sub, counts) = lines(&w, &card(AddonState::Idle));
            for text in [&name, &sub, &counts] {
                assert!(!text.contains("home."), "{text}");
            }
            assert!(name.contains("Star Citizen") && sub.contains("4.5"));
            for s in states {
                let (status, _) = status(&w, &card(s), true);
                assert!(!status.contains("home."), "{s:?}: {status}");
                if let Some((_, text, _)) = band(&w, &card(s), true) {
                    assert!(!text.contains("home."), "{s:?}: {text}");
                }
            }
            let mut c = card(AddonState::Connected { quiet: None });
            c.missing = vec!["gear is extended".into()];
            let (_, text, _) = band(&w, &c, true).unwrap();
            assert!(!text.contains("home."), "{text}");
        }
    }

    /// Red for failures, orange when it doesn't block, gray when quiet; no data and missing
    /// names follow required or optional.
    #[test]
    fn the_levels_follow_the_rule() {
        let w = Words::english();
        let level = |s, required| band(&w, &card(s), required).map(|(l, _, f)| (l, f));
        assert_eq!(
            level(AddonState::Idle, true),
            None,
            "Off: nothing waits yet"
        );
        assert_eq!(level(AddonState::Connected { quiet: None }, true), None);
        assert_eq!(
            level(AddonState::Waiting, true),
            Some((Level::Orange, None)),
            "never blocks"
        );
        assert_eq!(
            level(AddonState::Restarting { crashes: 1 }, true),
            Some((Level::Orange, None))
        );
        assert_eq!(
            level(AddonState::Stopped, false),
            Some((Level::Red, Some(AddonFix::StartAgain)))
        );
        assert_eq!(
            level(AddonState::Broken, false),
            Some((Level::Red, Some(AddonFix::OpenFolder)))
        );
        assert_eq!(
            level(AddonState::NotWhileAdmin, false),
            Some((Level::Red, None))
        );
        assert_eq!(
            level(AddonState::OtherVersion { theirs: 0 }, false),
            Some((Level::Red, Some(AddonFix::WebPage)))
        );
        // Its file not found: red when required, orange when optional.
        assert_eq!(
            level(AddonState::NeedsFile(FileTrouble::NotFound), true),
            Some((Level::Red, Some(AddonFix::FindFile)))
        );
        assert_eq!(
            level(AddonState::NeedsFile(FileTrouble::NotFound), false),
            Some((Level::Orange, Some(AddonFix::FindFile)))
        );
        let band_of = |t| band(&w, &card(AddonState::NeedsFile(t)), true).unwrap().1;
        assert_eq!(
            band_of(FileTrouble::NotFound),
            "Can't find SimConnect → Find it…"
        );
        // There but refused.
        assert_eq!(
            band_of(FileTrouble::WontLoad),
            "Can't load SimConnect → Find it…"
        );
        // Before its real try: orange with "Find it…"; an optional add-on's gray,
        // still with "Find it…" (an optional device's way).
        let warned = |warning| card(AddonState::FileWarning(warning));
        for warning in [
            FileWarning::PickGone,
            FileWarning::Last(FileTrouble::NotFound),
            FileWarning::Last(FileTrouble::WontLoad),
        ] {
            let (level, _, fix) = band(&w, &warned(warning), true).unwrap();
            assert_eq!((level, fix), (Level::Orange, Some(AddonFix::FindFile)));
            let (level, _, fix) = band(&w, &warned(warning), false).unwrap();
            assert_eq!((level, fix), (Level::Gray, Some(AddonFix::FindFile)));
        }
        let text = |warning| band(&w, &warned(warning), true).unwrap().1;
        assert_eq!(
            text(FileWarning::PickGone),
            "The SimConnect you pointed at is gone → Find it…"
        );
        assert_eq!(
            text(FileWarning::Last(FileTrouble::NotFound)),
            "Couldn't find SimConnect last time → Find it…"
        );
        let no_data = AddonState::Connected {
            quiet: Some(Quiet::NoData),
        };
        assert_eq!(level(no_data, true), Some((Level::Red, None)));
        assert_eq!(level(no_data, false), Some((Level::Orange, None)));
        let loading = AddonState::Connected {
            quiet: Some(Quiet::Loading),
        };
        assert_eq!(level(loading, true), Some((Level::Gray, None)));
        let (status, color) = status(&w, &card(AddonState::Stopped), true);
        assert_eq!((status.as_str(), color), ("stopped", Some(Level::Red)));
        assert_eq!(
            super::status(&w, &card(AddonState::Stopped), false).1,
            None,
            "unused: muted"
        );
    }
}
