//! SideStick's own update in the controller (DESIGN.md "Settings", Updates): asks which version is out, downloads it and hands it to
//! [`crate::app_update`], on a thread of its own, one thing at a time. Nobody waits for it: cancelled, its answer is thrown away
//! and what it unpacked goes.
//!
//! Nothing here goes online by itself but the check at start, once the user ticked it.

use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use sidestick_core::app_update::{Trouble, Update};
use sidestick_core::build;
use sidestick_core::game::addon_list::{MAX_FILE, Refused, Source};
use sidestick_gui::model::{Download, NewApp, UpdateTrouble, UpdateView};

use crate::app_update::Ready;
use crate::fetch::{self, Failed, Watch};

/// Where this build's newer versions are published. None: it asks nobody (a development build too).
#[cfg(not(feature = "practice"))]
fn source() -> Option<Source<'static>> {
    sidestick_core::app_update::PUBLISHED.filter(|_| build::updates_itself())
}

/// A test build: the signed file's address in `SIDESTICK_UPDATE`, its zip in the same folder.
#[cfg(feature = "practice")]
fn source() -> Option<Source<'static>> {
    static AT: std::sync::OnceLock<Option<(String, String)>> = std::sync::OnceLock::new();
    crate::addon_store::practice("SIDESTICK_UPDATE", &AT)
}

/// Who asked for a check: what's said of its answer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum For {
    /// "Check for updates".
    Settings,
    /// The check at start: only good news is said, a failure is in the log.
    Start,
    /// "Get SideStick…": the window, or our page when there's nothing newer.
    GetApp,
}

type Why = (UpdateTrouble, String);

enum Answer {
    Checked(Result<Option<(Update, bool)>, Why>),
    Got(Result<Ready, Why>),
}

struct Job {
    asked: Option<For>,
    /// None: a check.
    download: Option<Arc<Download>>,
    watch: Arc<Watch>,
    answer: Receiver<Answer>,
}

/// What the controller does next.
#[derive(Debug)]
pub enum Next {
    Nothing,
    /// What's shown changed.
    Show,
    /// The new version is ready: SideStick closes and it takes over.
    Go(Ready),
    /// Nothing newer for "Get SideStick…": our page.
    Page,
}

#[derive(Default)]
pub struct Updates {
    out: Option<(Update, Arc<NewApp>)>,
    job: Option<Job>,
    up_to_date: bool,
    check_trouble: Option<UpdateTrouble>,
    trouble: Option<UpdateTrouble>,
    at_start: bool,
    skip: Option<String>,
    opened: u32,
}

impl Updates {
    /// As saved in `settings.toml`.
    pub fn new(at_start: bool, skip: Option<String>) -> Self {
        Self {
            at_start,
            skip,
            ..Self::default()
        }
    }

    /// The window is up: the check at start, if the user wants one.
    pub fn started(&mut self) -> bool {
        if self.at_start {
            self.check(For::Start);
        }
        self.at_start
    }

    pub fn set_at_start(&mut self, on: bool) {
        self.at_start = on;
    }

    pub fn skip(&mut self, version: String) {
        self.skip = Some(version);
    }

    /// Settings opened: what a check said before may no longer be true. A version that's out still is.
    pub fn settings_opened(&mut self) {
        (self.up_to_date, self.check_trouble) = (false, None);
    }

    /// "Get SideStick…".
    pub fn get_app(&mut self) -> Next {
        if self.out.is_some() {
            self.opened += 1;
            return Next::Show;
        }
        if source().is_none() {
            return Next::Page;
        }
        match &mut self.job {
            // One already asks: its answer is for this click too.
            Some(job) => job.asked = Some(For::GetApp),
            None => self.check(For::GetApp),
        }
        Next::Show
    }

    pub fn check(&mut self, asked: For) {
        let Some(source) = source().filter(|_| self.job.is_none()) else {
            return;
        };
        (self.up_to_date, self.check_trouble) = (false, None);
        self.start(Some(asked), None, move |watch| {
            Answer::Checked(look(&source, &watch))
        });
    }

