//! The Games dialog, the app's side (DESIGN.md "The Games dialog", sketch `docs/gui/games-dialog.html`): the
//! programs running, the launch being watched, Windows' file picker, and the links made from them: `link`'s
//! ranking and rules (EDGE_CASES P7, P8, P11, P15), as edits of the profiles (Ctrl+Z), Off or On.

use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use sidestick_game_detect::exe::{self, Link};
use sidestick_game_detect::known::Known;
use sidestick_game_detect::windows::library::installed_games;
use sidestick_game_detect::{Game, Program, game_of};
use sidestick_gui::model::{EngineSide, GameLink, GamesView, GeneralizeAsk, RunningProgram};

use crate::edits::History;
use crate::home::Home;
use crate::link::{self, Candidate, Hints};

/// How often the running programs are read again while the dialog is open.
const READ_EVERY: Duration = Duration::from_secs(1);

/// The same exe in another folder (P8), waiting for its answer.
#[derive(Debug)]
struct Asking {
    program: Program,
    /// The pattern of this profile that covers the other folder, and the one that covers both.
    pattern: String,
    with: String,
}

#[derive(Debug)]
struct Watching {
    since: Instant,
    stop: Sender<()>,
    job: JoinHandle<(Vec<Candidate>, usize)>,
}

/// The dialog while it's open.
#[derive(Debug)]
pub struct Open {
    games: Vec<Game>,
    known: Known,
    known_file: PathBuf,
    /// The file didn't read when the dialog opened: never written over this time.
    known_bad: bool,
    candidates: Vec<Candidate>,
    read_at: Instant,
    /// A watched launch's result is shown until a link is made (not replaced by the next read).
    watched: bool,
    ask: Option<Asking>,
    watching: Option<Watching>,
    browsing: Option<JoinHandle<Option<String>>>,
}

impl Open {
    pub fn new() -> Self {
        let known_file = crate::profiles::app_dir().join("known-programs.toml");
        let (known, known_bad) = match link::load_known(&known_file) {
            Ok(k) => (k, false),
            Err(e) => {
                crate::session_log::quiet(&format!("games: known programs left as they are: {e}"));
                (Known::default(), true)
            }
        };
        let mut open = Self {
            games: installed_games(),
            known,
            known_file,
            known_bad,
            candidates: Vec::new(),
            read_at: Instant::now(),
            watched: false,
            ask: None,
            watching: None,
            browsing: None,
        };
        open.read();
        open
    }

