//! The profiles folder (`%APPDATA%\SideStick\profiles\`), and the profile used last.

use std::path::{Path, PathBuf};

use sidestick_core::config::parse_profile_seeded;
use sidestick_core::game::GameInputs;
use sidestick_core::preset::{self, Presets};
use sidestick_core::profile::Profile;

use crate::presets;

/// The app's folder: `%APPDATA%\SideStick`. Bindings, profiles and what the app remembers live here.
pub fn app_dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map_or_else(|| PathBuf::from("."), PathBuf::from);
    base.join("SideStick")
}

pub fn profiles_dir() -> PathBuf {
    app_dir().join("profiles")
}

fn last_used_file() -> PathBuf {
    app_dir().join("last-profile.txt")
}

/// A profile and the file it came from.
#[derive(Debug)]
pub struct Loaded {
    pub file: PathBuf,
    pub profile: Profile,
}

/// A profile, with the presets it uses mounted (from the presets folder).
pub fn load(file: &Path) -> Result<Loaded, String> {
    load_with(file, &presets::load().0, &[])
}

/// Home's copy (the GUI's): each add-on it reads numbered in its own list's order (`seeds`: [`AddonFile::seed`]), so a
/// save never renumbers what the device view shows. The engine's copy is read the same way, from the add-ons folder as
/// home read it (one numbering).
///
/// [`AddonFile::seed`]: sidestick_core::game::addon::AddonFile::seed
pub fn load_seeded(file: &Path, seeds: &[GameInputs]) -> Result<Loaded, String> {
    load_with(file, &presets::load().0, seeds)
}

fn load_with(file: &Path, presets: &Presets, seeds: &[GameInputs]) -> Result<Loaded, String> {
    let text =
        std::fs::read_to_string(file).map_err(|e| format!("can't read {}: {e}", file.display()))?;
    let mut profile =
        parse_profile_seeded(&text, seeds).map_err(|e| format!("{}:\n{e}", file.display()))?;
    // A preset missing: the profile still loads, that axis runs straight (its setup stays the default), and the GUI
    // marks its line; `check` and the session log say it.
    for missing in preset::mount(&mut profile, presets) {
        crate::session_log::quiet(&format!(
            "{}: {missing} (straight until it's back)",
            file.display()
        ));
    }
    // An LED preset missing: its buttons' LEDs stay dark (DESIGN.md "The LED canvas", point 16).
    for missing in sidestick_core::led_preset::mount(&mut profile, presets) {
        crate::session_log::quiet(&format!(
            "{}: {missing} (its LEDs dark until it's back)",
            file.display()
        ));
    }
    // A macro preset missing: its buttons do nothing (DESIGN.md "The stack editor", point 9); a loop through one, said.
    for missing in sidestick_core::macro_preset::mount(&mut profile, presets) {
        crate::session_log::quiet(&format!("{}: {missing}", file.display()));
    }
    // A saturation preset missing: its axes are as their curves are (DESIGN.md "Saturation").
    for missing in sidestick_core::saturation::mount(&mut profile, presets) {
        crate::session_log::quiet(&format!("{}: {missing}", file.display()));
    }
    Ok(Loaded {
        file: file.to_path_buf(),
        profile,
    })
}

/// What the files say about themselves (name, modified time, size): when it hasn't changed, nothing needs
/// reading again. `dirs`: their `.toml` files and archives (`.parked`); `files`: as they are (missing ones count too).
pub type Stamp = Vec<(PathBuf, Option<std::time::SystemTime>, u64)>;

pub fn stamp(dirs: &[PathBuf], files: &[PathBuf]) -> Stamp {
    let mut all: Vec<PathBuf> = files.to_vec();
    for dir in dirs {
        if let Ok(entries) = std::fs::read_dir(dir) {
            all.extend(
                entries
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| {
                        p.extension().is_some_and(|x| {
                            x.eq_ignore_ascii_case("toml") || x.eq_ignore_ascii_case("parked")
                        })
                    }),
            );
        }
    }
    all.sort();
    all.into_iter()
        .map(|p| {
            let meta = std::fs::metadata(&p).ok();
            let modified = meta.as_ref().and_then(|m| m.modified().ok());
            let len = meta.map_or(0, |m| m.len());
            (p, modified, len)
        })
        .collect()
}

/// Every profile in the folder, by file name. A file that can't be read is left out and reported, and so
/// is a preset file that can't be read.
pub fn load_folder(dir: &Path) -> (Vec<Loaded>, Vec<String>) {
    load_folder_seeded(dir, &[])
}

