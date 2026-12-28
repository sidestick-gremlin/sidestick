//! `link`: links a profile to a game (EDGE_CASES P7, P8, P15).
//!
//! Two ways to find the game:
//! - the list: the programs running with a window, ranked with no knowledge of the game: fullscreen first,
//!   then started by a known launcher, then front to back; launchers, overlays and terminals last;
//! - `--watch`: the launch is recorded (what starts, who started whom, what comes to the front, how long), and
//!   the program that stayed in front comes first. Stubs that started the real game and exited, and the
//!   launchers, drop out on their own.
//!
//! Read-only (good citizen rule): process snapshots and the foreground event hook, as `trace`.

use std::collections::{HashMap, HashSet};
use std::io::{self, BufRead, Write};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use sidestick_core::config::write_profile;
use sidestick_game_detect::exe::{self, Link};

use crate::profiles::{self, Loaded};
use sidestick_game_detect::Program;
use sidestick_game_detect::known::Known;
use sidestick_game_detect::windows::library::installed_games;
use sidestick_game_detect::windows::process::{Proc, process_info, snapshot};
use sidestick_game_detect::windows::{Watcher, visible_programs};
use sidestick_game_detect::{Game, game_of};

/// Programs that have a window but are never the game itself: launchers, overlays, the desktop, terminals,
/// browsers (device makers' tools: the brand entry's `NotAGame`, [`not_a_game`]). They go to the end of the list (lowercase exe names).
const NOT_GAMES: &[&str] = &[
    "explorer.exe",
    "windowsterminal.exe",
    "conhost.exe",
    "openconsole.exe",
    "powershell.exe",
    "pwsh.exe",
    "cmd.exe",
    "applicationframehost.exe",
    "systemsettings.exe",
    "textinputhost.exe",
    "shellexperiencehost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "taskmgr.exe",
    "gameinputsvc.exe",
    "dwm.exe",
    "steam.exe",
    "steamwebhelper.exe",
    "epicgameslauncher.exe",
    "epicwebhelper.exe",
    "galaxyclient.exe",
    "galaxyclient helper.exe",
    "battle.net.exe",
    "eadesktop.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "rsi launcher.exe",
    "discord.exe",
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "vivaldi.exe",
    "arc.exe",
    "librewolf.exe",
    "waterfox.exe",
    "thunderbird.exe",
    "slack.exe",
    "ms-teams.exe",
    "spotify.exe",
    "obs64.exe",
    "code.exe",
    "claude.exe",
    "joystick gremlin.exe",
    "gremlin-rs.exe",
    "sidestick.exe",
];

/// Launchers: a program they started is likely a game.
const LAUNCHERS: &[&str] = &[
    "steam.exe",
    "epicgameslauncher.exe",
    "galaxyclient.exe",
    "battle.net.exe",
    "eadesktop.exe",
    "ubisoftconnect.exe",
    "upc.exe",
    "rsi launcher.exe",
];

fn lower(name: &str) -> String {
    name.to_lowercase()
}

fn not_a_game(name: &str) -> bool {
    NOT_GAMES.contains(&lower(name).as_str())
        || sidestick_core::brand::whose(name, sidestick_core::brand::Role::NotAGame).is_some()
}

/// A program offered as the game, with what speaks for it.
#[derive(Debug, Clone)]
pub struct Candidate {
    pub program: Program,
    pub note: String,
}

/// The launcher among this process's ancestors (up to 4 levels), if any.
fn launcher_of(
    pid: u32,
    procs: &HashMap<u32, Proc>,
    extra: &HashMap<u32, (String, u32)>,
) -> Option<String> {
    let mut current = pid;
    for _ in 0..4 {
        let parent = procs
            .get(&current)
            .map(|p| p.parent)
            .or_else(|| extra.get(&current).map(|e| e.1))?;
        let name = procs
            .get(&parent)
            .map(|p| p.name.clone())
            .or_else(|| extra.get(&parent).map(|e| e.0.clone()))?;
        if LAUNCHERS.contains(&lower(&name).as_str()) {
            return Some(name);
        }
        current = parent;
    }
    None
}

/// This process and the ones above it (the terminal it runs in): never the game.
fn my_family(procs: &HashMap<u32, Proc>) -> HashSet<u32> {
    let mut family = HashSet::new();
    let mut current = std::process::id();
    while family.insert(current) {
        match procs.get(&current) {
            Some(p) if p.parent != 0 => current = p.parent,
            _ => break,
        }
    }
    family
}

