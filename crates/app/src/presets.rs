//! The presets of this PC, one file each (DESIGN.md "Axis presets"; LED and macro presets in their own folders), and
//! the commands around them: list where each is used, copy one into a profile, make one from an axis. What's done
//! with a preset's file is written once for every kind ([`KindFiles`]), as the core's shared logic
//! ([`sidestick_core::preset_store`]): find it by its ID, write a new one, rewrite one, archive a deleted one.

use std::path::{Path, PathBuf};

use sidestick_core::config::{
    parse_led_preset, parse_macro_preset, parse_preset, parse_saturation_preset, parse_signal,
    write_led_preset, write_macro_preset, write_preset, write_profile, write_saturation_preset,
    write_signal,
};
use sidestick_core::led_preset::LedPreset;
use sidestick_core::macro_preset::MacroPreset;
use sidestick_core::preset::{self, Preset, Presets};
use sidestick_core::preset_store::{self, IdFix, PresetId, PresetKind, Store};
use sidestick_core::profile::{ActionKind, LedLine, Profile};
use sidestick_core::saturation::SaturationPreset;
use sidestick_core::signal::{AppSignal, Signals};

use crate::profiles::{self, Loaded};

pub fn presets_dir() -> PathBuf {
    profiles::profiles_dir().join("presets")
}

/// The curve presets' folder: `presets\curves\`, its deleted ones in `deleted\` (a folder per kind, as
/// LEDs, macros and signals; the curves sat in `presets\` itself before, moved once by [`load`]).
pub fn curves_dir() -> PathBuf {
    presets_dir().join(Preset::FOLDER)
}

/// The LED presets' folder (DESIGN.md "The LED canvas", point 16): `presets\leds\`, its deleted ones in `deleted\`.
pub fn leds_dir() -> PathBuf {
    presets_dir().join(LedPreset::FOLDER)
}

/// The macro presets' folder (DESIGN.md "The stack editor", point 9): `presets\macros\`, its deleted ones in
/// `deleted\`.
pub fn macros_dir() -> PathBuf {
    presets_dir().join(MacroPreset::FOLDER)
}

/// The saturation presets' folder (DESIGN.md "Saturation"): `presets\saturations\`, its deleted ones in `deleted\`.
pub fn saturations_dir() -> PathBuf {
    presets_dir().join(SaturationPreset::FOLDER)
}

/// What's a kind's own on disk: its folder and its file format. The rest is written once, below.
pub trait KindFiles: PresetKind + Sized {
    /// Its folder's name under `presets\` (its deleted ones in `deleted\` under it): its kind, fixed for life.
    const FOLDER: &'static str = Self::KIND;
    /// Its folder.
    fn dir() -> PathBuf {
        presets_dir().join(Self::FOLDER)
    }
    fn parse(text: &str) -> Result<Self, String>;
    fn write(&self) -> String;
    fn store(presets: &Presets) -> &Store<Self>;
    /// Its delete on one profile: every link becomes a marked copy ([`preset_store::delete`]). Returns how many.
    fn delete_links(profile: &mut Profile, preset: &Self) -> usize {
        preset_store::delete(profile, preset)
    }
}

impl KindFiles for Preset {
    fn parse(text: &str) -> Result<Self, String> {
        parse_preset(text).map_err(|e| e.to_string())
    }
    fn write(&self) -> String {
        write_preset(self)
    }
    fn store(presets: &Presets) -> &Store<Self> {
        &presets.curves
    }
    /// Its shared conditions too belong to no preset any more.
    fn delete_links(profile: &mut Profile, preset: &Self) -> usize {
        preset::delete(profile, preset)
    }
}

impl KindFiles for LedPreset {
    fn parse(text: &str) -> Result<Self, String> {
        parse_led_preset(text).map_err(|e| e.to_string())
    }
    fn write(&self) -> String {
        write_led_preset(self)
    }
    fn store(presets: &Presets) -> &Store<Self> {
        &presets.leds
    }
}

