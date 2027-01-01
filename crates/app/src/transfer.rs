//! A profile's export and import, and the whole setup's backup and restore (DESIGN.md "Files, storage and import /
//! export"; the rules are `sidestick_core::export`'s, the files here).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use sidestick_core::bindings::Bindings;
use sidestick_core::export::{self, ExportFile, Folder, Plan};
use sidestick_core::input::DeviceId;

use crate::profiles::{self, app_dir, archive_path, profiles_dir};

/// A profile's export, written at `to`: the profile, its parked stacks, the presets it links and the devices it needs.
pub fn export_profile(file: &Path, bindings: &Bindings, to: &Path) -> Result<(), String> {
    let read = |f: &Path| {
        std::fs::read_to_string(f).map_err(|e| format!("can't read {}: {e}", f.display()))
    };
    let text = read(file)?;
    let parked_file = archive_path(file);
    let parked = parked_file
        .exists()
        .then(|| read(&parked_file))
        .transpose()?;
    let mut keys = crate::presets::linked_in(&text);
    if let Some(p) = &parked {
        keys.extend(crate::presets::linked_in(p));
    }
    let mut presets = Vec::new();
    for (f, folder) in crate::presets::linked_files(&profiles_dir().join("presets"), &keys) {
        let kind = folder
            .components()
            .next()
            .and_then(|c| Folder::from_name(&c.as_os_str().to_string_lossy()));
        if let Some(folder) = kind {
            presets.push(export::FilePreset {
                folder,
                text: read(&f)?,
            });
        }
    }
    let out = export::export(&text, parked.as_deref(), presets, bindings)
        .map_err(|e| format!("{}: {e}", file.display()))?;
    if let Some(dir) = to.parent() {
        std::fs::create_dir_all(dir).map_err(|e| format!("can't create {}: {e}", dir.display()))?;
    }
    // Whole or not at all, flushed: "Export a copy, then delete" deletes right after.
    crate::safe_write::write(to, export::write(&out))
        .map_err(|e| format!("can't write {}: {e}", to.display()))
}

/// A name Windows takes for a file: the profile's name, the characters it refuses replaced, cut to
/// [`sidestick_core::preset::MAX_STEM`], a device's name (Con, Lpt1…) followed by "-profile".
pub fn file_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let cut: String = clean
        .chars()
        .take(sidestick_core::preset::MAX_STEM)
        .collect();
    let clean = cut.trim().trim_end_matches('.').trim();
    if clean.is_empty() {
        return "profile".to_string();
    }
    // Windows' device names, before the first dot: "Con" or "con.x" would be the console.
    let (head, tail) = clean.split_at(clean.find('.').unwrap_or(clean.len()));
    match sidestick_core::preset::reserved(head.trim_end()) {
        true => format!("{}-profile{tail}", head.trim_end()),
        false => clean.to_string(),
    }
}

/// Where "Export…" proposes to save, and where the delete's copy goes: Documents\SideStick backups.
pub fn export_path(name: &str, stamped: bool) -> PathBuf {
    let stem = match stamped {
        true => format!("{} {}", file_name(name), crate::backup::stamp()),
        false => file_name(name),
    };
    crate::backup::default_folder().join(format!("{stem}{}", export::EXTENSION))
}

/// The Save dialog's answer with the export's extension: a name typed without it ("SC" saved as "SC.toml") gets it, and a
/// number if that name is taken (the dialog only asked about the name typed).
pub fn export_file(path: PathBuf) -> PathBuf {
    let name = path
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().to_string());
    if name.to_lowercase().ends_with(export::EXTENSION) {
        return path;
    }
    let stem = name
        .strip_suffix(".toml")
        .or_else(|| name.strip_suffix(".TOML"))
        .unwrap_or(&name)
        .to_string();
    let dir = path.parent().map(Path::to_path_buf).unwrap_or_default();
    (1..)
        .map(|n| match n {
            1 => dir.join(format!("{stem}{}", export::EXTENSION)),
            n => dir.join(format!("{stem} ({n}){}", export::EXTENSION)),
        })
        .find(|p| !p.exists())
        .unwrap_or_else(|| dir.join(format!("{stem}{}", export::EXTENSION)))
}

