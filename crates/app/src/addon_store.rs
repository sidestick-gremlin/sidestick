//! The add-ons list in Settings (IDEAS.md "The add-ons list in Settings"): what's in the add-ons folder, the signed list once
//! it was asked for, and the one download at a time, on a thread of its own. What a row shows is
//! `sidestick_core::game::addon_rows`'s; putting a zip in place is [`crate::addon_zip`]'s, as for one picked by hand.
//!
//! Nothing here goes online by itself: only from "Check for updates", Add, Update or "Add again". The thread never touches a
//! file and nobody waits for it: cancelled, its answer is thrown away.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use sidestick_core::game::addon_list::{self, List, MAX_FILE, Published, Refused, Source};
use sidestick_core::game::addon_rows::{Found, Row, row, whats_new};
use sidestick_core::game::install::{LIST_FILE, claims};
use sidestick_gui::model::{AddonRow, AddonTrouble, AddonsSaid, AddonsView, Download, FreshAddon};

use crate::fetch::{self, Failed, Watch};

/// An add-on's own change log, in its folder.
const LOG_FILE: &str = "CHANGELOG.md";
/// The most of it read: ours is a few KB.
const MAX_LOG: u64 = 256 * 1024;

/// How often Windows is asked whether a network is connected, while Settings is open.
const ASK_EVERY: Duration = Duration::from_secs(2);

/// The practice key's public half: test builds only (`tools/release.ps1` refuses an exe that holds it).
#[cfg(feature = "practice")]
const PRACTICE_KEY: &str = "RWSylV6nCXpUvWnasOyH/6bdV10yl14cXNfLZYypSLiB7Pp44fS+aIUI";

/// Where this build's add-ons come from. None: no online buttons (every build before launch).
#[cfg(not(feature = "practice"))]
fn source() -> Option<Source<'static>> {
    addon_list::PUBLISHED
}

/// A test build: the list's address in `SIDESTICK_ADDONS`, its zips in the same folder.
#[cfg(feature = "practice")]
fn source() -> Option<Source<'static>> {
    static AT: std::sync::OnceLock<Option<(String, String)>> = std::sync::OnceLock::new();
    practice("SIDESTICK_ADDONS", &AT).or(addon_list::PUBLISHED)
}

/// A signed file's address in this variable, what it names in the same folder.
#[cfg(feature = "practice")]
pub(crate) fn practice(
    variable: &str,
    at: &'static std::sync::OnceLock<Option<(String, String)>>,
) -> Option<Source<'static>> {
    let at = at.get_or_init(|| {
        let list = std::env::var(variable).ok()?;
        let folder = list[..=list.rfind('/')?].to_string();
        Some((list, folder))
    });
    at.as_ref().map(|(list, zips)| Source {
        list,
        zips,
        keys: &[PRACTICE_KEY],
    })
}

/// One folder of the add-ons folder, with its change log.
#[derive(Debug, Clone)]
struct Local {
    found: Found,
    log: Option<Arc<str>>,
}

/// What the thread was asked.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    Check,
    Get(String),
}

/// A zip that is the one we published, still to be put in place.
#[derive(Debug)]
pub struct Ready {
    pub published: Published,
    pub zip: Vec<u8>,
}

/// The thread's answer: the list when it read, then the zip or what went wrong.
struct Answer {
    list: Option<List>,
    got: Result<Option<Ready>, AddonTrouble>,
    /// For the session log.
    why: Option<String>,
}

struct Job {
    asked: Asked,
    progress: Arc<Download>,
    watch: Arc<Watch>,
    answer: Receiver<Answer>,
}

#[derive(Default)]
pub struct Store {
    local: Vec<Local>,
    list: Option<List>,
    job: Option<Job>,
    /// The last thing that went wrong, on this row (None: on the list's own line).
    trouble: Option<(Option<String>, AddonTrouble)>,
    said: Option<AddonsSaid>,
    /// Settings is open: Windows is asked about the network.
    open: bool,
    no_network: bool,
    asked_network: Option<Instant>,
}

impl Store {
    /// The add-ons folder read again (Settings opened, the window back in front).
    pub fn look(&mut self, addons: &Path) {
        self.local = local(addons);
    }

    /// An add-on was put in place or removed: the folder read again, and what was said before is no longer true.
    pub fn changed(&mut self, addons: &Path) {
        (self.trouble, self.said) = (None, None);
        self.look(addons);
    }

