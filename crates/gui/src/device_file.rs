//! The device's file and its stethoscope, worded (DESIGN.md "Live health, its first case", points 5 to 10; sketch
//! `docs/gui/device-file-first-build.html`): the stethoscope's look and hover line, the issues' cards, the "Now" rows
//! and the history. Pure, tested anywhere; home draws them.

use sidestick_core::input::Axis;
use sidestick_core::level::Level;
use sidestick_doctor::health::{Issue, IssueState, Stethoscope, Switch};

use crate::i18n::Words;
use crate::model::CardHealth;

/// The stethoscope on a card: its kind, its color, its hover line.
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    pub kind: Stethoscope,
    /// Gray (no baseline, or crossed out: ignored), green or yellow (point 5: orange at most, never yet).
    pub level: Level,
    pub hover: String,
}

/// One issue's card: four parts (point 5), its switch.
#[derive(Debug, Clone, PartialEq)]
pub struct IssueCard {
    pub axis: Axis,
    pub state: IssueState,
    /// Where its three-way switch stands (`None`: the middle).
    pub switch: Option<Switch>,
    pub title: String,
    /// "· treated", "· ignored, not counted from now on", … (empty when open).
    pub tag: String,
    pub issue: String,
    pub treatment: String,
    pub cause: String,
    pub fix: String,
}

/// One line of the history: its date (empty: a run of clean sessions, or the running one's), its text, quiet (gray).
#[derive(Debug, Clone, PartialEq)]
pub struct HistoryLine {
    pub date: String,
    pub text: String,
    pub quiet: bool,
}

/// The whole file.
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub scope: Scope,
    /// "healthy", "1 to look at", "no baseline yet", "ignored".
    pub summary: String,
    /// Not calibrated (and not ignored): the "No baseline yet" box.
    pub no_baseline: bool,
    pub issues: Vec<IssueCard>,
    pub now: Vec<(String, String)>,
    pub history: Vec<HistoryLine>,
    pub ignored: bool,
}

fn t(w: &Words, key: &str, args: &[(&str, &str)]) -> String {
    w.get(&format!("file.{key}"), args)
}

/// A counted one ("1 session", "3 sessions"): `{n}` filled.
fn tc(w: &Words, key: &str, n: u32, args: &[(&str, &str)]) -> String {
    w.count(&format!("file.{key}"), n as usize, args)
}

fn axis_name(axis: Axis) -> String {
    format!("{axis:?}")
}

/// The longest a big jump waits with "Filter spikes" on, in whole ms rounded up (two ticks and the margin, point 4;
/// 7.67 ms at 300 Hz says 8).
fn hold_ms(health: &CardHealth) -> u64 {
    let tick = sidestick_core::health::tick_of(health.baseline.as_ref().and_then(|b| b.rate));
    let hold = tick * sidestick_core::health::TICKS_HELD + sidestick_core::health::HOLD_MARGIN;
    (hold.as_secs_f64() * 1000.0 - 1e-9).ceil() as u64
}

/// The report row: the tick while moving (point 10), "not measured yet" without a rate (never the 8 ms fallback).
fn reports(w: &Words, health: &CardHealth) -> String {
    match health.baseline.as_ref().and_then(|b| b.rate) {
        Some(hz) => {
            let tick = sidestick_core::health::tick_of(Some(hz));
            let ms = tick.as_secs_f64() * 1000.0;
            let ms = w.number(ms, if ms.fract() == 0.0 { 0 } else { 1 });
            t(w, "reports_every", &[("ms", &ms)])
        }
        None => t(w, "not_measured", &[]),
    }
}