/// An import read and planned, waiting for its ties' answers (if any).
#[derive(Debug, Clone)]
pub struct Pending {
    pub file: ExportFile,
    pub plan: Plan,
}

/// Reads an export file and finds its devices here. `names`: the profiles' names on this PC.
pub fn read_import(path: &Path, bindings: &Bindings, names: &[String]) -> Result<Pending, String> {
    let len = std::fs::metadata(path)
        .map_err(|e| format!("can't open {}: {e}", path.display()))?
        .len();
    if len > export::MAX_BYTES as u64 {
        return Err(format!(
            "{}: {}",
            path.display(),
            export::ExportError::TooBig
        ));
    }
    let text =
        std::fs::read_to_string(path).map_err(|e| format!("can't read {}: {e}", path.display()))?;
    let file = export::read(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let plan = export::plan(&file, bindings, names).map_err(|e| e.to_string())?;
    Ok(Pending { file, plan })
}

/// What an import did, for its notice.
#[derive(Debug, Clone)]
pub struct Done {
    pub name: String,
    pub file: PathBuf,
    /// The devices missing here, by their label in the file.
    pub missing: Vec<String>,
    /// The devices found here: (the label in the file, this PC's).
    pub found: Vec<(String, DeviceId)>,
    pub reused: usize,
    pub renamed: Vec<(String, String)>,
    /// Its game links another profile here has (they stay there).
    pub unlinked: Vec<String>,
}

/// The import, its ties answered. Everything is worked out first (the files' names, the bindings, the game links), then
/// written: the missing devices' bindings, the presets, the parked stacks, the profile last (a profile in the list means
/// its import is whole). A write that fails undoes the ones before:
/// the new files removed, the bindings put back as they were.
pub fn apply_import(
    pending: &Pending,
    picks: &BTreeMap<DeviceId, Option<DeviceId>>,
    bindings_path: &Path,
) -> Result<Done, String> {
    let (presets, _) = crate::presets::load();
    let out = export::apply(
        &pending.file,
        &pending.plan,
        picks,
        &presets,
        export::new_preset_id,
    )
    .map_err(|e| e.to_string())?;

    // 1. Worked out: nothing written yet.
    let mut new_files: Vec<(PathBuf, String)> = Vec::new();
    let claimed =
        |files: &[(PathBuf, String)]| files.iter().map(|(p, _)| p.clone()).collect::<Vec<_>>();
    for p in &out.presets {
        let dir = crate::presets::presets_dir().join(p.folder.name());
        let stem = sidestick_core::preset::file_stem(&preset_name(p)?);
        let path = crate::home::free_path_but(&dir, &stem, &claimed(&new_files));
        new_files.push((path, p.text.clone()));
    }
    let bindings = match out.missing.is_empty() {
        true => None,
        false => {
            let before = std::fs::read(bindings_path).ok();
            let mut bindings = crate::bindings::load(bindings_path)?;
            for mut b in out.missing.clone() {
                if bindings.get(b.id).is_none() {
                    b.color = Some(bindings.free_color());
                    bindings.devices.push(b);
                }
            }
            Some((before, bindings))
        }
    };
    let dir = profiles_dir();
    // A stray parked file of a name (none should be) makes it taken: never overwritten, never in the way.
    let path = crate::home::free_path_where(&dir, &crate::home::file_stem(&out.name), |p| {
        !archive_path(p).exists()
    });
    if let Some(parked) = &out.parked {
        new_files.push((archive_path(&path), parked.clone()));
    }
    // One game, one profile: a link another profile here has stays there (DESIGN.md "The Games dialog", point 7).
    let (others, _) = profiles::load_folder(&dir);
    let taken: Vec<String> = (others.iter())
        .flat_map(|l| l.profile.executables.iter().cloned())
        .collect();
    let (profile, unlinked) =
        export::drop_taken_links(&out.profile, &taken).map_err(|e| e.to_string())?;
    new_files.push((path.clone(), profile));

    // 2. Written, the profile last; undone on the first failure.
    let bindings = bindings
        .as_ref()
        .map(|(before, b)| (bindings_path, before.as_deref(), b));
    write_whole(bindings, &new_files)?;
    if let Ok(loaded) = profiles::load(&path) {
        profiles::remember(&loaded);
    }
    Ok(Done {
        name: out.name,
        file: path,
        missing: out.missing.iter().map(|b| b.label.clone()).collect(),
        found: out.found,
        reused: out.reused,
        renamed: out.renamed,
        unlinked,
    })
}

/// The bindings (where, as they were, as they'll be) then the files, in order; the first failure undoes the ones before:
/// the files written removed, the bindings put back (none before: removed).
fn write_whole(
    bindings: Option<(&Path, Option<&[u8]>, &sidestick_core::bindings::Bindings)>,
    files: &[(PathBuf, String)],
) -> Result<(), String> {
    let mut written: Vec<&Path> = Vec::new();
    let mut bindings_saved = false;
    let result = (|| {
        if let Some((path, _, b)) = bindings {
            crate::bindings::save(path, b)?;
            bindings_saved = true;
        }
        for (file, text) in files {
            if let Some(dir) = file.parent() {
                std::fs::create_dir_all(dir)
                    .map_err(|e| format!("can't create {}: {e}", dir.display()))?;
            }
            crate::safe_write::write(file, text)
                .map_err(|e| format!("can't write {}: {e}", file.display()))?;
            written.push(file);
        }
        Ok::<(), String>(())
    })();
    if result.is_err() {
        for file in &written {
            let _ = std::fs::remove_file(file);
        }
        if bindings_saved && let Some((path, before, _)) = bindings {
            let _ = match before {
                Some(text) => crate::safe_write::write(path, text),
                None => std::fs::remove_file(path),
            };
        }
    }
    result
}

fn preset_name(p: &export::FilePreset) -> Result<String, String> {
    let name =
        |r: Result<String, sidestick_core::config::ConfigError>| r.map_err(|e| e.to_string());
    use sidestick_core::config;
    match p.folder {
        Folder::Curves => name(config::parse_preset(&p.text).map(|p| p.name)),
        Folder::Leds => name(config::parse_led_preset(&p.text).map(|p| p.name)),
        Folder::Macros => name(config::parse_macro_preset(&p.text).map(|p| p.name)),
        Folder::Saturations => name(config::parse_saturation_preset(&p.text).map(|p| p.name)),
    }
}

// ---- The whole setup ----

/// Where the restore's note for the next launch is written: what happened, read once by the window.
pub fn restore_note() -> PathBuf {
    app_dir().join("restore-result.txt")
}

/// A backup's files, read whole and checked before anything moves (`backup::read_checked`): a profile's zip ("Archive",
/// one profile) or a zip with nothing of ours is refused. The session logs inside are left out (they stay as they are here),
/// as are the files that aren't ours (named: `left_out`).
pub fn read_backup(zip_path: &Path) -> Result<crate::backup::Checked, String> {
    let checked = crate::backup::read_checked(zip_path)?;
    let (profile_zip, out) = (checked.profile_zip, &checked.files);
    if profile_zip {
        return Err(format!(
            "{} holds one profile, not a whole setup",
            zip_path.display()
        ));
    }
    let ours = out.iter().any(|(rel, _)| {
        rel.starts_with("profiles")
            || rel == Path::new("bindings.toml")
            || rel == Path::new("settings.toml")
    });
    if !ours {
        return Err(format!(
            "{} isn't a SideStick backup (no profiles, bindings or settings in it)",
            zip_path.display()
        ));
    }
    Ok(checked)
}

/// What a restore did: the backup of the setup before it, the folder it was moved to.
#[derive(Debug)]
pub struct Restored {
    /// None: there was no setup to zip (a new PC).
    pub backup: Option<PathBuf>,
    pub aside: PathBuf,
    /// The zip's files that aren't SideStick's: not restored.
    pub left_out: Vec<String>,
}

/// The restore that replaces everything: the zip read and checked, the setup now zipped into
/// Documents\SideStick backups (when there is one: a new PC has none), the zip unpacked beside the app folder, then
/// swapped in: the app folder's content moved aside (the session logs stay), the unpacked content moved in. Each step
/// that fails undoes the ones before. The app must not run meanwhile: the window hands this to `restore-after` and quits.
pub fn restore_replace(zip_path: &Path) -> Result<Restored, String> {
    let crate::backup::Checked {
        files, left_out, ..
    } = read_backup(zip_path)?;
    let app = app_dir();
    let stamp = crate::backup::stamp();
    // Nothing of ours to zip (a new PC, only markers or strays): no backup of before, not an error.
    let backup = match crate::backup::has_setup() {
        true => Some(crate::backup::backup_setup(None)?),
        false => None,
    };
    // 1. Unpacked beside it: a failure here touches nothing of the setup.
    let staging = app.with_file_name(format!("SideStick restoring {stamp}"));
    let unpacked = files.iter().try_for_each(|(rel, data)| {
        let target = staging.join(rel);
        target
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| crate::safe_write::write(&target, data))
            .map_err(|e| format!("can't write {}: {e}", target.display()))
    });
    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&staging);
        return Err(e);
    }
    // 2. The setup now moved aside, whole.
    let aside = app.with_file_name(format!("SideStick before restore {stamp}"));
    std::fs::create_dir_all(&app).map_err(|e| format!("can't create {}: {e}", app.display()))?;
    let moved_out = move_all(&app, &aside, |name| name != "logs");
    let moved_out = match moved_out {
        Ok(m) => m,
        Err((m, e)) => {
            put_back(&m);
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
    };
    // 3. The backup moved in.
    match move_all(&staging, &app, |_| true) {
        Ok(_) => {
            let _ = std::fs::remove_dir_all(&staging);
            Ok(Restored {
                backup,
                aside,
                left_out,
            })
        }
        Err((moved_in, e)) => {
            put_back(&moved_in);
            put_back(&moved_out);
            let _ = std::fs::remove_dir_all(&staging);
            Err(e)
        }
    }
}

