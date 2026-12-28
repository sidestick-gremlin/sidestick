//! The opening words (DESIGN.md "The doctor" point 9, step 4, the onboarding, 1): a screen of their own before
//! anything else, the language choice on it, two tabs: "Disclaimer · What's new" at the first install, "What's new ·
//! Disclaimer" on a new version. Read again any time from the version in the title bar. The last version
//! seen is kept in `settings.toml` (`[gui] last_version_seen`). Pure: when it shows and its tabs' order; the screen
//! itself is `opening_ui.rs`. Its words are in the translation files.

/// This build's version, as the change log names it ("0.4.0-t1": a new tester build shows what's new again).
pub fn version() -> String {
    sidestick_core::build::version()
}

/// One of the screen's two tabs (`opening.<tab>.*` in the translation files).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Disclaimer,
    WhatsNew,
}

impl Tab {
    /// Its name in the translation files.
    pub fn key(self) -> &'static str {
        match self {
            Tab::Disclaimer => "disclaimer",
            Tab::WhatsNew => "whats_new",
        }
    }
}

/// Whether the screen shows by itself at this launch, and its tabs in order: never seen (the first install) the
/// disclaimer first; another version than the last seen, what's new first; the same, it doesn't show.
pub fn due(last_seen: Option<&str>, current: &str) -> Option<[Tab; 2]> {
    match last_seen {
        None => Some([Tab::Disclaimer, Tab::WhatsNew]),
        Some(v) if v.trim() != current => Some([Tab::WhatsNew, Tab::Disclaimer]),
        Some(_) => None,
    }
}

/// From the title bar's version: the disclaimer first, as at the first install.
pub const ABOUT: [Tab; 2] = [Tab::Disclaimer, Tab::WhatsNew];

/// The disclaimer's paragraphs, in order (`opening.disclaimer.<part>`).
const DISCLAIMER: [&str; 6] = ["thanks", "does", "doesnt", "advice", "needs", "privacy"];

/// The same, and before 1.0 that it's a test version.
pub fn disclaimer(version: &str) -> Vec<&'static str> {
    let test = sidestick_core::build::before_one(version).then_some("test");
    DISCLAIMER.into_iter().chain(test).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_install_reads_the_disclaimer_first_a_new_version_whats_new() {
        assert_eq!(due(None, "0.4.0"), Some([Tab::Disclaimer, Tab::WhatsNew]));
        assert_eq!(
            due(Some("0.3.2"), "0.4.0"),
            Some([Tab::WhatsNew, Tab::Disclaimer])
        );
        assert_eq!(due(Some("0.4.0"), "0.4.0"), None, "seen: not again");
        // A version going back (a tester trying an older build) shows it too: it's not the one seen.
        assert!(due(Some("0.5.0"), "0.4.0").is_some());
    }

    #[test]
    fn every_part_has_its_words() {
        let w = crate::i18n::Words::english();
        let has = |k: String| assert_ne!(w.get(&k, &[]), k, "{k} missing");
        for tab in [Tab::Disclaimer, Tab::WhatsNew] {
            has(format!("opening.{}.tab", tab.key()));
        }
        for part in disclaimer("0.9.0") {
            has(format!("opening.disclaimer.{part}"));
        }
        assert_eq!(disclaimer("0.9.0").last(), Some(&"test"));
        assert!(!disclaimer("1.0.0").contains(&"test"));
        has("language.name".to_string());
    }
}