/// The stethoscope (point 5).
pub fn scope(w: &Words, health: &CardHealth) -> Scope {
    let kind = health.unit.stethoscope(health.watched);
    let issues = health.unit.issues();
    let (level, hover) = match kind {
        Stethoscope::Ignored => (Level::Gray, t(w, "hover_ignored", &[])),
        Stethoscope::NoBaseline => (Level::Gray, t(w, "hover_no_baseline", &[])),
        Stethoscope::Look => {
            let open: Vec<String> = (issues.iter().filter(|i| i.state.is_open()))
                .map(|i| match i.state {
                    IssueState::ReadsThrough => {
                        t(w, "title_reads_through", &[("axis", &axis_name(i.axis))])
                    }
                    _ => t(w, "title_spikes", &[("axis", &axis_name(i.axis))]),
                })
                .collect();
            (
                Level::Yellow,
                tc(
                    w,
                    "hover_look",
                    open.len() as u32,
                    &[("issues", &w.list(&open))],
                ),
            )
        }
        Stethoscope::Healthy => {
            let treated = (issues.iter())
                .filter(|i| i.state == IssueState::Treated)
                .count();
            let ignored = (issues.iter())
                .filter(|i| i.state == IssueState::Ignored)
                .count();
            let mut parts = Vec::new();
            if treated > 0 {
                parts.push(tc(w, "n_treated", treated as u32, &[]));
            }
            if ignored > 0 {
                parts.push(tc(w, "n_ignored", ignored as u32, &[]));
            }
            if parts.is_empty() {
                parts.push(reports(w, health));
            }
            (
                Level::Green,
                t(w, "hover_healthy", &[("more", &parts.join(", "))]),
            )
        }
    };
    Scope { kind, level, hover }
}

/// Where the running session's or the last session's count is said: "this session", "in its last session".
fn when(w: &Words, health: &CardHealth) -> String {
    match health.live {
        true => t(w, "this_session", &[]),
        false => t(w, "last_session", &[]),
    }
}

fn issue_card(w: &Words, health: &CardHealth, brand: Option<&str>, i: &Issue) -> IssueCard {
    let axis = axis_name(i.axis);
    let switch = health.unit.switches.get(&i.axis).copied();
    let since = (health.unit.since.get(&i.axis)).map_or(String::new(), |at| day(at));
    let when = when(w, health);
    let issue = if i.last.caught > 0 {
        tc(w, "spikes_issue", i.last.caught, &[("when", &when)])
    } else {
        // Spiky in an older session, none in the last one.
        t(
            w,
            "spikes_issue_before",
            &[("most", &w.number(f64::from(i.most), 0)), ("when", &when)],
        )
    };
    let hold = hold_ms(health).to_string();
    let treatment = match i.state {
        IssueState::Treated => t(
            w,
            "treated",
            &[
                ("since", &since),
                ("n", &w.number(f64::from(i.last.dropped), 0)),
                ("when", &when),
            ],
        ),
        IssueState::ReadsThrough => t(
            w,
            "reads_through",
            &[
                ("since", &since),
                ("n", &w.number(f64::from(i.last.dropped), 0)),
                ("through", &w.number(f64::from(i.last.got_through), 0)),
                ("when", &when),
            ],
        ),
        IssueState::Open | IssueState::Ignored => t(w, "treat_how", &[("ms", &hold)]),
    };
    let tag = match i.state {
        IssueState::Open => String::new(),
        IssueState::Treated => t(w, "tag_treated", &[]),
        IssueState::ReadsThrough => t(w, "tag_reads_through", &[]),
        IssueState::Ignored => t(w, "tag_ignored", &[]),
    };
    // What we know per brand (point 5): a WarBRD, a Virpil grip's Hall-effect firmware.
    let (cause, fix) = match brand {
        Some("Virpil") => (t(w, "cause_virpil", &[]), t(w, "fix_virpil", &[])),
        _ => (t(w, "cause_unknown", &[]), t(w, "fix_unknown", &[])),
    };
    IssueCard {
        axis: i.axis,
        state: i.state,
        switch,
        title: t(w, "title_spikes", &[("axis", &axis)]),
        tag,
        issue,
        treatment,
        cause,
        fix,
    }
}

/// The date part of a time ("2026-11-27 18:40" → "2026-11-27").
fn day(at: &str) -> String {
    at.split_whitespace().next().unwrap_or("").to_string()
}

