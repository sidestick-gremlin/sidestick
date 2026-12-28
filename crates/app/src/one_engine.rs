//! One engine per PC (EDGE_CASES E4): two engines on the same devices would send every key and click twice and both
//! feed vJoy and the LEDs. The engine (the window's or `run`'s) takes a named Windows mutex while it's On; a second one
//! finds it taken and refuses to switch on, saying which one runs.
//!
//! The mutex is the truth: Windows drops it when its process ends, a crash included, so nothing stays stuck. A small
//! file beside the profiles says who holds it, for the refusal's words only (a stale one is harmless).

use std::path::PathBuf;

use windows_sys::Win32::Foundation::{CloseHandle, ERROR_ALREADY_EXISTS, GetLastError, HANDLE};
use windows_sys::Win32::System::Threading::CreateMutexW;

/// Per logon session: one user's engines.
const NAME: &str = "Local\\SideStick-engine";

/// Held while the engine is On; let go when dropped (Off, the end of `run`, a panic unwinding).
pub struct Held {
    handle: HANDLE,
    file: PathBuf,
}

// The handle is only closed, from whichever thread drops it.
unsafe impl Send for Held {}

impl Drop for Held {
    fn drop(&mut self) {
        if !self.handle.is_null() {
            // SAFETY: our own handle, closed once.
            unsafe { CloseHandle(self.handle) };
            let _ = std::fs::remove_file(&self.file);
        }
    }
}

/// Which engine asks: the window's, or `run` in a terminal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Who {
    Window,
    Terminal,
}

/// Takes the PC's one engine, or says which one already runs.
pub fn take(who: Who) -> Result<Held, String> {
    take_named(NAME, who, who_file())
}

fn take_named(mutex: &str, who: Who, file: PathBuf) -> Result<Held, String> {
    let name: Vec<u16> = mutex.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a valid, NUL-terminated name; no security attributes; not owned (only its existence counts).
    let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
    if handle.is_null() {
        // Can't tell: never block the user on it.
        return Ok(Held { handle, file });
    }
    // SAFETY: read right after the call that set it.
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // SAFETY: our own handle to the other engine's mutex, closed at once.
        unsafe { CloseHandle(handle) };
        return Err(refusal(std::fs::read_to_string(&file).ok().as_deref()));
    }
    let _ = std::fs::write(&file, word(who));
    Ok(Held { handle, file })
}

fn word(who: Who) -> &'static str {
    match who {
        Who::Window => "window",
        Who::Terminal => "terminal",
    }
}

/// The refusal, in the CLI's English (as the engine's other start errors).
fn refusal(holder: Option<&str>) -> String {
    let which = match holder.map(str::trim) {
        Some("window") => "the window is On",
        Some("terminal") => "`run` is On in a terminal",
        _ => "another SideStick is On",
    };
    format!("only one engine per PC: {which}; switch it off first (two would send every key twice)")
}

fn who_file() -> PathBuf {
    crate::profiles::app_dir().join("engine-on.txt")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_refusal_names_who_runs() {
        assert!(refusal(Some("window\n")).contains("the window is On"));
        assert!(refusal(Some("terminal")).contains("`run` is On in a terminal"));
        assert!(refusal(None).contains("another SideStick is On"));
    }

    #[test]
    fn a_second_engine_is_refused_until_the_first_lets_go() {
        // A mutex and a file of the test's own: never the real engine's (it may be On while tests run).
        let mutex = format!("Local\\SideStick-engine-test-{}", std::process::id());
        let file =
            std::env::temp_dir().join(format!("sidestick-engine-test-{}.txt", std::process::id()));
        let first = take_named(&mutex, Who::Terminal, file.clone()).expect("free at first");
        let refused = take_named(&mutex, Who::Window, file.clone())
            .err()
            .expect("taken");
        assert!(refused.contains("`run` is On in a terminal"), "{refused}");
        drop(first);
        assert!(!file.exists(), "its file goes with it");
        drop(take_named(&mutex, Who::Window, file).expect("free again once let go"));
    }
}