    /// The window's "Update", while Off.
    pub fn go(&mut self) {
        let Some((update, _)) = self.out.clone().filter(|_| self.job.is_none()) else {
            return;
        };
        self.trouble = None;
        let bar = Arc::new(Download::default());
        let shown = bar.clone();
        self.start(None, Some(bar), move |watch| {
            Answer::Got(get(&update, &watch, &shown))
        });
    }

    fn start(
        &mut self,
        asked: Option<For>,
        download: Option<Arc<Download>>,
        what: impl FnOnce(Arc<Watch>) -> Answer + Send + 'static,
    ) {
        let (send, answer) = channel();
        let watch = Arc::new(Watch::default());
        let seen = watch.clone();
        let started = std::thread::Builder::new()
            .name("update".to_string())
            .spawn(move || {
                // Nobody listening any more: cancelled, and an update ready to go is cleared as it's dropped.
                let _ = send.send(what(seen));
            });
        match started {
            Ok(_) => {
                self.job = Some(Job {
                    asked,
                    download,
                    watch,
                    answer,
                })
            }
            Err(e) => crate::session_log::note(&format!("update: no thread: {e}")),
        }
    }

    /// The window's Cancel, or switched on: a download stops, a check goes on.
    pub fn cancel(&mut self) {
        if let Some(job) = self.job.take_if(|j| j.download.is_some()) {
            job.watch.cancel.store(true, Ordering::Relaxed);
        }
    }

    /// The new version couldn't be started: said in its window.
    pub fn failed(&mut self, why: Trouble) {
        crate::session_log::note(&format!("update: {why:?}"));
        self.trouble = Some(UpdateTrouble::Swap(why));
    }

    /// Looked at in the controller's loop.
    pub fn poll(&mut self) -> Next {
        let Some(job) = &self.job else {
            return Next::Nothing;
        };
        let answer = match job.answer.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return Next::Nothing,
            // Its thread crashed (the crash file says it).
            Err(TryRecvError::Disconnected) => {
                let why = (UpdateTrouble::CantReach, "its thread stopped".to_string());
                match job.download {
                    Some(_) => Answer::Got(Err(why)),
                    None => Answer::Checked(Err(why)),
                }
            }
        };
        let asked = self.job.take().and_then(|j| j.asked);
        self.answered(asked, answer)
    }

    fn answered(&mut self, asked: Option<For>, answer: Answer) -> Next {
        let log = |why: &str| crate::session_log::note(&format!("update: {why}"));
        match answer {
            Answer::Got(Ok(ready)) => return Next::Go(ready),
            Answer::Got(Err((trouble, why))) => {
                log(&why);
                self.trouble = Some(trouble);
            }
            Answer::Checked(Ok(Some((update, writable)))) => {
                log(&format!("{} is out", update.version));
                let tester = build::TESTER.is_some_and(|t| !t.is_empty());
                let (news, older) = update.whats_new(build::VERSION, tester);
                let shown = Arc::new(NewApp {
                    version: update.version.clone(),
                    have: build::version(),
                    news: news.into(),
                    older,
                    writable,
                });
                self.trouble = None;
                self.out = Some((update, shown));
                if asked == Some(For::GetApp) {
                    self.opened += 1;
                }
            }
            Answer::Checked(Ok(None)) => {
                (self.out, self.up_to_date) = (None, true);
                if asked == Some(For::GetApp) {
                    return Next::Page;
                }
            }
            Answer::Checked(Err((trouble, why))) => {
                log(&why);
                match asked {
                    Some(For::GetApp) => return Next::Page,
                    Some(For::Start) => {}
                    _ => self.check_trouble = Some(trouble),
                }
            }
        }
        Next::Show
    }

    pub fn view(&self) -> UpdateView {
        let out = self.out.as_ref().map(|(_, shown)| shown.clone());
        UpdateView {
            online: source().is_some(),
            dev_build: sidestick_core::app_update::PUBLISHED.is_some()
                && !build::updates_itself()
                && !cfg!(feature = "practice"),
            at_start: self.at_start,
            checking: self.job.as_ref().is_some_and(|j| j.download.is_none()),
            up_to_date: self.up_to_date,
            check_trouble: self.check_trouble.clone(),
            skipped: (out.as_ref()).is_some_and(|n| self.skip.as_ref() == Some(&n.version)),
            out,
            busy: self.job.as_ref().and_then(|j| j.download.clone()),
            trouble: self.trouble.clone(),
            opened: self.opened,
        }
    }
}

