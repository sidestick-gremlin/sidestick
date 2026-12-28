//! The unknown LED model's share dialog in words (DESIGN.md "LED control", unknown devices, "Filled in"): what it says
//! once "Copy" or "Send by email" was clicked, from the outcome the controller sends
//! back, and the right button's label; the report's dialog says the same (`Sent` takes either).
//! Pure: tested anywhere; the dialog itself is `led_share.rs`.

use crate::i18n::Words;
use crate::model::{LedShare, MailOutcome, ReportView, ShareOutcome};

/// What a share's dialog needs to say how its clicks went: the LED model's and the report's alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sent<'a> {
    pub copy: Option<ShareOutcome>,
    pub send: Option<ShareOutcome>,
    /// Our address, for the note when no mail app opened.
    pub to: &'a str,
}

impl<'a> From<&'a LedShare> for Sent<'a> {
    fn from(s: &'a LedShare) -> Self {
        Sent {
            copy: s.copy,
            send: s.send,
            to: &s.to,
        }
    }
}

impl<'a> From<&'a ReportView> for Sent<'a> {
    fn from(r: &'a ReportView) -> Self {
        Sent {
            copy: r.copy,
            send: r.send,
            to: &r.to,
        }
    }
}

/// A button's outcome (`share.copy` or `share.send`) for the dialog's own click `click`: `None` until it's back (an
/// older click's doesn't count).
fn of(outcome: Option<ShareOutcome>, click: Option<u32>) -> Option<ShareOutcome> {
    outcome.filter(|o| Some(o.click) == click)
}

/// Beside "Copy", once its outcome is back: "Copied", or why not (`false`: said in orange).
pub fn copy_note(w: &Words, share: Sent, click: Option<u32>) -> Option<(String, bool)> {
    match of(share.copy, click)? {
        ShareOutcome { copied: true, .. } => Some((w.get("led_share.copied", &[]), true)),
        ShareOutcome { copied: false, .. } => Some((w.get("led_share.not_copied", &[]), false)),
    }
}

/// The note under the file once "Send by email" was clicked, when its outcome is back; `false`: no email opened, its
/// outline orange.
pub fn sent_note(w: &Words, share: Sent, click: Option<u32>) -> Option<(String, bool)> {
    let o = of(share.send, click)?;
    Some(match (o.copied, o.mail) {
        // "Open a GitHub issue" (its outcome in the same place): the page open, or no browser took it.
        (false, _) if o.issue.is_some() => (w.get("led_share.issue_not_copied", &[]), false),
        (true, _) if o.issue == Some(true) => (w.get("led_share.issue_opened", &[]), true),
        (true, _) if o.issue == Some(false) => (w.get("led_share.no_browser", &[]), false),
        // The copy failed: no email opened.
        (false, _) => (w.get("led_share.send_not_copied", &[]), false),
        (true, Some(MailOutcome::NoMailApp)) => (
            w.get("led_share.no_mail_app", &[("address", share.to)]),
            false,
        ),
        (true, _) => (w.get("led_share.sent", &[]), true),
    })
}

/// Something went: the outcome of the dialog's last "Copy" or "Send by email" says the details are on the clipboard.
pub fn went(share: Sent, copy: Option<u32>, send: Option<u32>) -> bool {
    let copied = |o: Option<ShareOutcome>| o.is_some_and(|o| o.copied);
    copied(of(share.copy, copy)) || copied(of(share.send, send))
}

/// Where "Open a GitHub issue" goes: the repo's new-issue page.
pub const ISSUES: &str = concat!(env!("CARGO_PKG_REPOSITORY"), "/issues/new");

/// The form for a report (DESIGN.md "Releases and reporting", Reporting, point 7, "The forms, as built"): `1-bug.yml`,
/// its title and the version and the kind filled ("crash", "problem": the email subject's), never the text (a URL ends
/// up in logs). The field IDs are the form's: a rename there breaks this.
pub fn report_issue(subject: &str, version: &str) -> String {
    let kind = subject
        .strip_prefix("[SideStick report]")
        .unwrap_or(subject)
        .trim();
    link(&[
        ("template", "1-bug.yml"),
        ("title", subject),
        ("version", version),
        ("cause", kind),
    ])
}

/// The form for an unknown LED model's share: `2-led-share.yml`, the device and the version filled.
pub fn led_issue(product: &str, version: &str) -> String {
    let title = format!("LED share: {product}");
    link(&[
        ("template", "2-led-share.yml"),
        ("title", &title),
        ("device", product),
        ("version", version),
    ])
}

/// `ISSUES?k=v&…`, each value percent-encoded (letters, digits and `-._~` as they are).
fn link(fields: &[(&str, &str)]) -> String {
    let encode = |v: &str| {
        v.bytes()
            .map(|b| match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                    (b as char).to_string()
                }
                _ => format!("%{b:02X}"),
            })
            .collect::<String>()
    };
    let query: Vec<String> = (fields.iter())
        .map(|(k, v)| format!("{k}={}", encode(v)))
        .collect();
    format!("{ISSUES}?{}", query.join("&"))
}

