//! Our own tool, never shipped: the signed list of add-ons SideStick downloads (`sidestick_core::game::addon_list`), made from
//! the add-ons' zips and signed with nothing to type. `tools/release.ps1` runs it.
//!
//! The secret key is locked by Windows to this user account (DPAPI): copied to another PC it opens nothing. It's opened in
//! memory only, never written in clear, printed or logged. Its folder is outside the repos and SideStick's own folder.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use minisign::{KeyAlgorithm, KeyPair, SecretKeyBox};
use sha2::{Digest, Sha256};
use sidestick_core::game::addon::Header;
use sidestick_core::game::addon_list::{List, MAX_ZIP, PUBLISHED, Source};
use sidestick_core::game::addon_rows::last_versions;
use sidestick_core::game::install::{self, Entry, LIST_FILE, Plan};

mod lock;

/// The key's two files, in its folder.
const LOCKED: &str = "key.locked";
const PUBLIC: &str = "key.pub";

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
    /// Makes and signs the list from the add-ons' zips, then reads it back as SideStick does.
    List {
        /// The key's folder.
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
    /// Checks a published list and its zips, downloaded, as SideStick does.
    Check { list: PathBuf, zips: Vec<PathBuf> },
}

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
        Does::List {
            key,
            out,
            keep,
            new,
            practice,
            zips,
        } => {
            let own = std::fs::read_to_string(key.join(PUBLIC))
                .map_err(|e| format!("no key in {}: {e}", key.display()))?;
            let own = [own.trim()];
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
            let text = list(&zips, keep.as_deref(), &new, &source)?;
            let locked = std::fs::read(key.join(LOCKED)).map_err(|e| format!("the key: {e}"))?;
            let file = sign(&text, &lock::open(&locked)?)?;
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
        Does::Check { list, zips } => {
            let source =
                PUBLISHED.ok_or("SideStick has no address for the add-ons yet (before launch)")?;
            let file = std::fs::read(&list).map_err(|e| format!("{}: {e}", list.display()))?;
            verified(&file, &source, &zips).map(|l| format!("good: {}", said(&l)))
        }
    }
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
    (std::fs::File::create_new(path).and_then(|mut f| f.write_all(bytes)))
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

fn sign(text: &str, secret: &[u8]) -> Result<Vec<u8>, String> {
    let secret = std::str::from_utf8(secret).map_err(|_| "the key doesn't read")?;
    let key = (SecretKeyBox::from_string(secret)
        .and_then(SecretKeyBox::into_unencrypted_secret_key))
    .map_err(|e| e.to_string())?;
    let lines = minisign::sign(
        None,
        &key,
        text.as_bytes(),
        None,
        Some("SideStick's add-ons"),
    )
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
) -> Result<String, String> {
    let mut addons: Vec<toml::Table> = Vec::new();
    for path in zips {
        let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if bytes.len() as u64 > MAX_ZIP {
            return Err(format!("{}: too big", path.display()));
        }
        let (header, log) = look(path, &bytes)?;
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
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy())
            .unwrap_or_default();
        let sum: String = Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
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
        one.insert("url".into(), format!("{}{name}", source.zips).into());
        one.insert("size".into(), (bytes.len() as i64).into());
        one.insert("sha256".into(), sum.into());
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

    use sidestick_core::game::addon_list::MAX_TEXTS;

    use super::*;

    fn zip(dir: &Path, version: &str, format: u32, log: &str) -> PathBuf {
        let path = dir.join(format!("a-{version}.zip"));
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
            zips: "https://example.org/a/",
            keys: &keys,
        };
        let secret = secret(&k).unwrap();
        let old = zip(
            &dir,
            "1.0",
            11,
            "# X\n\n## MSFS add-on 1.0 (2027-01-01)\n\n- \"One\".\n",
        );
        let first = list(std::slice::from_ref(&old), None, &[], &source).unwrap();
        let first = sign(&first, secret.as_bytes()).unwrap();
        let read = verified(&first, &source, std::slice::from_ref(&old)).unwrap();
        assert_eq!(
            read.addons[0].needs_sidestick.as_deref(),
            Some("tester build 14")
        );
        assert!(read.addons[0].changes.contains("- \"One\"."));
        // The next one, of a newer format: the older stays for the SideStick that runs only it.
        let text = body(&first).unwrap().replace("format = 11", "format = 10");
        let first = sign(&text, secret.as_bytes()).unwrap();
        let new = zip(
            &dir,
            "1.1",
            11,
            "## MSFS add-on 1.1 (2027-02-01)\n\n- Two.\n",
        );
        let next = list(std::slice::from_ref(&new), Some(&first), &[], &source).unwrap();
        let next = sign(&next, secret.as_bytes()).unwrap();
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
        assert!(list(&[forgot], None, &[], &source).is_err());
        // New add-ons: ours show whole; one too long, or without English, is said here, not left out in silence.
        let file = dir.join("new.toml");
        let make = |text: &str| {
            std::fs::write(&file, text).unwrap();
            let entries = announced(&file)?;
            let text = list(std::slice::from_ref(&new), None, &entries, &source)?;
            let signed = sign(&text, secret.as_bytes())?;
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
            let text = list(std::slice::from_ref(&zip), None, &entries, &source).unwrap();
            let signed = sign(&text, secret(&k).unwrap().as_bytes()).unwrap();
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

    #[cfg(windows)]
    #[test]
    fn a_locked_key_opens_here_and_isnt_in_clear() {
        let locked = lock::lock(b"a secret").unwrap();
        assert!(!locked.windows(8).any(|w| w == b"a secret"));
        assert_eq!(lock::open(&locked).unwrap(), b"a secret");
        assert!(lock::open(b"nothing").is_err());
    }
}