    fn hints(&self) -> Hints<'_> {
        Hints {
            games: &self.games,
            known: &self.known,
        }
    }

    fn read(&mut self) {
        self.candidates = link::ranked_windows(&self.hints());
        self.read_at = Instant::now();
    }

    /// Called by the controller's loop: reads the programs again, ends a watch or the file picker. A path picked
    /// in the file picker comes back, to be linked.
    pub fn tick(&mut self) -> Option<Program> {
        if self.watching.as_ref().is_some_and(|w| w.job.is_finished())
            && let Some(w) = self.watching.take()
            && let Ok((found, _started)) = w.job.join()
        {
            self.candidates = found;
            self.watched = true;
        }
        if self.watching.is_none() && !self.watched && self.read_at.elapsed() >= READ_EVERY {
            self.read();
        }
        if self.browsing.as_ref().is_some_and(JoinHandle::is_finished) {
            let path = self.browsing.take().and_then(|j| j.join().ok()).flatten()?;
            return Some(Program {
                pid: 0,
                name: exe::file_name(&path),
                path: Some(path),
                title: String::new(),
                fullscreen: false,
            });
        }
        None
    }

    /// Watch the launch (P15): the programs read until Stop; the one that stayed in front comes first.
    pub fn watch(&mut self, on: bool) {
        if !on {
            if let Some(w) = &self.watching {
                let _ = w.stop.send(());
            }
            return;
        }
        if self.watching.is_some() {
            return;
        }
        let (stop, stopped) = mpsc::channel();
        let job = thread::Builder::new()
            .name("games-watch".into())
            .spawn(move || {
                let games = installed_games();
                let known =
                    link::known_or_empty(&crate::profiles::app_dir().join("known-programs.toml"));
                let hints = Hints {
                    games: &games,
                    known: &known,
                };
                link::watch_until(&hints, &stopped)
            });
        if let Ok(job) = job {
            self.watching = Some(Watching {
                since: Instant::now(),
                stop,
                job,
            });
        }
    }

    /// Windows' file picker, on a thread of its own (it waits for the user).
    pub fn browse(&mut self) {
        if self.browsing.is_none() {
            self.browsing = thread::Builder::new()
                .name("games-browse".into())
                .spawn(pick_exe)
                .ok();
        }
    }

    /// Link a running program (by process id).
    pub fn link_pid(
        &mut self,
        pid: u32,
        home: &mut Home,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let Some(program) = (self.candidates.iter())
            .find(|c| c.program.pid == pid)
            .map(|c| c.program.clone())
        else {
            return Ok(());
        };
        self.link(program, home, history, engine)
    }

    /// Link this program to the selected profile: a new pattern, or the same-exe question (P8); a game linked to
    /// another profile moves (DESIGN.md "The Games dialog", 7).
    pub fn link(
        &mut self,
        program: Program,
        home: &mut Home,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let (here, _) = home.selected_profile().ok_or("no profile selected")?;
        let mut patterns = home.patterns();
        // P11: only the name is known; the pattern matches that exe anywhere (as `link`).
        let path = (program.path.clone()).unwrap_or_else(|| format!("**/{}", program.name));
        let mine = match exe::link(&patterns[here], &path) {
            Link::AlreadyMatches(_) => return Ok(()),
            Link::Generalize { pattern, with } => {
                self.ask = Some(Asking {
                    program,
                    pattern,
                    with,
                });
                return Ok(());
            }
            Link::New(p) => {
                let mut mine = patterns[here].clone();
                mine.push(if program.path.is_some() { p } else { path });
                mine
            }
        };
        patterns[here] = mine;
        self.save(&program, here, patterns, home, history, engine)
    }

    /// The same-exe question answered: every folder (one pattern), only this folder (a pattern of its own), or
    /// cancelled.
    pub fn answer(
        &mut self,
        every_folder: Option<bool>,
        home: &mut Home,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let Some(ask) = self.ask.take() else {
            return Ok(());
        };
        let Some(every_folder) = every_folder else {
            return Ok(());
        };
        let (here, _) = home.selected_profile().ok_or("no profile selected")?;
        let mut patterns = home.patterns();
        let mine = &mut patterns[here];
        if every_folder {
            if let Some(p) = mine.iter_mut().find(|p| **p == ask.pattern) {
                *p = ask.with.clone();
            }
        } else if let Some(path) = &ask.program.path
            && let Link::New(p) = exe::link(&[], path)
        {
            mine.push(p);
        }
        self.save(&ask.program, here, patterns, home, history, engine)
    }

    /// Saves `here`'s new links, the game taken from the profiles that had it, and learns from the pick.
    fn save(
        &mut self,
        program: &Program,
        here: usize,
        mut patterns: Vec<Vec<String>>,
        home: &mut Home,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let path = program.path.as_deref();
        let elsewhere = exe::linked_elsewhere(&patterns, here, path, &program.name);
        let mut changes = vec![(here, patterns[here].clone())];
        for i in elsewhere {
            exe::unlink_program(&mut patterns[i], path, &program.name);
            changes.push((i, std::mem::take(&mut patterns[i])));
        }
        home.set_links(changes, history, engine)?;
        let fallback = home.selected_profile().map(|(_, n)| n).unwrap_or_default();
        let passed_over: Vec<Candidate> = if self.watched {
            self.candidates.clone()
        } else {
            Vec::new()
        };
        link::learn(
            &mut self.known,
            &self.games,
            program,
            &passed_over,
            &fallback,
        );
        if self.known_bad {
            crate::session_log::quiet("games: known programs not saved: the file didn't read");
        } else if let Err(e) = crate::safe_write::write(&self.known_file, self.known.write()) {
            crate::session_log::quiet(&format!("games: known programs not saved: {e}"));
        }
        // Back to what runs now.
        self.watched = false;
        self.read();
        Ok(())
    }

    /// ✕ on a link of the selected profile.
    pub fn unlink(
        &mut self,
        index: usize,
        home: &mut Home,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let (here, _) = home.selected_profile().ok_or("no profile selected")?;
        let mut mine = home.patterns().swap_remove(here);
        if index < mine.len() {
            mine.remove(index);
            home.set_links(vec![(here, mine)], history, engine)?;
        }
        Ok(())
    }

    /// The dialog as the GUI shows it, for the selected profile.
    pub fn view(&self, home: &Home) -> Option<GamesView> {
        let (here, name) = home.selected_profile()?;
        let patterns = home.patterns();
        let names: Vec<String> = home.profile_names();
        let hints = self.hints();
        let links = (patterns[here].iter())
            .map(|p| {
                let found = home.found(p);
                let first = found.and_then(|f| f.first().cloned());
                let game = first.as_deref().and_then(|path| {
                    game_of(&self.games, path)
                        .map(|g| g.name.clone())
                        .or_else(|| self.known.game(path).map(str::to_string))
                });
                let builds = found.map_or_else(Vec::new, |paths| crate::home::builds_of(p, paths));
                GameLink {
                    name: game.unwrap_or_else(|| exe::exe_name(p).to_string()),
                    pattern: p.clone(),
                    found: builds,
                    not_found: found.is_some_and(<[String]>::is_empty),
                    running: (self.candidates.iter())
                        .any(|c| exe::takes(p, c.program.path.as_deref(), &c.program.name)),
                }
            })
            .collect();
        let running = (self.candidates.iter().enumerate())
            .map(|(n, c)| {
                let p = &c.program;
                let path = p.path.as_deref();
                let linked_here = (patterns[here].iter()).any(|pat| exe::takes(pat, path, &p.name));
                let tool = hints.never_game(&p.name);
                let game = path
                    .and_then(|path| game_of(&self.games, path))
                    .map(|g| format!("{}: {}", g.launcher, g.name))
                    .or_else(|| hints.picked_before(p).map(str::to_string));
                RunningProgram {
                    pid: p.pid,
                    exe: p.name.clone(),
                    folder: path
                        .and_then(|path| path.rsplit_once(['\\', '/']).map(|(d, _)| d.to_string())),
                    title: p.title.trim().to_string(),
                    game,
                    likely: n == 0 && !tool && !linked_here,
                    tool,
                    linked_here,
                    linked_elsewhere: exe::linked_elsewhere(&patterns, here, path, &p.name)
                        .into_iter()
                        .filter_map(|i| names.get(i).cloned())
                        .collect(),
                }
            })
            .collect();
        Some(GamesView {
            profile: name,
            links,
            running,
            ask: self.ask.as_ref().map(|a| GeneralizeAsk {
                exe: a.program.name.clone(),
                with: a.with.clone(),
            }),
            watching: self.watching.as_ref().map(|w| w.since.elapsed().as_secs()),
            browsing: self.browsing.is_some(),
        })
    }

    /// Closing stops a watch still running.
    pub fn close(self) {
        if let Some(w) = &self.watching {
            let _ = w.stop.send(());
        }
    }
}

/// Windows' file picker for an exe; the path picked, if any. Its owner is the window in front (ours, just clicked),
/// so it opens over it.
fn pick_exe() -> Option<String> {
    use windows_sys::Win32::UI::Controls::Dialogs::{
        GetOpenFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST, OPENFILENAMEW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    // The picker uses COM: this thread is its own apartment.
    // SAFETY: called once on this new thread, before any COM use.
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(
            std::ptr::null(),
            windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
        )
    };
    let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
    // "Programs\0*.exe\0\0".
    let mut filter = wide("Programs (*.exe)");
    filter.push(0);
    filter.extend(wide("*.exe"));
    filter.extend([0, 0]);
    let mut file = vec![0u16; 4096];
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.hwndOwner = unsafe { GetForegroundWindow() };
    ofn.lpstrFilter = filter.as_ptr();
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
    // SAFETY: every pointer in `ofn` points to a buffer alive until the call returns.
    if unsafe { GetOpenFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
    Some(String::from_utf16_lossy(&file[..len]))
}
