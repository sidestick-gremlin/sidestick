//! "Add or update an add-on…" (IDEAS.md "Adding and updating an add-on"): the zip the user picked read and checked whole, in
//! memory, then put in the add-ons folder. What it is and what it does is `sidestick_core::game::install`'s; the files here.
//!
//! The swap: written beside the add-ons folder (in it, "Refresh" and the doctor would see it twice for a moment), the old
//! folder moved aside, the new one in its place, then the old one to the Recycle Bin. A move that fails puts the old one back.

use std::fs::File;
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};

use sidestick_core::game::addon::{AddonFile, Header};
use sidestick_core::game::install::{self, Entry, Folder, LIST_FILE, Plan, Why};
use sidestick_gui::model::AddonAsk;
use zip::ZipArchive;

/// A zip picked: what the dialog asks, and its files (none when it's refused), kept until the answer: what's put in place is
/// what was checked.
#[derive(Debug)]
pub struct Picked {
    pub ask: AddonAsk,
    pub signature: String,
    /// Its `addon.toml`'s format.
    format: Option<u32>,
    files: Vec<(PathBuf, Vec<u8>)>,
}

impl Picked {
    /// It's this add-on, version and format, as the list says, whole and to be put in place.
    pub fn is(&self, one: &sidestick_core::game::addon_list::Published) -> bool {
        self.signature == one.signature
            && self.ask.version.as_ref() == Some(&one.version)
            && self.format == Some(one.format)
            && !self.files.is_empty()
    }
}

/// The add-ons folder's subfolders, each with what its list file says of itself.
fn folders(addons: &Path) -> Vec<Folder> {
    let Ok(entries) = std::fs::read_dir(addons) else {
        return Vec::new();
    };
    (entries.flatten())
        .filter(|e| e.path().is_dir())
        .map(|e| Folder {
            name: e.file_name().to_string_lossy().into_owned(),
            header: std::fs::read_to_string(e.path().join(LIST_FILE))
                .ok()
                .and_then(|t| Header::read(&t)),
        })
        .collect()
}

/// Reads and checks the zip against the add-ons folder. `Err`: it can't be opened at all.
pub fn read(zip_path: &Path, addons: &Path, known: &[&str]) -> Result<Picked, String> {
    let file =
        File::open(zip_path).map_err(|e| format!("can't open {}: {e}", zip_path.display()))?;
    let name = (zip_path.file_name())
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    Ok(read_from(file, name, addons, known))
}

/// The same from anywhere a zip is: a file, or a download still in memory (`Cursor`). `name`: the zip's, as shown.
pub fn read_from(source: impl Read + Seek, name: String, addons: &Path, known: &[&str]) -> Picked {
    let mut picked = Picked {
        ask: AddonAsk {
            file: name,
            name: String::new(),
            version: None,
            game: None,
            plan: Plan::Refused(Why::NotAddon),
        },
        signature: String::new(),
        format: None,
        files: Vec::new(),
    };
    let refused = |mut picked: Picked, why: Why| {
        picked.files.clear();
        picked.ask.plan = Plan::Refused(why);
        picked
    };
    let Ok(mut zip) = ZipArchive::new(source) else {
        return refused(picked, Why::NotAddon);
    };
    // 1. The directory: names and sizes, no data read.
    let mut entries = Vec::with_capacity(zip.len());
    for i in 0..zip.len() {
        let Ok(e) = zip.by_index_data(i) else {
            return refused(picked, Why::NotAddon);
        };
        entries.push(Entry {
            rel: e.enclosed_name(),
            size: e.size(),
            dir: e.is_dir(),
        });
    }
    let root = match install::root_of(&entries) {
        Ok(root) => root,
        Err(why) => return refused(picked, why),
    };
    let inside: Vec<(usize, PathBuf, u64)> = (entries.iter().enumerate())
        .filter(|(_, e)| !e.dir)
        .filter_map(|(i, e)| {
            let rel = e.rel.as_deref()?.strip_prefix(&root).ok()?;
            Some((i, rel.to_path_buf(), e.size))
        })
        .collect();
    let named = |rel: &Path, name: &str| rel.as_os_str().eq_ignore_ascii_case(name);
    // 2. Its list file: what it is, whether it fits.
    let list = (inside.iter()).find(|(_, rel, _)| named(rel, LIST_FILE));
    let Some(list) = list.and_then(|(i, _, size)| entry(&mut zip, *i, *size)) else {
        return refused(picked, Why::Damaged);
    };
    let Ok(text) = String::from_utf8(list) else {
        return refused(picked, Why::NotAddon);
    };
    let has = |exe: &str| inside.iter().any(|(_, rel, _)| named(rel, exe));
    let (header, plan) = install::judge(&text, has, known, &folders(addons));
    picked.ask.plan = plan;
    let Some(header) = header else {
        return picked;
    };
    let list = AddonFile::parse(&text).ok();
    picked.ask.name = (header.short.clone())
        .or_else(|| list.as_ref().map(|f| f.game.clone()))
        .unwrap_or_else(|| header.signature.clone());
    picked.ask.version = header.version;
    picked.ask.game = list.map(|f| (f.short.unwrap_or(f.game), f.reads));
    picked.format = header.format;
    picked.signature = header.signature;
    if matches!(picked.ask.plan, Plan::Refused(_)) {
        return picked;
    }
    // 3. All its files, each no longer than the directory said.
    for (i, rel, size) in inside {
        match entry(&mut zip, i, size) {
            Some(data) => picked.files.push((rel, data)),
            None => return refused(picked, Why::Damaged),
        }
    }
    picked
}

