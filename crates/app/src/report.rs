//! The report's snapshot (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor"): what the
//! report dialog shows and sends, gathered when it opens. Text, not a zip, in the report's own English
//! (language-neutral, as the logs: DESIGN.md "Releases and reporting"):
//!
//! - the version and the time,
//! - the doctor's findings as they are now (the CLI's words),
//! - the last checkup's results and each device's baseline,
//! - the session log's last 10 minutes (and the log before it when this one is younger: a launch after a crash),
//! - the newest crash, if any: its crash file, else its entry in `logs\crashes.log`.
//!
//! **The privacy pass** runs once over the whole text, whatever its source (a file written before a fix included): the
//! user's folders, name and PC name as their variables, our exe's folder as `<exe folder>` (DESIGN.md "Diagnostics
//! bundle", privacy). The user's own words ("What happened?") are theirs: the dialog puts them over it, as typed.
//!
//! Nothing is sent from here: the dialog's "Copy" and "Send by email" do that, the user's click.

use std::path::Path;

use sidestick_core::input::DeviceId;
use sidestick_doctor::Report;

/// How far back the session log goes in a report.
pub const MINUTES: u32 = 10;
/// At most this many of the log's lines, the newest (a noisy session can't make a report too long to paste).
const MAX_LOG_LINES: usize = 400;

/// What a report gathers, read already.
#[derive(Debug, Default)]
pub struct Parts {
    /// `2026-11-25 14:02:07`.
    pub time: String,
    /// `Windows 11 25H2, build 26300.7171 · vJoy 2.2.2` (useful for triage, nothing private).
    pub system: Option<String>,
    /// The add-ons in the folder and their versions (`MSFS 1.0`); None: no add-on.
    pub addons: Option<String>,
    /// The doctor's findings in the CLI's words; `None`: no light check yet.
    pub findings: Option<String>,
    /// The session log's last minutes (`last_minutes`); `None`: no log this session.
    pub log: Option<String>,
    /// Another stretch of log, its section's title and its lines: the crash's own session up to the crash (a crash
    /// report), else the log before this one, its own last minutes, when this one is younger than that (`young`).
    pub before: Option<(String, String)>,
    /// The newest crash: where it was read from, its text.
    pub crash: Option<(String, String)>,
    /// The last checkup and each device's baseline, in English (`checkup::english`).
    pub checkup: Option<String>,
}

/// The whole snapshot, privacy pass not done yet (`build` does it).
pub fn text(parts: &Parts) -> String {
    let mut out = format!(
        "SideStick {} report, {} (local), {} {}\n",
        sidestick_core::build::describe(),
        parts.time,
        std::env::consts::OS,
        std::env::consts::ARCH,
    );
    if let Some(system) = &parts.system {
        out.push_str(&format!("{system}\n"));
    }
    if let Some(addons) = &parts.addons {
        out.push_str(&format!("add-ons: {addons}\n"));
    }
    let mut section = |title: &str, body: &str| {
        out.push_str(&format!("\n== {title}\n{}\n", body.trim_end()));
    };
    section(
        "The doctor, now",
        parts.findings.as_deref().unwrap_or("(no light check yet)"),
    );
    // Its results and each device's baseline (DESIGN.md "The checkup is the deep probes").
    section(
        "The last checkup",
        parts.checkup.as_deref().unwrap_or("(not read)"),
    );
    section(
        &format!("The session log, its last {MINUTES} minutes"),
        parts.log.as_deref().unwrap_or("(no session log)"),
    );
    if let Some((title, before)) = &parts.before {
        section(title, before);
    }
    match &parts.crash {
        Some((from, crash)) => section(&format!("The newest crash ({from})"), crash),
        None => section("The newest crash", "(none)"),
    }
    out
}

