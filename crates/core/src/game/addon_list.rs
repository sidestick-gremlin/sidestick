//! The add-ons we publish, as SideStick downloads them (IDEAS.md "The add-ons list in Settings", its review's points 1 to
//! 3, 7, 8 and 11): one signed file, checked here before a word of it is believed, then a zip checked against it. Pure:
//! the app downloads, [`super::addon_rows`] says what each row shows.
//!
//! The file: minisign's four lines, an empty line, then the list, whose exact bytes are what's signed.
//!
//! ```text
//! untrusted comment: …
//! <the signature>
//! trusted comment: …
//! <the signature of the comment>
//!
//! what = "addons"                 # what this signed text is: the same key signs other files one day
//! format = 1                      # another shape gets another address and another number
//!
//! [[addon]]                       # one per add-on and per `addon.toml` format, the newest of each
//! signature = "msfs"
//! version = "1.1"
//! format = 11                     # its `addon.toml`'s: what decides whether this SideStick runs it
//! needs_sidestick = "tester build 13" # optional: in words, only ever shown
//! url = "https://…/sidestick-msfs-1.1.zip"
//! size = 301234
//! sha256 = "…"                    # the zip's, 64 hex digits
//! changes = "…"                   # optional: its last versions' change log
//!
//! [[new]]                         # an add-on for the SideSticks that don't know it yet: text, nothing to download
//! signature = "star-citizen"
//! name = "Star Citizen"
//! what.en = "Your controllers react to your ship." # a line per language, English at least
//! what.fr = "…"
//! ```
//!
//! A wrong `[[new]]` is left out, it never refuses the list.
//!
//! A field or an add-on this SideStick doesn't know is ignored; of an entry whose format is newer than it runs, only the
//! version and the change log are read. What would loosen a check for the others (another place for the zips, a bigger most)
//! takes a new list address: this one stays as it is for the SideSticks out there. Anything else wrong refuses the whole list: the signing tool
//! reads it with this same code before it's published.

use std::collections::BTreeMap;

use minisign_verify::{Error, PublicKey, Signature};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// What the signed text says it is, and the newest shape of it this SideStick reads.
const WHAT: &str = "addons";
const LIST_FORMAT: i64 = 1;

/// The most the whole file weighs: the download stops there.
pub const MAX_FILE: usize = 128 * 1024;
/// The most its texts weigh (the change logs and what each needs), all add-ons together.
pub const MAX_TEXTS: usize = 64 * 1024;
/// The most a zip weighs (0.3 MB today).
pub const MAX_ZIP: u64 = 20 * 1024 * 1024;

/// The most new add-ons shown, and the longest name and line, in characters.
const MAX_FRESH: usize = 10;
const MAX_NAME: usize = 40;
const MAX_LINE: usize = 120;

/// Where the list comes from and what it may lead to. One value, so changing where the zips are is a change here only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Source<'a> {
    /// The list's own address.
    pub list: &'a str,
    /// How every zip's address starts: `https`, down to a `/`. `{addon}` in it is the add-on's signature: each has a place of its own.
    pub zips: &'a str,
    /// The public keys a list may be signed with (minisign's base64): the one in use and its spare.
    pub keys: &'a [&'a str],
}

impl Source<'_> {
    /// Where this add-on's zips are.
    pub fn zips_of(&self, signature: &str) -> String {
        self.zips.replace("{addon}", signature)
    }
}

/// Where the add-ons' zips are: each in the GitHub releases of its own repo, so none can come from another's. A repo keeps its
/// name for good: GitHub sends the old address to the new one, a redirect SideStick refuses.
pub const ZIPS: &str = "https://github.com/sidestick-gremlin/sidestick-{addon}/releases/download/";

/// The public halves of the two keys that sign what we publish, SideStick's versions and the add-ons: the one in use, then its
/// spare, kept off the PC. The first one lost or stolen, the spare signs in its place and the next SideStick carries a new one.
pub const KEYS: [&str; 2] = [
    "RWT2Z4QPV8NsxyU89TWBV9NUuasy04octavtF8mjSfi2e45Ii2BKUgfl",
    "RWTtO8IEqmYbPG+553ZVmxeNUe6E397+Ah9BASDiN3AR1E9D+xsUNo6p",
];