/// Each entry of `from` that `take` names, renamed into `to` (made if need be). What moved, or what moved before the
/// failure and why.
#[allow(clippy::type_complexity)]
fn move_all(
    from: &Path,
    to: &Path,
    take: impl Fn(&std::ffi::OsStr) -> bool,
) -> Result<Vec<(PathBuf, PathBuf)>, (Vec<(PathBuf, PathBuf)>, String)> {
    let mut moved = Vec::new();
    if let Err(e) = std::fs::create_dir_all(to) {
        return Err((moved, format!("can't create {}: {e}", to.display())));
    }
    let entries = match std::fs::read_dir(from) {
        Ok(e) => e,
        Err(e) => return Err((moved, format!("can't read {}: {e}", from.display()))),
    };
    for entry in entries.flatten() {
        if !take(&entry.file_name()) {
            continue;
        }
        let target = to.join(entry.file_name());
        match std::fs::rename(entry.path(), &target) {
            Ok(()) => moved.push((entry.path(), target)),
            Err(e) => {
                let why = format!("can't move {}: {e}", entry.path().display());
                return Err((moved, why));
            }
        }
    }
    Ok(moved)
}

/// Each move undone, the last first.
fn put_back(moved: &[(PathBuf, PathBuf)]) {
    for (from, to) in moved.iter().rev() {
        let _ = std::fs::rename(to, from);
    }
}

