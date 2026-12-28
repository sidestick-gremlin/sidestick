//! How the last session ended (DESIGN.md "The doctor" point 9, step 5): the session log's typed lines, written by
//! the app, read back at the next start, never parsed from English.
//!
//! - Every process that opens a session log ends it with one `ended: <how>` line ([`EndHow`]), its last step (or at
//!   once when Windows ends the session).
//! - A stop by itself left a `stopped: <token>` line ([`StopCause`]).
//! - The log's first line carries [`HEADER_MARK`]: a log without it was written before end lines existed, and is
//!   never read as "didn't end normally".
//!
//! [`what_happened`] turns the last log and an unseen crash file into what the next start shows.

use crate::notice::StopCause;

/// In a session log's first line: this log ends with an end line when its session ends normally.
pub const HEADER_MARK: &str = "(ends logged)";

/// A stop by itself was dealt with in its own session (switched On again, or "Got it" on its block): a power cut after
/// it is case 3, not the stop again. Stable, never renamed once released.
pub const RESUMED_LINE: &str = "resumed";

/// How a session ended normally, or how the app gave up: the `ended:` line's token.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndHow {
    /// The tray dot's Quit.
    Quit,
    /// The window closed (its ✕, the quit question's Quit).
    WindowClosed,
    /// Windows ended the session (a logoff, a shutdown): written at once, before the switch off.
    SessionEnd,
    /// A second copy refused (a `run` while the window's engine runs): this log says nothing of the session before.
    SecondCopy,
    /// The app stopped itself, to be safe: the window crashed too often, or no window could open.
    GaveUp,
    /// A terminal's `run` ended its way (Ctrl+C, `--seconds`, a closed console, a failure or a stop, each said in its
    /// console).
    RunEnded,
    /// Another command that opened a log (`doctor`): not a session, its log says nothing of the one before (the
    /// reader takes the one before).
    CommandEnded,
}

impl EndHow {
    /// What starts the session log's end line: `ended: <token>`.
    pub const LOG_PREFIX: &'static str = "ended: ";

    // A new way to end: its token, and a place in `ALL` (the token tests only see what's listed there).
    /// Every way, for the tests.
    pub const ALL: [EndHow; 7] = [
        EndHow::Quit,
        EndHow::WindowClosed,
        EndHow::SessionEnd,
        EndHow::SecondCopy,
        EndHow::GaveUp,
        EndHow::RunEnded,
        EndHow::CommandEnded,
    ];

    /// The way's name in the session log, stable across versions: never renamed once released, only added to.
    pub fn token(self) -> &'static str {
        match self {
            Self::Quit => "quit",
            Self::WindowClosed => "window_closed",
            Self::SessionEnd => "session_end",
            Self::SecondCopy => "second_copy",
            Self::GaveUp => "gave_up",
            Self::RunEnded => "run_ended",
            Self::CommandEnded => "command_ended",
        }
    }

    /// The way a token names; `None` for one this version doesn't know (a newer version's).
    pub fn from_token(token: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|h| h.token() == token)
    }

    /// The session log's end line (without its time).
    pub fn log_line(self) -> String {
        format!("{}{}", Self::LOG_PREFIX, self.token())
    }

    /// A log line's text read back: `None` when it isn't an end line, `Some(None)` for a way this version doesn't
    /// know (still an end: the session ended).
    pub fn from_log_line(text: &str) -> Option<Option<Self>> {
        let token = text.strip_prefix(Self::LOG_PREFIX)?;
        Some(Self::from_token(token.trim()))
    }
}

/// What a session log says of its end.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Log {
    /// Its first line has [`HEADER_MARK`]: written by a version that writes end lines.
    pub marked: bool,
    /// Its end line, the last one (`Some(None)`: a way this version doesn't know).
    pub end: Option<Option<EndHow>>,
    /// Its last stop line (`Some(None)`: a cause this version doesn't know).
    pub stop: Option<Option<StopCause>>,
}

impl Log {
    /// A log read from its first line and its tail's lines (each `12:00:01 text`, or text alone). The end line need
    /// not be the last line: the switch off's lines follow a session end's.
    pub fn read<'a>(first: &str, tail: impl IntoIterator<Item = &'a str>) -> Self {
        let mut log = Self {
            marked: first.contains(HEADER_MARK),
            ..Self::default()
        };
        for line in tail {
            let text = text_of(line);
            if let Some(end) = EndHow::from_log_line(text) {
                log.end = Some(end);
            } else if let Some(stop) = StopCause::from_log_line(text) {
                log.stop = Some(stop);
            } else if text == RESUMED_LINE {
                // Its stop was dealt with: only a later one counts.
                log.stop = None;
            }
        }
        log
    }

    /// Not a session's log (a second copy, another command): it says nothing of the session before it, the reader
    /// takes the one before.
    pub fn skipped(&self) -> bool {
        matches!(
            self.end,
            Some(Some(EndHow::SecondCopy | EndHow::CommandEnded))
        )
    }
}

