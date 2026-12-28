//! When to switch profiles (DESIGN.md "Switching, as built"), as a small state machine fed with what's in
//! front and the time, so it can be tested without windows.
//!
//! - Sticky: the active profile stays until **another** linked game comes to the front.
//! - That game must stay in front [`SWITCH_IN`] (a window flashing up switches nothing, P14).
//! - And the active profile's game must have been out of the front [`SWITCH_OUT`] (splash screens, popups and
//!   the gap between a launcher and its game, P9, P10).

use std::time::Duration;

use crate::exe::profile_for;

pub const SWITCH_IN: Duration = Duration::from_millis(500);
pub const SWITCH_OUT: Duration = Duration::from_secs(2);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Away {
    /// The active profile's game is in front.
    InFront,
    /// It left the front at that time.
    Since(Duration),
    /// Not seen in front since we started: switching needs no wait for it.
    NotSeen,
}

#[derive(Debug, Clone)]
pub struct Switcher {
    /// Each profile's exe patterns, by position.
    patterns: Vec<Vec<String>>,
    active: usize,
    /// Another linked game in front, and since when.
    candidate: Option<(usize, Duration)>,
    away: Away,
}

impl Switcher {
    pub fn new(patterns: Vec<Vec<String>>, active: usize) -> Self {
        Self {
            patterns,
            active,
            candidate: None,
            away: Away::NotSeen,
        }
    }

    pub fn active(&self) -> usize {
        self.active
    }

    /// A profile's links edited while On (the Games dialog, Ctrl+Z): the next program in front is matched with them.
    pub fn set_patterns(&mut self, profile: usize, patterns: Vec<String>) {
        if let Some(p) = self.patterns.get_mut(profile) {
            *p = patterns;
        }
    }

    /// The profile linked to this program, if any (by path; by exe name only if the path is unknown, P11).
    pub fn profile_of(&self, path: Option<&str>, name: &str) -> Option<usize> {
        profile_for(self.patterns.iter().map(Vec::as_slice), path, name)
    }

    /// Another program came to the front at `now`.
    pub fn foreground(&mut self, path: Option<&str>, name: &str, now: Duration) {
        match self.profile_of(path, name) {
            Some(p) if p == self.active => {
                self.away = Away::InFront;
                self.candidate = None;
            }
            other => {
                if self.away == Away::InFront {
                    self.away = Away::Since(now);
                }
                self.candidate = match (other, self.candidate) {
                    (Some(p), Some((c, since))) if p == c => Some((c, since)),
                    (Some(p), _) => Some((p, now)),
                    (None, _) => None,
                };
            }
        }
    }

    /// The profile to switch to now, if it's time (then it becomes the active one).
    pub fn due(&mut self, now: Duration) -> Option<usize> {
        let (p, since) = self.candidate?;
        let out_long_enough = match self.away {
            Away::InFront => false,
            Away::Since(t) => now.saturating_sub(t) >= SWITCH_OUT,
            Away::NotSeen => true,
        };
        if now.saturating_sub(since) >= SWITCH_IN && out_long_enough {
            self.active = p;
            self.candidate = None;
            self.away = Away::InFront;
            Some(p)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SC: &str = r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe";
    const OTHER: &str = r"C:\Games\Other\other.exe";
    const BROWSER: &str = r"C:\Program Files\Browser\browser.exe";

    fn ms(n: u64) -> Duration {
        Duration::from_millis(n)
    }

    /// Profile 0: generic (no exe), 1: Star Citizen, 2: another game. Starts on the generic one.
    fn switcher() -> Switcher {
        Switcher::new(
            vec![
                vec![],
                vec!["**/StarCitizen/*/Bin64/StarCitizen.exe".into()],
                vec!["**/other.exe".into()],
            ],
            0,
        )
    }

    fn front(s: &mut Switcher, path: &str, t: u64) {
        let name = path.rsplit('\\').next().unwrap();
        s.foreground(Some(path), name, ms(t));
    }

    #[test]
    fn a_game_takes_over_after_half_a_second_in_front() {
        let mut s = switcher();
        front(&mut s, SC, 0);
        assert_eq!(s.due(ms(400)), None);
        assert_eq!(s.due(ms(500)), Some(1));
        assert_eq!(s.active(), 1);
        assert_eq!(s.due(ms(600)), None, "once");
    }

    #[test]
    fn alt_tabbing_out_keeps_the_profile() {
        let mut s = switcher();
        front(&mut s, SC, 0);
        s.due(ms(500));
        front(&mut s, BROWSER, 1000);
        assert_eq!(s.due(ms(60_000)), None);
        front(&mut s, SC, 61_000);
        assert_eq!(s.due(ms(70_000)), None);
        assert_eq!(s.active(), 1);
    }

    #[test]
    fn a_flash_of_another_game_switches_nothing() {
        // P14: the other game's window shows up for 0.3 s while flying.
        let mut s = switcher();
        front(&mut s, SC, 0);
        s.due(ms(500));
        front(&mut s, OTHER, 10_000);
        assert_eq!(s.due(ms(10_200)), None);
        front(&mut s, SC, 10_300);
        assert_eq!(s.due(ms(20_000)), None);
        assert_eq!(s.active(), 1);
    }

    #[test]
    fn leaving_a_game_waits_two_seconds() {
        // P9, P10: from Star Citizen straight to another game: 0.5 s is not enough, 2 s out are needed.
        let mut s = switcher();
        front(&mut s, SC, 0);
        s.due(ms(500));
        front(&mut s, OTHER, 10_000);
        assert_eq!(s.due(ms(10_600)), None);
        assert_eq!(s.due(ms(12_000)), Some(2));
        // Via the desktop: the 2 s count from when Star Citizen left the front.
        let mut s = switcher();
        front(&mut s, SC, 0);
        s.due(ms(500));
        front(&mut s, BROWSER, 10_000);
        front(&mut s, OTHER, 13_000);
        assert_eq!(s.due(ms(13_500)), Some(2));
    }

    #[test]
    fn an_unreadable_path_matches_by_name() {
        // P11: a game running as admin: only its exe name is known.
        let mut s = switcher();
        s.foreground(None, "StarCitizen.exe", ms(0));
        assert_eq!(s.due(ms(500)), Some(1));
    }
}
