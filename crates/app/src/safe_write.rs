//! Writing the app's files safely.
//!
//! - [`write`]: a temp file next to the target, flushed to disk, then renamed over it (atomic on NTFS), so a
//!   crash or a power cut mid-write leaves the old file or the new one, never half of one. The temp's name is
//!   this write's own (two threads writing one file, as the bindings, never share it), and a rename
//!   refused for a moment (antivirus or the search indexer holding the file) is tried again.
//! - [`backup`]: numbered backups next to the file, [`BACKUPS`] of them: `x.toml.bak` is the version before the
//!   last change, `x.toml.bak2` the one before that… up to `x.toml.bak10`. None ends in `.toml`, so the
//!   profiles folder never loads one.
//! - [`save`]: an edit's write, a backup the first time this session (a dragged curve would push the whole
//!   history out otherwise); marked only once that backup worked, and again after a change on disk ([`changed_outside`]).

use std::collections::{HashMap, HashSet};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// How many backups each file keeps.
pub const BACKUPS: usize = 10;

/// How often a refused rename is tried again, and how long between tries: about 200 ms in all.
const RENAME_TRIES: u32 = 5;
const RENAME_WAIT: Duration = Duration::from_millis(40);

/// The files [`save`] backed up this session.
static BACKED_UP: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);

/// What each file looked like after this app last wrote it through [`save`] (its time and size): a change on disk that
/// is only that write (the LED canvas, the engine refreshing a fingerprint) is no hand edit (or every LED canvas edit
/// would rotate `bindings.toml`'s backups).
static OWN: Mutex<Option<HashMap<PathBuf, Look>>> = Mutex::new(None);

type Look = (Option<std::time::SystemTime>, u64);

fn look(path: &Path) -> Option<Look> {
    let meta = fs::metadata(path).ok()?;
    Some((meta.modified().ok(), meta.len()))
}

/// Each write's own temp number.
static TEMP: AtomicU64 = AtomicU64::new(0);

/// `path` with `suffix` added to its full name (`x.toml` → `x.toml.tmp`).
fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(suffix);
    path.with_file_name(name)
}

/// The `n`th backup of `path` (1: the newest).
pub fn backup_path(path: &Path, n: usize) -> PathBuf {
    if n <= 1 {
        with_suffix(path, ".bak")
    } else {
        with_suffix(path, &format!(".bak{n}"))
    }
}

/// A refusal that may pass in a moment: another program holds the file (access denied, a sharing violation).
fn held(e: &io::Error) -> bool {
    // ERROR_ACCESS_DENIED, ERROR_SHARING_VIOLATION, ERROR_LOCK_VIOLATION.
    e.kind() == io::ErrorKind::PermissionDenied || matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// `fs::rename`, tried again a few times while the file is held.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    rename_within(from, to, RENAME_WAIT * (RENAME_TRIES - 1))
}

/// The same, tried again for about `most`.
pub(crate) fn rename_within(from: &Path, to: &Path, most: Duration) -> io::Result<()> {
    while_held(most, || fs::rename(from, to))
}

/// Anything done to a file, tried again for about `most` while it's held: a program that still ends lets go in a moment.
pub(crate) fn while_held<T>(
    most: Duration,
    mut what: impl FnMut() -> io::Result<T>,
) -> io::Result<T> {
    let last = 1 + most.as_millis() / RENAME_WAIT.as_millis();
    let mut tries = 1;
    loop {
        match what() {
            Err(e) if held(&e) && tries < last => {
                tries += 1;
                std::thread::sleep(RENAME_WAIT);
            }
            done => return done,
        }
    }
}

/// Writes `data` to `path` all at once: through a temp file and a rename.
pub fn write(path: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    let n = TEMP.fetch_add(1, Ordering::Relaxed);
    let tmp = with_suffix(path, &format!(".{}-{n}.tmp", std::process::id()));
    let written = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(data.as_ref())?;
        f.sync_all()
    })()
    .and_then(|()| rename(&tmp, path));
    if written.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    written
}

/// Keeps the file as it is now as `.bak`, the older backups moved one number up, the oldest past
/// [`BACKUPS`] dropped. Nothing to do when the file doesn't exist yet.
pub fn backup(path: &Path) -> io::Result<()> {
    if !path.exists() {
        return Ok(());
    }
    let _ = fs::remove_file(backup_path(path, BACKUPS));
    for n in (1..BACKUPS).rev() {
        let from = backup_path(path, n);
        if from.exists() {
            rename(&from, &backup_path(path, n + 1))?;
        }
    }
    fs::copy(path, backup_path(path, 1)).map(|_| ())
}

