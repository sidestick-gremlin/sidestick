//! The sim's own life, written down (IDEAS.md "The MSFS add-on, its first step", point 3): every event, state and line
//! the add-on gets or writes, to `%TEMP%\sidestick-msfs.log`, so we learn what the sim says and when. **Temporary**: it
//! goes once we know enough.

use std::fs::{File, OpenOptions};
use std::io::Write;
use std::time::Instant;

/// The log file, opened once (appended to: one run after another).
#[derive(Debug)]
pub struct Log {
    file: Option<File>,
    start: Instant,
}

impl Log {
    /// Opens `%TEMP%\sidestick-msfs.log`; a log that can't be opened writes nowhere (never stops the add-on).
    pub fn open() -> Self {
        let path = std::env::temp_dir().join("sidestick-msfs.log");
        let file = OpenOptions::new().create(true).append(true).open(path).ok();
        let mut log = Self {
            file,
            start: Instant::now(),
        };
        log.line(&format!(
            "--- started, version {}",
            env!("CARGO_PKG_VERSION")
        ));
        log
    }

    /// One line, its time since the start before it.
    pub fn line(&mut self, text: &str) {
        let t = self.start.elapsed().as_secs_f64();
        if let Some(f) = &mut self.file {
            let _ = writeln!(f, "{t:10.3} {text}");
        }
    }
}
