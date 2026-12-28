//! "Add or update an add-on…" (IDEAS.md "Adding and updating an add-on"; `docs/gui/addon-install.html`): what a zip the user
//! picked is and what putting it in the add-ons folder would do, decided before anything is touched. Pure: the app reads the
//! zip and the folders, and moves them.

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use super::addon::{AddonFile, FORMAT, Header};

/// The oldest list format this SideStick takes: raised when the wire changes, so an add-on too old to be understood is said
/// before it's put in place, not once it runs (the review's point 3). Every format since the first is still read.
pub const OLDEST_FORMAT: u32 = 1;

/// The most files an add-on's zip holds, and their size unpacked. Ours has four, a few MB.
pub const MAX_FILES: usize = 100;
pub const MAX_TOTAL: u64 = 100 * 1024 * 1024;

/// An add-on's list file, beside its exe.
pub const LIST_FILE: &str = "addon.toml";

/// SideStick's own exe, by its name today and at launch: its zip picked by mistake.
const SIDESTICK: [&str; 2] = ["gremlin-rs.exe", "sidestick.exe"];

/// One entry of the zip's directory: `rel` is its safe path (None: it points out of the zip's own folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub rel: Option<PathBuf>,
    pub size: u64,
    pub dir: bool,
}

/// Why a zip isn't put in place. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// Its format, or an add-on of ours this SideStick has never heard of: what it needs, in its own words.
    NewerSideStick {
        needs: Option<String>,
    },
    TooOld,
    NotAddon,
    /// SideStick's own zip.
    SideStick,
    /// One of ours that doesn't read, or without its exe.
    Damaged,
}

/// What's in the add-ons folder that the new one replaces.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Have {
    /// The newest one's version (None: from before add-ons had one).
    pub version: Option<String>,
    /// How many folders hold it: all go.
    pub folders: usize,
    /// At least one says what it is. False: a folder of its name that doesn't read.
    pub reads: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Update,
    /// The same version: replaced (an antivirus took its exe).
    Same,
    /// An older one: the way back from a bad update.
    Back,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Plan {
    Add,
    Change { how: How, have: Have },
    Refused(Why),
}

/// One folder of the add-ons folder: its name, what its list file says of itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Folder {
    pub name: String,
    pub header: Option<Header>,
}

/// The zip's directory checked, no data read: where the add-on is in it (its root, or the one folder that holds it all).
/// `Err`: not one, or SideStick's own zip (which may carry add-ons: looked at first).
pub fn root_of(entries: &[Entry]) -> Result<PathBuf, Why> {
    let files: Vec<&Entry> = entries.iter().filter(|e| !e.dir).collect();
    let is_named = |p: &Path, names: &[&str]| {
        (p.file_name()).is_some_and(|n| names.iter().any(|x| n.eq_ignore_ascii_case(x)))
    };
    // At the root, or in the one folder a zip made by hand has around it.
    let near = |depth: usize, names: &[&str]| -> Vec<&Path> {
        (files.iter().filter_map(|e| e.rel.as_deref()))
            .filter(|p| p.components().count() == depth && is_named(p, names))
            .collect()
    };
    if !near(1, &SIDESTICK).is_empty() || !near(2, &SIDESTICK).is_empty() {
        return Err(Why::SideStick);
    }
    let root = match (&near(1, &[LIST_FILE])[..], &near(2, &[LIST_FILE])[..]) {
        ([_], _) => PathBuf::new(),
        ([], [one]) => one.parent().map(Path::to_path_buf).unwrap_or_default(),
        _ => return Err(Why::NotAddon),
    };
    let mut seen = BTreeSet::new();
    let mut total: u64 = 0;
    for e in &files {
        total = total.saturating_add(e.size);
        let inside = e.rel.as_deref().and_then(|p| p.strip_prefix(&root).ok());
        let ok = inside.is_some_and(|p| {
            plain(p) && seen.insert(p.to_string_lossy().replace('\\', "/").to_lowercase())
        });
        if !ok || total > MAX_TOTAL || seen.len() > MAX_FILES {
            return Err(Why::NotAddon);
        }
    }
    Ok(root)
}

/// A path Windows writes as it reads: folders and a file name, no `..`, no drive or stream (`a:b`), nothing Windows trims.
pub(crate) fn plain(p: &Path) -> bool {
    p.components().next().is_some()
        && p.components().all(|c| match c {
            Component::Normal(n) => n.to_str().is_some_and(|n| {
                !n.contains([':', '*', '?', '"', '<', '>', '|'])
                    && !n.chars().any(char::is_control)
                    && !n.ends_with(['.', ' '])
            }),
            _ => false,
        })
}