/// The right button: "Cancel", then "Close" once the details went ("Cancel" would read as undoing what went).
pub fn dismiss(w: &Words, went: bool) -> String {
    match went {
        false => w.get("led_share.cancel", &[]),
        true => w.get("led_share.close", &[]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn outcome(click: u32, copied: bool, mail: Option<MailOutcome>) -> Option<ShareOutcome> {
        Some(ShareOutcome {
            click,
            copied,
            mail,
            issue: None,
        })
    }

    fn share(copy: Option<ShareOutcome>, send: Option<ShareOutcome>) -> LedShare {
        LedShare {
            usb: (0x044F, 0xB687),
            product: "TWCS".into(),
            subject: "s".into(),
            text: "t".into(),
            to: "dev@example.org".into(),
            copy,
            send,
        }
    }

    #[test]
    fn the_note_waits_for_its_own_clicks_outcome() {
        let w = Words::english();
        assert_eq!(
            sent_note(&w, (&share(None, None)).into(), Some(1)),
            None,
            "not back yet"
        );
        let older = share(None, outcome(1, true, Some(MailOutcome::NoMailApp)));
        assert_eq!(
            sent_note(&w, (&older).into(), Some(2)),
            None,
            "an older click's"
        );
        assert_eq!(sent_note(&w, (&older).into(), None), None, "not clicked");
        let opened = share(None, outcome(2, true, Some(MailOutcome::Opened)));
        let (note, ok) = sent_note(&w, (&opened).into(), Some(2)).unwrap();
        assert!(ok, "an email opened: the usual outline");
        assert_eq!(note, w.get("led_share.sent", &[]));
        assert!(note.contains("mail app"), "{note}");
    }

    #[test]
    fn no_mail_app_says_the_clipboard_and_our_address() {
        let w = Words::english();
        let none = share(None, outcome(3, true, Some(MailOutcome::NoMailApp)));
        let (note, ok) = sent_note(&w, (&none).into(), Some(3)).unwrap();
        assert!(!ok, "no email: orange");
        assert!(note.contains("dev@example.org"), "{note}");
        assert!(note.contains("clipboard"), "{note}");
        assert!(!note.contains('{'), "every placeholder filled: {note}");
        assert_ne!(note, w.get("led_share.sent", &[]));
    }

    #[test]
    fn a_failed_copy_says_no_email_opened_and_nothing_went() {
        let w = Words::english();
        let failed = share(outcome(4, false, None), outcome(5, false, None));
        let (note, ok) = sent_note(&w, (&failed).into(), Some(5)).unwrap();
        assert!(!ok, "no email: orange");
        assert_eq!(note, w.get("led_share.send_not_copied", &[]));
        assert!(!note.starts_with("led_share"), "the key exists: {note}");
        assert!(!went((&failed).into(), Some(4), Some(5)));
        let (beside, ok) = copy_note(&w, (&failed).into(), Some(4)).unwrap();
        assert!(!ok);
        assert_eq!(beside, w.get("led_share.not_copied", &[]));
        assert!(!beside.starts_with("led_share"), "the key exists: {beside}");
    }

    #[test]
    fn copied_and_close_once_the_details_went() {
        let w = Words::english();
        let copied = share(outcome(5, true, None), None);
        assert_eq!(
            copy_note(&w, (&copied).into(), Some(5)),
            Some(("Copied".to_string(), true))
        );
        assert!(went((&copied).into(), Some(5), None));
        assert!(!went((&copied).into(), Some(4), None));
        assert_eq!(dismiss(&w, false), "Cancel");
        assert_eq!(dismiss(&w, true), "Close");
    }

    #[test]
    fn one_buttons_click_never_wipes_what_the_other_said() {
        let w = Words::english();
        // Copy (click 1) then Send (click 2), and Send (1) then Copy (2): both still said.
        for (c, s) in [(1, 2), (2, 1)] {
            let both = share(
                outcome(c, true, None),
                outcome(s, true, Some(MailOutcome::NoMailApp)),
            );
            assert_eq!(copy_note(&w, (&both).into(), Some(c)).unwrap().0, "Copied");
            let (note, _) = sent_note(&w, (&both).into(), Some(s)).unwrap();
            assert!(note.contains("dev@example.org"), "{note}");
        }
    }
}

#[cfg(test)]
mod issue_tests {
    use super::*;

    #[test]
    fn the_issue_link_fills_the_forms_fields_never_the_text() {
        assert_eq!(
            report_issue("[SideStick report] crash", "0.4.0-t1 (2026-11-30, b132b7d)"),
            "https://github.com/sidestick-gremlin/sidestick/issues/new?template=1-bug.yml\
             &title=%5BSideStick%20report%5D%20crash\
             &version=0.4.0-t1%20%282026-11-30%2C%20b132b7d%29&cause=crash"
        );
        assert_eq!(
            led_issue("Mystery panel", "0.4.0"),
            "https://github.com/sidestick-gremlin/sidestick/issues/new?template=2-led-share.yml\
             &title=LED%20share%3A%20Mystery%20panel&device=Mystery%20panel&version=0.4.0"
        );
    }

    #[test]
    fn the_issue_buttons_outcome_says_where_to_paste() {
        let w = Words::english();
        let at = |copied, issue| Sent {
            copy: None,
            send: Some(ShareOutcome {
                click: 1,
                copied,
                mail: None,
                issue: Some(issue),
            }),
            to: "dev@example.org",
        };
        let (note, ok) = sent_note(&w, at(true, true), Some(1)).unwrap();
        assert!(ok);
        assert_eq!(note, w.get("led_share.issue_opened", &[]));
        let (note, ok) = sent_note(&w, at(true, false), Some(1)).unwrap();
        assert!(!ok);
        assert_eq!(note, w.get("led_share.no_browser", &[]));
        let (note, ok) = sent_note(&w, at(false, false), Some(1)).unwrap();
        assert!(!ok);
        assert_eq!(note, w.get("led_share.issue_not_copied", &[]));
        assert!(!went(at(false, false), None, Some(1)));
    }
}
