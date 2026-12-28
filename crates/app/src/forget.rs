//! "Remove this device…" (EDGE_CASES H26; DESIGN.md "The card's cog"), Off only: a device forgotten for good, its
//! stacks in every profile (parked ones included), its calibration, name and color, its saved captures and its checkup
//! baseline and health. One safety copy first, in `deleted\<device> <date>\` (as LED presets), every file it changes
//! or deletes at its own place; a write that fails halfway puts every file back from it.
//!
//! The order: the profiles and their archives, then the bindings, then the baseline and health, the captures last. A
//! crash between two steps leaves a device out of its profiles, never stacks pointing at a device the bindings forgot.

use std::io;
use std::path::{Path, PathBuf};

use sidestick_core::config::{write_bindings, write_profile};
use sidestick_core::forget::{cut_archive, cut_bindings, cut_profile};
use sidestick_core::input::DeviceId;
use sidestick_doctor::checkup::{Baseline, BaselineKey};
use sidestick_doctor::health::UnitHealth;
use sidestick_gui::model::{ForgetLoss, ForgetView};

/// What the removal will do, worked out from the files as they are; the dialog shows its [`Plan::view`], and Delete
/// works it out again: numbers that changed meanwhile ask again.
pub struct Plan {
    view: ForgetView,
    /// The files rewritten, each with its new text, the bindings last.
    writes: Vec<(PathBuf, String)>,
    /// Its saved captures, deleted last.
    captures: Vec<PathBuf>,
    /// Where its baseline and health are kept.
    keys: Vec<BaselineKey>,
}

impl Plan {
    pub fn view(&self) -> &ForgetView {
        &self.view
    }
}

/// The plan for `device`, from the app folder `app` and its bindings file. `plugged`: it's plugged in now, said in the
/// dialog, its Delete grayed until it's unplugged (removed while plugged, it came straight back as a new card, as if
/// nothing happened).
pub fn plan(
    app: &Path,
    bindings_file: &Path,
    device: DeviceId,
    plugged: bool,
) -> Result<Plan, String> {
    let mut bindings = crate::bindings::load(bindings_file)?;
    let key = crate::checkup::key_of(&bindings, device);
    let gone = cut_bindings(&mut bindings, device).ok_or("this device isn't bound any more")?;
    let mut keys = vec![BaselineKey::Place(device)];
    keys.extend(key.filter(|k| *k != BaselineKey::Place(device)));

    let mut writes = Vec::new();
    let mut losses = Vec::new();
    let mut unread = Vec::new();
    let (mut parked, mut stays, mut broken) = (0, 0, 0);
    let dir = app.join("profiles");
    for file in files_in(&dir, "toml") {
        match crate::profiles::load(&file) {
            Ok(l) => {
                if let Some(cut) = cut_profile(&l.profile, device) {
                    stays += cut.stays;
                    broken += cut.broken;
                    losses.push(ForgetLoss {
                        profile: l.profile.name.clone(),
                        stacks: cut.stacks,
                    });
                    writes.push((file, write_profile(&cut.profile)));
                }
            }
            Err(_) => unread.push(file_name(&file)),
        }
    }
    for file in files_in(&dir, "parked") {
        match crate::profiles::load_archive(&file.with_extension("toml")) {
            Ok(mut archive) => {
                if let Some(n) = cut_archive(&mut archive, device) {
                    parked += n;
                    writes.push((file, sidestick_core::park::write_archive(&archive)));
                }
            }
            Err(_) => unread.push(file_name(&file)),
        }
    }
    writes.push((bindings_file.to_path_buf(), write_bindings(&bindings)));

    let id = device.0.to_string();
    let captures: Vec<PathBuf> = (files_in(&app.join("captures"), "csv").into_iter())
        .filter(|f| capture_of(f).is_some_and(|d| d == id))
        .collect();
    // The presets and app signals naming it stay (other devices' too): a missing device where they're used.
    let presets_dir = dir.join("presets");
    let presets = (std::fs::read_dir(&presets_dir).into_iter().flatten())
        .filter_map(|e| e.ok().map(|e| e.path()))
        .flat_map(|kind| files_in(&kind, "toml"))
        .filter(|f| std::fs::read_to_string(f).is_ok_and(|t| t.contains(&id)))
        .map(|f| {
            f.file_stem()
                .map_or_else(String::new, |s| s.to_string_lossy().into_owned())
        })
        .collect();

    let view = ForgetView {
        device,
        name: gone.label.clone(),
        profiles: losses,
        parked,
        stays,
        broken,
        presets,
        captures: captures.len(),
        calibrated: !gone.calibration.is_empty(),
        plugged,
        unread,
    };
    Ok(Plan {
        view,
        writes,
        captures,
        keys,
    })
}

