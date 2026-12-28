//! SideStick replaces itself with a newer version (DESIGN.md "Settings", Updates): the zip, already checked against the signed
//! file, unpacked in a folder inside SideStick's own; then the new exe, started from there, does the swap once the old one has
//! ended. What fits and what's said is `sidestick_core::app_update`'s; the files and the processes here.
//!
//! - **Before SideStick closes** ([`prepare`], [`Ready::go`]): everything that can fail without touching a file of ours does.
//! - **After** ([`run_after`], the new exe): each file is copied aside, then the new one put over it in one move, the exe last.
//!   So at any moment, a power cut included, each file is there, old or new. One failure: every one is put back.
//! - **The next launch** reads what happened ([`said`]), opens Off and clears the folder ([`clear_later`]).
//!
//! The old version starts the new one with `update-ready` and `update-after`: their arguments never change, only grow.

use std::ffi::OsStr;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitCode, Stdio};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use sidestick_core::app_update::{EXE, FOLDER, Outcome, Trouble, is_sidestick};
use sidestick_core::build;
use sidestick_core::game::install::Entry;
use sidestick_game_detect::windows::process;

use crate::profiles::app_dir;
use crate::safe_write::{rename_within, while_held};

/// What `update-ready` answers: a number nothing else ends with (a crash, a mistake in the arguments).
pub const READY: u8 = 37;

/// The new exe's first run: an antivirus may read it whole first.
const PROOF_WAIT: Duration = Duration::from_secs(60);
/// The window that asked, then every program of the same exe.
const WINDOW_WAIT: Duration = Duration::from_secs(20);
/// A window still there after this is woken: 0.9.1's, minimized, never closes by itself.
const WAKE_AFTER: Duration = Duration::from_secs(3);
const OTHERS_WAIT: Duration = Duration::from_secs(20);
/// A file another program still holds.
const HELD_WAIT: Duration = Duration::from_secs(10);

/// The update's folder in use: an update prepared while the last one's files are being cleared waits for that. The number of
/// the last one prepared: the files there are its own.
static IN_USE: Mutex<u64> = Mutex::new(0);

/// In `old` when its files couldn't be put back: nothing clears them.
const KEEP: &str = "not put back";

/// The folders of an update, all inside SideStick's own.
struct Places {
    /// SideStick's folder.
    dir: PathBuf,
    all: PathBuf,
    /// The zip's files.
    new: PathBuf,
    /// The files they replaced.
    old: PathBuf,
}

impl Places {
    fn of(exe: &Path) -> Self {
        let dir = exe.parent().map(Path::to_path_buf).unwrap_or_default();
        let all = dir.join(FOLDER);
        Self {
            new: all.join("new"),
            old: all.join("old"),
            dir,
            all,
        }
    }

    /// The old files, which couldn't be put back, under a name nothing clears.
    fn set_aside(&self) -> io::Result<PathBuf> {
        let kept = self
            .all
            .join(format!("not put back {}", crate::backup::stamp()));
        std::fs::rename(&self.old, &kept)?;
        Ok(kept)
    }

    /// Both folders gone, and the one around them unless something else is in it. `new` first: while its exe still puts files in
    /// place it can't go, so `old`, which a failure needs, stays.
    fn clear(&self) -> io::Result<()> {
        if self.old.join(KEEP).exists() {
            self.set_aside()?;
        }
        for folder in [&self.new, &self.old] {
            match std::fs::remove_dir_all(folder) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
                _ => {}
            }
        }
        let _ = std::fs::remove_dir(&self.all);
        Ok(())
    }
}

fn cant_write(file: &Path, e: &io::Error) -> Trouble {
    Trouble::CantWrite {
        file: file.display().to_string(),
        error: e.to_string(),
    }
}

/// A new version unpacked and proven to run, the setup backed up: nothing of ours has changed yet.
#[derive(Debug)]
pub struct Ready {
    /// The exe to replace, by the name it has here.
    exe: PathBuf,
    /// The new one, in the update's folder.
    new: PathBuf,
    /// Its number, as in [`IN_USE`].
    number: u64,
    /// The new one runs: the folder is its own now.
    gone: bool,
}

