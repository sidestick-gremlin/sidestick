//! Settings › Add-ons' list, worded (IDEAS.md "The add-ons list in Settings"; `docs/gui/addon-list.html`): what each row says
//! and which buttons it has. Pure: tested anywhere; `addon_list_ui.rs` draws it.

use sidestick_core::game::addon_rows::{Fault, State};

use crate::i18n::{Language, Words};
use crate::model::{AddonRow, AddonTrouble, AddonsSaid, AddonsView, FreshAddon};

/// The add-ons SideStick has its own name and line for, known before any is in place.
const OURS: [&str; 1] = ["msfs"];

/// The row's main button.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Main {
    Add,
    Update,
    /// Broken in place: the same download again.
    Again,
    /// Broken in place, in a build that downloads nothing: the zip picked by hand.
    FromZip,
    /// The download running.
    Cancel,
}

impl Main {
    pub fn word(self) -> &'static str {
        match self {
            Main::Add => "addon_list.add",
            Main::Update => "addon_list.update",
            Main::Again => "addon_list.again",
            Main::FromZip => "addon_list.from_zip",
            Main::Cancel => "home.cancel",
        }
    }
}

/// An orange line: under a row, or under "Check for updates" for the list itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Orange {
    pub text: String,
    /// "Get SideStick…" beside it.
    pub get_app: bool,
}

/// One row, worded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub name: String,
    pub what: Option<String>,
    /// "0.9", "no version" or "not installed"; its change log opens from it when it came with one.
    pub version: String,
    /// "1.1 is out".
    pub out: Option<String>,
    pub main: Option<Main>,
    /// Why `main` is grayed.
    pub grayed: Option<String>,
    pub remove: bool,
    pub orange: Vec<Orange>,
}

/// The name an add-on goes by.
pub fn name(w: &Words, row: &AddonRow) -> String {
    match OURS.contains(&row.signature.as_str()) {
        true => w.get(&format!("addon_list.{}.name", row.signature), &[]),
        false => row.short.clone(),
    }
}

/// The row. `on`: the engine is On, nothing changes in the add-ons folder.
pub fn line(w: &Words, view: &AddonsView, row: &AddonRow, on: bool) -> Line {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("addon_list.{key}"), args);
    let installed = row.state != State::NotInstalled;
    let main = match row.state {
        _ if row.busy.is_some() => Some(Main::Cancel),
        State::NotInstalled if view.online && (row.get.is_some() || row.newer.is_none()) => {
            Some(Main::Add)
        }
        State::Update if view.online => Some(Main::Update),
        // Nothing the list has for it (an old list, or it needs a newer SideStick): the zip by hand stays.
        State::Broken(_) if view.online && (row.get.is_some() || !row.listed) => Some(Main::Again),
        State::Broken(_) => Some(Main::FromZip),
        _ => None,
    };
    let busy = view.checking || view.rows.iter().any(|r| r.busy.is_some());
    let grayed = match main {
        None | Some(Main::Cancel) => None,
        _ if on => Some(t("off_first", &[])),
        _ if busy => Some(t("one_at_a_time", &[])),
        Some(Main::FromZip) => None,
        _ if view.no_network => Some(t("no_network", &[])),
        _ => None,
    };
    let mut orange = Vec::new();
    let mut say = |text, get_app| orange.push(Orange { text, get_app });
    if let State::Broken(fault) = row.state {
        let key = match fault {
            Fault::NoProgram => "no_program",
            Fault::Unreadable => "unreadable",
            Fault::NeedsNewer => "made_for_newer",
            Fault::Twice => "twice",
        };
        say(t(key, &[]), fault == Fault::NeedsNewer);
    }
    if let Some(v) = &row.newer {
        say(t("needs_newer", &[("version", v)]), true);
    }
    if let Some(trouble) = row.trouble {
        orange.push(self::trouble(w, trouble));
    }
    let latest = (row.newer.as_ref()).or(row.get.as_ref().filter(|_| row.state == State::Update));
    Line {
        name: name(w, row),
        what: (OURS.contains(&row.signature.as_str()))
            .then(|| t(&format!("{}.what", row.signature), &[])),
        version: match (&row.version, installed) {
            (Some(v), _) => v.clone(),
            (None, true) => t("no_version", &[]),
            (None, false) => t("not_installed", &[]),
        },
        out: latest
            .filter(|_| installed)
            .map(|v| t("is_out", &[("version", v)])),
        main,
        grayed,
        remove: installed && row.busy.is_none(),
        orange,
    }
}

/// A new add-on's line, in the user's language, else in English.
pub fn fresh_what(one: &FreshAddon, language: Language) -> &str {
    let line = |l: Language| one.what.get(l.code());
    (line(language).or_else(|| line(Language::English))).map_or("", String::as_str)
}

