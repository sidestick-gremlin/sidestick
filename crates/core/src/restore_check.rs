//! A backup zip's checks before a restore moves anything (DESIGN.md "Files, storage and import / export"): a sequential
//! read that stops as soon as some data isn't ours. Pure: the app reads the zip's directory (names and sizes, no data)
//! into [`check_listing`], then each entry, capped, into [`check_entry`]. **Only our names**: a file of the setup
//! ([`ours`]) is checked and stops the restore when it fails; any other is left out, not restored, and named in the
//! restore's note. The backup zips only our names, so both sides use the one list.

use std::collections::BTreeSet;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::config::{FORMAT_VERSION, PROFILE_FORMAT};
use crate::screen::picture::is_png;

/// The most a backup's files may hold in all (a real setup: about 75 MB, its captures included).
pub const MAX_TOTAL: u64 = 1 << 30;
/// The most one file may hold.
pub const MAX_ENTRY: u64 = 256 << 20;

/// Why a zip isn't restored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A name pointing outside the app folder (`..`, a drive), or not readable.
    NotOurs(String),
    /// Two entries with the same name (case aside, as Windows sees it).
    Twice(String),
    /// Over [`MAX_TOTAL`] in all, or a file over [`MAX_ENTRY`] (said or read).
    TooBig,
    /// A file that isn't text: all of SideStick's are, but the pictures.
    NotText(PathBuf),
    /// A user's own picture that isn't a PNG.
    NotPng(PathBuf),
    /// A file written by a newer version of the app.
    Newer(PathBuf, i64),
}

impl fmt::Display for Refused {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotOurs(name) => write!(f, "\"{name}\" points outside SideStick's folder"),
            Self::Twice(name) => write!(f, "\"{name}\" is in it twice"),
            Self::TooBig => write!(
                f,
                "too big for a SideStick backup (over {} MB in all, or {} MB in one file)",
                MAX_TOTAL >> 20,
                MAX_ENTRY >> 20
            ),
            Self::NotText(rel) => write!(f, "{} isn't a SideStick file (not text)", rel.display()),
            Self::NotPng(rel) => write!(f, "{} isn't a picture (not a PNG)", rel.display()),
            Self::Newer(rel, v) => write!(
                f,
                "{} is from a newer SideStick (format {v}): update SideStick first",
                rel.display()
            ),
        }
    }
}

/// One entry of the zip's directory: its name inside the app folder (None: it points outside), its size as the zip
/// says it, a folder or not.
#[derive(Debug, Clone)]
pub struct Listed {
    pub raw: String,
    pub rel: Option<PathBuf>,
    pub size: u64,
    pub dir: bool,
}

/// The setup's files at the app folder's top.
pub const TOP: &[&str] = &[
    "settings.toml",
    "bindings.toml",
    "checkup.toml",
    "health.toml",
    "known-programs.toml",
    "last-profile.txt",
];
/// The setup's folders, each with the kind of file it holds.
pub const FOLDERS: &[(&str, &str)] = &[
    ("profiles", "toml"),
    ("captures", "csv"),
    ("recordings", "csv"),
    ("crashes", "txt"),
    (PICTURES, "png"),
];
/// Our copies of the user's own pictures, and its `deleted/`.
pub const PICTURES: &str = "icons";
/// The preset kinds' folders, under `profiles/presets` (each with its `deleted/`).
pub const PRESET_KINDS: &[&str] = &["curves", "leds", "macros", "saturations", "signals"];
/// The safety copies of "Remove this device…" (H26): `deleted/<device> <date>/`, each holding the files it changed or
/// deleted at their own places in the app folder (`bindings.toml`, `profiles/x.toml`, `captures/x.csv`…).
pub const DELETED: &str = "deleted";
/// Ours but not the setup, never backed up nor restored: the session logs, the markers of what runs now, the
/// add-ons (programs the user installs, each from its own download: a backup of exes is no setup).
pub const RUNTIME: &[&str] = &[
    "logs",
    "addons",
    "engine-on.txt",
    "leds-in-use.txt",
    "restore-result.txt",
    "update-result.toml",
];

/// Left out of a restore without a word: the session logs and the markers stay as they are here.
pub fn skipped(rel: &Path) -> bool {
    RUNTIME.iter().any(|r| rel.starts_with(r))
}