/// Given up (cancelled, switched on meanwhile, it wouldn't start): what was unpacked goes, unless another update was prepared
/// since: the files there are that one's.
impl Drop for Ready {
    fn drop(&mut self) {
        if self.gone {
            return;
        }
        let last = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
        if *last == self.number {
            let _ = Places::of(&self.exe).clear();
        }
    }
}

/// Whether SideStick can write in its own folder, tried with the update's folder.
pub fn can_write(exe: &Path) -> bool {
    let _in_use = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = Places::of(exe).all;
    if folder.is_dir() {
        return true;
    }
    let made = std::fs::create_dir(&folder).is_ok();
    let _ = std::fs::remove_dir(&folder);
    made
}

/// All that comes before SideStick closes. `zip`: checked against the signed file; `exe`: the one that runs. Takes seconds:
/// never on the window's thread nor the controller's.
pub fn prepare(zip: &[u8], exe: &Path) -> Result<Ready, Trouble> {
    if !build::updates_itself() && !cfg!(feature = "practice") {
        return Err(Trouble::DevBuild);
    }
    if !others(exe).is_empty() {
        return Err(Trouble::StillRunning);
    }
    let mut last = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
    *last += 1;
    let at = Places::of(exe);
    let ready = unpack(zip, &at)
        .and_then(|()| proven(&at.new.join(EXE)))
        .and_then(|()| match crate::backup::has_setup() {
            true => (crate::backup::backup_setup(None).map(|_| ()))
                .map_err(|error| Trouble::NoBackup { error }),
            false => Ok(()),
        });
    if let Err(why) = ready {
        let _ = at.clear();
        return Err(why);
    }
    Ok(Ready {
        exe: exe.to_path_buf(),
        new: at.new.join(EXE),
        number: *last,
        gone: false,
    })
}

impl Ready {
    /// The new version started: it waits for this process to end. The caller ends it now.
    pub fn go(mut self) -> Result<(), Trouble> {
        let started = start(&self.new, self.exe.parent(), |c| {
            c.arg("update-after")
                .arg("--exe")
                .arg(&self.exe)
                .arg("--pid")
                .arg(std::process::id().to_string())
                .arg("--from")
                .arg(build::version());
        });
        self.gone = started.is_ok();
        started.map(|_| ()).map_err(|e| Trouble::WontRun {
            error: e.to_string(),
        })
    }
}

/// The zip's files written in the update's folder, flushed to the disk.
fn unpack(zip: &[u8], at: &Places) -> Result<(), Trouble> {
    let mut zip = zip::ZipArchive::new(io::Cursor::new(zip)).map_err(|_| Trouble::NotSideStick)?;
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let e = zip.by_index_data(i).map_err(|_| Trouble::NotSideStick)?;
        entries.push(Entry {
            rel: e.enclosed_name(),
            size: e.size(),
            dir: e.is_dir(),
        });
    }
    if !is_sidestick(&entries) {
        return Err(Trouble::NotSideStick);
    }
    at.clear().map_err(|e| cant_write(&at.all, &e))?;
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| !e.dir) {
        let Some(rel) = &e.rel else { continue };
        let mut data = Vec::new();
        let read = (zip.by_index(i).ok())
            .and_then(|f| f.take(e.size.saturating_add(1)).read_to_end(&mut data).ok());
        if read.map(|n| n as u64) != Some(e.size) {
            return Err(Trouble::NotSideStick);
        }
        let to = at.new.join(rel);
        write_new(&to, &data).map_err(|e| cant_write(&to, &e))?;
    }
    Ok(())
}

/// A file that wasn't there, its folders made, on the disk when this returns.
fn write_new(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut f = std::fs::File::create_new(path)?;
    f.write_all(data)?;
    f.sync_all()
}

/// The new exe runs on this PC: started once with `update-ready`, which only answers [`READY`].
fn proven(new: &Path) -> Result<(), Trouble> {
    use std::os::windows::process::CommandExt;
    let wont = |error: String| Trouble::WontRun { error };
    let mut child = Command::new(new)
        .arg("update-ready")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(windows_sys::Win32::System::Threading::CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| wont(e.to_string()))?;
    let from = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(s)) if s.code() == Some(READY.into()) => return Ok(()),
            Ok(Some(s)) => return Err(wont(s.to_string())),
            Ok(None) if from.elapsed() < PROOF_WAIT => {
                std::thread::sleep(Duration::from_millis(20));
            }
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(wont("no answer".into()));
            }
            Err(e) => return Err(wont(e.to_string())),
        }
    }
}