/// The log's lines of its last `minutes` before `now` (seconds since midnight, the log's `HH:MM:SS` clock), its first
/// line (the session's heading: version, date) always; a line without a time (a long note's next lines) goes with the
/// line before it. Past midnight, a line from just before it still counts (the clock has no date: a session longer
/// than a day is taken as one day). Past `max` lines, the newest, with how many were left out.
pub fn last_minutes(log: &str, now: u32, minutes: u32, max: usize) -> String {
    const DAY: u32 = 24 * 3600;
    let lines: Vec<&str> = log.lines().collect();
    let Some((heading, rest)) = lines.split_first() else {
        return String::new();
    };
    let window = minutes * 60;
    // The first line with a time inside the window: everything from there on (the log only goes forward).
    let from = rest
        .iter()
        .position(|l| clock(l).is_some_and(|t| (now + DAY - t) % DAY <= window))
        .unwrap_or(rest.len());
    let kept = &rest[from..];
    let cut = kept.len().saturating_sub(max);
    let mut out = vec![heading.to_string()];
    if from > 0 || cut > 0 {
        out.push(format!("(… {} earlier lines left out)", from + cut));
    }
    out.extend(kept[cut..].iter().map(|l| l.to_string()));
    out.join("\n")
}

/// The log began less than `minutes` before `now`: no line with a time older than that (none at all included).
pub fn young(log: &str, now: u32, minutes: u32) -> bool {
    const DAY: u32 = 24 * 3600;
    (log.lines().skip(1).find_map(clock)).is_none_or(|t| (now + DAY - t) % DAY < minutes * 60)
}

/// The session log before `current` (the newest when there's none), its last minutes counted from its own last line.
fn previous_log(dir: &Path, current: Option<&Path>) -> Option<String> {
    let mut logs = crate::crash::dated_files(dir, "run-", ".log");
    if let Some(at) = current.and_then(|c| logs.iter().position(|l| l == c)) {
        logs.truncate(at);
    }
    let log = std::fs::read_to_string(logs.pop()?).ok()?;
    let end = log.lines().rev().find_map(clock)?;
    Some(last_minutes(&log, end, MINUTES, MAX_LOG_LINES))
}

/// The crash's date and time as the files' names write it (`2026-11-25_14-02-07`): from its crash file's `time:` line
/// (the crash itself: the file's name is stamped when it's written, which can wait), else its name
/// (`crash-2026-11-25_14-02-07-01.txt`), else its `crashes.log` heading (`== 2026-11-25 14:02:07 · …`).
pub fn crash_stamp(from: &str, text: &str) -> Option<String> {
    let as_stamp = |t: &str| {
        Some(
            t.trim_start()
                .get(..19)?
                .replacen(' ', "_", 1)
                .replace(':', "-"),
        )
    };
    let time_line = text.lines().find_map(|l| l.strip_prefix("time:"));
    let stamp = match (time_line, from.strip_prefix("crash-")) {
        (Some(t), _) => as_stamp(t)?,
        (None, Some(name)) => name.get(..19)?.to_string(),
        (None, None) => as_stamp(text.lines().next()?.strip_prefix("== ")?)?,
    };
    let b = stamp.as_bytes();
    (b.len() == 19
        && b[4] == b'-'
        && b[10] == b'_'
        && clock(&stamp[11..].replace('-', ":")).is_some())
    .then_some(stamp)
}

/// The session log the crash happened in: the newest begun at or before it (`run-<stamp>-NN.log`, names sort by time),
/// a log that isn't a session's skipped (a `doctor` run in between), at most 10 looked at.
fn log_of_crash(dir: &Path, stamp: &str) -> Option<std::path::PathBuf> {
    let last = format!("run-{stamp}-99.log");
    let a_session = |l: &Path| {
        let text = std::fs::read_to_string(l).unwrap_or_default();
        let mut lines = text.lines();
        let first = lines.next().unwrap_or_default();
        !sidestick_core::last_session::Log::read(first, lines).skipped()
    };
    (crate::crash::dated_files(dir, "run-", ".log")
        .into_iter()
        .rev())
    .filter(|l| (l.file_name()).is_some_and(|n| n.to_string_lossy().as_ref() <= last.as_str()))
    .take(10)
    .find(|l| a_session(l))
}

/// The log's last `minutes` up to `at` (seconds since midnight), not after: a helper's crash leaves its session running,
/// and the lines after it would push the ones before out of the cap.
pub fn minutes_before(log: &str, at: u32, minutes: u32, max: usize) -> String {
    const DAY: u32 = 24 * 3600;
    let lines: Vec<&str> = log.lines().collect();
    let Some((heading, rest)) = lines.split_first() else {
        return String::new();
    };
    // The stretch ends at the last line inside the window before the crash (its untimed next lines with it), found
    // from the end: a session begun hours before (the app in the tray all day) mustn't end it at its first line.
    let inside = |l: &str| clock(l).is_some_and(|t| (at + DAY - t) % DAY <= minutes * 60);
    let end = match rest.iter().rposition(|l| inside(l)) {
        Some(i) => {
            i + 1
                + rest[i + 1..]
                    .iter()
                    .take_while(|l| clock(l).is_none())
                    .count()
        }
        None => 0,
    };
    let mut kept = vec![*heading];
    kept.extend(&rest[..end]);
    last_minutes(&kept.join("\n"), at, minutes, max)
}

