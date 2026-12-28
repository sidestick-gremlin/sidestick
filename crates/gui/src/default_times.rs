//! This PC's default times in use (DESIGN.md "Default times"), one for the whole process as the language
//! ([`crate::i18n::set_language`]): the editors show them faint, the controller's lines say them and the engine follows them.
//! The app sets them at launch, at each Switch on and as the settings change them.

use std::sync::RwLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use sidestick_core::times::{TimeOf, Times};

/// None: the app's own.
static NOW: RwLock<Option<Times>> = RwLock::new(None);
/// How many times they changed.
static CHANGES: AtomicU64 = AtomicU64::new(0);

pub fn now() -> Times {
    let now = NOW.read().unwrap_or_else(|e| e.into_inner());
    now.unwrap_or_default()
}

/// One of them.
pub fn of(time: TimeOf) -> Duration {
    now().get(time)
}

pub fn set(times: Times) {
    let mut now = NOW.write().unwrap_or_else(|e| e.into_inner());
    if now.replace(times).unwrap_or_default() != times {
        CHANGES.fetch_add(1, Ordering::Release);
    }
}

/// How many times they changed: the engine reads it at each update, the times themselves only when it moved.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Acquire)
}

/// Whether a time is typed and shown in seconds (a wait on LEDs, a strip's part…) rather than in milliseconds.
pub fn in_seconds(time: TimeOf) -> bool {
    matches!(
        time,
        TimeOf::LedWait
            | TimeOf::Strip
            | TimeOf::SlowBlink
            | TimeOf::FastBlink
            | TimeOf::StartScreen
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The only test that sets them: the others run beside it and read the app's own.
    #[test]
    fn setting_the_same_times_again_is_no_change() {
        let before = changes();
        set(Times::default());
        assert_eq!(changes(), before);
        assert_eq!(now(), Times::default());
    }
}