/// One entry's data; None: it doesn't read, or it's not the size the directory says.
fn entry(zip: &mut ZipArchive<impl Read + Seek>, i: usize, size: u64) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    let e = zip.by_index(i).ok()?;
    e.take(size.min(install::MAX_TOTAL) + 1)
        .read_to_end(&mut data)
        .ok()?;
    (data.len() as u64 == size).then_some(data)
}

/// Puts the add-on in the add-ons folder, in place of every folder that holds it. `Err`: why not, the add-ons folder as it
/// was. `recycle`: a folder to the Recycle Bin (a test's own never goes there); one that can't go stays beside the add-ons
/// folder, returned.
pub fn put(
    picked: &Picked,
    addons: &Path,
    recycle: impl Fn(&Path) -> Result<(), String>,
) -> Result<Vec<PathBuf>, String> {
    if picked.files.is_empty() {
        return Err("nothing to put in place".to_string());
    }
    let new = addons.with_file_name("addons-new");
    let aside = addons.with_file_name("addons-old");
    let fail = |what: &str, p: &Path, e: std::io::Error| format!("{what} {}: {e}", p.display());
    let remove = |p: &Path| match p.exists() {
        true => std::fs::remove_dir_all(p),
        false => Ok(()),
    };
    // What a cut before left: never whole for sure.
    remove(&new).map_err(|e| fail("can't clear", &new, e))?;
    let written = write_files(&picked.files, &new).and_then(|()| {
        std::fs::create_dir_all(addons).map_err(|e| fail("can't create", addons, e))
    });
    if let Err(why) = written {
        let _ = remove(&new);
        return Err(why);
    }
    // The folders as they are now, not as when the dialog opened.
    let here = folders(addons);
    let old: Vec<&Folder> = install::replaced(&picked.signature, &here);
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let swapped = (|| {
        for f in &old {
            std::fs::create_dir_all(&aside).map_err(|e| fail("can't create", &aside, e))?;
            let from = addons.join(&f.name);
            let to = free(&aside, &f.name);
            crate::safe_write::rename(&from, &to).map_err(|e| fail("can't move", &from, e))?;
            moved.push((from, to));
        }
        let place = free(addons, &picked.signature);
        crate::safe_write::rename(&new, &place).map_err(|e| fail("can't create", &place, e))
    })();
    if let Err(mut why) = swapped {
        for (from, to) in moved.iter().rev() {
            if let Err(e) = crate::safe_write::rename(to, from) {
                why = format!("{why}; the one before is in {} ({e})", to.display());
            }
        }
        let _ = remove(&new);
        // Only when empty.
        let _ = std::fs::remove_dir(&aside);
        return Err(why);
    }
    let mut left = Vec::new();
    for (_, to) in moved {
        if recycle(&to).is_err() {
            left.push(to);
        }
    }
    let _ = std::fs::remove_dir(&aside);
    Ok(left)
}

fn write_files(files: &[(PathBuf, Vec<u8>)], to: &Path) -> Result<(), String> {
    for (rel, data) in files {
        let path = to.join(rel);
        let written = (|| {
            std::fs::create_dir_all(path.parent().unwrap_or(to))?;
            let mut f = File::create_new(&path)?;
            f.write_all(data)?;
            f.sync_all()
        })();
        written.map_err(|e| format!("can't write {}: {e}", path.display()))?;
    }
    Ok(())
}