/// A crash report's stretch of log: the crash's own session, its last minutes before the crash, when the current
/// log's window doesn't show them already (another session, or this one longer ago than the window); `Some(None)`:
/// shown already. `None`: its log isn't there any more (rotated away: the caller falls back to the age rule).
fn crash_stretch(
    logs: &Path,
    current: Option<&Path>,
    now: u32,
    stamp: &str,
) -> Option<Option<(String, String)>> {
    const DAY: u32 = 24 * 3600;
    let at = clock(&stamp[11..].replace('-', ":"))?;
    let log = log_of_crash(logs, stamp)?;
    let shown = current == Some(log.as_path()) && (now + DAY - at) % DAY <= MINUTES * 60;
    if shown {
        return Some(None);
    }
    let text = std::fs::read_to_string(&log).ok()?;
    Some(Some((
        format!("The session log of the crash, its last {MINUTES} minutes before it"),
        minutes_before(&text, at, MINUTES, MAX_LOG_LINES),
    )))
}

/// A line's `HH:MM:SS` start, in seconds since midnight.
fn clock(line: &str) -> Option<u32> {
    let t = line.get(..8)?;
    let b = t.as_bytes();
    if b[2] != b':' || b[5] != b':' {
        return None;
    }
    let n = |s: &str| s.parse::<u32>().ok();
    let (h, m, s) = (n(&t[..2])?, n(&t[3..5])?, n(&t[6..8])?);
    (h < 24 && m < 60 && s < 60).then_some(h * 3600 + m * 60 + s)
}

/// `crashes.log`'s newest entry (each starts with `== ` on a line of its own).
pub fn newest_entry(log: &str) -> Option<&str> {
    let start = match log.rfind("\n== ") {
        Some(i) => i + 1,
        None if log.starts_with("== ") => 0,
        None => return None,
    };
    let entry = log[start..].trim_end();
    // The "full" line after the last entry belongs to the file, not the crash.
    Some(
        entry
            .split("\n-- crashes.log is full")
            .next()
            .unwrap_or(entry),
    )
}

/// A crash's error, from its crash file (`error:   …`) or its `crashes.log` entry (`error: …`).
pub fn error_of(crash: &str) -> Option<String> {
    crash
        .lines()
        .find_map(|l| l.strip_prefix("error:"))
        .map(|e| e.trim().to_string())
        .filter(|e| !e.is_empty())
}

/// The add-ons in the folder, each with its version (IDEAS.md "Adding and updating an add-on", point 7).
fn addons_line() -> Option<String> {
    let found = crate::addons::found().addons;
    let line = |a: &crate::addons::Addon| {
        let name = a.file.short.as_ref().unwrap_or(&a.file.game);
        format!(
            "{name} {}",
            a.file.version.as_deref().unwrap_or("(no version)")
        )
    };
    (!found.is_empty()).then(|| found.iter().map(line).collect::<Vec<_>>().join(", "))
}

