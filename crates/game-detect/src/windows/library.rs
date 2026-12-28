//! Game names from the launchers' own libraries (EDGE_CASES P15): which installed game a folder belongs to,
//! so `link` can say "Elite Dangerous" rather than `EliteDangerous64.exe`.
//!
//! Read-only: Steam's `libraryfolders.vdf` and `appmanifest_*.acf` files, Epic's `.item` manifests, GOG's
//! registry entries. A launcher that isn't installed, or a file that can't be read, is simply left out.

use std::path::{Path, PathBuf};

use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, RRF_RT_REG_SZ, RegCloseKey,
    RegEnumKeyExW, RegGetValueW, RegOpenKeyExW,
};

use crate::library::normalize;
use crate::{Game, GameLibrary};

/// The launchers installed on this PC: Steam, Epic, GOG.
#[derive(Debug, Clone, Copy, Default)]
pub struct Launchers;

impl GameLibrary for Launchers {
    fn installed_games(&self) -> Vec<Game> {
        installed_games()
    }
}

/// Every game the installed launchers know about.
pub fn installed_games() -> Vec<Game> {
    let mut games = steam_games();
    games.extend(epic_games());
    games.extend(gog_games());
    games
}

// ---- Steam ----

fn steam_games() -> Vec<Game> {
    let Some(steam) = registry_string(HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath")
    else {
        return Vec::new();
    };
    let steam = PathBuf::from(steam);
    let mut libraries = vec![steam.clone()];
    if let Ok(text) = std::fs::read_to_string(steam.join("steamapps").join("libraryfolders.vdf")) {
        for path in vdf_values(&text, "path") {
            let path = PathBuf::from(path);
            if !libraries
                .iter()
                .any(|l| normalize(&l.to_string_lossy()) == normalize(&path.to_string_lossy()))
            {
                libraries.push(path);
            }
        }
    }
    let mut games = Vec::new();
    for library in libraries {
        let apps = library.join("steamapps");
        let Ok(entries) = std::fs::read_dir(&apps) else {
            continue;
        };
        for entry in entries.flatten() {
            let file = entry.path();
            let is_manifest = file
                .file_name()
                .map(|n| n.to_string_lossy().to_lowercase())
                .is_some_and(|n| n.starts_with("appmanifest_") && n.ends_with(".acf"));
            if !is_manifest {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&file) else {
                continue;
            };
            let name = vdf_values(&text, "name").into_iter().next();
            let dir = vdf_values(&text, "installdir").into_iter().next();
            if let (Some(name), Some(dir)) = (name, dir) {
                games.push(Game {
                    name,
                    launcher: "Steam",
                    folder: apps.join("common").join(dir),
                });
            }
        }
    }
    games
}

/// Every value given to `key` in a Valve KeyValues (VDF / ACF) text, unescaped: `"path"  "C:\\Steam"`.
fn vdf_values(text: &str, key: &str) -> Vec<String> {
    let strings = vdf_strings(text);
    strings
        .windows(2)
        .filter(|w| w[0].eq_ignore_ascii_case(key))
        .map(|w| w[1].clone())
        .collect()
}

/// The quoted strings of a VDF text, in order (braces between them are skipped).
fn vdf_strings(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '"' {
            continue;
        }
        let mut s = String::new();
        while let Some(c) = chars.next() {
            match c {
                '"' => break,
                '\\' => {
                    if let Some(next) = chars.next() {
                        s.push(match next {
                            'n' => '\n',
                            't' => '\t',
                            other => other,
                        });
                    }
                }
                other => s.push(other),
            }
        }
        out.push(s);
    }
    out
}

// ---- Epic ----

fn epic_games() -> Vec<Game> {
    let Some(data) = std::env::var_os("ProgramData") else {
        return Vec::new();
    };
    let manifests = Path::new(&data).join(r"Epic\EpicGamesLauncher\Data\Manifests");
    let Ok(entries) = std::fs::read_dir(manifests) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| {
            e.path()
                .extension()
                .is_some_and(|x| x.eq_ignore_ascii_case("item"))
        })
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .filter_map(|text| epic_game(&text))
        .collect()
}

fn epic_game(manifest: &str) -> Option<Game> {
    let json: serde_json::Value = serde_json::from_str(manifest).ok()?;
    Some(Game {
        name: json.get("DisplayName")?.as_str()?.to_string(),
        launcher: "Epic",
        folder: PathBuf::from(json.get("InstallLocation")?.as_str()?),
    })
}

// ---- GOG ----

fn gog_games() -> Vec<Game> {
    let base = r"SOFTWARE\WOW6432Node\GOG.com\Games";
    subkeys(HKEY_LOCAL_MACHINE, base)
        .into_iter()
        .filter_map(|id| {
            let key = format!(r"{base}\{id}");
            Some(Game {
                name: registry_string(HKEY_LOCAL_MACHINE, &key, "gameName")?,
                launcher: "GOG",
                folder: PathBuf::from(registry_string(HKEY_LOCAL_MACHINE, &key, "path")?),
            })
        })
        .collect()
}

// ---- Registry (read only) ----

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn registry_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let mut buffer = [0u16; 1024];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            root,
            wide(key).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if result != 0 {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len])).filter(|s| !s.is_empty())
}

fn subkeys(root: HKEY, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    unsafe {
        let mut handle: HKEY = std::ptr::null_mut();
        if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut handle) != 0 {
            return out;
        }
        for index in 0.. {
            let mut name = [0u16; 256];
            let mut len = name.len() as u32;
            let r = RegEnumKeyExW(
                handle,
                index,
                name.as_mut_ptr(),
                &mut len,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            );
            if r != 0 {
                break;
            }
            out.push(String::from_utf16_lossy(&name[..len as usize]));
        }
        RegCloseKey(handle);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steam_files_are_read() {
        let libraries = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"apps\"\n\t\t{\n\t\t\t\"1\"\t\"2\"\n\t\t}\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}\n";
        assert_eq!(
            vdf_values(libraries, "path"),
            [r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]
        );
        let manifest = "\"AppState\"\n{\n\t\"appid\"\t\t\"359320\"\n\t\"name\"\t\t\"Elite Dangerous\"\n\t\"installdir\"\t\t\"Elite Dangerous\"\n}\n";
        assert_eq!(vdf_values(manifest, "name"), ["Elite Dangerous"]);
        assert_eq!(vdf_values(manifest, "installdir"), ["Elite Dangerous"]);
    }

    #[test]
    fn an_epic_manifest_is_read() {
        let item = r#"{ "DisplayName": "Some Game", "InstallLocation": "C:\\Games\\SomeGame", "Other": 1 }"#;
        let g = epic_game(item).unwrap();
        assert_eq!(g.name, "Some Game");
        assert_eq!(g.folder, PathBuf::from(r"C:\Games\SomeGame"));
        assert!(epic_game("not json").is_none());
    }

    /// A manual check on a real PC: `cargo test -p sidestick-game-detect installed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn installed_games_on_this_pc() {
        for g in installed_games() {
            println!("{:<6} {:<40} {}", g.launcher, g.name, g.folder.display());
        }
    }
}
