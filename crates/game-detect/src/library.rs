//! Installed games, as the launchers know them (EDGE_CASES P15), and which one an exe belongs to. The readers
//! (Steam, Epic, GOG) are Windows only: [`crate::windows::library`].

use std::path::PathBuf;

/// An installed game: its name, its launcher, and its folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Game {
    pub name: String,
    pub launcher: &'static str,
    pub folder: PathBuf,
}

/// Where the installed games come from.
pub trait GameLibrary {
    /// Every game it knows about. A launcher that isn't installed, or a file that can't be read, is left out.
    fn installed_games(&self) -> Vec<Game>;
}

/// The game this exe belongs to: the one whose folder holds it (the deepest one, if folders nest).
pub fn game_of<'a>(games: &'a [Game], exe: &str) -> Option<&'a Game> {
    let exe = normalize(exe);
    games
        .iter()
        .filter(|g| {
            let folder = normalize(&g.folder.to_string_lossy());
            exe.starts_with(&format!("{folder}/"))
        })
        .max_by_key(|g| g.folder.as_os_str().len())
}

pub(crate) fn normalize(path: &str) -> String {
    path.replace('\\', "/").trim_end_matches('/').to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exe_belongs_to_the_game_whose_folder_holds_it() {
        let games = vec![
            Game {
                name: "Elite Dangerous".into(),
                launcher: "Steam",
                folder: r"D:\SteamLibrary\steamapps\common\Elite Dangerous".into(),
            },
            Game {
                name: "Elite".into(),
                launcher: "Steam",
                folder: r"D:\SteamLibrary\steamapps\common\Elite".into(),
            },
        ];
        let exe = r"d:\steamlibrary\steamapps\common\elite dangerous\Products\elite-dangerous-odyssey-64\EliteDangerous64.exe";
        assert_eq!(game_of(&games, exe).unwrap().name, "Elite Dangerous");
        // "Elite" is a prefix of "Elite Dangerous", but not its folder.
        assert_eq!(
            game_of(&games, r"D:\SteamLibrary\steamapps\common\Elite\elite.exe")
                .unwrap()
                .name,
            "Elite"
        );
        assert!(game_of(&games, r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe").is_none());
    }
}
