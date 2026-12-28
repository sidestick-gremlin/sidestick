//! SideStick's own newer version, as it reads what's out (DESIGN.md "Settings", Updates): one small signed file, checked here
//! before a word of it is believed, then the zip it names checked against it. The signature, the addresses and the
//! fingerprint are [`crate::game::addon_list`]'s, with the same keys. Pure: the app downloads, asks and puts in place.
//!
//! A file of its own, not an entry of the add-ons' list: there, one wrong entry refuses the whole list, and a slip on an
//! add-on must never keep SideStick from its update.
//!
//! The file: minisign's four lines, an empty line, then this text, whose exact bytes are what's signed.
//!
//! ```text
//! what = "sidestick"              # what this signed text is: the add-ons' list says "addons"
//! format = 1                      # another shape gets another address and another number
//! version = "0.9.2"
//! url = "https://…/v0.9.2/SideStick-0.9.2.zip"
//! size = 13936959
//! sha256 = "…"                    # the zip's, 64 hex digits
//! changes = "…"                   # its last versions' change log
//! ```
//!
//! A field this SideStick doesn't know is ignored. Anything wrong refuses the file: the signing tool reads it with this
//! same code before it's published.

use std::collections::BTreeSet;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::game::addon_list::{self, MAX_TEXTS, Refused, Source, ZipRefused};
use crate::game::addon_rows;
use crate::game::install::{Entry, compare, plain};

/// What the signed text says it is, and the newest shape of it this SideStick reads.
const WHAT: &str = "sidestick";
const FILE_FORMAT: i64 = 1;

/// The most the zip weighs (14 MB today).
pub const MAX_ZIP: u64 = 60 * 1024 * 1024;

/// The most its files weigh unpacked, and the most of them (41 MB and 117 today, the guide's pages mostly).
const MAX_UNPACKED: u64 = 300 * 1024 * 1024;
const MAX_FILES: usize = 2000;

/// The exe's name in the zip. On a PC it keeps the name it has there.
pub const EXE: &str = "SideStick.exe";
/// The folder an update works in, inside SideStick's own.
pub const FOLDER: &str = "SideStick update";

/// Where SideStick's own versions are published: the signed file on our site, the zips on our releases. Every SideStick out there
/// asks this address, for good: a file of another shape gets another one.
pub const PUBLISHED: Option<Source<'static>> = Some(Source {
    list: "https://sidestick.ktall.org/updates/sidestick-1",
    zips: "https://github.com/sidestick-gremlin/sidestick/releases/download/",
    keys: &addon_list::KEYS,
});

/// The version that's out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    pub version: String,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
    /// Its last versions' change log (Markdown).
    pub changes: String,
}

/// As written, before its checks.
#[derive(Deserialize)]
struct Raw {
    version: String,
    url: String,
    size: u64,
    sha256: String,
    changes: String,
}

impl Update {
    /// The downloaded file checked and read.
    pub fn open(file: &[u8], source: &Source) -> Result<Self, Refused> {
        let text = addon_list::signed_text(file, source.keys, WHAT, FILE_FORMAT)?;
        let damaged = |why: &str| Refused::Damaged(why.to_string());
        let raw: Raw = (toml::Value::Table(text).try_into())
            .map_err(|e: toml::de::Error| damaged(&e.message().replace('\n', " ")))?;
        if !addon_list::is_version(&raw.version) {
            return Err(damaged("its version isn't numbers and dots"));
        }
        if !addon_list::is_under(&raw.url, source.zips) {
            return Err(Refused::Elsewhere(raw.url));
        }
        if raw.size == 0 || raw.size > MAX_ZIP {
            return Err(damaged("its zip's size is 0 or over the most"));
        }
        if raw.changes.len() > MAX_TEXTS {
            return Err(Refused::TooBig);
        }
        Ok(Self {
            sha256: addon_list::hex(&raw.sha256)
                .ok_or_else(|| damaged("its sha256 isn't 64 hex digits"))?,
            version: raw.version,
            url: raw.url,
            size: raw.size,
            changes: raw.changes,
        })
    }

    /// Whether it's newer than the SideStick that asks: never the same again, never back. `tester`: a tester build, which
    /// comes before the version it carries the number of.
    pub fn is_newer_than(&self, here: &str, tester: bool) -> bool {
        let order = compare(Some(&self.version), Some(here));
        order.is_gt() || (tester && order.is_eq())
    }

    /// What's new since the version that asks, every one it skipped included (a tester build reads its own version's too), and
    /// whether older ones are left out: the file carries as many as fit.
    pub fn whats_new(&self, here: &str, tester: bool) -> (String, bool) {
        addon_rows::whats_new_since(&self.changes, Some(here), tester)
    }

