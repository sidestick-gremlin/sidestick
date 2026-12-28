//! The crash file: when the app panics, a hook writes what happened to
//! `%APPDATA%\SideStick\crashes\crash-<date>_<time>.txt`, so a report has something to send.
//!
//! - Holds: version, time, system, the command (its name only), thread, error and where, the last lines
//!   `run` printed, and the call stack (file names only).
//! - No personal paths: the user's folders are written as `%APPDATA%`, `%USERPROFILE%`…
//! - The last [`KEEP`] crash files are kept. The next `run` says once that the last session ended badly.
//! - Nothing is sent anywhere.

use std::backtrace::Backtrace;
use std::cell::Cell;
use std::collections::VecDeque;
use std::fs;
use std::panic::PanicHookInfo;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use crate::profiles::app_dir;
use crate::session_log;

/// How many crash files are kept.
const KEEP: usize = 10;
/// How many of the last lines go into the file.
const LAST_EVENTS: usize = 50;
/// The call stack is cut after this many frames.
const MAX_FRAMES: usize = 60;

static EVENTS: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static COMMAND: OnceLock<String> = OnceLock::new();
/// The crash file this process wrote last.
static LAST_FILE: Mutex<Option<PathBuf>> = Mutex::new(None);
static TEST_PANIC: OnceLock<String> = OnceLock::new();

pub fn dir() -> PathBuf {
    app_dir().join("crashes")
}

/// Installs the hook, for the command `command` (its name only: no arguments, they may hold paths).
pub fn install(command: &str) {
    let _ = COMMAND.set(command.to_string());
    std::panic::set_hook(Box::new(|info| {
        let crash = Crash::now(info);
        // A crash that stops the engine: its outputs are let go first, the file waits (the fail-safe's guarantee:
        // every output to neutral before anything else), the watchdog writing it if letting go hangs.
        if DEFER.with(Cell::get) {
            defer(&PENDING, crash, WATCHDOG_AFTER, |crash| write_crash(&crash));
        } else {
            write_crash(&crash);
        }
    }));
}

/// What a panic left, captured as it happens (the call stack is only read when the file is written).
struct Crash {
    message: String,
    at: String,
    time: String,
    thread: String,
    backtrace: Backtrace,
    /// The session log's last lines at the panic (a deferred crash's file comes after the fail-safe's own lines).
    recent: Vec<String>,
}

impl Crash {
    fn now(info: &PanicHookInfo) -> Self {
        Self {
            message: message(info),
            at: info
                .location()
                .map_or_else(|| "?".to_string(), |l| format!("{}:{}", l.file(), l.line())),
            time: {
                let t = local_time();
                format!("{}-{:02}-{:02} {}", t.wYear, t.wMonth, t.wDay, clock())
            },
            thread: std::thread::current()
                .name()
                .unwrap_or("unnamed")
                .to_string(),
            backtrace: Backtrace::force_capture(),
            recent: session_log::recent_from_crash(),
        }
    }
}

thread_local! {
    /// This thread's crash stops the engine: its file waits for [`write_pending`].
    static DEFER: Cell<bool> = const { Cell::new(false) };
    /// Writes what this thread left waiting when the thread ends, if nothing wrote it before.
    static AT_END: AtEnd = const { AtEnd(Cell::new(None)) };
}

/// The crashes waiting for their file, every thread's: global, so the watchdog can write one whose thread hangs while
/// letting go.
static PENDING: Mutex<Deferred<Crash>> = Mutex::new(Deferred::new());

/// A crash waits this long at most for [`write_pending`]: then the watchdog writes it, whatever hangs (the engine's
/// join, an HID write).
const WATCHDOG_AFTER: Duration = Duration::from_secs(2);

/// The thread, kept from when it was alive: `thread::current` may be gone while thread-locals end.
struct AtEnd(Cell<Option<ThreadId>>);

impl Drop for AtEnd {
    fn drop(&mut self) {
        if let Some(thread) = self.0.get() {
            take_for(&PENDING, thread, |crash| write_crash(&crash));
        }
    }
}

/// What waits, each with the thread that left it: taken once, by its thread ([`Deferred::take_thread`]) or by the
/// watchdog ([`Deferred::take`]), never both.
struct Deferred<T> {
    next: u64,
    waiting: Vec<(u64, ThreadId, T)>,
}

impl<T> Deferred<T> {
    const fn new() -> Self {
        Self {
            next: 0,
            waiting: Vec::new(),
        }
    }

    /// Keeps `item` for `thread`: its number, for the watchdog.
    fn put(&mut self, thread: ThreadId, item: T) -> u64 {
        let id = self.next;
        self.next += 1;
        self.waiting.push((id, thread, item));
        id
    }

    /// What `thread` left, oldest first.
    fn take_thread(&mut self, thread: ThreadId) -> Vec<T> {
        let (mine, others) = std::mem::take(&mut self.waiting)
            .into_iter()
            .partition(|(_, t, _)| *t == thread);
        self.waiting = others;
        mine.into_iter().map(|(_, _, item)| item).collect()
    }

