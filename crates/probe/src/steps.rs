//! The probe's pure part: its steps, the file's name and head, and what a step moved. Tested anywhere; the reading
//! is Windows' ([`crate::windows`]). In English only, like the CLI: a tool for a tester and us, not the app.

use std::time::Duration;

/// One step the console walks the tester through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Step {
    pub title: &'static str,
    /// What to do, said before Enter starts it.
    pub say: &'static str,
    /// Read this long, then on by itself; None: until Enter.
    pub timed: Option<Duration>,
    /// Unplugged and plugged back in first, then read (an absolute value or a counter: the same value back?).
    pub replug: bool,
}

/// The steps, in order (DESIGN.md "Device health", the probe; its first job: the VelocityOne's endless trim wheel,
/// EDGE_CASES H24).
pub const STEPS: [Step; 5] = [
    Step {
        title: "Hands off",
        say: "Don't touch the device: 5 seconds of readings at rest.",
        timed: Some(Duration::from_secs(5)),
        replug: false,
    },
    Step {
        title: "Slowly one way",
        say: "Turn the control slowly one way, three full turns.",
        timed: None,
        replug: false,
    },
    Step {
        title: "Slowly the other way",
        say: "Now turn it slowly the other way, three full turns.",
        timed: None,
        replug: false,
    },
    Step {
        title: "Fast spins",
        say: "A few fast spins, either way.",
        timed: None,
        replug: false,
    },
    Step {
        title: "Unplug and plug back in",
        say: "Leave the control where it is. Unplug the device, wait 3 seconds, plug it back in.",
        timed: Some(Duration::from_secs(3)),
        replug: true,
    },
];

/// The file's name: the device's USB IDs and interface, then the time (`probe-10F5-7001-MI00-2026-12-10_11-02-03.txt`).
pub fn file_name(vid: u16, pid: u16, interface: Option<u8>, stamp: &str) -> String {
    let mi = interface.map_or(String::new(), |n| format!("-MI{n:02X}"));
    format!("probe-{vid:04X}-{pid:04X}{mi}-{stamp}.txt")
}

/// The file's first lines: who wrote it and the device. Nothing personal: no serial, no path, no user name.
pub fn file_head(
    version: &str,
    product: &str,
    vid: u16,
    pid: u16,
    interface: Option<u8>,
) -> String {
    let mi = interface.map_or("one interface".to_string(), |n| format!("MI_{n:02X}"));
    format!(
        "# sidestick-probe {version}: one device's raw readings, step by step\n\
         # device {product} · USB vendor {vid:04X} · product {pid:04X} · {mi}\n"
    )
}

/// A step's line in the file, before its readings.
pub fn step_line(n: usize, step: &Step) -> String {
    format!("# step {n} of {}: {}\n", STEPS.len(), step.title)
}

/// What one axis did in a step: its lowest and highest raw value, and how many times it changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Span {
    pub seen: Option<(u32, u32)>,
    pub last: Option<u32>,
    pub changes: u32,
}

impl Span {
    pub fn push(&mut self, raw: u32) {
        self.seen = Some(match self.seen {
            Some((lo, hi)) => (lo.min(raw), hi.max(raw)),
            None => (raw, raw),
        });
        if self.last.is_some_and(|l| l != raw) {
            self.changes += 1;
        }
        self.last = Some(raw);
    }
}

/// What a step moved, for the console: each axis that changed, its range and changes ("Moved: Z 0 .. 4095, 1203
/// changes"), or that nothing did.
pub fn moved(names: &[String], spans: &[Span]) -> String {
    let parts: Vec<String> = (names.iter().zip(spans))
        .filter(|(_, s)| s.changes > 0)
        .filter_map(|(name, s)| {
            let (lo, hi) = s.seen?;
            Some(format!("{name} {lo} .. {hi}, {} changes", s.changes))
        })
        .collect();
    match parts.is_empty() {
        true => "Nothing moved.".into(),
        false => format!("Moved: {}.", parts.join("; ")),
    }
}