/// The note `restore-after` left for this launch, as a notice; read once (the file goes).
pub fn restore_said() -> Option<sidestick_core::notice::Notice> {
    use sidestick_core::notice::Notice;
    let path = restore_note();
    let text = std::fs::read_to_string(&path).ok()?;
    let _ = std::fs::remove_file(&path);
    let mut lines = text.lines();
    match lines.next()? {
        "ok" => Some(Notice::SetupRestored {
            backup: lines.next().filter(|l| !l.is_empty()).map(str::to_string),
            // The folder moved aside, then the names left out, one a line.
            left_out: lines.skip(1).map(str::to_string).collect(),
        }),
        _ => Some(Notice::RestoreFailed {
            why: lines.collect::<Vec<_>>().join(" "),
        }),
    }
}

// ---- Windows' Open and Save dialogs ----

/// What a picker is for: its filter (language-neutral: the app's name and the pattern), its folder at first, its name.
#[derive(Debug, Clone)]
pub struct Pick {
    pub save: bool,
    pub pattern: String,
    pub dir: PathBuf,
    pub name: String,
    /// `dir` is ours (made if it isn't there yet); never a game's folder.
    pub ours: bool,
}

impl Pick {
    pub fn export(name: &str) -> Self {
        let path = export_path(name, false);
        Self {
            save: true,
            pattern: "*.sidestick.toml".into(),
            dir: path.parent().map(Path::to_path_buf).unwrap_or_default(),
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            ours: true,
        }
    }