    /// The one numbered `id`, if still waiting.
    fn take(&mut self, id: u64) -> Option<T> {
        let i = self.waiting.iter().position(|(n, _, _)| *n == id)?;
        Some(self.waiting.remove(i).2)
    }
}

/// Keeps `item` in `store` for this thread, and starts a watchdog that hands it to `write` after `after` if this
/// thread hasn't taken it by then.
fn defer<T: Send + 'static>(
    store: &'static Mutex<Deferred<T>>,
    item: T,
    after: Duration,
    write: fn(T),
) {
    // Never held while something can panic (each `write` runs after it is let go): a poisoned one is still sound.
    let id = store
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .put(std::thread::current().id(), item);
    let _ = std::thread::Builder::new()
        .name("crash watchdog".into())
        .spawn(move || {
            std::thread::sleep(after);
            let late = store
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(id);
            if let Some(item) = late {
                write(item);
            }
        });
}

/// What `thread` left in `store`, handed to `write`.
fn take_for<T>(store: &Mutex<Deferred<T>>, thread: ThreadId, write: fn(T)) {
    let mine = store
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take_thread(thread);
    for item in mine {
        write(item);
    }
}

/// On this thread, from now (`true`) or no more: a crash's file waits until the caller has let the outputs go and
/// calls [`write_pending`] (the engine's thread from the moment vJoy is taken, the GUI's controller and main thread),
/// or [`WATCHDOG_AFTER`] at most.
pub fn release_first(on: bool) {
    DEFER.with(|d| d.set(on));
    // Registered now, so the thread's end writes what's left.
    AT_END.with(|a| a.0.set(Some(std::thread::current().id())));
}

/// Writes the crash file this thread's panic left waiting, if any.
pub fn write_pending() {
    take_for(&PENDING, std::thread::current().id(), |crash| {
        write_crash(&crash);
    });
}

fn write_crash(crash: &Crash) {
    use std::io::Write as _;
    let report = report(crash);
    let message = &crash.message;
    // The file first, the console after, never `eprintln!`: a crash on the way out (a logoff runs the fail-safe)
    // finds the console gone, and `eprintln!` would panic again there (EDGE_CASES E5).
    let written = write(&dir(), &report);
    // Every crash also in `logs\crashes.log`, never rotated, capped (the crash files and the session logs
    // keep 10 each, and the GPU crash's first ones were lost that way).
    let file = written.as_ref().ok().map(|f| shown(f));
    let _ = append_crash_log(&session_log::dir(), &crash_entry(crash, file.as_deref()));
    let mut err = std::io::stderr();
    match written {
        Ok(file) => {
            session_log::note_from_crash(&format!(
                "crashed: {message} (crash file {})",
                shown(&file)
            ));
            // The status line of `run` may be on screen: start on a line of our own.
            let _ = writeln!(
                err,
                "\nSideStick crashed: {message}\nWhat happened is in {}",
                shown(&file)
            );
            if let Ok(mut last) = LAST_FILE.try_lock() {
                *last = Some(file);
            }
        }
        Err(e) => {
            let _ = writeln!(
                err,
                "\nSideStick crashed: {message}\n(the crash file couldn't be written: {e})\n\n{report}"
            );
        }
    }
}

/// Remembers a line the app printed (with the time), for the crash file.
pub fn note(text: &str) {
    let line = format!("{} {}", clock(), text.trim());
    // A poisoned lock (a panic while it was held) skips the line rather than panicking again. The hook itself
    // never waits for it (`try_lock`).
    if let Ok(mut events) = EVENTS.lock() {
        if events.len() == LAST_EVENTS {
            events.pop_front();
        }
        events.push_back(line);
    }
}

/// A crash file's path as the app shows it: `%APPDATA%\SideStick\crashes\…` (it can be pasted in Explorer).
pub fn shown(file: &Path) -> String {
    hide_user(&file.display().to_string())
}

/// The newest crash file and how that session went on: what the next `run` says, once.
#[derive(Debug, PartialEq, Eq)]
pub struct Unseen {
    pub file: PathBuf,
    /// A helper thread crashed and was restarted: `run` went on.
    pub restarted: bool,
}

/// For `run`, at start: the newest crash file, once (the next start says nothing).
pub fn unseen() -> Option<Unseen> {
    unseen_in(&dir())
}

fn unseen_in(dir: &Path) -> Option<Unseen> {
    let newest = peek_unseen(dir)?;
    let name = newest.file_name()?.to_string_lossy().to_string();
    let seen = dir.join("last-shown.txt");
    let _ = fs::write(seen, &name);
    let restarted = fs::read_to_string(&newest).is_ok_and(|t| t.contains(RESTARTED));
    Some(Unseen {
        file: newest,
        restarted,
    })
}

/// The crash file the last session left, not shown yet when this one started (the doctor's "Last session" line): looked
/// at once, the first call (at start), so `run` telling it at Switch on doesn't change it for this session.
pub fn last_session() -> Option<PathBuf> {
    let mut found = LAST_SESSION.lock().unwrap_or_else(|e| e.into_inner());
    found.get_or_insert_with(|| peek_unseen(&dir())).clone()
}