/// The history (point 8): the kept sessions newest first, only those with spikes said, each run of clean ones in one
/// quiet line; the switches moved and the calibration, at their dates.
fn history(w: &Words, health: &CardHealth) -> Vec<HistoryLine> {
    // (sort key, line): newest first by time; a run of clean sessions keyed by its newest.
    let mut lines: Vec<(String, HistoryLine)> = Vec::new();
    let mut clean: Option<(String, usize)> = None;
    let flush = |clean: &mut Option<(String, usize)>, lines: &mut Vec<(String, HistoryLine)>| {
        if let Some((key, n)) = clean.take() {
            lines.push((
                key,
                HistoryLine {
                    date: String::new(),
                    text: tc(w, "clean_sessions", n as u32, &[]),
                    quiet: true,
                },
            ));
        }
    };
    for (n, s) in health.unit.sessions.iter().enumerate() {
        let running = health.live && n == 0;
        // The running session sorts first whatever the clock.
        let key = if running {
            "9999".to_string()
        } else {
            s.at.clone()
        };
        let spiky: Vec<String> = (s.spikes.iter())
            .filter(|(_, c)| c.caught > 0)
            .map(|(&a, c)| tc(w, "sent_spikes", c.caught, &[("axis", &axis_name(a))]))
            .collect();
        if spiky.is_empty() {
            match &mut clean {
                Some((_, count)) => *count += 1,
                None => clean = Some((key, 1)),
            }
            continue;
        }
        flush(&mut clean, &mut lines);
        lines.push((
            key,
            HistoryLine {
                date: match running {
                    true => t(w, "now_date", &[]),
                    false => day(&s.at),
                },
                text: w.list(&spiky),
                quiet: false,
            },
        ));
    }
    flush(&mut clean, &mut lines);
    for (axis, at) in &health.unit.since {
        let key = match health.unit.switches.get(axis) {
            Some(Switch::Treat) => "history_treat",
            Some(Switch::Ignore) => "history_ignore",
            None => continue,
        };
        // Kept with its time ("2026-11-27 20:11"); one kept with its date only sorts above that day's sessions.
        let sort = match at.contains(' ') {
            true => at.clone(),
            false => format!("{at} 99:99"),
        };
        lines.push((
            sort,
            HistoryLine {
                date: day(at),
                text: t(w, key, &[("axis", &axis_name(*axis))]),
                quiet: false,
            },
        ));
    }
    if let Some(at) = health.baseline.as_ref().and_then(|b| b.calibrated.as_ref()) {
        lines.push((
            at.clone(),
            HistoryLine {
                date: day(at),
                text: t(w, "calibrated", &[]),
                quiet: false,
            },
        ));
    }
    // Newest first; the same key keeps its order (a session before the switch of its day).
    lines.sort_by(|a, b| b.0.cmp(&a.0));
    lines.into_iter().map(|(_, l)| l).collect()
}

/// The "Now" rows (point 9): what the calibration, the checkup and the dropouts already know.
fn now_rows(w: &Words, health: &CardHealth) -> Vec<(String, String)> {
    let mut rows = Vec::new();
    let calibrated = health.baseline.as_ref().and_then(|b| b.calibrated.as_ref());
    rows.push((
        t(w, "row_calibration", &[]),
        match (health.watched, calibrated) {
            (true, Some(at)) => t(w, "calibration_done", &[("date", &day(at))]),
            (true, None) => t(w, "calibration_done_undated", &[]),
            (false, _) => t(w, "calibration_not_done", &[]),
        },
    ));
    rows.push((t(w, "row_reports", &[]), reports(w, health)));
    // Noise at rest: the noisiest axis at its calibration (raw noise is half the spread on -1 … 1: × 50 = % of the
    // travel), and the last checkup's of that axis when it measured one.
    let pct = |n: f64| w.number(n * 50.0, 2);
    if let Some(b) = &health.baseline
        && let Some((axis, then)) = (b.noise.iter()).max_by(|x, y| x.1.total_cmp(y.1))
    {
        // A checkup older than the calibration measured the device before its new reference: not "now" (as `drift`).
        let now = (health.checked.as_ref())
            .filter(|(_, at)| b.calibrated.as_deref().is_some_and(|c| at.as_str() >= c))
            .and_then(|(d, _)| d.noise.get(axis));
        let said = match now {
            Some(is) => t(
                w,
                "noise_now_then",
                &[("now", &pct(*is)), ("then", &pct(*then))],
            ),
            None => t(w, "noise_then", &[("then", &pct(*then))]),
        };
        rows.push((t(w, "row_noise", &[]), said));
    }
    rows.push((
        t(w, "row_connection", &[]),
        match health.dropouts {
            0 => t(w, "no_dropout", &[]),
            n => tc(w, "dropouts", n, &[]),
        },
    ));
    rows
}