/// What helps tell games from the rest: the launchers' libraries, and what this PC learned before.
pub struct Hints<'a> {
    pub games: &'a [Game],
    pub known: &'a Known,
}

impl Hints<'_> {
    /// Never offered first: the built-in list, and helpers this PC learned about.
    pub fn never_game(&self, name: &str) -> bool {
        not_a_game(name) || self.known.is_helper(name)
    }

    /// Picked as a game before, on this PC.
    pub fn picked_before(&self, program: &Program) -> Option<&str> {
        program.path.as_deref().and_then(|p| self.known.game(p))
    }
}

/// The list: programs with a window, most likely game first.
pub fn ranked_windows(hints: &Hints) -> Vec<Candidate> {
    let games = hints.games;
    let procs = snapshot();
    let family = my_family(&procs);
    let mut list: Vec<(usize, Candidate, bool)> = Vec::new();
    for (order, program) in visible_programs().into_iter().enumerate() {
        if family.contains(&program.pid) {
            continue;
        }
        let launcher = launcher_of(program.pid, &procs, &HashMap::new());
        let mut notes = Vec::new();
        if program.fullscreen {
            notes.push("fullscreen".to_string());
        }
        let known = program
            .path
            .as_deref()
            .is_some_and(|p| game_of(games, p).is_some());
        if let Some(l) = &launcher {
            notes.push(format!("started by {l}"));
        }
        let likely = program.fullscreen || known;
        list.push((
            order,
            Candidate {
                note: notes.join(", "),
                program,
            },
            likely,
        ));
    }
    // Games first: picked before, then fullscreen or known to a launcher's library, then started by a launcher,
    // then front to back.
    list.sort_by_key(|(order, c, likely)| {
        (
            hints.never_game(&c.program.name),
            hints.picked_before(&c.program).is_none(),
            !*likely,
            !c.note.contains("started by"),
            *order,
        )
    });
    list.into_iter().map(|(_, c, _)| c).collect()
}

/// What `--watch` saw of one process.
struct Seen {
    program: Option<Program>,
    name: String,
    parent: u32,
    in_front: Duration,
    alive: bool,
    started_while_watching: bool,
}

/// `link --watch`: records until Enter.
fn watch(hints: &Hints) -> Result<Vec<Candidate>, String> {
    println!(
        "Watching. Start the game now, the way you usually do (its launcher and all). Once you're playing,\n\
         come back here and press Enter."
    );
    let (done_tx, done_rx) = mpsc::channel();
    thread::spawn(move || {
        let mut line = String::new();
        let _ = io::stdin().lock().read_line(&mut line);
        let _ = done_tx.send(());
    });
    let (found, started) = watch_until(hints, &done_rx);
    println!("{started} programs started while watching.");
    Ok(found)
}