/// The last session's crash, as the doctor found it at start: None until looked at (`Some(None)`: no crash).
static LAST_SESSION: std::sync::Mutex<Option<Option<PathBuf>>> = std::sync::Mutex::new(None);

/// "Got it" on the doctor's "What happened" block: the crash file the block is about (the last session's, found at
/// start) counted as seen, and those before it, so the next start never shows it again. A crash file this session left
/// since isn't: the block wasn't about it, the next start shows it. The start's file stays this session's last session
/// (its gray note still shows it and sends it in a report).
pub fn resolve_last_session() {
    if let Some(file) = last_session() {
        mark_seen(&dir(), &file);
    }
}

/// "Got it" on this session's stop: every crash file so far counted as seen, as `run` does at Switch on (a helper
/// crashed twice, then the stop: never a second block for them at the next start).
pub fn resolve_all() {
    let dir = dir();
    if let Some(newest) = crash_files(&dir).pop() {
        mark_seen(&dir, &newest);
    }
}

/// `file` and every crash file before it counted as seen; a newer one already marked stays marked.
fn mark_seen(dir: &Path, file: &Path) {
    let Some(name) = file.file_name().map(|n| n.to_string_lossy().to_string()) else {
        return;
    };
    let seen = fs::read_to_string(dir.join("last-shown.txt")).unwrap_or_default();
    // Names sort by time: never mark back to an older file.
    if seen.trim() >= name.as_str() {
        return;
    }
    let _ = fs::write(dir.join("last-shown.txt"), name.as_bytes());
}

/// How many crash files came since the last one shown, the newest included ("and 2 more before it").
pub fn unseen_count() -> usize {
    unseen_count_in(&dir())
}

fn unseen_count_in(dir: &Path) -> usize {
    let files = crash_files(dir);
    let seen = fs::read_to_string(dir.join("last-shown.txt")).unwrap_or_default();
    let seen = seen.trim();
    match (files.iter()).rposition(|f| f.file_name().is_some_and(|n| n.to_string_lossy() == seen)) {
        Some(i) => files.len() - 1 - i,
        None => files.len(),
    }
}

/// The newest crash file, unless it was shown already.
fn peek_unseen(dir: &Path) -> Option<PathBuf> {
    let newest = crash_files(dir).pop()?;
    let name = newest.file_name()?.to_string_lossy().to_string();
    let seen = fs::read_to_string(dir.join("last-shown.txt"));
    (!seen.is_ok_and(|s| s.trim() == name)).then_some(newest)
}

/// Written at the end of a crash file when its thread was restarted.
const RESTARTED: &str = "\nrestarted: yes, `run` went on\n";

/// The thread that crashed last was restarted: said in its crash file, so the next `run` tells it as it was. Once
/// per file: a thread that ended without a panic wrote none, and mustn't mark an older one. Its path, for a link to it
/// (the window's crash: its notice).
pub fn mark_restarted() -> Option<PathBuf> {
    let file = LAST_FILE.lock().ok().and_then(|mut l| l.take())?;
    let _ = fs::OpenOptions::new()
        .append(true)
        .open(&file)
        .and_then(|mut f| std::io::Write::write_all(&mut f, RESTARTED.as_bytes()));
    Some(file)
}

/// For testing the restarts (`run --panic-thread <name>`): that helper thread crashes this long after it
/// started (the focus watcher: each time it starts; the others: the first time, then [`TEST_PANIC_AGAIN_AFTER`]).
const TEST_PANIC_AFTER: Duration = Duration::from_secs(5);

/// `run --panic-thread <name>`: which helper thread crashes on purpose.
pub fn set_test_panic(thread: &str) {
    let _ = TEST_PANIC.set(thread.to_string());
    // The focus watcher lives in game-detect: it crashes by its own switch.
    if thread == "watcher" {
        sidestick_game_detect::windows::foreground::crash_for_tests_after(TEST_PANIC_AFTER);
    }
}

/// After its restart, the thread crashes this soon: a crash that always happens comes back quickly, which is
/// what the "run stopped" sound must survive.
const TEST_PANIC_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// Whether the test crash already happened once.
static TEST_PANICKED: AtomicBool = AtomicBool::new(false);

/// Called by the helper threads in their loop: crashes on purpose, for `--panic-thread`.
pub fn test_panic(thread: &str, started: Instant) {
    let after = if TEST_PANICKED.load(Ordering::Relaxed) {
        TEST_PANIC_AGAIN_AFTER
    } else {
        TEST_PANIC_AFTER
    };
    if TEST_PANIC.get().is_some_and(|t| t == thread) && started.elapsed() >= after {
        TEST_PANICKED.store(true, Ordering::Relaxed);
        panic!("test crash (`run --panic-thread {thread}`)");
    }
}

/// `logs\crashes.log`'s name: every crash, appended, never rotated (up to [`CRASH_LOG_CAP`]); emptied only by
/// `sidestick crashes --clear`.
pub const CRASH_LOG: &str = "crashes.log";

