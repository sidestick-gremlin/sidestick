//! `backup` / `restore`: the whole app folder (profiles, bindings, what the app remembers) in one zip.

use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::Shell::{FOLDERID_Documents, FOLDERID_Downloads, SHGetKnownFolderPath};
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

use crate::profiles::app_dir;

/// Where backups go by default: `Documents\SideStick backups` (wherever Windows keeps Documents, OneDrive
/// included).
pub(crate) fn default_folder() -> PathBuf {
    // Tests on a copy of the app folder keep their zips and exports beside it, never in the real Documents.
    if let Some(dir) = std::env::var_os("SIDESTICK_BACKUPS") {
        return PathBuf::from(dir);
    }
    known_folder(&FOLDERID_Documents)
        .or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents")))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("SideStick backups")
}

/// The user's Downloads, wherever Windows keeps it.
pub(crate) fn downloads() -> Option<PathBuf> {
    known_folder(&FOLDERID_Downloads)
}

fn known_folder(id: &windows_sys::core::GUID) -> Option<PathBuf> {
    // SAFETY: on success `path` is a nul-terminated string of Windows', read once then freed.
    unsafe {
        let mut path = std::ptr::null_mut();
        if SHGetKnownFolderPath(id, 0, std::ptr::null_mut(), &mut path) != 0 {
            return None;
        }
        let len = (0..).take_while(|&i| *path.add(i) != 0).count();
        let s = String::from_utf16_lossy(std::slice::from_raw_parts(path, len));
        CoTaskMemFree(path.cast());
        Some(PathBuf::from(s))
    }
}

pub(crate) fn stamp() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { GetLocalTime(&mut t) };
    format!(
        "{}-{:02}-{:02}_{:02}-{:02}-{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    )
}

/// Every file under the app folder, relative to it.
fn files(dir: &Path, under: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files(&path, under, out);
        } else if let Ok(rel) = path.strip_prefix(under) {
            out.push(rel.to_path_buf());
        }
    }
}

/// A profile zip's comment: how `restore` tells it from a full backup.
const PROFILE_ZIP: &str = "SideStick: one profile";
/// The same before the app was called SideStick: still read, or a restore would take one profile for a whole setup.
const OLD_PROFILE_ZIP: &str = "gremlin-rs: one profile";

/// Writes `files` (each: where it is, its path in the zip) into a new zip at `zip_path`, with this comment if any.
/// Under a temp name, flushed to disk, then renamed: a zip that's there is whole, so a delete after it never loses
/// both (a power cut right after "Delete" with Archive).
fn write_zip(
    files: &[(PathBuf, PathBuf)],
    zip_path: &Path,
    comment: Option<&str>,
) -> Result<(), String> {
    let mut tmp_name = zip_path.file_name().unwrap_or_default().to_os_string();
    tmp_name.push(".tmp");
    let tmp = zip_path.with_file_name(tmp_name);
    let written = write_zip_to(files, &tmp, comment).and_then(|()| {
        std::fs::rename(&tmp, zip_path)
            .map_err(|e| format!("can't write {}: {e}", zip_path.display()))
    });
    if written.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    written
}

fn write_zip_to(
    files: &[(PathBuf, PathBuf)],
    zip_path: &Path,
    comment: Option<&str>,
) -> Result<(), String> {
    let file =
        File::create(zip_path).map_err(|e| format!("can't create {}: {e}", zip_path.display()))?;
    let mut zip = ZipWriter::new(file);
    let fail = |e: &dyn std::fmt::Display| format!("can't write {}: {e}", zip_path.display());
    if let Some(c) = comment {
        zip.set_comment(c).map_err(|e| fail(&e))?;
    }
    for (from, rel) in files {
        let mut data = Vec::new();
        File::open(from)
            .and_then(|mut f| f.read_to_end(&mut data))
            .map_err(|e| format!("can't read {}: {e}", from.display()))?;
        let name = rel.to_string_lossy().replace('\\', "/");
        zip.start_file(name, SimpleFileOptions::default())
            .map_err(|e| fail(&e))?;
        zip.write_all(&data).map_err(|e| fail(&e))?;
    }
    zip.finish()
        .map_err(|e| fail(&e))?
        .sync_all()
        .map_err(|e| fail(&e))
}

/// A profile zip ("Archive", one profile), not a whole setup.
pub(crate) fn is_profile_zip<R: Read + std::io::Seek>(zip: &ZipArchive<R>) -> bool {
    [PROFILE_ZIP, OLD_PROFILE_ZIP]
        .map(str::as_bytes)
        .contains(&zip.comment())
}

/// A zip's files: each one's path in the app folder and its content.
pub(crate) type Files = Vec<(PathBuf, Vec<u8>)>;