/// A file of the setup, by its place in the app folder (case aside), its numbered backups (`.bak`, `.bak2`…) included.
pub fn ours(rel: &Path) -> bool {
    let parts: Vec<String> = (rel.components())
        .map(|c| c.as_os_str().to_string_lossy().to_lowercase())
        .collect();
    let Some((file, dirs)) = parts.split_last() else {
        return false;
    };
    if let [deleted, _copy, rest @ ..] = &parts[..]
        && deleted == DELETED
        && !rest.is_empty()
    {
        return ours(&rest.iter().collect::<PathBuf>());
    }
    let file = unbacked(file);
    let ext = |e: &str| {
        file.strip_suffix(e)
            .is_some_and(|s| s.ends_with('.') && s.len() > 1)
    };
    let dirs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    match dirs[..] {
        [] => TOP.contains(&file),
        ["profiles"] => ext("toml") || ext("parked"),
        ["profiles", "presets", kind] | ["profiles", "presets", kind, "deleted"] => {
            PRESET_KINDS.contains(&kind) && ext("toml")
        }
        [PICTURES, "deleted"] => ext("png"),
        [folder] => FOLDERS
            .iter()
            .any(|(f, e)| *f == folder && *f != "profiles" && ext(e)),
        _ => false,
    }
}

/// A file's name without its backup's ending: `sc.toml.bak2` is `sc.toml`.
fn unbacked(file: &str) -> &str {
    match file.rfind(".bak") {
        Some(i) if file[i + 4..].chars().all(|c| c.is_ascii_digit()) => &file[..i],
        _ => file,
    }
}

/// The zip's directory checked before any data is read: every name inside the app folder, ours there once, their
/// sizes under the caps. Returns the names left out, not ours (the logs and the markers aside: not a word about them).
pub fn check_listing(listed: &[Listed]) -> Result<Vec<String>, Refused> {
    let mut left_out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut total: u64 = 0;
    for l in listed {
        let Some(rel) = &l.rel else {
            return Err(Refused::NotOurs(l.raw.clone()));
        };
        if l.dir || skipped(rel) {
            continue;
        }
        if !ours(rel) {
            left_out.push(l.raw.clone());
            continue;
        }
        let key = rel.to_string_lossy().replace('\\', "/").to_lowercase();
        if !seen.insert(key) {
            return Err(Refused::Twice(l.raw.clone()));
        }
        total = total.saturating_add(l.size);
        if l.size > MAX_ENTRY || total > MAX_TOTAL {
            return Err(Refused::TooBig);
        }
    }
    Ok(left_out)
}

fn is_picture(rel: &Path) -> bool {
    let first = rel.components().next();
    first.is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(PICTURES))
}

/// What a file of the setup holds: text, or a PNG for a user's own picture.
pub fn readable(rel: &Path, data: &[u8]) -> bool {
    match is_picture(rel) {
        true => is_png(data),
        false => is_text(data),
    }
}

/// Text, as every other file SideStick writes: UTF-8 (a program or a picture never is). A file a blue screen filled with
/// zeros still is: it goes back as it was.
fn is_text(data: &[u8]) -> bool {
    std::str::from_utf8(data).is_ok()
}

/// A file read from the zip: text (a PNG for a picture), and not from a newer format. Only a `format` this version can read and that is
/// newer refuses: a file without one (a capture, a broken profile kept aside) goes back as it is.
pub fn check_entry(rel: &Path, data: &[u8]) -> Result<(), Refused> {
    if !readable(rel, data) {
        return Err(match is_picture(rel) {
            true => Refused::NotPng(rel.to_path_buf()),
            false => Refused::NotText(rel.to_path_buf()),
        });
    }
    let Some(ours) = format_of(rel) else {
        return Ok(());
    };
    let text = std::str::from_utf8(data).expect("checked");
    match text
        .parse::<toml::Table>()
        .ok()
        .and_then(|t| t.get("format")?.as_integer())
    {
        Some(v) if v > ours => Err(Refused::Newer(rel.to_path_buf(), v)),
        _ => Ok(()),
    }
}

