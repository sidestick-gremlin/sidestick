//! The report's dialog, its text (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor"): the
//! user's "What happened?" put over the controller's snapshot, and the email's subject. Pure: tested anywhere; the
//! dialog itself is `led_share.rs`.
//!
//! The report's own words stay English (DESIGN.md "Releases and reporting": the report's contents are language-neutral,
//! as the logs), so its heading is here, not in `en.toml`: it's what we read, not what the user is told.

/// The heading over the user's own words, in the report.
pub const WHAT_HAPPENED: &str = "== What happened (in the sender's words)";

/// How much of the user's first line goes in the subject.
const SHORT: usize = 60;

/// The whole text that goes: the user's words first (when any), then the snapshot. What the box shows is what goes.
pub fn compose(note: &str, body: &str) -> String {
    match note.trim() {
        "" => body.to_string(),
        note => format!("{WHAT_HAPPENED}\n{note}\n\n{body}"),
    }
}

/// The email's subject (DESIGN.md "Releases and reporting", Reporting, point 7: `[SideStick report] <kind>: <short>`):
/// the short part is the user's first line, cut, or the snapshot's own (`short`) when they wrote nothing.
pub fn subject(head: &str, short: &str, note: &str) -> String {
    // The snapshot's own is cut the same way: a panic's message can run long or on several lines, and the subject
    // rides in a `mailto:` link.
    let first_line = |text: &str| -> Option<String> {
        let line = text.lines().map(str::trim).find(|l| !l.is_empty())?;
        Some(match line.chars().count() > SHORT {
            true => format!("{}…", line.chars().take(SHORT).collect::<String>()),
            false => line.to_string(),
        })
    };
    let short = first_line(note)
        .or_else(|| first_line(short))
        .unwrap_or_default();
    match short.is_empty() {
        true => head.to_string(),
        false => format!("{head}: {short}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_words_go_first_and_only_when_written() {
        assert_eq!(compose("  \n ", "body"), "body");
        let text = compose("  le stick ne répond plus\n", "body");
        assert_eq!(
            text,
            format!("{WHAT_HAPPENED}\nle stick ne répond plus\n\nbody")
        );
    }

    #[test]
    fn the_reports_words_are_all_there() {
        let w = crate::i18n::Words::english();
        for key in [
            "report.title",
            "report.what_happened",
            "report.gathering",
            "report.button_hint",
            "doctor.helper.send_report",
        ] {
            let said = w.get(key, &[]);
            assert_ne!(said, key, "{key} is in en.toml");
            assert!(!said.contains('{'), "every placeholder filled: {said}");
        }
    }

    #[test]
    fn the_subject_takes_the_first_line_cut_or_the_snapshots() {
        let head = "[SideStick report] problem";
        assert_eq!(subject(head, "", ""), head);
        assert_eq!(
            subject(head, "2 things to fix", " "),
            "[SideStick report] problem: 2 things to fix"
        );
        assert_eq!(
            subject(head, "2 things to fix", "\n  The stick froze  \nthen..."),
            "[SideStick report] problem: The stick froze"
        );
        let long = "é".repeat(80);
        let s = subject(head, "", &long);
        assert!(s.ends_with('…'), "{s}");
        assert_eq!(s.chars().filter(|c| *c == 'é').count(), SHORT);
        // A panic's message: its first line only, cut too.
        let panic = format!("{}\nsecond line", "x".repeat(500));
        let s = subject(head, &panic, "");
        assert!(s.ends_with('…') && !s.contains("second"), "{s}");
        assert_eq!(s.len(), head.len() + 2 + SHORT + '…'.len_utf8());
    }
}