    /// Settings opened or closed. Closed: a download stops, nothing changed.
    pub fn open(&mut self, open: bool, addons: &Path) {
        self.open = open;
        match open {
            true => {
                self.look(addons);
                (self.trouble, self.said, self.asked_network) = (None, None, None);
            }
            false => self.cancel(),
        }
    }

    /// The download stops: its thread sees it between two reads, its answer goes nowhere.
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take() {
            job.watch.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// Switched on: a download stops ("Check for updates" may end).
    pub fn switched_on(&mut self) {
        if matches!(&self.job, Some(j) if j.asked != Asked::Check) {
            self.cancel();
        }
    }

    pub fn check(&mut self) {
        self.start(Asked::Check);
    }

    /// Add, Update or "Add again".
    pub fn get(&mut self, signature: String) {
        if crate::addons::known().contains(&signature.as_str()) {
            self.start(Asked::Get(signature));
        }
    }

    fn start(&mut self, asked: Asked) {
        let Some(source) = source() else {
            return;
        };
        if self.job.is_some() {
            return;
        }
        (self.trouble, self.said) = (None, None);
        let (send, answer) = channel();
        let watch = Arc::new(Watch::default());
        let progress = Arc::new(Download::default());
        let found: Vec<Found> = self.local.iter().map(|l| l.found.clone()).collect();
        let (w, p, what) = (watch.clone(), progress.clone(), asked.clone());
        let started = std::thread::Builder::new()
            .name("add-ons download".to_string())
            .spawn(move || {
                // Nobody listening any more: cancelled.
                let _ = send.send(ask(&source, &what, &found, &w, &p));
            });
        match started {
            Ok(_) => {
                self.job = Some(Job {
                    asked,
                    progress,
                    watch,
                    answer,
                })
            }
            Err(e) => crate::session_log::note(&format!("add-ons: no thread: {e}")),
        }
    }

    /// Looked at in the controller's loop: a zip to put in place, and whether what's shown changed.
    pub fn poll(&mut self) -> (Option<Ready>, bool) {
        let mut changed = false;
        if self.open && self.asked_network.is_none_or(|t| t.elapsed() >= ASK_EVERY) {
            self.asked_network = Some(Instant::now());
            let none = source().is_some() && fetch::no_network();
            changed = none != self.no_network;
            self.no_network = none;
        }
        let Some(job) = &self.job else {
            return (None, changed);
        };
        let answer = match job.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return (None, changed),
            // Its thread crashed (the crash file says it).
            Err(TryRecvError::Disconnected) => Answer {
                list: None,
                got: Err(AddonTrouble::CantReach),
                why: Some("its thread stopped".to_string()),
            },
        };
        let asked = self.job.take().expect("looked at above").asked;
        if let Some(why) = answer.why {
            crate::session_log::note(&format!("add-ons: {asked:?}: {why}"));
        }
        if answer.list.is_some() {
            self.list = answer.list;
        }
        let on = match asked {
            Asked::Check => None,
            Asked::Get(signature) => Some(signature),
        };
        match answer.got {
            Ok(ready) => {
                if on.is_none() {
                    self.said = self.verdict();
                }
                (ready, true)
            }
            Err(trouble) => {
                self.trouble = Some((on, trouble));
                (None, true)
            }
        }
    }

    /// What's said after a check that finds nothing to update.
    fn verdict(&self) -> Option<AddonsSaid> {
        use sidestick_core::game::addon_rows::State;
        let found = self.found();
        let rows: Vec<Row> = (signatures(&found).iter())
            .map(|s| row(s, &found, self.list.as_ref()))
            .collect();
        let quiet = |r: &Row| {
            matches!(
                r.state,
                State::UpToDate | State::InPlace | State::NotInstalled
            ) && (r.newer.is_none() || r.state == State::NotInstalled)
        };
        match () {
            _ if !rows.iter().all(quiet) => None,
            // Up to date, only when the list says so of one: one it doesn't name isn't known to be.
            _ if rows.iter().any(|r| r.state == State::InPlace)
                || rows.iter().all(|r| r.state == State::NotInstalled) =>
            {
                Some(AddonsSaid::Nothing)
            }
            _ => Some(AddonsSaid::UpToDate),
        }
    }

    /// The zip put in place wasn't what the list said: on its row, as a download that isn't ours.
    pub fn refused(&mut self, signature: &str) {
        self.trouble = Some((Some(signature.to_string()), AddonTrouble::NotOurs));
    }

