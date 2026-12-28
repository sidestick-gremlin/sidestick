//! What each row of the add-ons list in Settings shows (IDEAS.md "The add-ons list in Settings"): what's in the add-ons
//! folder beside what we publish ([`super::addon_list`]), which version a click gets, and what's new in it.

use std::cmp::Ordering;

use super::addon::{AddonFile, FORMAT, Header};
use super::addon_list::{List, Newer, Published};
use super::install::{Folder, OLDEST_FORMAT, claims, compare};

/// One folder of the add-ons folder, and whether what it holds can run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Found {
    pub folder: Folder,
    /// None: nothing wrong with it.
    pub fault: Option<Fault>,
}

/// An add-on in place that can't run: an orange line and "Add again".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Its exe is gone (an antivirus took it).
    NoProgram,
    /// Its list file is missing or doesn't read.
    Unreadable,
    /// Made for a newer SideStick than this one (a SideStick put back to an older one).
    NeedsNewer,
    /// In two folders or more.
    Twice,
}

impl Found {
    /// `text`: its list file, None when it can't be read; `has`: whether the folder holds this file.
    pub fn read(name: &str, text: Option<&str>, has: impl Fn(&str) -> bool) -> Self {
        let header = text.and_then(Header::read);
        let format = header.as_ref().and_then(|h| h.format);
        let fault = match text.map(AddonFile::parse) {
            _ if format.is_some_and(|f| f > FORMAT) => Some(Fault::NeedsNewer),
            _ if format.is_some_and(|f| f < OLDEST_FORMAT) => Some(Fault::Unreadable),
            Some(Ok(file)) if has(&file.exe) => None,
            Some(Ok(_)) => Some(Fault::NoProgram),
            _ => Some(Fault::Unreadable),
        };
        Self {
            folder: Folder {
                name: name.to_string(),
                header,
            },
            fault,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    NotInstalled,
    /// In place and fine; whether a newer one is out isn't known (no check made, or the list doesn't name it).
    InPlace,
    /// In place, and nothing newer that this SideStick runs.
    UpToDate,
    /// A newer one is out: "Update".
    Update,
    Broken(Fault),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row<'a> {
    pub state: State,
    /// The version in place, the newest when there are several. None: not installed, or it doesn't say.
    pub version: Option<&'a str>,
    /// What Add, Update or "Add again" downloads. None: nothing this SideStick should take.
    pub get: Option<&'a Published>,
    /// A newer one still, that needs a newer SideStick ("1.1 needs a newer SideStick").
    pub newer: Option<&'a Newer>,
}

/// The row of one add-on. `list`: None until a check was made.
pub fn row<'a>(signature: &str, found: &'a [Found], list: Option<&'a List>) -> Row<'a> {
    let here: Vec<&Found> = (found.iter())
        .filter(|f| claims(&f.folder, signature))
        .collect();
    let newest = |headers: &mut dyn Iterator<Item = &'a Header>| {
        (headers.filter_map(|h| h.version.as_deref())).max_by(|a, b| compare(Some(a), Some(b)))
    };
    let mut headers = here.iter().filter_map(|f| f.folder.header.as_ref());
    let version = newest(&mut headers);
    // An old list served again takes nobody back: never below what's in place. One this SideStick can't run doesn't count.
    let mut runs = (here.iter().filter_map(|f| f.folder.header.as_ref()))
        .filter(|h| h.format.is_none_or(|f| f <= FORMAT));
    let floor = newest(&mut runs);

    let out: Vec<&Published> = (list.iter().flat_map(|l| &l.addons))
        .filter(|p| p.signature == signature)
        .collect();
    let is = |v: &str, than: Option<&str>| compare(Some(v), than);
    let fits = (out.iter())
        .filter(|p| (OLDEST_FORMAT..=FORMAT).contains(&p.format))
        .max_by(|a, b| is(&a.version, Some(&b.version)).then(a.format.cmp(&b.format)))
        .copied();
    let above: Vec<&Newer> = (list.iter().flat_map(|l| &l.newer))
        .filter(|n| n.signature == signature)
        .collect();
    let newer = (above.iter())
        .filter(|n| is(&n.version, version).is_gt())
        .filter(|n| fits.is_none_or(|f| is(&n.version, Some(&f.version)).is_gt()))
        .max_by(|a, b| is(&a.version, Some(&b.version)))
        .copied();

    let fault = match here[..] {
        [] => None,
        [one] => one.fault,
        _ => Some(Fault::Twice),
    };
    let (state, get) = match fault {
        _ if here.is_empty() => (State::NotInstalled, fits),
        Some(fault) => {
            let get = fits.filter(|p| is(&p.version, floor) != Ordering::Less);
            (State::Broken(fault), get)
        }
        None => match fits.filter(|p| is(&p.version, version).is_gt()) {
            Some(p) => (State::Update, Some(p)),
            None if out.is_empty() && above.is_empty() => (State::InPlace, None),
            None => (State::UpToDate, None),
        },
    };
    Row {
        state,
        version,
        get,
        newer,
    }
}

/// What's new since the user's version, from a change log whose headings say each one's ("## MSFS add-on 0.9 (2026-12-24)"):
/// the sections of the versions after it. Theirs not among them, or none: all of them.
pub fn whats_new(log: &str, since: Option<&str>) -> String {
    whats_new_since(log, since, false).0
}

/// The same, and whether the log stops before the user's version (some they skipped aren't in it). `its_own`: their version's
/// section too, a tester build's, which comes before the version it carries the number of.
pub fn whats_new_since(log: &str, since: Option<&str>, its_own: bool) -> (String, bool) {
    let sections = sections(log);
    let against = |v: &str| compare(Some(v), since);
    let among = sections.iter().any(|(v, _)| against(v).is_eq());
    let stops = !among && sections.iter().all(|(v, _)| against(v).is_gt());
    let text = (sections.into_iter())
        .filter(|(v, _)| !among || against(v).is_gt() || (its_own && against(v).is_eq()))
        .map(|(_, text)| text)
        .collect();
    (text, stops)
}

/// The newest `most` versions' sections, for the signed list: never the whole file.
pub fn last_versions(log: &str, most: usize) -> String {
    (sections(log).into_iter())
        .take(most)
        .map(|(_, text)| text)
        .collect()
}

/// The newest versions' sections, as many as weigh `most` bytes together.
pub fn versions_within(log: &str, most: usize) -> String {
    let mut out = String::new();
    for (_, text) in sections(log) {
        if out.len() + text.len() > most {
            break;
        }
        out.push_str(&text);
    }
    out
}

/// A change log's versions with their text, in the file's order (the newest first).
fn sections(log: &str) -> Vec<(&str, String)> {
    let mut sections: Vec<(&str, String)> = Vec::new();
    for line in log.lines() {
        if let Some(version) = heading_version(line) {
            sections.push((version, String::new()));
        }
        // What's before the first one (the file's title) is no version's.
        if let Some((_, text)) = sections.last_mut() {
            text.push_str(line);
            text.push('\n');
        }
    }
    sections
}

/// The version in a `##` heading: the last word before the date. None: another line, or a heading without one.
fn heading_version(line: &str) -> Option<&str> {
    let heading = line.strip_prefix("## ")?;
    // The date's "(" must follow: "Checked on MSFS 2024" is no version.
    let (words, _) = heading.split_once('(')?;
    let last = words.split_whitespace().next_back()?;
    let numbers = (last.split('.')).all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    numbers.then_some(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(format: u32, version: Option<&str>) -> String {
        let version = version.map_or(String::new(), |v| format!("version = \"{v}\"\n"));
        format!(
            "format = {format}\nsignature = \"msfs\"\n{version}game = \"Flight\"\nshort = \"MSFS\"\n\
             reads = \"2020\"\nexe = \"msfs.exe\"\n"
        )
    }

    /// The add-on in a folder, whole.
    fn fine(version: &str) -> Found {
        let version = Some(version).filter(|v| !v.is_empty());
        Found::read("msfs", Some(&text(11, version)), |f| f == "msfs.exe")
    }

    fn out(entries: &[(&str, u32)]) -> List {
        List {
            fresh: Vec::new(),
            newer: (entries.iter())
                .filter(|(_, format)| *format > FORMAT)
                .map(|(version, format)| Newer {
                    signature: "msfs".into(),
                    version: version.to_string(),
                    format: *format,
                    changes: String::new(),
                })
                .collect(),
            addons: (entries.iter())
                .filter(|(_, format)| *format <= FORMAT)
                .map(|(version, format)| Published {
                    signature: "msfs".into(),
                    version: version.to_string(),
                    format: *format,
                    needs_sidestick: None,
                    url: String::new(),
                    size: 1,
                    sha256: [0; 32],
                    changes: String::new(),
                })
                .collect(),
        }
    }

    /// The row in short: its state, the version a click gets, the newer one that doesn't fit.
    fn short(found: &[Found], list: Option<&List>) -> (State, Option<String>, Option<String>) {
        let r = row("msfs", found, list);
        (
            r.state,
            r.get.map(|p| p.version.clone()),
            r.newer.map(|n| n.version.clone()),
        )
    }

    fn some(v: &str) -> Option<String> {
        Some(v.to_string())
    }

    #[test]
    fn a_folder_says_what_is_wrong_with_it() {
        let read = |text: Option<&str>, exe: bool| Found::read("msfs", text, |_| exe).fault;
        let good = text(11, Some("1.0"));
        assert_eq!(read(Some(&good), true), None);
        assert_eq!(read(Some(&good), false), Some(Fault::NoProgram));
        assert_eq!(read(None, true), Some(Fault::Unreadable));
        let cut = Some(&good[..40]);
        assert_eq!(read(cut, true), Some(Fault::Unreadable));
        let newer = text(FORMAT + 1, Some("2.0"));
        assert_eq!(read(Some(&newer), true), Some(Fault::NeedsNewer));
        let old = text(OLDEST_FORMAT - 1, None);
        assert_eq!(read(Some(&old), true), Some(Fault::Unreadable));
    }

    #[test]
    fn not_installed_up_to_date_and_an_update() {
        let list = out(&[("1.1", 11)]);
        assert_eq!(short(&[], None), (State::NotInstalled, None, None));
        let add = (State::NotInstalled, some("1.1"), None);
        assert_eq!(short(&[], Some(&list)), add);
        assert_eq!(short(&[fine("1.0")], None), (State::InPlace, None, None));
        let update = (State::Update, some("1.1"), None);
        assert_eq!(short(&[fine("1.0")], Some(&list)), update);
        assert_eq!(short(&[fine("")], Some(&list)), update, "from before 0.9");
        // The same, or an old list served again: nobody is taken back.
        for have in ["1.1", "1.2", "1.10"] {
            let got = short(&[fine(have)], Some(&list));
            assert_eq!(got, (State::UpToDate, None, None), "{have}");
        }
        // A list that doesn't name it says nothing of it.
        let none = List::default();
        assert_eq!(short(&[fine("1.0")], Some(&none)).0, State::InPlace);
        assert_eq!(row("msfs", &[fine("1.0")], None).version, Some("1.0"));
    }

    #[test]
    fn the_newest_that_fits_and_the_newer_one_that_doesnt() {
        let list = out(&[("1.0", 10), ("2.0", FORMAT + 1), ("1.1", 11), ("9.0", 0)]);
        let new = some("2.0");
        let got = short(&[], Some(&list));
        assert_eq!(got, (State::NotInstalled, some("1.1"), new.clone()));
        let got = short(&[fine("1.0")], Some(&list));
        assert_eq!(got, (State::Update, some("1.1"), new.clone()));
        let got = short(&[fine("1.1")], Some(&list));
        assert_eq!(got, (State::UpToDate, None, new.clone()));
        // Nothing that fits at all.
        let only = out(&[("2.0", FORMAT + 1)]);
        assert_eq!(
            short(&[], Some(&only)),
            (State::NotInstalled, None, new.clone())
        );
        assert_eq!(
            short(&[fine("")], Some(&only)),
            (State::UpToDate, None, new)
        );
        // Made for a newer SideStick, yet no newer than what fits: nothing to say.
        let same = out(&[("1.1", FORMAT + 1), ("1.1", 11)]);
        assert_eq!(short(&[], Some(&same)).2, None);
    }

    #[test]
    fn one_broken_in_place_is_added_again() {
        let list = out(&[("1.1", 11), ("2.0", FORMAT + 1)]);
        let gone = |v: &str| Found::read("msfs", Some(&text(11, Some(v))), |_| false);
        let broken = |fault| (State::Broken(fault), some("1.1"), some("2.0"));
        for have in ["1.0", "1.1"] {
            let got = short(&[gone(have)], Some(&list));
            assert_eq!(got, broken(Fault::NoProgram), "{have}");
        }
        // Newer than the list's: an old list takes nobody back, broken or not.
        let got = short(&[gone("1.2")], Some(&list));
        assert_eq!(got.1, None);
        // Nothing that reads in a folder of its name; another's folder is another's.
        let bad = Found::read("MSFS", None, |_| true);
        let notes = Found::read("notes", None, |_| true);
        let got = short(&[bad, notes.clone()], Some(&list));
        assert_eq!(got, broken(Fault::Unreadable));
        assert_eq!(short(&[notes], Some(&list)).0, State::NotInstalled);
        // Twice, one of the two broken or not.
        let got = short(&[fine("1.0"), gone("1.1")], Some(&list));
        assert_eq!(got, broken(Fault::Twice));
        assert_eq!(
            short(&[fine("1.0"), fine("1.0")], None).0,
            State::Broken(Fault::Twice)
        );
        // SideStick put back to an older one: the add-on it can run is older, and right.
        let ahead = Found::read("msfs", Some(&text(FORMAT + 1, Some("2.0"))), |_| true);
        let got = short(&[ahead], Some(&list));
        assert_eq!(got, (State::Broken(Fault::NeedsNewer), some("1.1"), None));
    }

    #[test]
    fn whats_new_since_the_users_version() {
        let log = "# What's new\n\nIntro.\n\n## MSFS add-on 1.10 (2027-03-01)\n\n- Ten.\n\n### Fixed\n\n- A.\n\n\
                   ## MSFS add-on 1.9 (2027-02-01)\n\n- Nine.\n\n## Checked on MSFS 2024\n\n- B.\n\n## MSFS add-on 0.9 (2026-12-24)\n\n- First.\n";
        let has = |since: Option<&str>| {
            let new = whats_new(log, since);
            ["Intro", "Ten", "- A.", "Nine", "- B.", "First"].map(|w| new.contains(w))
        };
        assert_eq!(has(Some("1.9")), [false, true, true, false, false, false]);
        assert_eq!(has(Some("0.9")), [false, true, true, true, true, false]);
        let all = [false, true, true, true, true, true];
        assert_eq!(has(Some("1.0")), all, "not among them");
        assert_eq!(has(None), all);
        assert_eq!(whats_new(log, Some("1.10")), "");
        assert!(whats_new(log, None).starts_with("## MSFS add-on 1.10"));
        assert_eq!(whats_new("no heading", None), "");
        assert_eq!(last_versions(log, 9), whats_new(log, None));
        assert_eq!(last_versions(log, 2), whats_new(log, Some("0.9")));
    }

    /// The MSFS add-on's own change log has the headings this reads.
    #[test]
    fn the_real_change_log_reads() {
        let log = include_str!("../../../../addons/msfs/CHANGELOG.md");
        assert!(whats_new(log, None).contains("## MSFS add-on 0.9"));
        assert!(!whats_new(log, Some("0.9")).contains("## MSFS add-on 0.9 "));
    }
}