/// The snapshot, built when the dialog opens: read here, its privacy pass done. `report`: the doctor's last light
/// check; `label`: a device's name; `crash`: opened from the crash's card (the subject says so).
fn build(
    opened: u32,
    crash: bool,
    report: Option<&Report>,
    label: &dyn Fn(DeviceId) -> String,
) -> sidestick_gui::model::ReportView {
    let now = now();
    let current = crate::session_log::current();
    let read = current
        .as_ref()
        .and_then(|p| std::fs::read_to_string(p).ok());
    let log = (read.as_deref()).map(|log| last_minutes(log, now.1, MINUTES, MAX_LOG_LINES));
    // From the crash's card: the crash that card is about (the last session's), else the newest.
    let last_session = crash.then(crate::crash::last_session).flatten();
    let newest = (last_session.and_then(|file| {
        let text = std::fs::read_to_string(&file).ok()?;
        Some((file.file_name()?.to_string_lossy().to_string(), text))
    }))
    .or_else(|| newest_crash(&crate::crash::dir(), &crate::crash::crash_log()));
    let logs = crate::session_log::dir();
    // A crash's report: the crash's own session, by its stamp (picked by age, a Switch on after the relaunch sent the
    // wrong log). Else, this log began less than 10 minutes ago (a launch after a crash, a Switch on): the one before
    // it too, its own last 10 minutes.
    let stretch = match (crash, &newest) {
        (true, Some((from, text))) => crash_stamp(from, text)
            .and_then(|stamp| crash_stretch(&logs, current.as_deref(), now.1, &stamp)),
        _ => None,
    };
    // No crash's log found (rotated away, no time read): the age rule.
    let before = match stretch {
        Some(s) => s,
        None => match read.as_deref().is_none_or(|log| young(log, now.1, MINUTES)) {
            true => previous_log(&logs, current.as_deref()).map(|text| {
                let title = format!("The session log before it, its last {MINUTES} minutes");
                (title, text)
            }),
            false => None,
        },
    };
    let vjoy = report.and_then(|r| match &r.facts.vjoy {
        sidestick_doctor::facts::VjoyFacts::Ready { driver, .. } => {
            Some(sidestick_output::vjoy::version_string(*driver))
        }
        _ => None,
    });
    let parts = Parts {
        time: now.0,
        system: system_line(windows(), vjoy.as_deref()),
        addons: addons_line(),
        findings: report.map(|r| crate::doctor::listing(r, label)),
        log,
        before,
        crash: newest,
        checkup: crate::bindings::load(&crate::bindings::default_path())
            .ok()
            .map(|b| crate::checkup::english(&crate::checkup::load(), &b)),
    };
    let body = private(&text(&parts));
    let error = (parts.crash.as_ref()).and_then(|(_, c)| error_of(c));
    let (subject, short) = match crash {
        true => ("crash", error.map(|e| private(&e)).unwrap_or_default()),
        false => (
            "problem",
            report.map(crate::doctor::summary).unwrap_or_default(),
        ),
    };
    sidestick_gui::model::ReportView {
        opened,
        subject: format!("[SideStick report] {subject}"),
        short,
        body,
        to: crate::doctor::REPORT_ADDRESS.to_string(),
        copy: crate::doctor::share_outcome(sidestick_gui::model::ShareOf::Report, false),
        send: crate::doctor::share_outcome(sidestick_gui::model::ShareOf::Report, true),
    }
}

/// The snapshot the dialog shows, its outcomes left out (they're read fresh at each `view`).
static SNAPSHOT: std::sync::Mutex<Option<sidestick_gui::model::ReportView>> =
    std::sync::Mutex::new(None);

/// The dialog opened: its snapshot built now, kept for home's view.
pub fn open(opened: u32, crash: bool, report: Option<&Report>, label: &dyn Fn(DeviceId) -> String) {
    let built = build(opened, crash, report, label);
    crate::session_log::quiet(&format!(
        "gui: report gathered ({} characters)",
        built.body.len()
    ));
    *SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner()) = Some(built);
}

/// The report for home's view: the last snapshot, with how its "Copy" and "Send by email" went.
pub fn view() -> Option<std::sync::Arc<sidestick_gui::model::ReportView>> {
    let kept = SNAPSHOT.lock().unwrap_or_else(|e| e.into_inner());
    let mut view = kept.clone()?;
    view.copy = crate::doctor::share_outcome(sidestick_gui::model::ShareOf::Report, false);
    view.send = crate::doctor::share_outcome(sidestick_gui::model::ShareOf::Report, true);
    Some(std::sync::Arc::new(view))
}

/// The newest crash: its crash file, else `crashes.log`'s newest entry (crash files keep 10; the log keeps them all).
fn newest_crash(crashes: &Path, crash_log: &Path) -> Option<(String, String)> {
    let file = crate::crash::dated_files(crashes, "crash-", ".txt").pop();
    if let Some(file) = file
        && let Ok(text) = std::fs::read_to_string(&file)
    {
        let name = file.file_name()?.to_string_lossy().to_string();
        return Some((name, text));
    }
    let log = std::fs::read_to_string(crash_log).ok()?;
    let entry = newest_entry(&log)?;
    Some((crate::crash::CRASH_LOG.to_string(), entry.to_string()))
}