    /// Every folder that holds this add-on, by its name: what "Remove" takes.
    pub fn folders(&self, signature: &str) -> Vec<String> {
        (self.local.iter())
            .filter(|l| claims(&l.found.folder, signature))
            .map(|l| l.found.folder.name.clone())
            .collect()
    }

    /// Its short name ("MSFS"), else its signature.
    pub fn short(&self, signature: &str) -> String {
        (self.local.iter())
            .filter(|l| claims(&l.found.folder, signature))
            .find_map(|l| l.found.folder.header.as_ref()?.short.clone())
            .unwrap_or_else(|| signature.to_string())
    }

    fn found(&self) -> Vec<Found> {
        self.local.iter().map(|l| l.found.clone()).collect()
    }

    /// `used`: how many profiles use this add-on.
    pub fn view(&self, used: impl Fn(&str) -> usize) -> AddonsView {
        let found = self.found();
        let rows = (signatures(&found).into_iter())
            .map(|s| {
                let r = row(&s, &found, self.list.as_ref());
                let here = || self.local.iter().filter(|l| claims(&l.found.folder, &s));
                let trouble = (self.trouble.as_ref())
                    .filter(|(on, _)| on.as_deref() == Some(s.as_str()))
                    .map(|(_, t)| *t);
                // The newest one's, as "is out" names it.
                let news = (r.newer.map(|n| &n.changes))
                    .or(r.get.map(|p| &p.changes))
                    .filter(|_| r.version.is_some());
                AddonRow {
                    short: self.short(&s),
                    state: r.state,
                    version: r.version.map(str::to_string),
                    get: r.get.map(|p| p.version.clone()),
                    listed: self.list.is_some(),
                    newer: r.newer.map(|p| p.version.clone()),
                    trouble,
                    busy: (self.job.as_ref())
                        .filter(|j| j.asked == Asked::Get(s.clone()))
                        .map(|j| j.progress.clone()),
                    used: used(&s),
                    // The one in place: the newest folder's, as its version is.
                    log: here()
                        .filter(|l| {
                            let v = l
                                .found
                                .folder
                                .header
                                .as_ref()
                                .and_then(|h| h.version.as_deref());
                            v == r.version
                        })
                        .find_map(|l| l.log.clone()),
                    news: news
                        .map(|p| whats_new(p, r.version))
                        .filter(|t| !t.is_empty())
                        .map(Arc::from),
                    signature: s,
                }
            })
            .collect();
        AddonsView {
            rows,
            // Known once the list was read, which a click alone does.
            fresh: (self.list.iter().flat_map(|l| &l.fresh))
                .map(|f| FreshAddon {
                    name: f.name.clone(),
                    what: f.what.clone(),
                })
                .collect(),
            online: source().is_some(),
            no_network: self.no_network,
            checking: matches!(&self.job, Some(j) if j.asked == Asked::Check),
            said: self.said,
            trouble: (self.trouble.as_ref())
                .filter(|(on, _)| on.is_none())
                .map(|(_, t)| *t),
        }
    }
}

/// The rows: ours, in our order, then a dev build's fake one when it's in the folder.
fn signatures(found: &[Found]) -> Vec<String> {
    (crate::addons::known().into_iter())
        .filter(|s| {
            *s != crate::fake_addon::SIGNATURE || found.iter().any(|f| claims(&f.folder, s))
        })
        .map(str::to_string)
        .collect()
}

fn local(addons: &Path) -> Vec<Local> {
    let Ok(entries) = std::fs::read_dir(addons) else {
        return Vec::new();
    };
    (entries.flatten())
        .filter(|e| e.path().is_dir())
        .map(|e| {
            let dir = e.path();
            let text = std::fs::read_to_string(dir.join(LIST_FILE)).ok();
            let has = |f: &str| dir.join(f).is_file();
            let log = dir.join(LOG_FILE);
            let small = std::fs::metadata(&log).is_ok_and(|m| m.len() <= MAX_LOG);
            Local {
                found: Found::read(&e.file_name().to_string_lossy(), text.as_deref(), has),
                log: (small.then(|| std::fs::read_to_string(&log).ok()))
                    .flatten()
                    .map(Arc::from),
            }
        })
        .collect()
}