    pub fn import() -> Self {
        Self {
            save: false,
            pattern: "*.sidestick.toml".into(),
            dir: crate::backup::default_folder(),
            name: String::new(),
            ours: true,
        }
    }

    pub fn backup() -> Self {
        Self {
            save: false,
            pattern: "*.zip".into(),
            dir: crate::backup::default_folder(),
            name: String::new(),
            ours: true,
        }
    }

    /// "A picture of yours…", from where Windows was last.
    pub fn picture() -> Self {
        Self {
            save: false,
            pattern: "*.png;*.jpg;*.jpeg".into(),
            dir: PathBuf::new(),
            name: String::new(),
            ours: false,
        }
    }

    /// "Add or update an add-on…": the zip the user downloaded.
    pub fn addon() -> Self {
        Self {
            save: false,
            pattern: "*.zip".into(),
            dir: crate::backup::downloads().unwrap_or_default(),
            name: String::new(),
            ours: false,
        }
    }

    /// "Find it…": the file an add-on needs (`[needs]`), by its name only ("SimConnect.dll"), from where it was
    /// picked last, or Windows' own choice.
    pub fn needs(file: &str, last: Option<&Path>) -> Self {
        Self {
            save: false,
            pattern: file.to_string(),
            dir: last
                .and_then(Path::parent)
                .map(Path::to_path_buf)
                .unwrap_or_default(),
            name: String::new(),
            ours: false,
        }
    }

    /// Windows' dialog, on a thread of its own (it waits for the user): the path picked, if any.
    pub fn spawn(self) -> Option<std::thread::JoinHandle<Option<PathBuf>>> {
        std::thread::Builder::new()
            .name("file-picker".into())
            .spawn(move || self.show())
            .ok()
    }

