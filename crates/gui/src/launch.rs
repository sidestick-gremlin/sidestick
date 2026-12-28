//! Where a launch spends its time (it can be very slow while a game runs): each step of the GUI's launch with its time
//! since the launch started, until the GUI is filled. On
//! the console and in a file (`logs\launches.log`, the last [`KEEP`] launches), so a launch from the shortcut is
//! recorded too. The CLI's English, never shown in the window. Thread-safe: the controller and the window both mark.

use std::io::Write;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

/// How many launches the file keeps.
pub const KEEP: usize = 50;
/// What starts a launch's block in the file.
const HEAD: &str = "== launch ";

static START: OnceLock<Instant> = OnceLock::new();
static DONE: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// The launch starts now (the first call only). `file`: where launches are kept, with this launch's first line
/// (its date and time); the oldest launches past [`KEEP`] go.
pub fn start(file: Option<(PathBuf, String)>) {
    if START.get().is_some() {
        return;
    }
    START.get_or_init(Instant::now);
    let Some((path, when)) = file else {
        return;
    };
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut text = last_launches(&old, KEEP - 1);
    text.push_str(&format!("{HEAD}{when}\n"));
    if std::fs::write(&path, text).is_ok()
        && let Ok(mut f) = FILE.lock()
    {
        *f = Some(path);
    }
}

/// The last `n` launches of the file's text, whole.
pub fn last_launches(text: &str, n: usize) -> String {
    let starts: Vec<usize> = text.match_indices(HEAD).map(|(i, _)| i).collect();
    match starts.len().checked_sub(n) {
        Some(skip) if skip > 0 => text[starts[skip]..].to_string(),
        _ => text.to_string(),
    }
}

/// One step done: "launch: <what> at 1234 ms". Nothing once [`done`] was called, or before [`start`].
pub fn mark(what: &str) {
    if DONE.load(Ordering::Relaxed) {
        return;
    }
    let Some(start) = START.get() else {
        return;
    };
    let line = format!("{what} at {} ms", start.elapsed().as_millis());
    crate::eprint_safe!("launch: {line}");
    if let Ok(f) = FILE.lock()
        && let Some(path) = f.as_ref()
        && let Ok(mut file) = std::fs::OpenOptions::new().append(true).open(path)
    {
        let _ = writeln!(file, "{line}");
    }
}

/// The GUI is filled: the last mark, then quiet.
pub fn done(what: &str) {
    mark(what);
    DONE.store(true, Ordering::Relaxed);
}

/// [`mark`], the first time only (a step seen on every frame).
pub fn once(what: &'static str) {
    static SEEN: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let first = SEEN.lock().is_ok_and(|mut seen| {
        let new = !seen.contains(&what);
        if new {
            seen.push(what);
        }
        new
    });
    if first {
        mark(what);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_keeps_the_last_launches_whole() {
        let text = "== launch 1\na at 1 ms\n== launch 2\nb at 2 ms\n== launch 3\nc at 3 ms\n";
        assert_eq!(
            last_launches(text, 2),
            "== launch 2\nb at 2 ms\n== launch 3\nc at 3 ms\n"
        );
        assert_eq!(last_launches(text, 5), text);
        assert_eq!(last_launches("", 2), "");
    }
}