/// The device a capture names on its first line (`# device <id>`).
fn capture_of(file: &Path) -> Option<String> {
    use std::io::BufRead;
    let f = std::fs::File::open(file).ok()?;
    let mut line = String::new();
    io::BufReader::new(f).read_line(&mut line).ok()?;
    line.trim()
        .strip_prefix("# device ")
        .map(|d| d.trim().to_string())
}

fn file_name(file: &Path) -> String {
    file.file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
}

/// The files of `dir` with that extension (case aside), sorted; none when it's missing.
fn files_in(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = (std::fs::read_dir(dir).into_iter().flatten())
        .filter_map(|e| e.ok().map(|e| e.path()))
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case(ext)))
        .collect();
    files.sort();
    files
}

/// The baselines and health, kept behind their own files and caches: forgotten through them, so the next update
/// doesn't write them back.
pub trait Stores {
    /// On an error, what it took so far waits for [`Stores::put_back`].
    fn forget(&mut self, keys: &[BaselineKey]) -> Result<(), String>;
    /// What [`Stores::forget`] took, put back (a later step failed). False when a store wasn't written back.
    fn put_back(&mut self) -> bool;
}

/// `checkup.toml` and `health.toml`.
#[derive(Default)]
pub struct Kept {
    baselines: Vec<(BaselineKey, Baseline)>,
    health: Vec<(BaselineKey, UnitHealth)>,
    /// Its timings in the last checkup's results (the doctor's Checkup line reads them).
    results: Vec<sidestick_doctor::checkup::DeviceResult>,
}

impl Stores for Kept {
    fn forget(&mut self, keys: &[BaselineKey]) -> Result<(), String> {
        let mut baselines = Vec::new();
        let mut results = Vec::new();
        crate::checkup::try_update(|k| {
            for key in keys {
                if let Some(b) = k.baselines.remove(key) {
                    baselines.push((key.clone(), b));
                }
            }
            // Its timings in the last checkup: the key that is its place names it.
            if let Some(r) = k.last.as_mut() {
                let (gone, kept) = std::mem::take(&mut r.devices)
                    .into_iter()
                    .partition(|d| keys.contains(&BaselineKey::Place(d.id)));
                r.devices = kept;
                results = gone;
            }
        })?;
        self.baselines = baselines;
        self.results = results;
        let mut health = Vec::new();
        let done = crate::health::try_update(|h| {
            for key in keys {
                if let Some(u) = h.units.remove(key) {
                    health.push((key.clone(), u));
                }
            }
        });
        self.health = health;
        // Failing here: what it took is put back by the caller ([`apply`]), which says whether it all came back.
        done
    }

    fn put_back(&mut self) -> bool {
        let mut all = true;
        let baselines = std::mem::take(&mut self.baselines);
        let results = std::mem::take(&mut self.results);
        if !baselines.is_empty() || !results.is_empty() {
            all &= crate::checkup::try_update(|k| {
                k.baselines.extend(baselines);
                if let Some(r) = k.last.as_mut() {
                    r.devices.extend(results);
                }
            })
            .is_ok();
        }
        let health = std::mem::take(&mut self.health);
        if !health.is_empty() {
            all &= crate::health::try_update(|h| h.units.extend(health)).is_ok();
        }
        all
    }
}

/// How a file is written: profiles and archives keep their numbered backups, as any edit.
pub type Writer<'a> = dyn FnMut(&Path, &str) -> io::Result<()> + 'a;