/// A backup zip read and checked before anything moves (DESIGN.md "Files, storage and import / export":
/// "a sequential read, stop as soon as some data aren't gremlin's"): its directory first (every name in the
/// app folder and there once, the sizes under the caps), then each file in turn, capped whatever the zip says, text and
/// not from a newer format. The session logs are left out. Returns whether it's a profile zip, and its files.
/// A zip read and checked: a profile zip or not, our files in it, the names left out (not ours).
#[derive(Debug)]
pub(crate) struct Checked {
    pub profile_zip: bool,
    pub files: Files,
    pub left_out: Vec<String>,
}

pub(crate) fn read_checked(zip_path: &Path) -> Result<Checked, String> {
    use sidestick_core::restore_check::{self as check, Listed, Refused};
    let shown = zip_path.display();
    let file = File::open(zip_path).map_err(|e| format!("can't open {shown}: {e}"))?;
    let mut zip = ZipArchive::new(file).map_err(|e| format!("{shown} isn't a backup zip: {e}"))?;
    let refused = |r: Refused| format!("{shown}: {r}");
    // 1. The directory: names and sizes, no data read.
    let mut listed = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let e = zip.by_index_data(i).map_err(|e| format!("{shown}: {e}"))?;
        listed.push(Listed {
            raw: String::from_utf8_lossy(e.name_raw()).into_owned(),
            rel: e.enclosed_name(),
            size: e.size(),
            dir: e.is_dir(),
        });
    }
    let left_out = check::check_listing(&listed).map_err(refused)?;
    // 2. Each file in turn, stopped at the first that isn't ours.
    let mut out = Vec::new();
    let mut total: u64 = 0;
    for (i, l) in listed.iter().enumerate() {
        let Some(rel) = &l.rel else { continue };
        if l.dir || check::skipped(rel) || !check::ours(rel) {
            continue;
        }
        let entry = zip.by_index(i).map_err(|e| format!("{shown}: {e}"))?;
        let mut data = Vec::new();
        // A size the zip says can lie: never more than it said, nor than the caps.
        let cap = l.size.min(check::MAX_ENTRY);
        entry
            .take(cap + 1)
            .read_to_end(&mut data)
            .map_err(|e| format!("{shown}: {e}"))?;
        total += data.len() as u64;
        if data.len() as u64 > cap || total > check::MAX_TOTAL {
            return Err(refused(Refused::TooBig));
        }
        check::check_entry(rel, &data).map_err(refused)?;
        out.push((rel.clone(), data));
    }
    Ok(Checked {
        profile_zip: is_profile_zip(&zip),
        files: out,
        // Said short: a folder of copies would name hundreds.
        left_out: check::summarize(&left_out),
    })
}

/// A file a backup takes: one of ours (`restore_check::ours`), text and under the restore's cap. The same rules both
/// ways, so a backup of ours always goes back whole.
fn backed_up(app: &Path, rel: &Path) -> bool {
    sidestick_core::restore_check::ours(rel) && !left_out(app, rel)
}

/// The app folder holds a setup to back up: one file of ours at least (a new PC, or a folder of markers and strays,
/// has none: a restore then has nothing to zip first, not an error).
pub(crate) fn has_setup() -> bool {
    let app = app_dir();
    let mut list = Vec::new();
    files(&app, &app, &mut list);
    list.iter().any(|rel| backed_up(&app, rel))
}

fn left_out(app: &Path, rel: &Path) -> bool {
    use sidestick_core::restore_check::{MAX_ENTRY, readable};
    let path = app.join(rel);
    let big = std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_ENTRY);
    big || std::fs::read(path).is_ok_and(|d| !readable(rel, &d))
}

/// The whole setup zipped into `folder` (default: Documents\SideStick backups), the session logs left out: Settings'
/// "Back up everything" and the restore's backup of before (DESIGN.md "Files, storage and import / export"). Quiet.
pub(crate) fn backup_setup(folder: Option<&Path>) -> Result<PathBuf, String> {
    let app = app_dir();
    let mut list = Vec::new();
    files(&app, &app, &mut list);
    list.retain(|rel| backed_up(&app, rel));
    list.sort();
    if list.is_empty() {
        return Err(format!("nothing to back up: {} is empty", app.display()));
    }
    let folder = folder.map_or_else(default_folder, Path::to_path_buf);
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("can't create {}: {e}", folder.display()))?;
    let zip_path = folder.join(format!("SideStick {}.zip", stamp()));
    let pairs: Vec<_> = list
        .iter()
        .map(|rel| (app.join(rel), rel.clone()))
        .collect();
    write_zip(&pairs, &zip_path, None)?;
    Ok(zip_path)
}