/// "1 axis", "7 axes".
pub fn counted(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// What to do when HidHide hides `hidden` game controllers from this exe (`exe`, its path as the user knows it).
/// `listed`: whether HidHide's list has this exe, when we could read it (added in
/// HidHide's window but not saved, a plain "add it" sends the user in circles).
pub fn hidden_message(hidden: usize, exe: &str, listed: Option<bool>) -> String {
    let what = match hidden {
        1 => "1 game controller is hidden".to_string(),
        n => format!("{n} game controllers are hidden"),
    };
    match listed {
        Some(true) => format!(
            "{what} from this program, though it's on HidHide's list. Close HidHide's window, then start this \
             program again."
        ),
        Some(false) => format!(
            "{what} from this program by HidHide, and it isn't on HidHide's list yet. Open HidHide, add this program \
             on its Applications tab, close HidHide's window, then start this program again:\n  {exe}"
        ),
        None => format!(
            "{what} from this program by HidHide. To see them, open HidHide, add this program on its Applications \
             tab, close HidHide's window, then start this program again:\n  {exe}"
        ),
    }
}

/// A UTC time as the file's stamp (`2026-12-10_11-02-03`), from seconds since 1970 (the civil date by Howard Hinnant's
/// days-to-date algorithm: no time crate for one line).
pub fn stamp(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let secs = unix % 86_400;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year}-{month:02}-{day:02}_{:02}-{:02}-{:02}",
        secs / 3_600,
        secs % 3_600 / 60,
        secs % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_says_the_device_and_nothing_personal() {
        assert_eq!(
            file_name(0x10F5, 0x7001, Some(0), "2026-12-10_11-02-03"),
            "probe-10F5-7001-MI00-2026-12-10_11-02-03.txt"
        );
        assert_eq!(
            file_name(0x4098, 0xBF0F, None, "x"),
            "probe-4098-BF0F-x.txt"
        );
        let head = file_head("0.4.0", "VelocityOne Flight", 0x10F5, 0x7001, Some(0));
        assert_eq!(
            head,
            "# sidestick-probe 0.4.0: one device's raw readings, step by step\n\
             # device VelocityOne Flight · USB vendor 10F5 · product 7001 · MI_00\n"
        );
        assert_eq!(step_line(2, &STEPS[1]), "# step 2 of 5: Slowly one way\n");
    }

    #[test]
    fn the_steps_end_with_the_replug() {
        assert!(STEPS[0].timed.is_some(), "hands off ends by itself");
        assert!(STEPS[1..4].iter().all(|s| s.timed.is_none() && !s.replug));
        assert!(STEPS[4].replug && STEPS[4].timed.is_some());
    }

    #[test]
    fn a_step_says_what_moved() {
        let names = vec!["X".to_string(), "Z".to_string()];
        let mut x = Span::default();
        x.push(512);
        x.push(512);
        let mut z = Span::default();
        for v in [4000, 4095, 0, 12] {
            z.push(v);
        }
        assert_eq!(moved(&names, &[x, z]), "Moved: Z 0 .. 4095, 3 changes.");
        assert_eq!(moved(&names, &[x, Span::default()]), "Nothing moved.");
    }

    #[test]
    fn counts_and_hidhide_said_plainly() {
        assert_eq!(counted(1, "axis", "axes"), "1 axis");
        assert_eq!(counted(0, "hat", "hats"), "0 hats");
        assert_eq!(counted(7, "axis", "axes"), "7 axes");
        let exe = r"C:\probe\sidestick-probe.exe";
        let not_listed = hidden_message(5, exe, Some(false));
        assert!(not_listed.starts_with("5 game controllers are hidden"));
        assert!(not_listed.contains("isn't on HidHide's list yet") && not_listed.ends_with(exe));
        let listed = hidden_message(1, exe, Some(true));
        assert!(listed.starts_with("1 game controller is hidden") && !listed.contains(exe));
        assert!(hidden_message(2, exe, None).ends_with(exe));
    }

    #[test]
    fn a_stamp_from_unix_time() {
        assert_eq!(stamp(0), "1970-01-01_00-00-00");
        // 2026-12-10 11:02:03 UTC.
        assert_eq!(stamp(1_796_900_523), "2026-12-10_11-02-03");
        // A leap day.
        assert_eq!(stamp(951_782_400), "2000-02-29_00-00-00");
    }
}
