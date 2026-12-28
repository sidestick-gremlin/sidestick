//! How long a wait, a step or a hold may be: one range per kind, checked when a file is read and used by the editors
//! (waits are signals, not holds). A value outside refuses the file with its message, never a silent rewrite.

use std::ops::RangeInclusive;

/// An LED wait or an LED sequence's step: 0.1 s to 1 min.
pub const LED_WAIT_MS: RangeInclusive<u64> = 100..=60_000;

/// A macro's wait: 10 ms to 1 min (recording caps a gap at 1 min too).
pub const MACRO_WAIT_MS: RangeInclusive<u64> = 10..=60_000;

/// A macro's repeat, how often: up to 6 min (a timer, not a wait).
pub const REPEAT_EVERY_MS: RangeInclusive<u64> = 10..=360_000;

/// A tap's hold in a macro: from 30 ms (a game reading keys once a frame can miss a shorter one) to 10 s.
pub const TAP_HOLD_MS: RangeInclusive<u64> = 30..=10_000;

/// How long a strip's part stays after its last change (the Screen action): 0.5 s to 1 min.
pub const STRIP_MS: RangeInclusive<u64> = 500..=60_000;

/// `ms` in `range`, or the file's message: "`wait_ms` goes from 100 to 60000".
pub fn check(key: &str, ms: u64, range: &RangeInclusive<u64>) -> Result<u64, String> {
    if range.contains(&ms) {
        Ok(ms)
    } else {
        Err(format!(
            "`{key}` goes from {} to {}",
            range.start(),
            range.end()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checks_both_ends() {
        assert_eq!(check("wait_ms", 100, &LED_WAIT_MS), Ok(100));
        assert_eq!(check("wait_ms", 60_000, &LED_WAIT_MS), Ok(60_000));
        assert_eq!(
            check("wait_ms", 99, &LED_WAIT_MS),
            Err("`wait_ms` goes from 100 to 60000".to_string())
        );
        assert!(check("hold_ms", 29, &TAP_HOLD_MS).is_err());
        assert!(check("repeat_ms", 360_001, &REPEAT_EVERY_MS).is_err());
    }
}