/// The privacy pass: the user's folders, name and PC name, and our exe's folder.
pub fn private(text: &str) -> String {
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.display().to_string()));
    let mut also: Vec<(String, &str, bool)> = (exe_dir.into_iter())
        .map(|d| (d, "<exe folder>", false))
        .collect();
    // The profile folder's 8.3 form (`C:\Users\ANNSMI~1`), as `%TEMP%` often holds it.
    let profile = std::env::var("USERPROFILE").ok();
    also.extend(short_form(profile.as_deref(), &short_path).map(|s| (s, "%USERPROFILE%", false)));
    // The PC's name, a word ("DESKTOP-ANN" is often the owner's): only in a report, the logs keep it.
    also.extend(
        std::env::var("COMPUTERNAME")
            .ok()
            .map(|n| (n, "%COMPUTERNAME%", true)),
    );
    crate::crash::hide_user_and(text, &also)
}

/// The report's system line: Windows' name, version and build, vJoy's version beside it when the doctor read it.
pub fn system_line(windows: Option<Windows>, vjoy: Option<&str>) -> Option<String> {
    let windows = windows.map(|w| {
        // Windows 11 still says "Windows 10" in its ProductName: the build tells them apart (22000 and up).
        let name = match w.build >= 22000 {
            true => "Windows 11",
            false => "Windows 10",
        };
        let version = w.version.map(|v| format!(" {v}")).unwrap_or_default();
        let ubr = w.ubr.map(|u| format!(".{u}")).unwrap_or_default();
        format!("{name}{version}, build {}{ubr}", w.build)
    });
    let vjoy = vjoy.map(|v| format!("vJoy {v}"));
    let parts: Vec<String> = windows.into_iter().chain(vjoy).collect();
    (!parts.is_empty()).then(|| parts.join(" · "))
}

/// Windows' version, as the registry says it (`CurrentVersion`: `CurrentBuild`, `UBR`, `DisplayVersion`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Windows {
    pub build: u32,
    pub ubr: Option<u32>,
    /// `25H2`.
    pub version: Option<String>,
}

fn windows() -> Option<Windows> {
    const KEY: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion";
    let build = registry(KEY, "CurrentBuild")?.string()?.parse().ok()?;
    Some(Windows {
        build,
        ubr: registry(KEY, "UBR").and_then(|v| v.dword()),
        version: registry(KEY, "DisplayVersion").and_then(|v| v.string()),
    })
}

enum RegValue {
    String(String),
    Dword(u32),
}

impl RegValue {
    fn string(self) -> Option<String> {
        match self {
            RegValue::String(s) => Some(s),
            RegValue::Dword(_) => None,
        }
    }
    fn dword(self) -> Option<u32> {
        match self {
            RegValue::Dword(d) => Some(d),
            RegValue::String(_) => None,
        }
    }
}

/// A string or DWORD value under HKEY_LOCAL_MACHINE.
fn registry(key: &str, value: &str) -> Option<RegValue> {
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_LOCAL_MACHINE, REG_DWORD, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
    };
    let key_w: Vec<u16> = key.encode_utf16().chain([0]).collect();
    let value_w: Vec<u16> = value.encode_utf16().chain([0]).collect();
    let mut buffer = vec![0u16; 256];
    let mut size = (buffer.len() * 2) as u32;
    let mut kind = 0u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key_w.as_ptr(),
            value_w.as_ptr(),
            RRF_RT_REG_SZ | RRF_RT_REG_DWORD,
            &mut kind,
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != ERROR_SUCCESS {
        return None;
    }
    if kind == REG_DWORD {
        return Some(RegValue::Dword(
            u32::from(buffer[0]) | (u32::from(buffer[1]) << 16),
        ));
    }
    let len = (size as usize / 2).saturating_sub(1);
    Some(RegValue::String(String::from_utf16_lossy(
        &buffer[..len.min(buffer.len())],
    )))
}

/// A folder's 8.3 form, when it has one of its own (not the same as the long one).
fn short_form(long: Option<&str>, short: &dyn Fn(&str) -> Option<String>) -> Option<String> {
    let long = long?;
    short(long).filter(|s| !s.eq_ignore_ascii_case(long) && !s.is_empty())
}