impl KindFiles for MacroPreset {
    fn parse(text: &str) -> Result<Self, String> {
        parse_macro_preset(text).map_err(|e| e.to_string())
    }
    fn write(&self) -> String {
        write_macro_preset(self)
    }
    fn store(presets: &Presets) -> &Store<Self> {
        &presets.macros
    }
}

impl KindFiles for SaturationPreset {
    fn parse(text: &str) -> Result<Self, String> {
        parse_saturation_preset(text).map_err(|e| e.to_string())
    }
    fn write(&self) -> String {
        write_saturation_preset(self)
    }
    fn store(presets: &Presets) -> &Store<Self> {
        &presets.saturations
    }
}

/// Every preset of this PC, and the deleted ones in each kind's `deleted\` (a link to one still loads). A file that
/// can't be read is left out and reported. **No file refused for its ID or its name** (DESIGN.md "Presets by ID"):
/// one with no ID gets one, a second with another's ID a new one, a second with another's name is renamed ("Gear 2",
/// said); each is written back at once, so it's found by its ID from now on.
pub fn load() -> (Presets, Vec<String>) {
    let mut problems = Vec::new();
    move_old_curves(&mut problems);
    let presets = Presets {
        curves: load_kind(&mut problems),
        leds: load_kind(&mut problems),
        macros: load_kind(&mut problems),
        saturations: load_kind(&mut problems),
    };
    (presets, problems)
}

/// The curve presets from before their own folder: every file in `presets\` itself (the presets, their numbered
/// backups) moves to `presets\curves\`, and `presets\deleted\`'s to `presets\curves\deleted\`. Moved, never deleted or
/// overwritten: a file already there stays where it was, said. Nothing to do once done (a restored old backup puts some
/// back: moved again).
fn move_old_curves(problems: &mut Vec<String>) {
    move_files(&presets_dir(), &curves_dir(), problems);
    let old = presets_dir().join("deleted");
    move_files(&old, &curves_dir().join("deleted"), problems);
    let _ = std::fs::remove_dir(&old); // only when empty
}

/// Every file (not a folder) of `from` moved to `to`; one already in `to` stays, said.
fn move_files(from: &Path, to: &Path, problems: &mut Vec<String>) {
    let Ok(entries) = std::fs::read_dir(from) else {
        return;
    };
    for file in entries
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file())
    {
        let Some(name) = file.file_name() else {
            continue;
        };
        let dest = to.join(name);
        let moved = if dest.exists() {
            Err("a file of that name is already there".to_string())
        } else {
            std::fs::create_dir_all(to)
                .and_then(|()| std::fs::rename(&file, &dest))
                .map_err(|e| e.to_string())
        };
        if let Err(e) = moved {
            problems.push(format!(
                "{}: not moved to {}: {e}",
                file.display(),
                to.display()
            ));
        }
    }
}

fn load_kind<K: KindFiles>(problems: &mut Vec<String>) -> Store<K> {
    let dir = K::dir();
    let files = read_dir_files(&dir, K::parse, problems);
    let archived = read_dir_files(&dir.join("deleted"), K::parse, problems);
    let (store, fixed) = Store::load(files, archived);
    for f in fixed {
        let file = dir.join(format!("{}.toml", f.stem));
        if let Err(e) = crate::safe_write::rewrite(&file, f.preset.write()) {
            problems.push(format!(
                "{}: can't write its new ID or name: {e}",
                file.display()
            ));
        }
        if let Some(was) = &f.renamed_from {
            problems.push(format!(
                "{}: another {} was already called \"{was}\": this one is \"{}\" now",
                file.display(),
                K::WHAT,
                f.preset.name()
            ));
        }
        if f.id == Some(IdFix::Duplicate) {
            problems.push(format!(
                "{}: another {} file had its ID (a copy?): it has an ID of its own now",
                file.display(),
                K::WHAT
            ));
        }
    }
    store
}

