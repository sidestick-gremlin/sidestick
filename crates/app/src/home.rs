//! Home for the GUI (DESIGN.md "GUI", use case 3): the profiles, a card per bound device, go / no-go for
//! Switch on. Built by the GUI's controller thread, never by the engine: while Off it scans the devices itself
//! (every [`SCAN_EVERY`]); while On, the engine says which of the profile's devices are online.
//!
//! Also the profile edits home makes: a new profile, a device added to one.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant};

use sidestick_core::config::write_profile;
use sidestick_core::game::GameInputs;
use sidestick_core::go::Verdict;
use sidestick_core::input::DeviceId;
use sidestick_core::led_preset::LedPreset;
use sidestick_core::notice::Notice;
use sidestick_core::park::{self, Archive};
use sidestick_core::preset_store::{self, PresetError, PresetId};
use sidestick_core::profile::{ActionKind, ModeId, Profile, ProfileDevice};
use sidestick_gui::model::TurnVjoyOn;
use sidestick_gui::model::{
    CardState, DeviceCard, DeviceView, EngineSide, EngineState, HomeView, LinkState, LiveEdit,
    Look, ParkedCard, PresetLine, ProfileLine,
};

use crate::edits::History;
use sidestick_output::vjoy::VJoy;

use crate::bindings::Status;
use crate::presets::KindFiles;
use crate::profiles::{self, Loaded};

mod catalogue;

/// How often the kept picks ("Find it…") are looked at besides a read of `bindings.toml` and a pick.
const PICKS_EVERY: Duration = Duration::from_secs(30);

/// A game's exe pattern and the builds found on disk for it.
type Found = (String, Option<Vec<String>>);

/// Why a name of the user's wasn't renamed ([`Home::rename_typed`]): the form words it.
#[derive(Debug, Clone, PartialEq)]
pub enum RenameRefused {
    /// What the form refuses anyway: a name already on this PC or one of the add-on's own, its own problems.
    Problems(Vec<sidestick_core::game::typed::TypedProblem>),
    /// A profile in the way, by its name: it has its own copy of the new name (merging is the swap's,
    /// refused for now), or two of the words it reads would be one.
    Clash {
        profile: String,
        clash: sidestick_core::game::TypedClash,
    },
    /// The add-on left the add-ons folder.
    AddonGone,
    /// A file not read or not written (in the CLI's English).
    Failed(String),
}

/// What an LED canvas edit changed: the device's layout (with the bindings as they were, for the canvas's
/// Ctrl+Z), the profile (its own Ctrl+Z), or nothing.
#[derive(Debug)]
pub enum LedEdited {
    /// The bindings as they were, and the profiles edited with them (a device group deleted: G8).
    Device {
        before: Box<sidestick_core::bindings::Bindings>,
        files: Vec<PathBuf>,
        /// The LED presets' and app signals' files it rewrote (G17).
        written: crate::file_undo::FilesStep,
    },
    Profile,
    Nothing,
}

#[derive(Debug)]
pub struct Home {
    bindings: PathBuf,
    profiles: Vec<Loaded>,
    /// The last picture file picked, counted: taken, or why not.
    pub picture_added: sidestick_gui::model::PictureAdded,
    /// How many times the pictures had changed when the devices were last told.
    pictures_seen: u64,
    last_scan: Option<Instant>,
    /// Bound devices plugged in, at the last scan.
    online: BTreeSet<DeviceId>,
    vjoy: Option<Arc<VJoy>>,
    /// This PC's vJoy devices and those left alone, for a new output's place ([`Home::read_vjoys`]).
    this_pc: crate::pre_map::Here,
    /// While vJoy is being changed (its driver restarts), until then go / no-go says "vJoy is being changed" without
    /// asking vJoy: no "vJoy is down" for a restart we asked for, and no Switch on in the middle of it.
    vjoy_hold: Option<Instant>,
    /// The doctor's "Turn vJoy on": running, or how it ended while vJoy is still off (the card says so).
    pub turn_vjoy_on: Option<sidestick_gui::model::TurnVjoyOn>,
    /// The checkup runs (its dialog's spinner).
    pub checkup_running: bool,
    /// Where it is (its thread sets it, the dialog reads it).
    pub checkup_progress: sidestick_gui::model::CheckupProgress,
    /// The checkup's dialog shows: the programs running are looked at for it.
    pub checkup_open: bool,
    /// The profiles that don't load, from the last read.
    broken: Vec<profiles::Broken>,
    problem: Option<String>,
    /// The last device scan's failure, if it failed.
    scan_problem: Option<String>,
    /// The last profile edit that failed, shown until the next one.
    failed: Option<String>,
    /// Per exe pattern, the exes found on disk: `None` while the search runs, or for a pattern that can't be
    /// searched.
    builds: std::collections::BTreeMap<String, Option<Vec<String>>>,
    /// The searches' results, from their own thread.
    found: (Sender<Found>, Receiver<Found>),
    /// The files as last read: read again only when this changes, and never while On.
    stamp: Option<profiles::Stamp>,
    /// Where the axes rest in the profiles as read: another calibration (Apply, a unit's own back, a hand edit) reads them again.
    rests_mounted: std::collections::BTreeMap<
        sidestick_core::input::InputRef,
        sidestick_core::calibration::Rest,
    >,
    /// As last read well: while `bindings.toml` doesn't load, the devices, their LED groups and their axes' rests stay as they
    /// were (a typo by hand while On must not send a throttle back to half power at Off). Empty when it never loaded.
    bindings_read: sidestick_core::bindings::Bindings,
    /// Why `bindings.toml` didn't load: bindings edits refused meanwhile, so an old copy never goes over the file.
    bindings_unread: Option<String>,
    /// The last such reason told (its toast), and whether that's still so: the device map's scan gives the same one, a look later.
    bindings_told: (Option<String>, bool),
    /// Each profile's archive of removed devices, by profile file.
    archives: std::collections::HashMap<PathBuf, Archive>,
    /// The profiles that changed on disk at the last reload.
    changed: Vec<PathBuf>,
    /// The axis presets, read with the profiles (and again after "Save as preset").
    presets: sidestick_core::preset::Presets,
    /// The app signals (DESIGN.md "The LED canvas", point 17), read with the presets.
    signals: sidestick_core::signal::Signals,
    /// The device map's last snapshot matched (DESIGN.md "The device map"): a new one is matched again while Off.
    map_seen: u64,
    /// The add-ons folder at the last device scan: their cards show at all times (IDEAS.md "Step 1, PR 3", point 2).
    addons_found: crate::addons::Found,
    /// The add-ons that take commands, for the device view's menus (output to the game): each from its catalogue.
    addon_commands: std::sync::Arc<Vec<sidestick_gui::model::AddonCommands>>,
    /// Each add-on's controls catalogue, built again when it changes ([`Self::look_at_catalogues`]), and what it was built
    /// from.
    catalogue_views: Vec<std::sync::Arc<sidestick_gui::catalogue::CatalogueView>>,
    catalogues_of: Option<catalogue::BuiltFrom>,
    /// The catalogue's window, while it's open: its steps, for its own Ctrl+Z.
    catalogue_open: Option<catalogue::Steps>,
    /// How its last click went.
    pub catalogue_said: Vec<sidestick_gui::catalogue::Answer>,
    /// Whether each kept pick ("Find it…") is still there, by signature, with the path looked at
    /// ([`Self::look_at_picks`]): an answer about an older pick is no answer.
    picks_on_disk: std::collections::BTreeMap<String, (String, bool)>,
    /// The look in flight, on a worker of its own (a path on a dead network drive can block for the SMB timeout), at
    /// most one; and whether another is wanted when it's in.
    picks_look:
        Option<std::sync::mpsc::Receiver<std::collections::BTreeMap<String, (String, bool)>>>,
    picks_again: bool,
    /// When they were last looked at.
    picks_looked: Option<Instant>,
    /// The last tries that couldn't be written, by signature: not tried again until they change.
    lasts_unwritten: std::collections::BTreeMap<String, sidestick_core::game::addon::LastTry>,
    /// The add-ons just given a pick ("Find it…"), by signature: their old failure, still seen until they start again,
    /// isn't kept as their last try.
    picked: BTreeSet<String>,
    /// How the "+ Add…" form's last Add or Save went (its ask number): the device view carries it back to the form.
    pub typed_outcome: Option<sidestick_gui::model::TypedOutcome>,
    /// Each add-on's catalogue by its folder, read the first time its page shows (None: it ships none, or it can't
    /// be read: the field then has no suggestions, said once in the session log).
    catalogues: std::cell::RefCell<
        std::collections::BTreeMap<
            PathBuf,
            Option<std::sync::Arc<sidestick_core::game::catalogue::Catalogue>>,
        >,
    >,
}

use crate::device_map::Snapshot;

/// "Which device is this?" opened: its view, and the devices the finder reads for it.
type WhichDeviceOpened = (
    sidestick_gui::model::WhichDeviceView,
    Vec<(DeviceId, sidestick_input::DeviceInfo)>,
);

impl Home {
    /// The doctor's inputs while Off (DESIGN.md "The doctor", point 9, step 1): the profile Switch on starts with,
    /// the device map's devices, a vJoy change running.
    /// The profile Switch on starts with: the doctor checks for it.
    fn doctor_profile(&self) -> Option<&sidestick_core::profile::Profile> {
        profiles::last_used(&self.profiles)
            .or((!self.profiles.is_empty()).then_some(0))
            .map(|i| &self.profiles[i].profile)
    }

    /// What the launch's light check is told before the device map's look is in (the profile's vJoy needs).
    pub fn doctor_told(&self) -> sidestick_doctor::Told {
        let none = crate::device_map::Snapshot::default();
        crate::doctor::Ask::new(
            self.doctor_profile(),
            &self.bindings_read,
            &none,
            BTreeSet::new(),
        )
        .told
    }

    /// The launch's waiter's device chips: the profile's devices (every bound one with no profile), each with its
    /// name and found by the start's look or not.
    pub fn launch_devices(&self) -> Vec<(sidestick_core::input::DeviceId, String, bool)> {
        let map = crate::device_map::current();
        let ids: Vec<_> = match self.doctor_profile() {
            Some(p) => p.devices().into_iter().collect(),
            None => (self.bindings_read.devices.iter())
                .filter(|b| !b.not_used)
                .map(|b| b.id)
                .collect(),
        };
        (ids.into_iter())
            .map(|id| {
                let name = self
                    .bindings_read
                    .get(id)
                    .map_or_else(String::new, |b| b.label.clone());
                (id, name, map.present(id).is_some())
            })
            .collect()
    }

    pub fn doctor_ask(&self, vjoy_changing: bool) -> (crate::doctor::Key, crate::doctor::Ask) {
        let map = crate::device_map::current();
        let profile = self.doctor_profile();
        let online = (self.bindings_read.devices.iter())
            .map(|b| b.id)
            .filter(|&id| map.present(id).is_some())
            .collect();
        let mut ask = crate::doctor::Ask::new(profile, &self.bindings_read, &map, online);
        // The add-ons while Off: what would stop them starting (IDEAS.md "Step 1, PR 3", point 6), and the warnings
        // before their real try. While On the engine runs its own check.
        let admin = crate::addons::admin();
        let states = (self.addons_found.addons.iter()).map(|a| {
            (
                a.device,
                a.file.game.clone(),
                crate::addons::off_state(a, admin).warned(self.file_warning(a)),
                Vec::new(),
                a.file.needs.as_ref().map(|n| n.name.clone()),
            )
        });
        ask.told.addons = crate::addons::doctor_facts(profile, states, &self.addons_found.refused);
        ask.told.vjoy_changing = vjoy_changing || self.vjoy_held();
        (ask.key(map.generation, profile), ask)
    }

    pub fn new(bindings: &Path) -> Self {
        Self {
            bindings: bindings.to_path_buf(),
            profiles: Vec::new(),
            picture_added: Default::default(),
            pictures_seen: Default::default(),
            last_scan: None,
            online: BTreeSet::new(),
            addons_found: Default::default(),
            addon_commands: Default::default(),
            catalogue_views: Vec::new(),
            catalogues_of: None,
            catalogue_open: None,
            catalogue_said: Vec::new(),
            vjoy: None,
            this_pc: Default::default(),
            vjoy_hold: None,
            turn_vjoy_on: None,
            checkup_running: false,
            checkup_progress: Default::default(),
            checkup_open: false,
            broken: Vec::new(),
            problem: None,
            scan_problem: None,
            failed: None,
            builds: Default::default(),
            found: std::sync::mpsc::channel(),
            stamp: None,
            rests_mounted: Default::default(),
            bindings_read: Default::default(),
            bindings_unread: None,
            bindings_told: (None, false),
            archives: Default::default(),
            presets: Default::default(),
            signals: Default::default(),
            changed: Vec::new(),
            map_seen: 0,
            picks_on_disk: Default::default(),
            picks_look: None,
            picks_again: false,
            picks_looked: None,
            lasts_unwritten: Default::default(),
            picked: BTreeSet::new(),
            typed_outcome: None,
            catalogues: Default::default(),
        }
    }

    /// Whether each kept pick ("Find it…") is still there, by signature: looked at when `bindings.toml` is read, after a
    /// pick and every [`PICKS_EVERY`] (never at each card refresh: a path on a dead drive can hang).
    /// The look runs on a worker; its answer is taken by [`Self::take_picks_look`].
    fn look_at_picks(&mut self) {
        self.picks_looked = Some(Instant::now());
        if self.bindings_read.addon_needs.is_empty() {
            // No pick kept: nothing to look at, no thread.
            self.picks_on_disk.clear();
            return;
        }
        if self.picks_look.is_some() {
            self.picks_again = true;
            return;
        }
        let picks: Vec<(String, String)> = (self.bindings_read.addon_needs.iter())
            .map(|(s, p)| (s.clone(), p.clone()))
            .collect();
        let (tell, answer) = std::sync::mpsc::channel();
        let started = std::thread::Builder::new()
            .name("add-on picks".into())
            .spawn(move || {
                let looked = (picks.into_iter())
                    .map(|(s, p)| {
                        let there = Path::new(&p).is_file();
                        (s, (p, there))
                    })
                    .collect();
                let _ = tell.send(looked);
            });
        if started.is_ok() {
            self.picks_look = Some(answer);
        }
    }

    /// The picks' look, once its worker is done (each pass; nothing waits for it).
    fn take_picks_look(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(answer) = &self.picks_look else {
            return;
        };
        match answer.try_recv() {
            Ok(looked) => {
                self.picks_on_disk = looked;
                self.picks_look = None;
            }
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => self.picks_look = None,
        }
        if std::mem::take(&mut self.picks_again) {
            self.look_at_picks();
        }
    }

    /// Whether `signature`'s kept pick is on disk, as last looked at; None: not looked at yet (that very path).
    fn pick_on_disk(&self, signature: &str) -> Option<bool> {
        crate::addons::pick_on_disk(
            self.bindings_read
                .addon_needs
                .get(signature)
                .map(String::as_str),
            self.picks_on_disk.get(signature),
        )
    }

    /// The warning before `a`'s real try, if any: its pick gone, or its last try failed.
    fn file_warning(
        &self,
        a: &crate::addons::Addon,
    ) -> Option<sidestick_core::game::addon::FileWarning> {
        crate::addons::file_warning(a, &self.bindings_read, |s| self.pick_on_disk(s))
    }

    /// Each add-on's real try (connected, or its file not found or not loading) kept in `bindings.toml` when it changed,
    /// for the next profile load. Home is the file's one writer: never the engine's threads.
    fn keep_last_tries(&mut self, view: &sidestick_gui::model::EngineView) {
        use sidestick_core::game::addon::{AddonState, LastTry};
        // Just picked: the failure still seen until it starts again is the old one (its pick cleared it).
        let picked = &mut self.picked;
        let tries: Vec<(String, LastTry)> = (self.addons_found.addons.iter())
            .filter(|a| a.file.needs.is_some())
            .filter_map(|a| {
                let line = view.addons.iter().find(|l| l.id == a.device)?;
                if picked.contains(&a.file.signature) {
                    if matches!(line.state, AddonState::NeedsFile(_)) {
                        return None;
                    }
                    picked.remove(&a.file.signature);
                }
                let last = match line.state {
                    AddonState::Connected { .. } => LastTry::Found,
                    AddonState::NeedsFile(t) => LastTry::Failed(t),
                    _ => return None,
                };
                Some((a.file.signature.clone(), last))
            })
            .collect();
        for (signature, last) in tries {
            // Connected while its pick is gone: the pick isn't needed, forgotten (and its orange with it).
            // Two sims, one needing the pick: "Find it…" again, the accepted cost.
            let pick_gone = crate::addons::forget_pick(last, self.pick_on_disk(&signature));
            // This very one couldn't be written (not tried again each second); or kept already, and no pick to forget.
            if self.lasts_unwritten.get(&signature) == Some(&last)
                || (!pick_gone && self.bindings_read.addon_last.get(&signature) == Some(&last))
            {
                continue;
            }
            let kept = self.edit_addon_by(&signature, |b, s| {
                b.set_addon_last(s, last);
                if pick_gone {
                    b.forget_addon_needs(s);
                }
                Ok(())
            });
            match kept {
                Ok(()) => {
                    self.lasts_unwritten.remove(&signature);
                    if pick_gone {
                        self.picks_on_disk.remove(&signature);
                        crate::session_log::quiet(&format!(
                            "add-ons: {signature} connected without its pick, gone: the pick forgotten"
                        ));
                    }
                }
                Err(e) => {
                    crate::session_log::quiet(&format!(
                        "add-ons: the last try of {signature} not kept: {e}"
                    ));
                    self.lasts_unwritten.insert(signature, last);
                }
            }
        }
    }

    /// A calibration says otherwise than the profiles as read where an axis rests (Apply): they're read again, all of them.
    fn rests_moved(&self) -> bool {
        self.rests_mounted != sidestick_core::axis_rest::calibrated_rests(&self.bindings_read)
    }

    /// `bindings.toml` just read, or why it wasn't.
    fn take_bindings(&mut self, read: Result<sidestick_core::bindings::Bindings, String>) {
        match read {
            Ok(b) => {
                self.bindings_read = b;
                self.bindings_unread = None;
            }
            Err(e) => self.bindings_unread = Some(e),
        }
        self.rests_mounted = sidestick_core::axis_rest::calibrated_rests(&self.bindings_read);
    }

    /// `bindings.toml` not loading, or loading again: said once each, in one toast (red, then green).
    fn bindings_news(&mut self) -> Option<Notice> {
        match &self.bindings_unread {
            Some(e) if self.bindings_told != (Some(e.clone()), true) => {
                self.bindings_told = (Some(e.clone()), true);
                Some(Notice::BindingsUnreadable {
                    file: self.bindings.display().to_string(),
                    kept: !self.bindings_read.devices.is_empty(),
                    error: e.clone(),
                })
            }
            None if self.bindings_told.1 => {
                self.bindings_told.1 = false;
                Some(Notice::BindingsReadAgain)
            }
            _ => None,
        }
    }

    /// The profiles and the bindings, read again only when a file changed or a calibration was applied, Off and On alike (On
    /// is live editing: a hand edit reaches the engine).
    fn reload(&mut self) {
        let dir = profiles::profiles_dir();
        let stamp = profiles::stamp(
            &[
                dir.clone(),
                crate::presets::presets_dir(),
                crate::presets::curves_dir(),
                crate::presets::leds_dir(),
                crate::presets::macros_dir(),
                crate::presets::saturations_dir(),
                crate::presets::signals_dir(),
            ],
            std::slice::from_ref(&self.bindings),
        );
        if self.stamp.as_ref() == Some(&stamp) && !self.rests_moved() {
            return;
        }
        // A file changed on disk since the last read (a hand edit): its next edit keeps a backup again.
        if let Some(old) = &self.stamp {
            for entry in stamp.iter().filter(|e| !old.contains(e)) {
                crate::safe_write::changed_outside(&entry.0);
            }
        }
        // The bindings first: this PC's names of the user's ("Type a name") are in the seeds the profiles are numbered with.
        self.take_bindings(crate::bindings::load(&self.bindings));
        crate::doctor::set_bindings_unread(self.bindings_unread.as_ref().map(|e| {
            sidestick_doctor::Problem::BindingsUnreadable {
                file: self.bindings.display().to_string(),
                kept: !self.bindings_read.devices.is_empty(),
                error: e.clone(),
            }
        }));
        let (mut loaded, left_out) = profiles::load_folder_seeded(&dir, &self.seeds());
        // The devices' LED groups, in each profile that has no copy of its own (DESIGN.md "The LED canvas", 13), and where
        // the axes rest.
        for l in &mut loaded {
            sidestick_core::axis_rest::mount(&mut l.profile, &self.bindings_read);
        }
        // The profiles that changed on disk (a hand edit): while On, they go to the engine (`refresh`).
        self.changed = loaded
            .iter()
            .filter(|l| {
                self.profiles
                    .iter()
                    .find(|o| o.file == l.file)
                    .is_some_and(|o| o.profile != l.profile)
            })
            .map(|l| l.file.clone())
            .collect();
        self.profiles = loaded;
        self.broken = left_out.profiles;
        self.problem = left_out.presets.into_iter().next();
        self.archives.clear();
        for l in &self.profiles {
            match profiles::load_archive(&l.file) {
                Ok(a) => {
                    self.archives.insert(l.file.clone(), a);
                }
                Err(e) => self.problem = self.problem.take().or(Some(e)),
            }
        }
        self.look_at_picks();
        self.presets = crate::presets::load().0;
        self.signals = crate::presets::load_signals().0;
        self.stamp = Some(stamp);
    }

    /// The profiles that don't load, in words (EDGE_CASES P24).
    fn broken_view(&self) -> Vec<sidestick_gui::model::BrokenProfile> {
        if self.broken.is_empty() {
            return Vec::new();
        }
        let last = profiles::last_used_of(self.broken.iter().map(|b| b.file.as_path()));
        (self.broken.iter().enumerate())
            .map(|(i, b)| sidestick_gui::model::BrokenProfile {
                name: b.name(),
                file: b.file.display().to_string(),
                problems: (b.problems.iter())
                    .map(|p| {
                        let outline = b.outline.stacks.as_ref();
                        crate::device_view::broken_problem(p, outline, &self.bindings_read)
                    })
                    .collect(),
                last: last == Some(i),
            })
            .collect()
    }

    /// Each game's builds, looked for on disk once per session, on a thread of its own (a walk of the fixed
    /// drives can take seconds): the Games line fills in when it's done.
    fn find_builds(&mut self) {
        while let Ok((pattern, builds)) = self.found.1.try_recv() {
            self.builds.insert(pattern, builds);
        }
        let new: Vec<String> = self
            .profiles
            .iter()
            .flat_map(|l| &l.profile.executables)
            .filter(|p| !self.builds.contains_key(*p))
            .cloned()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if new.is_empty() {
            return;
        }
        for p in &new {
            self.builds.insert(p.clone(), None);
        }
        let tx = self.found.0.clone();
        let _ = std::thread::Builder::new()
            .name("find-builds".into())
            .spawn(move || {
                for p in new {
                    let builds = paths_on_disk(&p);
                    if tx.send((p, builds)).is_err() {
                        return;
                    }
                }
            });
    }