/// Starts one of our exes on its own: out of any job this process is in (`cargo run`'s kills its children when it ends) when
/// the job lets it, in SideStick's folder and never the update's, which goes.
fn start(exe: &Path, dir: Option<&Path>, with: impl Fn(&mut Command)) -> io::Result<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_BREAKAWAY_FROM_JOB;
    let start = |flags: u32| {
        let mut c = Command::new(exe);
        with(&mut c);
        if let Some(dir) = dir {
            c.current_dir(dir);
        }
        c.creation_flags(flags).spawn()
    };
    start(CREATE_BREAKAWAY_FROM_JOB).or_else(|_| start(0))
}

/// One path however it's written (a short name, a junction, another case).
fn same(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a.as_os_str().eq_ignore_ascii_case(b.as_os_str()),
        _ => false,
    }
}

/// The processes of this same exe, but this one and the ones it started (the helper that plays the sounds ends with it).
fn others(exe: &Path) -> Vec<u32> {
    let me = std::process::id();
    let name = exe.file_name().unwrap_or_default().to_string_lossy();
    (process::snapshot().into_iter())
        .filter(|(pid, p)| *pid != me && p.parent != me && p.name.eq_ignore_ascii_case(&name))
        .filter(|(pid, _)| {
            (process::process_info(*pid).path).is_some_and(|p| same(Path::new(&p), exe))
        })
        .map(|(pid, _)| pid)
        .collect()
}

/// `update-after`: the new version, started from the update's folder by the one that closes. Puts its files in place, or the
/// old ones back, leaves the note, then opens the SideStick that's there.
pub fn run_after(exe: &Path, pid: u32, from: &str) -> ExitCode {
    let at = Places::of(exe);
    // Only from where `prepare` put it: typed by hand from anywhere else, it touches nothing.
    let mine = std::env::current_exe().is_ok_and(|me| same(&me, &at.new.join(EXE)));
    if !mine || !exe.is_file() {
        eprintln!("update-after: only SideStick's own update starts it");
        return ExitCode::FAILURE;
    }
    // A double-click meanwhile (its window is gone for a few seconds) ends at once.
    let updating = sidestick_gui::single::Update::mark();
    if !wait_for(pid, WAKE_AFTER) {
        sidestick_gui::single::wake();
        wait_for(pid, WINDOW_WAIT);
    }
    let since = Instant::now();
    while !others(exe).is_empty() && since.elapsed() < OTHERS_WAIT {
        std::thread::sleep(Duration::from_millis(100));
    }
    let to = build::version();
    let done = match others(exe).is_empty() {
        // Found by the next launch if a power cut stops this one: it opens Off too. Without it (a full disk) the new version could
        // open On, so nothing moves.
        true => leave(&Outcome::Started {
            from: from.to_string(),
            to: to.clone(),
        })
        .map_err(|e| cant_write(&note(), &e))
        .and_then(|()| put(&at, exe.file_name().unwrap_or(OsStr::new(EXE)), held_rename)),
        false => Err(Trouble::StillRunning),
    };
    // A note that can't be written after that: the one above stays, and says enough.
    let leave = |outcome: &Outcome| drop(leave(outcome));
    let failed = |why: Trouble| Outcome::Failed {
        to: to.clone(),
        why,
    };
    let open = || start(exe, Some(&at.dir), |_| ());
    let ok = match done {
        Ok(placed) => {
            leave(&Outcome::Updated {
                from: from.to_string(),
                to: to.clone(),
            });
            drop(updating);
            match open() {
                Ok(_) => true,
                Err(e) => {
                    // Windows ran it from the update's folder but not from here: the old one back.
                    let error = e.to_string();
                    let why = put_back(&at, &placed, held_rename)
                        .err()
                        .unwrap_or(Trouble::WontRun { error });
                    leave(&failed(why));
                    let _ = open();
                    false
                }
            }
        }
        Err(why) => {
            leave(&failed(why));
            drop(updating);
            let _ = open();
            false
        }
    };
    match ok {
        true => ExitCode::SUCCESS,
        false => ExitCode::FAILURE,
    }
}