/// Records a launch until `stop` says so (or its sender goes): the programs that were in front, longest first,
/// and how many programs started meanwhile. Whatever is in front when it starts (our window, the terminal) doesn't
/// count.
pub fn watch_until(hints: &Hints, stop: &mpsc::Receiver<()>) -> (Vec<Candidate>, usize) {
    let start_procs = snapshot();
    let family = my_family(&start_procs);
    let mut seen: HashMap<u32, Seen> = HashMap::new();
    let mut known: HashSet<u32> = start_procs.keys().copied().collect();
    let watcher = Watcher::start();
    let _ = watcher.changes.try_iter().count();

    let mut front: Option<(u32, Instant)> = None;
    let mut last_snapshot = Instant::now();
    let mut started = 0;
    loop {
        let finished = !matches!(stop.try_recv(), Err(mpsc::TryRecvError::Empty));
        for program in watcher.changes.try_iter() {
            if let Some((pid, since)) = front.take()
                && let Some(s) = seen.get_mut(&pid)
            {
                s.in_front += since.elapsed();
            }
            // Nothing in front (lock screen, UAC prompt): no one's time counts.
            let Some(program) = program else {
                continue;
            };
            let pid = program.pid;
            let entry = seen.entry(pid).or_insert_with(|| Seen {
                program: None,
                name: program.name.clone(),
                parent: start_procs.get(&pid).map_or(0, |p| p.parent),
                in_front: Duration::ZERO,
                alive: true,
                started_while_watching: !start_procs.contains_key(&pid),
            });
            entry.program = Some(program);
            front = Some((pid, Instant::now()));
        }
        if last_snapshot.elapsed() >= Duration::from_millis(200) || finished {
            last_snapshot = Instant::now();
            let now = snapshot();
            for (&pid, p) in &now {
                if known.insert(pid) {
                    started += 1;
                    seen.entry(pid).or_insert_with(|| Seen {
                        program: None,
                        name: p.name.clone(),
                        parent: p.parent,
                        in_front: Duration::ZERO,
                        alive: true,
                        started_while_watching: true,
                    });
                }
            }
            for (pid, s) in seen.iter_mut() {
                if !now.contains_key(pid) {
                    s.alive = false;
                } else if s.parent == 0 {
                    s.parent = now[pid].parent;
                }
            }
        }
        if finished {
            break;
        }
        thread::sleep(Duration::from_millis(20));
    }
    // Whatever was in front when Enter came is the terminal: its time doesn't count.
    let procs = snapshot();
    let extra: HashMap<u32, (String, u32)> = seen
        .iter()
        .map(|(&pid, s)| (pid, (s.name.clone(), s.parent)))
        .collect();
    let mut list: Vec<(Duration, Candidate)> = seen
        .iter()
        .filter(|(pid, s)| {
            s.alive
                && s.in_front > Duration::ZERO
                && !family.contains(pid)
                && !hints.never_game(&s.name)
        })
        .map(|(&pid, s)| {
            let program = s.program.clone().unwrap_or_else(|| Program {
                pid,
                path: process_info(pid).path,
                name: s.name.clone(),
                title: String::new(),
                fullscreen: false,
            });
            let mut notes = vec![format!("in front {}", duration(s.in_front))];
            let parent = extra
                .get(&s.parent)
                .map(|e| e.0.clone())
                .or_else(|| procs.get(&s.parent).map(|p| p.name.clone()));
            if let Some(l) = launcher_of(pid, &procs, &extra) {
                notes.push(format!("started by {l}"));
            } else if let Some(parent) = parent
                && s.started_while_watching
            {
                notes.push(format!("started by {parent}"));
            }
            if !s.started_while_watching {
                notes.push("was already running".into());
            }
            (
                s.in_front,
                Candidate {
                    program,
                    note: notes.join(", "),
                },
            )
        })
        .collect();
    // Picked before first, then the longest in front.
    list.sort_by_key(|(front, c)| {
        (
            hints.picked_before(&c.program).is_none(),
            std::cmp::Reverse(*front),
        )
    });
    (list.into_iter().map(|(_, c)| c).collect(), started)
}

fn duration(d: Duration) -> String {
    let s = d.as_secs();
    if s >= 60 {
        format!("{} min {} s", s / 60, s % 60)
    } else {
        format!("{:.1} s", d.as_secs_f64())
    }
}