/// The format this version reads for a file of the setup: profiles, their parked stacks, presets, bindings and
/// settings. None: a file without a format of ours.
fn format_of(rel: &Path) -> Option<i64> {
    let ext = rel.extension()?.to_str()?;
    let top = rel == Path::new("bindings.toml") || rel == Path::new("settings.toml");
    match ext {
        "toml" if top => Some(i64::from(FORMAT_VERSION)),
        "toml" if rel.starts_with("profiles") => Some(i64::from(PROFILE_FORMAT)),
        "parked" if rel.starts_with("profiles") => Some(crate::park::ARCHIVE_FORMAT),
        _ => None,
    }
}

/// The names left out, said short: one line per top-level entry, a folder with its count (`profiles-backup/ (24)`), at
/// most [`SAID`] lines, the rest as `+N` (a folder of copies holds hundreds; words-free: the GUI says them in a sentence
/// of its own).
pub fn summarize(names: &[String]) -> Vec<String> {
    let mut groups: Vec<(String, usize, bool)> = Vec::new();
    for name in names {
        let name = name.replace('\\', "/");
        let (top, inside) = match name.split_once('/') {
            Some((top, _)) => (top.to_string(), true),
            None => (name.clone(), false),
        };
        match groups
            .iter_mut()
            .find(|(t, _, i)| *t == top && *i == inside)
        {
            Some(g) => g.1 += 1,
            None => groups.push((top, 1, inside)),
        }
    }
    let mut out: Vec<String> = (groups.iter().take(SAID))
        .map(|(top, n, inside)| match inside {
            true => format!("{top}/ ({n})"),
            false => top.clone(),
        })
        .collect();
    if groups.len() > SAID {
        out.push(format!("+{}", groups.len() - SAID));
    }
    out
}

/// The most lines [`summarize`] gives.
pub const SAID: usize = 8;

#[cfg(test)]
mod tests {
    use super::*;

    fn listed(name: &str, size: u64) -> Listed {
        Listed {
            raw: name.into(),
            rel: Some(PathBuf::from(name)),
            size,
            dir: false,
        }
    }

    #[test]
    fn the_directory_is_checked_before_any_data() {
        let ok = [listed("bindings.toml", 10), listed("profiles/sc.toml", 10)];
        assert_eq!(check_listing(&ok), Ok(vec![]));
        // A name outside the app folder.
        let out = Listed {
            rel: None,
            ..listed("../evil.toml", 1)
        };
        assert_eq!(
            check_listing(&[out]),
            Err(Refused::NotOurs("../evil.toml".into()))
        );
        // Twice, case aside.
        let twice = [listed("profiles/SC.toml", 1), listed("profiles/sc.toml", 1)];
        assert!(matches!(check_listing(&twice), Err(Refused::Twice(_))));
        // Too big: one file, or all of them.
        assert_eq!(
            check_listing(&[listed("captures/a.csv", MAX_ENTRY + 1)]),
            Err(Refused::TooBig)
        );
        let many: Vec<_> = (0..5)
            .map(|i| listed(&format!("captures/c{i}.csv"), MAX_ENTRY))
            .collect();
        assert_eq!(check_listing(&many), Err(Refused::TooBig));
        // The logs aren't restored: not counted.
        assert_eq!(
            check_listing(&[listed("logs/big.log", MAX_TOTAL * 2)]),
            Ok(vec![])
        );
    }

    #[test]
    fn a_file_that_isnt_text_stops_the_restore() {
        let rel = Path::new("profiles/sc.toml");
        assert_eq!(check_entry(rel, b"format = 1\n"), Ok(()));
        assert_eq!(
            check_entry(Path::new("tool.exe"), b"MZ\x90\x00\x03"),
            Err(Refused::NotText("tool.exe".into()))
        );
        assert!(check_entry(Path::new("x.png"), &[0x89, 0x50, 0xff, 0xfe]).is_err());
        // Any text name passes: the user's own leftovers (settings.toml.before-drawing, a folder of copies).
        assert_eq!(
            check_entry(Path::new("settings.toml.before-drawing"), b"a = 1"),
            Ok(())
        );
        // Zeroed by a blue screen: back as it was, not a reason to refuse the whole zip.
        assert_eq!(check_entry(Path::new("profiles/sc.toml"), &[0; 64]), Ok(()));
    }

