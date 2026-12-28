//! Which of the calibration's captures to keep (`%APPDATA%\SideStick\captures`, DESIGN.md "Device health"): per
//! device, **the first and the last two full** ones, and the last two partial ones newer than those. The first is the
//! only record of the device new once a recalibration replaces its baseline; the last two so a bad recalibration doesn't
//! overwrite the last good one. A partial one ("Capture again" for the axes ticked) never pushes out a full one: it
//! counts only while newer than the newest full one, and a full one finished deletes every older partial one. Pure: the
//! app reads the folder and deletes what this says.
//!
//! A capture is `capture-<date>.csv` (`-2`, `-3`... for more in the same second); its first line names the device
//! (`# device <id>`, our ID: twins never mix), then [`MARKED`], then [`ONLY`] for a partial one, then
//! `ms,move,axis,value`. Finished: it reached its results, marked by a last line [`RESULTS`]. A file from before the
//! mark (no [`MARKED`] line) counts as finished once it reached the fourth move; one without [`ONLY`] counts as full.
//! One left halfway (a capture stopped, a touch, the app closed) is deleted once a newer one of its device is
//! finished. Never deleted: a file whose name or device can't be read, another device's, one newer than the one just
//! finished.

use std::cmp::Ordering;

/// A capture's second line: it says it's finished by a last line [`RESULTS`].
pub const MARKED: &str = "# finished once it ends with \"# results\"";
/// A capture's last line once it reached its results.
pub const RESULTS: &str = "# results";
/// A partial capture's third line, the axes ticked after it (`# only the axes Rx,Ry`): every axis is in its rows, but
/// only these were moved.
pub const ONLY: &str = "# only the axes ";

/// A capture file, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureFile {
    pub name: String,
    /// From its first line; None if unreadable.
    pub device: Option<String>,
    pub finished: bool,
    /// Every axis moved (no [`ONLY`] line).
    pub full: bool,
}

/// The device a capture's first line names.
pub fn device(first_line: &str) -> Option<String> {
    let d = first_line.strip_prefix("# device ")?.trim();
    (!d.is_empty()).then(|| d.to_string())
}

impl CaptureFile {
    /// From its name and content.
    pub fn read(name: &str, content: &str) -> Self {
        let lines = || content.lines().map(str::trim_end);
        let finished = if lines().any(|l| l == MARKED) {
            lines().any(|l| l == RESULTS)
        } else {
            lines().any(|l| !l.starts_with('#') && l.split(',').nth(1) == Some("4"))
        };
        CaptureFile {
            name: name.to_string(),
            device: lines().next().and_then(device),
            finished,
            full: !lines().any(|l| l.starts_with(ONLY)),
        }
    }
}

/// The order of a capture's name: its date, then its number in that second (`-10` after `-2`). None: not a capture.
pub fn order(name: &str) -> Option<(&str, u32)> {
    let rest = name.strip_prefix("capture-")?.strip_suffix(".csv")?;
    // `2026-12-10_14-36-42` is 19 characters; a number may follow.
    let (date, n) = (rest.get(..19)?, rest.get(19..)?);
    let n = match n {
        "" => 1,
        n => n.strip_prefix('-')?.parse().ok()?,
    };
    date.bytes()
        .all(|b| b.is_ascii_digit() || b == b'-' || b == b'_')
        .then_some((date, n))
}