/// [`load_folder`] for home's copies, as [`load_seeded`].
pub fn load_folder_seeded(dir: &Path, seeds: &[GameInputs]) -> (Vec<Loaded>, Vec<String>) {
    let (presets, mut problems) = presets::load();
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("toml"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    let mut loaded = Vec::new();
    for file in files {
        match load_with(&file, &presets, seeds) {
            Ok(l) => loaded.push(l),
            Err(e) => problems.push(e),
        }
    }
    (loaded, problems)
}

/// Which of these profiles was used last (by file name), if any.
pub fn last_used(profiles: &[Loaded]) -> Option<usize> {
    let name = std::fs::read_to_string(last_used_file()).ok()?;
    let name = name.trim();
    profiles.iter().position(|l| {
        l.file
            .file_name()
            .is_some_and(|f| f.to_string_lossy() == name)
    })
}

pub fn remember(profile: &Loaded) {
    if let Some(name) = profile.file.file_name() {
        let _ = std::fs::write(last_used_file(), name.to_string_lossy().as_bytes());
    }
}

/// A profile by file path, or by its name or file name in the profiles folder.
pub fn find(what: &str) -> Result<Loaded, String> {
    let path = Path::new(what);
    if path.is_file() {
        return load(path);
    }
    let dir = profiles_dir();
    let (all, _) = load_folder(&dir);
    let wanted = what.to_lowercase();
    all.into_iter()
        .find(|l| {
            l.profile.name.to_lowercase() == wanted
                || l.file
                    .file_stem()
                    .is_some_and(|s| s.to_string_lossy().to_lowercase() == wanted)
        })
        .ok_or_else(|| {
            format!(
                "no profile \"{what}\": give a file, or the name of a profile in {}",
                dir.display()
            )
        })
}

/// The archive of a profile's removed devices, next to it: `star-citizen.parked` (DESIGN.md "GUI", use case 3).
pub fn archive_path(profile: &Path) -> PathBuf {
    profile.with_extension("parked")
}

/// A profile's archive; none yet: empty.
pub fn load_archive(profile: &Path) -> Result<sidestick_core::park::Archive, String> {
    let path = archive_path(profile);
    match std::fs::read_to_string(&path) {
        Ok(text) => sidestick_core::park::parse_archive(&text)
            .map_err(|e| format!("{}: {e}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Default::default()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

/// Writes a profile's archive, the version before kept (numbered backups).
pub fn save_archive(profile: &Path, archive: &sidestick_core::park::Archive) -> Result<(), String> {
    let path = archive_path(profile);
    crate::safe_write::rewrite(&path, sidestick_core::park::write_archive(archive))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A profile's own files: the profile, its parked stacks and their numbered backups (`x.toml`, `x.toml.bak`,
/// `x.toml.bak2`…, `x.parked`, `x.parked.bak`…), sorted. What its backup zip holds.
pub fn own_files(file: &Path) -> Vec<PathBuf> {
    let (Some(dir), Some(stem)) = (file.parent(), file.file_stem()) else {
        return Vec::new();
    };
    let stem = stem.to_string_lossy().to_lowercase();
    let own = |name: &str| {
        let name = name.to_lowercase();
        [".toml", ".parked"].iter().any(|ext| {
            name.strip_prefix(&stem)
                .and_then(|rest| rest.strip_prefix(ext))
                .is_some_and(|rest| {
                    rest.is_empty()
                        || rest
                            .strip_prefix(".bak")
                            .is_some_and(|n| n.chars().all(|c| c.is_ascii_digit()))
                })
        })
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| p.is_file() && p.file_name().is_some_and(|n| own(&n.to_string_lossy())))
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// "Delete": the profile's file and its parked stacks go. `backups`: their numbered backups too (they're in the backup
/// zip made just before); otherwise they stay next to it, never loaded, the last safety net.
pub fn delete(file: &Path, backups: bool) -> Result<(), String> {
    std::fs::remove_file(file).map_err(|e| format!("can't delete {}: {e}", file.display()))?;
    let rest = if backups {
        own_files(file)
    } else {
        vec![archive_path(file)]
    };
    for f in rest {
        match std::fs::remove_file(&f) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("can't delete {}: {e}", f.display()));
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod own_files_tests {
    use super::*;

    #[test]
    fn a_profiles_own_files_and_delete() {
        let dir = std::env::temp_dir().join(format!("sidestick-own-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sc.toml");
        for f in [
            "sc.toml",
            "sc.toml.bak",
            "sc.toml.bak2",
            "sc.parked",
            "sc.parked.bak",
            "sc.toml.tmp",
            "sc2.toml",
            "sc-old.toml",
            "other.toml.bak",
        ] {
            std::fs::write(dir.join(f), f).unwrap();
        }
        let names = |files: Vec<PathBuf>| {
            files
                .iter()
                .map(|f| f.file_name().unwrap().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(
            names(own_files(&file)),
            [
                "sc.parked",
                "sc.parked.bak",
                "sc.toml",
                "sc.toml.bak",
                "sc.toml.bak2"
            ]
        );
        // A plain delete keeps the backups.
        delete(&file, false).unwrap();
        assert_eq!(
            names(own_files(&file)),
            ["sc.parked.bak", "sc.toml.bak", "sc.toml.bak2"]
        );
        // After a backup zip: everything of its own goes, nothing else.
        std::fs::write(&file, "again").unwrap();
        delete(&file, true).unwrap();
        assert!(own_files(&file).is_empty());
        assert!(dir.join("sc2.toml").exists() && dir.join("other.toml.bak").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