/// The crashes' own log.
pub fn crash_log() -> PathBuf {
    session_log::dir().join(CRASH_LOG)
}

/// One crash's entry in `crashes.log`: its heading (a test crash marked), the error, where, its crash file, then the
/// session log's last lines before it.
fn crash_entry(crash: &Crash, file: Option<&str>) -> String {
    let recent = &crash.recent;
    // Our own crashes on purpose (`--panic-thread`, `--panic-after`, `SIDESTICK_GUI_PANIC`): not to be mistaken.
    let test =
        match crash.message.starts_with("test crash") || crash.message.starts_with("test panic") {
            true => " · TEST",
            false => "",
        };
    let lines = match recent.is_empty() {
        true => "  (none)".to_string(),
        false => recent
            .iter()
            .map(|l| format!("  {l}"))
            .collect::<Vec<_>>()
            .join("\n"),
    };
    let text = format!(
        "== {} · SideStick {} · {} · thread {}{test}\n\
         error: {}\n\
         at:    {}\n\
         file:  {}\n\
         the session log before it (newest last):\n{lines}\n\n",
        crash.time,
        sidestick_core::build::describe(),
        COMMAND.get().map_or("?", String::as_str),
        crash.thread,
        // A message on several lines: its next lines indented, so one starting with `== ` isn't counted as a crash.
        crash.message.replace('\n', "\n       "),
        crash.at,
        file.unwrap_or("(not written)"),
    );
    hide_user(&text)
}

/// `crashes.log`'s cap: about 600 crashes of ~3 KB. Past it, nothing more is appended (a crash loop can't fill the
/// disk), and the first crashes, the ones that matter, stay.
pub const CRASH_LOG_CAP: u64 = 2 * 1024 * 1024;

/// The line written once when `crashes.log` reaches its cap. Never starting with `== `: it isn't counted as a crash.
pub const CRASH_LOG_FULL: &str = "-- crashes.log is full: newer crashes are not written here (their crash files still are). \
     `sidestick crashes --clear` empties it.\n";

/// What a crash appends to `crashes.log`, by its size so far: its entry under the cap, the "full" line too with the
/// entry that reaches it, nothing once over (so the line is written once).
#[derive(Debug, PartialEq, Eq)]
enum Append {
    Entry,
    EntryThenFull,
    Nothing,
}

fn append_rule(size: u64, entry: u64, cap: u64) -> Append {
    match (size < cap, size + entry >= cap) {
        (false, _) => Append::Nothing,
        (true, true) => Append::EntryThenFull,
        (true, false) => Append::Entry,
    }
}

/// Whether `crashes.log`'s text says it's full (for `sidestick crashes`).
pub fn crash_log_full(text: &str) -> bool {
    text.contains(CRASH_LOG_FULL.trim_end())
}

fn append_crash_log(dir: &Path, entry: &str) -> std::io::Result<()> {
    append_crash_log_capped(dir, entry, CRASH_LOG_CAP)
}

/// Called from the panic hook: only the file's size is read (never its text), nothing panics or prints.
fn append_crash_log_capped(dir: &Path, entry: &str, cap: u64) -> std::io::Result<()> {
    use std::io::Write as _;
    fs::create_dir_all(dir)?;
    let path = dir.join(CRASH_LOG);
    let size = fs::metadata(&path).map_or(0, |m| m.len());
    let text = match append_rule(size, entry.len() as u64, cap) {
        Append::Nothing => return Ok(()),
        Append::Entry => entry.to_string(),
        Append::EntryThenFull => format!("{entry}{CRASH_LOG_FULL}"),
    };
    let mut log = fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    log.write_all(text.as_bytes())
}

/// The text of the crash file.
fn report(crash: &Crash) -> String {
    let events = match EVENTS.try_lock() {
        Ok(events) if events.is_empty() => "  (none)".to_string(),
        Ok(events) => events
            .iter()
            .map(|e| format!("  {e}"))
            .collect::<Vec<_>>()
            .join("\n"),
        Err(_) => "  (not available)".to_string(),
    };
    let text = format!(
        "SideStick {} crash report\n\
         time:    {} (local)\n\
         system:  {} {}\n\
         command: {}\n\
         thread:  {}\n\
         error:   {}\n\
         at:      {}\n\
         \n\
         last events (newest last):\n{events}\n\
         \n\
         call stack:\n{}\n",
        sidestick_core::build::describe(),
        crash.time,
        std::env::consts::OS,
        std::env::consts::ARCH,
        COMMAND.get().map_or("?", String::as_str),
        crash.thread,
        crash.message,
        crash.at,
        short_stack(&crash.backtrace.to_string()),
    );
    hide_user(&text)
}

fn message(info: &PanicHookInfo) -> String {
    let payload = info.payload();
    payload
        .downcast_ref::<&str>()
        .map(|s| (*s).to_string())
        .or_else(|| payload.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "(no message)".to_string())
}