    #[test]
    fn a_picture_is_a_png() {
        let (rel, png) = (
            Path::new("icons/arm-1f3a9c2e.png"),
            b"\x89PNG\r\n\x1a\n\xff",
        );
        assert_eq!(check_entry(rel, png), Ok(()));
        for wrong in [&b"MZ\x90\x00"[..], b"format = 1", b""] {
            assert_eq!(check_entry(rel, wrong), Err(Refused::NotPng(rel.into())));
        }
        // Nowhere else.
        assert!(check_entry(Path::new("profiles/sc.toml"), png).is_err());
    }

    #[test]
    fn a_newer_format_stops_the_restore_an_unreadable_one_doesnt() {
        let newer = b"format = 3\n[profile]\nname = \"x\"\n";
        for rel in [
            "profiles/sc.toml",
            "bindings.toml",
            "settings.toml",
            "profiles/presets/curves/soft.toml",
        ] {
            assert_eq!(
                check_entry(Path::new(rel), newer),
                Err(Refused::Newer(rel.into(), 3)),
                "{rel}"
            );
        }
        assert!(matches!(
            check_entry(Path::new("profiles/sc.parked"), b"format = 7\n"),
            Err(Refused::Newer(_, 7))
        ));
        // Ours, no format, broken or not a config: back as they are.
        assert_eq!(
            check_entry(Path::new("profiles/sc.toml"), b"[profile\n"),
            Ok(())
        );
        assert_eq!(
            check_entry(Path::new("profiles/sc.toml.bad"), newer),
            Ok(())
        );
        assert_eq!(
            check_entry(Path::new("health.toml"), b"format = 9\n"),
            Ok(())
        );
        assert_eq!(check_entry(Path::new("captures/a.csv"), b"t,x\n"), Ok(()));
    }
    #[test]
    fn only_our_names_go_back_the_rest_is_named() {
        for rel in [
            "settings.toml",
            "Bindings.toml",
            "bindings.toml.bak7",
            "profiles/sc.toml",
            "profiles/sc.toml.bak",
            "profiles/sc.parked",
            "profiles/presets/curves/soft.toml",
            "profiles/presets/leds/deleted/red.toml.bak2",
            "profiles/presets/signals/on.toml",
            "captures/c1.csv",
            "recordings/record-x.csv",
            "crashes/crash-1.txt",
            "icons/Master arm-1f3a9c2e.png",
            "icons/deleted/Master arm-1f3a9c2e.png",
            "deleted/stick 2026-12-10/bindings.toml",
            "deleted/stick 2026-12-10/profiles/sc.toml",
            "deleted/stick 2026-12-10/captures/c1.csv",
        ] {
            assert!(ours(Path::new(rel)), "{rel}");
        }
        for rel in [
            "settings.toml.before-drawing",
            "profiles-backup/sc.toml",
            "profiles/archive/sc.toml",
            "profiles/presets/deleted/old.toml",
            "tools/notepad.exe",
            "profiles/sc.toml.bad",
            "profiles/.toml",
            "captures/c1.toml",
            "icons/arm.exe",
            "icons/mine/arm.png",
            "engine-on.txt",
            "deleted/bindings.toml",
            "deleted/stick/tools/notepad.exe",
            "deleted/stick/deleted/x/bindings.toml.bad",
        ] {
            assert!(!ours(Path::new(rel)), "{rel}");
        }
        let zip = [
            listed("profiles/sc.toml", 1),
            listed("tools/notepad.exe", MAX_TOTAL * 2),
            listed("settings.toml.before-drawing", 1),
            listed("engine-on.txt", 1),
            listed("logs/s.log", 1),
        ];
        assert_eq!(
            check_listing(&zip),
            Ok(vec![
                "tools/notepad.exe".to_string(),
                "settings.toml.before-drawing".to_string()
            ]),
            "named, not counted, not refused; the markers and logs without a word"
        );
    }
    #[test]
    fn the_names_left_out_are_said_short() {
        let names: Vec<String> = [
            "settings.toml.before-drawing",
            "profiles-backup/a.toml",
            "profiles-backup/b.toml",
        ]
        .into_iter()
        .map(String::from)
        .chain((0..20).map(|i| format!("old-{i}.txt")))
        .collect();
        let said = summarize(&names);
        assert_eq!(said[0], "settings.toml.before-drawing");
        assert_eq!(said[1], "profiles-backup/ (2)");
        assert_eq!(said.len(), SAID + 1);
        assert_eq!(said[SAID], "+14", "22 entries, 8 said");
    }
}