/// Where the add-ons are published: the signed list on our site, the zips on each add-on's own releases. Every SideStick out there asks this
/// address, for good: a list of another shape gets another one.
pub const PUBLISHED: Option<Source<'static>> = Some(Source {
    list: "https://sidestick.ktall.org/updates/addons-1",
    zips: ZIPS,
    keys: &KEYS,
});

/// Why a list isn't believed. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    TooBig,
    /// No signature that reads, then an empty line, then text (a login page in place of the file).
    NotSigned,
    /// Signed the older way, or another way than our keys'.
    OtherKind,
    /// Signed with a key that isn't ours.
    UnknownKey,
    /// Not the bytes that were signed.
    Changed,
    /// Ours, but another kind of file.
    OtherFile,
    /// Ours, of a shape made for a newer SideStick.
    NewerFormat,
    /// Ours, but it leads to a zip outside [`Source::zips`]: the address.
    Elsewhere(String),
    /// Ours, but wrong: what, for the log.
    Damaged(String),
}

/// Why a downloaded zip isn't the one the list names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZipRefused {
    Size,
    Fingerprint,
}

/// One add-on's version to download.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Published {
    pub signature: String,
    pub version: String,
    /// Its `addon.toml`'s format.
    pub format: u32,
    pub needs_sidestick: Option<String>,
    pub url: String,
    pub size: u64,
    pub sha256: [u8; 32],
    /// Its last versions' change log (Markdown), or nothing.
    pub changes: String,
}

/// One made for a newer SideStick: never downloaded, only named. Its address and size aren't looked at, so what a later
/// SideStick allows can't refuse the whole list to this one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Newer {
    pub signature: String,
    pub version: String,
    pub format: u32,
    /// Its change log, or nothing.
    pub changes: String,
}

/// An add-on this SideStick doesn't know: named, never downloaded or started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fresh {
    pub signature: String,
    pub name: String,
    /// What it does, by language ("en" is always there).
    pub what: BTreeMap<String, String>,
}

/// The list, checked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct List {
    pub addons: Vec<Published>,
    /// Those this SideStick can't run.
    pub newer: Vec<Newer>,
    /// Those it doesn't know at all.
    pub fresh: Vec<Fresh>,
}

/// As written, before its checks.
#[derive(Deserialize)]
struct Raw {
    version: String,
    format: u32,
    needs_sidestick: Option<String>,
    url: String,
    size: u64,
    sha256: String,
    #[serde(default)]
    changes: String,
}

impl List {
    /// The downloaded file checked and read. `known`: the signatures this SideStick runs.
    pub fn open(file: &[u8], source: &Source, known: &[&str]) -> Result<Self, Refused> {
        let file = signed_text(file, source.keys, WHAT, LIST_FORMAT)?;
        Self::read(&file, source, known)
    }

    /// The signed text read. Private: only ever after its signature.
    fn read(file: &toml::Table, source: &Source, known: &[&str]) -> Result<Self, Refused> {
        let damaged = |why: &str| Refused::Damaged(why.to_string());
        let entries = match file.get("addon") {
            None => &[][..],
            Some(toml::Value::Array(a)) => a,
            Some(_) => return Err(damaged("addon isn't a list")),
        };
        let mut addons: Vec<Published> = Vec::new();
        let mut newer = Vec::new();
        for entry in entries {
            let signature = (entry.get("signature").and_then(toml::Value::as_str))
                .ok_or_else(|| damaged("an add-on without a signature"))?;
            if !known.contains(&signature) {
                continue;
            }
            let format = entry.get("format").and_then(toml::Value::as_integer);
            if format.is_some_and(|f| f > i64::from(super::addon::FORMAT)) {
                newer.extend(Newer::read(signature, entry));
                continue;
            }
            let one = Published::read(signature, entry, source)?;
            if (addons.iter()).any(|a| a.signature == signature && a.format == one.format) {
                return Err(Refused::Damaged(format!(
                    "{signature}: format {} is there twice",
                    one.format
                )));
            }
            addons.push(one);
        }
        let texts: usize = (addons.iter())
            .map(|a| a.changes.len() + a.needs_sidestick.as_ref().map_or(0, String::len))
            .sum();
        if texts > MAX_TEXTS {
            return Err(Refused::TooBig);
        }
        let fresh = Fresh::read_all(file.get("new"), known, MAX_TEXTS - texts);
        Ok(Self {
            addons,
            newer,
            fresh,
        })
    }
}