/// `pick`: the number to choose without asking (for scripts); None: ask. `watch`: record a launch first.
pub fn link(profile: &str, pick: Option<usize>, watch_launch: bool) -> Result<(), String> {
    let mut loaded = profiles::find(profile)?;
    let name = loaded.profile.name.clone();
    // Real game names, from the launchers' libraries, and what this PC learned before (P15).
    let games = installed_games();
    let known_file = profiles::app_dir().join("known-programs.toml");
    // A file that doesn't read: said, used as empty and never written over.
    let (mut known, known_bad) = match load_known(&known_file) {
        Ok(k) => (k, false),
        Err(e) => {
            println!("(What this PC learned can't be read, so it's left as it is: {e})");
            (Known::default(), true)
        }
    };
    let hints = Hints {
        games: &games,
        known: &known,
    };
    let candidates = if watch_launch {
        println!("Linking \"{name}\".");
        let found = watch(&hints)?;
        if found.is_empty() {
            return Err(
                "nothing came to the front while watching: was the game started, and in front for a moment?"
                    .into(),
            );
        }
        println!("Programs that were in front, longest first:");
        found
    } else {
        let found = ranked_windows(&hints);
        if found.is_empty() {
            return Err("no program with a window is running: start the game first".into());
        }
        println!(
            "Linking \"{name}\". Start the game first if it isn't running (or use --watch to record its \
             launch). Programs with a window:"
        );
        found
    };

    for (n, c) in (1..).zip(&candidates) {
        let p = &c.program;
        let folder = p
            .path
            .as_deref()
            .and_then(|path| {
                path.rsplit_once(['\\', '/'])
                    .map(|(dir, _)| dir.to_string())
            })
            .unwrap_or_else(|| "(path hidden: running as admin?)".into());
        let linked = loaded.profile.executables.iter().any(|pat| match &p.path {
            Some(path) => exe::matches(pat, path),
            None => exe::matches_name(pat, &p.name),
        });
        let mut notes = Vec::new();
        if let Some(before) = hints.picked_before(p) {
            notes.push(format!("picked before: \"{before}\""));
        }
        if let Some(g) = p.path.as_deref().and_then(|path| game_of(&games, path)) {
            notes.push(format!("{}: \"{}\"", g.launcher, g.name));
        }
        if !c.note.is_empty() {
            notes.push(c.note.clone());
        }
        if linked {
            notes.push("already linked".into());
        } else if n == 1 && !hints.never_game(&p.name) {
            notes.push("← most likely".into());
        }
        let title = if p.title.is_empty() {
            String::new()
        } else {
            format!("  \"{}\"", p.title)
        };
        let notes = if notes.is_empty() {
            String::new()
        } else {
            format!("   ({})", notes.join(", "))
        };
        println!("{n:>3}. {:<28} {folder}{title}{notes}", p.name);
    }

    // Enter picks the first one only when it looks like a game; with nothing typed at all (input closed),
    // nothing is picked.
    let first_is_likely = candidates
        .first()
        .is_some_and(|c| !hints.never_game(&c.program.name));
    let choice = match pick {
        Some(n) => n,
        None => {
            let question = if first_is_likely {
                "Which one is the game? Number (Enter = 1), or c to cancel: "
            } else {
                "Which one is the game? Number, or Enter to cancel: "
            };
            match ask(question)? {
                None => 0,
                Some(answer) => match answer.trim() {
                    "" if first_is_likely => 1,
                    a => a.parse::<usize>().unwrap_or(0),
                },
            }
        }
    };
    let Some(candidate) = choice.checked_sub(1).and_then(|i| candidates.get(i)) else {
        println!("Nothing changed.");
        return Ok(());
    };
    apply(&mut loaded, &candidate.program, pick.is_some())?;

    let passed_over: &[Candidate] = if watch_launch { &candidates } else { &[] };
    learn(&mut known, &games, &candidate.program, passed_over, &name);
    if known_bad {
        println!(
            "(Not remembered for next time: fix or delete {} first.)",
            known_file.display()
        );
    } else if let Err(e) = crate::safe_write::write(&known_file, known.write()) {
        println!("(Couldn't remember this for next time: {e})");
    }
    Ok(())
}

/// Learns from a choice (P15): the pick is a game (its name from a launcher's library, else its window's title,
/// else `fallback`); in a recorded launch, the others that were in front were passed over: helpers, most likely.
pub fn learn(
    known: &mut Known,
    games: &[Game],
    picked: &Program,
    passed_over: &[Candidate],
    fallback: &str,
) {
    if let Some(path) = &picked.path {
        let game_name = game_of(games, path)
            .map(|g| g.name.clone())
            .or_else(|| Some(picked.title.trim().to_string()).filter(|t| !t.is_empty()))
            .unwrap_or_else(|| fallback.to_string());
        known.picked(path, &picked.name, &game_name);
    }
    for other in passed_over.iter().filter(|c| c.program.pid != picked.pid) {
        known.passed_over(other.program.path.as_deref(), &other.program.name);
    }
}

/// What this PC learned (P15): nothing yet when the file doesn't exist. A file that doesn't read is an error, and
/// the callers then never write it this session (a hand edit's typo would wipe every learned game).
pub fn load_known(file: &std::path::Path) -> Result<Known, String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Known::parse(&text).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Known::default()),
        Err(e) => Err(format!("can't read {}: {e}", file.display())),
    }
}

/// [`load_known`] for a look only (the game hints): a file that doesn't read gives nothing learned.
pub fn known_or_empty(file: &std::path::Path) -> Known {
    load_known(file).unwrap_or_default()
}

