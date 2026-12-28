//! Our own tool, never shipped: the signed list of add-ons SideStick downloads (`sidestick_core::game::addon_list`), made from
//! the add-ons' zips, and the signed file of its own newest version (`sidestick_core::app_update`), made from its release
//! zip. Signed with nothing to type. `tools/release.ps1` runs it.
//!
//! The secret key is locked by Windows to this user account (DPAPI): copied to another PC it opens nothing. It's opened in
//! memory only, never written in clear, printed or logged. Its folder is outside the repos and SideStick's own folder.
//!
//! The spare is a pair of its own, its public half in SideStick from the start. Its secret half is in clear in one file kept off
//! the PC: `--key` takes that file too, the day the first key is lost or stolen.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use minisign::{KeyAlgorithm, KeyPair, PublicKey, SecretKey, SecretKeyBox};
use sha2::{Digest, Sha256};
use sidestick_core::app_update::{self, Update};
use sidestick_core::game::addon::Header;
use sidestick_core::game::addon_list::{List, MAX_TEXTS, MAX_ZIP, PUBLISHED, Source};
use sidestick_core::game::addon_rows::{last_versions, versions_within};
use sidestick_core::game::install::{self, Entry, LIST_FILE, Plan};

mod lock;

/// The key's two files, in its folder.
const LOCKED: &str = "key.locked";
const PUBLIC: &str = "key.pub";

/// SideStick's exe, at the root of its zip.
const APP: &str = "SideStick.exe";

/// How many versions of its change log an add-on's entry carries.
const VERSIONS: usize = 5;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    does: Does,
}

#[derive(Subcommand)]
enum Does {
    /// Makes a key pair in this folder, its secret half locked to this Windows account; prints the public half.
    Key { folder: PathBuf },
    /// Makes the spare pair: its secret half in clear in this file, to keep off this PC; prints the public half.
    Spare { file: PathBuf },
    /// Opens a key (its folder, or the spare's file), signs a word with it and reads it back; prints its public half.
    Prove { key: PathBuf },
    /// Makes and signs the list from the add-ons' zips, then reads it back as SideStick does.
    List {
        /// The key's folder, or the spare's file.
        #[arg(long)]
        key: PathBuf,
        /// The list to write.
        #[arg(long)]
        out: PathBuf,
        /// The list before: its add-ons of another format stay.
        #[arg(long)]
        keep: Option<PathBuf>,
        /// The add-ons to announce to the SideSticks that don't know them: our file of `[[new]]` entries.
        #[arg(long)]
        new: Option<PathBuf>,
        /// For the practice server: where its zips are, down to a "/". Signed for this key alone, not a real list.
        #[arg(long)]
        practice: Option<String>,
        zips: Vec<PathBuf>,
    },
    /// Prints the published list's address.
    Address,
    /// Prints where these add-ons' zips are published, a line each: what the release script compares them with before it signs.
    ZipAddresses { zips: Vec<PathBuf> },
    /// Checks a published list and its zips, downloaded, as SideStick does.
    Check { list: PathBuf, zips: Vec<PathBuf> },
    /// Makes and signs the file of SideStick's own newest version from its release zip, then reads it back as SideStick does.
    App {
        /// The key's folder, or the spare's file.
        #[arg(long)]
        key: PathBuf,
        /// The file to write.
        #[arg(long)]
        out: PathBuf,
        /// For the practice server: where its zip is, down to a "/". Signed for this key alone, not a real file.
        #[arg(long)]
        practice: Option<String>,
        zip: PathBuf,
    },
    /// Prints the address of that published file.
    AppAddress,
    /// Checks that published file and its zip, downloaded, as SideStick does.
    AppCheck { file: PathBuf, zip: PathBuf },
}

/// Nothing published for SideStick itself.
const NO_APP: &str = "SideStick has no address for its own updates yet";