    /// Whether these bytes are the zip we published, checked before it's opened.
    pub fn check_zip(&self, zip: &[u8]) -> Result<(), ZipRefused> {
        addon_list::check_bytes(zip, self.size, &self.sha256)
    }
}

/// Whether the zip's directory is a SideStick to put in place, no data read: its exe at the root, every name one Windows writes
/// as it reads, none twice, nothing in the update's own folder.
pub fn is_sidestick(entries: &[Entry]) -> bool {
    let mut seen = BTreeSet::new();
    let mut total: u64 = 0;
    let files = entries.iter().filter(|e| !e.dir);
    for e in files {
        total = total.saturating_add(e.size);
        let fits = e.rel.as_deref().is_some_and(|p| {
            let first = p.components().next().map(|c| c.as_os_str());
            plain(p)
                && !first.is_some_and(|f| f.eq_ignore_ascii_case(FOLDER))
                && seen.insert(p.to_string_lossy().replace('\\', "/").to_lowercase())
        });
        if !fits || total > MAX_UNPACKED || seen.len() > MAX_FILES {
            return false;
        }
    }
    entries
        .iter()
        .any(|e| !e.dir && e.rel.as_deref() == Some(Path::new(EXE)))
}

/// Why SideStick is still the version it was. `error`: Windows' own words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Trouble {
    /// A development build never updates itself.
    DevBuild,
    /// The zip doesn't open or isn't a SideStick.
    NotSideStick,
    /// Another SideStick from the same folder runs (a `run` in a terminal, say).
    StillRunning,
    /// SideStick's folder can't be written in.
    CantWrite { file: String, error: String },
    /// The setup couldn't be backed up first.
    NoBackup { error: String },
    /// Windows, or an antivirus, doesn't let the new version run.
    WontRun { error: String },
    /// A file couldn't be replaced; every one before it was put back.
    CantReplace { file: String, error: String },
    /// Files couldn't be put back either: the old version's are kept in `folder`.
    NotPutBack { folder: String, error: String },
    /// Cut on the way (a power cut): each file is whole, the old one or the new one.
    Cut,
    /// One a newer SideStick wrote.
    #[serde(other)]
    Unknown,
}

/// What an update did, left for the SideStick that opens next: the new one, or the old one again.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum Outcome {
    /// Left before the first file moves, replaced by one of the two others: still there, the update was cut.
    Started {
        from: String,
        to: String,
    },
    Updated {
        from: String,
        to: String,
    },
    Failed {
        to: String,
        #[serde(flatten)]
        why: Trouble,
    },
}

impl Outcome {
    pub fn write(&self) -> String {
        toml::to_string(self).unwrap_or_default()
    }

    /// As the SideStick that finds it says it: a cut update is done when it's the new version that opens (its exe goes last).
    pub fn settled(self, here: &str) -> Self {
        match self {
            Self::Started { from, to } if to == here => Self::Updated { from, to },
            Self::Started { to, .. } => Self::Failed {
                to,
                why: Trouble::Cut,
            },
            said => said,
        }
    }

    /// A note that doesn't read still says an update was tried.
    pub fn read(text: &str) -> Self {
        toml::from_str(text).unwrap_or(Self::Failed {
            to: String::new(),
            why: Trouble::Unknown,
        })
    }
}

#[cfg(test)]
mod tests {
    use minisign::{KeyAlgorithm, KeyPair};

    use super::*;

