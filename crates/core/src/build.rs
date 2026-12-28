//! What this build is (DESIGN.md "Releases and reporting", the release zip, point 2): the version, the tester build's
//! number, the date and the commit, written in by the release script (`tools/release.ps1`) through environment
//! variables at compile time. A build without them (`cargo run`, CI) is a dev build: the version alone.

/// The crate's version ("0.4.0").
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The tester build ("t1"), when the release script made it.
pub const TESTER: Option<&str> = option_env!("SIDESTICK_TESTER");

/// The day it was built ("2026-11-30"), from the release script.
pub const DATE: Option<&str> = option_env!("SIDESTICK_BUILD_DATE");

/// The commit it was built from (short hash), from the release script.
pub const COMMIT: Option<&str> = option_env!("SIDESTICK_COMMIT");

/// The version as the change log names it: "0.4.0-t1" for a tester build, "0.4.0" otherwise. What the opening words
/// compare to show "What's new" again (a new tester build of the same version counts).
pub fn version() -> String {
    tag(VERSION, TESTER)
}

/// The whole line for About, every report, crash and session log: "0.4.0-t1 (2026-11-30, 5a6d95a)", or
/// "0.4.0 (dev build)".
pub fn describe() -> String {
    line(VERSION, TESTER, DATE, COMMIT)
}

/// A version for everyone, from the release script (`-Public`): not a tester build, nor a dev one.
pub fn for_everyone() -> bool {
    everyones(TESTER, COMMIT)
}

/// Whether this build may update itself: the release script made it, for everyone or for a tester. A dev build never does.
pub fn updates_itself() -> bool {
    scripted(COMMIT)
}

fn scripted(commit: Option<&str>) -> bool {
    commit.is_some_and(|c| !c.is_empty())
}

fn everyones(tester: Option<&str>, commit: Option<&str>) -> bool {
    let said = |s: Option<&str>| s.is_some_and(|s| !s.is_empty());
    said(commit) && !said(tester)
}

/// Before 1.0: the opening words say it's a test version.
pub fn before_one(version: &str) -> bool {
    version.split('.').next() == Some("0")
}

fn tag(version: &str, tester: Option<&str>) -> String {
    match tester.filter(|t| !t.is_empty()) {
        Some(t) => format!("{version}-{t}"),
        None => version.to_string(),
    }
}

fn line(version: &str, tester: Option<&str>, date: Option<&str>, commit: Option<&str>) -> String {
    let stamp: Vec<&str> = [date, commit]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    match stamp.is_empty() {
        true => format!("{} (dev build)", tag(version, tester)),
        false => format!("{} ({})", tag(version, tester), stamp.join(", ")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tester_build_says_its_number_date_and_commit_a_dev_build_says_so() {
        assert_eq!(
            line("0.4.0", Some("t1"), Some("2026-11-30"), Some("5a6d95a")),
            "0.4.0-t1 (2026-11-30, 5a6d95a)"
        );
        assert_eq!(line("0.4.0", None, None, None), "0.4.0 (dev build)");
        assert_eq!(line("0.4.0", Some(""), None, None), "0.4.0 (dev build)");
        assert_eq!(tag("0.4.0", Some("t2")), "0.4.0-t2");
    }

    #[test]
    fn a_version_for_everyone_has_a_commit_and_no_tester_number() {
        assert!(everyones(None, Some("5a6d95a")));
        assert!(everyones(Some(""), Some("5a6d95a")));
        assert!(!everyones(Some("t1"), Some("5a6d95a")));
        assert!(!everyones(None, None), "a dev build");
        assert!(scripted(Some("5a6d95a")) && !scripted(None) && !scripted(Some("")));
        assert!(before_one("0.9.0") && !before_one("1.0.0") && !before_one("10.0.1"));
    }
}