/// The call stack with file names only (no folders: they hold the build machine's paths), from the frame
/// after the panic machinery, cut after [`MAX_FRAMES`] frames.
fn short_stack(stack: &str) -> String {
    let lines: Vec<&str> = stack.lines().collect();
    // The frames up to the panic itself are std's and ours (this hook): skip them when we can find it.
    let start = lines
        .iter()
        .rposition(|l| l.contains("rust_begin_unwind") || l.contains("core::panicking::panic"))
        .map_or(0, |i| i + 1);
    let mut out = Vec::new();
    let mut frames = 0;
    let frames_from = lines[start..]
        .iter()
        .skip_while(|l| l.trim_start().starts_with("at "));
    for line in frames_from {
        let trimmed = line.trim_start();
        if let Some(path) = trimmed.strip_prefix("at ") {
            let file = path.rsplit(['\\', '/']).next().unwrap_or(path);
            out.push(format!("        at {file}"));
        } else {
            frames += 1;
            if frames > MAX_FRAMES {
                out.push("  …".to_string());
                break;
            }
            out.push(format!("  {trimmed}"));
        }
    }
    if out.is_empty() {
        "  (not available)".to_string()
    } else {
        out.join("\n")
    }
}

/// The user's folders (and name) replaced by their variable: `C:\Users\Ann\AppData\Roaming` → `%APPDATA%`.
pub fn hide_user(text: &str) -> String {
    hide(text, &user_values())
}

/// [`hide_user`], and each of `also` (a value, any case; `true`: as a whole word only) by its name: the report's
/// privacy pass hides our exe's folder and the PC's name this way (DESIGN.md "Diagnostics bundle", privacy: no
/// personal paths).
pub fn hide_user_and(text: &str, also: &[(String, &str, bool)]) -> String {
    let mut values = user_values();
    values.extend(also.iter().map(|(value, name, whole_word)| Hidden {
        value: value.clone(),
        name: name.to_string(),
        whole_word: *whole_word,
    }));
    hide(text, &values)
}

fn user_values() -> Vec<Hidden> {
    let vars = ["LOCALAPPDATA", "APPDATA", "USERPROFILE", "USERNAME"];
    vars.iter()
        .filter_map(|v| {
            Some(Hidden {
                value: std::env::var(v).ok()?,
                name: format!("%{v}%"),
                // A name is hidden as a whole word only: user "Ann" leaves "Announce" alone.
                whole_word: *v == "USERNAME",
            })
        })
        .collect()
}

#[derive(Debug)]
struct Hidden {
    value: String,
    name: String,
    whole_word: bool,
}

/// Replaces each value (any case) by its name, longest first, so a folder inside another is caught whole.
fn hide(text: &str, values: &[Hidden]) -> String {
    let mut values: Vec<&Hidden> = values.iter().filter(|h| h.value.len() > 2).collect();
    values.sort_by_key(|h| std::cmp::Reverse(h.value.len()));
    let mut out = text.to_string();
    for h in values {
        out = replace_any_case(&out, &h.value, &h.name, h.whole_word);
    }
    out
}

/// `whole_word`: only where the match has no letter, digit or `_` right before or after it (a word, a path part).
/// Compared char by char on the original text, each char folded on its own: lowercasing the whole text moved byte
/// offsets ("İ" grows, the Kelvin sign shrinks), and the old fallback then missed even exact matches (a
/// user "İlker" leaked).
fn replace_any_case(text: &str, from: &str, to: &str, whole_word: bool) -> String {
    let from: Vec<char> = from.chars().map(fold).collect();
    let Some(&first) = from.first() else {
        return text.to_string();
    };
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::new();
    let mut rest = 0;
    for (i, c) in text.char_indices() {
        if i < rest || fold(c) != first {
            continue;
        }
        // `end`: the byte after the match, if `from` matches here.
        let mut chars = text[i..].chars();
        let mut end = i;
        let matched = from.iter().all(|&want| {
            chars.next().is_some_and(|got| {
                end += got.len_utf8();
                fold(got) == want
            })
        });
        if !matched
            || whole_word
                && (text[..i].chars().next_back().is_some_and(is_word)
                    || text[end..].chars().next().is_some_and(is_word))
        {
            continue;
        }
        out.push_str(&text[rest..i]);
        out.push_str(to);
        rest = end;
    }
    out.push_str(&text[rest..]);
    out
}

/// A char's lowercase when it is one char ("K" and the Kelvin sign → "k"), else the char itself ("İ").
/// The final sigma folds with the other ("ΝΊΚΟΣ" is "Νίκος"), as the whole-text lowercasing did.
fn fold(c: char) -> char {
    if c == 'ς' {
        return 'σ';
    }
    let mut lower = c.to_lowercase();
    match (lower.next(), lower.next()) {
        (Some(l), None) => l,
        _ => c,
    }
}

/// Writes the crash file and keeps only the last [`KEEP`].
fn write(dir: &Path, report: &str) -> std::io::Result<PathBuf> {
    fs::create_dir_all(dir)?;
    let file = new_dated_file(dir, "crash-", ".txt");
    fs::write(&file, report)?;
    keep_last(dir, "crash-", ".txt", KEEP);
    Ok(file)
}