/// The real writer: [`crate::safe_write::rewrite`].
pub fn rewrite(path: &Path, text: &str) -> io::Result<()> {
    crate::safe_write::rewrite(path, text)
}

/// Does it: the safety copy (written and read back), then every write, the stores, the captures. Anything failing puts
/// back what was done, from the copy: all of it back, the copy goes too ("nothing changed"); not all, the copy stays
/// and the error names its folder. Returns the copy's folder.
pub fn apply(
    app: &Path,
    plan: &Plan,
    stamp: &str,
    write: &mut Writer,
    stores: &mut dyn Stores,
) -> Result<PathBuf, String> {
    let copy = safety_copy(app, plan, stamp)?;
    // Each file from the copy; false when one didn't come back.
    let back = |done: &[&PathBuf]| {
        let mut all = true;
        for f in done {
            all &= f.strip_prefix(app).is_ok_and(|rel| {
                std::fs::read(copy.join(rel))
                    .is_ok_and(|bytes| crate::safe_write::write(f, bytes).is_ok())
            });
        }
        all
    };
    let failed = |what: String, all_back: bool| {
        if all_back {
            let _ = std::fs::remove_dir_all(&copy);
            // `deleted\` itself, when this was its only copy (fails, as it should, when not empty).
            let _ = std::fs::remove_dir(app.join(sidestick_core::restore_check::DELETED));
            format!("{what}; nothing changed")
        } else {
            format!(
                "{what}; not everything could be put back: every file as it was is in {}",
                copy.display()
            )
        }
    };
    let mut done = Vec::new();
    for (file, text) in &plan.writes {
        if let Err(e) = write(file, text) {
            // The failing one too: a writer may have touched it before failing.
            done.push(file);
            let all = back(&done);
            return Err(failed(format!("{}: {e}", file.display()), all));
        }
        done.push(file);
    }
    if let Err(e) = stores.forget(&plan.keys) {
        let all = stores.put_back() & back(&done);
        return Err(failed(e, all));
    }
    for (i, f) in plan.captures.iter().enumerate() {
        if let Err(e) = std::fs::remove_file(f) {
            let all = stores.put_back()
                & back(&done)
                & back(&plan.captures[..i].iter().collect::<Vec<_>>());
            return Err(failed(format!("{}: {e}", f.display()), all));
        }
    }
    Ok(copy)
}

/// `deleted\<device> <date>\`: every file the plan changes or deletes, `checkup.toml` and `health.toml` too, at its
/// place in the app folder, each read back. Fails with nothing left behind.
fn safety_copy(app: &Path, plan: &Plan, stamp: &str) -> Result<PathBuf, String> {
    let stem = crate::home::file_stem(&plan.view.name);
    let base = app.join(sidestick_core::restore_check::DELETED);
    let mut copy = base.join(format!("{stem} {stamp}"));
    let mut n = 2;
    while copy.exists() {
        copy = base.join(format!("{stem} {stamp}-{n}"));
        n += 1;
    }
    let stores = [app.join("checkup.toml"), app.join("health.toml")];
    let files = (plan.writes.iter().map(|(f, _)| f))
        .chain(&plan.captures)
        .chain(stores.iter().filter(|f| f.exists()));
    let copied = (|| -> Result<(), String> {
        for f in files {
            let rel = f
                .strip_prefix(app)
                .map_err(|_| format!("{} isn't in the app folder", f.display()))?;
            let to = copy.join(rel);
            let bytes = std::fs::read(f).map_err(|e| format!("{}: {e}", f.display()))?;
            if let Some(dir) = to.parent() {
                std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
            }
            crate::safe_write::write(&to, &bytes).map_err(|e| format!("{}: {e}", to.display()))?;
            if std::fs::read(&to).ok().as_deref() != Some(&bytes[..]) {
                return Err(format!("{} didn't read back the same", to.display()));
            }
        }
        Ok(())
    })();
    if let Err(e) = copied {
        let _ = std::fs::remove_dir_all(&copy);
        return Err(format!(
            "the safety copy wasn't made ({e}): nothing changed"
        ));
    }
    Ok(copy)
}

#[cfg(test)]
mod tests;