fn held_rename(from: &Path, to: &Path) -> io::Result<()> {
    rename_within(from, to, HELD_WAIT)
}

/// Whether it has ended, waited for `most` at the longest.
fn wait_for(pid: u32, most: Duration) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject,
    };
    // SAFETY: a handle opened here, waited on and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return true;
        }
        let waited = WaitForSingleObject(h, most.as_millis() as u32);
        CloseHandle(h);
        waited != WAIT_TIMEOUT
    }
}

/// What one file's step did, to undo it.
#[derive(Debug, Default)]
struct Placed {
    at: PathBuf,
    /// Its old version's copy. None: there was none.
    old: Option<PathBuf>,
    /// It was marked read-only: Windows replaces none of those.
    locked: bool,
    /// The new one is over it.
    done: bool,
    /// The folders made for it, the outer one first.
    made: Vec<PathBuf>,
}

/// Every file of the update's `new` put in SideStick's folder, the exe last under the name it has here. Each old one is copied
/// aside first, then replaced in one move (`rename`). One failure: all put back.
fn put(
    at: &Places,
    exe_name: &OsStr,
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<Vec<Placed>, Trouble> {
    let cant = |file: &Path, e: io::Error| Trouble::CantReplace {
        file: file.display().to_string(),
        error: e.to_string(),
    };
    let mut files = Vec::new();
    under(&at.new, &at.new, &mut files).map_err(|e| cant(&at.new, e))?;
    files.retain(|f| f != Path::new(EXE));
    files.sort();
    files.push(EXE.into());
    let mut placed: Vec<Placed> = Vec::with_capacity(files.len());
    for rel in &files {
        let is_exe = rel == Path::new(EXE);
        let to = match is_exe {
            true => at.dir.join(exe_name),
            false => at.dir.join(rel),
        };
        let mut step = Placed {
            at: to.clone(),
            ..Placed::default()
        };
        let done = (|| {
            if to.is_dir() {
                return Err(io::Error::other("a folder has this name"));
            }
            if to.exists() {
                let aside = at.old.join(rel);
                write_new(&aside, &while_held(HELD_WAIT, || std::fs::read(&to))?)?;
                step.old = Some(aside);
            } else if let Some(dir) = to.parent() {
                step.made = (dir.ancestors().take_while(|d| !d.exists()))
                    .map(Path::to_path_buf)
                    .collect();
                step.made.reverse();
                std::fs::create_dir_all(dir)?;
            }
            // The new exe is this very program: a copy of it goes in place, one that doesn't run, so it can be replaced again.
            let from = match is_exe {
                true => {
                    let copy = at.new.join("in-place.exe");
                    write_new(&copy, &std::fs::read(at.new.join(EXE))?)?;
                    copy
                }
                false => at.new.join(rel),
            };
            step.locked = std::fs::metadata(&to).is_ok_and(|m| m.permissions().readonly());
            if step.locked {
                read_only(&to, false)?;
            }
            rename(&from, &to)?;
            step.done = true;
            Ok(())
        })();
        placed.push(step);
        if let Err(e) = done {
            put_back(at, &placed, &rename)?;
            return Err(cant(&to, e));
        }
    }
    Ok(placed)
}

/// Every file as it was, the last first. One that can't be: the others still are, and the old ones' folder is kept under a name
/// nothing clears.
fn put_back(
    at: &Places,
    placed: &[Placed],
    rename: impl Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), Trouble> {
    let mut failed = None;
    for step in placed.iter().rev() {
        let undone = match (&step.old, step.done) {
            (_, false) => Ok(()),
            (Some(old), true) => rename(old, &step.at),
            (None, true) => std::fs::remove_file(&step.at),
        };
        if step.locked {
            let _ = read_only(&step.at, true);
        }
        for dir in step.made.iter().rev() {
            // Only when empty.
            let _ = std::fs::remove_dir(dir);
        }
        if let Err(e) = undone {
            failed = Some(e);
        }
    }
    let Some(e) = failed else { return Ok(()) };
    // Marked first: held by another program now, the folder gets its name at the next clearing, inside the same one.
    let _ = std::fs::write(at.old.join(KEEP), "");
    let folder = at.set_aside().unwrap_or_else(|_| at.all.clone());
    Err(Trouble::NotPutBack {
        folder: folder.display().to_string(),
        error: e.to_string(),
    })
}

fn read_only(file: &Path, on: bool) -> io::Result<()> {
    let mut rights = std::fs::metadata(file)?.permissions();
    rights.set_readonly(on);
    std::fs::set_permissions(file, rights)
}

/// Every file under `dir`, by its path from `root`.
fn under(dir: &Path, root: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for e in std::fs::read_dir(dir)? {
        let path = e?.path();
        if path.is_dir() {
            under(&path, root, out)?;
        } else if let Ok(rel) = path.strip_prefix(root) {
            out.push(rel.to_path_buf());
        }
    }
    Ok(())
}

fn note() -> PathBuf {
    app_dir().join("update-result.toml")
}

fn leave(outcome: &Outcome) -> io::Result<()> {
    std::fs::create_dir_all(app_dir())?;
    crate::safe_write::write(&note(), outcome.write())
}

/// What the update before this launch did, read once (the note goes).
pub fn said() -> Option<Outcome> {
    let text = std::fs::read_to_string(note()).ok()?;
    let _ = std::fs::remove_file(note());
    Some(Outcome::read(&text).settled(&build::version()))
}

/// This SideStick has opened: the update's folder goes, on a thread of its own (the new exe may still be ending in it). Files
/// that couldn't be put back stay.
pub fn clear_later() {
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    let at = Places::of(&exe);
    if !at.all.is_dir() {
        return;
    }
    let _ = std::thread::Builder::new()
        .name("update-clear".into())
        .spawn(move || {
            let _in_use = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
            let from = Instant::now();
            while let Err(e) = at.clear() {
                if from.elapsed() > HELD_WAIT {
                    crate::session_log::quiet(&format!("update: its folder stays for now: {e}"));
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        });
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::collections::BTreeMap;

    use zip::write::SimpleFileOptions;

    use super::*;

    /// A test's own SideStick folder, gone at its end.
    struct Here(PathBuf);

    impl Here {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sidestick-swap-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            for (file, data) in [
                ("My stick.exe", "old exe"),
                ("LICENSE", "old licence"),
                ("guide/index.html", "old page"),
                ("guide/gone.html", "a page the new one hasn't"),
                ("my notes.txt", "the user's"),
            ] {
                write_new(&dir.join(file), data.as_bytes()).unwrap();
            }
            Self(dir)
        }
        fn at(&self) -> Places {
            Places::of(&self.0.join("My stick.exe"))
        }
        /// Every file but the update's own, and every folder.
        fn look(&self) -> BTreeMap<PathBuf, Option<String>> {
            fn walk(dir: &Path, root: &Path, out: &mut BTreeMap<PathBuf, Option<String>>) {
                for e in std::fs::read_dir(dir).unwrap().flatten() {
                    let rel = e.path().strip_prefix(root).unwrap().to_path_buf();
                    if rel == Path::new(FOLDER) {
                        continue;
                    }
                    match e.path().is_dir() {
                        true => {
                            out.insert(rel, None);
                            walk(&e.path(), root, out);
                        }
                        false => {
                            let text = std::fs::read_to_string(e.path()).unwrap();
                            out.insert(rel, Some(text));
                        }
                    }
                }
            }
            let mut out = BTreeMap::new();
            walk(&self.0, &self.0, &mut out);
            out
        }
    }

    impl Drop for Here {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const NEW: [(&str, &str); 5] = [
        ("SideStick.exe", "new exe"),
        ("LICENSE", "new licence"),
        ("guide/index.html", "new page"),
        ("guide/assets/style.css", "a new folder"),
        ("CHANGELOG.md", "a new file"),
    ];

    /// `between`: what separates folders in its names (Windows' own zips wrote `\`).
    fn zip_of(files: &[(&str, &str)], between: &str) -> Vec<u8> {
        let mut zip = zip::ZipWriter::new(io::Cursor::new(Vec::new()));
        for (name, data) in files {
            let name = name.replace('/', between);
            zip.start_file(name, SimpleFileOptions::default()).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap().into_inner()
    }

    fn plain_rename(from: &Path, to: &Path) -> io::Result<()> {
        std::fs::rename(from, to)
    }

    #[test]
    fn the_new_files_take_their_place_and_the_users_stay() {
        for between in ["/", "\\"] {
            let here = Here::new("whole");
            let at = here.at();
            unpack(&zip_of(&NEW, between), &at).unwrap();
            put(&at, OsStr::new("My stick.exe"), plain_rename).unwrap();
            let now = here.look();
            let text = |f: &str| now.get(Path::new(f)).cloned().flatten();
            assert_eq!(text("My stick.exe").as_deref(), Some("new exe"));
            assert_eq!(text("SideStick.exe"), None, "the exe keeps its name");
            assert_eq!(text("LICENSE").as_deref(), Some("new licence"));
            assert_eq!(text("guide/index.html").as_deref(), Some("new page"));
            assert_eq!(
                text("guide/assets/style.css").as_deref(),
                Some("a new folder")
            );
            assert_eq!(text("CHANGELOG.md").as_deref(), Some("a new file"));
            assert_eq!(text("my notes.txt").as_deref(), Some("the user's"));
            assert!(text("guide/gone.html").is_some());
            at.clear().unwrap();
            assert!(!at.all.exists());
        }
    }

    /// Each move made to fail in turn, then the start of the new exe: the folder is as it was, every time, and no file was ever
    /// missing on the way.
    #[test]
    fn a_failure_at_any_step_puts_everything_back() {
        for failing in 0..=NEW.len() {
            let here = Here::new("undo");
            let at = here.at();
            let before = here.look();
            unpack(&zip_of(&NEW, "/"), &at).unwrap();
            let count = Cell::new(0);
            let rename = |from: &Path, to: &Path| {
                let had: Vec<&PathBuf> = before.keys().collect();
                assert!(had.iter().all(|f| here.0.join(f).exists()));
                let n = count.replace(count.get() + 1);
                match n == failing {
                    true => Err(io::Error::from_raw_os_error(5)),
                    false => std::fs::rename(from, to),
                }
            };
            let done = put(&at, OsStr::new("My stick.exe"), rename);
            match done {
                Err(why) => {
                    assert!(failing < NEW.len());
                    assert!(matches!(why, Trouble::CantReplace { .. }), "{why:?}");
                }
                Ok(placed) => {
                    assert_eq!(failing, NEW.len());
                    put_back(&at, &placed, plain_rename).unwrap();
                }
            }
            assert_eq!(here.look(), before, "failing at {failing}");
            at.clear().unwrap();
        }
    }

    #[test]
    fn old_files_that_cant_be_put_back_are_kept() {
        let here = Here::new("kept");
        let at = here.at();
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        let placed = put(&at, OsStr::new("My stick.exe"), plain_rename).unwrap();
        let refused = |_: &Path, _: &Path| Err(io::Error::from_raw_os_error(5));
        let why = put_back(&at, &placed, refused).unwrap_err();
        let Trouble::NotPutBack { folder, .. } = why else {
            panic!("{why:?}");
        };
        at.clear().unwrap();
        let kept = std::fs::read_to_string(Path::new(&folder).join(EXE)).unwrap();
        assert_eq!(kept, "old exe");
    }

    /// The old files' folder held by another program while it's given its name: the next clearing does it, never deletes them.
    #[test]
    fn old_files_in_a_held_folder_are_kept_too() {
        use std::os::windows::fs::OpenOptionsExt;
        let here = Here::new("kept-held");
        let at = here.at();
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        let placed = put(&at, OsStr::new("My stick.exe"), plain_rename).unwrap();
        let held = (std::fs::OpenOptions::new().read(true).share_mode(1))
            .open(at.old.join("LICENSE"))
            .unwrap();
        let refused = |_: &Path, _: &Path| Err(io::Error::from_raw_os_error(5));
        let why = put_back(&at, &placed, refused).unwrap_err();
        assert!(at.old.exists(), "held: not renamed");
        let Trouble::NotPutBack { folder, .. } = why else {
            panic!("{why:?}");
        };
        assert_eq!(Path::new(&folder), at.all);
        assert!(at.clear().is_err());
        drop(held);
        at.clear().unwrap();
        assert!(!at.old.exists());
        let kept = (std::fs::read_dir(&at.all).unwrap().flatten())
            .map(|e| e.path().join(EXE))
            .find(|f| f.is_file())
            .unwrap();
        assert_eq!(std::fs::read_to_string(kept).unwrap(), "old exe");
    }

    /// Cancelled while it was being prepared, then Update again: the first one's end leaves the second one's files.
    #[test]
    fn an_update_given_up_clears_its_own_files_only() {
        let here = Here::new("twice");
        let at = here.at();
        let ready = |number| Ready {
            exe: here.0.join("My stick.exe"),
            new: at.new.join(EXE),
            number,
            gone: false,
        };
        let next = || {
            let mut last = IN_USE.lock().unwrap_or_else(PoisonError::into_inner);
            *last += 1;
            *last
        };
        let first = ready(next());
        let second = ready(next());
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        drop(first);
        assert!(at.new.join(EXE).is_file());
        drop(second);
        assert!(!at.all.exists());
    }

    #[test]
    fn a_folder_of_the_users_with_a_files_name_stops_it() {
        let here = Here::new("folder");
        std::fs::create_dir(here.0.join("CHANGELOG.md")).unwrap();
        let before = here.look();
        let at = here.at();
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        assert!(put(&at, OsStr::new("My stick.exe"), plain_rename).is_err());
        assert_eq!(here.look(), before);
    }

    /// A file someone set read-only is replaced like the others, and read-only again when it's put back.
    #[test]
    fn a_read_only_file_is_replaced() {
        let here = Here::new("read-only");
        let exe = here.0.join("My stick.exe");
        let locked = |f: &Path| std::fs::metadata(f).unwrap().permissions().readonly();
        for f in [&here.0.join("LICENSE"), &exe] {
            read_only(f, true).unwrap();
        }
        let at = here.at();
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        // The exe's own move refused: read-only again, the licence before it too.
        let but_the_exe = |from: &Path, to: &Path| match to == exe {
            true => Err(io::Error::from_raw_os_error(5)),
            false => std::fs::rename(from, to),
        };
        assert!(put(&at, OsStr::new("My stick.exe"), but_the_exe).is_err());
        assert!(locked(&exe) && locked(&here.0.join("LICENSE")));
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "old exe");
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        put(&at, OsStr::new("My stick.exe"), plain_rename).unwrap();
        at.clear().unwrap();
        assert_eq!(std::fs::read_to_string(&exe).unwrap(), "new exe");
    }

    /// A page an indexer or an antivirus reads for a moment, nobody else let in: waited for.
    #[test]
    fn a_file_held_for_a_moment_is_waited_for() {
        use std::os::windows::fs::OpenOptionsExt;
        let here = Here::new("held");
        let at = here.at();
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        let page = here.0.join("guide/index.html");
        let held = (std::fs::OpenOptions::new().read(true).share_mode(0))
            .open(&page)
            .unwrap();
        let lets_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });
        put(&at, OsStr::new("My stick.exe"), held_rename).unwrap();
        lets_go.join().unwrap();
        assert_eq!(std::fs::read_to_string(&page).unwrap(), "new page");
    }

    #[test]
    fn a_zip_that_isnt_ours_leaves_nothing() {
        let here = Here::new("not-ours");
        let at = here.at();
        for bad in [
            b"not a zip".to_vec(),
            zip_of(&NEW[1..], "/"),
            zip_of(&[NEW[0], ("../out.txt", "x")], "/"),
        ] {
            assert_eq!(unpack(&bad, &at), Err(Trouble::NotSideStick));
            assert!(!at.all.exists());
        }
        // An exe Windows can't run: said, never put in place.
        unpack(&zip_of(&NEW, "/"), &at).unwrap();
        let ran = proven(&at.new.join(EXE));
        assert!(matches!(ran, Err(Trouble::WontRun { .. })), "{ran:?}");
    }
}