/// What the add-on is, for the dialog: its name and version, and what putting it in place would do. `text`: its list file;
/// `has`: whether the zip holds this file beside it; `known`: the signatures this SideStick runs; `folders`: the add-ons
/// folder's. The header None: not an add-on.
pub fn judge(
    text: &str,
    has: impl Fn(&str) -> bool,
    known: &[&str],
    folders: &[Folder],
) -> (Option<Header>, Plan) {
    let Some(header) = Header::read(text) else {
        return (None, Plan::Refused(Why::NotAddon));
    };
    let newer = Why::NewerSideStick {
        needs: header.needs_sidestick.clone(),
    };
    let refused = match header.format {
        // One of ours this SideStick has never heard of (the overlay, on an older one).
        _ if !known.contains(&header.signature.as_str()) => Some(newer),
        Some(f) if f > FORMAT => Some(newer),
        Some(f) if f < OLDEST_FORMAT => Some(Why::TooOld),
        _ => match AddonFile::parse(text) {
            Ok(file) if has(&file.exe) => None,
            _ => Some(Why::Damaged),
        },
    };
    let plan = match (refused, have(&header.signature, folders)) {
        (Some(why), _) => Plan::Refused(why),
        (None, None) => Plan::Add,
        (None, Some(have)) => Plan::Change {
            how: match compare(header.version.as_deref(), have.version.as_deref()) {
                _ if !have.reads => How::Update,
                Ordering::Greater => How::Update,
                Ordering::Equal => How::Same,
                Ordering::Less => How::Back,
            },
            have,
        },
    };
    (Some(header), plan)
}

/// The folders an add-on of this signature takes the place of: each one that claims it, and one of its own name that says
/// nothing that reads (a copy cut short).
pub fn replaced<'a>(signature: &str, folders: &'a [Folder]) -> Vec<&'a Folder> {
    (folders.iter()).filter(|f| claims(f, signature)).collect()
}

/// Whether this folder is (or was) this add-on: it says so, or it has its name and says nothing that reads.
pub fn claims(folder: &Folder, signature: &str) -> bool {
    match &folder.header {
        Some(h) => h.signature == signature,
        None => folder.name.eq_ignore_ascii_case(signature),
    }
}

fn have(signature: &str, folders: &[Folder]) -> Option<Have> {
    let old = replaced(signature, folders);
    let versions = (old.iter()).filter_map(|f| f.header.as_ref()?.version.as_deref());
    (!old.is_empty()).then(|| Have {
        version: versions
            .max_by(|a, b| compare(Some(a), Some(b)))
            .map(str::to_string),
        folders: old.len(),
        reads: old.iter().any(|f| f.header.is_some()),
    })
}