/// The files to delete once `current` (of `device`) is finished. `files` may hold anything in the folder.
pub fn to_delete(files: &[CaptureFile], device: &str, current: &str) -> Vec<String> {
    let Some(now) = order(current) else {
        return Vec::new();
    };
    let mut mine: Vec<(&CaptureFile, (&str, u32))> = files
        .iter()
        .filter(|f| f.device.as_deref() == Some(device) && f.name != current)
        .filter_map(|f| order(&f.name).map(|o| (f, o)))
        .filter(|(_, o)| o.cmp(&now) == Ordering::Less)
        .collect();
    mine.sort_by(|a, b| a.1.cmp(&b.1));
    // `current` last, as read (finished: it just reached its results); not among the files, it counts as full.
    let now_full = (files.iter())
        .find(|f| f.name == current)
        .is_none_or(|f| f.full);
    let mut all: Vec<(&str, bool)> = (mine.iter())
        .filter(|(f, _)| f.finished)
        .map(|(f, _)| (f.name.as_str(), f.full))
        .collect();
    all.push((current, now_full));
    let full: Vec<&str> = (all.iter()).filter(|f| f.1).map(|f| f.0).collect();
    // Partial ones count only after the newest full one.
    let after = all.iter().rposition(|f| f.1).map_or(0, |i| i + 1);
    let partial: Vec<&str> = all[after..].iter().map(|f| f.0).collect();
    let mut kept: Vec<&str> = full.first().copied().into_iter().collect();
    kept.extend(&full[full.len().saturating_sub(2)..]);
    kept.extend(&partial[partial.len().saturating_sub(2)..]);
    mine.iter()
        .map(|(f, _)| f.name.as_str())
        .filter(|n| !kept.contains(n))
        .map(String::from)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, device: Option<&str>, finished: bool) -> CaptureFile {
        CaptureFile {
            name: name.into(),
            device: device.map(String::from),
            finished,
            full: true,
        }
    }

    fn partial(name: &str) -> CaptureFile {
        CaptureFile {
            full: false,
            ..file(name, Some("dev"), true)
        }
    }

    #[test]
    fn a_capture_is_read_from_its_first_line_and_its_moves() {
        let done =
            "# device 7f3a\nms,move,axis,value\n10,1,X,0.5\n# hands off again: try 2\n90,4,X,0.1\n";
        assert_eq!(
            CaptureFile::read("capture-2026-12-10_14-36-42.csv", done),
            file("capture-2026-12-10_14-36-42.csv", Some("7f3a"), true)
        );
        let halfway = "# device 7f3a\nms,move,axis,value\n10,1,X,0.5\n20,3,X,0.4\n";
        assert!(!CaptureFile::read("c", halfway).finished);
        // Marked: finished by its results only, a stop during the fourth move isn't.
        let marked = format!("# device 7f3a\n{MARKED}\nms,move,axis,value\n90,4,X,0.1\n");
        assert!(!CaptureFile::read("c", &marked).finished);
        assert!(CaptureFile::read("c", &format!("{marked}{RESULTS}\n")).finished);
        // Windows' line ends.
        assert!(
            CaptureFile::read("c", &format!("{marked}{RESULTS}\n").replace('\n', "\r\n")).finished
        );
        assert_eq!(CaptureFile::read("c", "ms,move\n1,4,X,0").device, None);
        assert_eq!(CaptureFile::read("c", "").device, None);
    }

    #[test]
    fn names_are_ordered_by_date_then_number() {
        assert_eq!(
            order("capture-2026-12-10_14-36-42.csv"),
            Some(("2026-12-10_14-36-42", 1))
        );
        assert!(
            order("capture-2026-12-10_14-36-42-10.csv")
                > order("capture-2026-12-10_14-36-42-2.csv")
        );
        assert!(
            order("capture-2026-12-10_14-36-42.csv") < order("capture-2026-12-10_14-36-42-2.csv")
        );
        for not in [
            "capture-2026.csv",
            "capture-2026-12-10_14-36-42-x.csv",
            "a.csv",
            "capture-2026-12-10_14-36-42.toml",
        ] {
            assert_eq!(order(not), None, "{not}");
        }
    }

    #[test]
    fn the_first_and_the_last_two_are_kept() {
        let d = Some("dev");
        let files = [
            file("capture-2026-11-01_10-00-00.csv", d, true),
            file("capture-2026-11-02_10-00-00.csv", d, true),
            file("capture-2026-11-03_10-00-00.csv", d, true),
            file("capture-2026-11-04_10-00-00.csv", d, true),
            file("capture-2026-11-05_10-00-00.csv", d, true),
        ];
        assert_eq!(
            to_delete(&files, "dev", "capture-2026-11-05_10-00-00.csv"),
            [
                "capture-2026-11-02_10-00-00.csv",
                "capture-2026-11-03_10-00-00.csv"
            ]
        );
        // Fewer than four: nothing.
        assert!(to_delete(&files[..3], "dev", "capture-2026-11-03_10-00-00.csv").is_empty());
    }

    #[test]
    fn halfway_captures_go_and_never_count_as_one_of_the_last_two() {
        let d = Some("dev");
        let files = [
            file("capture-2026-11-01_10-00-00.csv", d, false),
            file("capture-2026-11-02_10-00-00.csv", d, true),
            file("capture-2026-11-03_10-00-00.csv", d, true),
            file("capture-2026-11-04_10-00-00.csv", d, true),
            file("capture-2026-11-05_10-00-00.csv", d, false),
            file("capture-2026-11-06_10-00-00.csv", d, true),
        ];
        assert_eq!(
            to_delete(&files, "dev", "capture-2026-11-06_10-00-00.csv"),
            [
                "capture-2026-11-01_10-00-00.csv",
                "capture-2026-11-03_10-00-00.csv",
                "capture-2026-11-05_10-00-00.csv"
            ]
        );
    }

    #[test]
    fn a_partial_capture_is_read_from_its_only_line() {
        let only = format!("# device 7f3a\n{MARKED}\n{ONLY}Rx,Ry\nms,move,axis,value\n{RESULTS}\n");
        let f = CaptureFile::read("c", &only);
        assert!(f.finished && !f.full);
        // Before the mark, and marked without it: full.
        assert!(CaptureFile::read("c", "# device 7f3a\nms,move,axis,value\n1,4,X,0\n").full);
        assert!(CaptureFile::read("c", &format!("# device d\n{MARKED}\n{RESULTS}\n")).full);
    }

    #[test]
    fn partial_ones_never_push_out_the_last_full_one() {
        // Two full, then two "Capture again" for one axis.
        let d = Some("dev");
        let files = [
            file("capture-2026-11-01_10-00-00.csv", d, true),
            file("capture-2026-11-02_10-00-00.csv", d, true),
            partial("capture-2026-11-03_10-00-00.csv"),
            partial("capture-2026-11-04_10-00-00.csv"),
        ];
        assert!(to_delete(&files, "dev", "capture-2026-11-04_10-00-00.csv").is_empty());
        // A third partial one: the oldest partial goes, never a full one.
        let mut more = files.to_vec();
        more.push(partial("capture-2026-11-05_10-00-00.csv"));
        assert_eq!(
            to_delete(&more, "dev", "capture-2026-11-05_10-00-00.csv"),
            ["capture-2026-11-03_10-00-00.csv"]
        );
        // A full one finished: every older partial one goes, the first and the last two full stay.
        more.push(file("capture-2026-11-06_10-00-00.csv", d, true));
        assert_eq!(
            to_delete(&more, "dev", "capture-2026-11-06_10-00-00.csv"),
            [
                "capture-2026-11-03_10-00-00.csv",
                "capture-2026-11-04_10-00-00.csv",
                "capture-2026-11-05_10-00-00.csv"
            ]
        );
    }

    #[test]
    fn partial_ones_alone_keep_their_last_two() {
        let files = [
            partial("capture-2026-11-01_10-00-00.csv"),
            partial("capture-2026-11-02_10-00-00.csv"),
            file("capture-2026-11-03_10-00-00.csv", Some("dev"), false),
            partial("capture-2026-11-04_10-00-00.csv"),
        ];
        assert_eq!(
            to_delete(&files, "dev", "capture-2026-11-04_10-00-00.csv"),
            [
                "capture-2026-11-01_10-00-00.csv",
                "capture-2026-11-03_10-00-00.csv"
            ]
        );
    }

    #[test]
    fn other_devices_unreadable_files_and_newer_ones_stay() {
        let files = [
            file("capture-2026-11-01_10-00-00.csv", Some("dev"), true),
            file("capture-2026-11-02_10-00-00.csv", Some("twin"), true),
            file("capture-2026-11-03_10-00-00.csv", None, true),
            file("capture-2026-11-04_10-00-00.csv", Some("dev"), true),
            file("notes.csv", Some("dev"), true),
            file("capture-2026-11-05_10-00-00.csv", Some("dev"), true),
            // Newer than the one just finished (a clock put back): not ours to judge.
            file("capture-2026-11-09_10-00-00.csv", Some("dev"), false),
        ];
        assert!(to_delete(&files, "dev", "capture-2026-11-05_10-00-00.csv").is_empty());
        assert!(to_delete(&files, "dev", "not-a-capture.csv").is_empty());
    }
}