/// The files of one folder read with `parse`, with their file stems (none when it doesn't exist).
fn read_dir_files<T, E: std::fmt::Display>(
    dir: &Path,
    parse: impl Fn(&str) -> Result<T, E>,
    problems: &mut Vec<String>,
) -> Vec<(String, T)> {
    let mut found = Vec::new();
    for file in toml_files(dir) {
        match std::fs::read_to_string(&file)
            .map_err(|e| e.to_string())
            .and_then(|t| parse(&t).map_err(|e| e.to_string()))
        {
            Ok(p) => found.push((
                file.file_stem()
                    .map_or_else(String::new, |s| s.to_string_lossy().into_owned()),
                p,
            )),
            Err(e) => problems.push(format!("preset {}:\n{e}", file.display())),
        }
    }
    found
}

/// A folder's `.toml` files, sorted (none when it doesn't exist).
fn toml_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| {
                    p.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("toml"))
                })
                .collect()
        })
        .unwrap_or_default();
    files.sort();
    files
}

/// The file a preset of this kind lives in, found by its ID.
pub fn file_of<K: KindFiles>(id: PresetId) -> Option<PathBuf> {
    toml_files(&K::dir()).into_iter().find(|p| {
        std::fs::read_to_string(p)
            .ok()
            .and_then(|t| K::parse(&t).ok())
            .is_some_and(|preset| preset.id() == id)
    })
}

