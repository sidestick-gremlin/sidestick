//! Game entered / game left, from what's in front: the output for an app that only wants to know which game is
//! being played (a keyboard switching its mode, a "now playing" screen). No timings here: a host that wants
//! them (SideStick' profile switching) uses [`crate::switching`].

use crate::Program;
use crate::exe;

/// A game came to the front, or left it; or the watching stopped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameEvent {
    Entered {
        name: String,
        path: Option<String>,
    },
    Left {
        name: String,
        path: Option<String>,
    },
    /// The foreground watcher crashed twice within a minute: no more events (the game in front, if any, was
    /// sent as left just before). Its crash files say why.
    WatcherStopped,
}

/// Turns what's in front into [`GameEvent`]s, for the games given by exe patterns ([`crate::exe`]).
#[derive(Debug, Clone)]
pub struct GameEvents {
    patterns: Vec<String>,
    /// The game in front now, if any.
    current: Option<(String, Option<String>)>,
}

impl GameEvents {
    pub fn new(patterns: Vec<String>) -> Self {
        Self {
            patterns,
            current: None,
        }
    }

    /// Whether this program is one of the games.
    pub fn is_game(&self, program: &Program) -> bool {
        self.patterns.iter().any(|pattern| match &program.path {
            Some(path) => exe::matches(pattern, path),
            None => exe::matches_name(pattern, &program.name),
        })
    }

    /// Something else is in front now (`None`: nothing): what changed, the game left before the next one entered.
    pub fn front(&mut self, program: Option<&Program>) -> Vec<GameEvent> {
        let next = program
            .filter(|p| self.is_game(p))
            .map(|p| (p.name.clone(), p.path.clone()));
        if next == self.current {
            return Vec::new();
        }
        let mut events = Vec::new();
        if let Some((name, path)) = self.current.take() {
            events.push(GameEvent::Left { name, path });
        }
        if let Some((name, path)) = &next {
            events.push(GameEvent::Entered {
                name: name.clone(),
                path: path.clone(),
            });
        }
        self.current = next;
        events
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SC: &str = r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe";

    fn program(path: Option<&str>, name: &str) -> Program {
        Program {
            pid: 1,
            path: path.map(str::to_string),
            name: name.to_string(),
            title: String::new(),
            fullscreen: false,
        }
    }

    fn entered(name: &str, path: Option<&str>) -> GameEvent {
        GameEvent::Entered {
            name: name.into(),
            path: path.map(str::to_string),
        }
    }

    fn left(name: &str, path: Option<&str>) -> GameEvent {
        GameEvent::Left {
            name: name.into(),
            path: path.map(str::to_string),
        }
    }

    #[test]
    fn a_game_enters_and_leaves() {
        let mut events = GameEvents::new(vec!["**/StarCitizen/*/Bin64/StarCitizen.exe".into()]);
        let sc = program(Some(SC), "StarCitizen.exe");
        let browser = program(Some(r"C:\Browser\browser.exe"), "browser.exe");
        assert_eq!(events.front(Some(&browser)), []);
        assert_eq!(
            events.front(Some(&sc)),
            [entered("StarCitizen.exe", Some(SC))]
        );
        // Still in front: nothing new.
        assert_eq!(events.front(Some(&sc)), []);
        // The lock screen: nothing in front.
        assert_eq!(events.front(None), [left("StarCitizen.exe", Some(SC))]);
        assert_eq!(events.front(None), []);
    }

    #[test]
    fn one_game_leaves_before_the_next_enters() {
        let mut events = GameEvents::new(vec![
            "**/StarCitizen/*/Bin64/StarCitizen.exe".into(),
            "other.exe".into(),
        ]);
        let sc = program(Some(SC), "StarCitizen.exe");
        // Path hidden (P11): known by its name only.
        let other = program(None, "other.exe");
        events.front(Some(&sc));
        assert_eq!(
            events.front(Some(&other)),
            [
                left("StarCitizen.exe", Some(SC)),
                entered("other.exe", None)
            ]
        );
    }
}
