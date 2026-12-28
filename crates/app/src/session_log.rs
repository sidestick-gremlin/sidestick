//! The session log: every `run` writes what it printed (devices online / offline / changed, `ready:` lines, polling
//! fallback, profile switches, warnings, errors), a summary of the update rate every minute and the longest gaps, to
//! `%APPDATA%\SideStick\logs\run-<date>_<time>.log`.
//!
//! - The last [`KEEP`] logs are kept: a report sends the sessions behind it.
//! - Same privacy as the crash file: the user's folders and name are written as `%APPDATA%`, `%USERNAME%`…
//! - Written line by line, so a crash or a closed window keeps everything up to that moment.
//! - Nothing is sent anywhere.

use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use sidestick_core::last_session::EndHow;
use sidestick_core::notice::StopCause;

use crate::crash::{self, clock, hide_user, keep_last, new_dated_file, stamp};
use crate::profiles::app_dir;

/// How many session logs are kept.
const KEEP: usize = 10;

static LOG: Mutex<Option<File>> = Mutex::new(None);
/// The open log's path, for the report (its last minutes).
static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The session log open now, if any.
pub fn current() -> Option<PathBuf> {
    LOG_PATH.lock().ok()?.clone()
}

pub fn dir() -> PathBuf {
    app_dir().join("logs")
}

/// Starts this session's log. Without a log (folder not writable), `run` runs the same, unlogged.
pub fn start() -> Option<PathBuf> {
    let (file, path) = create(&dir()).ok()?;
    if let Ok(mut log) = LOG.lock() {
        *log = Some(file);
    }
    if let Ok(mut open) = LOG_PATH.lock() {
        *open = Some(path.clone());
    }
    note_log_only(&format!(
        "SideStick {} session log, {} {} (local), {} {} {}",
        sidestick_core::build::describe(),
        stamp().split('_').next().unwrap_or_default(),
        clock(),
        std::env::consts::OS,
        std::env::consts::ARCH,
        sidestick_core::last_session::HEADER_MARK,
    ));
    Some(path)
}

/// A log to write into: the one open (`run`'s last), else a new one (the window while Off, `off_watch`).
pub fn ensure() {
    let open = LOG.lock().is_ok_and(|log| log.is_some());
    if !open {
        let _ = start();
        note_log_only(&timed("(the window, Off)"));
    }
}

/// A line the app printed: into the log (with the time), and kept for the crash file.
pub fn note(text: &str) {
    crash::note(text);
    let line = timed(text);
    if let Ok(mut log) = LOG.lock() {
        append(&mut log, &line);
    }
}

/// The process's end, its one end line (DESIGN.md "The doctor" point 9, step 5): the first call writes it, a later one
/// (the app's last step after Windows' session end wrote its own) does nothing. Nothing without a log open.
pub fn ended(how: EndHow) {
    if let Ok(mut log) = LOG.lock()
        && log.is_some()
        && !ENDED.swap(true, Ordering::SeqCst)
    {
        append(&mut log, &timed(&how.log_line()));
        // On the disk before Windows may end the process (a session end waits a few seconds at most).
        if let Some(file) = log.as_ref() {
            let _ = file.sync_data();
        }
    }
}

/// Whether this process wrote its end line.
static ENDED: AtomicBool = AtomicBool::new(false);

/// A stop by itself, its typed line (the next start reads the cause from it, never the English beside it).
pub fn stopped(cause: StopCause) {
    quiet(&cause.log_line());
    STOP_OPEN.store(true, Ordering::SeqCst);
}

/// A stop by itself not dealt with yet in this session.
static STOP_OPEN: AtomicBool = AtomicBool::new(false);

/// This session's stop dealt with (switched On again, "Got it" on the doctor's block): its `resumed` line, once per
/// stop, so a power cut after it reads as one, not as the stop again.
pub fn resumed() {
    if STOP_OPEN.swap(false, Ordering::SeqCst) {
        quiet(sidestick_core::last_session::RESUMED_LINE);
    }
}

/// A line written only to the log, not on screen (the minute summaries).
pub fn quiet(text: &str) {
    note_log_only(&timed(text));
}

/// A wait in Windows worth knowing about (device listings took seconds with a game running): written when it took over
/// [`SLOW`], with how long.
pub fn slow(what: &str, took: std::time::Duration) {
    if took >= SLOW {
        quiet(&format!("slow: {what} in {} ms", took.as_millis()));
    }
}

/// What counts as slow for [`slow`].
const SLOW: std::time::Duration = std::time::Duration::from_millis(300);

/// From the panic hook: never waits for the lock (the panic may have struck while it was held).
pub fn note_from_crash(text: &str) {
    if let Ok(mut log) = LOG.try_lock() {
        append(&mut log, &timed(text));
    }
}

fn note_log_only(line: &str) {
    if let Ok(mut log) = LOG.lock() {
        append(&mut log, line);
    }
}

fn append(log: &mut Option<File>, line: &str) {
    if let Some(file) = log {
        let line = hide_user(line);
        let _ = writeln!(file, "{line}");
        remember(line);
    }
}

/// How many of the session log's last lines a crash's entry in `crashes.log` carries.
pub const RECENT_LINES: usize = 30;

/// The session log's last lines, every kind (the crash file's own list only has the printed ones).
static RECENT: Mutex<std::collections::VecDeque<String>> =
    Mutex::new(std::collections::VecDeque::new());

fn remember(line: String) {
    if let Ok(mut recent) = RECENT.lock() {
        if recent.len() == RECENT_LINES {
            recent.pop_front();
        }
        recent.push_back(line);
    }
}

/// From the panic hook: the session log's last lines, never waiting for the lock (empty if it's held).
pub fn recent_from_crash() -> Vec<String> {
    RECENT
        .try_lock()
        .map(|r| r.iter().cloned().collect())
        .unwrap_or_default()
}

/// `12:00:01 text`; a text on several lines goes on with its lines indented, blank ones left out.
fn timed(text: &str) -> String {
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.trim().is_empty())
        .collect();
    format!("{} {}", clock(), lines.join("\n         "))
}

/// A new log file in `dir`, and only the last [`KEEP`] kept.
fn create(dir: &Path) -> std::io::Result<(File, PathBuf)> {
    fs::create_dir_all(dir)?;
    let path = new_dated_file(dir, "run-", ".log");
    let file = File::create(&path)?;
    keep_last(dir, "run-", ".log", KEEP);
    Ok((file, path))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::crash::dated_files;

    #[test]
    fn several_lines_are_indented_and_blank_ones_dropped() {
        let line = timed("\nLongest gap between two updates: 6.2 ms\n  second  \n");
        let (time, rest) = line.split_at(8);
        assert_eq!(time.len(), 8);
        assert_eq!(
            rest,
            " Longest gap between two updates: 6.2 ms\n           second"
        );
    }

    #[test]
    fn only_the_last_logs_are_kept() {
        let dir = std::env::temp_dir().join(format!("sidestick-logs-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..KEEP + 2 {
            fs::write(dir.join(format!("run-2026-01-01_00-00-{i:02}.log")), "").unwrap();
        }
        // Not a log: left alone.
        fs::write(dir.join("notes.txt"), "").unwrap();
        let (first, newest) = create(&dir).unwrap();
        drop(first);
        let logs = dated_files(&dir, "run-", ".log");
        assert_eq!(logs.len(), KEEP);
        assert_eq!(logs.last(), Some(&newest));
        assert!(dir.join("notes.txt").exists());
        let (file, again) = create(&dir).unwrap();
        assert_ne!(again, newest);
        drop(file);
        let _ = fs::remove_dir_all(&dir);
    }
}