impl Fresh {
    /// Those this SideStick doesn't know, as many as `room` holds: what's wrong is left out.
    fn read_all(entries: Option<&toml::Value>, known: &[&str], room: usize) -> Vec<Self> {
        let entries = entries.and_then(toml::Value::as_array);
        let mut out: Vec<Self> = Vec::new();
        let mut room = room;
        for one in entries.into_iter().flatten().filter_map(Self::read) {
            let weight = one.name.len() + one.what.values().map(String::len).sum::<usize>();
            let there = out.iter().any(|o| o.signature == one.signature);
            if known.contains(&one.signature.as_str())
                || there
                || weight > room
                || out.len() == MAX_FRESH
            {
                continue;
            }
            room -= weight;
            out.push(one);
        }
        out
    }

    fn read(entry: &toml::Value) -> Option<Self> {
        let words = |v: &toml::Value, most: usize| {
            let plain = v.as_str()?.trim().chars().filter(|c| !c.is_control());
            let text: String = plain.take(most).collect();
            (!text.is_empty()).then_some(text)
        };
        let what: BTreeMap<String, String> = (entry.get("what")?.as_table()?.iter())
            .filter_map(|(language, line)| Some((language.clone(), words(line, MAX_LINE)?)))
            .collect();
        what.contains_key("en").then_some(())?;
        Some(Self {
            signature: super::link::key(entry.get("signature")?.as_str()?)
                .ok()?
                .to_string(),
            name: words(entry.get("name")?, MAX_NAME)?,
            what,
        })
    }
}

impl Newer {
    /// None: one that says no version, left out.
    fn read(signature: &str, entry: &toml::Value) -> Option<Self> {
        let text = |k: &str| entry.get(k).and_then(toml::Value::as_str);
        Some(Self {
            signature: signature.to_string(),
            version: text("version").filter(|v| is_version(v))?.to_string(),
            format: u32::try_from(entry.get("format")?.as_integer()?).ok()?,
            changes: text("changes").unwrap_or_default().to_string(),
        })
    }
}

impl Published {
    fn read(signature: &str, entry: &toml::Value, source: &Source) -> Result<Self, Refused> {
        let damaged = |why: &str| Refused::Damaged(format!("{signature}: {why}"));
        // It goes in the address.
        if super::link::key(signature).is_err() {
            return Err(damaged("its signature isn't a plain name"));
        }
        let raw: Raw = (entry.clone().try_into())
            .map_err(|e: toml::de::Error| damaged(&e.message().replace('\n', " ")))?;
        if !is_version(&raw.version) {
            return Err(damaged("its version isn't numbers and dots"));
        }
        if !is_under(&raw.url, &source.zips_of(signature)) {
            return Err(Refused::Elsewhere(raw.url));
        }
        if raw.size == 0 || raw.size > MAX_ZIP {
            return Err(damaged("its zip's size is 0 or over the most"));
        }
        Ok(Self {
            signature: signature.to_string(),
            sha256: hex(&raw.sha256).ok_or_else(|| damaged("its sha256 isn't 64 hex digits"))?,
            version: raw.version,
            format: raw.format,
            needs_sidestick: raw.needs_sidestick,
            url: raw.url,
            size: raw.size,
            changes: raw.changes,
        })
    }