/// On the thread: the signed file asked for afresh and checked. The version it names when it's newer, and whether SideStick can
/// write in its own folder.
fn look(source: &Source, watch: &Watch) -> Result<Option<(Update, bool)>, Why> {
    let file = match fetch::get(source.list, MAX_FILE as u64, watch) {
        Ok(file) => file,
        Err(Failed::TooBig) => return Err((UpdateTrouble::NotOurs, "the file is too big".into())),
        Err(e) => return Err((UpdateTrouble::CantReach, format!("the file: {e:?}"))),
    };
    let update = Update::open(&file, source).map_err(|e| match e {
        Refused::NewerFormat => (UpdateTrouble::NewerShape, "the file is newer".to_string()),
        e => (UpdateTrouble::NotOurs, format!("the file: {e:?}")),
    })?;
    let tester = build::TESTER.is_some_and(|t| !t.is_empty());
    if !update.is_newer_than(build::VERSION, tester) {
        return Ok(None);
    }
    let writable = std::env::current_exe().is_ok_and(|exe| crate::app_update::can_write(&exe));
    Ok(Some((update, writable)))
}

/// On the thread: the zip downloaded, checked against the signed file, then all that comes before SideStick closes.
fn get(update: &Update, watch: &Watch, bar: &Download) -> Result<Ready, Why> {
    bar.starts(update.size);
    // The signed size is the most read; its bytes then decide.
    let zip = match fetch::get_showing(&update.url, update.size, watch, |n| bar.reads(n)) {
        Ok(zip) if (zip.len() as u64) < update.size => {
            let why = format!("the zip is cut at {} of {}", zip.len(), update.size);
            return Err((UpdateTrouble::CantReach, why));
        }
        Ok(zip) => zip,
        Err(Failed::TooBig) => return Err((UpdateTrouble::NotOurs, "the zip is too big".into())),
        Err(e) => return Err((UpdateTrouble::CantReach, format!("the zip: {e:?}"))),
    };
    (update.check_zip(&zip)).map_err(|e| (UpdateTrouble::NotOurs, format!("the zip: {e:?}")))?;
    let swap = |why: Trouble| {
        let said = format!("{why:?}");
        (UpdateTrouble::Swap(why), said)
    };
    let exe = std::env::current_exe().map_err(|e| {
        swap(Trouble::CantWrite {
            file: "SideStick.exe".into(),
            error: e.to_string(),
        })
    })?;
    crate::app_update::prepare(&zip, &exe).map_err(swap)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn update() -> Update {
        Update {
            version: "99.0".into(),
            url: "https://example.org/a.zip".into(),
            size: 1,
            sha256: [0; 32],
            changes: "## SideStick 99.0 (2030-01-01)\n- New.\n".into(),
        }
    }

    fn found(asked: For) -> (Updates, Next) {
        let mut u = Updates::default();
        let next = u.answered(Some(asked), Answer::Checked(Ok(Some((update(), true)))));
        (u, next)
    }

    #[test]
    fn a_newer_version_shows_and_a_skipped_one_stays_quiet() {
        let (mut u, next) = found(For::Start);
        assert!(matches!(next, Next::Show));
        let v = u.view();
        assert_eq!(v.out.as_ref().unwrap().version, "99.0");
        assert!(!v.skipped && v.opened == 0, "a pill, no window by itself");
        u.skip("99.0".into());
        assert!(u.view().skipped);
        u.skip("98.0".into());
        assert!(!u.view().skipped, "only the version skipped");
    }

    /// The whole way on the practice server (`tools/addons-practice.py`, running) with a signed file and its zip: every way it
    /// can go, up to a new version ready to take over. An APPDATA of its own: the setup in it is backed up.
    /// `SIDESTICK_UPDATE=http://127.0.0.1:8099/sidestick-1 cargo test -p sidestick-app --features practice server_updates -- --ignored`
    #[cfg(feature = "practice")]
    #[test]
    #[ignore = "needs the practice server"]
    fn the_practice_server_updates_sidestick() {
        use std::time::{Duration, Instant};
        let at = source().expect("SIDESTICK_UPDATE says where").zips;
        let mode = |m: &str| {
            fetch::get(&format!("{at}mode/{m}"), 9999, &Watch::default()).unwrap();
        };
        let wait = |u: &mut Updates| {
            let from = Instant::now();
            loop {
                assert!(from.elapsed() < Duration::from_secs(60));
                match u.poll() {
                    Next::Nothing => std::thread::sleep(Duration::from_millis(10)),
                    next => return next,
                }
            }
        };
        let folder = std::env::current_exe().unwrap();
        let folder = folder.with_file_name(sidestick_core::app_update::FOLDER);
        let mut u = Updates::default();
        for (m, why) in [
            ("list-changed", UpdateTrouble::NotOurs),
            ("refused", UpdateTrouble::CantReach),
        ] {
            mode(m);
            u.check(For::Settings);
            wait(&mut u);
            assert_eq!(u.view().check_trouble, Some(why), "{m}");
            assert!(u.view().out.is_none());
        }
        mode("good");
        u.check(For::Settings);
        wait(&mut u);
        assert!(u.view().out.unwrap().writable);
        for (m, why) in [
            ("not-ours", UpdateTrouble::NotOurs),
            ("cut", UpdateTrouble::CantReach),
        ] {
            mode(m);
            u.go();
            wait(&mut u);
            assert_eq!(u.view().trouble, Some(why), "{m}");
            assert!(!folder.exists());
        }
        // Slow, then cancelled: it stops at once and nothing comes of it.
        mode("slow");
        u.go();
        std::thread::sleep(Duration::from_millis(1200));
        let part = u.view().busy.unwrap().bar();
        assert!(part.is_some_and(|b| b > 0.0 && b < 0.5), "{part:?}");
        u.cancel();
        assert!(u.view().busy.is_none() && matches!(u.poll(), Next::Nothing));
        mode("good");
        u.go();
        let Next::Go(ready) = wait(&mut u) else {
            panic!("{:?}", u.view());
        };
        assert!(folder.join("new").join("SideStick.exe").is_file());
        // Given up: nothing stays.
        drop(ready);
        assert!(!folder.exists());
    }

    #[test]
    fn a_failure_is_said_to_who_asked() {
        let fail = || Answer::Checked(Err((UpdateTrouble::CantReach, "no".into())));
        let mut u = Updates::default();
        u.answered(Some(For::Start), fail());
        assert_eq!(u.view().check_trouble, None, "at start: in the log only");
        u.answered(Some(For::Settings), fail());
        assert_eq!(u.view().check_trouble, Some(UpdateTrouble::CantReach));
        u.settings_opened();
        assert_eq!(u.view().check_trouble, None);
        // "Get SideStick…" always leads somewhere.
        assert!(matches!(u.answered(Some(For::GetApp), fail()), Next::Page));
        let none = Answer::Checked(Ok(None));
        assert!(matches!(u.answered(Some(For::GetApp), none), Next::Page));
        let (u, _) = found(For::GetApp);
        assert_eq!(u.view().opened, 1);
    }
}