fn main() -> ExitCode {
    match run(Cli::parse().does) {
        Ok(said) => {
            println!("{said}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("sidestick-sign: {why}");
            ExitCode::FAILURE
        }
    }
}

fn run(does: Does) -> Result<String, String> {
    match does {
        Does::Key { folder } => {
            outside(&folder)?;
            let pair = pair()?;
            let secret = secret(&pair)?;
            std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            write_new(&folder.join(LOCKED), &lock::lock(secret.as_bytes())?)?;
            let public = pair.pk.to_base64();
            write_new(&folder.join(PUBLIC), public.as_bytes())?;
            Ok(public)
        }
        Does::Spare { file } => {
            outside(&file)?;
            let pair = pair()?;
            write_new(&file, secret(&pair)?.as_bytes())?;
            Ok(pair.pk.to_base64())
        }
        Does::Prove { key } => {
            let key = Key::open(&key)?;
            let own = [key.public.as_str()];
            let zips = "https://example.org/";
            let source = Source {
                list: "",
                zips,
                keys: &own,
            };
            // SideStick's own reader says whether it's good.
            let text = format!(
                "what = \"sidestick\"\nformat = 1\nversion = \"0\"\nurl = \"{zips}a\"\nsize = 1\nsha256 = \"{}\"\nchanges = \"\"\n",
                sha256(b"a")
            );
            let file = sign(&text, &key, "a try")?;
            Update::open(&file, &source).map_err(|why| format!("this key is no good: {why:?}"))?;
            Ok(format!("good: {}", key.public))
        }
        Does::List {
            key,
            out,
            keep,
            new,
            practice,
            zips,
        } => {
            let key = Key::open(&key)?;
            let own = [key.public.as_str()];
            let source = match &practice {
                Some(zips) => Source {
                    list: "",
                    zips,
                    keys: &own,
                },
                None => PUBLISHED
                    .ok_or("SideStick has no address for the add-ons yet (before launch)")?,
            };
            let keep = match keep {
                Some(file) => {
                    Some(std::fs::read(&file).map_err(|e| format!("{}: {e}", file.display()))?)
                }
                None => None,
            };
            let new = match &new {
                Some(file) => announced(file)?,
                None => Vec::new(),
            };
            let text = list(&zips, keep.as_deref(), &new, &source, practice.is_some())?;
            let file = sign(&text, &key, "SideStick's add-ons")?;
            let read = verified(&file, &source, &zips)?;
            // The practice server also serves a wrong one, on purpose.
            if practice.is_none() {
                all_shown(&file, &source, &new)?;
            }
            std::fs::write(&out, &file).map_err(|e| format!("{}: {e}", out.display()))?;
            Ok(format!("{}: {}", out.display(), said(&read)))
        }
        Does::Address => Ok(PUBLISHED
            .ok_or("SideStick has no address for the add-ons yet (before launch)")?
            .list
            .to_string()),
        Does::ZipAddresses { zips } => {
            let source =
                PUBLISHED.ok_or("SideStick has no address for the add-ons yet (before launch)")?;
            let each: Result<Vec<String>, String> = (zips.iter())
                .map(|path| {
                    let (header, _) = look(path, &read(path)?)?;
                    zip_address(path, &header, &source, false)
                })
                .collect();
            Ok(each?.join("\n"))
        }
        Does::Check { list, zips } => {
            let source =
                PUBLISHED.ok_or("SideStick has no address for the add-ons yet (before launch)")?;
            verified(&read(&list)?, &source, &zips).map(|l| format!("good: {}", said(&l)))
        }
        Does::App {
            key,
            out,
            practice,
            zip,
        } => {
            let key = Key::open(&key)?;
            let own = [key.public.as_str()];
            let source = match &practice {
                Some(zips) => Source {
                    list: "",
                    zips,
                    keys: &own,
                },
                None => app_update::PUBLISHED.ok_or(NO_APP)?,
            };
            let zip = Zip::read(&zip)?;
            let text = app(&zip, &source, practice.is_some())?;
            let file = sign(&text, &key, "SideStick")?;
            let update = app_verified(&file, &source, &zip)?;
            std::fs::write(&out, &file).map_err(|e| format!("{}: {e}", out.display()))?;
            Ok(format!("{}: SideStick {}", out.display(), update.version))
        }
        Does::AppAddress => Ok(app_update::PUBLISHED.ok_or(NO_APP)?.list.to_string()),
        Does::AppCheck { file, zip } => {
            let source = app_update::PUBLISHED.ok_or(NO_APP)?;
            app_verified(&read(&file)?, &source, &Zip::read(&zip)?)
                .map(|u| format!("good: SideStick {}", u.version))
        }
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))
}