    /// The profiles and the bindings read (again only when a file changed): the doctor's first check needs them before home
    /// is first built.
    pub fn read_files(&mut self) {
        self.reload();
    }

    /// Builds home again and hands it to the GUI. `on`: the engine runs (no scan, no go / no-go). `rescan`:
    /// list the devices now (after a command, or when the engine just stopped).
    pub fn refresh(&mut self, engine: &EngineSide, on: bool, rescan: bool) -> HomeView {
        sidestick_gui::launch::once("home: refresh starts");
        // The files are read again Off and On alike (On is live editing).
        self.reload();
        if let Some(notice) = self.bindings_news() {
            engine.notice(notice);
        }
        // While On, a profile saved by hand (Sublime) reaches the engine too.
        if engine.state() == EngineState::On {
            for file in std::mem::take(&mut self.changed) {
                if let Some(l) = self.profiles.iter().find(|l| l.file == file) {
                    let profile = l.profile.clone();
                    engine.hand_over(LiveEdit { file, profile });
                }
            }
        }
        sidestick_gui::launch::once("home: profiles and presets read");
        self.find_builds();
        sidestick_gui::launch::once("home: games search started");
        let view = engine.current_view();
        // The add-ons' real tries kept for the next profile load; their picks looked at now and then.
        if on {
            self.keep_last_tries(&view);
        }
        self.take_picks_look();
        if self.picks_looked.is_none_or(|t| t.elapsed() >= PICKS_EVERY) {
            self.look_at_picks();
        }
        // While On, the one in use (the game in front may have switched it); else, or before the engine says,
        // the one Switch on starts with.
        let selected = view
            .profile
            .as_ref()
            .filter(|_| on)
            .and_then(|n| self.profiles.iter().position(|l| &l.profile.name == n))
            .or_else(|| profiles::last_used(&self.profiles))
            .or((!self.profiles.is_empty()).then_some(0));
        // While Off the devices come from the device map (DESIGN.md "The device map"): matched here when its backdoor
        // swapped the snapshot, or after a command; never listed here. On, the engine knows best (below).
        let map = crate::device_map::current();
        let new_list = !on && map.generation != self.map_seen;
        let scan_now =
            !on && map.generation > 0 && (new_list || rescan || self.last_scan.is_none());
        // The device map's latest listing, matched against the bindings (the start's look waited for it, at launch).
        // vJoy and the devices' health are the doctor's (one source: DESIGN.md "The doctor", point 7).
        let scanned = scan_now.then(|| {
            sidestick_gui::launch::once("home: devices matched");
            match &map.problem {
                Some(e) => Err(e.clone()),
                None => crate::bindings::match_listed(&self.bindings, map.listed.clone()),
            }
        });
        if let Some(scanned) = scanned {
            self.last_scan = Some(Instant::now());
            self.set_addons_found(crate::addons::found());
            self.give_addon_colors();
            self.map_seen = map.generation;
            match scanned {
                Ok(mut scan) => {
                    self.scan_problem = None;
                    for &device in &scan.other_port {
                        crate::session_log::note(&format!(
                            "devices: {} found on another USB port ({device}), no serial, the only one of its model",
                            scan.label(device)
                        ));
                        engine.notice(sidestick_core::notice::Notice::DeviceOtherPort { device });
                    }
                    self.bind_on_sight(engine, &mut scan);
                    self.online = scan
                        .status
                        .iter()
                        .filter_map(|s| match s {
                            Status::Bound(id) => Some(*id),
                            _ => None,
                        })
                        // Another program has it: listed, but we can't read it.
                        .filter(|id| {
                            !(map.map.get(*id)).is_some_and(|e| {
                                sidestick_input::loupedeck::hub::busy(&e.reading.instance)
                            })
                        })
                        .collect();
                }
                Err(e) => self.scan_problem = Some(e),
            }
        }
        self.look_at_catalogues();
        let bindings = &self.bindings_read;
        // While On, the engine knows best about the profile's devices: a short dropout or gone.
        sidestick_gui::launch::once("home: device scan done");
        let mut online = self.online.clone();
        let mut gone: BTreeSet<DeviceId> = BTreeSet::new();
        // Not online once since Switch on: shown as while Off.
        let mut never: BTreeSet<DeviceId> = BTreeSet::new();
        if on {
            for d in &view.devices {
                if d.online {
                    online.insert(d.id);
                } else {
                    online.remove(&d.id);
                    if d.never_online {
                        never.insert(d.id);
                    } else if d.gone {
                        gone.insert(d.id);
                    }
                }
            }
        }
        let held =
            |id: DeviceId| (map.map.get(id)).and_then(|e| crate::holder::of(&e.reading.instance));
        let state_of = |id: DeviceId| match (online.contains(&id), on, gone.contains(&id)) {
            (true, _, _) => CardState::Online,
            _ if let Some(by) = held(id) => CardState::Held(by),
            (false, false, _) => CardState::Missing,
            (false, true, _) if never.contains(&id) => CardState::Missing,
            (false, true, true) => CardState::Gone,
            (false, true, false) => CardState::Dropout,
        };
        let profile = selected.map(|i| &self.profiles[i].profile);
        let archive = selected.and_then(|i| self.archives.get(&self.profiles[i].file));
        // One like it is plugged in, for the user to say ("Which device is this?"): asked on the card of each device not found.
        let plugged: Vec<_> = (map.listed.iter())
            .map(sidestick_input::DeviceInfo::fingerprint)
            .collect();
        let doubts = sidestick_core::which_device::doubts(bindings, &plugged);
        let doubt_of = |id: DeviceId| match state_of(id) {
            CardState::Missing | CardState::Gone if doubts.twins.contains(&id) => {
                Some(sidestick_gui::model::Doubt::Twins)
            }
            CardState::Missing | CardState::Gone if doubts.any(id) => {
                Some(sidestick_gui::model::Doubt::WhichDevice)
            }
            _ => None,
        };
        // In the profile: listed or with stacks. A removed device only read from elsewhere isn't: it doesn't
        // block Switch on, what reads it is off while it's out.
        let used = profile.map(Profile::members).unwrap_or_default();
        // Live health (DESIGN.md "Live health, its first case", points 5 to 10): read once per build, not per card.
        let health_kept = crate::health::load();
        let checkup_kept = crate::checkup::load();
        let mut cards: Vec<DeviceCard> = bindings
            .devices
            .iter()
            .map(|b| {
                let f = &b.fingerprint;
                DeviceCard {
                    id: b.id,
                    label: b.label.clone(),
                    windows_name: b.renamed().then(|| b.windows_name().to_string()),
                    brand: sidestick_core::brand::Brand::of(f.vid)
                        .map(sidestick_core::brand::Brand::name),
                    state: state_of(b.id),
                    used: used.contains(&b.id),
                    read_elsewhere: profile.map_or(0, |p| park::read_elsewhere(p, b.id)),
                    // What "Remove from profile" would break, asked first (P16).
                    breaks: profile
                        .filter(|_| used.contains(&b.id))
                        .map(|p| sidestick_core::go::newly_broken(p, &park::park(p, b.id, "").0))
                        .unwrap_or_default(),
                    breaks_away: Vec::new(),
                    parked: profile
                        .zip(archive.and_then(|a| a.get(b.id)))
                        .filter(|(_, parked)| parked.stacks() > 0)
                        .filter(|_| !used.contains(&b.id))
                        .map(|(p, parked)| ParkedCard {
                            date: parked.date.clone(),
                            preview: park::preview(p, parked).map_err(|e| e.to_string()),
                        }),
                    own_axes: profile
                        .filter(|_| !used.contains(&b.id))
                        .and_then(|p| crate::device_view::own_axes(p, bindings, b.id)),
                    optional: profile.is_some_and(|p| p.is_optional(b.id)),
                    vjoy: profile
                        .map(|p| p.vjoy_of(b.id).iter().map(|v| v.0).collect())
                        .unwrap_or_default(),
                    axes: f.axes.len(),
                    buttons: f.buttons,
                    hats: f.hats,
                    leds: crate::doctor::has_leds(b),
                    led_setup: b.led_setup_done(),
                    leds_unknown: crate::doctor::leds_unknown(f.vid, f.pid),
                    twins: sidestick_core::tell_apart::twins_of(bindings, b.id).len() > 1,
                    twin_warning: None,
                    doubt: doubt_of(b.id),
                    take_back: self.take_back_of(b, &plugged),
                    axis_list: match sidestick_core::brand::is_panel(f.vid) {
                        true => Vec::new(),
                        false => f.axes.clone(),
                    },
                    calibration: b.calibration.clone(),
                    not_used: b.not_used,
                    buzz: sidestick_core::brand::can_buzz(f.vid, f.pid).then_some(b.buzz),
                    color: crate::bindings::color(bindings, b.id),
                    health: card_health(b, on, &view, &health_kept, &checkup_kept, bindings),
                    addon: None,
                }
            })
            .collect();
        cards.extend(addon_cards(
            &self.addons_found,
            profile,
            on,
            &view,
            bindings,
            &|a| self.file_warning(a),
        ));
        // The profile's devices first, each group in the bindings' order.
        cards.sort_by_key(|c| !c.used);
        // The Pre-map button: Off, and a device of the profile is new (DESIGN.md "Pre-map", 1).
        let pre_map_lines = profile.map(|p| crate::pre_map::lines(p, bindings, &online));
        let pre_map_lit =
            !on && (pre_map_lines.as_deref()).is_some_and(sidestick_core::pre_map::wanted);
        // Devices with nothing on vJoy yet: an orange line, the footer pointing to Pre-map.
        // A profile with no device drives nothing: orange too.
        let no_devices = profile.is_some_and(|p| p.members().is_empty());
        // Profile devices marked "Not used" (ticked under another profile): `run` leaves them out. Red when required,
        // orange when optional.
        let (not_used_optional, not_used_required): (Vec<DeviceId>, Vec<DeviceId>) = profile
            .map(|p| {
                (p.members().into_iter())
                    .filter(|d| bindings.get(*d).is_some_and(|b| b.not_used))
                    .partition(|d| p.is_optional(*d))
            })
            .unwrap_or_default();
        let unmapped: Vec<DeviceId> = (pre_map_lines.iter().flatten())
            .filter(|l| l.new)
            .map(|l| l.device)
            .collect();
        // Only while the whole profile outputs nothing, vJoy or otherwise ([`sidestick_core::go::nothing_driven`]).
        let unmapped = profile.map_or_else(Vec::new, |p| {
            sidestick_core::go::nothing_driven(p, unmapped)
        });
        // The profile's own findings, Off and On alike: On is live editing, so an edit while On shows in the list at
        // once. The same checks Off ran every refresh already.
        // A preset missing blocks, with "Switch on anyway" (DESIGN.md "Axis presets"). A link to a deleted one isn't
        // missing: it was mounted from the archive as a copy.
        let missing = profile.map_or_else(Vec::new, |p| {
            sidestick_core::preset::missing(p, &self.presets)
        });
        // A broken condition blocks the same way (C13).
        let broken = profile.map_or_else(Vec::new, sidestick_core::go::broken_conditions);
        // Inputs gone from their device (D11): a warning only.
        let has: Vec<_> = (self.bindings_read.devices.iter())
            .map(|b| (b.id, b.fingerprint.controls()))
            .collect();
        let gone = profile.map_or_else(Default::default, |p| {
            sidestick_core::go::gone_inputs(p, &has)
        });
        // LED groups gone from their device (G11): a warning only.
        let bound: Vec<_> = self.bindings_read.devices.iter().map(|b| b.id).collect();
        let gone_groups = profile.map_or_else(Default::default, |p| {
            sidestick_core::go::gone_groups(p, &bound)
        });
        // LED presets missing (point 16): orange, never a block.
        let led_missing = profile.map_or_else(Vec::new, |p| {
            sidestick_core::go::missing_led_presets(p, &self.presets)
        });
        // Macro presets missing (point 9): orange, never a block.
        let macro_missing = profile.map_or_else(Vec::new, |p| {
            sidestick_core::go::missing_macro_presets(p, &self.presets)
        });
        // Saturation presets missing: orange, never a block.
        let saturation_missing = profile.map_or_else(Vec::new, |p| {
            sidestick_core::go::missing_saturation_presets(p, &self.presets)
        });
        // Axes linked to a shared condition left alone (A7): a yellow warning.
        let alone = profile.map_or_else(Vec::new, sidestick_core::go::alone_linked);
        // Add-ons used without being in the profile (P22).
        let away = profile.map_or_else(Vec::new, sidestick_core::go::addons_away);
        // Screens on a device out of the profile, or two inputs on one.
        let screens = profile.map_or_else(Default::default, |p| {
            use sidestick_core::go::{screens_away, screens_shared};
            (screens_away(p), screens_shared(p))
        });
        // The user's own pictures this PC doesn't have; the list reads the folder again if it changed. Each is read here the first
        // time, so that no device's thread waits for the disk as its keys light up.
        sidestick_draw::pictures::list();
        let pictures = profile.map_or_else(Vec::new, |p| {
            sidestick_core::go::pictures_gone(p, sidestick_draw::pictures::check)
        });
        let changes = sidestick_draw::pictures::changes();
        if std::mem::replace(&mut self.pictures_seen, changes) != changes {
            sidestick_input::loupedeck::hub::look_again();
        }
        let profile_check = Verdict::Go
            .with_screens(&screens.0, &screens.1)
            .with_missing_presets(&missing)
            .with_broken_conditions(&broken)
            .with_addons_away(&away)
            .with_gone_inputs(&gone)
            .with_gone_groups(&gone_groups)
            .with_missing_led_presets(&led_missing)
            .with_missing_macro_presets(&macro_missing)
            .with_missing_saturation_presets(&saturation_missing)
            .with_alone_linked(&alone)
            .with_pictures_gone(&pictures)
            .with_unmapped(&unmapped)
            .with_not_used(&not_used_required, &not_used_optional)
            .with_no_devices(no_devices)
            .reasons()
            .to_vec();
        // Go / no-go reads the doctor (its last light check) and the profile's own checks, both.
        let doctor = crate::doctor::last();
        // Twins the doctor can't tell apart (DESIGN.md "Identical devices" point 1): a warning on each one's card, at the
        // finding's level, its line opening "Tell them apart".
        if let Some(report) = &doctor {
            for (_, f) in report.findings() {
                if let sidestick_doctor::Problem::IdenticalDevices { twin: Some(t), .. } =
                    &f.problem
                {
                    let twins = sidestick_core::tell_apart::twins_of(bindings, *t);
                    for c in cards.iter_mut().filter(|c| twins.contains(&c.id)) {
                        c.twin_warning = Some(f.level);
                    }
                }
            }
        }
        // vJoy on and answering: how the last "Turn vJoy on" went is over, so a later disable opens on the plain card, not
        // on "That didn't turn it on…". Only Ready clears it: a check taken while vJoy restarts or doesn't answer keeps
        // it.
        if let Some(report) = &doctor
            && matches!(
                report.facts.vjoy,
                sidestick_doctor::facts::VjoyFacts::Ready { .. }
            )
            && !matches!(self.turn_vjoy_on, Some(TurnVjoyOn::Running))
        {
            self.turn_vjoy_on = None;
        }
        let verdict = (!on).then(|| {
            let setup = doctor
                .as_ref()
                .map(sidestick_doctor::Report::setup)
                .unwrap_or_default();
            Verdict::from_setup(&setup)
                .with_screens(&screens.0, &screens.1)
                .with_missing_presets(&missing)
                .with_broken_conditions(&broken)
                .with_addons_away(&away)
                .with_gone_inputs(&gone)
                .with_gone_groups(&gone_groups)
                .with_missing_led_presets(&led_missing)
                .with_missing_macro_presets(&macro_missing)
                .with_missing_saturation_presets(&saturation_missing)
                .with_alone_linked(&alone)
                .with_pictures_gone(&pictures)
                .with_unmapped(&unmapped)
                .with_not_used(&not_used_required, &not_used_optional)
                .with_no_devices(no_devices)
        });
        let patterns = self.patterns();
        let found = |p: &str| self.builds.get(p).cloned().flatten();
        let never_used = sidestick_game_detect::exe::never_used(&patterns, &found);
        HomeView {
            catalogues: self.catalogue_views.clone(),
            catalogue_said: self.catalogue_said.clone(),
            // The controller's to fill, as the dialogs.
            addons_list: Default::default(),
            app_update: Default::default(),
            profiles: (self.profiles.iter().zip(never_used))
                .map(|(l, never_used)| ProfileLine {
                    name: l.profile.name.clone(),
                    games: (l.profile.executables.iter())
                        .map(|p| game_line(p, &self.builds_of(p)))
                        .collect(),
                    link: match (l.profile.executables.is_empty(), never_used) {
                        (true, _) => LinkState::None,
                        (false, true) => LinkState::NeverUsed,
                        (false, false) => LinkState::Linked,
                    },
                })
                .collect(),
            selected,
            cards,
            verdict,
            profile_check,
            broken: self.broken_view(),
            problem: self
                .failed
                .clone()
                // `bindings.toml`'s has its own toast.
                .or_else(|| {
                    (self.scan_problem.clone()).filter(|e| self.bindings_told.0.as_ref() != Some(e))
                })
                .or_else(|| self.problem.clone()),
            can_undo: false,
            can_redo: false,
            pre_map_lit,
            no_devices: profile.is_none_or(|p| p.members().is_empty()),
            maps_anything: profile.is_some_and(sidestick_core::profile::Profile::maps_anything),
            pre_map: None,
            games: None,
            tell_apart: None,
            which_device: None,
            forget: None,
            import_ties: None,
            restore_ask: None,
            addon_ask: None,
            restarting: false,
            doctor: doctor.map(|report| {
                let led_shares = crate::doctor::led_shares(&report);
                // Only on the card it belongs to: gone with vJoy's "disabled". A linked game running grays the button
                // before any click, unless it runs or failed already; the programs are looked at only while vJoy is
                // disabled (each refresh then, the doctor's window open or not: a few ms, off the input path).
                let disabled = (report.cards(sidestick_doctor::Group::Vjoy).iter())
                    .any(|c| c.finding.problem == sidestick_doctor::Problem::VjoyDisabled);
                let turn_vjoy_on = match (disabled, self.turn_vjoy_on.clone()) {
                    (false, _) => None,
                    (true, Some(TurnVjoyOn::Running)) if crate::vjoy_config::still_running() => {
                        Some(TurnVjoyOn::StillRunning)
                    }
                    (true, s @ Some(TurnVjoyOn::Running | TurnVjoyOn::Failed)) => s,
                    (true, s) => self
                        .linked_game_running()
                        .map(TurnVjoyOn::GameRunning)
                        .or(s),
                };
                Arc::new(sidestick_gui::model::DoctorView {
                    report,
                    crash_file: crate::crash::last_session().map(|f| f.display().to_string()),
                    exe: crate::hidhide::exe_path(),
                    guide: crate::guide::found(),
                    first_run: !crate::doctor::kept().first_run_done,
                    pretend: crate::pretend::checks(),
                    led_shares,
                    turn_vjoy_on,
                    checkup: self.checkup_view(),
                    startup: {
                        let k = crate::doctor::kept();
                        sidestick_gui::model::Startup {
                            start_on: k.start_on,
                            start_in_tray: k.start_in_tray,
                            tray: k.tray,
                        }
                    },
                })
            }),
            report: crate::report::view(),
            guide: crate::guide::found(),
        }
    }

    /// Reads this PC's vJoy devices again, for where a new output goes: at a click in the device view, never at the view's own
    /// rebuilds (each read asks the driver, beside: what's known meanwhile is used).
    pub fn read_vjoys(&mut self) {
        let ask = !self.vjoy_held();
        self.this_pc.read(ask);
    }

    /// The pre-map dialog opens on the selected profile: its devices that are here, the vJoy devices set up on this
    /// PC, the proposal.
    pub fn pre_map_open(&mut self) -> Option<crate::pre_map::Open> {
        if self.vjoy.is_none() {
            self.vjoy = VJoy::load().ok();
        }
        let loaded = self.edited().ok()?;
        let lines = crate::pre_map::lines(&loaded.profile, &self.bindings_read, &self.online);
        let mut vjoy = crate::pre_map::vjoy_layouts(self.vjoy.as_deref());
        crate::pretend::layouts(&mut vjoy, &loaded.profile);
        let avoid = crate::pre_map::left_alone();
        Some(crate::pre_map::Open::new(
            &loaded.profile,
            lines,
            vjoy,
            avoid,
        ))
    }

    /// vJoy is being changed: for `time` more (renewed while the change runs) go / no-go says so instead of asking
    /// vJoy, a no-go (switched on mid-restart, vJoy lets go of the devices), never a "vJoy is down" for the restart it
    /// asked for.
    /// A vJoy change ended a moment ago: its driver may still be restarting (the doctor says "vJoy is being changed").
    pub fn vjoy_held(&self) -> bool {
        self.vjoy_hold.is_some_and(|until| Instant::now() < until)
    }

    pub fn hold_vjoy(&mut self, time: Duration) {
        self.vjoy_hold = Some(Instant::now() + time);
    }

    /// "Leave alone" ticked or unticked on a vJoy card (already saved): proposed again around it.
    pub fn pre_map_leave_alone(&self, open: &mut crate::pre_map::Open) {
        if let Ok(loaded) = self.edited() {
            open.leave_alone(&loaded.profile, crate::pre_map::left_alone());
        }
    }

    /// "Ignore" ticked or unticked on a device's line.
    pub fn pre_map_ignore(&self, open: &mut crate::pre_map::Open, device: DeviceId, on: bool) {
        if let Ok(loaded) = self.edited() {
            open.ignore(&loaded.profile, device, on);
        }
    }

    pub fn pre_map_propose_again(&self, open: &mut crate::pre_map::Open) {
        if let Ok(loaded) = self.edited() {
            open.propose_again(&loaded.profile);
        }
    }

    /// What the dialog shows: Do it on a copy of the selected profile.
    pub fn pre_map_view(
        &self,
        open: &crate::pre_map::Open,
    ) -> Option<sidestick_gui::model::PreMapView> {
        let loaded = self.edited().ok()?;
        let mut outside = crate::pre_map::Outside {
            tools: self.vjoy_tools().is_some(),
            ..crate::pre_map::Outside::default()
        };
        let view = open.view(&loaded.profile, &self.bindings_read, &outside);
        if view.control.is_none() {
            return Some(view);
        }
        // Only while something's missing: a look at the running programs.
        outside.game = self.linked_game_running();
        outside.old_keys = crate::vjoy_config::old_keys(open.vjoy_ids());
        Some(open.view(&loaded.profile, &self.bindings_read, &outside))
    }

    /// vJoy's tools (vJoyConfig, vJoyConf), from vJoy's trusted folders only.
    pub fn vjoy_tools(&self) -> Option<crate::vjoy_config::Tools> {
        crate::vjoy_config::tools()
    }

    /// A game linked to any profile running now (DESIGN.md "vJoy control", 3: in front or not), by its exe name.
    /// The checkup's dialog: the last results and each bound device's baseline, read from `checkup.toml`; the vJoy test
    /// grayed while a linked game runs.
    fn checkup_view(&self) -> sidestick_gui::model::CheckupView {
        let kept = crate::checkup::load();
        let bindings = &self.bindings_read;
        sidestick_gui::model::CheckupView {
            running: self.checkup_running,
            progress: self.checkup_progress.clone(),
            game: self
                .checkup_open
                .then(|| self.linked_game_running())
                .flatten(),
            last: kept.last.clone(),
            devices: (bindings.devices.iter())
                .filter(|b| !b.not_used)
                .map(|b| {
                    let base = crate::checkup::key_of(bindings, b.id)
                        .and_then(|k| kept.baselines.get(&k).cloned());
                    (b.id, base)
                })
                .collect(),
        }
    }

