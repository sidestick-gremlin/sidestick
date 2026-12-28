//! The last session, read once at start (DESIGN.md "The doctor" point 9, step 5): how its session log ended and
//! whether it left a crash file not seen, for the doctor's "What happened" block and its Last session line.
//!
//! - Two small reads per log at start (its first line and its tail), never on the input path.
//! - The walk back skips this session's own log (no end line yet: it would read as a power cut) and the logs that
//!   aren't a session's (a second copy, another command), at most [`WALK`] of them.
//! - Read once: "Got it" marks it seen for this session (a gray note), the next start reads the next log.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use sidestick_core::last_session::{Log, what_happened};
use sidestick_core::setup::LastSession;

/// How many logs the walk back reads at most (twenty `doctor` runs must not mean twenty reads).
const WALK: usize = 10;
/// How much of a log's end is read: its end line and its last stop are among its last lines.
const TAIL: u64 = 64 * 1024;
/// How much of its start is read for its first line.
const HEAD: usize = 1024;

/// The last session, as found at start: `None` until looked at.
static FOUND: Mutex<Option<Option<LastSession>>> = Mutex::new(None);

/// What the last session left (`None`: it ended normally, or it was shown already), read the first time.
pub fn get() -> Option<LastSession> {
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    *found.get_or_insert_with(read)
}

/// "Got it" on the "What happened" block, a gray note for the rest of this session. `live`: this session's stop's
/// block, every crash file so far counted as seen (Switch on's own mark: a helper crashed twice); else the last
/// session's, only its own crash file.
pub fn seen(live: bool) {
    match live {
        true => crate::crash::resolve_all(),
        false => crate::crash::resolve_last_session(),
    }
    let mut found = FOUND.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(Some(last)) = found.as_mut() {
        last.seen = true;
    }
}

fn read() -> Option<LastSession> {
    let crash = crate::crash::last_session();
    let more = match &crash {
        Some(_) => crate::crash::unseen_count().saturating_sub(1),
        None => 0,
    };
    let current = crate::session_log::current();
    // Another copy lives (this is `doctor` or `run` beside the window): the newest log is likely its own, still open,
    // with no end line yet: no walk back, only the crash part.
    let log = match sidestick_gui::single::another_runs() {
        true => None,
        false => last_log(&crate::session_log::dir(), current.as_deref()),
    };
    LastSession::of(what_happened(log.as_ref(), crash.is_some()), more)
}

/// The newest session's log before this one's, read: the logs that aren't a session's skipped.
fn last_log(dir: &Path, current: Option<&Path>) -> Option<Log> {
    let mut logs: Vec<PathBuf> = crate::crash::dated_files(dir, "run-", ".log");
    // By when each was last written, its name to break a tie: a name is the local time at its start, which a clock
    // change (the autumn's hour back, a corrected clock) can put out of order.
    let modified = |p: &PathBuf| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    logs.sort_by_cached_key(|p| (modified(p), p.clone()));
    (logs.iter().rev())
        .filter(|p| Some(p.as_path()) != current)
        .take(WALK)
        .filter_map(|p| read_log(p).ok())
        .find(|log| !log.skipped())
}

/// A log from its first line and its tail.
fn read_log(path: &Path) -> std::io::Result<Log> {
    let mut file = File::open(path)?;
    let mut head = vec![0; HEAD];
    let n = file.read(&mut head)?;
    head.truncate(n);
    let head = String::from_utf8_lossy(&head);
    let first = head.lines().next().unwrap_or_default().to_string();
    let len = file.metadata()?.len();
    file.seek(SeekFrom::Start(len.saturating_sub(TAIL)))?;
    let mut tail = Vec::new();
    file.read_to_end(&mut tail)?;
    let tail = String::from_utf8_lossy(&tail);
    Ok(Log::read(&first, tail.lines()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::last_session::EndHow;
    use sidestick_core::notice::StopCause;

    fn header() -> String {
        format!(
            "SideStick 0.1.0 session log, 2026-11-25 10:00:00 (local), windows x86_64 {}",
            sidestick_core::last_session::HEADER_MARK
        )
    }

    #[test]
    fn the_walk_back_skips_this_session_and_the_commands() {
        let dir = std::env::temp_dir().join(format!("sidestick-last-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let write = |name: &str, lines: &[String]| {
            let path = dir.join(name);
            std::fs::write(&path, lines.join("\n")).unwrap();
            path
        };
        let h = header();
        // The session before: it stopped by itself (vJoy), no end line.
        write(
            "run-2026-11-25_10-00-00-01.log",
            &[
                h.clone(),
                "10:00:01 hello".into(),
                format!("10:00:02 {}", StopCause::VJoyWrite.log_line()),
            ],
        );
        // A `doctor` run after it: skipped.
        write(
            "run-2026-11-25_10-05-00-01.log",
            &[h.clone(), EndHow::CommandEnded.log_line()],
        );
        // This session's own log: no end line yet, never read.
        let current = write("run-2026-11-25_10-10-00-01.log", std::slice::from_ref(&h));
        let log = last_log(&dir, Some(&current)).unwrap();
        assert_eq!(log.stop, Some(Some(StopCause::VJoyWrite)));
        assert_eq!(log.end, None);
        assert!(log.marked);
        // Without the current one skipped, it would read as a session ended badly.
        let own = last_log(&dir, None).unwrap();
        assert_eq!((own.end, own.stop), (None, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_log_is_read_by_its_first_line_and_its_tail() {
        let dir = std::env::temp_dir().join(format!("sidestick-tail-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let mut lines = vec![header()];
        lines.extend((0..20_000).map(|i| format!("10:00:01 status line {i}")));
        lines.push(format!("10:30:00 {}", EndHow::Quit.log_line()));
        std::fs::write(dir.join("run-2026-11-25_10-00-00-01.log"), lines.join("\n")).unwrap();
        let log = last_log(&dir, None).unwrap();
        assert!(log.marked);
        assert_eq!(log.end, Some(Some(EndHow::Quit)));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