/// Zips the app folder into `folder` (default: Documents\SideStick backups). Returns the zip's path.
pub fn backup(folder: Option<&Path>) -> Result<PathBuf, String> {
    let app = app_dir();
    let mut list = Vec::new();
    files(&app, &app, &mut list);
    list.retain(|rel| backed_up(&app, rel));
    if list.is_empty() {
        return Err(format!("nothing to back up: {} is empty", app.display()));
    }
    list.sort();
    let folder = folder.map_or_else(default_folder, Path::to_path_buf);
    std::fs::create_dir_all(&folder)
        .map_err(|e| format!("can't create {}: {e}", folder.display()))?;
    let zip_path = folder.join(format!("SideStick {}.zip", stamp()));
    let pairs: Vec<_> = list
        .iter()
        .map(|rel| (app.join(rel), rel.clone()))
        .collect();
    write_zip(&pairs, &zip_path, None)?;
    println!(
        "Backed up {} from {}:",
        crate::devices::count(list.len(), "file", "files"),
        app.display()
    );
    for rel in &list {
        println!("   {}", rel.display());
    }
    println!("into {}", zip_path.display());
    Ok(zip_path)
}

/// A profile zip's preset that's already there stays: other profiles may use it, maybe
/// edited since. From a full backup, everything goes back.
fn keep_existing(profile_zip: bool, rel: &Path) -> bool {
    profile_zip && rel.starts_with(Path::new("profiles").join("presets"))
}