/// Links the chosen program to the profile, and saves it.
fn apply(loaded: &mut Loaded, program: &Program, no_questions: bool) -> Result<(), String> {
    let name = loaded.profile.name.clone();
    let path = match &program.path {
        Some(p) => p.clone(),
        None => {
            // P11: only the name is known; the pattern matches that exe anywhere.
            println!(
                "Warning: {}'s path can't be read (it may run as admin): linking by exe name only.",
                program.name
            );
            format!("**/{}", program.name)
        }
    };
    let patterns = &mut loaded.profile.executables;
    match exe::link(patterns, &path) {
        Link::AlreadyMatches(p) => {
            println!(
                "Already linked: `{p}` matches {}. Nothing changed.",
                program.name
            );
            return Ok(());
        }
        Link::Generalize { pattern, with } => {
            println!(
                "\"{name}\" is already linked to the same exe in another folder:\n   `{pattern}`\n\
                 One pattern can match both:\n   `{with}`"
            );
            let answer = if no_questions {
                String::new()
            } else {
                // No one to answer (input closed): cancel rather than change the profile.
                ask("[G]eneralize (default), [a]dd this path separately, [c]ancel: ")?
                    .unwrap_or_else(|| "c".into())
            };
            match answer.trim().to_lowercase().as_str() {
                "" | "g" => {
                    if let Some(p) = patterns.iter_mut().find(|p| **p == pattern) {
                        *p = with.clone();
                    }
                    println!("Pattern now: `{with}`");
                }
                "a" => {
                    if let Link::New(p) = exe::link(&[], &path) {
                        println!("Added: `{p}`");
                        patterns.push(p);
                    }
                }
                _ => {
                    println!("Nothing changed.");
                    return Ok(());
                }
            }
        }
        Link::New(p) => {
            let p = if program.path.is_some() { p } else { path };
            println!("Added: `{p}`");
            patterns.push(p);
        }
    }

    let file = &loaded.file;
    let backup = crate::safe_write::backup_path(file, 1);
    crate::safe_write::rewrite(file, write_profile(&loaded.profile))
        .map_err(|e| format!("can't write {}: {e}", file.display()))?;
    println!(
        "Saved in {} (the old one is {}; comments in the file aren't kept). Restart `run` to use it.",
        file.display(),
        backup.display()
    );
    Ok(())
}

/// The answer typed, or None if there's no one to type (input closed).
fn ask(question: &str) -> Result<Option<String>, String> {
    print!("{question}");
    let _ = io::stdout().flush();
    let mut line = String::new();
    let read = io::stdin()
        .lock()
        .read_line(&mut line)
        .map_err(|e| format!("can't read the answer: {e}"))?;
    Ok((read > 0).then_some(line))
}

/// `known`: what this PC learned about its programs; `--forget <exe or path>` takes something back.
pub fn known(forget: Option<&str>) -> Result<(), String> {
    let file = profiles::app_dir().join("known-programs.toml");
    let mut known = load_known(&file)?;
    if let Some(what) = forget {
        if !known.forget(what) {
            return Err(format!("nothing known about `{what}`"));
        }
        crate::safe_write::write(&file, known.write())
            .map_err(|e| format!("can't write {}: {e}", file.display()))?;
        println!("Forgot `{what}`.");
        return Ok(());
    }
    if known.games.is_empty() && known.helpers.is_empty() {
        println!("Nothing learned yet: `sidestick link` learns from the game you pick.");
        return Ok(());
    }
    println!("Games picked before (they come first in `link`):");
    for (path, name) in &known.games {
        println!("   {name:<30} {path}");
    }
    println!(
        "Helpers (passed over during recorded launches; from 2 marks on, never offered first):"
    );
    for (exe, marks) in &known.helpers {
        println!(
            "   {exe:<30} {marks} mark{}",
            if *marks == 1 { "" } else { "s" }
        );
    }
    println!(
        "In {}. To take one back: `sidestick known --forget <exe or path>`.",
        file.display()
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::not_a_game;

    #[test]
    fn a_makers_configurator_is_never_a_game() {
        assert!(not_a_game("VPC_JOY_SETUP.exe"), "the brand entry's");
        assert!(not_a_game("explorer.exe"), "the list's");
        assert!(!not_a_game("StarCitizen.exe"));
    }
}