/// On the thread: the list asked for afresh and checked, then the zip it names for this SideStick, checked.
fn ask(source: &Source, asked: &Asked, found: &[Found], watch: &Watch, bar: &Download) -> Answer {
    let failed = |list, trouble, why: String| Answer {
        list,
        got: Err(trouble),
        why: Some(why),
    };
    let file = match fetch::get(source.list, MAX_FILE as u64, watch) {
        Ok(file) => file,
        Err(Failed::TooBig) => {
            return failed(
                None,
                AddonTrouble::NotOurs,
                "the list is too big".to_string(),
            );
        }
        Err(e) => return failed(None, AddonTrouble::CantReach, format!("the list: {e:?}")),
    };
    let list = match List::open(&file, source, &crate::addons::known()) {
        Ok(list) => list,
        Err(Refused::NewerFormat) => {
            return failed(
                None,
                AddonTrouble::NewerApp,
                "the list is newer".to_string(),
            );
        }
        Err(e) => return failed(None, AddonTrouble::NotOurs, format!("the list: {e:?}")),
    };
    let Asked::Get(signature) = asked else {
        return Answer {
            list: Some(list),
            got: Ok(None),
            why: None,
        };
    };
    let Some(published) = row(signature, found, Some(&list)).get.cloned() else {
        return failed(
            Some(list),
            AddonTrouble::NothingToGet,
            "nothing to get".to_string(),
        );
    };
    bar.starts(published.size);
    // The signed size is the most read; its bytes then decide.
    let zip = fetch::get_showing(&published.url, published.size, watch, |n| bar.reads(n));
    let zip = match zip {
        Ok(zip) if (zip.len() as u64) < published.size => {
            let why = format!("the zip is cut at {} of {}", zip.len(), published.size);
            return failed(Some(list), AddonTrouble::CantReach, why);
        }
        Ok(zip) => zip,
        Err(Failed::TooBig) => {
            return failed(
                Some(list),
                AddonTrouble::NotOurs,
                "the zip is too big".to_string(),
            );
        }
        Err(e) => {
            return failed(
                Some(list),
                AddonTrouble::CantReach,
                format!("the zip: {e:?}"),
            );
        }
    };
    match published.check_zip(&zip) {
        Ok(()) => Answer {
            list: Some(list),
            got: Ok(Some(Ready { published, zip })),
            why: None,
        },
        Err(e) => failed(Some(list), AddonTrouble::NotOurs, format!("the zip: {e:?}")),
    }
}

#[cfg(all(test, feature = "practice"))]
mod tests {
    use super::*;
    use sidestick_core::game::addon_rows::State;

    /// Waits for the thread's answer, as the controller's loop does.
    fn wait(store: &mut Store) -> Option<Ready> {
        let from = Instant::now();
        while store.job.is_some() {
            assert!(from.elapsed() < Duration::from_secs(30));
            std::thread::sleep(Duration::from_millis(10));
            if let (Some(ready), _) = store.poll() {
                return Some(ready);
            }
        }
        None
    }

    /// Any server that behaves (the Raspberry Pi's): its list and the zip it names, through SideStick's own download. Prints the
    /// version, to see a replaced list at once.
    /// `SIDESTICK_ADDONS=https://…/addons-1 cargo test -p sidestick-app --features practice good_server -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a server with a signed list"]
    fn a_good_server_gives_what_it_lists() {
        let mut store = Store::default();
        store.get("msfs".to_string());
        let ready = wait(&mut store).unwrap_or_else(|| panic!("{:?}", store.trouble));
        println!("got {}", ready.published.version);
    }