/// A rewrite of a file the user may have written: [`backup`], then [`write`].
pub fn rewrite(path: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    backup(path)?;
    write(path, data)
}

/// An edit's write: [`rewrite`] the first time this session (or after a change on disk), [`write`] after that. A
/// backup that fails refuses the write and is tried again at the next one.
pub fn save(path: &Path, data: impl AsRef<[u8]>) -> io::Result<()> {
    let key = path.to_path_buf();
    let done = BACKED_UP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get_or_insert_with(HashSet::new)
        .contains(&key);
    if !done {
        backup(path)?;
        BACKED_UP
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(HashSet::new)
            .insert(key);
    }
    write(path, &data)?;
    if let Some(now) = look(path) {
        OWN.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .get_or_insert_with(HashMap::new)
            .insert(path.to_path_buf(), now);
    }
    Ok(())
}

/// The file changed on disk (a hand edit): its next [`save`] keeps a backup again. Not when the file is as this app
/// last wrote it: that change is ours.
pub fn changed_outside(path: &Path) {
    let ours = OWN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_ref()
        .and_then(|own| own.get(path).copied());
    if ours.is_some() && ours == look(path) {
        return;
    }
    if let Some(set) = BACKED_UP
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .as_mut()
    {
        set.remove(path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("sidestick-safe-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn writes_over_the_file_and_leaves_no_temp() {
        let d = dir("write");
        let f = d.join("settings.toml");
        write(&f, "a = 1").unwrap();
        write(&f, "a = 2").unwrap();
        let left: Vec<_> = fs::read_dir(&d).unwrap().flatten().collect();
        let text = fs::read_to_string(&f).unwrap();
        let _ = fs::remove_dir_all(&d);
        assert_eq!(text, "a = 2");
        assert_eq!(left.len(), 1);
    }

    #[test]
    fn keeps_ten_numbered_backups() {
        let d = dir("backups");
        let f = d.join("p.toml");
        fs::write(&f, "v0").unwrap();
        for v in 1..=12 {
            rewrite(&f, format!("v{v}")).unwrap();
        }
        let read = |p: PathBuf| fs::read_to_string(p).ok();
        let newest = read(backup_path(&f, 1));
        let oldest = read(backup_path(&f, BACKUPS));
        let past = read(backup_path(&f, BACKUPS + 1));
        let current = read(f.clone());
        let _ = fs::remove_dir_all(&d);
        assert_eq!(current.as_deref(), Some("v12"));
        assert_eq!(newest.as_deref(), Some("v11"));
        assert_eq!(oldest.as_deref(), Some("v2"));
        assert_eq!(past, None);
    }

    #[test]
    fn save_backs_up_once_and_again_after_a_change_on_disk() {
        let d = dir("save");
        let f = d.join("p.toml");
        fs::write(&f, "v0").unwrap();
        save(&f, "v1").unwrap();
        save(&f, "v2").unwrap();
        let read = |p: PathBuf| fs::read_to_string(p).ok();
        let first = (read(backup_path(&f, 1)), read(backup_path(&f, 2)));
        fs::write(&f, "by hand").unwrap();
        changed_outside(&f);
        save(&f, "v3").unwrap();
        let second = (read(backup_path(&f, 1)), read(backup_path(&f, 2)));
        let _ = fs::remove_dir_all(&d);
        assert_eq!(first, (Some("v0".into()), None));
        assert_eq!(second, (Some("by hand".into()), Some("v0".into())));
    }

    #[test]
    fn our_own_write_is_no_change_on_disk() {
        let d = dir("own");
        let f = d.join("bindings.toml");
        fs::write(&f, "v0").unwrap();
        save(&f, "v1").unwrap();
        // Another of our writes (the engine's thread, the LED canvas): seen as a change, but it's ours.
        save(&f, "v2 longer").unwrap();
        changed_outside(&f);
        save(&f, "v3").unwrap();
        let read = |p: PathBuf| fs::read_to_string(p).ok();
        let backups = (read(backup_path(&f, 1)), read(backup_path(&f, 2)));
        let _ = fs::remove_dir_all(&d);
        assert_eq!(backups, (Some("v0".into()), None));
    }

    #[test]
    fn no_backup_ends_in_toml() {
        let f = Path::new("p.toml");
        for n in 1..=BACKUPS {
            let b = backup_path(f, n);
            assert!(!b.to_string_lossy().ends_with(".toml"), "{}", b.display());
        }
        assert_eq!(backup_path(f, 1), Path::new("p.toml.bak"));
        assert_eq!(backup_path(f, 2), Path::new("p.toml.bak2"));
    }
}