/// A new preset's file ("Save as preset", `preset make`): refused when a preset of its kind in `store` (this PC's,
/// as the caller holds it) already has that name (case aside) or its file exists. Takes the store rather than loading
/// one: [`load`] moves old files and writes fixes back, side effects a check shouldn't have.
pub fn write_new<K: KindFiles>(new: &K, store: &Store<K>) -> Result<PathBuf, String> {
    let name = new.name().trim();
    if name.is_empty() {
        return Err("a preset needs a name".into());
    }
    if !store.name_free(name, None) {
        return Err(format!("{} is already called \"{name}\"", a(K::WHAT)));
    }
    let dir = K::dir();
    let file = dir.join(format!("{}.toml", preset::file_stem(name)));
    if file.exists() {
        return Err(format!("{} already exists", file.display()));
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let text = new.write();
    K::parse(&text)?;
    crate::safe_write::write(&file, text)
        .map_err(|e| format!("can't write {}: {e}", file.display()))?;
    Ok(file)
}

/// A renamed preset's file takes its new name's file name (so the file and the name never drift apart): `gna.toml` →
/// `tutu.toml`; a file name already taken gets a number (`tutu-2.toml`), never overwritten; a file already named so
/// (only the case changed, or `tutu-2` for "tutu") stays. Safe: nothing finds a preset by its file name, only by the
/// `id` inside. Its numbered backups keep their old names. Returns where it is now.
///
/// A file named after the old name always follows, even when it reads as the new one numbered: "F-16" renamed "F"
/// moves `f-16.toml` to `f.toml` (plane names carry numbers).
pub fn follow_name(file: &Path, old: &str, name: &str) -> Result<PathBuf, String> {
    let dir = file.parent().ok_or("not a file")?;
    let stem = preset::file_stem(name);
    let current = file
        .file_stem()
        .map_or_else(String::new, |s| s.to_string_lossy().to_lowercase());
    let numbered = current != preset::file_stem(old)
        && (current.strip_prefix(&stem))
            .and_then(|rest| rest.strip_prefix('-'))
            .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if current == stem || numbered {
        return Ok(file.to_path_buf());
    }
    let mut to = dir.join(format!("{stem}.toml"));
    let mut n = 2;
    while to.exists() {
        to = dir.join(format!("{stem}-{n}.toml"));
        n += 1;
    }
    std::fs::rename(file, &to).map_err(|e| format!("can't rename it {}: {e}", to.display()))?;
    Ok(to)
}

/// "a preset", "an LED preset", "a macro preset" (the CLI's words, in English).
pub fn a(what: &str) -> String {
    let article = if what.starts_with("LED") { "an" } else { "a" };
    format!("{article} {what}")
}

/// A deleted preset's file, moved to its kind's `deleted\` (archived, not destroyed: a link to it still loads from
/// there; a name already there gets a number).
pub fn archive<K: KindFiles>(file: &Path) -> Result<(), String> {
    let dir = K::dir().join("deleted");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let name = file.file_name().ok_or("not a file")?;
    let mut to = dir.join(name);
    let mut n = 2;
    while to.exists() {
        let stem = file
            .file_stem()
            .map_or_else(Default::default, |s| s.to_string_lossy());
        to = dir.join(format!("{stem}-{n}.toml"));
        n += 1;
    }
    std::fs::rename(file, &to).map_err(|e| format!("can't move {}: {e}", file.display()))
}

/// `presets`: each preset, and where it's used.
pub fn list() -> Result<(), String> {
    let (presets, problems) = load();
    for p in &problems {
        eprintln!("{p}");
    }
    // A profile linking a preset that isn't there doesn't load: its error names the preset and where.
    let (all, not_loaded) = profiles::load_folder(&profiles::profiles_dir());
    for p in &not_loaded.profiles {
        eprintln!("{p}\n");
    }
    let used = preset_store::uses(all.iter().map(|l| &l.profile), &presets.curves);
    if presets.curves.iter().next().is_none() {
        println!("No presets in {}.", curves_dir().display());
    }
    for p in presets.curves.iter() {
        let places = used.get(&p.id).map_or(&[][..], Vec::as_slice);
        println!("\"{}\": {}", p.name, used_by(places));
        for &(profile, stack, action) in places {
            println!(
                "    {}: stack {}, action {}",
                all[profile].profile.name,
                stack + 1,
                action + 1
            );
        }
    }
    Ok(())
}

/// "used by 4 axes in 2 profiles", "not used".
pub fn used_by(places: &[preset::Place]) -> String {
    if places.is_empty() {
        return "not used".into();
    }
    let mut profiles: Vec<usize> = places.iter().map(|p| p.0).collect();
    profiles.dedup();
    let axes = if places.len() == 1 { "axis" } else { "axes" };
    let names = if profiles.len() == 1 {
        "profile"
    } else {
        "profiles"
    };
    format!(
        "used by {} {axes} in {} {names}",
        places.len(),
        profiles.len()
    )
}

/// `preset copy`: the profile gets its own copy of the preset instead of the link; the preset is untouched.
pub fn copy(name: &str, profile: &str) -> Result<(), String> {
    let mut loaded = profiles::find(profile)?;
    let (presets, _) = load();
    let count = (presets.curves.by_name(name))
        .map_or(0, |p| preset_store::detach_all(&mut loaded.profile, p));
    if count == 0 {
        return Err(format!(
            "\"{}\" doesn't use the preset \"{name}\"",
            loaded.profile.name
        ));
    }
    save(&loaded)?;
    println!(
        "\"{}\": {count} axis {} now {} own copy of \"{name}\" (edit it there; the preset is unchanged).",
        loaded.profile.name,
        if count == 1 { "action" } else { "actions" },
        if count == 1 { "has its" } else { "have their" },
    );
    Ok(())
}

/// `preset make`: a new preset from the setup of one axis action (stack and action numbered from 1), linked
/// back into every axis with exactly that setup in that profile; the same ones in other profiles are listed,
/// and linked too with `link_all`.
pub fn make(
    name: &str,
    profile: &str,
    stack: usize,
    action: usize,
    link_all: bool,
) -> Result<(), String> {
    let (presets, _) = load();
    if presets.curves.by_name(name).is_some() {
        return Err(format!(
            "a preset is already called \"{name}\" (`sidestick presets` lists them)"
        ));
    }
    let mut loaded = profiles::find(profile)?;
    let source = loaded
        .profile
        .stacks
        .get(stack.wrapping_sub(1))
        .and_then(|s| s.actions.get(action.wrapping_sub(1)))
        .ok_or_else(|| {
            format!(
                "\"{}\" has no stack {stack}, action {action}",
                loaded.profile.name
            )
        })?;
    let ActionKind::Axis { setup, .. } = &source.kind else {
        return Err(format!(
            "stack {stack}, action {action} isn't an axis action"
        ));
    };
    if let Some(other) = &source.preset {
        return Err(format!(
            "stack {stack}, action {action} already uses the preset \"{}\"",
            other.name
        ));
    }
    let setup = setup.clone();
    let new = Preset::new(name.trim(), setup);
    let file = write_new(&new, &presets.curves)?;
    println!("Preset \"{name}\" written: {}", file.display());

    let linked = preset::link_same(&mut loaded.profile, &new);
    save(&loaded)?;
    println!(
        "\"{}\": {linked} axis action(s) linked to it.",
        loaded.profile.name
    );

    // The retrofit: the same setup elsewhere.
    let (others, _) = profiles::load_folder(&profiles::profiles_dir());
    for mut other in others
        .into_iter()
        .filter(|o| !same_file(&o.file, &loaded.file))
    {
        let found = preset::same_setup(&other.profile, &new);
        if found.is_empty() {
            continue;
        }
        let places: Vec<String> = found
            .iter()
            .map(|(s, a)| format!("stack {}, action {}", s + 1, a + 1))
            .collect();
        if link_all {
            preset::link_same(&mut other.profile, &new);
            save(&other)?;
            println!(
                "\"{}\": linked too ({}).",
                other.profile.name,
                places.join("; ")
            );
        } else {
            println!(
                "\"{}\" has the same setup ({}): add --link-all to link it too.",
                other.profile.name,
                places.join("; ")
            );
        }
    }
    Ok(())
}

/// For `check`: mounts the presets this profile uses (an error lists the missing ones), and returns one line
/// per preset with where else it's used: editing a preset changes all of them.
pub fn check(profile: &mut Profile, file: &Path) -> Result<Option<String>, String> {
    let (presets, problems) = load();
    for p in &problems {
        eprintln!("{p}");
    }
    // A preset missing: the profile still loads, that axis straight.
    for missing in preset::mount(profile, &presets) {
        println!("Warning: {missing}: that axis runs straight until it's back");
    }
    for missing in sidestick_core::led_preset::mount(profile, &presets) {
        println!("Warning: {missing}: those LEDs stay dark until it's back");
    }
    for missing in sidestick_core::macro_preset::mount(profile, &presets) {
        println!("Warning: {missing}");
    }
    for missing in sidestick_core::saturation::mount(profile, &presets) {
        println!("Warning: {missing}: that axis is as its curve is until it's back");
    }
    let mine = preset_store::uses([&*profile], &presets.curves);
    if mine.is_empty() {
        return Ok(None);
    }
    let (all, _) = profiles::load_folder(&profiles::profiles_dir());
    let others: Vec<&Loaded> = all.iter().filter(|l| !same_file(&l.file, file)).collect();
    let elsewhere = preset_store::uses(others.iter().map(|l| &l.profile), &presets.curves);
    let parts: Vec<String> = mine
        .iter()
        .map(|(id, places)| {
            let shown = presets.curves.get(*id).map_or("", |p| p.name.as_str());
            let here = format!("{} here", places.len());
            match elsewhere.get(id) {
                Some(there) => format!("\"{shown}\" ({here}, {} elsewhere)", used_by(there)),
                None => format!("\"{shown}\" ({here}, nowhere else)"),
            }
        })
        .collect();
    Ok(Some(format!(
        "Presets: {} (editing a preset changes every axis using it; `preset copy` to change it for one profile)",
        parts.join("; ")
    )))
}

fn save(loaded: &Loaded) -> Result<(), String> {
    crate::safe_write::rewrite(&loaded.file, write_profile(&loaded.profile))
        .map_err(|e| format!("can't write {}: {e}", loaded.file.display()))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}

/// The keys an action links a preset with: a curve's, an LED preset's, a macro preset's, a saturation preset's.
const LINK_KEYS: [&str; 4] = ["preset", "led_preset", "macro_preset", "saturation_preset"];

/// The presets a profile's or a parked file's text links to (`preset = { id = "…", name = "…" }` or, in older files,
/// `preset = "…"`, anywhere in it; `led_preset` and `macro_preset` alike): each by its ID, or by its name in lower
/// case for a link by name only.
pub fn linked_in(text: &str) -> std::collections::BTreeSet<String> {
    use std::collections::BTreeSet;
    fn key_of(v: &toml_edit::Value) -> Option<String> {
        match v {
            toml_edit::Value::String(s) => Some(s.value().to_lowercase()),
            toml_edit::Value::InlineTable(t) => {
                (t.get("id").and_then(toml_edit::Value::as_str)).map(str::to_lowercase)
            }
            _ => None,
        }
    }
    fn value(v: &toml_edit::Value, found: &mut BTreeSet<String>) {
        match v {
            toml_edit::Value::InlineTable(t) => {
                for (k, v) in t.iter() {
                    match key_of(v) {
                        Some(key) if LINK_KEYS.contains(&k) => {
                            found.insert(key);
                        }
                        _ => value(v, found),
                    }
                }
            }
            toml_edit::Value::Array(a) => a.iter().for_each(|v| value(v, found)),
            _ => {}
        }
    }
    fn table(t: &toml_edit::Table, found: &mut BTreeSet<String>) {
        for (k, i) in t.iter() {
            match i.as_value().and_then(key_of) {
                Some(key) if LINK_KEYS.contains(&k) => {
                    found.insert(key);
                }
                _ => item(i, found),
            }
        }
    }
    fn item(i: &toml_edit::Item, found: &mut BTreeSet<String>) {
        match i {
            toml_edit::Item::Table(t) => table(t, found),
            toml_edit::Item::ArrayOfTables(a) => a.iter().for_each(|t| table(t, found)),
            toml_edit::Item::Value(v) => value(v, found),
            toml_edit::Item::None => {}
        }
    }
    let mut found = BTreeSet::new();
    if let Ok(doc) = text.parse::<toml_edit::DocumentMut>() {
        item(doc.as_item(), &mut found);
    }
    found
}

/// The files of the presets of this kind among [`linked_in`]'s IDs and names, in `dir` (that kind's folder), sorted.
/// A file that can't be read is left out.
pub fn files_of<K: KindFiles>(
    dir: &Path,
    keys: &std::collections::BTreeSet<String>,
) -> Vec<PathBuf> {
    toml_files(dir)
        .into_iter()
        .filter(|p| {
            std::fs::read_to_string(p)
                .ok()
                .and_then(|t| K::parse(&t).ok())
                .is_some_and(|preset| {
                    keys.contains(&preset.id().to_string())
                        || keys.contains(&preset.name().to_lowercase())
                })
        })
        .collect()
}

/// The preset files of every kind among these keys, under `presets` (a `presets\` folder), each with the folder it
/// sits in under `presets\` (its kind's, or that kind's `deleted\`): a profile's "Archive"
/// ([`crate::backup::backup_profile`]). A deleted preset the profile still links is packed too, in its `deleted\`,
/// where a link still finds it once restored on another PC. A new kind goes here once and is covered.
pub fn linked_files(
    presets: &Path,
    keys: &std::collections::BTreeSet<String>,
) -> Vec<(PathBuf, PathBuf)> {
    fn kind<K: KindFiles>(
        presets: &Path,
        keys: &std::collections::BTreeSet<String>,
        out: &mut Vec<(PathBuf, PathBuf)>,
    ) {
        for folder in [
            PathBuf::from(K::FOLDER),
            Path::new(K::FOLDER).join("deleted"),
        ] {
            let found = files_of::<K>(&presets.join(&folder), keys);
            out.extend(found.into_iter().map(|f| (f, folder.clone())));
        }
    }
    let mut out = Vec::new();
    kind::<Preset>(presets, keys, &mut out);
    kind::<LedPreset>(presets, keys, &mut out);
    kind::<MacroPreset>(presets, keys, &mut out);
    kind::<SaturationPreset>(presets, keys, &mut out);
    out
}

/// The app signals' folder (DESIGN.md "The LED canvas", point 17): `presets\signals\`, one file per signal the user
/// edited (no file: the app's default; the install stays the .exe alone).
pub fn signals_dir() -> PathBuf {
    presets_dir().join("signals")
}

fn signal_file(signal: AppSignal) -> PathBuf {
    signals_dir().join(format!("{}.toml", signal.key()))
}

/// Every app signal's lines: its file's where there's one, else the default. A file that can't be read is left out
/// (its default plays) and reported.
pub fn load_signals() -> (Signals, Vec<String>) {
    let mut problems = Vec::new();
    let mut signals = Signals::default();
    for (stem, (signal, lines)) in read_dir_files(&signals_dir(), parse_signal, &mut problems) {
        if stem != signal.key() {
            problems.push(format!(
                "{}: the file of \"{}\" is called {stem}.toml (left out: {}.toml)",
                signals_dir().display(),
                signal.key(),
                signal.key()
            ));
            continue;
        }
        signals.set(signal, Some(lines));
    }
    (signals, problems)
}

/// A signal edited (its file written) or back to its default (None: its file dropped, "Reset to default").
pub fn save_signal(signal: AppSignal, lines: Option<&[LedLine]>) -> Result<(), String> {
    let file = signal_file(signal);
    match lines {
        Some(lines) => {
            std::fs::create_dir_all(signals_dir()).map_err(|e| e.to_string())?;
            crate::safe_write::write(&file, write_signal(signal, lines))
                .map_err(|e| format!("can't write {}: {e}", file.display()))
        }
        None => match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                Err(format!("can't remove {}: {e}", file.display()))
            }
            _ => Ok(()),
        },
    }
}