/// A new file name `<prefix><date>_<time>-<n><ext>`, not taken yet. The counter is always there (`-01`, `-02`…),
/// so files of the same second still sort in order.
pub fn new_dated_file(dir: &Path, prefix: &str, ext: &str) -> PathBuf {
    let stamp = stamp();
    let mut n = 1;
    loop {
        let file = dir.join(format!("{prefix}{stamp}-{n:02}{ext}"));
        if !file.exists() {
            return file;
        }
        n += 1;
    }
}

/// The crash files, oldest first (their names sort by time).
fn crash_files(dir: &Path) -> Vec<PathBuf> {
    dated_files(dir, "crash-", ".txt")
}

/// The files named `<prefix><date>…<ext>` in `dir`, oldest first (their names sort by time).
pub fn dated_files(dir: &Path, prefix: &str, ext: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with(prefix) && n.ends_with(ext))
        })
        .collect();
    files.sort();
    files
}

/// Deletes all but the newest `keep` of those files.
pub fn keep_last(dir: &Path, prefix: &str, ext: &str, keep: usize) {
    let files = dated_files(dir, prefix, ext);
    for old in &files[..files.len().saturating_sub(keep)] {
        let _ = fs::remove_file(old);
    }
}

fn local_time() -> windows_sys::Win32::Foundation::SYSTEMTIME {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    t
}

