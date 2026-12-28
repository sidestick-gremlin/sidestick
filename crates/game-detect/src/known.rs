//! What this PC has learned about its programs, to find games better each time (EDGE_CASES P15). Kept in
//! `known-programs.toml` next to the bindings.
//!
//! - **Games**: a program picked in `link` is a game, remembered by its full path (many Unreal Engine games are
//!   all called `Client-Win64-Shipping.exe`), with its name. Next time it comes first.
//! - **Helpers**: a program that was in front during a recorded launch but wasn't picked gets a mark, by exe
//!   name (`KRWebView.exe`, `GameInputSvc.exe`). After [`HELPER_MARKS`] marks it's treated as never a game.
//!   Picking it later takes its marks away.
//!
//! The app's built-in lists (launchers, "never a game") stay the starting point; this adds to them per PC.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

/// Marks after which a program counts as a helper, never offered as the game first.
pub const HELPER_MARKS: u32 = 2;

pub const FORMAT_VERSION: u32 = 1;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Known {
    pub format: u32,
    /// Full exe path (lowercase, `/`) → the game's name.
    #[serde(default)]
    pub games: BTreeMap<String, String>,
    /// Exe file name (lowercase) → how many times it was shown and not picked.
    #[serde(default)]
    pub helpers: BTreeMap<String, u32>,
}

fn path_key(path: &str) -> String {
    path.replace('\\', "/").to_lowercase()
}

fn name_key(exe: &str) -> String {
    exe.to_lowercase()
}

impl Default for Known {
    fn default() -> Self {
        Self {
            format: FORMAT_VERSION,
            games: BTreeMap::new(),
            helpers: BTreeMap::new(),
        }
    }
}

impl Known {
    pub fn new() -> Self {
        Self::default()
    }

    /// The game this exe was picked as before, if any.
    pub fn game(&self, path: &str) -> Option<&str> {
        self.games.get(&path_key(path)).map(String::as_str)
    }

    /// Whether this exe was shown and passed over often enough to be a helper, not a game.
    pub fn is_helper(&self, exe: &str) -> bool {
        self.helpers
            .get(&name_key(exe))
            .is_some_and(|&n| n >= HELPER_MARKS)
    }

    /// The user picked this program as a game.
    pub fn picked(&mut self, path: &str, exe: &str, name: &str) {
        self.games.insert(path_key(path), name.to_string());
        self.helpers.remove(&name_key(exe));
    }

    /// A program was offered but not picked (in a recorded launch, where everything shown was in front).
    /// A known game isn't marked: two games can be in front during one launch.
    pub fn passed_over(&mut self, path: Option<&str>, exe: &str) {
        if path.is_some_and(|p| self.game(p).is_some()) {
            return;
        }
        *self.helpers.entry(name_key(exe)).or_insert(0) += 1;
    }

    /// Forgets everything about an exe, by full path or exe name. True if there was something to forget.
    pub fn forget(&mut self, what: &str) -> bool {
        let by_path = self.games.remove(&path_key(what)).is_some();
        let file = path_key(what);
        let file = file.rsplit('/').next().unwrap_or(&file).to_string();
        let games_named: Vec<String> = self
            .games
            .keys()
            .filter(|k| k.rsplit('/').next() == Some(file.as_str()) && !what.contains(['/', '\\']))
            .cloned()
            .collect();
        for k in &games_named {
            self.games.remove(k);
        }
        let by_name = self.helpers.remove(&file).is_some();
        by_path || by_name || !games_named.is_empty()
    }

    pub fn parse(text: &str) -> Result<Self, String> {
        let known: Self = toml::from_str(text).map_err(|e| e.to_string())?;
        if known.format != FORMAT_VERSION {
            return Err(format!(
                "format {} is newer than this version of the app understands (up to {FORMAT_VERSION})",
                known.format
            ));
        }
        Ok(known)
    }

    pub fn write(&self) -> String {
        let body = toml::to_string(self).unwrap_or_default();
        format!(
            "# What this PC learned about its programs, to find games better (SideStick `link`).\n\
             # Safe to edit, or use `sidestick known --forget <exe>`.\n{body}"
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WW: &str = r"C:\Program Files (x86)\Steam\steamapps\common\Wuthering Waves\Client\Binaries\Win64\Client-Win64-Shipping.exe";
    const OTHER_UE: &str = r"D:\Games\Other\Client\Binaries\Win64\Client-Win64-Shipping.exe";

    #[test]
    fn a_picked_game_is_known_by_its_path_only() {
        let mut k = Known::new();
        k.picked(WW, "Client-Win64-Shipping.exe", "Wuthering Waves");
        assert_eq!(k.game(WW), Some("Wuthering Waves"));
        assert_eq!(
            k.game(&WW.to_lowercase().replace('\\', "/")),
            Some("Wuthering Waves")
        );
        // Another Unreal Engine game with the same exe name isn't confused with it.
        assert_eq!(k.game(OTHER_UE), None);
    }

    #[test]
    fn helpers_sink_after_two_marks_and_a_pick_clears_them() {
        let mut k = Known::new();
        k.passed_over(None, "KRWebView.exe");
        assert!(!k.is_helper("krwebview.exe"));
        k.passed_over(None, "KRWebView.exe");
        assert!(k.is_helper("KRWebView.exe"));
        k.picked(r"C:\x\KRWebView.exe", "KRWebView.exe", "a game after all");
        assert!(!k.is_helper("KRWebView.exe"));
    }

    #[test]
    fn a_known_game_is_never_marked() {
        let mut k = Known::new();
        k.picked(WW, "Client-Win64-Shipping.exe", "Wuthering Waves");
        k.passed_over(Some(WW), "Client-Win64-Shipping.exe");
        k.passed_over(Some(WW), "Client-Win64-Shipping.exe");
        assert!(!k.is_helper("Client-Win64-Shipping.exe"));
    }

    #[test]
    fn forget_by_path_or_by_name() {
        let mut k = Known::new();
        k.picked(WW, "Client-Win64-Shipping.exe", "Wuthering Waves");
        k.passed_over(None, "GameInputSvc.exe");
        assert!(k.forget("GameInputSvc.exe"));
        assert!(k.helpers.is_empty());
        assert!(k.forget("client-win64-shipping.exe"), "by exe name");
        assert!(k.games.is_empty());
        assert!(!k.forget("nothing.exe"));
    }

    #[test]
    fn the_file_round_trips() {
        let mut k = Known::new();
        k.picked(WW, "Client-Win64-Shipping.exe", "Wuthering Waves");
        k.passed_over(None, "KRWebView.exe");
        let text = k.write();
        assert_eq!(Known::parse(&text).unwrap(), k);
        assert!(Known::parse("format = 2\n").is_err());
    }
}