/// `name` in `dir`, or the first "name-2", "name-3"… not there yet.
fn free(dir: &Path, name: &str) -> PathBuf {
    let numbered = (2..).map(|n| dir.join(format!("{name}-{n}")));
    (std::iter::once(dir.join(name)).chain(numbered))
        .find(|p| !p.exists())
        .expect("a number is free")
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::game::install::How;
    use zip::ZipWriter;
    use zip::write::SimpleFileOptions;

    /// A test's own folder, gone at its end: `addons` in it, the zips beside.
    struct Place(PathBuf);

    impl Place {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("sidestick-addon-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(dir.join("addons")).unwrap();
            Self(dir)
        }
        fn addons(&self) -> PathBuf {
            self.0.join("addons")
        }
        fn zip(&self, name: &str, files: &[(&str, &str)]) -> PathBuf {
            let path = self.0.join(name);
            let mut zip = ZipWriter::new(File::create(&path).unwrap());
            for (n, data) in files {
                zip.start_file(*n, SimpleFileOptions::default()).unwrap();
                zip.write_all(data.as_bytes()).unwrap();
            }
            zip.finish().unwrap();
            path
        }
        fn have(&self, folder: &str, files: &[(&str, &str)]) {
            let dir = self.addons().join(folder);
            std::fs::create_dir_all(&dir).unwrap();
            for (n, data) in files {
                std::fs::write(dir.join(n), data).unwrap();
            }
        }
        fn read(&self, zip: &Path) -> Picked {
            read(zip, &self.addons(), &["msfs"]).unwrap()
        }
        /// Every file under the place but the zips, by its path.
        fn files(&self) -> Vec<String> {
            fn walk(dir: &Path, root: &Path, out: &mut Vec<String>) {
                for e in std::fs::read_dir(dir).unwrap().flatten() {
                    match e.path().is_dir() {
                        true => walk(&e.path(), root, out),
                        false => {
                            let rel = e.path().strip_prefix(root).unwrap().to_path_buf();
                            out.push(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
            }
            let mut out = Vec::new();
            walk(&self.0, &self.0, &mut out);
            out.retain(|f| !f.ends_with(".zip"));
            out.sort();
            out
        }
    }

    impl Drop for Place {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn list(version: &str) -> String {
        format!(
            "format = 11\nsignature = \"msfs\"\nversion = \"{version}\"\ngame = \"Flight Simulator\"\n\
             short = \"MSFS\"\nreads = \"2020\"\nexe = \"msfs.exe\"\n"
        )
    }

    /// Stands for the Recycle Bin: a test's folder never goes to the real one.
    fn bin(p: &Path) -> Result<(), String> {
        std::fs::remove_dir_all(p).map_err(|e| e.to_string())
    }

    #[test]
    fn a_first_one_is_added_and_an_update_takes_its_place() {
        let at = Place::new("update");
        let one = list("1.0");
        let first = at.zip("one.zip", &[("addon.toml", &one), ("msfs.exe", "old")]);
        let picked = at.read(&first);
        assert_eq!(picked.ask.plan, Plan::Add);
        assert_eq!(picked.ask.name, "MSFS");
        assert_eq!(picked.ask.version.as_deref(), Some("1.0"));
        assert_eq!(picked.ask.game, Some(("MSFS".into(), "2020".into())));
        // The same bytes in memory, as a download: the same answer.
        let bytes = std::io::Cursor::new(std::fs::read(&first).unwrap());
        let held = read_from(bytes, "one.zip".into(), &at.addons(), &["msfs"]);
        assert_eq!((&held.ask, &held.files), (&picked.ask, &picked.files));
        let listed = |version: &str, format| sidestick_core::game::addon_list::Published {
            signature: "msfs".into(),
            version: version.into(),
            format,
            needs_sidestick: None,
            url: String::new(),
            size: 0,
            sha256: [0; 32],
            changes: String::new(),
        };
        assert!(held.is(&listed("1.0", 11)));
        assert!(!held.is(&listed("1.1", 11)) && !held.is(&listed("1.0", 10)));
        assert_eq!(put(&picked, &at.addons(), bin), Ok(vec![]));
        assert_eq!(
            at.files(),
            ["addons/msfs/addon.toml", "addons/msfs/msfs.exe"]
        );
        // A folder around it, a file more, one less: the new one whole, nothing of the old left.
        at.have("msfs", &[("stale.txt", "x")]);
        let two = list("1.1");
        let next = at.zip(
            "two.zip",
            &[
                ("m/addon.toml", &two),
                ("m/msfs.exe", "new"),
                ("m/data/a.txt", "a"),
            ],
        );
        let picked = at.read(&next);
        assert!(matches!(
            &picked.ask.plan,
            Plan::Change {
                how: How::Update,
                ..
            }
        ));
        assert_eq!(put(&picked, &at.addons(), bin), Ok(vec![]));
        assert_eq!(
            at.files(),
            [
                "addons/msfs/addon.toml",
                "addons/msfs/data/a.txt",
                "addons/msfs/msfs.exe"
            ]
        );
        let exe = std::fs::read(at.addons().join("msfs/msfs.exe")).unwrap();
        assert_eq!(exe, b"new");
    }

    #[test]
    fn two_folders_of_it_both_go_and_anothers_stays() {
        let at = Place::new("twice");
        let l = list("1.0");
        at.have("msfs", &[("addon.toml", &l)]);
        at.have("copy of it", &[("addon.toml", &l)]);
        at.have("fake", &[("addon.toml", "signature = \"fake\"")]);
        let zip = at.zip("a.zip", &[("addon.toml", &l), ("msfs.exe", "x")]);
        let picked = at.read(&zip);
        assert!(matches!(&picked.ask.plan, Plan::Change { have, .. } if have.folders == 2));
        put(&picked, &at.addons(), bin).unwrap();
        assert_eq!(
            at.files(),
            [
                "addons/fake/addon.toml",
                "addons/msfs/addon.toml",
                "addons/msfs/msfs.exe"
            ]
        );
    }

    /// A file held open in the old folder: Windows won't move it. Everything stays as it was.
    #[test]
    fn a_folder_that_cant_move_leaves_the_old_one_in_place() {
        let at = Place::new("held");
        let l = list("1.0");
        at.have("copy", &[("addon.toml", &l), ("msfs.exe", "old")]);
        at.have("msfs", &[("addon.toml", &l), ("msfs.exe", "old")]);
        let before = at.files();
        let zip = at.zip(
            "a.zip",
            &[("addon.toml", &list("1.1")), ("msfs.exe", "new")],
        );
        let picked = at.read(&zip);
        let held = File::open(at.addons().join("msfs/msfs.exe")).unwrap();
        assert!(put(&picked, &at.addons(), bin).is_err());
        assert_eq!(at.files(), before);
        drop(held);
        assert_eq!(put(&picked, &at.addons(), bin), Ok(vec![]));
        // The Recycle Bin refusing: the new one is in place, the old one kept beside and named.
        let left = put(&picked, &at.addons(), |_| Err("no".into())).unwrap();
        assert_eq!(left, [at.0.join("addons-old").join("msfs")]);
        assert!(at.addons().join("msfs/msfs.exe").is_file());
        // And the next one doesn't trip on it.
        assert_eq!(put(&picked, &at.addons(), bin), Ok(vec![]));
        assert!(left[0].is_dir());
    }

    #[test]
    fn what_isnt_an_add_on_says_so_and_holds_nothing() {
        let at = Place::new("not");
        let why = |zip: PathBuf| {
            let picked = at.read(&zip);
            assert!(put(&picked, &at.addons(), bin).is_err());
            match picked.ask.plan {
                Plan::Refused(why) => why,
                p => panic!("{p:?}"),
            }
        };
        let text = at.0.join("text.zip");
        std::fs::write(&text, "not a zip").unwrap();
        assert_eq!(why(text), Why::NotAddon);
        assert_eq!(why(at.zip("p.zip", &[("beach.jpg", "x")])), Why::NotAddon);
        let l = list("1.0");
        let up = at.zip("up.zip", &[("addon.toml", &l), ("../msfs.exe", "x")]);
        assert_eq!(why(up), Why::NotAddon);
        let own = at.zip(
            "own.zip",
            &[("gremlin-rs.exe", "x"), ("addons/msfs/addon.toml", &l)],
        );
        assert_eq!(why(own), Why::SideStick);
        assert_eq!(why(at.zip("exe.zip", &[("addon.toml", &l)])), Why::Damaged);
        // Its data cut in the middle of a download, or changed: the exe's bytes no longer match its sum.
        let mut zip = ZipWriter::new(File::create(at.0.join("bad.zip")).unwrap());
        let stored =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for (n, data) in [("addon.toml", l.as_str()), ("msfs.exe", "THE EXE")] {
            zip.start_file(n, stored).unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        let mut bytes = std::fs::read(at.0.join("bad.zip")).unwrap();
        let i = bytes.windows(7).position(|w| w == b"THE EXE").unwrap();
        bytes[i] = b'X';
        std::fs::write(at.0.join("bad.zip"), bytes).unwrap();
        assert_eq!(why(at.0.join("bad.zip")), Why::Damaged);
        assert!(at.files().is_empty());
        assert!(read(&at.0.join("gone.zip"), &at.addons(), &["msfs"]).is_err());
    }
}