fn sha256(bytes: &[u8]) -> String {
    (Sha256::digest(bytes).iter())
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// SideStick's release zip: its file's name, its bytes.
struct Zip {
    name: String,
    bytes: Vec<u8>,
}

impl Zip {
    fn read(path: &Path) -> Result<Self, String> {
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
        Ok(Self {
            name: name.ok_or_else(|| format!("{}: not a file", path.display()))?,
            bytes: read(path)?,
        })
    }

    /// Its change log, once the zip is one of ours by its look: the exe and the change log at its root.
    fn log(&self) -> Result<String, String> {
        let at = |why: String| format!("{}: {why}", self.name);
        let mut zip = (zip::ZipArchive::new(std::io::Cursor::new(&self.bytes)))
            .map_err(|e| at(e.to_string()))?;
        if zip.index_for_name(APP).is_none() {
            return Err(at(format!("no {APP}")));
        }
        let mut log = String::new();
        (zip.by_name("CHANGELOG.md").map_err(|e| at(e.to_string()))?)
            .read_to_string(&mut log)
            .map_err(|e| at(format!("CHANGELOG.md: {e}")))?;
        Ok(log)
    }
}

/// The text of SideStick's own file. Its version is the one its change log starts with, which the zip's name must say too: a
/// draft's or a tester build's zip is refused.
fn app(zip: &Zip, source: &Source, practice: bool) -> Result<String, String> {
    // As many versions as fit: someone who skipped a lot of them reads them all.
    let changes = versions_within(&zip.log()?, MAX_TEXTS);
    let version = (changes.lines().next())
        .and_then(|l| l.strip_prefix("## SideStick ")?.split_once(" (20"))
        .map(|(version, _)| version)
        .ok_or_else(|| format!("{}: its change log starts with no dated version", zip.name))?;
    if zip.name != format!("SideStick-{version}.zip") {
        return Err(format!(
            "{}: its change log starts with {version}",
            zip.name
        ));
    }
    let folder = release_folder(version, practice);
    let mut file = toml::Table::new();
    file.insert("what".into(), "sidestick".into());
    file.insert("format".into(), 1.into());
    file.insert("version".into(), version.into());
    let url = format!("{}{folder}{}", source.zips, zip.name);
    file.insert("url".into(), url.into());
    file.insert("size".into(), (zip.bytes.len() as i64).into());
    file.insert("sha256".into(), sha256(&zip.bytes).into());
    file.insert("changes".into(), changes.into());
    toml::to_string(&file).map_err(|e| e.to_string())
}

/// A GitHub release's file sits under its tag, the practice server's beside the list.
fn release_folder(version: &str, practice: bool) -> String {
    match practice {
        true => String::new(),
        false => format!("v{version}/"),
    }
}

/// Where an add-on's zip is published. Its name says the add-on and its version, as the add-on's release script writes it: a
/// draft's, or one renamed, is refused.
fn zip_address(
    path: &Path,
    header: &Header,
    source: &Source,
    practice: bool,
) -> Result<String, String> {
    let version = (header.version.as_deref()).ok_or("an add-on without a version")?;
    let ours = format!("sidestick-{}-{version}.zip", header.signature);
    if path.file_name().is_none_or(|n| n != ours.as_str()) {
        return Err(format!("{}: it should be {ours}", path.display()));
    }
    let folder = release_folder(version, practice);
    Ok(format!(
        "{}{folder}{ours}",
        source.zips_of(&header.signature)
    ))
}

/// SideStick's own file read back as SideStick reads it, its zip against it.
fn app_verified(file: &[u8], source: &Source, zip: &Zip) -> Result<Update, String> {
    let update = Update::open(file, source).map_err(|why| format!("the file: {why:?}"))?;
    (update.check_zip(&zip.bytes))
        .map_err(|why| format!("{} isn't the one it names: {why:?}", zip.name))?;
    Ok(update)
}

fn said(list: &List) -> String {
    let each: Vec<String> = (list.addons.iter())
        .map(|a| format!("{} {} (format {})", a.signature, a.version, a.format))
        .chain(list.fresh.iter().map(|f| format!("new: {}", f.name)))
        .collect();
    each.join(", ")
}

fn pair() -> Result<KeyPair, String> {
    KeyPair::generate_unencrypted_keypair(KeyAlgorithm::Ed25519).map_err(|e| e.to_string())
}

fn secret(pair: &KeyPair) -> Result<String, String> {
    Ok((pair.sk.to_box(None).map_err(|e| e.to_string())?).into_string())
}

/// Never over a key already there.
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    // On the disk when this returns: the spare's is a USB stick, pulled out right after.
    let write = |mut f: std::fs::File| f.write_all(bytes).and_then(|()| f.sync_all());
    (std::fs::File::create_new(path).and_then(write))
        .map_err(|e| format!("{}: {e}", path.display()))
}