    pub fn linked_game_running(&self) -> Option<String> {
        let patterns: Vec<&String> = (self.profiles.iter())
            .flat_map(|l| &l.profile.executables)
            .collect();
        if patterns.is_empty() {
            return None;
        }
        (sidestick_game_detect::windows::process::snapshot().into_values())
            .map(|p| p.name)
            .find(|name| {
                (patterns.iter()).any(|p| sidestick_game_detect::exe::matches_name(p, name))
            })
    }

    /// "Let SideStick do it": the vJoy devices to grow and add, worked out again now. Refused while a linked game
    /// runs.
    pub fn pre_map_add_vjoy(&self, open: &mut crate::pre_map::Open) -> Result<(), String> {
        if let Some(game) = self.linked_game_running() {
            return Err(format!("{game} is running: close it first"));
        }
        let tools = self.vjoy_tools().ok_or("vJoy's tools aren't there")?;
        let loaded = self.edited()?;
        let plan = open.plan(&loaded.profile);
        if plan.grow.is_empty() && plan.add.is_empty() {
            return Err("nothing to set up on vJoy".into());
        }
        // The pretend switch (dev builds): faked, vJoy never touched (R6).
        if crate::pretend::on() {
            let mut ids: Vec<u8> = plan
                .grow
                .iter()
                .chain(&plan.add)
                .map(|(id, _)| id.0)
                .collect();
            ids.sort_unstable();
            open.start(sidestick_gui::model::VJoyBusy::Adding, move || {
                crate::pretend::vjoy_job(false, ids)
            });
            return Ok(());
        }
        open.start(sidestick_gui::model::VJoyBusy::Adding, move || {
            tools.set_up(&plan.grow, &plan.add)
        });
        Ok(())
    }

    /// "Open vJoy's settings": the vJoy devices are read again once they close.
    pub fn pre_map_vjoy_settings(&self, open: &mut crate::pre_map::Open) -> Result<(), String> {
        // The pretend switch (dev builds): vJoy's own tool isn't opened (it could change vJoy: R6).
        if crate::pretend::on() {
            open.start(sidestick_gui::model::VJoyBusy::Settings, || {
                crate::pretend::vjoy_job(true, Vec::new())
            });
            return Ok(());
        }
        let tools = self.vjoy_tools().ok_or("vJoy's tools aren't there")?;
        open.start(sidestick_gui::model::VJoyBusy::Settings, move || {
            tools.settings()
        });
        Ok(())
    }

    /// The doctor's "Turn vJoy on" (DESIGN.md "The missing helpers' planning pass"): guarded as any vJoy change, it
    /// restarts the driver, so refused while a linked game runs (Off only and one change at a time: the controller).
    /// Faked in pretend mode (R6).
    pub fn turn_vjoy_on_job(
        &self,
    ) -> Result<Box<dyn FnOnce() -> crate::vjoy_config::TurnedOn + Send>, String> {
        if let Some(game) = self.linked_game_running() {
            return Err(format!("{game} is running: close it first"));
        }
        if crate::pretend::on() {
            return Ok(Box::new(crate::pretend::turn_vjoy_on));
        }
        let tools = self.vjoy_tools().ok_or("vJoy's tools aren't there")?;
        Ok(Box::new(move || tools.enable()))
    }

    /// vJoy changed (or may have): the dialog proposes on the vJoy devices as they are now. The DLL stays loaded:
    /// it asks the driver at each call, and loading it a second time in the same process fails (its hidden window's
    /// class is already registered: "Call to RegisterClassEx failed!").
    pub fn pre_map_reload(&mut self, open: &mut crate::pre_map::Open) {
        if self.vjoy.is_none() {
            self.vjoy = VJoy::load().ok();
        }
        if let Ok(loaded) = self.edited() {
            let profile = loaded.profile.clone();
            let mut vjoy = crate::pre_map::vjoy_layouts(self.vjoy.as_deref());
            crate::pretend::layouts(&mut vjoy, &profile);
            open.reload_vjoy(&profile, vjoy);
        }
        self.read_vjoys();
    }

    /// Do it: one edit, one Ctrl+Z (DESIGN.md "Pre-map", 4). Refused when something doesn't fit (the GUI grays it).
    pub fn pre_map_do(
        &mut self,
        open: &crate::pre_map::Open,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let file = loaded.file.clone();
        let done = open.apply(&loaded.profile);
        if !open.placed_all() {
            return Err("a new device has no vJoy device".into());
        }
        if !done.short.is_empty() {
            return Err("some of it doesn't fit on its vJoy device".into());
        }
        self.edit(&file, &done.profile, history, engine)
    }

    /// A profile edit failed: said on home until the next one works.
    pub fn failed(&mut self, why: String) {
        self.failed = Some(why);
    }

    pub fn succeeded(&mut self) {
        self.failed = None;
    }

    /// Switch on starts with this profile (while Off).
    pub fn select(&self, index: usize) {
        if let Some(l) = self.profiles.get(index) {
            profiles::remember(l);
        }
    }

    /// "Export…" (DESIGN.md "Files, storage and import / export"; it replaced "Archive"): the profile as
    /// one file at `to`; the profile stays. Its name and the file's path, for the notification.
    pub fn export_profile(&self, index: usize, to: &Path) -> Result<(String, String), String> {
        let l = self.profiles.get(index).ok_or("no such profile")?;
        crate::transfer::export_profile(&l.file, &self.bindings_read, to)?;
        Ok((l.profile.name.clone(), to.display().to_string()))
    }

    /// The profile's name and file, for "Export…"'s Save dialog.
    pub fn profile_name(&self, index: usize) -> Option<String> {
        self.profiles.get(index).map(|l| l.profile.name.clone())
    }

    /// "Delete", confirmed: exported first into Documents\SideStick backups (its parked stacks in the file) or not; its
    /// numbered backups stay next to it either way (DESIGN.md "Files, storage and import / export"). The selected
    /// profile deleted, the next one in the list is selected (the one before when it was the last). Its name and the
    /// export's path, for the notification.
    pub fn delete_profile(
        &self,
        index: usize,
        export: bool,
    ) -> Result<(String, Option<String>), String> {
        let l = self.profiles.get(index).ok_or("no such profile")?;
        let exported = if export {
            let to = crate::transfer::export_path(&l.profile.name, true);
            crate::transfer::export_profile(&l.file, &self.bindings_read, &to)?;
            Some(to.display().to_string())
        } else {
            None
        };
        profiles::delete(&l.file, false)?;
        if profiles::last_used(&self.profiles) == Some(index) {
            let next = self
                .profiles
                .get(index + 1)
                .or_else(|| index.checked_sub(1).and_then(|i| self.profiles.get(i)));
            if let Some(next) = next {
                profiles::remember(next);
            }
        }
        Ok((l.profile.name.clone(), exported))
    }

    /// "Import…"'s file read and its devices found here (this PC's bindings, the profiles' names).
    pub fn import_read(&self, path: &Path) -> Result<crate::transfer::Pending, String> {
        let names = profiles::names(&self.profiles, &self.broken);
        crate::transfer::read_import(path, &self.bindings_read, &names)
    }

    /// The import's ties as the window shows them: this PC's devices that fit one, each with the ties it fits. None:
    /// no tie.
    pub fn import_ties_view(
        &self,
        pending: &crate::transfer::Pending,
        opened: u32,
    ) -> Option<sidestick_gui::model::ImportTiesView> {
        use sidestick_core::export::Found;
        let mut ties = Vec::new();
        let mut cards: Vec<sidestick_gui::model::TieCard> = Vec::new();
        for d in &pending.plan.devices {
            let Found::Tie(fit) = &d.found else {
                continue;
            };
            ties.push((d.device.id, d.device.label.clone()));
            for here in fit {
                if let Some(c) = cards.iter_mut().find(|c| c.card.hardware == *here) {
                    c.fits.push(d.device.id);
                    continue;
                }
                let Some(b) = self.bindings_read.get(*here) else {
                    continue;
                };
                cards.push(sidestick_gui::model::TieCard {
                    card: sidestick_core::tell_apart::Card {
                        hardware: b.id,
                        fingerprint: b.fingerprint.clone(),
                        bound: true,
                    },
                    label: b.label.clone(),
                    color: crate::bindings::color(&self.bindings_read, b.id),
                    fits: vec![d.device.id],
                });
            }
        }
        (!ties.is_empty()).then(|| sidestick_gui::model::ImportTiesView {
            opened,
            profile: pending.plan.name.clone(),
            ties,
            cards,
        })
    }