/// Two versions, number by number ("1.10" is after "1.9", "1.0" is "1"); none is older than any.
pub fn compare(a: Option<&str>, b: Option<&str>) -> Ordering {
    let numbers = |v: &str| -> Vec<u64> {
        let mut n: Vec<u64> = (v.trim().trim_start_matches(['v', 'V']).split('.'))
            .map(|p| {
                let digits: String = p.chars().take_while(char::is_ascii_digit).collect();
                digits.parse().unwrap_or(0)
            })
            .collect();
        while n.last() == Some(&0) {
            n.pop();
        }
        n
    };
    match (a, b) {
        (Some(a), Some(b)) => numbers(a).cmp(&numbers(b)),
        (a, b) => a.is_some().cmp(&b.is_some()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(names: &[&str]) -> Vec<Entry> {
        (names.iter())
            .map(|n| Entry {
                rel: (!n.contains("..")).then(|| PathBuf::from(n)),
                size: 10,
                dir: n.ends_with('/'),
            })
            .collect()
    }

    fn list(format: u32, version: Option<&str>) -> String {
        let version = version.map_or(String::new(), |v| format!("version = \"{v}\"\n"));
        format!(
            "format = {format}\nsignature = \"msfs\"\n{version}game = \"Flight\"\nshort = \"MSFS\"\n\
             reads = \"2020\"\nexe = \"msfs.exe\"\n"
        )
    }

    fn folder(name: &str, text: &str) -> Folder {
        Folder {
            name: name.into(),
            header: Header::read(text),
        }
    }

    fn plan(text: &str, folders: &[Folder]) -> Plan {
        judge(text, |f| f == "msfs.exe", &["msfs"], folders).1
    }

    #[test]
    fn versions_compare_by_their_numbers() {
        use Ordering::*;
        for (a, b, is) in [
            (Some("1.10"), Some("1.9"), Greater),
            (Some("0.9"), Some("1.0"), Less),
            (Some("1.0"), Some("1"), Equal),
            (Some("v1.1"), Some("1.1.0"), Equal),
            (Some("0"), None, Greater),
            (None, None, Equal),
            (None, Some("0.1"), Less),
        ] {
            assert_eq!(compare(a, b), is, "{a:?} {b:?}");
        }
    }

    #[test]
    fn an_add_on_is_at_the_zips_root_or_in_its_one_folder() {
        let at = |names: &[&str]| root_of(&entries(names));
        assert_eq!(at(&["addon.toml", "msfs.exe"]), Ok(PathBuf::new()));
        let one = at(&["msfs/", "msfs/addon.toml", "msfs/msfs.exe"]);
        assert_eq!(one, Ok(PathBuf::from("msfs")));
        for not in [
            &["beach.jpg"][..],
            &[],
            &["a/addon.toml", "b/addon.toml"],
            &["a/b/addon.toml"],
            &["msfs/addon.toml", "stray.txt"],
            &["addon.toml", "../evil.exe"],
            &["addon.toml", "x.exe:stream"],
            &["addon.toml", "x.exe."],
            &["addon.toml", "X.exe", "x.exe"],
        ] {
            assert_eq!(at(not), Err(Why::NotAddon), "{not:?}");
        }
        // SideStick's own zip, the ones that carried the MSFS add-on included, with a folder around it or not.
        for own in [
            &["gremlin-rs.exe", "addons/msfs/addon.toml"][..],
            &["sidestick-1/SideStick.exe", "sidestick-1/LICENSE"],
        ] {
            assert_eq!(at(own), Err(Why::SideStick), "{own:?}");
        }
    }

    #[test]
    fn a_zip_too_big_or_too_full_is_refused() {
        let mut big = entries(&["addon.toml", "msfs.exe"]);
        big[1].size = MAX_TOTAL;
        assert_eq!(root_of(&big), Err(Why::NotAddon));
        big[1].size = u64::MAX;
        assert_eq!(root_of(&big), Err(Why::NotAddon));
        let names: Vec<String> = (0..MAX_FILES).map(|i| format!("{i}.txt")).collect();
        let mut many: Vec<&str> = names.iter().map(String::as_str).collect();
        many.push("addon.toml");
        assert_eq!(root_of(&entries(&many)), Err(Why::NotAddon));
    }

    #[test]
    fn a_first_one_an_update_the_same_and_an_older_one() {
        let v = |v| list(11, Some(v));
        assert_eq!(plan(&v("1.0"), &[]), Plan::Add);
        let other = folder("sc", "signature = \"star-citizen\"");
        assert_eq!(plan(&v("1.0"), &[other]), Plan::Add, "another's folder");
        let how = |new: &str, old: &str| match plan(new, &[folder("msfs", old)]) {
            Plan::Change { how, have } => (how, have.version),
            p => panic!("{p:?}"),
        };
        assert_eq!(how(&v("1.1"), &v("1.0")), (How::Update, Some("1.0".into())));
        assert_eq!(how(&v("1.0"), &list(10, None)), (How::Update, None));
        assert_eq!(how(&v("1.1"), &v("1.1")).0, How::Same);
        assert_eq!(how(&v("1.0"), &v("1.1")).0, How::Back);
        assert_eq!(how(&list(10, None), &v("0.9")).0, How::Back);
        // The one in place made for a newer SideStick: its header still says its version.
        assert_eq!(how(&v("1.0"), &list(99, Some("2.0"))).0, How::Back);
    }

    #[test]
    fn two_folders_of_it_and_one_that_doesnt_read_are_all_replaced() {
        let folders = [
            folder("msfs", &list(11, Some("1.9"))),
            folder("msfs copy", &list(11, Some("1.10"))),
            folder("fake", "signature = \"fake\""),
        ];
        let Plan::Change { how, have } = plan(&list(11, Some("1.10")), &folders) else {
            panic!()
        };
        assert_eq!((how, have.folders), (How::Same, 2));
        assert_eq!(have.version.as_deref(), Some("1.10"), "the newest");
        // Its own name with nothing that reads in it: replaced. Another's name: left alone.
        let broken = [folder("MSFS", "signature = "), folder("notes", "")];
        let Plan::Change { how, have } = plan(&list(11, Some("1.0")), &broken) else {
            panic!()
        };
        assert_eq!((how, have.folders, have.reads), (How::Update, 1, false));
    }

    #[test]
    fn what_doesnt_fit_is_refused_with_its_name() {
        let needs = |n: &str| {
            Plan::Refused(Why::NewerSideStick {
                needs: Some(n.into()),
            })
        };
        let newer = "format = 99\nsignature = \"msfs\"\nversion = \"2.0\"\nneeds_sidestick = \"0.6\"\n[[new]]\n";
        let (header, p) = judge(newer, |_| true, &["msfs"], &[]);
        assert_eq!(p, needs("0.6"));
        assert_eq!(header.unwrap().version.as_deref(), Some("2.0"));
        // One of ours this SideStick has never heard of.
        let overlay = "format = 11\nsignature = \"overlay\"\nneeds_sidestick = \"0.7\"\n";
        assert_eq!(plan(overlay, &[]), needs("0.7"));
        assert_eq!(plan(&list(0, None), &[]), Plan::Refused(Why::TooOld));
        for damaged in [
            list(11, None).replace("msfs.exe", "gone.exe"),
            list(11, None).replace("reads", "raeds"),
            list(11, None).replace("format = 11", "format = \"x\""),
        ] {
            assert_eq!(plan(&damaged, &[]), Plan::Refused(Why::Damaged));
        }
        for not in ["", "hello", "name = \"x\""] {
            let not = judge(not, |_| true, &["msfs"], &[]);
            assert_eq!(not, (None, Plan::Refused(Why::NotAddon)));
        }
    }
}