/// A key never lands in a repo, nor in SideStick's own folder ("Back up everything" takes it whole).
fn outside(path: &Path) -> Result<(), String> {
    let path = std::path::absolute(path).map_err(|e| e.to_string())?;
    let bad = |p: &Path| {
        p.join(".git").exists()
            || p.file_name()
                .is_some_and(|n| n.eq_ignore_ascii_case("SideStick"))
    };
    match path.ancestors().any(bad) {
        true => Err("a key can't go in a repo or in SideStick's folder".to_string()),
        false => Ok(()),
    }
}

/// A key opened, in memory only. Its public half is worked out from the secret one: never a wrong pair.
struct Key {
    secret: SecretKey,
    public: String,
}

impl Key {
    /// `at`: the key's folder, or the spare's file.
    fn open(at: &Path) -> Result<Self, String> {
        let no = |e: std::io::Error| format!("no key in {}: {e}", at.display());
        let secret = match at.is_dir() {
            true => lock::open(&std::fs::read(at.join(LOCKED)).map_err(no)?)?,
            false => std::fs::read(at).map_err(no)?,
        };
        Self::read(&secret)
    }

    fn read(secret: &[u8]) -> Result<Self, String> {
        let secret = std::str::from_utf8(secret).map_err(|_| "the key doesn't read")?;
        let secret = (SecretKeyBox::from_string(secret)
            .and_then(SecretKeyBox::into_unencrypted_secret_key))
        .map_err(|e| e.to_string())?;
        let public = PublicKey::from_secret_key(&secret).map_err(|e| e.to_string())?;
        Ok(Self {
            public: public.to_base64(),
            secret,
        })
    }
}

/// `comment`: what the signature says it's for, signed too.
fn sign(text: &str, key: &Key, comment: &str) -> Result<Vec<u8>, String> {
    let lines = minisign::sign(None, &key.secret, text.as_bytes(), None, Some(comment))
        .map_err(|e| e.to_string())?;
    Ok(format!("{}\n\n{text}", lines.into_string().trim_end()).into_bytes())
}

/// An add-on's zip: its header and its change log, once its files are checked as SideStick does.
fn look(path: &Path, bytes: &[u8]) -> Result<(Header, String), String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let mut zip =
        (zip::ZipArchive::new(std::io::Cursor::new(bytes))).map_err(|e| at(e.to_string()))?;
    let mut entries = Vec::new();
    for i in 0..zip.len() {
        let e = zip.by_index_data(i).map_err(|e| at(e.to_string()))?;
        entries.push(Entry {
            rel: e.enclosed_name(),
            size: e.size(),
            dir: e.is_dir(),
        });
    }
    let root = install::root_of(&entries).map_err(|why| at(format!("{why:?}")))?;
    let find = |name: &str| {
        (entries.iter()).position(|e| {
            let rel = e.rel.as_deref().and_then(|p| p.strip_prefix(&root).ok());
            !e.dir && rel.is_some_and(|p| p.as_os_str().eq_ignore_ascii_case(name))
        })
    };
    let mut text = |name: &str| -> Result<String, String> {
        let i = find(name).ok_or_else(|| at(format!("no {name}")))?;
        let mut out = String::new();
        (zip.by_index(i).map_err(|e| at(e.to_string()))?)
            .read_to_string(&mut out)
            .map_err(|e| at(format!("{name}: {e}")))?;
        Ok(out)
    };
    let list = text(LIST_FILE)?;
    let log = text("CHANGELOG.md")?;
    let signature = (Header::read(&list).ok_or_else(|| at("not an add-on".into()))?).signature;
    let (header, plan) = install::judge(&list, |f| find(f).is_some(), &[&signature], &[]);
    match (header, plan) {
        (Some(header), Plan::Add) => Ok((header, log)),
        (_, plan) => Err(at(format!("{plan:?}"))),
    }
}