    /// A new, empty profile in the profiles folder, selected.
    pub fn new_profile(&self, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("a profile needs a name".to_string());
        }
        // The one name rule: "Équipe" and "équipe" are one name. A profile that doesn't load keeps its own.
        let names = profiles::names(&self.profiles, &self.broken);
        if !sidestick_core::name_free(name, names.iter().map(String::as_str)) {
            return Err(format!("there's a profile \"{name}\" already"));
        }
        let dir = profiles::profiles_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let path = free_path(&dir, &file_stem(name));
        let profile = Profile {
            name: name.to_string(),
            ..Profile::default()
        };
        crate::safe_write::write(&path, write_profile(&profile)).map_err(|e| e.to_string())?;
        profiles::remember(&profiles::load(&path)?);
        Ok(())
    }

    /// "Add to profile?": the selected profile lists the device (`[[device]]`). The app writes the profile its
    /// own way (DESIGN.md "Files": comments aren't kept), so the file as it was is kept as `.bak`.
    /// "Add to profile", or home's "Add all": every device given, in one write.
    pub fn add_devices(&self, ids: &[DeviceId]) -> Result<(), String> {
        let index = profiles::last_used(&self.profiles)
            .or((!self.profiles.is_empty()).then_some(0))
            .ok_or("no profile to add it to")?;
        let loaded = &self.profiles[index];
        let mut profile = loaded.profile.clone();
        let members = profile.members();
        let new: Vec<DeviceId> = ids
            .iter()
            .copied()
            .filter(|id| !members.contains(id))
            .collect();
        if new.is_empty() {
            return Ok(());
        }
        for id in new {
            // An add-on: its game listed by signature, so `[[game]]` writes it (the ID doesn't give it back).
            if id.is_game() {
                let Some(a) = self.addons_found.addons.iter().find(|a| a.device == id) else {
                    continue;
                };
                sidestick_core::game::game_inputs(&mut profile.games, &a.file.signature);
                if profile.device_list.iter().any(|d| d.id == id) {
                    continue;
                }
            }
            profile.device_list.push(ProfileDevice {
                id,
                optional: false,
                mapped_by_hand: false,
            });
        }
        // As `passthrough`, `link` and `swap` do: the version before this change kept, numbered backups.
        crate::safe_write::rewrite(&loaded.file, write_profile(&profile)).map_err(|e| e.to_string())
    }

    /// "Add without them": the device in the profile with nothing of what it had there ([`park::start_afresh`]), its parked stacks out
    /// of the archive so they aren't offered again. One edit, Ctrl+Z puts both files back.
    pub fn add_afresh(
        &mut self,
        id: DeviceId,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let file = loaded.file.clone();
        let profile = park::start_afresh(&loaded.profile, id);
        let mut archive = profiles::load_archive(&file)?;
        let bindings = crate::bindings::load(&self.bindings)?;
        let path = profiles::archive_path(&file);
        let read = || -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
            let bytes = std::fs::read(&path).ok();
            bytes.map(|b| (path.clone(), b)).into_iter().collect()
        };
        let before = read();
        self.edit(&file, &profile, history, engine)?;
        if archive.take(id).is_none() {
            return Ok(());
        }
        profiles::save_archive(&file, &archive)?;
        history.device_step(crate::edits::DeviceStep {
            what: "adding this device without its parked stacks".into(),
            before: bindings.clone(),
            after: bindings,
            files: vec![file],
            written: crate::file_undo::FilesStep::between(&before, &read()),
        });
        Ok(())
    }

    /// The profile "Add to profile" and "Remove from profile" change: the one Switch on starts with.
    fn edited(&self) -> Result<&Loaded, String> {
        profiles::last_used(&self.profiles)
            .or((!self.profiles.is_empty()).then_some(0))
            .map(|i| &self.profiles[i])
            .ok_or_else(|| "no profile selected".to_string())
    }

    /// "Remove from profile": the device's stacks (every mode, its zones) go to the profile's archive, then the
    /// profile is written without them; both keep their numbered backups. Never refused: the GUI asks
    /// first when it breaks conditions (P16, the card's `breaks`), which are then broken (C13).
    pub fn remove_device(&mut self, id: DeviceId) -> Result<(), String> {
        let loaded = self.edited()?;
        let date = crate::crash::stamp().chars().take(10).collect::<String>();
        let (rest, parked) = park::park(&loaded.profile, id, &date);
        let mut archive = profiles::load_archive(&loaded.file)?;
        // Nothing to park (no stack of its own): no entry, so "Add to profile" asks nothing.
        if parked.stacks() > 0 {
            archive.put(parked);
        }
        // The archive first: if the profile can't be written, nothing is lost.
        profiles::save_archive(&loaded.file, &archive)?;
        crate::safe_write::rewrite(&loaded.file, write_profile(&rest))
            .map_err(|e| e.to_string())?;
        self.failed = None;
        Ok(())
    }

    /// The card's "Optional" tick: the profile home shows, its device marked optional or not, as an
    /// edit (Ctrl+Z undoes it).
    pub fn set_needed(
        &mut self,
        id: DeviceId,
        needed: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let file = loaded.file.clone();
        let mut profile = loaded.profile.clone();
        profile.set_optional(id, !needed);
        self.edit(&file, &profile, history, engine)
    }

    /// "Add to profile" with its parked stacks back (the user's choice per clashing input), then out of the
    /// archive.
    pub fn bring_back(&self, id: DeviceId, take_parked: &[bool]) -> Result<(), String> {
        let loaded = self.edited()?;
        let mut archive = profiles::load_archive(&loaded.file)?;
        let parked = archive
            .take(id)
            .ok_or("its parked stacks aren't in the archive any more")?;
        let back =
            park::bring_back(&loaded.profile, &parked, take_parked).map_err(|e| e.to_string())?;
        crate::safe_write::rewrite(&loaded.file, write_profile(&back))
            .map_err(|e| e.to_string())?;
        profiles::save_archive(&loaded.file, &archive)
    }

    /// The device view of the profile home shows (`selected`, from [`Home::refresh`]).
    /// `asking`: the mode the delete question is open on (its report only).
    pub fn device_view(
        &self,
        selected: Option<usize>,
        look: Look,
        asking: Option<sidestick_core::profile::ItemId>,
        order: &[sidestick_core::profile::ItemId],
    ) -> DeviceView {
        let profile = selected
            .and_then(|i| self.profiles.get(i))
            .map(|l| &l.profile);
        let addons: Vec<crate::device_view::AddonSeed> = (self.addons_found.addons.iter())
            .map(|a| crate::device_view::AddonSeed {
                seed: crate::addons::seed(&a.file, &self.bindings_read),
                game: a.file.game.clone(),
                short: (a.file.short.clone()).unwrap_or_else(|| a.file.game.clone()),
                names: (a.file.values.iter().map(|v| (&v.key, &v.name)))
                    .chain(a.file.states.iter().map(|s| (&s.key, &s.name)))
                    .chain(a.file.numbers.iter().map(|n| (&n.key, &n.name)))
                    .map(|(k, n)| (k.clone(), n.clone()))
                    .collect(),
                plain: (a.file.states.iter())
                    .filter(|s| s.plain)
                    .map(|s| s.key.clone())
                    .collect(),
                states_only: (a.file.states.iter())
                    .filter(|s| s.game_states_only)
                    .map(|s| s.key.clone())
                    .collect(),
            })
            .collect();
        let mut view = crate::device_view::build(
            profile,
            &self.bindings_read,
            look,
            order,
            &addons,
            &self.commands_for(profile),
            &self.this_pc.vjoys(&self.bindings_read),
        );
        // A device's group: what uses it in every profile without a copy (G8's question).
        for canvas in &mut view.leds {
            for g in &mut canvas.groups {
                g.uses = sidestick_core::led_layout::GroupUses::default();
                for l in self
                    .profiles
                    .iter()
                    .filter(|l| !l.profile.owns_groups(canvas.device))
                {
                    g.uses.add(l.profile.group_uses(canvas.device, g.id));
                }
                // The PC's LED presets and app signals naming it: its delete rewrites their files (G17).
                g.presets = (self.presets.leds.iter())
                    .filter(|p| p.names_group(canvas.device, g.id))
                    .map(|p| p.name.clone())
                    .collect();
                g.signals = (sidestick_core::signal::AppSignal::ALL.into_iter())
                    .filter(|&s| !self.signals.is_default(s))
                    .filter(|&s| {
                        let gone = sidestick_core::profile::LedTarget::Group {
                            device: canvas.device,
                            id: g.id,
                        };
                        self.signals
                            .lines(s)
                            .iter()
                            .any(|l| l.targets().contains(&gone))
                    })
                    .collect();
            }
        }
        view.typed = view
            .device
            .and_then(|device| self.typed_view(device, profile));

        view.delete = asking.zip(profile).and_then(|(key, p)| {
            let mode = p.mode_of_key(key).filter(|&m| m != ModeId::DEFAULT)?;
            Some((key, p.delete_report(mode).ok()?))
        });
        let all = || self.profiles.iter().map(|l| &l.profile);
        // A "used by N" hover list's lines (DESIGN.md "Tutorials"): another profile named, its base mode left out.
        let edited = view.mode;
        let uses_of =
            |places: &[sidestick_core::preset::Place]| -> Vec<sidestick_gui::model::UseLine> {
                (places.iter())
                    .filter_map(|&(pi, s, _)| {
                        let l = self.profiles.get(pi)?;
                        let here = Some(pi) == selected;
                        let mode = if here { edited } else { ModeId::DEFAULT };
                        let other = (!here).then_some(l.profile.name.as_str());
                        crate::device_view::use_line(
                            &l.profile,
                            &self.bindings_read,
                            s,
                            Some(mode),
                            other,
                        )
                    })
                    .collect()
            };
        let used = preset_store::uses(all(), &self.presets.curves);
        view.presets = (self.presets.curves.iter())
            .map(|p| {
                let places = used.get(&p.id).map_or(&[][..], Vec::as_slice);
                let mut profiles: Vec<usize> = places.iter().map(|pl| pl.0).collect();
                profiles.dedup();
                PresetLine {
                    id: p.id,
                    name: p.name.clone(),
                    setup: p.setup.clone(),
                    used_by: places.len(),
                    profiles: profiles.len(),
                    uses: uses_of(places),
                }
            })
            .collect();
        // The app signals (point 17): the PC's, the device's own groups.
        view.signals = (sidestick_core::signal::AppSignal::ALL.into_iter())
            .map(|signal| sidestick_gui::model::SignalLine {
                signal,
                lines: self.signals.lines(signal),
                default: self.signals.is_default(signal),
            })
            .collect();
        view.pictures = sidestick_gui::model::Pictures {
            lines: crate::pictures::lines(sidestick_draw::pictures::list(), &self.profiles),
            added: self.picture_added.clone(),
        };
        // The LED presets (point 16), their lists as this profile reads its groups.
        let led_used = preset_store::uses(all(), &self.presets.leds);
        // The conditions' lights linking one (DESIGN.md "A condition's light"), each listed on its stack.
        let light_used = preset_store::light_uses(all(), &self.presets.leds);
        view.led_presets = (self.presets.leds.iter())
            .map(|p| {
                let places = (led_used.get(&p.id)).map_or(&[][..], Vec::as_slice);
                let lights = (light_used.get(&p.id)).map_or(&[][..], Vec::as_slice);
                let light_places: Vec<sidestick_core::preset::Place> = (lights.iter())
                    .filter_map(|&(pi, at)| {
                        let (s, a) = at.place(&self.profiles.get(pi)?.profile)?;
                        Some((pi, s, a))
                    })
                    .collect();
                let mut profiles: Vec<usize> = (places.iter().chain(&light_places))
                    .map(|pl| pl.0)
                    .collect();
                profiles.sort_unstable();
                profiles.dedup();
                let mut uses = uses_of(places);
                uses.extend(uses_of(&light_places));
                let mut preset = p.clone();
                if let Some(profile) = profile {
                    preset.lines = sidestick_core::led_preset::profile_groups(profile, &p.lines);
                    preset.off = sidestick_core::led_preset::profile_groups(profile, &p.off);
                }
                sidestick_gui::model::LedPresetLine {
                    preset,
                    used_by: places.len(),
                    lights: lights.len(),
                    profiles: profiles.len(),
                    uses,
                }
            })
            .collect();
        // The macro presets (point 9), as the LED ones.
        let macro_used = preset_store::uses(all(), &self.presets.macros);
        view.macro_presets = (self.presets.macros.iter())
            .map(|p| {
                let places = (macro_used.get(&p.id)).map_or(&[][..], Vec::as_slice);
                let mut profiles: Vec<usize> = places.iter().map(|pl| pl.0).collect();
                profiles.dedup();
                sidestick_gui::model::MacroPresetLine {
                    preset: p.clone(),
                    used_by: places.len(),
                    profiles: profiles.len(),
                    uses: uses_of(places),
                }
            })
            .collect();
        // The saturation presets, as the macro ones.
        let saturation_used = preset_store::uses(all(), &self.presets.saturations);
        view.saturation_presets = (self.presets.saturations.iter())
            .map(|p| {
                let places = (saturation_used.get(&p.id)).map_or(&[][..], Vec::as_slice);
                let mut profiles: Vec<usize> = places.iter().map(|pl| pl.0).collect();
                profiles.dedup();
                let here = profile.and_then(|x| {
                    let mut all = x.saturations();
                    all.find(|s| s.preset.as_ref().is_some_and(|l| l.is(p)))
                });
                let shown = |x: &Profile| {
                    let mut all = x.saturations();
                    all.any(|s| s.screen.is_some() && s.preset.as_ref().is_some_and(|l| l.is(p)))
                };
                sidestick_gui::model::SaturationPresetLine {
                    preset: p.clone(),
                    moved_by: here.map(|s| s.by),
                    screen: here.and_then(|s| s.screen.as_deref().cloned()),
                    shown_elsewhere: self
                        .profiles
                        .iter()
                        .enumerate()
                        .any(|(i, l)| Some(i) != selected && shown(&l.profile)),
                    used_by: places.len(),
                    profiles: profiles.len(),
                    uses: uses_of(places),
                }
            })
            .collect();
        // The orange lines under curves: a copy left by a deleted preset, a preset missing; under an LED action, a copy
        // left by a deleted LED preset, an LED preset missing.
        if let Some(stack) = &mut view.stack {
            // An LED action on a device out of the profile: never lit there, by the device's name.
            let members = profile.map(sidestick_core::profile::Profile::members);
            let out = |d: DeviceId| {
                (members.as_ref())
                    .filter(|m| !m.contains(&d))
                    .map(|_| (self.bindings_read.get(d)).map(|b| b.label.clone()))
            };
            mark(&mut stack.blocks, &self.presets, &view.addon_commands, &out);
        }
        view
    }

    /// A preset's ✕, confirmed, for every kind: every action linking it, in every profile, keeps its own copy, marked
    /// `was_preset` (so no profile is left pointing at nothing); then its file moves to its kind's `deleted\`. Not in
    /// Ctrl+Z (several files): the file is archived, and each profile's first write this session keeps a numbered
    /// backup.
    pub fn delete_preset<K: KindFiles>(
        &mut self,
        id: PresetId,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let gone = || format!("no such {} in the presets folder", K::WHAT);
        let preset = K::store(&self.presets).get(id).cloned().ok_or_else(gone)?;
        let file = crate::presets::file_of::<K>(id).ok_or_else(gone)?;
        let using: Vec<(PathBuf, Profile)> = self
            .profiles
            .iter()
            .filter_map(|l| {
                let mut p = l.profile.clone();
                (K::delete_links(&mut p, &preset) > 0).then(|| (l.file.clone(), p))
            })
            .collect();
        for (file, profile) in &using {
            self.save(file, profile, engine)?;
        }
        crate::presets::archive::<K>(&file)?;
        self.presets = crate::presets::load().0;
        Ok(())
    }

    /// A preset renamed from its editor, for every kind: **its own file only** (DESIGN.md "Presets by ID"): every
    /// profile links its ID, so none is rewritten and no profile's Ctrl+Z can break a link (a rename that rewrote them,
    /// then Ctrl+Z, left a link to the old name). The names beside the links follow in memory (not an edit; each file
    /// takes the new name at its next save).
    pub fn rename_preset<K: KindFiles>(&mut self, id: PresetId, new: &str) -> Result<(), String> {
        let store = K::store(&self.presets);
        let old = store
            .get(id)
            .map(|p| p.name().to_string())
            .unwrap_or_default();
        let renamed = store
            .rename(id, new)
            .map_err(|e| preset_error(e, K::WHAT, new))?;
        let file = crate::presets::file_of::<K>(id)
            .ok_or_else(|| format!("no such {} in the presets folder", K::WHAT))?;
        self.write_preset_file(&file, &renamed)?;
        // Its file takes the new name too: safe, nothing finds a preset by its file name. Renamed
        // already if this fails: only the file name stays behind, said in the session log.
        if let Err(e) = crate::presets::follow_name(&file, &old, renamed.name()) {
            crate::session_log::quiet(&format!("{}: {e}", file.display()));
        }
        self.presets = crate::presets::load().0;
        for l in &mut self.profiles {
            sidestick_core::preset::refresh_names(&mut l.profile, &self.presets);
        }
        Ok(())
    }

    /// A preset's file written again (a numbered backup the first time this session, as a profile's), checked first.
    fn write_preset_file<K: KindFiles>(&mut self, file: &Path, preset: &K) -> Result<(), String> {
        let text = preset.write();
        K::parse(&text)?;
        self.write_edit(file, &text)
    }

    /// An edit's write (a numbered backup the first time this session): refused when the file changed on disk since
    /// home read it (a hand edit a moment ago), which is read again then, so the edit is made on it.
    fn write_edit(&mut self, file: &Path, text: &str) -> Result<(), String> {
        if self.changed_on_disk(file) {
            // Its hand edit gets its backup before the repeated edit writes over it (the reload below, from no stamp,
            // compares nothing).
            crate::safe_write::changed_outside(file);
            self.stamp = None;
            self.reload();
            return Err(format!(
                "{} changed on disk meanwhile: read again, make the edit again",
                file.display()
            ));
        }
        crate::safe_write::save(file, text).map_err(|e| format!("{}: {e}", file.display()))?;
        self.own_write(file);
        Ok(())
    }

    /// `bindings.toml` as home read it, before an edit writes home's whole copy (the LED canvas, its Ctrl+Z): changed
    /// on disk meanwhile (a hand edit, or the engine's fingerprint refresh after a reconnect, on its own thread), the
    /// edit is refused and the file read again, as `write_edit` does for a profile.
    /// Checked before anything is written, so a refused edit leaves nothing half done.
    pub fn bindings_unchanged(&mut self) -> Result<(), String> {
        self.bindings_editable()?;
        let file = self.bindings.clone();
        if !self.changed_on_disk(&file) {
            return Ok(());
        }
        crate::safe_write::changed_outside(&file);
        self.stamp = None;
        self.reload();
        Err(format!(
            "{} changed on disk meanwhile: read again, make the edit again",
            file.display()
        ))
    }

    /// The file changed on disk since home read it (or wrote it): a hand edit.
    fn changed_on_disk(&self, file: &Path) -> bool {
        let meta = std::fs::metadata(file).ok();
        let now = (
            meta.as_ref().and_then(|m| m.modified().ok()),
            meta.map_or(0, |m| m.len()),
        );
        (self.stamp.iter().flatten()).any(|e| e.0 == file && now != (e.1, e.2))
    }

    /// Our own write: not a change on disk at the next look.
    fn own_write(&mut self, file: &Path) {
        let meta = std::fs::metadata(file).ok();
        if let Some(entry) = self.stamp.iter_mut().flatten().find(|e| e.0 == file) {
            entry.1 = meta.as_ref().and_then(|m| m.modified().ok());
            entry.2 = meta.map_or(0, |m| m.len());
        }
    }

    /// "Edit for all", for every kind: the preset's file gets its new content, every profile linking it is read again
    /// with it (each mounts it at load), and while On the selected one is handed to the engine (the others take it at
    /// their next load). Not in the profiles' Ctrl+Z: the editor keeps its own undo for the preset, until it closes
    /// (DESIGN.md "The stack editor", point 4).
    fn edit_preset_for_all<K: KindFiles>(
        &mut self,
        new: &K,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let file = crate::presets::file_of::<K>(new.id())
            .ok_or_else(|| format!("no such {} in the presets folder", K::WHAT))?;
        self.write_preset_file(&file, new)?;
        self.presets = crate::presets::load().0;
        // An action or a condition's light (DESIGN.md "A condition's light").
        let uses = |p: &Profile| preset_store::is_used(p, new);
        let (seeds, mounts) = (self.seeds(), self.bindings_read.clone());
        for l in self.profiles.iter_mut().filter(|l| uses(&l.profile)) {
            l.profile = profiles::load_seeded(&l.file, &seeds)?.profile;
            sidestick_core::axis_rest::mount(&mut l.profile, &mounts);
        }
        if engine.state() == EngineState::On
            && let Ok(l) = self.edited()
            && uses(&l.profile)
        {
            engine.hand_over(LiveEdit {
                file: l.file.clone(),
                profile: l.profile.clone(),
            });
        }
        Ok(())
    }

    /// "Edit for every axis" (step J3b): the curve preset gets this setup.
    pub fn edit_preset(
        &mut self,
        id: PresetId,
        setup: sidestick_core::axis::AxisSetup,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let mut new =
            (self.presets.curves.get(id).cloned()).ok_or("no such preset in the presets folder")?;
        new.setup = setup;
        self.edit_preset_for_all(&new, engine)
    }

    /// "Edit for all N buttons": the LED preset gets these lists and toggle (the groups as the selected profile reads
    /// them, back to the device's).
    pub fn edit_led_preset(
        &mut self,
        preset: LedPreset,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let mut new = (self.presets.leds.get(preset.id).cloned())
            .ok_or("no such LED preset in the presets folder")?;
        let profile = &self.edited()?.profile;
        let lines = sidestick_core::led_preset::device_groups(profile, &preset.lines);
        let off = sidestick_core::led_preset::device_groups(profile, &preset.off);
        let (Ok(lines), Ok(off)) = (lines, off) else {
            return Err(preset_error(PresetError::ProfileGroup, "LED preset", ""));
        };
        (new.lines, new.off) = (lines, off);
        (new.toggle, new.on_press) = (preset.toggle, preset.on_press);
        self.edit_preset_for_all(&new, engine)
    }

    /// "Edit for all N buttons": the macro preset gets these steps. A loop through it (a step pressing a button that
    /// runs it again) is refused before the file changes.
    pub fn edit_macro_preset(
        &mut self,
        id: PresetId,
        steps: sidestick_core::macros::Macro,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let mut new = (self.presets.macros.get(id).cloned())
            .ok_or("no such macro preset in the presets folder")?;
        new.steps = steps;
        for l in &self.profiles {
            let mut p = l.profile.clone();
            if preset_store::update(&mut p, &new) > 0
                && let Some(e) = macro_loop(&p)
            {
                return Err(e);
            }
        }
        self.edit_preset_for_all(&new, engine)
    }

    /// "Edit for all N axes": the saturation preset gets this maximum.
    pub fn edit_saturation_preset(
        &mut self,
        id: PresetId,
        max: u8,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let mut new = (self.presets.saturations.get(id).cloned())
            .ok_or("no such saturation preset in the presets folder")?;
        new.max = max;
        self.edit_preset_for_all(&new, engine)
    }

    /// "Save as preset" in the LED action editor (DESIGN.md "The LED canvas", point 16) or the macro editor (point 9):
    /// the action as a new preset `id` of this PC (an LED action's profile copies of groups back to the device's; a
    /// group of the copy alone refused), its file written, the action linked, as one edit (Ctrl+Z unlinks it; the
    /// file stays).
    pub fn save_as_preset<K: KindFiles>(
        &mut self,
        at: sidestick_core::stack_edit::StackAt,
        index: usize,
        id: PresetId,
        name: &str,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        let s = profile
            .stack_index(at)
            .ok_or("that stack isn't in the profile any more")?;
        let store = K::store(&self.presets);
        let new = preset_store::save_as(&mut profile, s, index, id, name, store)
            .map_err(|e| preset_error(e, K::WHAT, name))?;
        crate::presets::write_new(&new, store)?;
        self.presets = crate::presets::load().0;
        self.edit(&file, &profile, history, engine)
    }

    /// "Save as preset" in a condition's light editor (DESIGN.md "A condition's light"): these lines as a new LED preset
    /// `id`, its "Press" list only (the selected profile's copies of groups back to the device's). Only its file: the
    /// editor links its light, sent with the conditions at Done (a Cancel leaves the preset, as Ctrl+Z after a button's).
    pub fn save_light_preset(
        &mut self,
        id: PresetId,
        name: &str,
        lines: &[sidestick_core::profile::LedLine],
    ) -> Result<(), String> {
        let profile = &self.edited()?.profile;
        let store = &self.presets.leds;
        let new = sidestick_core::led_preset::from_light(profile, lines, id, name, store)
            .map_err(|e| preset_error(e, "LED preset", name))?;
        crate::presets::write_new(&new, store)?;
        self.presets = crate::presets::load().0;
        Ok(())
    }

    /// "Save as preset" in the axis editor: the preset file, then every axis of the selected profile with
    /// exactly that setup linked to it, as one edit (Ctrl+Z unlinks them; the file stays, like `preset make`).
    pub fn save_preset(
        &mut self,
        id: PresetId,
        name: &str,
        setup: sidestick_core::axis::AxisSetup,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        let new = sidestick_core::preset::Preset {
            id,
            name: name.trim().to_string(),
            setup,
        };
        crate::presets::write_new(&new, &self.presets.curves)?;
        self.presets = crate::presets::load().0;
        sidestick_core::preset::link_same(&mut profile, &new);
        self.edit(&file, &profile, history, engine)
    }

    /// An app signal edited, or back to its default (None: its file dropped). The running engine plays the new lines at
    /// once while it plays; not a profile edit (no Ctrl+Z: the editor's Cancel).
    pub fn set_signal(
        &mut self,
        signal: sidestick_core::signal::AppSignal,
        lines: Option<Vec<sidestick_core::profile::LedLine>>,
        engine: &EngineSide,
    ) -> Result<(), String> {
        crate::presets::save_signal(signal, lines.as_deref())?;
        self.signals.set(signal, lines);
        engine.new_led_signals(self.signals.clone());
        Ok(())
    }

    /// The selected profile's file (what Undo and Redo work on).
    /// Every profile's name, by position.
    pub fn profile_names(&self) -> Vec<String> {
        self.profiles
            .iter()
            .map(|l| l.profile.name.clone())
            .collect()
    }

    /// Every profile's links, by position.
    pub fn patterns(&self) -> Vec<Vec<String>> {
        self.profiles
            .iter()
            .map(|l| l.profile.executables.clone())
            .collect()
    }

    /// The exes a pattern found on this PC: `None` while searching, or for a pattern that can't be searched.
    pub fn found(&self, pattern: &str) -> Option<&[String]> {
        self.builds.get(pattern).and_then(|f| f.as_deref())
    }

    /// The builds a pattern found ("LIVE", "PTU"), none while searching.
    fn builds_of(&self, pattern: &str) -> Vec<String> {
        self.found(pattern)
            .map_or_else(Vec::new, |paths| builds_of(pattern, paths))
    }

    /// The selected profile's place and name.
    pub fn selected_profile(&self) -> Option<(usize, String)> {
        let l = self.edited().ok()?;
        let i = self.profiles.iter().position(|p| p.file == l.file)?;
        Some((i, l.profile.name.clone()))
    }

    /// The Games dialog's edit (DESIGN.md "The Games dialog"): these profiles' links, each saved as any edit
    /// (Ctrl+Z on each), Off or On (the engine's switching follows, run.rs).
    pub fn set_links(
        &mut self,
        links: Vec<(usize, Vec<String>)>,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        for (i, patterns) in links {
            let l = self
                .profiles
                .get(i)
                .ok_or("that profile isn't in the profiles folder any more")?;
            let (file, mut profile) = (l.file.clone(), l.profile.clone());
            profile.executables = patterns;
            self.edit(&file, &profile, history, engine)?;
        }
        Ok(())
    }

    pub fn selected_file(&self) -> Option<PathBuf> {
        self.edited().ok().map(|l| l.file.clone())
    }

    /// An edit from the GUI: the whole profile, checked, written, and while On handed to the running
    /// engine. The version before goes to the undo history.
    pub fn edit(
        &mut self,
        file: &Path,
        profile: &Profile,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let before = self
            .profiles
            .iter()
            .find(|l| l.file == file)
            .ok_or("that profile isn't in the profiles folder any more")?
            .profile
            .clone();
        self.save(file, profile, engine)?;
        history.edited(file, before);
        Ok(())
    }

    /// "Use {parent}'s stack": `mode`'s own stack for `input` goes and the input inherits again, saved as any edit
    /// (Ctrl+Z undoes it).
    pub fn use_parent_stack(
        &mut self,
        mode: sidestick_core::profile::ModeId,
        input: sidestick_core::input::InputRef,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        profile
            .use_parent_stack(input, mode)
            .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
    }

    /// "Remove" on an input its device doesn't have any more (D11): its stacks go, in every mode, as one edit.
    pub fn remove_input(
        &mut self,
        input: sidestick_core::input::InputRef,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        if profile.remove_input(input) == 0 {
            return Ok(());
        }
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// The conditions editor closed: the zones it made that nothing reads go, as an edit when one does.
    pub fn drop_dead_zones(
        &mut self,
        names: &[String],
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        if !profile.drop_dead_zones(names) {
            return Ok(());
        }
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// "Add a zone here?" from the conditions editor: the zone built in the stack that drives the axis (Z12), on a
    /// copy, then checked and saved as any edit (Ctrl+Z).
    pub fn new_zone_here(
        &mut self,
        (mode, axis): (
            sidestick_core::profile::ModeId,
            sidestick_core::input::InputRef,
        ),
        name: &str,
        (low, high): (
            sidestick_core::travel::Travel,
            sidestick_core::travel::Travel,
        ),
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        profile
            .new_zone_here(mode, axis, name, low, high)
            .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// "Read Hard instead" in go / no-go (C16): the selected profile's conditions reading the gone zone `gone`
    /// read `zone`, saved as any edit (Ctrl+Z undoes it).
    pub fn read_instead(
        &mut self,
        gone: &str,
        zone: &str,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        if !profile.read_instead(gone, zone) {
            return Err(format!(
                "no condition reads \"{gone}\", or no zone \"{zone}\""
            ));
        }
        self.edit(&file, &profile, history, engine)
    }

    /// "Copy" (`copy`) or "New" on an inherited stack: the selected profile's `mode` gets its own stack
    /// for `input`, saved as any edit (Ctrl+Z undoes it).
    pub fn stack_here(
        &mut self,
        mode: sidestick_core::profile::ModeId,
        input: sidestick_core::input::InputRef,
        copy: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        if copy {
            profile.copy_inherited(input, mode).map(|_| ())
        } else {
            profile.new_stack_here(input, mode)
        }
        .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
    }

    /// One edit of one stack from the device view: made on a copy, then checked and saved as any edit.
    pub fn stack_edit(
        &mut self,
        at: sidestick_core::stack_edit::StackAt,
        edit: sidestick_core::stack_edit::StackEdit,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        use sidestick_core::stack_edit::StackEdit;
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        let conditions = matches!(edit, StackEdit::When { .. });
        let before = profile.clone();
        // A new output goes on the vJoy devices that are here (an existing one before a new one).
        let here = self.this_pc.vjoys(&self.bindings_read);
        (profile.edit_stack_here(at, edit, &here)).map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))?;
        // Conditions set in the editor: a zone nothing reads any more went with them (said, with Ctrl+Z to bring it
        // back), named with the axis it was on.
        use sidestick_core::notice::{DroppedZone, ZoneOn};
        let zones: Vec<DroppedZone> = (before.zones.iter().enumerate())
            .filter(|(_, z)| conditions && !profile.zones.iter().any(|n| n.id == z.id))
            .filter_map(|(i, z)| {
                let axis = before.stacks.iter().find_map(|s| {
                    s.actions.iter().find_map(|a| match &a.kind {
                        sidestick_core::profile::ActionKind::Zone(zone) if zone.zone == i => {
                            Some(s.input)
                        }
                        _ => None,
                    })
                })?;
                let merge = sidestick_core::profile::merge_of(axis)
                    .and_then(|m| before.merges.get(m))
                    .map(|m| &m.name);
                let stepped = sidestick_core::stepped::stepped_of(axis)
                    .and_then(|i| before.stepped.get(i))
                    .map(|a| &a.name);
                let on = match merge.or(stepped) {
                    Some(name) => ZoneOn::Made(name.clone()),
                    None => ZoneOn::Device(axis.device),
                };
                Some(DroppedZone {
                    name: z.name.clone(),
                    on,
                })
            })
            .collect();
        if !zones.is_empty() {
            engine.notice(sidestick_core::notice::Notice::ZonesDropped { zones });
        }
        Ok(())
    }

    /// A merge made, changed or undone from the device view (T8, T9): on a copy, then checked and saved as any
    /// edit (Ctrl+Z).
    pub fn merge_edit(
        &mut self,
        command: sidestick_gui::model::MergeCommand,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        use sidestick_gui::model::MergeCommand;
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        match command {
            MergeCommand::Create { spec, keep } => {
                let here = self.this_pc.vjoys(&self.bindings_read);
                profile.create_merge_here(spec, keep, &here).map(|_| ())
            }
            MergeCommand::Edit { index, spec } => profile.edit_merge(index, spec),
            MergeCommand::Unmerge(index) => profile.unmerge(index),
            MergeCommand::SetMerged { index, mode, on } => profile.set_merged(index, mode, on),
        }
        .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// An axis moved by steps made, changed or deleted from the device view (DESIGN.md "Encoder to axis"): as a merge.
    pub fn stepped_edit(
        &mut self,
        command: sidestick_gui::model::SteppedCommand,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        use sidestick_gui::model::SteppedCommand;
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        match command {
            SteppedCommand::Create(spec) => profile.create_stepped(spec).map(|_| ()),
            SteppedCommand::Edit { index, spec } => profile.edit_stepped(index, spec),
            SteppedCommand::Delete(index) => profile.delete_stepped(index),
            SteppedCommand::Set { index, mode, on } => profile.set_stepped(index, mode, on),
        }
        .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// An edit of the mode tree: on a copy, then checked and saved as any edit (Ctrl+Z).
    pub fn mode_edit(
        &mut self,
        command: sidestick_gui::model::ModeCommand,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        use sidestick_gui::model::ModeCommand;
        let loaded = self.edited()?;
        let (file, mut profile) = (loaded.file.clone(), loaded.profile.clone());
        match command {
            ModeCommand::Add {
                parent,
                after,
                name,
            } => {
                let name = profile.free_mode_name(&name);
                profile.add_mode(parent, after, &name).map(|_| ())
            }
            ModeCommand::Rename { mode, name } => profile.rename_mode(mode, &name),
            ModeCommand::Move { mode, parent } => profile.move_mode(mode, parent),
            ModeCommand::Start(mode) => profile.set_start_mode(mode),
            ModeCommand::Color { mode, color } => profile.set_mode_color(mode, color),
            ModeCommand::Delete(mode) => profile.delete_mode(mode).map(|_| ()),
            ModeCommand::AddGameState { name } => profile.add_game_state(&name).map(|_| ()),
            ModeCommand::MoveGameState { config, to } => profile.move_game_state(config, to),
            ModeCommand::Entry { config, was, entry } => {
                // The entry as it was opened, found by its content.
                let at = match was {
                    None => Ok(None),
                    Some(was) => (profile.find_game_state_entry(config, &was))
                        .map(Some)
                        .ok_or(sidestick_core::mode_edit::ModeError::NoSuchEntry),
                };
                at.and_then(|at| profile.set_game_state_entry(config, at, &entry))
            }
        }
        .map_err(|e| e.to_string())?;
        self.edit(&file, &profile, history, engine)
            .map_err(|e| crate::device_view::locate(&e, &profile, &self.bindings_read))
    }

    /// The bindings as last read (the LED canvas's writer while Off).
    pub fn bindings(&self) -> &sidestick_core::bindings::Bindings {
        &self.bindings_read
    }

    /// The LED canvas's edits (DESIGN.md "The LED canvas", 13). Where an LED sits and its name are the
    /// device's (the bindings file); its groups too, unless the selected profile has its own copy of them (then a
    /// group edit is the profile's). Deleting a device's group takes what uses it in every profile (G8), each
    /// saved as its own edit. Returns what changed, for the canvas's own Ctrl+Z.
    pub fn led_edit(
        &mut self,
        command: sidestick_gui::model::LedCommand,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<LedEdited, String> {
        use sidestick_core::led::LedState;
        use sidestick_core::profile::LedTarget;
        use sidestick_gui::model::LedCommand as C;
        use sidestick_gui::model::LedLayer;
        self.bindings_unchanged()?;
        // The device's own edits (places, names, its colors, its groups) need no profile: a new user sets up its LEDs
        // before making one.
        let loaded = self
            .edited()
            .ok()
            .map(|l| (l.file.clone(), l.profile.clone()));
        let device = command.device();
        let on_device = match &command {
            C::Place(_) | C::Name { .. } | C::NoLeds { .. } => true,
            C::Paint { layer, .. } => *layer == LedLayer::AllProfiles,
            C::OwnGroups { .. } => false,
            C::Group { copy, .. }
            | C::Ungroup { copy, .. }
            | C::RenameGroup { copy, .. }
            | C::DeleteGroup { copy, .. } => {
                if *copy && !loaded.as_ref().is_some_and(|(_, p)| p.owns_groups(device)) {
                    return Err("this profile has no copy of that device's groups any more".into());
                }
                !*copy
            }
        };
        let e = |e: sidestick_core::led_layout::LayoutError| e.to_string();
        if !on_device {
            let (file, before) = loaded.ok_or_else(|| "no profile selected".to_string())?;
            let mut profile = before.clone();
            match command {
                C::Group { leds, name, .. } => {
                    profile.group_leds(device, &leds, &name).map_err(e)?;
                }
                C::Ungroup { leds, .. } => profile.ungroup_leds(device, &leds),
                C::RenameGroup { id, name, .. } => {
                    profile.rename_group(device, id, &name).map_err(e)?
                }
                C::DeleteGroup { id, .. } => {
                    profile.forget_group(device, id);
                }
                C::OwnGroups { own: true, .. } => profile.own_groups(device),
                C::OwnGroups { own: false, .. } => {
                    let shared = (self.bindings_read.get(device))
                        .map(|b| b.led_groups.clone())
                        .unwrap_or_default();
                    profile.drop_own_groups(device, &shared);
                }
                C::Paint {
                    layer: LedLayer::Mode(mode),
                    targets,
                    color,
                } => {
                    for t in targets {
                        profile.set_mode_led(mode, t, color.map(LedState::Solid));
                    }
                }
                C::Place(_) | C::Name { .. } | C::NoLeds { .. } | C::Paint { .. } => {
                    unreachable!("a device edit")
                }
            }
            if profile == before {
                return Ok(LedEdited::Nothing);
            }
            self.edit(&file, &profile, history, engine)?;
            return Ok(LedEdited::Profile);
        }
        self.bindings_editable()?;
        let before = self.bindings_read.clone();
        let mut after = before.clone();
        let b = (after.devices.iter_mut())
            .find(|b| b.id == device)
            .ok_or("that device isn't bound any more")?;
        // The profiles that use the device's groups (no copy of their own).
        let users: Vec<(PathBuf, Profile)> = (self.profiles.iter())
            .filter(|l| !l.profile.owns_groups(device))
            .map(|l| (l.file.clone(), l.profile.clone()))
            .collect();
        let used = |id| users.iter().any(|(_, p)| p.group_uses(device, id).any());
        let mut deleted = None;
        match command {
            C::Place(moves) => {
                let moves: Vec<_> = moves.iter().map(|(l, at)| (l.led, *at)).collect();
                b.place_leds(&moves).map_err(e)?;
            }
            C::Name { led, name } => b.name_led(led.led, &name),
            C::NoLeds { no, .. } => b.no_leds = no,
            C::Group { leds, name, .. } => {
                b.group_leds(&leds, &name, used).map_err(e)?;
            }
            C::Ungroup { leds, .. } => b.ungroup_leds(&leds, used),
            C::RenameGroup { id, name, .. } => b.rename_group(id, &name).map_err(e)?,
            C::DeleteGroup { id, .. } => {
                b.delete_group(id).map_err(e)?;
                deleted = Some(id);
            }
            // The device's own colors: the device's baseline, an LED's own color or a device group's.
            C::Paint { targets, color, .. } => {
                for t in targets {
                    match (t, color) {
                        (LedTarget::Led(l), Some(c)) => {
                            b.leds.insert(l.led, c);
                        }
                        (LedTarget::Led(l), None) => {
                            b.leds.remove(&l.led);
                        }
                        (LedTarget::Group { id, .. }, Some(c)) => {
                            b.group_colors.insert(id, c);
                        }
                        (LedTarget::Group { id, .. }, None) => {
                            b.group_colors.remove(&id);
                        }
                        // The device's own colors name its LEDs and groups only.
                        (LedTarget::All | LedTarget::ThisKey(_), _) => {}
                    }
                }
            }
            C::OwnGroups { .. } => unreachable!("a profile edit"),
        }
        if after == before {
            return Ok(LedEdited::Nothing);
        }
        let mut files = Vec::new();
        // A device group deleted also rewrites the PC's LED presets and app signals naming it (G14, point 17): their
        // folders read before and after, for the canvas's Ctrl+Z (G17). The presets are written first (a profile
        // saved is read back with the presets on disk), and put back if what follows fails: nothing half done.
        let dirs = Self::group_files_dirs();
        let was = deleted.map(|_| crate::file_undo::snapshot(&dirs));
        let done = match deleted {
            Some(id) => self.forget_group_in_files(device, id, engine),
            None => Ok(()),
        }
        .and_then(|()| {
            if let Some(id) = deleted {
                for (file, mut p) in users {
                    if p.forget_group(device, id).any() {
                        self.edit(&file, &p, history, engine)?;
                        files.push(file);
                    }
                }
            }
            self.set_bindings(after, engine)
        });
        let written = was.map_or_else(Default::default, |was| {
            crate::file_undo::FilesStep::between(&was, &crate::file_undo::snapshot(&dirs))
        });
        if let Err(e) = done {
            if !written.is_empty() {
                let _ = self.group_files_back(&written, false, engine);
            }
            return Err(e);
        }
        // Home's Ctrl+Z reaches it too, once the canvas is closed (G19): one step in the profiles' history, on each
        // profile it edited, else on the selected one (unchanged), so the device's group and files still come back.
        if deleted.is_some() {
            if files.is_empty()
                && let Ok(l) = self.edited()
            {
                let (file, profile) = (l.file.clone(), l.profile.clone());
                history.edited(&file, profile);
                files.push(file);
            }
            history.device_step(crate::edits::DeviceStep {
                what: "this LED group's delete".into(),
                before: before.clone(),
                after: self.bindings_read.clone(),
                files: files.clone(),
                written: written.clone(),
            });
        }
        Ok(LedEdited::Device {
            before: Box::new(before),
            files,
            written,
        })
    }

    /// Where a device group's delete rewrites files outside the profiles (G17): the LED presets (and their
    /// `deleted\`), the app signals.
    fn group_files_dirs() -> [PathBuf; 3] {
        let leds = crate::presets::leds_dir();
        [leds.join("deleted"), leds, crate::presets::signals_dir()]
    }

    /// The canvas's Ctrl+Z / Ctrl+Y on those files (G17): as they were before the delete (`redo` false) or after,
    /// then read again (the engine gets the signals that changed). Before the profiles' own undo: a profile is read
    /// back with the presets on disk.
    /// Also a rename's parked archives ("Type a name", EDGE_CASES P20): home reads them again with the profiles, the bindings
    /// set after it changing this PC's names.
    pub fn group_files_back(
        &mut self,
        step: &crate::file_undo::FilesStep,
        redo: bool,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let done = step.apply(redo);
        self.presets = crate::presets::load().0;
        let signals = crate::presets::load_signals().0;
        if signals != self.signals {
            self.signals = signals;
            engine.new_led_signals(self.signals.clone());
        }
        done
    }

    /// A device's group deleted: the LED presets and app signals naming it lose it (G14, point 17).
    fn forget_group_in_files(
        &mut self,
        device: DeviceId,
        id: sidestick_core::profile::ItemId,
        engine: &EngineSide,
    ) -> Result<(), String> {
        self.forget_group_in_led_presets(device, id)?;
        // A signal left naming nothing is its default again.
        let changed = self.signals.forget_group(device, id);
        for (signal, lines) in &changed {
            crate::presets::save_signal(*signal, lines.as_deref())?;
        }
        if !changed.is_empty() {
            engine.new_led_signals(self.signals.clone());
        }
        Ok(())
    }

    /// A device's group deleted: each LED preset naming it loses it (its file rewritten), one naming nothing any more
    /// goes to `deleted` (its buttons lose that action, as G14 says). In the canvas's Ctrl+Z through
    /// [`Self::group_files_back`] (G17).
    fn forget_group_in_led_presets(
        &mut self,
        device: DeviceId,
        id: sidestick_core::profile::ItemId,
    ) -> Result<(), String> {
        let presets: Vec<LedPreset> = self.presets.leds.iter().cloned().collect();
        for mut p in presets {
            let before = p.clone();
            let empty = p.forget_group(device, id);
            if p == before {
                continue;
            }
            let Some(file) = crate::presets::file_of::<LedPreset>(p.id) else {
                continue;
            };
            if empty {
                crate::presets::archive::<LedPreset>(&file)?;
            } else {
                self.write_preset_file(&file, &p)?;
            }
        }
        self.presets = crate::presets::load().0;
        Ok(())
    }

    /// Refused while `bindings.toml` didn't load (its empty copy would go over the file).
    /// New devices bound on sight (or a new user's sticks would have no card): every device of the listing that matches
    /// no binding gets an ID and its card, named after itself, so the doctor's "Need setup" lists it. One that looks
    /// like a known device changed ("maybe") waits for the user, as with `bind`. Off only (the caller scans only then);
    /// written as `bindings.toml` is now.
    /// **Another unit of a model** (EDGE_CASES H4) takes the one offline place of that model (its mappings and LEDs),
    /// with its own calibration if it was used here before; several such places: no guess, a card of its own. Either
    /// way a quiet note says so.
    fn bind_on_sight(&mut self, engine: &EngineSide, scan: &mut crate::bindings::Scan) {
        let new: Vec<usize> = (scan.status.iter().enumerate())
            .filter(|(_, s)| matches!(s, Status::New))
            .map(|(i, _)| i)
            .collect();
        if new.is_empty() || self.bindings_editable().is_err() {
            return;
        }
        let mut offline = scan.offline();
        let mut notes = Vec::new();
        for i in new {
            let device = &scan.devices[i];
            let fingerprint = device.fingerprint();
            let place =
                sidestick_core::bindings::takes_place(&scan.bindings, &offline, &fingerprint);
            let id = match place {
                Some(id) => {
                    scan.bindings.rebind(id, fingerprint);
                    offline.retain(|&o| o != id);
                    id
                }
                None => scan.bindings.add(device.name.clone(), fingerprint),
            };
            let restored = (scan.bindings.get(id)).is_some_and(|b| !b.calibration.is_empty());
            scan.status[i] = Status::Bound(id);
            crate::session_log::note(&match place {
                Some(_) => format!(
                    "devices: {} took the place of {} ({id}), {}",
                    device.name,
                    scan.label(id),
                    if restored {
                        "its calibration from before"
                    } else {
                        "to calibrate"
                    }
                ),
                None if restored => {
                    format!(
                        "devices: {} bound on sight ({id}), its calibration from before",
                        device.name
                    )
                }
                None => format!("devices: {} bound on sight ({id})", device.name),
            });
            if place.is_some() || restored {
                notes.push(sidestick_core::notice::Notice::DeviceUnit {
                    device: id,
                    took_place: place.is_some(),
                    restored,
                });
            }
        }
        // A pad bound now gets its LEDs placed now, not at the next start.
        crate::bindings::place_fixed(&mut scan.bindings);
        if let Err(e) = crate::bindings::save(&self.bindings, &scan.bindings) {
            crate::session_log::note(&format!("devices: new ones not bound: {e}"));
            return;
        }
        for n in notes {
            engine.notice(n);
        }
        let file = self.bindings.clone();
        self.own_write(&file);
        self.bindings_read = scan.bindings.clone();
    }

    /// "Remove this device…" (H26): what it would do, from the files as they are now.
    /// Whether a bound device was plugged in at the last scan.
    pub fn plugged(&self, device: DeviceId) -> bool {
        self.online.contains(&device)
    }

    pub fn forget_plan(&self, device: DeviceId) -> Result<crate::forget::Plan, String> {
        self.bindings_editable()?;
        let plugged = self.online.contains(&device);
        crate::forget::plan(&profiles::app_dir(), &self.bindings, device, plugged)
    }

    /// Its Delete, Off only: worked out again; the same as `shown` (the dialog's), done. Otherwise the new plan's view,
    /// to ask again. Every profile's undo history goes: an older profile or bindings would bring it back.
    pub fn forget(
        &mut self,
        shown: &sidestick_gui::model::ForgetView,
        history: &mut crate::edits::History,
    ) -> Result<Forgot, String> {
        let plan = self.forget_plan(shown.device)?;
        if plan.view() != shown {
            return Ok(Forgot::Changed(plan.view().clone()));
        }
        if !shown.unread.is_empty() {
            return Err(format!("not readable now: {}", shown.unread.join(", ")));
        }
        if shown.plugged {
            return Err("it's plugged in: unplug it first".into());
        }
        let stamp = crate::crash::stamp();
        let copy = crate::forget::apply(
            &profiles::app_dir(),
            &plan,
            &stamp,
            &mut crate::forget::rewrite,
            &mut crate::forget::Kept::default(),
        )?;
        history.clear();
        crate::session_log::note(&format!(
            "devices: {} removed for good, its safety copy in {}",
            shown.name,
            copy.display()
        ));
        // Read afresh, the bindings with the profiles.
        self.bindings_read = crate::bindings::load(&self.bindings)?;
        self.failed = None;
        Ok(Forgot::Done(copy))
    }

    pub fn bindings_editable(&self) -> Result<(), String> {
        match &self.bindings_unread {
            Some(e) => Err(format!(
                "bindings.toml didn't load, so it isn't written: {e}"
            )),
            None => Ok(()),
        }
    }

    /// A device's setup applied (DESIGN.md "The doctor" point 9, step 4; Off only, H13): its axes' calibration put in
    /// `bindings.toml` **as the file is now** (a hand edit or a fingerprint refresh meanwhile kept, as
    /// `refresh_fingerprint` does), then read from now on.
    pub fn set_calibration(
        &mut self,
        device: DeviceId,
        calibration: sidestick_core::calibration::DeviceCalibration,
    ) -> Result<(), String> {
        self.edit_binding(device, |b| b.calibration = calibration.clone())
    }

    /// "Buzz on each key": followed at once, On too.
    pub fn set_buzz(&mut self, device: DeviceId, on: bool) -> Result<(), String> {
        self.edit_binding(device, |b| b.buzz = on)?;
        // A file edited by hand meanwhile isn't read again yet.
        let mut now = self.bindings_read.clone();
        for b in now.devices.iter_mut().filter(|b| b.id == device) {
            b.buzz = on;
        }
        crate::screens::set_buzz(&now);
        Ok(())
    }

    /// "Ignore this device" ticked or taken back on its card (H14), Off only.
    pub fn set_not_used(&mut self, device: DeviceId, not_used: bool) -> Result<(), String> {
        self.edit_binding(device, |b| b.not_used = not_used)
    }

    /// The device's file: an issue's switch moved or "Ignore its health" (DESIGN.md "Live health, its first case",
    /// points 4 and 5), Off only: written in `health.toml`, read by the next Switch on.
    pub fn set_health(
        &self,
        device: DeviceId,
        change: impl FnOnce(&mut sidestick_doctor::health::UnitHealth, &str),
    ) -> Result<(), String> {
        let key = crate::health::key_of(&self.bindings_read, device).ok_or_else(|| {
            "this device isn't bound: nothing to keep its health under".to_string()
        })?;
        let now = crate::checkup::now();
        // Its time, not only its date: the history sorts it among that day's sessions.
        crate::health::update(|h| change(h.units.entry(key).or_default(), &now));
        Ok(())
    }

    /// "Tell them apart" opening on `device`'s twins (DESIGN.md "Identical devices", point 1), from the device map's
    /// snapshot: the cards in the listing's order, a twin on a new port paired with the one away. Also the devices the
    /// finder opens for the window ([`crate::finder::also_open`]): those twins, not bound, each under its card's ID.
    /// None: no twin bound with it, or none plugged in.
    pub fn tell_apart_view(
        &self,
        device: DeviceId,
        opened: u32,
    ) -> Option<(
        sidestick_gui::model::TellApartView,
        Vec<(DeviceId, sidestick_input::DeviceInfo)>,
    )> {
        use sidestick_core::tell_apart::{Naming, cards, same_model, twins_of};
        let bindings = &self.bindings_read;
        let twins = twins_of(bindings, device);
        let me = bindings.get(device)?;
        if twins.len() < 2 {
            return None;
        }
        let map = crate::device_map::current();
        let bound_at = |instance: &str| {
            (map.map.iter())
                .find(|(id, e)| e.reading.instance == instance && twins.contains(id))
                .map(|(id, _)| id)
        };
        type Listed<'a> = (
            Option<DeviceId>,
            sidestick_core::bindings::Fingerprint,
            &'a sidestick_input::DeviceInfo,
        );
        let listed: Vec<Listed> = (map.listed.iter())
            .map(|d| (d, d.fingerprint()))
            .filter(|(_, f)| same_model(&me.fingerprint, f))
            .map(|(d, f)| (bound_at(&d.instance), f, d))
            .collect();
        let pairs: Vec<_> = listed.iter().map(|(id, f, _)| (*id, f.clone())).collect();
        let cards = cards(&twins, &pairs);
        if cards.is_empty() {
            return None;
        }
        // The twins on a new port: the finder reads them under their card's ID while the window is open.
        let extra = (listed.iter())
            .filter(|(id, _, _)| id.is_none())
            .filter_map(|(_, f, d)| {
                let card = cards.iter().find(|c| c.fingerprint == *f)?;
                Some((card.hardware, (*d).clone()))
            })
            .collect();
        let colors = (twins.iter())
            .map(|&id| (id, crate::bindings::color(bindings, id)))
            .collect();
        let view = sidestick_gui::model::TellApartView {
            opened,
            product: me.fingerprint.name.clone(),
            naming: Naming::new(bindings, &twins, cards),
            colors,
        };
        Some((view, extra))
    }

    /// "Tell them apart"'s Done (Off only, D19): `bindings.toml` first, onto the file as it is now (refused, nothing
    /// written, when a twin changed since the window opened); once it's saved, the checkup baseline and health under
    /// `Place` follow the hardware. Either of those failing is said (the session log and a notice), never silent; the
    /// naming stands.
    pub fn tell_apart_done(
        &mut self,
        plan: &sidestick_core::tell_apart::Plan,
        engine: &EngineSide,
    ) -> Result<(), String> {
        self.bindings_editable()?;
        let file = self.bindings.clone();
        let by_hand = self.changed_on_disk(&file);
        let mut now = crate::bindings::load(&self.bindings)?;
        if plan.is_empty(&now) {
            return Ok(());
        }
        plan.apply(&mut now)?;
        crate::bindings::save(&self.bindings, &now)?;
        if !by_hand {
            self.own_write(&file);
            self.bindings_read = now.clone();
        }
        let takes = plan.takes();
        let label = |id: &DeviceId| now.get(*id).map_or("?", |b| b.label.as_str());
        let said: Vec<String> = (takes.iter())
            .map(|(role, hardware)| format!("{} reads {hardware}", label(role)))
            .collect();
        crate::session_log::note(&match said.is_empty() {
            true => "devices: twins named, none moved".to_string(),
            false => format!("devices: twins told apart: {}", said.join(", ")),
        });
        if takes.is_empty() {
            return Ok(());
        }
        let name = |p: PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned());
        let moved = [
            (
                name(crate::checkup::path()),
                crate::checkup::try_update(|k| k.permute_places(&takes)),
            ),
            (
                name(crate::health::path()),
                crate::health::try_update(|h| h.permute_places(&takes)),
            ),
        ];
        for (file, result) in moved {
            let file = file.unwrap_or_default();
            if let Err(error) = result {
                crate::session_log::note(&format!(
                    "devices: twins told apart, but {file} not updated: {error}"
                ));
                engine.notice(sidestick_core::notice::Notice::TwinsNotMoved { file, error });
            }
        }
        Ok(())
    }

    /// Whether the pick on a device in "Which device is this?" can be taken back from its cog, and which words say it. A new
    /// one only while nothing is set up on it here or in any profile, parked stacks and LED presets included.
    fn take_back_of(
        &self,
        b: &sidestick_core::bindings::Binding,
        plugged: &[sidestick_core::bindings::Fingerprint],
    ) -> Option<sidestick_gui::model::TakeBack> {
        use sidestick_core::which_device::Pick;
        let back = match b.pick.as_ref()? {
            Pick::Known(_) => sidestick_gui::model::TakeBack::Known,
            Pick::New if self.nothing_on(b) => sidestick_gui::model::TakeBack::New,
            Pick::New => return None,
        };
        (self.bindings_read.can_take_back(b.id, plugged)).then_some(back)
    }

    /// Nothing set up on a device: not on it, not in a profile, its parked stacks or an LED preset.
    fn nothing_on(&self, b: &sidestick_core::bindings::Binding) -> bool {
        let f = &b.fingerprint;
        let ours = sidestick_output::brand::fixed_layout(f.vid, f.pid).is_some_and(|places| {
            places.len() == b.led_layout.len()
                && places.iter().all(|(led, at)| {
                    (b.led_layout.get(led)).is_some_and(|p| p.name.is_none() && p.at == Some(*at))
                })
        });
        let in_a_profile = (self.profiles.iter()).any(|l| {
            l.profile.members().contains(&b.id) || park::read_elsewhere(&l.profile, b.id) > 0
        });
        let parked = (self.archives.values()).any(|a| a.get(b.id).is_some());
        let in_a_preset = (self.presets.leds.iter()).any(|p| {
            (p.lines.iter().chain(&p.off))
                .flat_map(sidestick_core::profile::LedLine::targets)
                .any(|t| t.device() == Some(b.id))
        });
        b.untouched(ours) && !in_a_profile && !parked && !in_a_preset
    }

    /// "Which device is this?" opening on what may be `device`, from the device map's snapshot, and the devices the finder
    /// reads for it ([`crate::finder::also_open`]), each under an ID of its own. None: nothing plugged in may be it.
    pub fn which_device_view(
        &self,
        map: &Snapshot,
        device: DeviceId,
        opened: u32,
    ) -> Option<WhichDeviceOpened> {
        self.which_device_where(map, opened, |ask, _| ask.known.contains(&device))
    }

    /// The same, on one plugged-in device (a new one just taken back: it has no card any more).
    fn which_device_plugged(
        &self,
        map: &Snapshot,
        plugged: &sidestick_core::bindings::Fingerprint,
        opened: u32,
    ) -> Option<WhichDeviceOpened> {
        self.which_device_where(map, opened, |_, f| f == plugged)
    }

    fn which_device_where(
        &self,
        map: &Snapshot,
        opened: u32,
        about: impl Fn(
            &sidestick_core::which_device::Ask,
            &sidestick_core::bindings::Fingerprint,
        ) -> bool,
    ) -> Option<WhichDeviceOpened> {
        use sidestick_core::which_device::{differs, doubts, mappings_lost};
        use sidestick_gui::model::{KnownDevice, WhichDevice, WhichDeviceView};
        let bindings = &self.bindings_read;
        let plugged: Vec<_> = (map.listed.iter())
            .map(sidestick_input::DeviceInfo::fingerprint)
            .collect();
        let (mut devices, mut read) = (Vec::new(), Vec::new());
        for ask in doubts(bindings, &plugged).asks {
            let f = &plugged[ask.listed];
            if !about(&ask, f) {
                continue;
            }
            let hardware = DeviceId(uuid::Uuid::new_v4());
            let known = (ask.known.iter())
                .filter_map(|&id| bindings.get(id))
                .map(|b| KnownDevice {
                    id: b.id,
                    label: b.label.clone(),
                    color: crate::bindings::color(bindings, b.id),
                    differs: differs(&b.fingerprint, f),
                    lost: (self.profiles.iter())
                        .map(|l| mappings_lost(&l.profile, b.id, &b.fingerprint, f))
                        .sum(),
                })
                .collect();
            read.push((hardware, map.listed[ask.listed].clone()));
            devices.push(WhichDevice {
                hardware,
                fingerprint: f.clone(),
                known,
                new_color: bindings.free_color(),
            });
        }
        (!devices.is_empty()).then_some((WhichDeviceView { opened, devices }, read))
    }

    /// "Which device is this?"'s Done (Off only), onto `bindings.toml` as it is now: the plugged-in device is `known`, or a new
    /// one. Refused, nothing written, when it isn't in doubt any more (unplugged, or the bindings changed since).
    pub fn which_device_done(
        &mut self,
        map: &Snapshot,
        plugged: &sidestick_core::bindings::Fingerprint,
        known: Option<DeviceId>,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let listed: Vec<_> = (map.listed.iter())
            .map(sidestick_input::DeviceInfo::fingerprint)
            .collect();
        self.pick_edit(engine, |now| {
            let doubts = sidestick_core::which_device::doubts(now, &listed);
            let ask = (doubts.asks.iter())
                .find(|a| listed[a.listed] == *plugged)
                .filter(|a| known.is_none_or(|id| a.known.contains(&id)))
                .ok_or("the devices changed since the window opened")?;
            debug_assert!(!ask.known.is_empty());
            let id = match known {
                Some(id) => {
                    now.confirm(id, plugged.clone());
                    id
                }
                None => now.add_picked(plugged.name.clone(), plugged.clone()),
            };
            // A pad gets its LEDs placed now, as one bound on sight.
            crate::bindings::place_fixed(now);
            Ok((
                id,
                match known {
                    Some(_) => "confirmed: the one plugged in is",
                    None => "picked as a new device:",
                },
            ))
        })
    }

    /// "Not this device…" and "Not a new device…" (Off only): the pick undone, onto the file as it is now, then the window to ask
    /// again (none when there's nothing left to ask: a new one that has to be the one we know, D39).
    pub fn take_back_pick(
        &mut self,
        map: &Snapshot,
        device: DeviceId,
        opened: u32,
        engine: &EngineSide,
    ) -> Result<Option<WhichDeviceOpened>, String> {
        use sidestick_core::which_device::Pick;
        let gone = || "this pick can't be taken back any more".to_string();
        let b = self.bindings_read.get(device).ok_or_else(gone)?;
        let plugged = b.fingerprint.clone();
        let new = b.pick == Some(Pick::New);
        if new {
            // Looked at in the files too, those home couldn't read among them: nothing of the user's goes with it.
            let plan = self.forget_plan(device)?;
            let view = plan.view();
            let clean = view.profiles.is_empty()
                && view.parked == 0
                && view.presets.is_empty()
                && view.unread.is_empty();
            if !clean || !self.nothing_on(b) {
                return Err(
                    "something is set up on it now: \"Remove this device…\" takes it out".into(),
                );
            }
        }
        self.pick_edit(engine, |now| match now.take_back(device) {
            true => Ok((device, "pick taken back:")),
            false => Err(gone()),
        })?;
        Ok(match new {
            true => self.which_device_plugged(map, &plugged, opened),
            false => self.which_device_view(map, device, opened),
        })
    }

    /// One change of "Which device is this?" to `bindings.toml`, onto the file as it is now. The device's checkup baseline and
    /// health follow it when its serial or vendor ID changed: what they're kept under. `change` gives the device and what the
    /// session log says of it.
    fn pick_edit(
        &mut self,
        engine: &EngineSide,
        change: impl FnOnce(
            &mut sidestick_core::bindings::Bindings,
        ) -> Result<(DeviceId, &'static str), String>,
    ) -> Result<(), String> {
        self.bindings_editable()?;
        let file = self.bindings.clone();
        let by_hand = self.changed_on_disk(&file);
        let before = crate::bindings::load(&self.bindings)?;
        let mut now = before.clone();
        let (id, said) = change(&mut now)?;
        crate::bindings::save(&self.bindings, &now)?;
        let label = (now.get(id).or_else(|| before.get(id))).map_or("?", |b| b.label.as_str());
        crate::session_log::note(&format!("devices: {said} {label} ({id})"));
        let keys = (
            crate::checkup::key_of(&before, id),
            crate::checkup::key_of(&now, id),
        );
        if !by_hand {
            self.own_write(&file);
            self.bindings_read = now;
        }
        let (Some(from), Some(to)) = keys else {
            return Ok(());
        };
        if from == to {
            return Ok(());
        }
        use sidestick_doctor::checkup::move_key;
        let moved = [
            (
                crate::checkup::path(),
                crate::checkup::try_update(|k| move_key(&mut k.baselines, &from, &to)),
            ),
            (
                crate::health::path(),
                crate::health::try_update(|h| move_key(&mut h.units, &from, &to)),
            ),
        ];
        for (path, result) in moved {
            if let Err(error) = result {
                let file = (path.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                crate::session_log::note(&format!(
                    "devices: the pick is saved, but {file} not updated: {error}"
                ));
                engine.notice(sidestick_core::notice::Notice::TwinsNotMoved { file, error });
            }
        }
        Ok(())
    }

    /// "Rename…" (DESIGN.md "Device identity", Label): the rule is the core's, onto the file as it is now, On or Off (the
    /// engine's own writes only refresh a fingerprint, the name stays).
    pub fn rename_device(&mut self, device: DeviceId, name: &str) -> Result<(), String> {
        use sidestick_core::bindings::RenameError;
        self.bindings_editable()?;
        let file = self.bindings.clone();
        let by_hand = self.changed_on_disk(&file);
        let mut now = crate::bindings::load(&self.bindings)?;
        let old = now.get(device).map(|b| b.label.clone()).unwrap_or_default();
        now.rename(device, name).map_err(|e| match e {
            RenameError::Taken(other) => format!("another device is already called \"{other}\""),
            RenameError::TooLong => format!(
                "a name is {} letters at most",
                sidestick_core::bindings::MAX_LABEL
            ),
            RenameError::Gone => "this device isn't bound any more".to_string(),
        })?;
        crate::bindings::save(&self.bindings, &now)?;
        // Both names in the log: the running engine's messages keep the old one until the next Switch on (D29).
        let new = now.get(device).map(|b| b.label.clone()).unwrap_or_default();
        crate::session_log::note(&format!("devices: \"{old}\" renamed \"{new}\" ({device})"));
        if !by_hand {
            self.own_write(&file);
            self.bindings_read = now;
        }
        Ok(())
    }

    /// One device's binding edited and saved, onto the file as it is now (Off only, but for its color).
    /// Each add-on's list in its own order: home's copies number game inputs by it ([`profiles::load_seeded`]).
    fn seeds(&self) -> Vec<GameInputs> {
        (self.addons_found.addons.iter())
            .map(|a| crate::addons::seed(&a.file, &self.bindings_read))
            .collect()
    }

    /// This PC's names of the user's for an add-on ("Type a name"), numbered after its own.
    fn typed_of(&self, signature: &str) -> &[sidestick_core::game::typed::TypedName] {
        (self.bindings_read.addon_typed.get(signature)).map_or(&[], Vec::as_slice)
    }

    /// The add-ons found again: a list changed, home's copies are read again (their numbers follow it).
    fn set_addons_found(&mut self, found: crate::addons::Found) {
        let before = self.seeds();
        self.addons_found = found;
        self.look_at_catalogues();
        if self.seeds() != before {
            self.stamp = None;
        }
    }

    /// The add-ons folder as home read it last: the engine takes it at Switch on (one numbering).
    pub fn addons_found(&self) -> &crate::addons::Found {
        &self.addons_found
    }

    /// How many profiles use this add-on.
    pub fn addon_used(&self, signature: &str) -> usize {
        let device = DeviceId::game(signature);
        (self.profiles.iter())
            .filter(|l| l.profile.has_addon(device))
            .count()
    }

    /// The add-ons folder changed (a folder deleted from the doctor): read again now, not at the next device scan.
    pub fn addons_changed(&mut self) {
        self.set_addons_found(crate::addons::found());
        self.give_addon_colors();
    }

    /// Each add-on in the folder gets a color the first time it's seen, as a bound device does, kept in bindings.toml by
    /// its signature. Written as the file is now.
    fn give_addon_colors(&mut self) {
        let new = |b: &sidestick_core::bindings::Bindings| {
            (self.addons_found.addons.iter()).any(|a| !b.addons.contains_key(&a.file.signature))
        };
        if !new(&self.bindings_read) || self.bindings_editable().is_err() {
            return;
        }
        let file = self.bindings.clone();
        let by_hand = self.changed_on_disk(&file);
        let Ok(mut now) = crate::bindings::load(&self.bindings) else {
            return;
        };
        for a in &self.addons_found.addons {
            now.addon_color(&a.file.signature);
        }
        if let Err(e) = crate::bindings::save(&self.bindings, &now) {
            crate::session_log::quiet(&format!("add-ons: their colors not saved: {e}"));
            return;
        }
        if !by_hand {
            self.own_write(&file);
        }
        self.bindings_read.addons = now.addons;
    }

    /// "Find it…" picked a file for `device`'s add-on: its old failure isn't kept again before it starts afresh.
    pub fn addon_picked(&mut self, device: DeviceId) {
        if let Some(a) = self.addons_found.addons.iter().find(|a| a.device == device) {
            self.picked.insert(a.file.signature.clone());
        }
    }

    /// An add-on's signature, by its card's device.
    pub fn addon_signature(&self, device: DeviceId) -> Option<String> {
        (self.addons_found.addons.iter())
            .find(|a| a.device == device)
            .map(|a| a.file.signature.clone())
    }

    /// The file name an add-on needs (`[needs]`: "SimConnect.dll") and its signature, by its card's device.
    pub fn addon_needs(&self, device: DeviceId) -> Option<(String, String)> {
        let a = self
            .addons_found
            .addons
            .iter()
            .find(|a| a.device == device)?;
        Some((
            a.file.needs.as_ref()?.file.clone(),
            a.file.signature.clone(),
        ))
    }

    /// An add-on's look (the cog's Color… and Rename…, 3b) or its pick ("Find it…"), by its signature in `bindings.toml`,
    /// On or Off as a device's: onto the file as it is now. None: `device` isn't one of the folder's add-ons.
    pub fn edit_addon(
        &mut self,
        device: DeviceId,
        edit: impl FnOnce(&mut sidestick_core::bindings::Bindings, &str) -> Result<(), String>,
    ) -> Option<Result<(), String>> {
        let signature = (self.addons_found.addons.iter())
            .find(|a| a.device == device)?
            .file
            .signature
            .clone();
        Some(self.edit_addon_by(&signature, edit))
    }

    fn edit_addon_by(
        &mut self,
        signature: &str,
        edit: impl FnOnce(&mut sidestick_core::bindings::Bindings, &str) -> Result<(), String>,
    ) -> Result<(), String> {
        self.bindings_editable()?;
        let file = self.bindings.clone();
        let by_hand = self.changed_on_disk(&file);
        let mut now = crate::bindings::load(&self.bindings)?;
        edit(&mut now, signature)?;
        crate::bindings::save(&self.bindings, &now)?;
        if !by_hand {
            self.own_write(&file);
            // This PC's names of the user's changed (the form's Add, the bin, "Add it"): home's copies are read again with
            // them, their numbers following the seeds (as `set_bindings` does for a rename).
            if now.addon_typed != self.bindings_read.addon_typed
                || now.addon_controls != self.bindings_read.addon_controls
                || now.addon_values != self.bindings_read.addon_values
            {
                self.stamp = None;
            }
            self.bindings_read.addons = now.addons;
            self.bindings_read.addon_labels = now.addon_labels;
            self.bindings_read.addon_needs = now.addon_needs;
            self.bindings_read.addon_last = now.addon_last;
            self.bindings_read.addon_typed = now.addon_typed;
            self.bindings_read.addon_typed_kept = now.addon_typed_kept;
            self.bindings_read.addon_controls = now.addon_controls;
            self.bindings_read.addon_values = now.addon_values;
            self.bindings_read.addon_values_kept = now.addon_values_kept;
            self.look_at_picks();
        }
        Ok(())
    }

    /// "Type a name" on `device`'s view, when it is an add-on taking names of the user's: this PC's names, the profile's
    /// copies this PC lacks, the tables that can't be read, the form's words (IDEAS.md "Type a name", points 5, 7, 8).
    fn typed_view(
        &self,
        device: DeviceId,
        profile: Option<&Profile>,
    ) -> Option<sidestick_gui::model::TypedView> {
        use sidestick_gui::model::{KeptLine, TypedLine, TypedView};
        let a =
            (self.addons_found.addons.iter()).find(|a| a.device == device && a.file.typed_names)?;
        let signature = a.file.signature.as_str();
        // The readings: the commands are the controls catalogue's.
        let here: Vec<_> = (self.typed_of(signature).iter())
            .filter(|t| !t.kind.is_command())
            .collect();
        let mut names: Vec<TypedLine> = (here.iter())
            .map(|&def| TypedLine {
                def: def.clone(),
                here: true,
                read_by: self.typed_read_by(signature, &def.name),
            })
            .collect();
        // The profile's own copies of names this PC lacks (a shared profile): orange, "Add it" (point 5).
        let copies = (profile.into_iter())
            .flat_map(|p| p.games.iter().filter(|g| g.device == device))
            .flat_map(|g| g.typed.iter())
            .filter(|t| !t.here && !t.def.kind.is_command());
        for t in copies {
            if !names.iter().any(|n| n.def.name == t.def.name) {
                names.push(TypedLine {
                    def: t.def.clone(),
                    here: false,
                    read_by: Vec::new(),
                });
            }
        }
        let kept = (self
            .bindings_read
            .addon_typed_kept
            .get(signature)
            .into_iter()
            .flatten())
        .map(|k| KeptLine {
            at: k.at,
            name: kept_name(&k.text),
        })
        .collect();
        Some(TypedView {
            game: a.file.short.clone().unwrap_or_else(|| a.file.game.clone()),
            names,
            kept,
            form: a.file.typed_form.clone(),
            full: here.len() >= sidestick_core::game::typed::MAX_TYPED,
            outcome: self.typed_outcome.clone(),
            catalogue: a.dir.as_deref().and_then(|dir| self.catalogue(dir)),
        })
    }

    /// The catalogue in an add-on's folder ([`sidestick_core::game::catalogue`]), read once.
    fn catalogue(
        &self,
        dir: &Path,
    ) -> Option<std::sync::Arc<sidestick_core::game::catalogue::Catalogue>> {
        use sidestick_core::game::catalogue::{Catalogue, FILE};
        let mut catalogues = self.catalogues.borrow_mut();
        // Read once per folder: each frame after, a lookup without a path copied.
        if let Some(read) = catalogues.get(dir) {
            return read.clone();
        }
        let read = catalogues.entry(dir.to_path_buf()).or_insert_with(|| {
            let path = dir.join(FILE);
            let text = std::fs::read_to_string(&path).ok()?;
            match Catalogue::parse(&text) {
                Ok(c) => Some(std::sync::Arc::new(c)),
                Err(why) => {
                    crate::session_log::note(&format!("{}: can't read it: {why}", path.display()));
                    None
                }
            }
        });
        read.clone()
    }

    /// The form's Add, or "Add it" on a profile's copy: `bindings.toml` gets the name (the add-on told at once while On: it
    /// watches the file). Refused with its problems, nothing written. Ctrl+Z on home takes it away again.
    pub fn add_typed(
        &mut self,
        device: DeviceId,
        def: sidestick_core::game::typed::TypedName,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), sidestick_gui::model::TypedRefusal> {
        use sidestick_gui::model::TypedRefusal;
        if !(self.addons_found.addons.iter()).any(|a| a.device == device) {
            return Err(TypedRefusal::AddonGone);
        }
        let mut problems = None;
        self.typed_step(
            device,
            "adding this name",
            history,
            engine,
            |b, own| match b.put_typed(own, def, None) {
                Ok(()) => true,
                Err(p) => {
                    problems = Some(p);
                    false
                }
            },
        )
        .map_err(TypedRefusal::Failed)?;
        problems.map_or(Ok(()), |p| Err(TypedRefusal::Problems(p)))
    }

    /// The bin on one of the user's names: gone from `bindings.toml` (the add-on forgets it at once while On); the profiles
    /// reading it show it missing, orange (the question said so first). Ctrl+Z on home puts it back.
    pub fn remove_typed(
        &mut self,
        device: DeviceId,
        name: &str,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        self.typed_step(device, "removing this name", history, engine, |b, own| {
            b.remove_typed(&own.signature, name)
        })
    }

    /// The bin on a table that can't be read, by its place among the add-on's tables: the ones after it move up one.
    /// Ctrl+Z on home puts it back.
    pub fn remove_kept_typed(
        &mut self,
        device: DeviceId,
        at: usize,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        self.typed_step(device, "removing that table", history, engine, |b, own| {
            let s = own.signature.as_str();
            let Some(list) = b.addon_typed_kept.get_mut(s) else {
                return false;
            };
            let before = list.len();
            list.retain(|k| k.at != at);
            for k in list.iter_mut().filter(|k| k.at > at) {
                k.at -= 1;
            }
            let removed = list.len() != before;
            if list.is_empty() {
                b.addon_typed_kept.remove(s);
            }
            removed
        })
    }

    /// A change of this PC's names of the user's ("Type a name": Add, "Add it", the bins) as one step of home's Ctrl+Z,
    /// as a rename's: `bindings.toml` as it is now, `edit` saying whether it changed anything, written, the add-on told
    /// at once while On (it watches the file). The step sits on the selected profile, unchanged, so a Ctrl+Z on home
    /// reaches it.
    fn typed_step(
        &mut self,
        device: DeviceId,
        what: &str,
        history: &mut History,
        engine: &EngineSide,
        edit: impl FnOnce(
            &mut sidestick_core::bindings::Bindings,
            &sidestick_core::game::addon::AddonFile,
        ) -> bool,
    ) -> Result<(), String> {
        self.bindings_editable()?;
        let own = (self.addons_found.addons.iter())
            .find(|a| a.device == device)
            .map(|a| a.file.clone())
            .ok_or("that add-on isn't in the add-ons folder any more")?;
        let before = crate::bindings::load(&self.bindings)?;
        let mut after = before.clone();
        if !edit(&mut after, &own) || after == before {
            return Ok(());
        }
        self.bindings_step(what, before, after, history, engine)
            .map(|_| ())
    }

    /// `after` written over `before` as one step of Ctrl+Z, on the selected profile (unchanged): its file, None with no
    /// profile at all (nothing to undo then).
    fn bindings_step(
        &mut self,
        what: &str,
        before: sidestick_core::bindings::Bindings,
        after: sidestick_core::bindings::Bindings,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<Option<PathBuf>, String> {
        self.set_bindings(after.clone(), engine)?;
        let Ok(l) = self.edited() else {
            return Ok(None);
        };
        let (file, profile) = (l.file.clone(), l.profile.clone());
        history.edited(&file, profile);
        history.device_step(crate::edits::DeviceStep {
            what: what.into(),
            before,
            after,
            files: vec![file.clone()],
            written: Default::default(),
        });
        Ok(Some(file))
    }

    /// The profiles on this PC reading a name of the user's, by their names A to Z: the bin's question ("L:XMLVAR_Gear_Lever
    /// is read by 737 Gear. Remove it?") and the form's context line when editing (IDEAS.md "Type a name" points 7 and 8).
    pub fn typed_read_by(&self, signature: &str, name: &str) -> Vec<String> {
        // A parked stack reading it counts its profile too, from home's copies of the archives (no disk read on a
        // view).
        let mut names: Vec<String> = (self.profiles.iter())
            .filter(|l| {
                l.profile.reads_typed(signature, name)
                    || l.profile.sends_typed(signature, name)
                    || (self.archives.get(&l.file)).is_some_and(|a| a.reads_typed(signature, name))
            })
            .map(|l| l.profile.name.clone())
            .collect();
        names.sort_by_key(|n| n.to_lowercase());
        names
    }

    /// A name of the user's renamed or edited on this PC (the "+ Add…" form's Save, IDEAS.md "Type a name" point 8), On or
    /// Off: `bindings.toml` gets `new` in `old`'s place, and every profile reading `old` follows (`words`: old word, new
    /// word), as one Ctrl+Z on home. While On the add-on is told at once (it watches `bindings.toml`: `forget`, `watch`).
    /// Refused, nothing written: see [`RenameRefused`]. The parked stacks naming it follow too, in the same Ctrl+Z
    /// (EDGE_CASES P20).
    pub fn rename_typed(
        &mut self,
        signature: &str,
        old: &str,
        new: sidestick_core::game::typed::TypedName,
        words: &[(String, String)],
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<Option<PathBuf>, RenameRefused> {
        self.bindings_editable().map_err(RenameRefused::Failed)?;
        let own = (self.addons_found.addons.iter())
            .find(|a| a.file.signature == signature)
            .ok_or(RenameRefused::AddonGone)?
            .file
            .clone();
        // The form's own refusals first (a name taken on this PC, one of the add-on's keys): every profile is seeded with
        // those, so a profile's check would word them wrong.
        let before = crate::bindings::load(&self.bindings).map_err(RenameRefused::Failed)?;
        let mut after = before.clone();
        (after.put_typed(&own, new.clone(), Some(old))).map_err(RenameRefused::Problems)?;
        if after == before {
            return Ok(None);
        }
        // Every profile next, on copies: one refusal and nothing is written.
        let mut edited = Vec::new();
        for l in &self.profiles {
            let mut p = l.profile.clone();
            match p.rename_typed(signature, old, &new, words) {
                Ok(true) => edited.push((l.file.clone(), l.profile.clone(), p)),
                Ok(false) => {}
                Err(clash) => {
                    return Err(RenameRefused::Clash {
                        profile: l.profile.name.clone(),
                        clash,
                    });
                }
            }
        }
        // The parked stacks naming it follow too (EDGE_CASES P20): each profile's archive as it is on
        // disk (park and bring back write it directly), checked before anything is written, its bytes kept before and
        // after for the same Ctrl+Z.
        let mut parked: Vec<(PathBuf, Archive)> = Vec::new();
        for l in &self.profiles {
            // One that can't be read is left as it is (home says it already).
            let Ok(mut a) = profiles::load_archive(&l.file) else {
                continue;
            };
            match a.rename_typed(signature, old, &new.name, words) {
                Ok(true) => parked.push((l.file.clone(), a)),
                Ok(false) => {}
                Err(clash) => {
                    return Err(RenameRefused::Clash {
                        profile: l.profile.name.clone(),
                        clash,
                    });
                }
            }
        }
        // The bindings first: each profile is read back with this PC's names as they are now.
        self.set_bindings(after.clone(), engine)
            .map_err(RenameRefused::Failed)?;
        let read = |p: &PathBuf| std::fs::read(profiles::archive_path(p)).ok();
        let parked_before: std::collections::BTreeMap<PathBuf, Vec<u8>> = (parked.iter())
            .filter_map(|(f, _)| Some((profiles::archive_path(f), read(f)?)))
            .collect();
        let mut failed = None;
        for (i, (file, _, p)) in edited.iter().enumerate() {
            if let Err(e) = self.save(file, p, engine) {
                failed = Some((i, e));
                break;
            }
        }
        if failed.is_none() {
            for (file, a) in &parked {
                if let Err(e) = profiles::save_archive(file, a) {
                    failed = Some((edited.len(), e));
                    break;
                }
            }
        }
        if let Some((i, e)) = failed {
            // Put back what was written, the archives, the profiles done so far then the bindings, and nothing in the
            // history.
            for (path, bytes) in &parked_before {
                let _ = crate::safe_write::write(path, bytes);
            }
            for (file, was, _) in &edited[..i] {
                let _ = self.save(file, was, engine);
            }
            let _ = self.set_bindings(before, engine);
            return Err(RenameRefused::Failed(e));
        }
        let parked_after: std::collections::BTreeMap<PathBuf, Vec<u8>> = (parked.iter())
            .filter_map(|(f, _)| Some((profiles::archive_path(f), read(f)?)))
            .collect();
        let written = crate::file_undo::FilesStep::between(&parked_before, &parked_after);
        let mut files: Vec<PathBuf> = Vec::new();
        for (file, was, _) in edited {
            history.edited(&file, was);
            files.push(file);
        }
        // One step in home's history: on each profile it edited, else on the selected one (unchanged), so a Ctrl+Z on home
        // still reaches the bindings (as an LED group's delete, G19).
        if files.is_empty()
            && let Ok(l) = self.edited()
        {
            let (file, profile) = (l.file.clone(), l.profile.clone());
            history.edited(&file, profile);
            files.push(file);
        }
        let first = files.first().cloned();
        history.device_step(crate::edits::DeviceStep {
            what: "this name's rename".into(),
            before,
            after,
            files,
            written,
        });
        Ok(first)
    }

    pub fn edit_binding(
        &mut self,
        device: DeviceId,
        edit: impl Fn(&mut sidestick_core::bindings::Binding),
    ) -> Result<(), String> {
        self.bindings_editable()?;
        let file = self.bindings.clone();
        // Edited by hand since home read it: the calibration goes onto the file as it is, and the write isn't
        // stamped ours, so the next look reads the whole file again, the hand edit with it (stamped ours, the cards
        // stayed stale and the next LED edit wrote the stale copy over it).
        let by_hand = self.changed_on_disk(&file);
        let mut now = crate::bindings::load(&self.bindings)?;
        let b = (now.devices.iter_mut())
            .find(|b| b.id == device)
            .ok_or_else(|| "this device isn't bound any more".to_string())?;
        edit(b);
        crate::bindings::save(&self.bindings, &now)?;
        if by_hand {
            return Ok(());
        }
        self.own_write(&file);
        if let Some(b) = self
            .bindings_read
            .devices
            .iter_mut()
            .find(|b| b.id == device)
        {
            edit(b);
        }
        Ok(())
    }

    /// The bindings as they should be now (an LED canvas edit, its undo or redo): saved and read from now on; the
    /// devices' groups mounted again in every profile, and the profiles they changed handed to the engine while On.
    pub fn set_bindings(
        &mut self,
        bindings: sidestick_core::bindings::Bindings,
        engine: &EngineSide,
    ) -> Result<(), String> {
        self.bindings_editable()?;
        crate::bindings::save(&self.bindings, &bindings)?;
        let file = self.bindings.clone();
        self.own_write(&file);
        let on = engine.state() == EngineState::On;
        // the device's own colors changed (or a group it paints): the running engine's LED thread shows it at once.
        // Its LEDs placed or grouped too: an app signal reads them when it starts ("All LEDs", point 17).
        let baseline = |b: &sidestick_core::bindings::Bindings| {
            (b.devices.iter())
                .map(|d| {
                    (
                        d.id,
                        d.baseline(),
                        d.led_layout.clone(),
                        d.led_groups.clone(),
                        d.no_leds,
                    )
                })
                .collect::<Vec<_>>()
        };
        if on && baseline(&bindings) != baseline(&self.bindings_read) {
            engine.new_led_baseline(bindings.clone());
        }
        // This PC's names of the user's changed (a rename, its Ctrl+Z): home's copies are read again with them (their numbers
        // follow the seeds), as when an add-on's list changes.
        let names = bindings.addon_typed != self.bindings_read.addon_typed
            || bindings.addon_controls != self.bindings_read.addon_controls
            || bindings.addon_values != self.bindings_read.addon_values;
        if names {
            self.stamp = None;
        }
        self.bindings_read = bindings;
        if names {
            self.hand_over_marks(engine);
        }
        let mounts = self.bindings_read.clone();
        for l in &mut self.profiles {
            let before = l.profile.led_groups.clone();
            sidestick_core::axis_rest::mount(&mut l.profile, &mounts);
            if on && l.profile.led_groups != before {
                let profile = l.profile.clone();
                engine.hand_over(LiveEdit {
                    file: l.file.clone(),
                    profile,
                });
            }
        }
        Ok(())
    }

    /// The LED canvas's Ctrl+Z / Ctrl+Y on one profile file (not only the selected one: a device group deleted
    /// took what used it in other profiles).
    pub fn undo_file(
        &mut self,
        file: &Path,
        redo: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let current = (self.profiles.iter())
            .find(|l| l.file == file)
            .ok_or("that profile isn't in the profiles folder any more")?
            .profile
            .clone();
        let target = if redo {
            history.redo(file, current)
        } else {
            history.undo(file, current)
        };
        let Some(profile) = target else {
            return Ok(());
        };
        let saved = self.save(file, &profile, engine);
        if saved.is_err() {
            // Not saved (a disk error): the history steps back, so it still matches the file.
            if redo {
                history.undo(file, profile);
            } else {
                history.redo(file, profile);
            }
        }
        saved
    }

    /// Ctrl+Z (`redo` false) or Ctrl+Y on the selected profile. Nothing to undo: nothing happens.
    pub fn undo(
        &mut self,
        redo: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        let file = self.edited()?.file.clone();
        self.undo_on(&file, redo, history, engine)
    }

    /// [`Self::undo`] on this profile file, selected or not.
    fn undo_on(
        &mut self,
        file: &Path,
        redo: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<(), String> {
        // An edit a device group's delete made (G19): all of it, as the canvas's Ctrl+Z does. The presets and signals
        // first (a profile is read back with the presets on disk), the device's groups, then each profile it edited.
        if let Some((tag, step)) = history.device_on_top(file, redo) {
            let step = step.clone();
            if let Some(other) = (step.files.iter())
                .find(|f| history.device_on_top(f, redo).map(|(t, _)| t) != Some(tag))
            {
                let name = (self.profiles.iter())
                    .find(|l| &l.file == other)
                    .map_or_else(|| other.display().to_string(), |l| l.profile.name.clone());
                return Err(if redo {
                    format!(
                        "{} can't be done again: \"{name}\" changed since",
                        step.what
                    )
                } else {
                    format!(
                        "{} changed \"{name}\" too, edited since: undo that first",
                        step.what
                    )
                });
            }
            // A file it wrote outside the profiles changed since (a parked device, a preset): refused, nothing lost.
            if let Some(path) = step.written.stale(redo) {
                let name = path.file_name().map_or_else(
                    || path.display().to_string(),
                    |n| n.to_string_lossy().into_owned(),
                );
                let can_t = if redo {
                    "can't be done again"
                } else {
                    "can't be undone"
                };
                return Err(format!("{} {can_t}: {name} changed since", step.what));
            }
            // Only what the step changed, on the file as it is now: what other paths wrote since stays (a calibration,
            // another name added on another profile). Read before anything is put back, so a file that can't be read
            // leaves nothing half done.
            let (from, to) = if redo {
                (&step.before, &step.after)
            } else {
                (&step.after, &step.before)
            };
            let now = crate::bindings::load(&self.bindings)?;
            if let Some(name) = now.step_clash(from, to) {
                return Err(if redo {
                    format!(
                        "{} can't be done again: \"{name}\" changed since",
                        step.what
                    )
                } else {
                    format!(
                        "{} can't be undone: \"{name}\" changed since, undo that first",
                        step.what
                    )
                });
            }
            self.group_files_back(&step.written, redo, engine)?;
            self.set_bindings(now.with_step(from, to), engine)?;
            for f in &step.files {
                self.undo_file(f, redo, history, engine)?;
            }
            return Ok(());
        }
        self.undo_file(file, redo, history, engine)
    }

    /// Checked as a file would be, written (the first time this session after a backup), read back (presets
    /// mounted), kept as home's copy at once (edits in a row chain without waiting for a reload), and handed to
    /// the engine while On.
    fn save(&mut self, file: &Path, profile: &Profile, engine: &EngineSide) -> Result<(), String> {
        // An add-on read for the first time (a stack or a condition on its device view): its list joins the profile's,
        // so its names write (the numbers the view gave are its seed's).
        let mut with_games;
        let mut profile = profile;
        let unlisted = unlisted_games(profile, &self.seeds());
        if !unlisted.is_empty() {
            with_games = profile.clone();
            with_games.games.extend(unlisted);
            profile = &with_games;
        }
        let text = write_profile(profile);
        // What was broken before this edit: only conditions it breaks now are news (C13).
        let broken_before: Vec<String> = self
            .profiles
            .iter()
            .find(|l| l.file == file)
            .map(|l| broken_names(&l.profile))
            .unwrap_or_default();
        // The file holds only a preset's link: a loop through a macro preset shows on the profile as mounted.
        if let Some(e) = macro_loop(profile) {
            return Err(e);
        }
        sidestick_core::config::parse_profile(&text).map_err(|e| e.to_string())?;
        self.write_edit(file, &text)?;
        // Written: a read back that fails is said, never a refusal (the edit is in the file, its Ctrl+Z step too).
        let mut loaded = match profiles::load_seeded(file, &self.seeds()) {
            Ok(l) => l,
            Err(e) => {
                crate::session_log::quiet(&format!("saved, but not read back: {e}"));
                profiles::Loaded {
                    file: file.to_path_buf(),
                    profile: profile.clone(),
                }
            }
        };
        sidestick_core::axis_rest::mount(&mut loaded.profile, &self.bindings_read);
        if engine.state() == EngineState::On {
            engine.hand_over(LiveEdit {
                file: file.to_path_buf(),
                profile: loaded.profile.clone(),
            });
            // While On, as if "Switch on anyway" was pushed: it runs, with a warning at once (C13).
            let names: Vec<String> = broken_names(&loaded.profile)
                .into_iter()
                .filter(|n| !broken_before.contains(n))
                .collect();
            if !names.is_empty() {
                engine.notice(sidestick_core::notice::Notice::ConditionsBroken { names });
            }
        }
        if let Some(l) = self.profiles.iter_mut().find(|l| l.file == file) {
            l.profile = loaded.profile;
        }
        Ok(())
    }
}

/// The lists of the add-ons `profile` reads without listing them yet (a first stack or condition on its device view),
/// from `seeds` ([`Home::seeds`]): what a save adds to its games, so their names write.
fn unlisted_games(profile: &Profile, seeds: &[GameInputs]) -> Vec<GameInputs> {
    (game_devices(profile).into_iter())
        .filter(|d| !profile.games.iter().any(|g| g.device == *d))
        .filter_map(|d| seeds.iter().find(|s| s.device == d).cloned())
        .collect()
}

/// The add-ons a profile reads: its stacks', its merges' sources' and its conditions' game devices, and the ones its game commands go to.
fn game_devices(p: &Profile) -> std::collections::BTreeSet<DeviceId> {
    let stacks = p.stacks.iter().map(|s| s.input.device);
    // A command's add-on: a send-only profile uses it too (output to the game).
    let commands = (p.stacks.iter().flat_map(|s| &s.actions)).filter_map(|a| match &a.kind {
        sidestick_core::profile::ActionKind::Game { command, .. } => {
            Some(DeviceId::game(&command.game))
        }
        _ => None,
    });
    let merges = p.merges.iter().flat_map(|m| m.from).map(|i| i.device);
    let conditions = (p.conditions())
        .filter_map(|(_, c)| c.input.input())
        .map(|i| i.device);
    stacks
        .chain(merges)
        .chain(conditions)
        .chain(commands)
        .filter(|d| d.is_game())
        .collect()
}

/// The names broken conditions read (C13), once each, in the profile's order.
fn broken_names(profile: &Profile) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for b in sidestick_core::go::broken_conditions(profile) {
        if !names.contains(&b.name) {
            names.push(b.name);
        }
    }
    names
}

/// Each action line's warning, zones' stacks included: its preset missing (a curve's: not on this PC; an LED or macro
/// preset's: neither here nor archived, a deleted one mounts as a copy), or a copy left by a deleted preset.
/// An LED action on a device out of the profile, too (`out`: Some for such a device, with its name when it's bound here;
/// None for one in it).
fn mark(
    blocks: &mut [sidestick_gui::model::StackBlock],
    presets: &sidestick_core::preset::Presets,
    addons: &[sidestick_gui::model::AddonCommands],
    out: &dyn Fn(DeviceId) -> Option<Option<String>>,
) {
    use sidestick_gui::model::LineWarning;
    // A screen's light, as an LED action.
    let light = |s: &sidestick_core::screen::Screen| match (&s.light.preset, &s.light.was_preset) {
        (Some(l), _) if !presets.leds.knows(l) => {
            Some(LineWarning::LedPresetMissing(l.name.clone()))
        }
        (None, Some(name)) => Some(LineWarning::CopiedFromDeletedPreset(name.clone())),
        _ => (s.light.lines.iter().chain(&s.light.off))
            .flat_map(sidestick_core::profile::LedLine::targets)
            .find_map(|t| t.device().and_then(out))
            .map(LineWarning::LedNotInProfile),
    };
    for b in blocks {
        for a in &mut b.leds {
            a.warning = match &a.full.kind {
                ActionKind::Led {
                    preset: Some(l), ..
                } if !presets.leds.knows(l) => Some(LineWarning::LedPresetMissing(l.name.clone())),
                ActionKind::Led {
                    preset: None,
                    was_preset: Some(name),
                    ..
                } => Some(LineWarning::CopiedFromDeletedPreset(name.clone())),
                ActionKind::Led { lines, off, .. } => (lines.iter().chain(off))
                    .flat_map(sidestick_core::profile::LedLine::targets)
                    .find_map(|t| t.device().and_then(out))
                    .map(LineWarning::LedNotInProfile),
                _ => None,
            };
        }
        for a in b.groups.iter_mut().flat_map(|g| &mut g.actions) {
            // A macro (point 9): its preset missing does nothing (orange), a deleted one's copy as for the others.
            if let ActionKind::Macro {
                preset, was_preset, ..
            } = &a.full.kind
            {
                a.warning = match (preset, was_preset) {
                    (Some(l), _) if !presets.macros.knows(l) => {
                        Some(LineWarning::MacroPresetMissing(l.name.clone()))
                    }
                    (None, Some(name)) => Some(LineWarning::CopiedFromDeletedPreset(name.clone())),
                    _ => None,
                };
                continue;
            }
            if let Some(s) = sidestick_core::screen::Screen::of(&a.full) {
                a.warning = light(s);
                continue;
            }
            a.warning = match (&a.full.preset, &a.full.was_preset) {
                (Some(l), _) if presets.curves.find(l).is_none() => {
                    Some(LineWarning::PresetMissing(l.name.clone()))
                }
                (None, Some(name)) => Some(LineWarning::CopiedFromDeletedPreset(name.clone())),
                _ => None,
            };
        }
        for a in b.groups.iter_mut().flat_map(|g| &mut g.modifiers) {
            let own = sidestick_core::saturation::Saturation::of(&a.full);
            a.warning = match own.map(|s| (&s.preset, &s.was_preset)) {
                Some((Some(l), _)) if !presets.saturations.knows(l) => {
                    Some(LineWarning::SaturationPresetMissing(l.name.clone()))
                }
                Some((None, Some(name))) => {
                    Some(LineWarning::CopiedFromDeletedPreset(name.clone()))
                }
                _ => sidestick_core::screen::Screen::of(&a.full).and_then(light),
            };
        }
        // A game value it can't send, unless something else is said already.
        for a in b.groups.iter_mut().flat_map(|g| &mut g.actions) {
            if a.warning.is_none() {
                a.warning = sidestick_gui::value_form::warning(addons, &a.full.kind)
                    .or_else(|| sidestick_gui::set_axis_form::warning(&a.full.kind))
                    .or_else(|| sidestick_gui::cycle_rows::warning(&a.full.kind));
            }
        }
        for z in &mut b.zones {
            mark(&mut z.blocks, presets, addons, out);
        }
    }
}

/// The fixed drives' roots (`C:`, `D:`): where games are looked for (never network or removable drives).
fn fixed_drives() -> Vec<PathBuf> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    const DRIVE_FIXED: u32 = 3;
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", char::from(b'A' + i)))
        .filter(|root| {
            let wide: Vec<u16> = root.encode_utf16().chain(std::iter::once(0)).collect();
            unsafe { GetDriveTypeW(wide.as_ptr()) == DRIVE_FIXED }
        })
        .map(PathBuf::from)
        .collect()
}

/// The exes a pattern finds on this PC, as written on disk; `None`: it can't be searched (a bare exe name, P19).
/// A leading `**` walks the fixed drives ([`sidestick_game_detect::exe::find_on_disk`]); a full path is looked at;
/// `*` folders under a drive are walked from that drive.
fn paths_on_disk(pattern: &str) -> Option<Vec<String>> {
    let to_strings = |v: Vec<PathBuf>| v.iter().map(|p| p.to_string_lossy().into_owned()).collect();
    if pattern.starts_with("**") {
        let drives = fixed_drives();
        let found = drives
            .iter()
            .flat_map(|root| sidestick_game_detect::exe::find_on_disk(pattern, root));
        return Some(to_strings(found.collect()));
    }
    let (root, rest) = pattern.split_once(['\\', '/'])?;
    if !root.ends_with(':') {
        return None;
    }
    if !pattern.contains('*') {
        return Some(if Path::new(pattern).is_file() {
            vec![pattern.to_string()]
        } else {
            Vec::new()
        });
    }
    Some(to_strings(sidestick_game_detect::exe::find_on_disk(
        rest,
        &PathBuf::from(format!("{root}\\")),
    )))
}

/// The builds of a game found on disk: what the pattern's `*` folders match (`LIVE`, `PTU`), as written there.
pub(crate) fn builds_of(pattern: &str, paths: &[String]) -> Vec<String> {
    let mut builds: Vec<String> = Vec::new();
    for path in paths {
        for b in sidestick_game_detect::exe::wildcard_folders(pattern, path).unwrap_or_default() {
            if !builds.contains(&b) {
                builds.push(b);
            }
        }
    }
    builds
}

/// A game as the Games line shows it: the exe name and the builds found ("StarCitizen.exe (LIVE, PTU)"), never the raw
/// pattern.
fn game_line(pattern: &str, builds: &[String]) -> String {
    let name = sidestick_game_detect::exe::exe_name(pattern);
    if builds.is_empty() {
        name.to_string()
    } else {
        format!("{name} ({})", builds.join(", "))
    }
}

/// A file name for a profile name: letters, digits and dashes, one Windows takes as a file ([`sidestick_core::preset::safe_stem`]).
/// What [`Home::forget`] did.
pub enum Forgot {
    /// Removed; its safety copy's folder.
    Done(PathBuf),
    /// Not done: what goes changed since the dialog opened, shown again.
    Changed(sidestick_gui::model::ForgetView),
}

pub(crate) fn file_stem(name: &str) -> String {
    let stem: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    sidestick_core::preset::safe_stem(&stem, "profile")
}

/// `<stem>.toml`, or `<stem>-2.toml`â€¦ when it's taken.
pub(crate) fn free_path(dir: &Path, stem: &str) -> PathBuf {
    free_path_but(dir, stem, &[])
}

/// As [`free_path`], none of `claimed` either (an import's files, worked out before any is written).
pub(crate) fn free_path_but(dir: &Path, stem: &str, claimed: &[PathBuf]) -> PathBuf {
    free_path_where(dir, stem, |p| !claimed.iter().any(|c| c == p))
}

/// As [`free_path`], `ok` saying yes too (an import's profile: its parked stacks' file free as well).
pub(crate) fn free_path_where(dir: &Path, stem: &str, ok: impl Fn(&Path) -> bool) -> PathBuf {
    (1..)
        .map(|n| {
            if n == 1 {
                dir.join(format!("{stem}.toml"))
            } else {
                dir.join(format!("{stem}-{n}.toml"))
            }
        })
        .find(|p| !p.exists() && ok(p))
        .unwrap_or_else(|| dir.join(format!("{stem}.toml")))
}

/// A loop through the profile's macros, its presets' steps mounted (a macro pressing a button that runs it again, Q1),
/// in words: refused as an edit (the profile file alone can't show one through a preset).
fn macro_loop(profile: &Profile) -> Option<String> {
    (profile.validate().into_iter())
        .find(|e| matches!(e, sidestick_core::profile::ProfileError::MacroLoop { .. }))
        .map(|e| e.to_string())
}

/// Why "Save as preset" or a rename was refused, in words (the GUI shows it as an edit refused).
fn preset_error(e: PresetError, what: &str, name: &str) -> String {
    match e {
        PresetError::NoName => "a preset needs a name".into(),
        PresetError::NameTaken => format!(
            "{} is already called \"{}\"",
            crate::presets::a(what),
            name.trim()
        ),
        PresetError::WrongAction => format!("that action can't be {}", crate::presets::a(what)),
        PresetError::ProfileGroup => {
            "a group made in this profile's own copy can't go in a preset: only the device's own groups".into()
        }
        PresetError::NotThere => format!("no such {what} in the presets folder"),
    }
}

/// A card's health: `health.toml`'s unit, with the running session in front while On (the engine's live counts); its
/// baseline, its last checkup, its dropouts.
fn card_health(
    b: &sidestick_core::bindings::Binding,
    on: bool,
    view: &sidestick_gui::model::EngineView,
    kept: &sidestick_doctor::health::Health,
    checkup: &sidestick_doctor::checkup::Kept,
    bindings: &sidestick_core::bindings::Bindings,
) -> sidestick_gui::model::CardHealth {
    let key = crate::health::key_of(bindings, b.id);
    let mut unit = (key.as_ref())
        .and_then(|k| kept.units.get(k).cloned())
        .unwrap_or_default();
    let line = view.devices.iter().find(|d| d.id == b.id);
    let live = on && line.is_some_and(|l| l.watched);
    if live && let Some(l) = line {
        unit.session_ended(sidestick_doctor::health::Session {
            at: String::new(),
            spikes: l.spikes.clone(),
        });
    }
    let baseline = (key.as_ref()).and_then(|k| checkup.baselines.get(k).cloned());
    let checked = (checkup.last.as_ref()).and_then(|r| {
        (r.devices.iter())
            .find(|d| d.id == b.id)
            .map(|d| (d.clone(), r.at.clone()))
    });
    sidestick_gui::model::CardHealth {
        unit,
        live,
        // As the engine's watch: only with an axis calibrated.
        watched: (b.calibration.values()).any(|s| {
            matches!(
                s,
                sidestick_core::calibration::AxisSetupState::Calibrated(_)
            )
        }),
        baseline,
        checked,
        dropouts: crate::doctor::dropouts_of(b.id),
    }
}

/// One card per add-on in the add-ons folder, used by the profile or not (IDEAS.md "Step 1, PR 3", point 4): a device
/// card, its fingerprint's fields empty, its own lines in `addon`. Off: not connected; On: as the engine runs it.
fn addon_cards(
    found: &crate::addons::Found,
    profile: Option<&Profile>,
    on: bool,
    view: &sidestick_gui::model::EngineView,
    bindings: &sidestick_core::bindings::Bindings,
    warning: &dyn Fn(&crate::addons::Addon) -> Option<sidestick_core::game::addon::FileWarning>,
) -> Vec<DeviceCard> {
    use sidestick_core::game::addon::AddonState;
    // In the profile as a device is (P22): listed (`[[game]]`) or with stacks of its own, sent to or
    // not; only read or sent to from elsewhere, it's away (a finding), as a removed stick read by a condition.
    let used = |id: DeviceId| profile.is_some_and(|p| p.addons().contains(&id));
    let admin = crate::addons::admin();
    (found.addons.iter())
        .map(|a| {
            let id = a.device;
            let line = (view.addons.iter()).find(|l| l.id == id).filter(|_| on);
            // Before its real try, a warning: Off, or On while it waits for its game.
            let state = line
                .map_or_else(|| crate::addons::off_state(a, admin), |l| l.state)
                .warned(warning(a));
            let connected = matches!(state, AddonState::Connected { .. });
            DeviceCard {
                id,
                label: a.file.game.clone(),
                windows_name: None,
                brand: None,
                state: if connected {
                    CardState::Online
                } else {
                    CardState::Missing
                },
                used: used(id),
                read_elsewhere: profile.map_or(0, |p| park::read_elsewhere(p, id)),
                breaks: Vec::new(),
                // What other devices use from it, away once it's removed (P22): asked first, as P16.
                breaks_away: profile
                    .filter(|_| used(id))
                    .map(|p| sidestick_core::go::newly_away(p, &park::park(p, id, "").0))
                    .unwrap_or_default(),
                parked: None,
                own_axes: None,
                optional: profile.is_some_and(|p| p.is_optional(id)),
                vjoy: Vec::new(),
                axes: 0,
                buttons: 0,
                hats: 0,
                leds: false,
                led_setup: true,
                leds_unknown: false,
                axis_list: Vec::new(),
                calibration: Default::default(),
                not_used: false,
                buzz: None,
                color: (bindings.addons.get(&a.file.signature).copied())
                    .unwrap_or_else(|| crate::bindings::color(bindings, id)),
                twins: false,
                twin_warning: None,
                doubt: None,
                take_back: None,
                health: Default::default(),
                addon: Some(sidestick_gui::model::AddonCard {
                    game: a.file.game.clone(),
                    short: a.file.short.clone(),
                    name: bindings.addon_labels.get(&a.file.signature).cloned(),
                    reads: a.file.reads.clone(),
                    values: a.file.values.len(),
                    // Counted as the user sees them: MSFS's "23 states", not their 58 values.
                    states: a.file.states.len(),
                    numbers: a.file.numbers.len(),
                    state,
                    missing: line.map(|l| l.missing.clone()).unwrap_or_default(),
                    own_no_room: line.map(|l| l.own_no_room.clone()).unwrap_or_default(),
                    needs: a.file.needs.as_ref().map(|n| n.name.clone()),
                    // On, and not among the add-ons the engine read at Switch on: found by a Refresh since.
                    next_on: on && !(view.addons.iter()).any(|l| l.id == id),
                }),
            }
        })
        .collect()
}

/// A table that can't be read: its `name` when a line gives one (`name = "L:FLAPS_LEVER"`), for its line ("Can't read
/// L:FLAPS_LEVER").
fn kept_name(text: &str) -> Option<String> {
    let value = text.lines().find_map(|l| {
        let (key, value) = l.split_once('=')?;
        (key.trim() == "name").then(|| value.trim())
    })?;
    let name = value.strip_prefix('"')?.strip_suffix('"')?;
    (!name.is_empty()).then(|| name.to_string())
}

impl From<RenameRefused> for sidestick_gui::model::TypedRefusal {
    fn from(r: RenameRefused) -> Self {
        match r {
            RenameRefused::Problems(p) => Self::Problems(p),
            RenameRefused::Clash { profile, clash } => Self::Clash { profile, clash },
            RenameRefused::AddonGone => Self::AddonGone,
            RenameRefused::Failed(why) => Self::Failed(why),
        }
    }
}

#[cfg(test)]
mod tests {
    /// A rest zone added on a calibrated lever, then Apply: the profiles are read again with it, the selected one as the others.
    #[test]
    fn an_applied_calibration_reads_the_profiles_again() {
        use sidestick_core::calibration::{AxisCalibration, AxisKind, AxisSetupState};
        use sidestick_core::input::Axis;
        let dir = std::env::temp_dir().join(format!("sidestick-rests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bindings.toml");
        let mut b = sidestick_core::bindings::Bindings::default();
        let lever = b.add(
            "Throttle".into(),
            sidestick_core::bindings::Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: "Throttle".into(),
                serial: None,
                interface: None,
                path: None,
                axes: vec![Axis::X],
                buttons: 0,
                hats: 0,
            },
        );
        crate::bindings::save(&file, &b).unwrap();
        let mut home = Home::new(&file);
        home.bindings_read = crate::bindings::load(&file).unwrap();
        // What a read of the files does with the bindings (`reload`).
        let read = |home: &mut Home| home.take_bindings(crate::bindings::load(&file));
        read(&mut home);
        assert!(!home.rests_moved());
        for zone in [(-1.0, -1.0), (-0.06, 0.0)] {
            let c = AxisCalibration::new(AxisKind::Free, (-1.0, 1.0), zone, 0.0).unwrap();
            let calibration = [(Axis::X, AxisSetupState::Calibrated(c))].into();
            home.set_calibration(lever, calibration).unwrap();
            assert!(home.rests_moved(), "{zone:?}");
            read(&mut home);
            assert!(!home.rests_moved(), "once, not at every look");
        }
        // A typo by hand while On, looked at twice: the rests read before it still count, until the file reads again.
        let (good, rests) = (std::fs::read(&file).unwrap(), home.rests_mounted.clone());
        assert_eq!(rests.len(), 1);
        std::fs::write(&file, "[[device").unwrap();
        for _ in 0..2 {
            read(&mut home);
            assert!(home.bindings_editable().is_err());
            assert!(home.rests_mounted == rests && !home.rests_moved());
            assert!(
                home.bindings_read.get(lever).is_some(),
                "the device still known"
            );
            let mut p = Profile::default();
            sidestick_core::axis_rest::mount(&mut p, &home.bindings_read);
            assert_eq!(p.axis_rests, rests);
        }
        std::fs::write(&file, good).unwrap();
        read(&mut home);
        assert!(home.bindings_editable().is_ok() && home.rests_mounted == rests);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Add without them", the whole click on real files: the device's stacks and its own axes stay out, its parked stacks aren't offered
    /// again. Ctrl+Z: the profile and the archive as before. Ctrl+Y: done again.
    #[test]
    fn a_device_added_without_its_stacks_comes_back_bare_and_ctrl_z_undoes_it() {
        const STICK: &str = "00000000-0000-0000-0000-000000000001";
        const DECK: &str = "00000000-0000-0000-0000-000000000002";
        let dir = std::env::temp_dir().join(format!("sidestick-afresh-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bindings = dir.join("bindings.toml");
        std::fs::write(&bindings, "format = 1\n").unwrap();
        let file = dir.join("toto.toml");
        let text = format!(
            r#"
format = 1
[profile]
name = "toto"
next_id = 9
[[device]]
id = "{DECK}"
[[stepped_axis]]
id = "sa3"
name = "Axis"
up = {{ device = "{DECK}", button = 28 }}
down = {{ device = "{DECK}", button = 27 }}
clicks = 80
[[stack]]
from = {{ device = "{STICK}", axis = "y" }}
[[stack.action]]
to = {{ vjoy = 2, axis = "y" }}
[[stack.action]]
trim = {{ vjoy = 2, axis = "y" }}
by = {{ stepped_axis = "sa3" }}
[[stack]]
from = {{ stepped_axis = "sa3" }}
[[stack.action]]
to = {{ vjoy = 2, axis = "z" }}
[[stack]]
from = {{ device = "{DECK}", button = 9 }}
[[stack.action]]
to = {{ vjoy = 2, button = 9 }}
"#
        );
        std::fs::write(&file, text).unwrap();
        let deck = DeviceId(DECK.parse().unwrap());
        let mut home = Home::new(&bindings);
        let load = || profiles::load_seeded(&file, &[]).unwrap();
        home.profiles.push(load());
        let engine = sidestick_gui::model::link().0;
        let mut history = History::default();
        home.remove_device(deck).unwrap();
        home.profiles[0] = load();
        let archive = profiles::archive_path(&file);
        let both = || (load().profile, std::fs::read(&archive).unwrap());
        let parked = || profiles::load_archive(&file).unwrap().get(deck).is_some();
        let removed = both();
        assert!(parked());
        assert_eq!(removed.0.stepped.len(), 1, "it waits for the device");

        home.add_afresh(deck, &mut history, &engine).unwrap();
        let added = both();
        let p = &added.0;
        assert!(p.members().contains(&deck) && !parked());
        assert_eq!((p.stepped.len(), p.stacks.len()), (0, 1));
        assert_eq!(p.trims().next().unwrap().2.by, None, "the stick's stays");

        home.undo(false, &mut history, &engine).unwrap();
        assert!(both() == removed && parked());
        home.undo(true, &mut history, &engine).unwrap();
        assert!(both() == added);
        // Removed and added again: nothing to ask.
        home.profiles[0] = load();
        home.remove_device(deck).unwrap();
        assert!(!parked() && load().profile.stepped.is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// `bindings.toml` that doesn't load: one red toast, another for another mistake, one green once it loads. Its devices stay
    /// known; started with it broken, none is called missing (they're plugged in).
    #[test]
    fn a_broken_bindings_file_is_told_once_and_no_device_goes_missing() {
        let mut home = Home::new(Path::new("bindings.toml"));
        for e in ["one", "two"] {
            home.take_bindings(Err(e.into()));
            let told = home.bindings_news();
            assert!(
                matches!(&told, Some(Notice::BindingsUnreadable { error, kept: false, .. }) if error == e)
            );
            home.take_bindings(Err(e.into()));
            assert_eq!(home.bindings_news(), None, "once");
        }
        let mut good = sidestick_core::bindings::Bindings::default();
        let id = good.add(
            "Stick".into(),
            sidestick_core::bindings::Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: "Stick".into(),
                serial: None,
                interface: None,
                path: None,
                axes: Vec::new(),
                buttons: 1,
                hats: 0,
            },
        );
        home.take_bindings(Ok(good));
        assert_eq!(home.bindings_news(), Some(Notice::BindingsReadAgain));
        assert_eq!(home.bindings_news(), None);
        // Broken later: the device still known, a real unplug still told.
        home.take_bindings(Err("three".into()));
        assert!(matches!(
            home.bindings_news(),
            Some(Notice::BindingsUnreadable { kept: true, .. })
        ));
        assert!(home.bindings_read.get(id).is_some());
    }

    /// "Which device is this?" on home, its window's steps on a real `bindings.toml`: opened on a card, picked, taken back and
    /// asked again; a new device's pick taken back only while no profile holds it; one unplugged meanwhile refused.
    #[test]
    fn a_doubtful_device_is_picked_and_taken_back() {
        use sidestick_core::which_device::Pick;
        use sidestick_gui::model::TakeBack;
        let dir = std::env::temp_dir().join(format!("sidestick-which-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bindings.toml");
        // A pad with no serial: what's kept about it stays under its place, so the checkup's own files aren't touched.
        let pad = |port: &str| sidestick_input::DeviceInfo {
            instance: port.into(),
            name: "DualSense Wireless Controller".into(),
            product: "DualSense Wireless Controller".into(),
            vid: 0x054C,
            pid: 0x0CE6,
            path: Some(port.into()),
            serial: None,
            interface: Some(3),
            axes: Vec::new(),
            buttons: 15,
            hats: 1,
        };
        let mut b = sidestick_core::bindings::Bindings::default();
        let mine = b.add("Mine".into(), pad("a").fingerprint());
        let kids = b.add("The kids'".into(), pad("b").fingerprint());
        crate::bindings::save(&file, &b).unwrap();
        let on_disk = || crate::bindings::load(&file).unwrap();
        let mut home = Home::new(&file);
        home.bindings_read = on_disk();
        let (engine, _gui, _commands) = sidestick_gui::model::link();
        let map = Snapshot {
            listed: vec![pad("c")],
            ..Snapshot::default()
        };
        let plugged = [pad("c").fingerprint()];
        let back = |home: &Home, id| {
            (home.bindings_read.get(id)).and_then(|b| home.take_back_of(b, &plugged))
        };

        let (view, read) = home.which_device_view(&map, mine, 1).unwrap();
        assert_eq!((view.devices.len(), read.len()), (1, 1));
        let device = &view.devices[0];
        assert_eq!(read[0].0, device.hardware);
        assert!(on_disk().get(device.hardware).is_none(), "an ID of its own");
        let known: Vec<_> = device.known.iter().map(|k| k.id).collect();
        assert_eq!(known, [mine, kids]);
        assert_eq!(back(&home, mine), None);

        // Unplugged since the window opened: refused, the file as it was.
        let before = std::fs::read_to_string(&file).unwrap();
        let gone = Snapshot::default();
        assert!(
            home.which_device_done(&gone, &plugged[0], Some(mine), &engine)
                .is_err()
        );
        assert_eq!(std::fs::read_to_string(&file).unwrap(), before);

        home.which_device_done(&map, &plugged[0], Some(mine), &engine)
            .unwrap();
        assert_eq!(on_disk().get(mine).unwrap().fingerprint, plugged[0]);
        assert_eq!(back(&home, mine), Some(TakeBack::Known));
        let (view, _) = home
            .take_back_pick(&map, mine, 2, &engine)
            .unwrap()
            .unwrap();
        assert_eq!(view.opened, 2);
        assert_eq!(
            on_disk().get(mine).unwrap().fingerprint,
            pad("a").fingerprint()
        );

        // A new device: its LEDs placed by us aren't the user's work.
        home.which_device_done(&map, &plugged[0], None, &engine)
            .unwrap();
        let new = on_disk().devices[2].clone();
        assert_eq!(new.pick, Some(Pick::New));
        assert_eq!(new.led_layout.len(), 6);
        assert_eq!(back(&home, new.id), Some(TakeBack::New));
        let mut profile = Profile {
            name: "p".into(),
            ..Profile::default()
        };
        profile
            .device_list
            .push(sidestick_core::profile::ProfileDevice {
                id: new.id,
                optional: false,
                mapped_by_hand: false,
            });
        home.profiles.push(Loaded {
            file: dir.join("p.toml"),
            profile,
        });
        assert_eq!(back(&home, new.id), None, "a profile holds it");
        home.profiles.clear();
        assert_eq!(back(&home, new.id), Some(TakeBack::New));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Type a name" on home (the form's Add, the bin, "Your names"' view): a name added to `bindings.toml`, the same one
    /// refused as taken (nothing written), the view listing it with the add-on's words, the bin taking it away; a table
    /// that can't be read named on its line, its bin moving the next one up.
    #[test]
    fn a_name_of_the_users_added_shown_and_removed() {
        use sidestick_core::game::typed::{KeptTyped, TypedKind, TypedName, TypedProblem};
        use sidestick_gui::model::TypedRefusal;
        let dir = std::env::temp_dir().join(format!("sidestick-typed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bindings.toml");
        std::fs::write(&file, "format = 1\n").unwrap();
        let mut home = Home::new(&file);
        let fake = crate::addons::Addon::for_test(crate::fake_addon::list_file());
        let device = fake.device;
        home.addons_found.addons.push(fake);
        // A profile selected: home's Ctrl+Z sits on it.
        let profile_file = dir.join("p.toml");
        let profile = Profile {
            name: "p".into(),
            ..Profile::default()
        };
        std::fs::write(&profile_file, write_profile(&profile)).unwrap();
        home.profiles.push(Loaded {
            file: profile_file,
            profile,
        });
        let (engine, _gui, _commands) = sidestick_gui::model::link();
        let mut history = History::default();
        let names = |home: &Home| -> Vec<String> {
            let view = home.typed_view(device, None).unwrap();
            view.names.into_iter().map(|n| n.def.name).collect()
        };
        let on_disk = || std::fs::read_to_string(&file).unwrap();
        let gear = TypedName::new("L:GEAR", None, TypedKind::Plain);
        // Home's copies are read again after each change of the names (their numbers follow the seeds).
        home.stamp = Some(Default::default());
        assert_eq!(
            home.add_typed(device, gear.clone(), &mut history, &engine),
            Ok(())
        );
        assert!(on_disk().contains("L:GEAR"));
        assert!(
            home.stamp.is_none(),
            "home's copies read again after an Add"
        );
        assert_eq!(
            home.add_typed(device, gear.clone(), &mut history, &engine),
            Err(TypedRefusal::Problems(vec![TypedProblem::Taken]))
        );
        let view = home.typed_view(device, None).expect("the fake takes names");
        assert_eq!(view.game, "Fake game");
        assert!(view.names[0].here && view.names[0].read_by.is_empty());
        assert_eq!(view.form.example.as_deref(), Some("L:FAKE_LEVER"));
        assert!(!view.full && view.kept.is_empty());
        // Ctrl+Z takes the Add away, Ctrl+Y brings it back; the refusal left nothing to undo.
        home.undo(false, &mut history, &engine).unwrap();
        assert!(names(&home).is_empty() && !on_disk().contains("L:GEAR"));
        home.undo(true, &mut history, &engine).unwrap();
        assert_eq!(names(&home), ["L:GEAR"]);
        // The bin, and its Ctrl+Z.
        home.stamp = Some(Default::default());
        assert_eq!(
            home.remove_typed(device, "L:GEAR", &mut history, &engine),
            Ok(())
        );
        assert!(home.stamp.is_none(), "and after the bin");
        assert!(names(&home).is_empty() && !on_disk().contains("L:GEAR"));
        // Written since by another path (the cog's Rename…, a calibration): the bin's Ctrl+Z keeps it (the
        // whole file isn't put back).
        let mut b = crate::bindings::load(&file).unwrap();
        b.addon_labels.insert("fake".into(), "My fake".into());
        home.set_bindings(b, &engine).unwrap();
        home.undo(false, &mut history, &engine).unwrap();
        assert_eq!(names(&home), ["L:GEAR"]);
        assert!(on_disk().contains("L:GEAR"));
        assert!(on_disk().contains("My fake"), "{}", on_disk());
        // Two tables that can't be read: the first's bin, the second moves up to its place; Ctrl+Z puts it back.
        let kept = |at, text: &str| KeptTyped {
            at,
            text: text.into(),
            why: String::new(),
        };
        let mut b = crate::bindings::load(&file).unwrap();
        b.addon_typed_kept.insert(
            "fake".into(),
            vec![kept(1, "name = \"L:A|B\"\n"), kept(2, "nom = 2\n")],
        );
        home.set_bindings(b, &engine).unwrap();
        let view = home.typed_view(device, None).unwrap();
        assert_eq!(view.kept[0].name.as_deref(), Some("L:A|B"));
        assert_eq!(view.kept[1].name, None);
        assert_eq!(
            home.remove_kept_typed(device, 1, &mut history, &engine),
            Ok(())
        );
        let left = &home.bindings_read.addon_typed_kept["fake"];
        assert_eq!((left.len(), left[0].at), (1, 1));
        assert!(!on_disk().contains("L:A|B"));
        home.undo(false, &mut history, &engine).unwrap();
        assert_eq!(home.bindings_read.addon_typed_kept["fake"].len(), 2);
        assert!(on_disk().contains("L:A|B"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// An LED action on a device out of the profile is marked orange by its name, or as not on this PC;
    /// one in the profile isn't; the first device out of it named.
    #[test]
    fn an_led_action_out_of_the_profile_is_marked() {
        use sidestick_core::led::{Color, DeviceLed, LedState};
        use sidestick_core::profile::{Action, LedLine, LedTarget};
        use sidestick_gui::model::{ActionLine, How, LineWarning, StackBlock};
        let dev = |n: u128| DeviceId(uuid::Uuid::from_u128(n));
        let line = |devices: &[DeviceId]| {
            let targets = (devices.iter())
                .map(|&device| {
                    LedTarget::Led(DeviceLed {
                        device,
                        led: "onboard:1".parse().unwrap(),
                    })
                })
                .collect();
            let full = Action::new(ActionKind::Led {
                setup: Default::default(),
                lines: vec![LedLine::Show {
                    targets,
                    show: LedState::Solid(Color::rgb(0, 255, 0)),
                }],
                off: Vec::new(),
                preset: None,
                was_preset: None,
                on_press: false,
            });
            ActionLine {
                index: 0,
                full,
                how: How::Hat,
                enabled: true,
                warning: None,
                driven_by: None,
                shared: None,
            }
        };
        let (inside, named, unbound) = (dev(1), dev(2), dev(3));
        let out = |d: DeviceId| match d {
            d if d == inside => None,
            d if d == named => Some(Some("LEFT".to_string())),
            _ => Some(None),
        };
        let mut blocks = [StackBlock {
            leds: vec![line(&[inside]), line(&[inside, named, unbound])],
            ..Default::default()
        }];
        mark(&mut blocks, &Default::default(), &[], &out);
        assert_eq!(blocks[0].leds[0].warning, None);
        assert_eq!(
            blocks[0].leds[1].warning,
            Some(LineWarning::LedNotInProfile(Some("LEFT".into())))
        );
        let mut alone = [StackBlock {
            leds: vec![line(&[unbound])],
            ..Default::default()
        }];
        mark(&mut alone, &Default::default(), &[], &out);
        assert_eq!(
            alone[0].leds[0].warning,
            Some(LineWarning::LedNotInProfile(None))
        );
    }

    /// A first stack on an add-on the profile didn't read: its list joins at the save, the name writes,
    /// and the file reads back (seeded) to the same input.
    #[test]
    fn a_first_stack_on_an_add_on_writes_its_name() {
        use sidestick_core::profile::Stack;
        let mut seed = GameInputs::new("star-citizen");
        seed.value("fuel");
        let hull = seed.value("hull");
        let mut p = Profile {
            name: "p".into(),
            ..Profile::default()
        };
        p.stacks.push(Stack {
            input: hull,
            mode: ModeId::DEFAULT,
            actions: Vec::new(),
            when: Default::default(),
        });
        let seeds = [seed];
        let unlisted = unlisted_games(&p, &seeds);
        assert_eq!(unlisted, seeds);
        p.games.extend(unlisted);
        assert!(unlisted_games(&p, &seeds).is_empty(), "listed now");
        let text = write_profile(&p);
        assert!(text.contains("\"hull\""), "{text}");
        let back = sidestick_core::config::parse_profile_seeded(&text, &seeds).unwrap();
        assert_eq!(back.stacks[0].input, hull);
    }

    use super::*;

    #[test]
    fn profile_file_names() {
        assert_eq!(file_stem("Star Citizen"), "star-citizen");
        assert_eq!(file_stem("  DCS: F/A-18 "), "dcs--f-a-18");
        assert_eq!(file_stem("!!!"), "profile");
        assert_eq!(file_stem("Con"), "con-profile");
        assert_eq!(file_stem("LPT1"), "lpt1-profile");
        assert_eq!(file_stem("Console"), "console");
    }
}