/// A log line's text, its time (`12:00:01 `) taken off.
fn text_of(line: &str) -> &str {
    let line = line.trim_end();
    match line.split_once(' ') {
        Some((time, rest))
            if time.len() == 8
                && time.bytes().enumerate().all(|(i, b)| {
                    if i == 2 || i == 5 {
                        b == b':'
                    } else {
                        b.is_ascii_digit()
                    }
                }) =>
        {
            rest
        }
        _ => line,
    }
}

/// What the next start shows of the last session (DESIGN.md "The doctor" point 9, step 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WhatHappened {
    /// It ended normally, or what happened was already shown.
    Nothing,
    /// Case 1, a crash file not seen yet: the window opens with the block. `cause`: a stop's cause left beside it
    /// (a helper crashed twice), whose words the block shows (the stop's cause wins); `None`:
    /// "Something went wrong".
    Crashed { cause: Option<StopCause> },
    /// Case 2 not shown yet: it stopped by itself and the app ended right after (or gave up). `None`: a cause this
    /// version doesn't know, or none written ("Something went wrong").
    Stopped(Option<StopCause>),
    /// Case 3: no end line and nothing crashed (the PC restarted, lost power, a blue screen): a gray note, no window.
    EndedBadly,
}

/// What the last session's log (`None`: no log, or every one skipped) and an unseen crash file say.
/// - **A crash wins**: an unseen crash file is case 1 only, never also case 3.
/// - **A stop comes back only if nothing showed it**: its log ends with `ended: gave_up` or has no end line; a stop
///   seen in its own session (the window Off with its cause, a terminal) followed by a normal end isn't shown again.
/// - A log written before end lines existed is never case 3.
pub fn what_happened(log: Option<&Log>, crash_unseen: bool) -> WhatHappened {
    let stop = log.and_then(|l| l.stop);
    if crash_unseen {
        // The stop's words only for a stop that is a crash (a helper crashing twice): a vJoy stop beside an
        // older crash file says nothing of that crash.
        let cause = stop
            .flatten()
            .filter(|c| matches!(c, StopCause::HelperTwice(_) | StopCause::WindowCrashes));
        return WhatHappened::Crashed { cause };
    }
    let Some(log) = log.filter(|l| l.marked) else {
        return WhatHappened::Nothing;
    };
    match log.end {
        Some(Some(EndHow::GaveUp)) => WhatHappened::Stopped(stop.flatten()),
        Some(_) => WhatHappened::Nothing,
        None => match stop {
            Some(cause) => WhatHappened::Stopped(cause),
            None => WhatHappened::EndedBadly,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::notice::Helper;

    const HEADER: &str =
        "SideStick 0.4.0 session log, 2026-11-23 13:39:56 (local), windows x86_64 (ends logged)";
    const OLD_HEADER: &str =
        "SideStick 0.4.0 session log, 2026-11-23 13:39:56 (local), windows x86_64";

    #[test]
    fn end_tokens_are_unique_and_read_back() {
        let mut seen = std::collections::BTreeSet::new();
        for how in EndHow::ALL {
            assert!(seen.insert(how.token()), "{how:?}'s token twice");
            assert_eq!(EndHow::from_log_line(&how.log_line()), Some(Some(how)));
        }
    }

    #[test]
    fn end_tokens_stay_as_released() {
        let tokens: Vec<_> = EndHow::ALL.iter().map(|h| h.token()).collect();
        assert_eq!(
            tokens,
            [
                "quit",
                "window_closed",
                "session_end",
                "second_copy",
                "gave_up",
                "run_ended",
                "command_ended"
            ]
        );
    }

    #[test]
    fn a_log_reads_its_end_and_stop_wherever_they_are() {
        let log = Log::read(
            HEADER,
            [
                "13:40:02 RED FLAG: the LED thread crashed, restarted",
                "13:40:03 RED FLAG: run stopped: the LED thread crashed twice within 60 s: stopped, to be safe",
                "13:40:03 stopped: leds_twice",
                "13:41:00 Windows is ending the session: switching off",
                "13:41:00 ended: session_end",
                "13:41:01 Stopped: vJoy outputs back to neutral and released.\r",
            ],
        );
        assert!(log.marked);
        assert_eq!(log.end, Some(Some(EndHow::SessionEnd)));
        assert_eq!(log.stop, Some(Some(StopCause::HelperTwice(Helper::Leds))));
        // Without a time too, and an unknown way still counts as an end.
        let log = Log::read(HEADER, ["ended: something_new"]);
        assert_eq!(log.end, Some(None));
        // A line that only looks like one is not.
        let log = Log::read(HEADER, ["13:40:03 RED FLAG: run stopped: ended: quit"]);
        assert_eq!(
            log,
            Log {
                marked: true,
                ..Log::default()
            }
        );
        assert!(!Log::read(OLD_HEADER, []).marked);
    }

    #[test]
    fn a_stop_dealt_with_then_a_power_cut_is_case_3() {
        let stop = StopCause::VJoyWrite.log_line();
        let log = Log::read(
            HEADER,
            [format!("13:00:00 {stop}").as_str(), "13:01:00 resumed"],
        );
        assert_eq!(log.stop, None);
        assert_eq!(what_happened(Some(&log), false), WhatHappened::EndedBadly);
        // A stop after it counts again.
        let again = Log::read(
            HEADER,
            [
                format!("13:00:00 {stop}").as_str(),
                "13:01:00 resumed",
                format!("13:02:00 {stop}").as_str(),
            ],
        );
        assert_eq!(
            what_happened(Some(&again), false),
            WhatHappened::Stopped(Some(StopCause::VJoyWrite))
        );
        // An old log, no resumed line: as before.
        let old = Log::read(HEADER, [format!("13:00:00 {stop}").as_str()]);
        assert_eq!(
            what_happened(Some(&old), false),
            WhatHappened::Stopped(Some(StopCause::VJoyWrite))
        );
    }

    #[test]
    fn a_second_copys_log_is_skipped() {
        assert!(Log::read(HEADER, ["13:00:00 ended: second_copy"]).skipped());
        assert!(Log::read(HEADER, ["13:00:00 ended: command_ended"]).skipped());
        assert!(!Log::read(HEADER, ["13:00:00 ended: run_ended"]).skipped());
        assert!(!Log::read(HEADER, ["13:00:00 ended: quit"]).skipped());
        assert!(!Log::read(HEADER, []).skipped());
    }

    fn log(end: Option<EndHow>, stop: Option<StopCause>) -> Log {
        Log {
            marked: true,
            end: end.map(Some),
            stop: stop.map(Some),
        }
    }

    #[test]
    fn what_the_next_start_shows() {
        use WhatHappened::*;
        let leds = StopCause::HelperTwice(Helper::Leds);
        let cases = [
            // A normal end, whichever way: nothing.
            (Some(log(Some(EndHow::Quit), None)), false, Nothing),
            (Some(log(Some(EndHow::WindowClosed), None)), false, Nothing),
            (Some(log(Some(EndHow::SessionEnd), None)), false, Nothing),
            (Some(log(Some(EndHow::RunEnded), None)), false, Nothing),
            // No end line, nothing crashed: case 3.
            (Some(log(None, None)), false, EndedBadly),
            // A crash wins over case 3, and its block takes a stop's cause beside it.
            (Some(log(None, None)), true, Crashed { cause: None }),
            (
                Some(log(None, Some(leds))),
                true,
                Crashed { cause: Some(leds) },
            ),
            (
                Some(log(Some(EndHow::Quit), Some(leds))),
                true,
                Crashed { cause: Some(leds) },
            ),
            // A stop shown in its own session, then a normal end: not again.
            (Some(log(Some(EndHow::Quit), Some(leds))), false, Nothing),
            (
                Some(log(Some(EndHow::RunEnded), Some(StopCause::VJoyWrite))),
                false,
                Nothing,
            ),
            // A stop that isn't a crash beside a crash file: the crash's own words.
            (
                Some(log(None, Some(StopCause::VJoyWrite))),
                true,
                Crashed { cause: None },
            ),
            (
                Some(log(Some(EndHow::GaveUp), Some(StopCause::WindowWontOpen))),
                true,
                Crashed { cause: None },
            ),
            (
                Some(log(Some(EndHow::GaveUp), Some(StopCause::WindowCrashes))),
                true,
                Crashed {
                    cause: Some(StopCause::WindowCrashes),
                },
            ),
            // A stop nothing showed: the app gave up, or ended right after.
            (
                Some(log(Some(EndHow::GaveUp), Some(StopCause::WindowCrashes))),
                false,
                Stopped(Some(StopCause::WindowCrashes)),
            ),
            (Some(log(Some(EndHow::GaveUp), None)), false, Stopped(None)),
            (Some(log(None, Some(leds))), false, Stopped(Some(leds))),
            // No log at all.
            (None, false, Nothing),
            (None, true, Crashed { cause: None }),
        ];
        for (log, crash, want) in cases {
            assert_eq!(
                what_happened(log.as_ref(), crash),
                want,
                "{log:?}, crash {crash}"
            );
        }
    }

    #[test]
    fn unknown_tokens_never_make_a_block_of_their_own() {
        // An end this version doesn't know: ended. A stop it doesn't know: "Something went wrong".
        let newer = Log {
            marked: true,
            end: Some(None),
            stop: None,
        };
        assert_eq!(what_happened(Some(&newer), false), WhatHappened::Nothing);
        let unknown_stop = Log {
            marked: true,
            end: None,
            stop: Some(None),
        };
        assert_eq!(
            what_happened(Some(&unknown_stop), false),
            WhatHappened::Stopped(None)
        );
    }

    #[test]
    fn an_old_log_is_never_case_3() {
        let old = Log::read(OLD_HEADER, ["13:00:00 Switched on in 39 ms"]);
        assert_eq!(what_happened(Some(&old), false), WhatHappened::Nothing);
        // Its crash still counts.
        assert_eq!(
            what_happened(Some(&old), true),
            WhatHappened::Crashed { cause: None }
        );
    }
}