/// The device's file. `brand`: its maker, when known (the supposed cause and the fix).
pub fn file(w: &Words, health: &CardHealth, brand: Option<&str>) -> File {
    let scope = scope(w, health);
    let issues: Vec<IssueCard> = (health.unit.issues().iter())
        .map(|i| issue_card(w, health, brand, i))
        .collect();
    let open = issues.iter().filter(|i| i.state.is_open()).count();
    let summary = match scope.kind {
        Stethoscope::Ignored => t(w, "summary_ignored", &[]),
        Stethoscope::NoBaseline => t(w, "summary_no_baseline", &[]),
        Stethoscope::Look => tc(w, "summary_look", open as u32, &[]),
        Stethoscope::Healthy => t(w, "summary_healthy", &[]),
    };
    let ignored = health.unit.ignored;
    File {
        no_baseline: !ignored && !health.watched,
        // Ignored: nothing is checked, its issues aren't shown (the sketch's view 7).
        issues: if ignored { Vec::new() } else { issues },
        now: now_rows(w, health),
        history: history(w, health),
        scope,
        summary,
        ignored,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Words;
    use sidestick_core::health::SpikeCounts;
    use sidestick_doctor::checkup::Baseline;
    use sidestick_doctor::health::Session;

    fn w() -> Words {
        Words::english()
    }

    fn session(at: &str, caught: u32, got_through: u32) -> Session {
        Session {
            at: at.into(),
            spikes: [(
                Axis::Ry,
                SpikeCounts {
                    caught,
                    dropped: caught - got_through,
                    got_through,
                    at_end: caught,
                },
            )]
            .into(),
        }
    }

    fn warbrd() -> CardHealth {
        let mut h = CardHealth {
            watched: true,
            baseline: Some(Baseline {
                calibrated: Some("2026-11-20 21:00".into()),
                rate: Some(500),
                noise: [(Axis::Ry, 0.006)].into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        h.unit.session_ended(session("2026-11-25 20:00", 7, 0));
        h.unit.session_ended(Session {
            at: "2026-11-26 10:00".into(),
            ..Default::default()
        });
        h.unit.session_ended(session("2026-11-26 21:00", 14, 0));
        h
    }

    #[test]
    fn an_open_issue_is_yellow_and_proposes_the_filter() {
        let w = w();
        let f = file(&w, &warbrd(), Some("Virpil"));
        assert_eq!(f.scope.kind, Stethoscope::Look);
        assert_eq!(f.scope.level, Level::Yellow);
        assert_eq!(f.issues.len(), 1);
        let i = &f.issues[0];
        assert_eq!(i.title, "Ry sends spikes");
        assert!(i.issue.starts_with("14 in its last session"), "{}", i.issue);
        assert!(i.treatment.contains("5 ms at most"), "{}", i.treatment);
        assert!(i.cause.contains("Hall-effect"), "{}", i.cause);
        assert_eq!(f.summary, "1 to look at");
    }

    #[test]
    fn treated_then_reading_through() {
        let w = w();
        let mut h = warbrd();
        h.unit
            .set_switch(Axis::Ry, Some(Switch::Treat), "2026-11-26");
        let f = file(&w, &h, Some("Virpil"));
        assert_eq!(f.scope.level, Level::Green);
        assert_eq!(f.scope.hover, "Healthy · 1 treated");
        assert!(f.issues[0].treatment.contains("on since 2026-11-26"));
        h.unit.session_ended(session("2026-11-27 18:00", 12, 3));
        let f = file(&w, &h, Some("Virpil"));
        assert_eq!(f.scope.level, Level::Yellow);
        assert!(
            f.issues[0].treatment.contains("3 got through"),
            "{}",
            f.issues[0].treatment
        );
        assert_eq!(f.issues[0].switch, Some(Switch::Treat));
    }

    #[test]
    fn a_spiky_old_session_and_a_clean_last_one() {
        let w = w();
        let mut h = warbrd();
        h.unit.session_ended(Session {
            at: "2026-11-27 18:00".into(),
            ..Default::default()
        });
        let f = file(&w, &h, None);
        let i = &f.issues[0];
        assert!(i.issue.contains("14"), "{}", i.issue);
        assert!(i.issue.contains("none in its last session"), "{}", i.issue);
        assert!(i.cause.contains("guess"), "{}", i.cause);
    }

    #[test]
    fn the_history_collapses_clean_runs_newest_first() {
        let w = w();
        let f = file(&w, &warbrd(), None);
        let texts: Vec<_> = f
            .history
            .iter()
            .map(|l| (l.date.as_str(), l.text.as_str()))
            .collect();
        assert_eq!(
            texts,
            [
                ("2026-11-26", "Ry sent 14 spikes"),
                ("", "1 session with no issue"),
                ("2026-11-25", "Ry sent 7 spikes"),
                ("2026-11-20", "Calibrated"),
            ]
        );
    }

    #[test]
    fn a_switch_sorts_by_its_time_and_a_date_alone_above_its_day() {
        let w = w();
        let mut h = warbrd();
        h.unit
            .set_switch(Axis::Ry, Some(Switch::Treat), "2026-11-26 22:00");
        let texts: Vec<_> = file(&w, &h, None)
            .history
            .into_iter()
            .map(|l| l.text)
            .collect();
        assert_eq!(texts[0], "Filter spikes on for Ry", "{texts:?}");
        // A real file: a date alone, the day's session below it.
        h.unit
            .set_switch(Axis::Ry, Some(Switch::Treat), "2026-11-26");
        let f = file(&w, &h, None);
        assert_eq!(f.history[0].text, "Filter spikes on for Ry");
        assert_eq!(f.history[0].date, "2026-11-26");
        assert!(f.issues[0].treatment.contains("on since 2026-11-26"));
    }

    #[test]
    fn the_running_session_comes_first() {
        let w = w();
        let mut h = warbrd();
        h.unit.session_ended(session("", 3, 0));
        h.live = true;
        let f = file(&w, &h, None);
        assert_eq!(f.history[0].date, "Now");
        assert!(
            f.issues[0].issue.starts_with("3 this session"),
            "{}",
            f.issues[0].issue
        );
    }

    #[test]
    fn the_now_rows() {
        let w = w();
        let mut h = warbrd();
        h.dropouts = 2;
        let rows = file(&w, &h, None).now;
        assert_eq!(rows[0].1, "done 2026-11-20");
        assert_eq!(rows[1].1, "every 2 ms while moving");
        assert_eq!(rows[2].1, "±0.30 % at calibration");
        assert_eq!(rows[3].1, "2 dropouts this session");
        h.baseline = None;
        h.watched = false;
        let f = file(&w, &h, None);
        assert_eq!(f.now[1].1, "not measured yet");
        assert!(f.no_baseline);
        assert_eq!(f.scope.level, Level::Gray);
    }

    #[test]
    fn the_hold_rounds_up_and_a_stale_checkup_isnt_now() {
        let w = w();
        let mut h = warbrd();
        if let Some(b) = &mut h.baseline {
            b.rate = Some(300);
        }
        let f = file(&w, &h, None);
        assert!(
            f.issues[0].treatment.contains("8 ms at most"),
            "{}",
            f.issues[0].treatment
        );
        let checkup = |at: &str| {
            Some((
                sidestick_doctor::checkup::DeviceResult {
                    id: sidestick_core::input::DeviceId(uuid::Uuid::from_u128(1)),
                    name: "WarBRD".into(),
                    open_ms: 1.0,
                    poll_us: 1.0,
                    noise: [(Axis::Ry, 0.01)].into(),
                },
                at.to_string(),
            ))
        };
        h.checked = checkup("2026-11-19 10:00");
        assert_eq!(file(&w, &h, None).now[2].1, "±0.30 % at calibration");
        h.checked = checkup("2026-11-21 10:00");
        assert_eq!(
            file(&w, &h, None).now[2].1,
            "±0.50 % (±0.30 % at calibration)"
        );
    }

    #[test]
    fn ignored_shows_no_issue() {
        let w = w();
        let mut h = warbrd();
        h.unit.ignored = true;
        let f = file(&w, &h, None);
        assert!(f.issues.is_empty());
        assert_eq!(f.scope.kind, Stethoscope::Ignored);
        assert_eq!(f.scope.hover, "Ignored: your choice");
        assert!(!f.no_baseline);
    }
}