#[cfg(test)]
mod linked_tests {
    use super::*;

    #[test]
    fn old_curve_files_move_into_their_folder_and_never_overwrite() {
        let dir = std::env::temp_dir().join(format!("sidestick-move-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let to = dir.join("curves");
        std::fs::create_dir_all(dir.join("leds")).unwrap();
        std::fs::create_dir_all(&to).unwrap();
        for f in ["soft.toml", "soft.toml.bak", "hard.toml"] {
            std::fs::write(dir.join(f), "old").unwrap();
        }
        std::fs::write(to.join("hard.toml"), "already there").unwrap();
        let mut problems = Vec::new();
        move_files(&dir, &to, &mut problems);
        assert_eq!(
            std::fs::read_to_string(to.join("soft.toml")).unwrap(),
            "old"
        );
        assert!(to.join("soft.toml.bak").exists(), "its backups too");
        assert!(!dir.join("soft.toml").exists());
        assert_eq!(
            std::fs::read_to_string(to.join("hard.toml")).unwrap(),
            "already there",
            "never overwritten"
        );
        assert!(dir.join("hard.toml").exists(), "left where it was, said");
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert!(dir.join("leds").is_dir(), "folders stay");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_renamed_presets_file_follows_its_name_and_never_overwrites() {
        let dir = std::env::temp_dir().join(format!("sidestick-follow-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let touch = |n: &str| {
            std::fs::write(dir.join(n), n).unwrap();
            dir.join(n)
        };
        let gna = touch("gna.toml");
        let tutu = follow_name(&gna, "gna", "Tutu").unwrap();
        assert_eq!(tutu, dir.join("tutu.toml"));
        assert!(!gna.exists());
        assert_eq!(
            std::fs::read_to_string(&tutu).unwrap(),
            "gna.toml",
            "moved, not rewritten"
        );
        // Only the case changed: it stays.
        assert_eq!(follow_name(&tutu, "Tutu", "TUTU").unwrap(), tutu);
        // Taken by another file: a number, the other file untouched.
        let other = touch("zobi.toml");
        assert_eq!(
            follow_name(&other, "zobi", "tutu").unwrap(),
            dir.join("tutu-2.toml")
        );
        assert_eq!(std::fs::read_to_string(&tutu).unwrap(), "gna.toml");
        // `tutu-2` is already "tutu"'s file name: it stays.
        assert_eq!(
            follow_name(&dir.join("tutu-2.toml"), "tutu", "Tutu").unwrap(),
            dir.join("tutu-2.toml")
        );
        // "F-16" renamed "F": `f-16.toml` is the old name's file, not "F" numbered: it follows.
        let f16 = touch("f-16.toml");
        assert_eq!(follow_name(&f16, "F-16", "F").unwrap(), dir.join("f.toml"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_profiles_archive_takes_every_kind_of_preset_it_links() {
        // Every kind, not only the curve presets.
        let dir = std::env::temp_dir().join(format!("sidestick-linked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |folder: &str, file: &str, text: String| {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            std::fs::write(dir.join(folder).join(file), text).unwrap();
        };
        let id = |n: u128| uuid::Uuid::from_u128(n);
        let curve = Preset {
            id: id(1),
            name: "Soft".into(),
            setup: Default::default(),
        };
        put("curves", "soft.toml", curve.write());
        let dev = "00000000-0000-0000-0000-000000000002";
        put(
            "leds",
            "gear.toml",
            format!(
                "format = 1\n[led_preset]\nid = \"{}\"\nname = \"Gear\"\n\
                 leds = [{{ targets = [{{ device = \"{dev}\", led = \"onboard:7\" }}], color = \"red\" }}]\n",
                id(2)
            ),
        );
        let mac = |n: u128, name: &str| {
            format!(
                "format = 1\n[macro_preset]\nid = \"{}\"\nname = \"{name}\"\n\
                 steps = [{{ key = \"A\" }}]\n",
                id(n)
            )
        };
        put("macros", "flares.toml", mac(3, "Flares"));
        put("macros", "other.toml", mac(4, "Other"));
        let strong = SaturationPreset {
            id: id(7),
            name: "Strong".into(),
            max: 40,
        };
        put("saturations", "strong.toml", strong.write());
        // Deleted, still linked: packed in its `deleted\`; one not linked stays out.
        put("macros/deleted", "chaff-1.toml", mac(5, "Chaff"));
        put("macros/deleted", "old-1.toml", mac(6, "Old"));
        for (folder, file) in [("leds", "gear.toml"), ("macros", "flares.toml")] {
            let text = std::fs::read_to_string(dir.join(folder).join(file)).unwrap();
            let read = match folder {
                "leds" => LedPreset::parse(&text).map(|_| ()),
                _ => MacroPreset::parse(&text).map(|_| ()),
            };
            read.unwrap_or_else(|e| panic!("{file}: {e}\n{text}"));
        }
        // A profile linking every kind, each with its own key.
        let profile = format!(
            "[[stack]]\n[[stack.action]]\npreset = \"Soft\"\n\
             [[stack]]\n[[stack.action]]\nled_preset = {{ id = \"{}\", name = \"Gear\" }}\n\
             [[stack]]\n[[stack.action]]\nmacro_preset = {{ id = \"{}\", name = \"Flares\" }}\n\
             [[stack]]\n[[stack.action]]\nmacro_preset = {{ id = \"{}\", name = \"Chaff\" }}\n\
             [[stack]]\n[[stack.action]]\nsaturation_preset = {{ id = \"{}\", name = \"Strong\" }}\n",
            id(2),
            id(3),
            id(5),
            id(7)
        );
        let keys = linked_in(&profile);
        let found: Vec<_> = linked_files(&dir, &keys)
            .into_iter()
            .map(|(f, folder)| {
                (
                    folder.to_string_lossy().replace('\\', "/"),
                    f.file_name().unwrap().to_string_lossy().into_owned(),
                )
            })
            .collect();
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            found,
            [
                pair("curves", "soft.toml"),
                pair("leds", "gear.toml"),
                pair("macros", "flares.toml"),
                pair("macros/deleted", "chaff-1.toml"),
                pair("saturations", "strong.toml")
            ],
            "by ID or by name, each in its kind's folder, the unlinked one left out"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_presets_a_file_links_to() {
        let text = "[[stack]]\nfrom = { device = \"x\", axis = \"x\" }\n\
                    [[stack.action]]\nto = { vjoy = 1, axis = \"x\" }\npreset = \"Soft Pitch\"\n\
                    [[device]]\n[[device.stack]]\n[[device.stack.action]]\npreset = \"Rudder\"\n\
                    other = { preset = \"Inline\" }\n\
                    [[stack]]\n[[stack.action]]\n\
                    preset = { id = \"0000000A-0000-0000-0000-000000000001\", name = \"By ID\" }\n";
        let found: Vec<_> = linked_in(text).into_iter().collect();
        assert_eq!(
            found,
            [
                "0000000a-0000-0000-0000-000000000001",
                "inline",
                "rudder",
                "soft pitch"
            ],
            "by its ID (lower case, as a UUID is written), else by name"
        );
        assert!(linked_in("not toml [").is_empty());
    }
}