    /// The whole way on the practice server (`tools/addons-practice.py`, running): every way it can go, then the zip
    /// put in place in a folder of the test's own.
    /// `SIDESTICK_ADDONS=http://127.0.0.1:8099/addons-1 cargo test -p sidestick-app --features practice practice_server -- --ignored`
    #[test]
    #[ignore = "needs the practice server"]
    fn the_practice_server_every_way_it_can_go() {
        let at = source().expect("SIDESTICK_ADDONS says where").zips;
        let mode = |m: &str| {
            fetch::get(&format!("{at}mode/{m}"), 9999, &Watch::default()).unwrap();
        };
        let dir = std::env::temp_dir().join(format!("sidestick-practice-{}", std::process::id()));
        let addons = dir.join("addons");
        std::fs::create_dir_all(&addons).unwrap();
        let mut store = Store::default();
        store.open(true, &addons);
        let row = |s: &Store| s.view(|_| 0).rows.remove(0);
        assert_eq!(row(&store).state, State::NotInstalled);

        for (m, trouble) in [
            ("not-ours", AddonTrouble::NotOurs),
            ("list-changed", AddonTrouble::NotOurs),
            ("cut", AddonTrouble::CantReach),
            ("refused", AddonTrouble::CantReach),
        ] {
            mode(m);
            store.get("msfs".to_string());
            assert!(wait(&mut store).is_none(), "{m}");
            assert_eq!(row(&store).trouble, Some(trouble), "{m}");
        }
        // Slow, then cancelled: it stops at once and nothing comes of it.
        mode("slow");
        store.get("msfs".to_string());
        std::thread::sleep(Duration::from_millis(1200));
        assert!(
            row(&store)
                .busy
                .unwrap()
                .bar()
                .is_some_and(|b| b > 0.0 && b < 0.5)
        );
        store.switched_on();
        assert!(store.job.is_none() && row(&store).busy.is_none());

        mode("good");
        store.check();
        assert!(wait(&mut store).is_none());
        assert_eq!(store.said, Some(AddonsSaid::Nothing));
        store.get("msfs".to_string());
        let ready = wait(&mut store).unwrap();
        let picked = crate::addon_zip::read_from(
            std::io::Cursor::new(ready.zip),
            String::new(),
            &addons,
            &["msfs"],
        );
        assert!(picked.is(&ready.published));
        crate::addon_zip::put(&picked, &addons, |_| Ok(())).unwrap();
        store.look(&addons);
        assert_eq!(row(&store).state, State::UpToDate);
        assert!(row(&store).log.is_some());
        store.check();
        wait(&mut store);
        assert_eq!(store.said, Some(AddonsSaid::UpToDate));
        // Its program gone (an antivirus): added again.
        std::fs::remove_file(addons.join("msfs").join("msfs-telemetry.exe")).unwrap();
        store.look(&addons);
        assert!(matches!(row(&store).state, State::Broken(_)));
        store.get("msfs".to_string());
        assert!(wait(&mut store).is_some());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod said_tests {
    use super::*;

    fn place(name: &str) -> std::path::PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sidestick-store-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("msfs")).unwrap();
        let text = "format = 11\nsignature = \"msfs\"\nversion = \"1.0\"\ngame = \"Flight\"\nshort = \"MSFS\"\n\
                    reads = \"2020\"\nexe = \"msfs.exe\"\n";
        std::fs::write(dir.join("msfs").join(LIST_FILE), text).unwrap();
        std::fs::write(dir.join("msfs").join("msfs.exe"), "x").unwrap();
        dir
    }

    /// What was said goes once an add-on changed; the window back in front only reads the folder.
    #[test]
    fn what_was_said_goes_once_an_add_on_changed() {
        let addons = place("said");
        let mut store = Store {
            said: Some(AddonsSaid::UpToDate),
            trouble: Some((Some("msfs".to_string()), AddonTrouble::NotOurs)),
            ..Default::default()
        };
        store.look(&addons);
        assert_eq!(
            store.view(|_| 0).rows[0].trouble,
            Some(AddonTrouble::NotOurs)
        );
        assert!(store.said.is_some());
        store.changed(&addons);
        let view = store.view(|_| 0);
        assert_eq!((view.rows[0].trouble, view.said), (None, None));
        std::fs::remove_dir_all(&addons).unwrap();
    }

    /// "All up to date" only when the list names what's in place.
    #[test]
    fn one_the_list_doesnt_name_isnt_said_up_to_date() {
        let addons = place("named");
        let mut store = Store::default();
        store.look(&addons);
        store.list = Some(List::default());
        assert_eq!(store.verdict(), Some(AddonsSaid::Nothing));
        let one = Published {
            signature: "msfs".into(),
            version: "1.0".into(),
            format: 11,
            needs_sidestick: None,
            url: String::new(),
            size: 1,
            sha256: [0; 32],
            changes: String::new(),
        };
        let list = |version: &str| List {
            addons: vec![Published {
                version: version.into(),
                ..one.clone()
            }],
            newer: Vec::new(),
            fresh: Vec::new(),
        };
        store.list = Some(list("1.0"));
        assert_eq!(store.verdict(), Some(AddonsSaid::UpToDate));
        store.list = Some(list("1.1"));
        assert_eq!(store.verdict(), None);
        std::fs::remove_dir_all(&addons).unwrap();
    }
}