    fn show(&self) -> Option<PathBuf> {
        use windows_sys::Win32::UI::Controls::Dialogs::{
            GetOpenFileNameW, GetSaveFileNameW, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR,
            OFN_OVERWRITEPROMPT, OFN_PATHMUSTEXIST, OPENFILENAMEW,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
        // SAFETY: called once on this new thread, before any COM use (the picker uses COM).
        unsafe {
            windows_sys::Win32::System::Com::CoInitializeEx(
                std::ptr::null(),
                windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED as u32,
            )
        };
        if self.ours {
            let _ = std::fs::create_dir_all(&self.dir);
        }
        let wide = |s: &str| s.encode_utf16().collect::<Vec<u16>>();
        // "SideStick (*.zip)\0*.zip\0\0".
        let mut filter = wide(&format!("SideStick ({})", self.pattern));
        filter.push(0);
        filter.extend(wide(&self.pattern));
        filter.extend([0, 0]);
        let mut dir = wide(&self.dir.to_string_lossy());
        dir.push(0);
        let mut file = vec![0u16; 4096];
        let name = wide(&self.name);
        file[..name.len().min(4000)].copy_from_slice(&name[..name.len().min(4000)]);
        let mut ext = wide(
            self.pattern
                .trim_start_matches("*.")
                .rsplit('.')
                .next()
                .unwrap_or(""),
        );
        ext.push(0);
        let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
        ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
        ofn.hwndOwner = unsafe { GetForegroundWindow() };
        ofn.lpstrFilter = filter.as_ptr();
        ofn.lpstrFile = file.as_mut_ptr();
        ofn.nMaxFile = file.len() as u32;
        ofn.lpstrInitialDir = dir.as_ptr();
        ofn.lpstrDefExt = ext.as_ptr();
        // SAFETY: every pointer in `ofn` points to a buffer alive until the call returns.
        let picked = if self.save {
            ofn.Flags = OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
            unsafe { GetSaveFileNameW(&mut ofn) }
        } else {
            ofn.Flags = OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
            unsafe { GetOpenFileNameW(&mut ofn) }
        };
        if picked == 0 {
            return None;
        }
        let len = file.iter().position(|&c| c == 0).unwrap_or(file.len());
        Some(PathBuf::from(String::from_utf16_lossy(&file[..len])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_export_named_after_a_windows_device_gets_a_word() {
        assert_eq!(file_name("Con"), "Con-profile");
        assert_eq!(file_name("con.x"), "con-profile.x");
        assert_eq!(file_name("LPT1 .old"), "LPT1-profile.old");
        assert_eq!(file_name("Console"), "Console");
        assert_eq!(
            file_name(&"a".repeat(200)).len(),
            sidestick_core::preset::MAX_STEM
        );
    }

    #[test]
    fn a_typed_name_gets_the_extension() {
        let dir =
            std::env::temp_dir().join(format!("sidestick-export-file-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ext = export::EXTENSION;
        assert_eq!(
            export_file(dir.join(format!("SC{ext}"))),
            dir.join(format!("SC{ext}"))
        );
        assert_eq!(
            export_file(dir.join("SC.toml")),
            dir.join(format!("SC{ext}"))
        );
        assert_eq!(export_file(dir.join("SC")), dir.join(format!("SC{ext}")));
        std::fs::write(dir.join(format!("SC{ext}")), "x").unwrap();
        assert_eq!(
            export_file(dir.join("SC.toml")),
            dir.join(format!("SC (2){ext}"))
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_name_windows_takes() {
        assert_eq!(file_name("SC: combat / nav?"), "SC- combat - nav-");
        assert_eq!(file_name("  ..."), "profile");
        assert_eq!(file_name("Star Citizen"), "Star Citizen");
    }
    #[test]
    fn an_import_that_fails_halfway_leaves_nothing() {
        // The second file can't be written (its folder is a file).
        let dir =
            std::env::temp_dir().join(format!("sidestick-import-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bindings_path = dir.join("bindings.toml");
        std::fs::write(&bindings_path, "as before").unwrap();
        std::fs::write(dir.join("blocker"), "a file").unwrap();
        let files = vec![
            (dir.join("presets").join("soft.toml"), "preset".to_string()),
            (dir.join("blocker").join("sc.toml"), "profile".to_string()),
        ];
        let b = sidestick_core::bindings::Bindings::default();
        let before = std::fs::read(&bindings_path).unwrap();
        assert!(write_whole(Some((&bindings_path, Some(&before), &b)), &files).is_err());
        assert!(
            !dir.join("presets").join("soft.toml").exists(),
            "the preset removed"
        );
        assert_eq!(
            std::fs::read_to_string(&bindings_path).unwrap(),
            "as before"
        );
        // No bindings before: none after.
        std::fs::remove_file(&bindings_path).unwrap();
        assert!(write_whole(Some((&bindings_path, None, &b)), &files).is_err());
        assert!(!bindings_path.exists());
        // All goes well: all written.
        let ok = &files[..1];
        assert!(write_whole(Some((&bindings_path, None, &b)), ok).is_ok());
        assert!(ok[0].0.exists() && bindings_path.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