/// The button a download came from: grayed until its bar shows.
pub fn started(row: &AddonRow) -> Main {
    match row.state {
        State::NotInstalled => Main::Add,
        State::Broken(_) => Main::Again,
        _ => Main::Update,
    }
}

/// Why a check or a download did nothing.
pub fn trouble(w: &Words, trouble: AddonTrouble) -> Orange {
    let key = match trouble {
        AddonTrouble::NotOurs => "not_ours",
        AddonTrouble::CantReach => "cant_reach",
        AddonTrouble::NewerApp => "newer_app",
        AddonTrouble::NothingToGet => "nothing_to_get",
    };
    Orange {
        text: w.get(&format!("addon_list.{key}"), &[]),
        get_app: trouble == AddonTrouble::NewerApp,
    }
}

/// Beside "Check for updates": what a check said.
pub fn said(w: &Words, said: AddonsSaid) -> String {
    let key = match said {
        AddonsSaid::UpToDate => "addon_list.up_to_date",
        AddonsSaid::Nothing => "addon_list.nothing",
    };
    w.get(key, &[])
}

/// "Remove MSFS?" and its text.
pub fn remove(w: &Words, row: &AddonRow) -> (String, String) {
    let mut text = w.get("addon_list.remove_text", &[]);
    if row.used > 0 {
        text.push('\n');
        text.push_str(&w.count("addon_list.remove_used", row.used, &[]));
    }
    let title = w.get("addon_list.remove_title", &[("name", &name(w, row))]);
    (title, text)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(state: State, version: Option<&str>) -> AddonRow {
        AddonRow {
            signature: "msfs".into(),
            short: "MSFS".into(),
            state,
            version: version.map(str::to_string),
            get: None,
            listed: false,
            newer: None,
            trouble: None,
            busy: None,
            used: 0,
            log: None,
            news: None,
        }
    }

    fn view(online: bool, row: &AddonRow) -> AddonsView {
        AddonsView {
            rows: vec![row.clone()],
            online,
            ..Default::default()
        }
    }

    fn at(online: bool, on: bool, row: &AddonRow) -> Line {
        line(&Words::english(), &view(online, row), row, on)
    }

    #[test]
    fn a_row_follows_its_state() {
        let none = row(State::NotInstalled, None);
        let l = at(true, false, &none);
        assert_eq!(
            (l.name.as_str(), l.version.as_str()),
            ("MSFS", "not installed")
        );
        assert_eq!((l.main, l.grayed, l.remove), (Some(Main::Add), None, false));
        let here = row(State::InPlace, Some("1.0"));
        let l = at(true, false, &here);
        assert_eq!((l.main, l.out, l.remove), (None, None, true));
        let mut old = row(State::Update, Some("1.0"));
        old.get = Some("1.1".into());
        let l = at(true, false, &old);
        assert_eq!(
            (l.main, l.out.as_deref()),
            (Some(Main::Update), Some("1.1 is out"))
        );
        // On: grayed, saying why; downloading: Cancel, no Remove.
        assert!(
            at(true, true, &old)
                .grayed
                .unwrap()
                .starts_with("Switch off first")
        );
        old.busy = Some(Default::default());
        let l = at(true, false, &old);
        assert_eq!(
            (l.main, l.grayed, l.remove),
            (Some(Main::Cancel), None, false)
        );
    }

    /// A tester build before launch: no button that goes online; a broken one has the zip by hand.
    #[test]
    fn before_launch_nothing_goes_online() {
        assert_eq!(at(false, false, &row(State::NotInstalled, None)).main, None);
        assert_eq!(
            at(false, false, &row(State::InPlace, Some("1.0"))).main,
            None
        );
        for fault in [
            Fault::NoProgram,
            Fault::Unreadable,
            Fault::NeedsNewer,
            Fault::Twice,
        ] {
            let l = at(false, false, &row(State::Broken(fault), Some("1.0")));
            assert_eq!((l.main, l.orange.len()), (Some(Main::FromZip), 1));
        }
    }

    #[test]
    fn a_newer_one_that_doesnt_fit_offers_the_newer_sidestick() {
        let mut r = row(State::UpToDate, Some("1.0"));
        r.newer = Some("1.1".into());
        let l = at(true, false, &r);
        assert_eq!((l.main, l.out.as_deref()), (None, Some("1.1 is out")));
        assert_eq!(l.orange[0].text, "1.1 needs a newer SideStick.");
        assert!(l.orange[0].get_app);
        r.listed = true;
        // None that fits, none in place: nothing to add. Broken in place: the zip by hand.
        r.state = State::NotInstalled;
        assert_eq!(at(true, false, &r).main, None);
        r.state = State::Broken(Fault::Twice);
        assert_eq!(at(true, false, &r).main, Some(Main::FromZip));
        // The list read and nothing in it for this one: the same. Not read yet: the click finds out.
        r.newer = None;
        assert_eq!(at(true, false, &r).main, Some(Main::FromZip));
        r.listed = false;
        assert_eq!(at(true, false, &r).main, Some(Main::Again));
    }

    /// The same line under "Check for updates" and under a row: the button with it in both.
    #[test]
    fn a_list_made_for_a_newer_sidestick_offers_it() {
        let w = Words::english();
        let newer = trouble(&w, AddonTrouble::NewerApp);
        assert!(newer.get_app);
        assert!(!trouble(&w, AddonTrouble::CantReach).get_app);
        let mut r = row(State::InPlace, Some("1.0"));
        r.trouble = Some(AddonTrouble::NewerApp);
        assert_eq!(at(true, false, &r).orange, [newer]);
    }

    #[test]
    fn no_network_grays_what_needs_it_alone() {
        let w = Words::english();
        let add = row(State::NotInstalled, None);
        let mut v = view(true, &add);
        v.no_network = true;
        assert_eq!(
            line(&w, &v, &add, false).grayed.as_deref(),
            Some("No network connected.")
        );
        let broken = row(State::Broken(Fault::Twice), Some("1.0"));
        v.online = false;
        assert_eq!(line(&w, &v, &broken, false).grayed, None);
    }

    #[test]
    fn a_new_add_on_speaks_the_users_language_or_english() {
        let mut one = FreshAddon {
            name: "Star Citizen".into(),
            what: [("en", "Your ship."), ("fr", "Votre vaisseau.")]
                .map(|(l, t)| (l.to_string(), t.to_string()))
                .into(),
        };
        assert_eq!(fresh_what(&one, Language::French), "Votre vaisseau.");
        assert_eq!(fresh_what(&one, Language::English), "Your ship.");
        one.what.remove("fr");
        assert_eq!(fresh_what(&one, Language::French), "Your ship.");
    }

    #[test]
    fn remove_says_how_many_profiles_use_it() {
        let w = Words::english();
        let mut r = row(State::InPlace, Some("1.0"));
        assert_eq!(remove(&w, &r).0, "Remove MSFS?");
        assert!(!remove(&w, &r).1.contains("profile"));
        r.used = 2;
        assert!(remove(&w, &r).1.contains("2 profiles use it"));
    }

    /// Every line worded, in both languages, no key left showing.
    #[test]
    fn everything_is_worded() {
        for w in [Words::english(), Words::french()] {
            let mut texts = Vec::new();
            for state in [
                State::NotInstalled,
                State::Update,
                State::InPlace,
                State::Broken(Fault::NoProgram),
                State::Broken(Fault::Unreadable),
                State::Broken(Fault::NeedsNewer),
                State::Broken(Fault::Twice),
            ] {
                let mut r = row(state, None);
                (r.get, r.newer, r.used) = (Some("1".into()), Some("2".into()), 1);
                for (on, no_network, checking) in [
                    (true, false, false),
                    (false, true, false),
                    (false, false, true),
                ] {
                    let mut v = view(true, &r);
                    (v.no_network, v.checking) = (no_network, checking);
                    let l = line(&w, &v, &r, on);
                    texts.extend([l.name, l.version]);
                    texts.extend(l.what.into_iter().chain(l.out).chain(l.grayed));
                    texts.extend(l.orange.into_iter().map(|o| o.text));
                }
                let (title, text) = remove(&w, &r);
                texts.extend([title, text]);
            }
            for t in [
                AddonTrouble::NotOurs,
                AddonTrouble::CantReach,
                AddonTrouble::NewerApp,
                AddonTrouble::NothingToGet,
            ] {
                texts.push(trouble(&w, t).text);
            }
            texts.extend([AddonsSaid::UpToDate, AddonsSaid::Nothing].map(|s| said(&w, s)));
            for m in [
                Main::Add,
                Main::Update,
                Main::Again,
                Main::FromZip,
                Main::Cancel,
            ] {
                texts.push(w.get(m.word(), &[]));
            }
            for key in [
                "check",
                "checking",
                "check_hint",
                "update_hint",
                "remove",
                "whats_new",
                "whats_new_in",
                "new",
                "needs_newer_app",
                "log_title",
                "from_zip_hint",
            ] {
                texts.push(w.get(&format!("addon_list.{key}"), &[]));
            }
            for text in texts {
                assert!(
                    !text.contains("addon_list.") && !text.contains("home."),
                    "{text}"
                );
            }
        }
    }
}