/// The local date and time, for file names: `2026-11-03_21-14-05`.
pub fn stamp() -> String {
    let t = local_time();
    format!(
        "{}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// The local time: `21:14:05`.
pub fn clock() -> String {
    let t = local_time();
    format!("{:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crash_files_since_the_last_shown_are_counted() {
        let dir = std::env::temp_dir().join(format!("sidestick-unseen-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        assert_eq!(unseen_count_in(&dir), 0);
        for i in 1..=4 {
            fs::write(dir.join(format!("crash-2026-11-25_10-00-0{i}-01.txt")), "").unwrap();
        }
        // Never shown: all of them.
        assert_eq!(unseen_count_in(&dir), 4);
        fs::write(
            dir.join("last-shown.txt"),
            "crash-2026-11-25_10-00-02-01.txt",
        )
        .unwrap();
        assert_eq!(unseen_count_in(&dir), 2);
        fs::write(
            dir.join("last-shown.txt"),
            "crash-2026-11-25_10-00-04-01.txt\n",
        )
        .unwrap();
        assert_eq!(unseen_count_in(&dir), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn got_it_marks_the_blocks_crash_not_a_newer_one() {
        let dir = std::env::temp_dir().join(format!("sidestick-gotit-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let file = |i: u32| dir.join(format!("crash-2026-11-25_10-00-0{i}-01.txt"));
        for i in 1..=3 {
            fs::write(file(i), "").unwrap();
        }
        // The block is about crash 2 (the last session's); crash 3 came in this session.
        mark_seen(&dir, &file(2));
        assert_eq!(
            unseen_count_in(&dir),
            1,
            "this session's crash still to show"
        );
        // Never back to an older one.
        mark_seen(&dir, &file(1));
        assert_eq!(unseen_count_in(&dir), 1);
        let _ = fs::remove_dir_all(&dir);
    }

    fn crash(message: &str, recent: &[&str]) -> Crash {
        Crash {
            message: message.to_string(),
            at: "renderer.rs:1033".to_string(),
            time: "2026-11-24 12:46:47".to_string(),
            thread: "main".to_string(),
            backtrace: Backtrace::disabled(),
            recent: recent.iter().map(|l| l.to_string()).collect(),
        }
    }

    /// `crashes.log`: each crash appended with the session log's last lines, a test one marked, never rotated.
    #[test]
    fn every_crash_is_appended_to_the_crash_log_with_its_lines_tests_marked() {
        let dir = temp_dir("crashlog");
        let entry = crash_entry(
            &crash(
                "Failed to create staging buffer",
                &["12:46:44 gui (Off): gpu priority: high"],
            ),
            Some(r"%APPDATA%\SideStick\crashes\crash-1.txt"),
        );
        append_crash_log(&dir, &entry).unwrap();
        let test = crash_entry(
            &crash("test panic in the window (SIDESTICK_GUI_PANIC)", &[]),
            None,
        );
        append_crash_log(&dir, &test).unwrap();
        let text = fs::read_to_string(dir.join(CRASH_LOG)).unwrap();
        let heads: Vec<_> = text.lines().filter(|l| l.starts_with("== ")).collect();
        assert_eq!(heads.len(), 2, "{text}");
        assert!(
            !heads[0].ends_with(" · TEST") && heads[1].ends_with(" · TEST"),
            "{text}"
        );
        assert!(
            text.contains("  12:46:44 gui (Off): gpu priority: high"),
            "{text}"
        );
        assert!(
            text.contains(r"file:  %APPDATA%\SideStick\crashes\crash-1.txt"),
            "{text}"
        );
        assert!(
            text.contains("file:  (not written)") && text.contains("  (none)"),
            "{text}"
        );
        let _ = fs::remove_dir_all(&dir);
    }

    /// The cap: the entry reaching it writes the "full" line, once; nothing after it.
    #[test]
    fn the_crash_log_stops_at_its_cap_saying_so_once() {
        assert_eq!(append_rule(0, 100, 1000), Append::Entry);
        assert_eq!(append_rule(899, 100, 1000), Append::Entry);
        assert_eq!(append_rule(900, 100, 1000), Append::EntryThenFull);
        assert_eq!(append_rule(999, 100, 1000), Append::EntryThenFull);
        assert_eq!(append_rule(1000, 100, 1000), Append::Nothing);
        assert_eq!(append_rule(5000, 100, 1000), Append::Nothing);

        let dir = temp_dir("crashlog-cap");
        let entry = crash_entry(&crash("boom", &["12:00:00 a line"]), None);
        let cap = entry.len() as u64 * 2 + 1;
        for _ in 0..5 {
            append_crash_log_capped(&dir, &entry, cap).unwrap();
        }
        let text = fs::read_to_string(dir.join(CRASH_LOG)).unwrap();
        // Three entries (the third reaches the cap), the line once, and it isn't counted as a crash.
        assert_eq!(
            text.lines().filter(|l| l.starts_with("== ")).count(),
            3,
            "{text}"
        );
        assert_eq!(text.matches(CRASH_LOG_FULL).count(), 1, "{text}");
        assert!(
            text.ends_with(CRASH_LOG_FULL) && crash_log_full(&text),
            "{text}"
        );
        assert!(!crash_log_full(&entry));
        let _ = fs::remove_dir_all(&dir);
    }

    /// A panic message on several lines: its next lines indented, never a heading.
    #[test]
    fn a_message_on_several_lines_is_indented_under_its_error() {
        let entry = crash_entry(&crash("first\n== looks like a heading", &[]), None);
        assert_eq!(
            entry.lines().filter(|l| l.starts_with("== ")).count(),
            1,
            "{entry}"
        );
        assert!(
            entry.contains("error: first\n       == looks like a heading\n"),
            "{entry}"
        );
    }

    #[test]
    fn what_waits_is_taken_once_by_its_own_thread_or_by_number() {
        let me = std::thread::current().id();
        let other = std::thread::spawn(|| std::thread::current().id())
            .join()
            .unwrap();
        let mut d = Deferred::new();
        let a = d.put(me, "a");
        let b = d.put(other, "b");
        d.put(me, "c");
        assert_eq!(d.take_thread(me), ["a", "c"]);
        assert_eq!(d.take_thread(me), Vec::<&str>::new());
        assert_eq!(d.take(a), None);
        assert_eq!(d.take(b), Some("b"));
        assert_eq!(d.take(b), None);
    }

    static TEST_WAITING: Mutex<Deferred<&'static str>> = Mutex::new(Deferred::new());
    static TEST_WRITTEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

    fn test_write(item: &'static str) {
        TEST_WRITTEN.lock().unwrap().push(item);
    }

    #[test]
    fn a_crash_waiting_is_written_once_by_its_thread_or_by_the_watchdog() {
        let after = Duration::from_secs(1);
        let later = Duration::from_millis(1500);
        let me = std::thread::current().id();
        let written = || TEST_WRITTEN.lock().unwrap().clone();
        // Let go in time: its thread writes it, the watchdog finds nothing.
        defer(&TEST_WAITING, "in time", after, test_write);
        assert!(written().is_empty());
        take_for(&TEST_WAITING, me, test_write);
        assert_eq!(written(), ["in time"]);
        std::thread::sleep(later);
        assert_eq!(written(), ["in time"]);
        // Letting go hangs: the watchdog writes it; the thread, back at last, writes nothing more.
        defer(&TEST_WAITING, "hung", after, test_write);
        std::thread::sleep(later);
        assert_eq!(written(), ["in time", "hung"]);
        take_for(&TEST_WAITING, me, test_write);
        assert_eq!(written(), ["in time", "hung"]);
    }

    fn temp_dir(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("sidestick-crash-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn hidden(value: &str, name: &str, whole_word: bool) -> Hidden {
        Hidden {
            value: value.to_string(),
            name: name.to_string(),
            whole_word,
        }
    }

    #[test]
    fn user_folders_are_hidden_longest_first_any_case() {
        let values = vec![
            hidden(r"C:\Users\Ann", "%USERPROFILE%", false),
            hidden(r"C:\Users\Ann\AppData\Roaming", "%APPDATA%", false),
            hidden("Ann", "%USERNAME%", true),
        ];
        let text = r"in c:\users\ann\appdata\roaming\SideStick, C:\Users\Ann\x, by Ann";
        assert_eq!(
            hide(text, &values),
            r"in %APPDATA%\SideStick, %USERPROFILE%\x, by %USERNAME%"
        );
    }

    #[test]
    fn the_user_name_is_hidden_as_a_whole_word_only() {
        let values = vec![hidden("Ann", "%USERNAME%", true)];
        assert_eq!(
            hide(r"Announce, ann_x, D:\ann\x, (Ann).", &values),
            r"Announce, ann_x, D:\%USERNAME%\x, (%USERNAME%)."
        );
    }

    #[test]
    fn a_name_with_letters_that_change_length_when_lowercased_is_still_hidden() {
        // "İ" grows when lowercased, the Kelvin sign shrinks: the old pass then missed even exact matches, and "İİK"
        // kept the length but moved every offset after it (a slice inside a char).
        let values = vec![
            hidden(r"C:\Users\İlker", "%USERPROFILE%", false),
            hidden("İlker", "%USERNAME%", true),
        ];
        assert_eq!(
            hide(r"İlker at C:\Users\İlker\x and c:\users\İLKER\y", &values),
            r"%USERNAME% at %USERPROFILE%\x and %USERPROFILE%\y"
        );
        let values = vec![hidden("Ann", "%USERNAME%", true)];
        assert_eq!(
            hide(r"İİK ẞ: by ANN, D:\ann\x", &values),
            r"İİK ẞ: by %USERNAME%, D:\%USERNAME%\x"
        );
        // The name itself with a Kelvin sign: matched by an ordinary "K" too.
        let values = vec![hidden("\u{212A}im", "%USERNAME%", true)];
        assert_eq!(
            hide("by kim, \u{212A}IM", &values),
            "by %USERNAME%, %USERNAME%"
        );
        let values = vec![hidden("Νίκος", "%USERNAME%", true)];
        assert_eq!(hide("by ΝΊΚΟΣ", &values), "by %USERNAME%");
    }

    #[test]
    fn very_short_values_are_left_alone() {
        // A user named "a" mustn't turn every "a" into %USERNAME%.
        let values = vec![hidden("a", "%USERNAME%", true)];
        assert_eq!(hide("a cat", &values), "a cat");
    }

    #[test]
    fn same_second_files_sort_in_order() {
        let dir = temp_dir("order");
        fs::create_dir_all(&dir).unwrap();
        let mut made = Vec::new();
        for _ in 0..3 {
            let file = new_dated_file(&dir, "crash-", ".txt");
            fs::write(&file, "").unwrap();
            made.push(file);
        }
        // The stamp may tick over between two: names still sort as they were made.
        assert_eq!(crash_files(&dir), made);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn stack_keeps_file_names_only_and_skips_the_panic_machinery() {
        let stack = "   0: std::backtrace::Backtrace::force_capture\n\
                     \x20            at /rustc/abc/library/std/src/backtrace.rs:331\n\
                     \x20  1: core::panicking::panic_fmt\n\
                     \x20            at /rustc/abc/library/core/src/panicking.rs:75\n\
                     \x20  2: SideStick::run::Engine::main_loop\n\
                     \x20            at D:\\Me\\SideStick\\crates\\app\\src\\run.rs:412\n";
        assert_eq!(
            short_stack(stack),
            "  2: SideStick::run::Engine::main_loop\n        at run.rs:412"
        );
    }

    #[test]
    fn stack_is_cut() {
        let stack: String = (0..100).map(|i| format!("  {i}: f{i}\n")).collect();
        let short = short_stack(&stack);
        assert_eq!(short.lines().count(), MAX_FRAMES + 1);
        assert!(short.ends_with('…'));
    }

    #[test]
    fn only_the_last_files_are_kept() {
        let dir = temp_dir("keep");
        fs::create_dir_all(&dir).unwrap();
        for i in 0..KEEP + 3 {
            fs::write(dir.join(format!("crash-2026-01-01_00-00-{i:02}.txt")), "").unwrap();
        }
        let newest = write(&dir, "report").unwrap();
        let files = crash_files(&dir);
        assert_eq!(files.len(), KEEP);
        assert_eq!(files.last(), Some(&newest));
        assert_eq!(fs::read_to_string(&newest).unwrap(), "report");
        // Same second: a new name, not an overwrite.
        let again = write(&dir, "again").unwrap();
        assert_ne!(again, newest);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_newest_crash_is_told_once() {
        let dir = temp_dir("unseen");
        assert_eq!(unseen_in(&dir), None);
        fs::create_dir_all(&dir).unwrap();
        let file = dir.join("crash-2026-01-01_00-00-00-01.txt");
        fs::write(&file, "").unwrap();
        let ended_badly = |file: &PathBuf| Unseen {
            file: file.clone(),
            restarted: false,
        };
        assert_eq!(unseen_in(&dir), Some(ended_badly(&file)));
        assert_eq!(unseen_in(&dir), None);
        let next = dir.join("crash-2026-01-02_00-00-00-01.txt");
        fs::write(&next, format!("report{RESTARTED}")).unwrap();
        assert_eq!(
            unseen_in(&dir),
            Some(Unseen {
                file: next,
                restarted: true
            })
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn notes_keep_the_last_lines() {
        for i in 0..LAST_EVENTS + 5 {
            note(&format!("line {i}"));
        }
        let events = EVENTS.lock().unwrap();
        assert_eq!(events.len(), LAST_EVENTS);
        assert!(
            events
                .back()
                .unwrap()
                .ends_with(&format!("line {}", LAST_EVENTS + 4))
        );
    }
}