/// Our file's `[[new]]` entries, as written.
fn announced(path: &Path) -> Result<Vec<toml::Value>, String> {
    let at = |why: String| format!("{}: {why}", path.display());
    let text = std::fs::read_to_string(path).map_err(|e| at(e.to_string()))?;
    let file: toml::Table = toml::from_str(&text).map_err(|e| at(e.message().to_string()))?;
    match file.get("new") {
        None => Ok(Vec::new()),
        Some(new) => (new.as_array().cloned()).ok_or_else(|| at("new isn't a list".into())),
    }
}

/// Every new add-on shows, whole, on the SideSticks that don't know it: SideStick itself leaves a wrong one out in silence.
/// Its zip is in the list too, for the SideStick that runs it, so each is read as the ones before that: the oldest, which
/// knows none of the new ones, and the one that knows all the others, whose change logs take their room first.
fn all_shown(file: &[u8], source: &Source, new: &[toml::Value]) -> Result<(), String> {
    fn signature(entry: &toml::Value) -> Option<&str> {
        entry.get("signature").and_then(toml::Value::as_str)
    }
    let zips = signatures(file);
    let without = |out: &dyn Fn(&str) -> bool| {
        let known: Vec<&str> = (zips.iter().map(String::as_str))
            .filter(|s| !out(s))
            .collect();
        List::open(file, source, &known).map_err(|why| format!("the list: {why:?}"))
    };
    let oldest = without(&|s| new.iter().any(|e| signature(e) == Some(s)))?;
    for entry in new {
        let whole = |read: &List| {
            read.fresh.iter().any(|f| {
                let what = entry.get("what").and_then(toml::Value::as_table);
                signature(entry) == Some(&f.signature)
                    && entry.get("name").and_then(toml::Value::as_str) == Some(&f.name)
                    && what.is_some_and(|w| {
                        w.len() == f.what.len()
                            && w.iter()
                                .all(|(l, t)| t.as_str() == f.what.get(l).map(String::as_str))
                    })
            })
        };
        let latest = without(&|s| signature(entry) == Some(s))?;
        if !whole(&oldest) || !whole(&latest) {
            return Err(format!("a new add-on wouldn't show whole: {entry}"));
        }
    }
    Ok(())
}

/// The list's text: one entry per zip, then the ones kept from the list before.
fn list(
    zips: &[PathBuf],
    before: Option<&[u8]>,
    new: &[toml::Value],
    source: &Source,
    practice: bool,
) -> Result<String, String> {
    let mut addons: Vec<toml::Table> = Vec::new();
    for path in zips {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() as u64 > MAX_ZIP {
            return Err(format!("{}: too big", path.display()));
        }
        let (header, log) = look(path, &bytes)?;
        let url = zip_address(path, &header, source, practice)?;
        let version = header.version.ok_or("an add-on without a version")?;
        let changes = last_versions(&log, VERSIONS);
        if !changes
            .lines()
            .next()
            .is_some_and(|l| l.contains(&format!(" {version} (")))
        {
            return Err(format!(
                "{}: its change log doesn't start with {version}",
                path.display()
            ));
        }
        let mut one = toml::Table::new();
        one.insert("signature".into(), header.signature.into());
        one.insert("version".into(), version.into());
        one.insert(
            "format".into(),
            i64::from(header.format.unwrap_or(0)).into(),
        );
        if let Some(needs) = header.needs_sidestick {
            one.insert("needs_sidestick".into(), needs.into());
        }
        one.insert("url".into(), url.into());
        one.insert("size".into(), (bytes.len() as i64).into());
        one.insert("sha256".into(), sha256(&bytes).into());
        one.insert("changes".into(), changes.into());
        addons.push(one);
    }
    if let Some(before) = before {
        opened(before, source)?;
        let old = body(before).and_then(|t| toml::from_str::<toml::Table>(t).ok());
        let old = old.as_ref().and_then(|t| t.get("addon")?.as_array());
        let same = |a: &toml::Table, b: &toml::Table| {
            ["signature", "format"]
                .iter()
                .all(|k| a.get(*k) == b.get(*k))
        };
        for one in old.into_iter().flatten().filter_map(toml::Value::as_table) {
            if !addons.iter().any(|a| same(a, one)) {
                addons.push(one.clone());
            }
        }
    }
    let mut file = toml::Table::new();
    file.insert("what".into(), "addons".into());
    file.insert("format".into(), 1.into());
    file.insert("addon".into(), addons.into());
    if !new.is_empty() {
        file.insert("new".into(), new.to_vec().into());
    }
    toml::to_string(&file).map_err(|e| e.to_string())
}