/// Puts a backup back. The current files are backed up first, so a restore can be undone the same way.
pub fn restore(zip_path: &Path) -> Result<(), String> {
    // Never under the app's feet: its window would save its copy over what comes back.
    if sidestick_gui::single::running() {
        return Err("SideStick is running: close it first (Quit, in its tray menu)".to_string());
    }
    // Read and checked whole first: nothing moves for a zip that isn't ours.
    let Checked {
        profile_zip,
        files,
        left_out,
    } = read_checked(zip_path)?;
    let app = app_dir();
    if has_setup() {
        println!("First, a backup of what's there now:");
        backup(zip_path.parent())?;
    }
    let (mut restored, mut kept) = (Vec::new(), Vec::new());
    for (rel, data) in files {
        let target = app.join(&rel);
        if keep_existing(profile_zip, &rel) && target.exists() {
            kept.push(rel);
            continue;
        }
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)
                .map_err(|e| format!("can't create {}: {e}", dir.display()))?;
        }
        // Each file whole or not at all (a failure halfway leaves files as they were or as restored, never half).
        crate::safe_write::write(&target, data)
            .map_err(|e| format!("can't write {}: {e}", target.display()))?;
        restored.push(rel);
    }
    println!(
        "Restored {} into {}:",
        crate::devices::count(restored.len(), "file", "files"),
        app.display()
    );
    for rel in &restored {
        println!("   {}", rel.display());
    }
    if !kept.is_empty() {
        println!("Kept, already there (other profiles may use them):");
        for rel in &kept {
            println!("   {}", rel.display());
        }
    }
    if !left_out.is_empty() {
        println!("Left out, not SideStick's:");
        for name in &left_out {
            println!("   {name}");
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_profile_zip_keeps_the_presets_already_there() {
        let preset = Path::new("profiles")
            .join("presets")
            .join("curves")
            .join("soft.toml");
        let profile = Path::new("profiles").join("sc.toml");
        assert!(keep_existing(true, &preset));
        assert!(
            !keep_existing(true, &profile),
            "the profile itself goes back"
        );
        assert!(
            !keep_existing(false, &preset),
            "a full backup puts everything back"
        );

        // The comment is how `restore` knows.
        let dir = std::env::temp_dir().join(format!("sidestick-zip-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sc.toml");
        std::fs::write(&file, "profile").unwrap();
        let zip_path = dir.join("p.zip");
        write_zip(&[(file, profile)], &zip_path, Some(PROFILE_ZIP)).unwrap();
        let zip = ZipArchive::new(File::open(&zip_path).unwrap()).unwrap();
        assert_eq!(zip.comment(), PROFILE_ZIP.as_bytes());
        // An old "Archive" zip goes through the checked read too (the change log promises it still goes back).
        let c = read_checked(&zip_path).unwrap();
        assert!(c.profile_zip && c.files.len() == 1 && c.left_out.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// One made before the app was called SideStick: still one profile, never a whole setup ("Restore" would replace
    /// everything by it).
    #[test]
    fn an_old_names_profile_zip_is_still_one_profile() {
        let (dir, old) = zip_of("old", &[("profiles/sc.toml", b"format = 1\n")]);
        let zip = dir.join("old.zip");
        let files = [(dir.join("f0"), PathBuf::from("profiles/sc.toml"))];
        write_zip(&files, &zip, Some(OLD_PROFILE_ZIP)).unwrap();
        assert!(read_checked(&zip).unwrap().profile_zip);
        let why = crate::transfer::read_backup(&zip).unwrap_err();
        assert!(why.contains("holds one profile"), "{why}");
        // A whole setup's backup has no name in it: an old one is read as any.
        assert!(crate::transfer::read_backup(&old).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A zip of these (path in the zip, content), in a temp folder of its own.
    fn zip_of(tag: &str, entries: &[(&str, &[u8])]) -> (PathBuf, PathBuf) {
        let dir =
            std::env::temp_dir().join(format!("sidestick-check-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let pairs: Vec<_> = (entries.iter().enumerate())
            .map(|(i, (rel, data))| {
                let from = dir.join(format!("f{i}"));
                std::fs::write(&from, data).unwrap();
                (from, PathBuf::from(rel))
            })
            .collect();
        let zip_path = dir.join("b.zip");
        write_zip(&pairs, &zip_path, None).unwrap();
        (dir, zip_path)
    }

    #[test]
    fn our_files_go_back_the_rest_is_left_out_and_named() {
        let (dir, zip) = zip_of(
            "ours",
            &[
                ("profiles/sc.toml", b"format = 1\n"),
                ("settings.toml.before-drawing", b"a = 1\n"),
                ("captures/a.csv", b"t,x\n"),
                ("logs/session.log", b"\0binary log, left out"),
                ("tools/notepad.exe", b"MZ\x90\0"),
            ],
        );
        let c = read_checked(&zip).unwrap();
        assert!(!c.profile_zip);
        let names: Vec<_> = c.files.iter().map(|(r, _)| r.clone()).collect();
        assert_eq!(
            names,
            [
                PathBuf::from("profiles/sc.toml"),
                PathBuf::from("captures/a.csv")
            ]
        );
        assert_eq!(
            c.left_out,
            ["settings.toml.before-drawing", "tools/ (1)"],
            "not ours: named, not read; the logs without a word"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_zip_that_isnt_ours_moves_nothing() {
        for (tag, rel, data, why) in [
            (
                "bin",
                "profiles/presets/curves/x.toml",
                &b"MZ\x90\0"[..],
                "not text",
            ),
            ("newer", "bindings.toml", &b"format = 2\n"[..], "newer"),
            ("out", "../evil.toml", &b"a = 1\n"[..], "points outside"),
        ] {
            let (dir, zip) = zip_of(tag, &[("profiles/sc.toml", b"format = 1\n"), (rel, data)]);
            let err = read_checked(&zip).unwrap_err();
            assert!(err.contains(why), "{tag}: {err}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
    /// Every name the app joins onto its folder in its source (the app's and the GUI's) is on the backup's list, or kept
    /// out on purpose (a new kind of file forgotten in the list would be lost by a restore).
    #[test]
    fn every_file_the_app_writes_is_on_the_backups_list() {
        use sidestick_core::restore_check::{FOLDERS, PRESET_KINDS, RUNTIME, TOP};
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut found = Vec::new();
        for dir in ["app/src", "gui/src"] {
            let mut list = Vec::new();
            files(&root.join(dir), &root.join(dir), &mut list);
            for rel in list
                .iter()
                .filter(|r| r.extension().is_some_and(|e| e == "rs"))
            {
                let text = std::fs::read_to_string(root.join(dir).join(rel)).unwrap();
                for base in ["app_dir()", "presets_dir()"] {
                    for (i, _) in text.match_indices(base) {
                        let rest = text[i + base.len()..].trim_start();
                        let Some(name) = rest.strip_prefix(".join(\"") else {
                            continue;
                        };
                        let name = &name[..name.find('"').unwrap()];
                        found.push((base, name.to_string(), rel.display().to_string()));
                    }
                }
            }
        }
        assert!(found.len() > 10, "the scan finds them: {found:?}");
        // `presets/deleted`: the old place of deleted presets, only read to move them (presets.rs).
        let legacy = [("presets_dir()", "deleted")];
        for (base, name, file) in &found {
            let listed = match *base {
                "app_dir()" => {
                    TOP.contains(&name.as_str())
                        || FOLDERS.iter().any(|(f, _)| f == name)
                        || RUNTIME.contains(&name.as_str())
                }
                _ => PRESET_KINDS.contains(&name.as_str()),
            };
            assert!(
                listed || legacy.contains(&(*base, name.as_str())),
                "{file}: {base}.join(\"{name}\") isn't on restore_check's lists: back it up (TOP, FOLDERS, PRESET_KINDS) or say why not (RUNTIME)"
            );
        }
        // The preset kinds' own folder names.
        use crate::presets::{curves_dir, leds_dir, macros_dir, saturations_dir, signals_dir};
        for dir in [
            curves_dir(),
            leds_dir(),
            macros_dir(),
            saturations_dir(),
            signals_dir(),
        ] {
            let kind = dir.file_name().unwrap().to_string_lossy().to_string();
            assert!(PRESET_KINDS.contains(&kind.as_str()), "{kind}");
        }
    }
}