    /// Whether these bytes are the zip we published, checked before it's opened.
    pub fn check_zip(&self, zip: &[u8]) -> Result<(), ZipRefused> {
        check_bytes(zip, self.size, &self.sha256)
    }
}

/// Whether these bytes are the ones a signed size and fingerprint name.
pub(crate) fn check_bytes(zip: &[u8], size: u64, sha256: &[u8; 32]) -> Result<(), ZipRefused> {
    if zip.len() as u64 != size {
        return Err(ZipRefused::Size);
    }
    match Sha256::digest(zip)[..] == sha256[..] {
        true => Ok(()),
        false => Err(ZipRefused::Fingerprint),
    }
}

/// A signed file's text, once one of our keys says it's ours and it is `what` was asked for, in a shape up to `format`.
pub(crate) fn signed_text(
    file: &[u8],
    keys: &[&str],
    what: &str,
    format: i64,
) -> Result<toml::Table, Refused> {
    if file.len() > MAX_FILE {
        return Err(Refused::TooBig);
    }
    let damaged = |why: &str| Refused::Damaged(why.to_string());
    let text = std::str::from_utf8(signed(file, keys)?).map_err(|_| damaged("not UTF-8"))?;
    let file: toml::Table =
        toml::from_str(text).map_err(|e| Refused::Damaged(e.message().to_string()))?;
    if file.get("what").and_then(toml::Value::as_str) != Some(what) {
        return Err(Refused::OtherFile);
    }
    match file.get("format").and_then(toml::Value::as_integer) {
        Some(f) if f == format => Ok(file),
        Some(f) if f > format => Err(Refused::NewerFormat),
        _ => Err(damaged("no format this SideStick reads")),
    }
}

/// The signed bytes, once one of our keys says they're ours.
fn signed<'a>(file: &'a [u8], keys: &[&str]) -> Result<&'a [u8], Refused> {
    let cut = (file.windows(2).position(|w| w == b"\n\n")).ok_or(Refused::NotSigned)?;
    let (lines, text) = (&file[..cut], &file[cut + 2..]);
    let signature = (std::str::from_utf8(lines).ok())
        .and_then(|l| Signature::decode(l).ok())
        .ok_or(Refused::NotSigned)?;
    // A key that doesn't read matches nothing: refused, never let through.
    for key in keys.iter().filter_map(|k| PublicKey::from_base64(k).ok()) {
        // `false`: the older kind of signature is refused.
        match key.verify(text, &signature, false) {
            Ok(()) => return Ok(text),
            Err(Error::UnexpectedKeyId) => {}
            Err(Error::UnexpectedAlgorithm) => return Err(Refused::OtherKind),
            Err(_) => return Err(Refused::Changed),
        }
    }
    Err(Refused::UnknownKey)
}

/// `https`, under `zips`, with nothing in the rest that could lead out of it (`..`, `%2e`, `?`, a `\`).
pub(crate) fn is_under(url: &str, zips: &str) -> bool {
    let plain = |part: &str| {
        !part.is_empty()
            && !part.starts_with('.')
            && (part.chars()).all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    // The practice server on this PC, in a test build alone.
    let practice = cfg!(feature = "practice") && zips.starts_with("http://127.0.0.1:");
    (zips.starts_with("https://") || practice)
        && zips.ends_with('/')
        && (url.strip_prefix(zips)).is_some_and(|rest| rest.split('/').all(plain))
}

/// "1.10": numbers and dots, as [`super::install::compare`] reads them.
pub(crate) fn is_version(v: &str) -> bool {
    v.len() <= 40
        && (v.split('.'))
            .all(|p| (1..=9).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_digit()))
}

pub(crate) fn hex(text: &str) -> Option<[u8; 32]> {
    let digits: Option<Vec<u8>> = (text.chars())
        .map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok()))
        .collect();
    let bytes: Vec<u8> = (digits?.chunks(2))
        .map(|p| p.iter().fold(0, |n, d| n << 4 | d))
        .collect();
    (text.len() == 64).then(|| bytes.try_into().ok())?
}

#[cfg(test)]
mod tests {
    use minisign::{KeyAlgorithm, KeyPair};