    const ZIPS: &str = "https://example.org/sidestick/releases/download/";
    const ZIP: &[u8] = b"a zip's bytes";
    /// [`ZIP`]'s SHA-256.
    fn sha() -> String {
        use sha2::{Digest, Sha256};
        (Sha256::digest(ZIP).iter())
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn file() -> String {
        format!(
            "what = \"sidestick\"\nformat = 1\nversion = \"0.9.2\"\nurl = \"{ZIPS}v0.9.2/SideStick-0.9.2.zip\"\n\
             size = {}\nsha256 = \"{}\"\nchanges = \"\"\"\n## SideStick 0.9.2 (2027-01-20)\n- Two.\n\
             ## SideStick 0.9.1 (2027-01-10)\n- One.\n## SideStick 0.9.0 (2026-12-28)\n- Zero.\n\"\"\"\n",
            ZIP.len(),
            sha()
        )
    }

    /// Signed by the right key: what the text itself gives.
    fn open(text: &str) -> Result<Update, Refused> {
        let key = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let lines = minisign::sign(None, &key.sk, text.as_bytes(), None, None).unwrap();
        let file = format!("{}\n\n{text}", lines.into_string().trim_end());
        open_with(file.as_bytes(), &key.pk.to_base64())
    }

    fn open_with(file: &[u8], key: &str) -> Result<Update, Refused> {
        let source = Source {
            list: "https://example.org/sidestick-1",
            zips: ZIPS,
            keys: &[key],
        };
        Update::open(file, &source)
    }

    /// The file with one piece changed (it must be there).
    fn with(from: &str, to: &str) -> Result<Update, Refused> {
        let text = file();
        assert!(text.contains(from), "{from}");
        open(&text.replacen(from, to, 1))
    }

    #[test]
    fn a_file_we_signed_reads() {
        let u = open(&file()).unwrap();
        assert_eq!(u.version, "0.9.2");
        assert_eq!(u.url, format!("{ZIPS}v0.9.2/SideStick-0.9.2.zip"));
        assert_eq!(u.check_zip(ZIP), Ok(()));
        assert_eq!(u.check_zip(&ZIP[1..]), Err(ZipRefused::Size));
        let mut bad = ZIP.to_vec();
        bad[3] ^= 1;
        assert_eq!(u.check_zip(&bad), Err(ZipRefused::Fingerprint));
        // What a later one adds is ignored.
        assert!(with("format = 1\n", "format = 1\nnews = 5\n").is_ok());
    }

    /// The signature's own cases are the add-ons' list's: here, that nothing gets past it.
    #[test]
    fn a_file_we_did_not_sign_is_refused() {
        let key = || KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let (ours, other) = (key(), key());
        let lines = minisign::sign(None, &other.sk, file().as_bytes(), None, None).unwrap();
        let signed = format!("{}\n\n{}", lines.into_string().trim_end(), file());
        let (ours, other) = (ours.pk.to_base64(), other.pk.to_base64());
        assert!(open_with(signed.as_bytes(), &other).is_ok());
        assert_eq!(
            open_with(signed.as_bytes(), &ours),
            Err(Refused::UnknownKey)
        );
        let changed = signed.replace("version = \"0.9.2\"", "version = \"0.9.3\"");
        assert_eq!(open_with(changed.as_bytes(), &other), Err(Refused::Changed));
        assert_eq!(
            open_with(file().as_bytes(), &other),
            Err(Refused::NotSigned)
        );
    }

    #[test]
    fn the_add_ons_list_and_a_newer_shape_are_refused() {
        assert_eq!(with("\"sidestick\"", "\"addons\""), Err(Refused::OtherFile));
        assert_eq!(
            with("format = 1\n", "format = 2\n"),
            Err(Refused::NewerFormat)
        );
    }

    #[test]
    fn a_zip_from_elsewhere_is_refused() {
        let at = format!("{ZIPS}v0.9.2/SideStick-0.9.2.zip");
        for url in [
            "https://example.org/other/releases/download/v0.9.2/a.zip",
            "https://example.org/sidestick/releases/download/../../../other/a.zip",
            "http://example.org/sidestick/releases/download/v0.9.2/a.zip",
            "",
        ] {
            assert_eq!(with(&at, url), Err(Refused::Elsewhere(url.into())), "{url}");
        }
    }

    #[test]
    fn a_wrong_file_is_refused() {
        let size = format!("size = {}\n", ZIP.len());
        let over = format!("size = {}\n", MAX_ZIP + 1);
        for (from, to) in [
            ("version = \"0.9.2\"", "version = \"next\""),
            ("version = \"0.9.2\"\n", ""),
            (size.as_str(), "size = 0\n"),
            (&size, "size = -1\n"),
            (&size, &over),
            ("sha256 = \"", "sha256 = \"0"),
            ("changes = ", "change = "),
        ] {
            let got = with(from, to);
            assert!(matches!(got, Err(Refused::Damaged(_))), "{to:?}: {got:?}");
        }
        let long = "a".repeat(MAX_TEXTS);
        assert_eq!(with("- Two.", &long), Err(Refused::TooBig));
    }

    #[test]
    fn only_a_newer_one_is_offered() {
        let u = open(&file()).unwrap();
        for older in ["0.9.1", "0.9", "0.8.12"] {
            assert!(u.is_newer_than(older, false), "{older}");
        }
        for not in ["0.9.2", "0.9.10", "1.0.0"] {
            assert!(!u.is_newer_than(not, false), "{not}");
        }
        // Its own tester builds come before it, a later version's don't.
        assert!(u.is_newer_than("0.9.2-t3", true));
        assert!(!u.is_newer_than("0.9.3-t1", true));
    }

    #[test]
    fn our_own_address_and_keys_read() {
        let at = PUBLISHED.unwrap();
        assert!(at.list.starts_with("https://") && at.list.ends_with(&format!("-{FILE_FORMAT}")));
        assert!(addon_list::is_under(
            &format!("{}v0.9.2/SideStick-0.9.2.zip", at.zips),
            at.zips
        ));
        assert_ne!(at.keys[0], at.keys[1]);
        for key in at.keys {
            assert!(minisign_verify::PublicKey::from_base64(key).is_ok());
        }
        // Signed by a key that isn't ours: refused.
        let other = KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap();
        let lines = minisign::sign(None, &other.sk, file().as_bytes(), None, None).unwrap();
        let signed = format!("{}\n\n{}", lines.into_string().trim_end(), file());
        assert_eq!(
            Update::open(signed.as_bytes(), &at),
            Err(Refused::UnknownKey)
        );
    }

    fn entries(names: &[&str]) -> Vec<Entry> {
        (names.iter())
            .map(|n| Entry {
                rel: Some(n.into()),
                size: 10,
                dir: n.ends_with('/'),
            })
            .collect()
    }

    #[test]
    fn only_a_sidestick_is_put_in_place() {
        let ours = ["guide/", "guide/index.html", "SideStick.exe", "LICENSE"];
        assert!(is_sidestick(&entries(&ours)));
        for bad in [
            "../LICENSE",
            "C:/LICENSE",
            "a:b",
            "guide/INDEX.html",
            "SideStick update/new/a",
            "sidestick UPDATE/a",
        ] {
            let mut names = ours.to_vec();
            names.push(bad);
            assert!(!is_sidestick(&entries(&names)), "{bad}");
        }
        assert!(!is_sidestick(&entries(&["guide/index.html"])));
        assert!(!is_sidestick(&entries(&["SideStick/SideStick.exe"])));
        let mut out = entries(&ours);
        out[3].rel = None;
        assert!(!is_sidestick(&out), "a name out of the zip's own folder");
        let mut big = entries(&ours);
        big[3].size = u64::MAX;
        assert!(!is_sidestick(&big));
        let names: Vec<String> = (0..MAX_FILES).map(|i| format!("{i}.txt")).collect();
        let mut many: Vec<&str> = names.iter().map(String::as_str).collect();
        many.push(EXE);
        assert!(!is_sidestick(&entries(&many)));
    }

    /// Written by one version and read by another: these lines never change shape.
    #[test]
    fn the_note_reads_back_and_an_older_sidestick_reads_a_newer_ones() {
        let error = "Access is denied. (os error 5)".to_string();
        let to = "0.9.2".to_string();
        let done = Outcome::Updated {
            from: "0.9.1".into(),
            to: to.clone(),
        };
        assert_eq!(
            done.write(),
            "result = \"updated\"\nfrom = \"0.9.1\"\nto = \"0.9.2\"\n"
        );
        assert_eq!(Outcome::read(&done.write()), done);
        let file = r"D:\SideStick\guide\index.html".to_string();
        for why in [
            Trouble::StillRunning,
            Trouble::WontRun {
                error: error.clone(),
            },
            Trouble::CantReplace { file, error },
        ] {
            let failed = Outcome::Failed {
                to: to.clone(),
                why,
            };
            assert_eq!(Outcome::read(&failed.write()), failed);
        }
        // Cut before its end: done if the new one is there, not if it's still the old one.
        let started = Outcome::Started {
            from: "0.9.1".into(),
            to: to.clone(),
        };
        let started = Outcome::read(&started.write());
        assert_eq!(started.clone().settled("0.9.2"), done);
        let cut = Outcome::Failed {
            to: to.clone(),
            why: Trouble::Cut,
        };
        assert_eq!(started.settled("0.9.1"), cut);
        assert_eq!(cut.clone().settled("0.9.2"), cut, "only a cut one changes");
        let newer = "result = \"failed\"\nto = \"0.9.2\"\nwhy = \"the_moon\"\nphase = 3\n";
        let why = Trouble::Unknown;
        assert_eq!(Outcome::read(newer), Outcome::Failed { to, why });
        assert!(matches!(Outcome::read("half a li"), Outcome::Failed { .. }));
    }

    #[test]
    fn whats_new_has_every_version_skipped() {
        let u = open(&file()).unwrap();
        let heads = |here: &str, tester| {
            let (text, older) = u.whats_new(here, tester);
            let versions: Vec<String> = (text.lines())
                .filter_map(|l| l.strip_prefix("## SideStick "))
                .map(|l| l[..5].to_string())
                .collect();
            (versions.join(" "), older)
        };
        assert_eq!(heads("0.9.0", false), ("0.9.2 0.9.1".into(), false));
        assert_eq!(heads("0.9.1", false), ("0.9.2".into(), false));
        // A tester build hasn't read the version it became.
        assert_eq!(heads("0.9.2-t3", true), ("0.9.2".into(), false));
        assert_eq!(heads("0.9.1-t3", true), ("0.9.2 0.9.1".into(), false));
        // From before the oldest one the file has: all of them, and that some are missing.
        assert_eq!(heads("0.8", false), ("0.9.2 0.9.1 0.9.0".into(), true));
    }
}