fn body(file: &[u8]) -> Option<&str> {
    Some(std::str::from_utf8(file).ok()?.split_once("\n\n")?.1)
}

/// Every add-on the list has a zip for, so each is checked whatever this build knows.
fn signatures(file: &[u8]) -> Vec<String> {
    let list = body(file).and_then(|t| toml::from_str::<toml::Table>(t).ok());
    let addons = list.as_ref().and_then(|t| t.get("addon")?.as_array());
    (addons.into_iter().flatten())
        .filter_map(|a| Some(a.get("signature")?.as_str()?.to_string()))
        .collect()
}

/// The list read with every add-on it has a zip for known.
fn opened(file: &[u8], source: &Source) -> Result<List, String> {
    let all = signatures(file);
    let known: Vec<&str> = all.iter().map(String::as_str).collect();
    List::open(file, source, &known).map_err(|why| format!("the list: {why:?}"))
}

/// The list read back as SideStick reads it, each zip against it: what a user would be refused stops here.
fn verified(file: &[u8], source: &Source, zips: &[PathBuf]) -> Result<List, String> {
    let read = opened(file, source)?;
    for path in zips {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        let (header, _) = look(path, &bytes)?;
        let named = (read.addons.iter()).any(|a| {
            a.check_zip(&bytes).is_ok()
                && a.signature == header.signature
                && Some(&a.version) == header.version.as_ref()
                && Some(a.format) == header.format
        });
        if !named {
            return Err(format!("{} isn't the one the list names", path.display()));
        }
    }
    Ok(read)
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use sidestick_core::game::addon_list::{MAX_TEXTS, ZIPS};

    use super::*;

    fn zip(dir: &Path, version: &str, format: u32, log: &str) -> PathBuf {
        let path = dir.join(format!("sidestick-msfs-{version}.zip"));
        let mut zip = zip::ZipWriter::new(std::fs::File::create(&path).unwrap());
        let list = format!(
            "format = {format}\nsignature = \"msfs\"\nversion = \"{version}\"\ngame = \"Flight\"\nshort = \"MSFS\"\n\
             reads = \"2020\"\nexe = \"msfs.exe\"\nneeds_sidestick = \"tester build 14\"\n"
        );
        for (name, data) in [
            (LIST_FILE, list.as_str()),
            ("msfs.exe", version),
            ("CHANGELOG.md", log),
        ] {
            zip.start_file(name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        zip.finish().unwrap();
        path
    }

    #[test]
    fn a_list_is_made_signed_and_reads_back_and_the_one_before_is_kept() {
        let dir = std::env::temp_dir().join(format!("sidestick-sign-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let k = pair().unwrap();
        let public = k.pk.to_base64();
        let keys = [public.as_str()];
        let source = Source {
            list: "",
            zips: ZIPS,
            keys: &keys,
        };
        let secret = secret(&k).unwrap();
        let old = zip(
            &dir,
            "1.0",
            11,
            "# X\n\n## MSFS add-on 1.0 (2027-01-01)\n\n- \"One\".\n",
        );
        let first = list(std::slice::from_ref(&old), None, &[], &source, false).unwrap();
        let first = sign(&first, &Key::read(secret.as_bytes()).unwrap(), "a test").unwrap();
        let read = verified(&first, &source, std::slice::from_ref(&old)).unwrap();
        assert_eq!(
            read.addons[0].needs_sidestick.as_deref(),
            Some("tester build 14")
        );
        assert!(read.addons[0].changes.contains("- \"One\"."));
        // In its own repo's release, under its tag; the practice server has none.
        let there = "https://github.com/sidestick-gremlin/sidestick-msfs/releases/download/v1.0/sidestick-msfs-1.0.zip";
        assert_eq!(read.addons[0].url, there);
        let near = list(std::slice::from_ref(&old), None, &[], &source, true).unwrap();
        assert!(near.contains("/download/sidestick-msfs-1.0.zip"));
        // Named as another version, another add-on or a draft.
        for name in [
            "sidestick-msfs-1.1.zip",
            "sidestick-1.0.zip",
            "sidestick-msfs-1.0-draft.zip",
        ] {
            let wrong = dir.join(name);
            std::fs::copy(&old, &wrong).unwrap();
            assert!(list(&[wrong], None, &[], &source, false).is_err(), "{name}");
        }
        // The next one, of a newer format: the older stays for the SideStick that runs only it.
        let text = body(&first).unwrap().replace("format = 11", "format = 10");
        let first = sign(&text, &Key::read(secret.as_bytes()).unwrap(), "a test").unwrap();
        let new = zip(
            &dir,
            "1.1",
            11,
            "## MSFS add-on 1.1 (2027-02-01)\n\n- Two.\n",
        );
        let next = list(
            std::slice::from_ref(&new),
            Some(&first),
            &[],
            &source,
            false,
        )
        .unwrap();
        let next = sign(&next, &Key::read(secret.as_bytes()).unwrap(), "a test").unwrap();
        let read = verified(&next, &source, std::slice::from_ref(&new)).unwrap();
        assert_eq!(said(&read), "msfs 1.1 (format 11), msfs 1.0 (format 10)");
        assert!(verified(&first, &source, std::slice::from_ref(&new)).is_err());
        // A change log that forgot this version.
        let forgot = zip(
            &dir,
            "1.2",
            11,
            "## MSFS add-on 1.1 (2027-02-01)\n\n- Two.\n",
        );
        assert!(list(&[forgot], None, &[], &source, false).is_err());
        // New add-ons: ours show whole; one too long, or without English, is said here, not left out in silence.
        let file = dir.join("new.toml");
        let make = |text: &str| {
            std::fs::write(&file, text).unwrap();
            let entries = announced(&file)?;
            let text = list(std::slice::from_ref(&new), None, &entries, &source, false)?;
            let signed = sign(&text, &Key::read(secret.as_bytes()).unwrap(), "a test")?;
            all_shown(&signed, &source, &entries)?;
            verified(&signed, &source, std::slice::from_ref(&new))
        };
        let good = "[[new]]\nsignature = \"sc\"\nname = \"SC\"\nwhat.en = \"Your ship.\"\nwhat.fr = \"Le vôtre.\"\n";
        assert_eq!(said(&make(good).unwrap()), "msfs 1.1 (format 11), new: SC");
        assert!(make("").unwrap().fresh.is_empty());
        assert!(make(&good.replace("\"SC\"", &format!("\"{}\"", "a".repeat(41)))).is_err());
        assert!(make(&good.replace("what.en", "what.de")).is_err());
        assert!(
            make(&(good.to_string() + good)).is_ok(),
            "the same twice shows once"
        );
        // Its zip in the list too: that's how it comes out, new only for the SideSticks before the one that runs it.
        let both = good.replace("\"sc\"", "\"msfs\"");
        assert_eq!(said(&make(&both).unwrap()), "msfs 1.1 (format 11)");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// SideStick's own zip, as the release script names it.
    fn app_zip(name: &str, files: &[(&str, &str)]) -> Zip {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
        for (name, data) in files {
            zip.start_file(*name, zip::write::SimpleFileOptions::default())
                .unwrap();
            zip.write_all(data.as_bytes()).unwrap();
        }
        Zip {
            name: name.to_string(),
            bytes: zip.finish().unwrap().into_inner(),
        }
    }

    #[test]
    fn sidesticks_own_file_is_made_signed_and_reads_back() {
        let k = pair().unwrap();
        let public = k.pk.to_base64();
        let keys = [public.as_str()];
        let source = Source {
            list: "",
            zips: "https://example.org/releases/download/",
            keys: &keys,
        };
        let log = "# What's new\n\n## SideStick 0.9.2 (2027-01-20)\n\n- \"Two\".\n\n## SideStick 0.9.1 (2027-01-10)\n\n- One.\n";
        let files = [(APP, "exe"), ("CHANGELOG.md", log)];
        let good = app_zip("SideStick-0.9.2.zip", &files);
        let text = app(&good, &source, false).unwrap();
        let file = sign(
            &text,
            &Key::read(secret(&k).unwrap().as_bytes()).unwrap(),
            "SideStick",
        )
        .unwrap();
        let update = app_verified(&file, &source, &good).unwrap();
        assert_eq!(update.version, "0.9.2");
        assert!(update.url.ends_with("/download/v0.9.2/SideStick-0.9.2.zip"));
        assert!(update.whats_new("0.9.1", false).0.contains("- \"Two\"."));
        // The practice server has no release folder.
        let near = app(&good, &source, true).unwrap();
        assert!(near.contains("/download/SideStick-0.9.2.zip"));
        // Another zip than the one it names.
        let other = app_zip("SideStick-0.9.2.zip", &[(APP, "another"), files[1]]);
        assert!(app_verified(&file, &source, &other).is_err());
        // The signed file never passes for the add-ons' list.
        assert!(List::open(&file, &source, &[]).is_err());

        let undated = log.replace("(2027-01-20)", "(not released yet)");
        for (name, files) in [
            ("SideStick-0.9.2-draft.zip", &files[..]),
            ("SideStick-0.9.1.zip", &files),
            ("SideStick-0.9.2.zip", &files[1..]),
            ("SideStick-0.9.2.zip", &files[..1]),
            (
                "SideStick-0.9.2.zip",
                &[files[0], ("CHANGELOG.md", &undated)],
            ),
        ] {
            assert!(
                app(&app_zip(name, files), &source, false).is_err(),
                "{name}"
            );
        }
    }

    /// The change logs of the add-ons a SideStick knows come first: what they leave must hold the new one.
    #[test]
    fn a_new_add_on_the_change_logs_leave_no_room_for_is_said() {
        let dir = std::env::temp_dir().join(format!("sidestick-sign-room-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let k = pair().unwrap();
        let public = k.pk.to_base64();
        let keys = [public.as_str()];
        let source = Source {
            list: "",
            zips: "https://example.org/a/",
            keys: &keys,
        };
        let entries = "[[new]]\nsignature = \"sc\"\nname = \"SC\"\nwhat.en = \"Your ship.\"\n";
        std::fs::write(dir.join("new.toml"), entries).unwrap();
        let entries = announced(&dir.join("new.toml")).unwrap();
        let shown = |log: usize| {
            let log = "a".repeat(log);
            let log = format!("## MSFS add-on 1.0 (2027-01-01)\n\n- {log}.\n");
            let zip = zip(&dir, "1.0", 11, &log);
            let text = list(std::slice::from_ref(&zip), None, &entries, &source, false).unwrap();
            let signed = sign(
                &text,
                &Key::read(secret(&k).unwrap().as_bytes()).unwrap(),
                "a test",
            )
            .unwrap();
            verified(&signed, &source, std::slice::from_ref(&zip)).unwrap();
            all_shown(&signed, &source, &entries)
        };
        assert_eq!(shown(MAX_TEXTS - 200), Ok(()));
        assert!(shown(MAX_TEXTS - 60).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_key_stays_out_of_a_repo_and_of_sidesticks_folder() {
        assert!(outside(Path::new("key")).is_err(), "this repo");
        assert!(outside(&std::env::temp_dir().join("sidestick").join("key")).is_err());
        assert!(outside(&std::env::temp_dir().join("key")).is_ok());
    }

    /// The day the first key is lost: the spare's file signs in its place, and each is told from the other.
    #[cfg(windows)]
    #[test]
    fn the_key_and_the_spare_both_sign() {
        let dir = std::env::temp_dir().join(format!("sign-spare-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (folder, file) = (dir.join("key"), dir.join("spare.key"));
        let first = run(Does::Key {
            folder: folder.clone(),
        })
        .unwrap();
        let spare = run(Does::Spare { file: file.clone() }).unwrap();
        assert_ne!(first, spare);
        for (at, public) in [(&folder, &first), (&file, &spare)] {
            let said = run(Does::Prove { key: at.clone() }).unwrap();
            assert_eq!(said, format!("good: {public}"));
        }
        // Never made over one that's there, nor taken from a file that's no key.
        assert!(run(Does::Spare { file: file.clone() }).is_err());
        assert!(
            run(Does::Key {
                folder: folder.clone()
            })
            .is_err()
        );
        std::fs::write(&file, "nothing").unwrap();
        assert!(run(Does::Prove { key: file }).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_locked_key_opens_here_and_isnt_in_clear() {
        let locked = lock::lock(b"a secret").unwrap();
        assert!(!locked.windows(8).any(|w| w == b"a secret"));
        assert_eq!(lock::open(&locked).unwrap(), b"a secret");
        assert!(lock::open(b"nothing").is_err());
    }
}