    use super::*;

    const HERE: &str = "https://example.org/addons/";
    const ZIP: &[u8] = b"a zip's bytes";

    /// A throwaway key, made for the test.
    fn key() -> KeyPair {
        KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).unwrap()
    }

    fn sign(key: &KeyPair, text: &str) -> Vec<u8> {
        let s = minisign::sign(None, &key.sk, text.as_bytes(), Some("a test"), None).unwrap();
        format!("{}\n\n{text}", s.into_string().trim_end()).into_bytes()
    }

    fn open_with(file: &[u8], keys: &[&KeyPair]) -> Result<List, Refused> {
        open_at(file, keys, HERE, &["msfs"])
    }

    fn open_at(
        file: &[u8],
        keys: &[&KeyPair],
        zips: &str,
        known: &[&str],
    ) -> Result<List, Refused> {
        let keys: Vec<String> = keys.iter().map(|k| k.pk.to_base64()).collect();
        let keys: Vec<&str> = keys.iter().map(String::as_str).collect();
        let source = Source {
            list: "https://example.org/addons-1",
            zips,
            keys: &keys,
        };
        List::open(file, &source, known)
    }

    /// Signed by the right key: what the text itself gives.
    fn open(text: &str) -> Result<List, Refused> {
        let k = key();
        open_with(&sign(&k, text), &[&k])
    }

    fn sha(bytes: &[u8]) -> String {
        Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect()
    }

    fn list() -> String {
        format!(
            "what = \"addons\"\nformat = 1\n\n[[addon]]\nsignature = \"msfs\"\nversion = \"1.1\"\nformat = 11\n\
             needs_sidestick = \"tester build 13\"\nurl = \"{HERE}sidestick-msfs-1.1.zip\"\nsize = {}\n\
             sha256 = \"{}\"\nchanges = \"## MSFS add-on 1.1 (2027-01-10)\"\n",
            ZIP.len(),
            sha(ZIP)
        )
    }

    /// An entry made for a newer SideStick is only named: whatever else it says refuses nothing.
    #[test]
    fn an_entry_for_a_newer_sidestick_never_refuses_the_list() {
        let entry = "\n[[addon]]\nsignature = \"msfs\"\nversion = \"2.0\"\nformat = 99\n";
        for rest in [
            "",
            "url = \"https://elsewhere.org/a.zip\"\nsize = 99999999999\nsha256 = \"new\"\n",
            "url = 5\nchanges = 5\n",
        ] {
            let l = open(&(list() + entry + rest)).unwrap();
            assert_eq!((l.addons.len(), l.newer[0].version.as_str()), (1, "2.0"));
        }
        let odd = list() + &entry.replace("2.0", "next");
        assert!(open(&odd).unwrap().newer.is_empty());
    }

    /// The list with one piece changed (it must be there).
    fn with(from: &str, to: &str) -> String {
        let text = list();
        assert!(text.contains(from), "{from}");
        text.replacen(from, to, 1)
    }

    fn is_damaged(r: Result<List, Refused>) -> bool {
        matches!(r, Err(Refused::Damaged(_)))
    }

    #[test]
    fn a_list_we_signed_reads() {
        let one = open(&list()).unwrap().addons.remove(0);
        assert_eq!((one.version.as_str(), one.format), ("1.1", 11));
        assert_eq!(one.needs_sidestick.as_deref(), Some("tester build 13"));
        assert_eq!(one.url, format!("{HERE}sidestick-msfs-1.1.zip"));
        assert_eq!(one.changes, "## MSFS add-on 1.1 (2027-01-10)");
        assert_eq!(one.check_zip(ZIP), Ok(()));
        // None published yet.
        assert_eq!(open("what = \"addons\"\nformat = 1\n"), Ok(List::default()));
    }

    #[test]
    fn either_of_our_two_keys_signs_and_no_other() {
        let (first, spare, other) = (key(), key(), key());
        for ours in [&first, &spare] {
            assert!(open_with(&sign(ours, &list()), &[&first, &spare]).is_ok());
        }
        let file = sign(&other, &list());
        let refused = Err(Refused::UnknownKey);
        assert_eq!(open_with(&file, &[&first, &spare]), refused);
        assert_eq!(open_with(&file, &[]), refused);
    }

    /// Every byte of the text, and of the signature's lines but its first (minisign's "untrusted comment", which nothing
    /// reads): one changed and the file is refused.
    #[test]
    fn a_changed_byte_is_refused() {
        let k = key();
        let file = sign(&k, "what = \"addons\"\nformat = 1\n");
        assert!(open_with(&file, &[&k]).is_ok());
        let cut = file.windows(2).position(|w| w == b"\n\n").unwrap();
        let first = file.iter().position(|b| *b == b'\n').unwrap();
        for i in first..file.len() {
            let mut bad = file.clone();
            bad[i] ^= 1;
            let got = open_with(&bad, &[&k]);
            assert!(got.is_err(), "byte {i}");
            if i >= cut + 2 {
                assert_eq!(got, Err(Refused::Changed), "byte {i}");
            }
        }
        // A line ending changed on the way (a checkout on Windows), the end cut, a byte more.
        let crlf = sign(&k, "what = \"addons\"\nformat = 1\n");
        let crlf = String::from_utf8(crlf).unwrap();
        let (lines, text) = crlf.split_once("\n\n").unwrap();
        let crlf = format!("{lines}\n\n{}", text.replace('\n', "\r\n"));
        assert_eq!(open_with(crlf.as_bytes(), &[&k]), Err(Refused::Changed));
        assert_eq!(
            open_with(&file[..file.len() - 1], &[&k]),
            Err(Refused::Changed)
        );
        assert_eq!(
            open_with(&[&file[..], b"\n"].concat(), &[&k]),
            Err(Refused::Changed)
        );
    }

    /// A real signature of the older kind, by the key it names (minisign-verify's own test data: "test").
    #[test]
    fn the_older_kind_of_signature_is_refused() {
        let key = "RWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        let lines = "untrusted comment: signature from minisign secret key\n\
            RWQf6LRCGA9i59SLOFxz6NxvASXDJeRtuZykwQepbDEGt87ig1BNpWaVWuNrm73YiIiJbq71Wi+dP9eKL8OC351vwIasSSbXxwA=\n\
            trusted comment: timestamp:1555779966\tfile:test\n\
            QtKMXWyYcwdpZAlPF7tE2ENJkRd1ujvKjlj1m9RtHTBnZPa5WKU5uWRs5GoP5M/VqE81QFuMKI5k/SfNQUaOAA==";
        // It is a good one: only its kind is wrong.
        let sig = Signature::decode(lines).unwrap();
        let ours = PublicKey::from_base64(key).unwrap();
        assert!(ours.verify(b"test", &sig, true).is_ok());
        let file = format!("{lines}\n\ntest");
        assert_eq!(signed(file.as_bytes(), &[key]), Err(Refused::OtherKind));
    }

    #[test]
    fn what_isnt_a_signed_file_is_refused() {
        let k = key();
        for not in ["", "\n\n", "<html>\n\n<body>log in</body>", &list()] {
            let got = open_with(not.as_bytes(), &[&k]);
            assert_eq!(got, Err(Refused::NotSigned), "{not:?}");
        }
        let big = vec![b'a'; MAX_FILE + 1];
        assert_eq!(open_with(&big, &[&k]), Err(Refused::TooBig));
    }

    #[test]
    fn another_file_of_ours_and_a_newer_shape_are_refused() {
        let not = Err(Refused::OtherFile);
        assert_eq!(open(&with("\"addons\"", "\"sidestick\"")), not);
        assert_eq!(open(&with("what = \"addons\"\n", "")), not);
        let newer = with("format = 1\n", "format = 2\n");
        assert_eq!(open(&newer), Err(Refused::NewerFormat));
        for bad in ["format = 0\n", "", "format = \"1\"\n"] {
            assert!(is_damaged(open(&with("format = 1\n", bad))), "{bad:?}");
        }
        assert!(is_damaged(open("what = ")));
    }

    #[test]
    fn what_this_sidestick_doesnt_know_is_ignored() {
        // A field more, on the list and on an add-on; another add-on, of a shape of its own.
        let text = with("format = 1\n", "format = 1\nnews = \"x\"\n") + "mirror = 3\n";
        let text = text + "[[addon]]\nsignature = \"overlay\"\nurl = 5\n";
        assert_eq!(open(&text).unwrap().addons.len(), 1);
    }

    const NEW: &str = "\n[[new]]\nsignature = \"star-citizen\"\nname = \"Star Citizen\"\n\
                       what.en = \"Your ship.\"\nwhat.fr = \"Votre vaisseau.\"\n";

    #[test]
    fn a_new_add_on_is_named_unless_this_sidestick_knows_it() {
        let l = open(&(list() + NEW)).unwrap();
        assert_eq!((l.addons.len(), l.fresh.len()), (1, 1));
        assert_eq!(l.fresh[0].name, "Star Citizen");
        assert_eq!(l.fresh[0].what["fr"], "Votre vaisseau.");
        let ours = list() + &NEW.replace("star-citizen", "msfs");
        assert!(open(&ours).unwrap().fresh.is_empty(), "known: its own row");
        assert_eq!(open(&(list() + NEW + NEW)).unwrap().fresh.len(), 1);
    }

    /// Whatever is wrong with a new one, the rest of the list stands.
    #[test]
    fn a_wrong_new_add_on_is_left_out_and_refuses_nothing() {
        for (from, to) in [
            ("signature = \"star-citizen\"\n", ""),
            ("star-citizen", "Star Citizen!"),
            ("name = \"Star Citizen\"\n", ""),
            ("name = \"Star Citizen\"", "name = 5"),
            ("name = \"Star Citizen\"", "name = \"  \""),
            ("what.en = \"Your ship.\"\n", ""),
            (
                "what.en = \"Your ship.\"\nwhat.fr = \"Votre vaisseau.\"",
                "what = \"x\"",
            ),
        ] {
            assert!(NEW.contains(from), "{from}");
            let l = open(&(list() + &NEW.replacen(from, to, 1))).unwrap();
            assert_eq!((l.addons.len(), l.fresh.len()), (1, 0), "{to:?}");
        }
        let odd = with("format = 1\n", "format = 1\nnew = \"x\"\n");
        assert!(open(&odd).unwrap().fresh.is_empty());
    }

    #[test]
    fn new_add_ons_have_a_most_too() {
        let long = NEW.replace("Star Citizen", &"é".repeat(99));
        let long = long.replace("Your ship.", &"a\\nb".repeat(99));
        let one = open(&(list() + &long)).unwrap().fresh.remove(0);
        assert_eq!(one.name.chars().count(), MAX_NAME);
        assert_eq!(one.what["en"].len(), MAX_LINE);
        assert!(!one.what["en"].contains('\n'));
        let many: String = (0..MAX_FRESH + 5)
            .map(|i| NEW.replace("star-citizen", &format!("game-{i}")))
            .collect();
        assert_eq!(open(&(list() + &many)).unwrap().fresh.len(), MAX_FRESH);
        // The texts' most, all together: the change logs first, never a refusal for a new one.
        let needs = "tester build 13".len();
        let full = with(
            "## MSFS add-on 1.1 (2027-01-10)",
            &"a".repeat(MAX_TEXTS - needs),
        );
        let l = open(&(full + NEW)).unwrap();
        assert_eq!((l.addons.len(), l.fresh.len()), (1, 0));
    }

    /// The real place: each add-on's zips come from its own repo, never from SideStick's nor from another add-on's.
    #[test]
    fn an_add_on_comes_from_its_own_repo_only() {
        let k = key();
        let org = "https://github.com/sidestick-gremlin/";
        let from = |signature: &str, place: &str| {
            let url = format!("{org}{place}/releases/download/v1.1/a-1.1.zip");
            let text = with(&format!("{HERE}sidestick-msfs-1.1.zip"), &url)
                .replace("\"msfs\"", &format!("\"{signature}\""));
            open_at(&sign(&k, &text), &[&k], ZIPS, &[signature])
        };
        assert!(from("msfs", "sidestick-msfs").is_ok());
        assert!(from("star-citizen", "sidestick-star-citizen").is_ok());
        for elsewhere in ["sidestick", "sidestick-star-citizen", "sidestick-msfs-2"] {
            let got = from("msfs", elsewhere);
            assert!(matches!(got, Err(Refused::Elsewhere(_))), "{elsewhere}");
        }
        // A signature that would lead out of it.
        assert!(is_damaged(from("msfs/../sidestick", "sidestick")));
    }

    #[test]
    fn a_zip_from_elsewhere_is_refused() {
        let at = format!("{HERE}sidestick-msfs-1.1.zip");
        for url in [
            "http://example.org/addons/a.zip",
            "https://example.org/a.zip",
            "https://example.org.evil.com/addons/a.zip",
            "https://example.org/addons/",
            "https://example.org/addons/../a.zip",
            "https://example.org/addons/%2e%2e/a.zip",
            "https://example.org/addons//evil.com/a.zip",
            "https://example.org/addons/a.zip?to=evil.com",
            "https://example.org/addons/a.zip#x",
            "https://me@example.org/addons/a.zip",
            "HTTPS://example.org/addons/a.zip",
            "",
        ] {
            let got = open(&with(&at, url));
            assert_eq!(got, Err(Refused::Elsewhere(url.into())), "{url}");
        }
        assert!(open(&with(&at, &format!("{HERE}msfs-v1.1/a.zip"))).is_ok());
        // Our own place written wrong lets nothing through.
        assert!(!is_under("https://example.org.evil", "https://example.org"));
        assert!(!is_under("http://example.org/a", "http://example.org/"));
    }

    #[test]
    fn an_entry_that_is_wrong_refuses_the_list() {
        let size = format!("size = {}\n", ZIP.len());
        let over = format!("size = {}\n", MAX_ZIP + 1);
        for (from, to) in [
            (size.as_str(), ""),
            (&size, "size = 0\n"),
            (&size, "size = -1\n"),
            (&size, &over),
            ("version = \"1.1\"", "version = \"next\""),
            ("version = \"1.1\"", "version = \"1..1\""),
            ("version = \"1.1\"", "version = \"\""),
            ("format = 11", "format = \"x\""),
            ("sha256 = \"", "sha256 = \"0"),
            (&sha(ZIP)[..], "é"),
            (&sha(ZIP)[..2], "zz"),
            ("signature = \"msfs\"\n", ""),
        ] {
            assert!(is_damaged(open(&with(from, to))), "{from:?} {to:?}");
        }
        let entry = list().split_once("\n\n").unwrap().1.to_string();
        assert!(is_damaged(open(&(list() + &entry))), "the same twice");
        let other = entry.replace("format = 11", "format = 10");
        assert_eq!(open(&(list() + &other)).unwrap().addons.len(), 2);
    }

    #[test]
    fn its_texts_have_a_most() {
        let text = |n: usize| with("## MSFS add-on 1.1 (2027-01-10)", &"a".repeat(n));
        let needs = "tester build 13".len();
        assert!(open(&text(MAX_TEXTS - needs)).is_ok());
        assert_eq!(open(&text(MAX_TEXTS - needs + 1)), Err(Refused::TooBig));
    }

    #[test]
    fn a_zip_that_differs_is_refused() {
        let one = open(&list()).unwrap().addons.remove(0);
        assert_eq!(one.check_zip(&ZIP[1..]), Err(ZipRefused::Size));
        assert_eq!(one.check_zip(b""), Err(ZipRefused::Size));
        let mut bad = ZIP.to_vec();
        bad[3] ^= 1;
        assert_eq!(one.check_zip(&bad), Err(ZipRefused::Fingerprint));
    }
}