/// Windows' 8.3 form of a path (`GetShortPathNameW`), `None` when it can't say.
fn short_path(long: &str) -> Option<String> {
    use windows_sys::Win32::Storage::FileSystem::GetShortPathNameW;
    let wide: Vec<u16> = long.encode_utf16().chain([0]).collect();
    let mut buf = vec![0u16; 1024];
    let len = unsafe { GetShortPathNameW(wide.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
    (len > 0 && (len as usize) < buf.len()).then(|| String::from_utf16_lossy(&buf[..len as usize]))
}

/// The local date and time (`2026-11-25 14:02:07`), and the seconds since midnight.
fn now() -> (String, u32) {
    let stamp = crate::crash::stamp();
    let (date, time) = stamp.split_once('_').unwrap_or((&stamp, "00-00-00"));
    let time = time.replace('-', ":");
    let secs = clock(&time).unwrap_or(0);
    (format!("{date} {time}"), secs)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "SideStick 0.1.0 session log, 2026-11-25 13:40:00 (local), windows x86_64 ##\n\
                       13:40:00 (the window, Off)\n\
                       13:50:59 too old\n\
                       13:51:00 in\n\
                       \x20        its next line\n\
                       14:01:00 newest";

    #[test]
    fn the_last_minutes_keep_the_heading_and_a_notes_next_lines() {
        let now = 14 * 3600 + 60;
        let got = last_minutes(LOG, now, 10, 100);
        assert_eq!(
            got.lines().collect::<Vec<_>>(),
            [
                LOG.lines().next().unwrap(),
                "(… 2 earlier lines left out)",
                "13:51:00 in",
                "         its next line",
                "14:01:00 newest",
            ]
        );
        // Everything in the window: nothing said left out.
        let all = last_minutes(LOG, 13 * 3600 + 45 * 60, 60, 100);
        assert!(!all.contains("left out"), "{all}");
        assert!(all.contains("(the window, Off)"));
    }

    #[test]
    fn a_young_log_brings_the_one_before() {
        let now = 14 * 3600 + 60;
        assert!(!young(LOG, now, 10), "its first line is 21 minutes old");
        assert!(young(LOG, 13 * 3600 + 45 * 60, 10));
        assert!(young("heading only", now, 10));
        // Just after midnight, a log begun at 23:55.
        assert!(young(
            "h
23:55:00 x",
            60,
            10
        ));
        assert!(!young(
            "h
23:40:00 x",
            60,
            10
        ));
    }

    #[test]
    fn the_previous_log_is_the_one_before_the_current() {
        let dir = std::env::temp_dir().join(format!("sidestick-report-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = dir.join("run-2026-11-25_10-00-00.log");
        let mid = dir.join("run-2026-11-25_12-00-00.log");
        let cur = dir.join("run-2026-11-25_14-00-00.log");
        std::fs::write(
            &old,
            "old
10:00:00 a",
        )
        .unwrap();
        std::fs::write(
            &mid,
            "mid
11:00:00 gone
12:00:00 b
12:05:00 c",
        )
        .unwrap();
        std::fs::write(
            &cur,
            "cur
14:00:00 d",
        )
        .unwrap();
        assert_eq!(
            previous_log(&dir, Some(&cur)).as_deref(),
            Some(
                "mid
(… 1 earlier lines left out)
12:00:00 b
12:05:00 c"
            )
        );
        assert_eq!(
            previous_log(&dir, Some(&old)),
            None,
            "none before the oldest"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_last_minutes_cross_midnight_and_are_capped() {
        let log = "heading\n23:58:00 before midnight\n00:03:00 after";
        assert_eq!(
            last_minutes(log, 4 * 60, 10, 100),
            "heading\n23:58:00 before midnight\n00:03:00 after"
        );
        assert_eq!(
            last_minutes(log, 4 * 60, 10, 1),
            "heading\n(… 1 earlier lines left out)\n00:03:00 after"
        );
        // Nothing recent: the heading and how much was left out.
        assert_eq!(
            last_minutes(log, 12 * 3600, 10, 100),
            "heading\n(… 2 earlier lines left out)"
        );
        assert_eq!(last_minutes("", 0, 10, 100), "");
    }

    #[test]
    fn a_crash_is_found_in_its_own_session_by_its_stamp() {
        assert_eq!(
            crash_stamp("crash-2026-11-25_14-02-07-01.txt", "").as_deref(),
            Some("2026-11-25_14-02-07")
        );
        assert_eq!(
            crash_stamp(
                crate::crash::CRASH_LOG,
                "== 2026-11-25 14:02:07 · SideStick 0.1 · gui · thread main\nerror: x"
            )
            .as_deref(),
            Some("2026-11-25_14-02-07")
        );
        assert_eq!(crash_stamp("crashes.log", "nothing"), None);

        let dir =
            std::env::temp_dir().join(format!("sidestick-report-crash-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let crashed = dir.join("run-2026-11-25_13-00-00-01.log");
        let relaunch = dir.join("run-2026-11-25_14-05-00-01.log");
        let switch_on = dir.join("run-2026-11-25_14-06-00-01.log");
        std::fs::write(
            &crashed,
            "crashed\n13:00:00 a\n13:55:00 before\n14:02:07 crash\n14:03:00 after",
        )
        .unwrap();
        std::fs::write(&relaunch, "relaunch\n14:05:00 b").unwrap();
        std::fs::write(&switch_on, "switch on\n14:06:00 c").unwrap();
        // A Switch on after the relaunch: the age rule took the relaunch's log; the stamp finds the crash's.
        let (title, text) = crash_stretch(
            &dir,
            Some(&switch_on),
            14 * 3600 + 7 * 60,
            "2026-11-25_14-02-07",
        )
        .unwrap()
        .unwrap();
        assert!(title.contains("of the crash"), "{title}");
        assert_eq!(
            text,
            "crashed\n(… 1 earlier lines left out)\n13:55:00 before\n14:02:07 crash"
        );
        // In this session, inside the window shown already: nothing more.
        assert_eq!(
            crash_stretch(
                &dir,
                Some(&crashed),
                14 * 3600 + 5 * 60,
                "2026-11-25_14-02-07"
            ),
            Some(None)
        );
        // In this session, longer ago than the window: its stretch.
        assert!(
            crash_stretch(&dir, Some(&crashed), 15 * 3600, "2026-11-25_14-02-07")
                .is_some_and(|s| s.is_some())
        );
        // Its log rotated away: None, the caller's age rule.
        assert_eq!(
            crash_stretch(&dir, Some(&switch_on), 0, "2026-11-24_09-00-00"),
            None
        );
        // A `doctor` run between the crash's session and the crash's time: skipped.
        let doctor = dir.join("run-2026-11-25_14-00-00-01.log");
        let ended = sidestick_core::last_session::EndHow::CommandEnded.log_line();
        std::fs::write(&doctor, format!("doctor\n14:00:00 {ended}")).unwrap();
        assert_eq!(
            log_of_crash(&dir, "2026-11-25_14-02-07").as_deref(),
            Some(crashed.as_path())
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_long_sessions_crash_keeps_its_ten_minutes() {
        // Begun at 08:00, the crash at 22:00 (the app in the tray all day), its session on after it.
        let log = "heading\n08:00:00 start\n21:55:00 before\n   its next line\n22:00:00 crash\n22:05:00 after";
        assert_eq!(
            minutes_before(log, 22 * 3600, 10, 100),
            "heading\n(… 1 earlier lines left out)\n21:55:00 before\n   its next line\n22:00:00 crash"
        );
        // Nothing inside the window: the heading only.
        assert_eq!(minutes_before(log, 12 * 3600, 10, 100), "heading");
    }

    #[test]
    fn a_crash_files_time_line_wins_over_its_name() {
        let text = "SideStick 0.1 crash report\ntime:    2026-11-25 14:02:07 (local)\nerror:   x";
        assert_eq!(
            crash_stamp("crash-2026-11-25_14-02-30-01.txt", text).as_deref(),
            Some("2026-11-25_14-02-07")
        );
    }

    #[test]
    fn crashes_log_gives_its_newest_entry_without_the_full_line() {
        let log = "== 2026-11-24 · SideStick 0.1 · gui · thread main\nerror: first\n\n\
                   == 2026-11-25 · SideStick 0.1 · run · thread led\nerror: second\nat:    x.rs:1\n\n\
                   -- crashes.log is full: newer crashes are not written here.\n";
        let newest = newest_entry(log).unwrap();
        assert!(newest.starts_with("== 2026-11-25"), "{newest}");
        assert!(!newest.contains("is full"), "{newest}");
        assert_eq!(error_of(newest).as_deref(), Some("second"));
        assert_eq!(newest_entry("nothing here"), None);
        assert_eq!(
            error_of("time:    x\nerror:   index out of bounds\nat: y").as_deref(),
            Some("index out of bounds")
        );
    }

    #[test]
    fn the_snapshot_says_what_isnt_there() {
        let t = text(&Parts {
            time: "2026-11-25 14:02:07".into(),
            ..Parts::default()
        });
        assert!(t.contains("(no light check yet)"), "{t}");
        assert!(t.contains("== The last checkup\n(not read)"), "{t}");
        assert!(t.contains("(no session log)"), "{t}");
        assert!(t.contains("== The newest crash\n(none)"), "{t}");
        let t = text(&Parts {
            crash: Some(("crash-1.txt".into(), "error: boom\n".into())),
            log: Some("heading\n14:00:00 x".into()),
            findings: Some("All good\n".into()),
            ..Parts::default()
        });
        assert!(
            t.contains("== The newest crash (crash-1.txt)\nerror: boom"),
            "{t}"
        );
        assert!(t.contains("== The doctor, now\nAll good"), "{t}");
    }

    #[test]
    fn the_system_line_tells_windows_11_by_its_build() {
        let w = |build, ubr, version: Option<&str>| Windows {
            build,
            ubr,
            version: version.map(String::from),
        };
        assert_eq!(
            system_line(Some(w(26300, Some(7171), Some("25H2"))), Some("2.2.2")).as_deref(),
            Some("Windows 11 25H2, build 26300.7171 · vJoy 2.2.2")
        );
        assert_eq!(
            system_line(Some(w(19045, None, None)), None).as_deref(),
            Some("Windows 10, build 19045")
        );
        assert_eq!(
            system_line(None, Some("2.2.2")).as_deref(),
            Some("vJoy 2.2.2")
        );
        assert_eq!(system_line(None, None), None);
        // On this PC, the registry answers.
        assert!(windows().is_some_and(|w| w.build > 0));
    }

    #[test]
    fn the_profiles_short_form_is_hidden_only_when_its_own() {
        let short = |_: &str| Some(r"C:\Users\ANNSMI~1".to_string());
        let got = short_form(Some(r"C:\Users\Ann Smith"), &short);
        assert_eq!(got.as_deref(), Some(r"C:\Users\ANNSMI~1"));
        let same = |l: &str| Some(l.to_uppercase());
        assert_eq!(short_form(Some(r"C:\Users\Ann"), &same), None);
        assert_eq!(short_form(None, &short), None);
        let hidden = crate::crash::hide_user_and(
            r"temp: C:\Users\ANNSMI~1\AppData\Local\Temp\x",
            &[(got.unwrap(), "%USERPROFILE%", false)],
        );
        assert_eq!(hidden, r"temp: %USERPROFILE%\AppData\Local\Temp\x");
    }

    #[test]
    fn the_privacy_pass_hides_a_raw_crash_entry() {
        // A crashes.log entry as a file written before a fix could hold it: raw folders, the user's and the PC's names.
        let (Ok(profile), Ok(user)) = (std::env::var("USERPROFILE"), std::env::var("USERNAME"))
        else {
            return;
        };
        let raw = format!(
            "== 2026-11-25 · thread main\nerror: can't read {profile}\\AppData\\Roaming\\SideStick\\x.toml\n\
             file:  {}\\crash.txt\n  14:00:00 signed in as {user}\n",
            profile.to_uppercase()
        );
        let hidden = private(&raw);
        assert!(!hidden.contains(&profile), "{hidden}");
        assert!(
            !hidden.to_lowercase().contains(&profile.to_lowercase()),
            "{hidden}"
        );
        assert!(!hidden.contains(&format!(" {user}\n")), "{hidden}");
        assert!(hidden.contains(r"%APPDATA%\SideStick\x.toml"), "{hidden}");
        // Our exe's folder: the test's own exe is in the target folder.
        let exe = std::env::current_exe().unwrap();
        let dir = exe.parent().unwrap().display().to_string();
        let at = private(&format!("exe: {}", exe.display()));
        assert!(!at.contains(&dir), "{at}");
    }
}
