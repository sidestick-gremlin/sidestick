//! The game telemetry's add-ons (IDEAS.md "Game readers: the shape", step 1): found in the add-ons folder
//! (`%APPDATA%\SideStick\addons`, one subfolder each, its `addon.toml` beside its exe), started and started again
//! by a supervisor thread of their own, each read by a reader thread into its [`GameLink`]. The run loop never waits
//! on any of it: it feeds the links' inputs into its state, takes their news, and reads [`AddonState`]s for the card
//! and the doctor.
//!
//! An add-on's life is `run`'s, the notifier's opposite: it ends when its stdin closes (`run` stopped or died), killed
//! if it doesn't within [`GRACE_TO_END`]. A crash is started again after the window's waits (3, 6, 15 s): a minor one
//! passes inside the 9 s grace. An add-on with `[needs]` ending with the "can't find its file" code isn't a crash: it
//! waits for "Find it…" (the path passed as `--needs`) or the next Switch on. Only add-ons SideStick knows ([`KNOWN`])
//! and a loaded profile uses are started, never while SideStick runs as administrator (the folder is the user's to
//! write).

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use sidestick_core::eval::InputState;
use sidestick_core::game::addon::{
    AddonFile, AddonState, FileTrouble, Refusal, Restarts, file_trouble,
};
use sidestick_core::game::command::{
    Dropped, GameAxis, GameCommand, GameSend, HeldLine, held_verdict, verdict,
};
use sidestick_core::game::link::{GameLink, MAX_LINE, Quiet};
use sidestick_core::game::value::HoldAt;
use sidestick_core::input::{DeviceId, InputRef};
use sidestick_core::profile::Profile;
use sidestick_doctor::facts::{AddonFact, AddonFacts};
use sidestick_input::directinput::WakeEvent;

use crate::session_log;

/// The add-ons SideStick knows, by their signature: no other is started (IDEAS.md "Step 1, PR 3", point 3: our own
/// only, as an add-on is a program SideStick starts). The MSFS add-on first (IDEAS.md "The MSFS add-on, its first
/// step"); the fake one is a dev build's.
const KNOWN: &[&str] = &["msfs"];

/// The signatures started: [`KNOWN`], and the fake one's in a dev build (a test's `addons\fake` folder).
pub fn known() -> Vec<&'static str> {
    let fake = cfg!(debug_assertions).then_some(crate::fake_addon::SIGNATURE);
    KNOWN.iter().copied().chain(fake).collect()
}

/// How long an add-on has to end once its stdin closes, before it's killed.
const GRACE_TO_END: Duration = Duration::from_millis(500);

/// How often the supervisor looks: a crash noticed, a wait over, the profiles' wishes.
const TICK: Duration = Duration::from_millis(100);

/// The refused lines said in the session log, at most, per reader: a broken add-on mustn't fill it.
const REFUSED_LOGGED: u32 = 5;

/// The add-ons folder.
pub fn folder() -> PathBuf {
    crate::profiles::app_dir().join("addons")
}

/// One add-on: what its file says and how to start it.
#[derive(Debug, Clone)]
pub struct Addon {
    pub file: AddonFile,
    pub device: DeviceId,
    /// The exe and its arguments (none for a real one: only the fake gets its script's).
    pub exe: PathBuf,
    args: Vec<String>,
    /// Its folder (None: the fake from SIDESTICK_FAKE_GAME): its `catalogue.toml` is read from there.
    pub dir: Option<PathBuf>,
}

#[cfg(test)]
impl Addon {
    /// One found in the folder, for a test of what uses its list file.
    pub fn for_test(file: AddonFile) -> Self {
        Self {
            device: DeviceId::game(&file.signature),
            file,
            exe: PathBuf::new(),
            args: Vec::new(),
            dir: None,
        }
    }
}

/// Game commands sent and dropped (output to the game): counted, and a drop said in the session log once per command
/// and reason until it changes (the sim closed, its usual case, would say it at every press otherwise).
#[derive(Debug, Default)]
pub struct SendLog {
    sent: u64,
    dropped: u64,
    /// Each command's last drop said; a send clears it, so its next drop is said again.
    said: BTreeMap<GameCommand, Dropped>,
    /// What the session log is still to be told: a press never waits on a file, the supervisor writes these at its next look.
    to_say: Vec<String>,
}

impl SendLog {
    pub fn note(&mut self, command: &GameCommand, result: Result<(), Dropped>) {
        match result {
            Ok(()) => {
                self.sent += 1;
                self.said.remove(command);
            }
            Err(why) => {
                self.dropped += 1;
                if self.said.insert(command.clone(), why) != Some(why) {
                    self.to_say.push(format!(
                        "game: {} {} dropped: {} (said once until it changes)",
                        command.game,
                        command.name,
                        why.why()
                    ));
                }
            }
        }
    }

    /// Writes what the session log is still to be told, with `log` let go first: nobody waits for the file behind it.
    pub fn say(log: &Mutex<Self>) {
        let lines = std::mem::take(&mut lock(log).to_say);
        for line in lines {
            session_log::quiet(&line);
        }
    }

    /// Sent and dropped since the last call.
    pub fn take(&mut self) -> (u64, u64) {
        (
            std::mem::take(&mut self.sent),
            std::mem::take(&mut self.dropped),
        )
    }
}

/// What the supervisor and the run loop share about one add-on.
struct Shared {
    link: Mutex<GameLink>,
    run: Mutex<Run>,
    /// "Start it again" asked (the doctor, the card): the supervisor takes it at its next look.
    again: AtomicBool,
    /// The "+ Add…" form's name to try (`Some(None)`: none any more), asked by [`Addons::try_name`]: the supervisor writes it at
    /// its next look, never the run loop.
    trial: Mutex<Option<Option<sidestick_core::game::typed::TypedName>>>,
    /// "Try it"'s numbers ([`Addons::try_own`]), written the same way.
    own_tries: Mutex<Vec<(String, sidestick_core::game::value::Amount)>>,
    /// Its stdin's writer thread, while it runs ([`spawn`]): every line to the add-on goes through it, `watch` lines and
    /// game commands alike, so they never interleave, and a full pipe never blocks the run loop or the supervisor (output
    /// to the game: the supervisor's 100 ms tick was too slow for a press). Dropped, its stdin closes: the add-on ends.
    writer: Mutex<Option<std::sync::mpsc::Sender<ToAddon>>>,
    /// Its game axes' latest values (output to the game, its axes): the run loop sets them, the writer takes them.
    axes: Mutex<crate::game_axes::AxisSlots>,
    /// `axis` lines written since [`Addons::take_axis_sends`].
    axes_sent: std::sync::atomic::AtomicU64,
    /// The held commands it's owed a `stop` for, had it died holding them ([`crate::stops_owed`]).
    owed: Mutex<crate::stops_owed::StopsOwed>,
}

/// What goes to an add-on's writer thread: a line, or "its axes changed" (one per batch: the writer takes the latest
/// values from [`Shared::axes`], never a value per message).
enum ToAddon {
    Line(String),
    Axes,
}

/// The supervisor's side of its state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Idle,
    Running,
    Restarting {
        crashes: usize,
    },
    Stopped,
    NotWhileAdmin,
    Broken,
    /// Ended with a code saying its file can't be used (`file_trouble`): not a crash, not started again until a pick
    /// ("Find it…" asks to start it again) or the next Switch on.
    NeedsFile(FileTrouble),
}

/// One add-on's process, held by the supervisor (and by `Drop`, to kill it at once while a panic unwinds).
#[derive(Default)]
struct Slot {
    child: Option<Child>,
    restarts: Restarts,
    /// When to start it again (the run loop's clock).
    again_at: Option<Duration>,
    /// The link's `closes` last seen: a new one resets the restarts.
    closes: u64,
}

pub struct Addons {
    list: Vec<(DeviceId, AddonFile, Arc<Shared>)>,
    /// Game commands sent and dropped since [`Self::take_sends`].
    sends: Arc<Mutex<SendLog>>,
    wake: Arc<WakeEvent>,
    wanted: Arc<Mutex<BTreeSet<DeviceId>>>,
    stop: Arc<AtomicBool>,
    supervisor: Option<JoinHandle<()>>,
    /// Each connected add-on's names the active profile reads that it doesn't have: worked out as it connects and when
    /// the profile changes (a switch, an edit), never at each look (the card's, twice a second). The run loop's only.
    missing: Mutex<BTreeMap<DeviceId, Vec<String>>>,
    /// The game axes said not sent (no add-on, not in its list): once each.
    unlisted: Mutex<BTreeSet<GameAxis>>,
    /// Each of the engine's game axes: its add-on (in [`Self::list`]) and its slot there ([`Self::route_axes`]).
    routes: Mutex<Vec<Option<(usize, usize)>>>,
    /// The held commands the engine holds now (IDEAS.md "Held commands"), by name: compared at each step, a `start` for each
    /// new one, a `stop` for each let go ([`Self::hold`]); told again to an add-on that connects ([`Self::retell_held`]).
    /// By name, not by the engine's place: a live edit keeping one keeps it held, never a stop and a start (a profile
    /// switch lets go of it in the engine first: a stop). A value with its number.
    held: Mutex<BTreeMap<GameCommand, Option<HoldAt>>>,
    /// The engine's places held at the last step and its profile count then: nothing new, nothing looked up.
    held_places: Mutex<(u64, BTreeMap<u32, Option<HoldAt>>)>,
}

impl Addons {
    /// The add-ons found (the folder's, and the fake one with `SIDESTICK_FAKE_GAME` in a dev build), their supervisor
    /// started; those a profile uses start once [`Self::set_wanted`] names them. `start`: the run loop's clock.
    pub fn start(start: Instant, found: &Found, bindings: &Path) -> Option<Self> {
        let Found {
            addons: found,
            refused,
        } = found;
        let found = found.clone();
        for (name, why) in refused {
            session_log::quiet(&format!(
                "game: the add-ons folder's \"{name}\" isn't run: {why:?}"
            ));
        }
        for a in &found {
            session_log::quiet(&format!(
                "game: add-on \"{}\" {} found: {}",
                a.file.game,
                a.file.version.as_deref().unwrap_or("(no version)"),
                a.exe.display()
            ));
        }
        if found.is_empty() {
            return None;
        }
        let wake = Arc::new(WakeEvent::new().ok()?);
        let admin = sidestick_doctor::windows::app_elevated();
        let shared: Vec<Arc<Shared>> = (found.iter())
            .map(|_| {
                Arc::new(Shared {
                    link: Mutex::new(GameLink::default()),
                    run: Mutex::new(if admin { Run::NotWhileAdmin } else { Run::Idle }),
                    again: AtomicBool::new(false),
                    writer: Mutex::new(None),
                    trial: Mutex::new(None),
                    own_tries: Mutex::default(),
                    axes: Mutex::default(),
                    axes_sent: Default::default(),
                    owed: Mutex::default(),
                })
            })
            .collect();
        if admin {
            session_log::quiet(
                "game: SideStick runs as administrator: no add-on is started (their folder is the user's)",
            );
        }
        let list = (found.iter().zip(&shared))
            .map(|(a, s)| (a.device, a.file.clone(), Arc::clone(s)))
            .collect();
        let wanted = Arc::new(Mutex::new(BTreeSet::new()));
        let slots = Arc::new(Mutex::new(
            (0..found.len()).map(|_| Slot::default()).collect(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let sends: Arc<Mutex<SendLog>> = Arc::default();
        let drops = Arc::clone(&sends);
        let bindings = bindings.to_path_buf();
        let supervisor = (!admin).then(|| {
            let (wake, wanted, slots, stop) = (
                Arc::clone(&wake),
                Arc::clone(&wanted),
                Arc::clone(&slots),
                Arc::clone(&stop),
            );
            std::thread::Builder::new()
                .name("add-ons".into())
                .spawn(move || {
                    let s = Supervisor {
                        found,
                        bindings,
                        shared,
                        wake,
                        wanted,
                        slots,
                        start,
                        sends: drops,
                        typed: Default::default(),
                        unreadable_said: Default::default(),
                    };
                    s.run(&stop);
                })
                .ok()
        });
        Some(Self {
            list,
            wake,
            wanted,
            stop,
            supervisor: supervisor.flatten(),
            missing: Mutex::default(),
            sends,
            unlisted: Mutex::default(),
            routes: Mutex::default(),
            held: Mutex::default(),
            held_places: Mutex::default(),
        })
    }

    /// The event a line with news sets: one more in the run loop's wait, shared by every reader.
    pub fn wake(&self) -> &WakeEvent {
        &self.wake
    }

    /// The add-ons the loaded profiles use: those are started, the others stopped (IDEAS.md "Step 1, PR 3": only what
    /// a profile names).
    pub fn set_wanted(&self, devices: BTreeSet<DeviceId>) {
        *lock(&self.wanted) = devices;
    }

    /// Puts each add-on's inputs the active profile reads (`reads`: [`Profile::game_reads`], worked out at a load, a
    /// switch or an edit, never per step) into `state`, at `now` (the run loop's clock). An add-on silent, or whose
    /// `hello` named another signature than its file's: nothing, a dropout to the engine (D15).
    pub fn feed(
        &self,
        profile: &Profile,
        reads: &[InputRef],
        now: Duration,
        state: &mut InputState,
    ) {
        for (_, file, shared) in &self.list {
            if let Some(game) = profile.games.iter().find(|g| g.signature == file.signature) {
                let link = lock(&shared.link);
                if link.signature() == Some(file.signature.as_str()) {
                    let mine = reads.iter().filter(|i| i.device == game.device);
                    link.feed(game, mine.map(|i| i.control), now, state);
                }
            }
        }
    }

    /// The games closed since the last call: their devices, for [`sidestick_core::eval::Evaluator::game_closed`].
    pub fn take_closed(&self) -> Vec<DeviceId> {
        (self.list.iter())
            .filter_map(|(device, _, s)| lock(&s.link).take_closed().filter(|d| d == device))
            .collect()
    }

    /// The add-ons that just connected (their list closed), with the active profile's names each doesn't have (point 8).
    pub fn take_connected(&self, profile: &Profile) -> Vec<(DeviceId, Vec<String>)> {
        let mut connected = Vec::new();
        for (device, file, shared) in &self.list {
            let mut link = lock(&shared.link);
            if !link.take_connected() {
                continue;
            }
            let missing = missing_in(profile, file, &link);
            drop(link);
            lock(&self.missing).insert(*device, missing.clone());
            connected.push((*device, missing));
        }
        connected
    }

    /// The active profile changed (a switch, a live edit): each connected add-on's missing names worked out again, for
    /// its card. Each connected add-on with its names: told on a switch (the game in front brings its profile after the
    /// add-on connected), not on an edit (the editor shows a name it doesn't have).
    pub fn profile_changed(&self, profile: &Profile) -> Vec<(DeviceId, Vec<String>)> {
        let mut missing = lock(&self.missing);
        let mut connected = Vec::new();
        for (device, file, shared) in &self.list {
            if let Some(names) = missing.get_mut(device) {
                *names = missing_in(profile, file, &lock(&shared.link));
                connected.push((*device, names.clone()));
            }
        }
        connected
    }

    /// Where each add-on stands at `now` (the run loop's clock), with its game's name: the card's, the doctor's
    /// and the red flags'. No allocation: called every step.
    pub fn each_state(&self, now: Duration, mut f: impl FnMut(DeviceId, &AddonFile, AddonState)) {
        for (device, file, shared) in &self.list {
            f(*device, file, state_of(shared, now));
        }
    }

    /// Each add-on for the GUI at `now`: its state, and `profile`'s names it doesn't have once connected. Twice a second
    /// (the view's cadence), never per step.
    pub fn lines(&self, now: Duration) -> Vec<sidestick_gui::model::AddonLine> {
        let missing = lock(&self.missing);
        (self.list.iter())
            .map(|(device, _, shared)| {
                let state = state_of(shared, now);
                // Once connected only: the names it said are the ones checked.
                let missing = match state {
                    AddonState::Connected { .. } => {
                        missing.get(device).cloned().unwrap_or_default()
                    }
                    _ => Vec::new(),
                };
                sidestick_gui::model::AddonLine {
                    id: *device,
                    state,
                    missing,
                    own_no_room: lock(&shared.link).own_no_room().to_vec(),
                }
            })
            .collect()
    }

    /// The game's name from its list file, for the session log and the notices.
    pub fn game_name(&self, device: DeviceId) -> Option<&str> {
        (self.list.iter())
            .find(|(d, _, _)| *d == device)
            .map(|(_, f, _)| f.game.as_str())
    }

    /// What each connected add-on says now, by name, whatever the profile reads: the device view's live lines, only
    /// while it's in front.
    pub fn live(&self, now: Duration) -> BTreeMap<DeviceId, sidestick_gui::model::GameNow> {
        (self.list.iter())
            .filter_map(|(device, file, shared)| {
                let link = lock(&shared.link);
                // As `feed`: only an add-on that said its file's signature.
                if link.signature() != Some(file.signature.as_str()) {
                    return None;
                }
                let (values, states, numbers) = link.now(now);
                // "Type a name": the names the game doesn't know (orange) and the form's name asked (point 8).
                let unknown: std::collections::BTreeSet<String> =
                    link.unknown().into_iter().map(String::from).collect();
                let trial = (link.trial())
                    .map(|(name, unit, now)| (name.to_string(), unit.map(str::to_string), now));
                let said = !values.is_empty() || !states.is_empty() || !numbers.is_empty();
                (said || !unknown.is_empty() || trial.is_some()).then(|| {
                    let now = sidestick_gui::model::GameNow {
                        values: values.into_iter().collect(),
                        states: states.into_iter().collect(),
                        numbers: numbers.into_iter().collect(),
                        unknown,
                        trial,
                    };
                    (*device, now)
                })
            })
            .collect()
    }

    /// The commands `profile` sends (`commands`: the engine's, [`sidestick_core::eval::Evaluator::commands`]) named to their
    /// add-ons, with their marks: from the profile's own copies when this PC's catalogue lacks one (a
    /// shared profile's control works at once, a removed one keeps working). After a switch or an edit only, by the run loop
    /// itself, before that profile's first send (the supervisor's tick would come after a press). Never a wait: its writer
    /// takes the lines. Not running: its link keeps them for its start.
    pub fn name_commands(&self, profile: &Profile, commands: &[GameCommand]) {
        for (device, file, shared) in &self.list {
            let takes_commands = file.typed_names && file.typed_commands;
            if !takes_commands && file.typed_values.is_none() {
                continue;
            }
            let Some(game) = profile.games.iter().find(|g| g.device == *device) else {
                continue;
            };
            let defs: Vec<_> = (commands.iter())
                .filter(|c| takes_commands && c.game == file.signature)
                .filter_map(|c| game.command_def(c))
                .collect();
            // The user's own values, its axes' too, with their ends (an add-on before format 11 is never told one).
            let own: Vec<_> = (profile.own_used(game))
                .filter(|_| file.typed_values.is_some())
                .cloned()
                .collect();
            // Its lines queued while its link is held: its start tells every name under the same lock ([`tell_start`]),
            // so a name is in one or the other (or in both, which the add-on takes as the same).
            let mut link = lock(&shared.link);
            let mut lines = link.sync_commands(&defs);
            let (more, left_out) = sync_own(&mut link, &own);
            lines.extend(more);
            say(shared, &lines);
            drop(link);
            say_no_room(&file.signature, &left_out);
        }
    }

    /// Output to the game: this step's commands to their add-ons, each through its writer (never a wait here). One that
    /// can't go out ([`verdict`]: not in its list, unknown to its game, the add-on gone, silent or closed) is dropped and
    /// counted, never queued for later. Sent whatever window is in front: the add-on talks to its game, never to the
    /// window in front (keys do).
    /// Returns this call's sent and dropped (`run --stats`).
    pub fn send(&self, sends: &[GameSend], commands: &[GameCommand], now: Duration) -> (u64, u64) {
        let mut log = lock(&self.sends);
        let mut counts = (0, 0);
        for s in sends {
            let Some(command) = commands.get(s.command as usize) else {
                continue;
            };
            let device = DeviceId::game(&command.game);
            let addon = self.list.iter().find(|(d, _, _)| *d == device);
            let result = match addon {
                None => verdict(None, command, s.act, now).map(|_| ()),
                Some((_, file, shared)) => {
                    let link = lock(&shared.link);
                    let result = verdict(Some((file, &link)), command, s.act, now);
                    drop(link);
                    // Its writer gone meanwhile (the add-on just died): dropped and counted, never silently lost.
                    match result {
                        Ok(line) => match say(shared, &[line]) {
                            true => Ok(()),
                            false => Err(Dropped::NotConnected),
                        },
                        Err(why) => Err(why),
                    }
                }
            };
            if result.is_ok() {
                counts.0 += 1;
            } else {
                counts.1 += 1;
            }
            log.note(command, result);
        }
        drop(log);
        self.say_alone();
        counts
    }

    /// With no supervisor (SideStick as administrator: no add-on runs), the drops are written at once.
    fn say_alone(&self) {
        if self.supervisor.is_none() {
            SendLog::say(&self.sends);
        }
    }

    /// Held commands (IDEAS.md "The review of held commands", points 1 and 2): the engine's held ones at this step
    /// (`held`, places in `commands`) compared with the last: a `start` for each new one, a `stop` for each let go. A stop
    /// goes in whenever the add-on's process reads its stdin, lost or closed ([`held_verdict`]); a start not taken is
    /// dropped and counted, as a one-shot (its later stop still goes: harmless). Returns the sent and dropped.
    /// `profile`: the engine's [`sidestick_core::eval::Evaluator::profile_changes`]: the same places under the same count are the
    /// same commands, so every step with nothing new costs a lock and a compare (no name built).
    pub fn hold(
        &self,
        held: &BTreeMap<u32, Option<HoldAt>>,
        commands: &[GameCommand],
        profile: u64,
        now: Duration,
    ) -> (u64, u64) {
        {
            let mut last = lock(&self.held_places);
            if last.0 == profile && last.1 == *held {
                return (0, 0);
            }
            *last = (profile, held.clone());
        }
        let wanted: BTreeMap<GameCommand, Option<HoldAt>> = (held.iter())
            .filter_map(|(c, at)| Some((commands.get(*c as usize)?.clone(), *at)))
            .collect();
        let mut was = lock(&self.held);
        if *was == wanted {
            return (0, 0);
        }
        let stops: Vec<_> = (was.keys())
            .filter(|c| !wanted.contains_key(c))
            .map(|c| (c.clone(), HeldLine::Stop))
            .collect();
        // Another number for one held already: a second `start`, never a stop between (the brakes don't let go).
        let starts: Vec<_> = (wanted.iter())
            .filter(|(c, at)| was.get(c) != Some(at))
            .map(|(c, at)| (c.clone(), HeldLine::Start(*at)))
            .collect();
        *was = wanted;
        drop(was);
        let mut counts = (0, 0);
        // Stops first: a command let go by one button and taken by another never overlaps itself.
        for (command, line) in stops.iter().chain(&starts) {
            let result = self.say_held(command, *line, now);
            if result.is_ok() {
                counts.0 += 1;
            } else {
                counts.1 += 1;
            }
            lock(&self.sends).note(command, result);
        }
        self.say_alone();
        counts
    }

    /// An add-on that just connected (its list closed, a game or the add-on started again): the held commands of its game
    /// told again (`start`; an add-on keeping its own through a reconnect takes it as nothing new), as its axes are. First, back
    /// from its own death, the stops it's owed.
    pub fn retell_held(&self, device: DeviceId, now: Duration) {
        let owed = (self.list.iter().find(|(d, _, _)| *d == device))
            .map(|(_, _, shared)| lock(&shared.owed).connected());
        for (command, at) in owed.unwrap_or_default() {
            if lock(&self.held).contains_key(&command) {
                continue;
            }
            session_log::quiet(&format!(
                "game: {} {} was held when its add-on died: let go now",
                command.game, command.name
            ));
            // One of the user's own: where it lets go died with the add-on, told again first.
            if at.is_some_and(|h| h.then.is_some()) {
                let _ = self.say_held(&command, HeldLine::Start(at), now);
            }
            let result = self.say_held(&command, HeldLine::Stop, now);
            lock(&self.sends).note(&command, result);
        }
        let held: Vec<_> = (lock(&self.held).iter())
            .filter(|(c, _)| DeviceId::game(&c.game) == device)
            .map(|(c, at)| (c.clone(), *at))
            .collect();
        for (command, at) in &held {
            let result = self.say_held(command, HeldLine::Start(*at), now);
            lock(&self.sends).note(command, result);
        }
    }

    /// Off: every held command stopped, before the add-ons' stdin closes (each also stops what it holds when it does: K11).
    pub fn stop_held(&self, now: Duration) {
        let held = std::mem::take(&mut *lock(&self.held));
        for command in held.keys() {
            let result = self.say_held(command, HeldLine::Stop, now);
            lock(&self.sends).note(command, result);
        }
    }

    fn say_held(
        &self,
        command: &GameCommand,
        line: HeldLine,
        now: Duration,
    ) -> Result<(), Dropped> {
        let device = DeviceId::game(&command.game);
        match self.list.iter().find(|(d, _, _)| *d == device) {
            None => held_verdict(None, command, line, now).map(|_| ()),
            Some((_, file, shared)) => {
                let result = held_verdict(Some((file, &lock(&shared.link))), command, line, now)
                    .and_then(|line| match say(shared, &[line]) {
                        true => Ok(()),
                        false => Err(Dropped::NotConnected),
                    });
                let mut owed = lock(&shared.owed);
                match line {
                    HeldLine::Start(at) => owed.started(command, at, result.is_ok()),
                    HeldLine::Stop => owed.stopped(command, result.is_ok(), now),
                }
                result
            }
        }
    }

    /// Output to the game, its axes: every game axis's value at this step (`values`,
    /// [`sidestick_core::eval::Outputs::game_axes`]) into its add-on's slot, by the place [`Self::route_axes`] worked out; a
    /// change wakes its writer, which sends the latest (never a queue: IDEAS.md "Axes: a slot, not a queue"). Outputs
    /// built outside a step hold none: nothing changes. Per axis and step: a lock and a compare, no name looked at.
    ///
    /// `yields`: the places giving way to another axis on the same thing ([`sidestick_core::eval::Outputs::game_yields`], K16), after
    /// the values: the writer, whenever it wakes, never has one let go before the one taking over has its value.
    pub fn set_axes(&self, values: &[f64], yields: &[u32]) {
        let routes = lock(&self.routes);
        let set = |place: usize, value: Option<f64>| {
            let Some(&Some((addon, at))) = routes.get(place) else {
                return;
            };
            let shared = &self.list[addon].2;
            let mut slots = lock(&shared.axes);
            let wake = match value {
                Some(v) => slots.set_at(at, v),
                None => slots.give_way(at),
            };
            if wake && !wake_writer(shared) {
                slots.wake_lost();
            }
        };
        for (place, &value) in values.iter().enumerate() {
            if !yields.contains(&(place as u32)) {
                set(place, Some(value));
            }
        }
        for &place in yields {
            set(place as usize, None);
        }
    }

    /// Where each of the engine's game axes goes (its add-on, its slot) and its rest (K11, where the add-ons put them when
    /// they end, Off): worked out after a switch or an edit, never per step. An axis its add-on doesn't list (an older one, a
    /// hand-written name) or with no add-on here is never sent, said once in the session log.
    /// `drives`: whether the profile now drives each; one it doesn't goes to its rest, then the add-on is told it's free
    /// ([`crate::game_axes::AxisSlots::set_driven`]).
    pub fn route_axes(&self, axes: &[GameAxis], rests: &[f64], drives: &[bool]) {
        let mut routes = Vec::with_capacity(axes.len());
        for ((axis, &rest), &drives) in axes.iter().zip(rests).zip(drives) {
            let device = DeviceId::game(&axis.game);
            let Some(addon) = self.list.iter().position(|(d, _, _)| *d == device) else {
                self.unlisted(axis, "no such add-on here");
                routes.push(None);
                continue;
            };
            let (_, file, shared) = &self.list[addon];
            // One of the user's own values goes under the key its link gave it ([`Self::name_commands`], just before).
            let (own, no_room) = {
                let link = lock(&shared.link);
                let own = link.own_axis_key(&axis.name).map(str::to_string);
                (own, link.own_no_room().contains(&axis.name))
            };
            let axis = &match own {
                Some(key) => GameAxis {
                    name: key,
                    ..axis.clone()
                },
                None => axis.clone(),
            };
            if !axis.name.starts_with("typed-") && !file.axes.iter().any(|a| a.key == axis.name) {
                let why = if no_room { NO_ROOM } else { "not in its list" };
                self.unlisted(axis, why);
                routes.push(None);
                continue;
            }
            let mut slots = lock(&shared.axes);
            let at = slots.place(axis);
            slots.set_rest(axis, rest);
            if slots.set_driven(at, drives) && !wake_writer(shared) {
                slots.wake_lost();
            }
            routes.push(Some((addon, at)));
        }
        *lock(&self.routes) = routes;
    }
    /// The rests every add-on declares for its axes (`[[axis]]`'s `rest`), for the engine ([`Evaluator::set_game_rests`]).
    ///
    /// [`Evaluator::set_game_rests`]: sidestick_core::eval::Evaluator::set_game_rests
    pub fn declared_rests(&self) -> BTreeMap<GameAxis, f64> {
        (self.list.iter())
            .flat_map(|(_, file, _)| {
                file.axes.iter().filter_map(|a| {
                    GameAxis::new(&file.signature, &a.key)
                        .ok()
                        .map(|g| (g, a.rest))
                })
            })
            .collect()
    }

    /// The axes moving the same thing, by pairs (`covers` in an add-on's list), for the engine
    /// ([`sidestick_core::eval::Evaluator::set_game_shared`]).
    pub fn declared_shared(&self) -> Vec<(GameAxis, GameAxis)> {
        (self.list.iter())
            .flat_map(|(_, file, _)| {
                let axis = |key: &str| GameAxis::new(&file.signature, key).ok();
                (file.value_commands.iter()).flat_map(move |v| {
                    (v.covers.iter()).filter_map(move |c| Some((axis(&v.key)?, axis(c)?)))
                })
            })
            .collect()
    }

    /// `axis` lines written since the last call, every add-on together (`run --stats`, the minute line).
    pub fn take_axis_sends(&self) -> u64 {
        (self.list.iter())
            .map(|(_, _, s)| s.axes_sent.swap(0, Ordering::Relaxed))
            .sum()
    }

    fn unlisted(&self, axis: &GameAxis, why: &str) {
        if lock(&self.unlisted).insert(axis.clone()) {
            session_log::quiet(&format!(
                "game: axis {} of {} not sent: {why}",
                axis.name, axis.game
            ));
        }
    }

    /// Game commands sent and dropped since the last call (`run --stats`, the session log's minute line).
    pub fn take_sends(&self) -> (u64, u64) {
        lock(&self.sends).take()
    }

    /// Lines read and refused since the last call, every add-on together.
    pub fn take_counts(&self) -> (u64, u64) {
        (self.list.iter())
            .map(|(_, _, s)| lock(&s.link).take_counts())
            .fold((0, 0), |(a, b), (c, d)| (a + c, b + d))
    }

    /// "Start it again" (the doctor's and the card's, IDEAS.md "Step 1, PR 3" point 6): a stopped add-on starts afresh,
    /// its waits from the start. Never waits: the supervisor takes it at its next look.
    pub fn start_again(&self, device: DeviceId) {
        if let Some((_, _, shared)) = self.list.iter().find(|(d, _, _)| *d == device) {
            shared.again.store(true, Ordering::Relaxed);
        }
    }

    /// The "+ Add…" form's name asked of an add-on before it's saved (IDEAS.md "Type a name" point 8: "Now: 2", a new row at
    /// the reading now), None when the form closes or its field empties. Never waits: the supervisor writes it on its stdin at
    /// its next look (a tick), off the engine's step. An add-on that takes no names: nothing.
    pub fn try_name(&self, device: DeviceId, def: Option<&sidestick_core::game::typed::TypedName>) {
        if let Some((_, file, shared)) = self.list.iter().find(|(d, _, _)| *d == device)
            && file.typed_names
        {
            *lock(&shared.trial) = Some(def.cloned());
        }
    }

    /// "Try it" (IDEAS.md "The user's own values"): one number to a value of the user's own, whether the profile uses it or not.
    /// Never waits: the supervisor writes it at its next look, off the engine's step. Nothing kept, nothing put back.
    pub fn try_own(&self, device: DeviceId, name: &str, to: sidestick_core::game::value::Amount) {
        if let Some((_, file, shared)) = self.list.iter().find(|(d, _, _)| *d == device)
            && file.typed_values.is_some()
        {
            lock(&shared.own_tries).push((name.to_string(), to));
        }
    }

    /// When the oldest news not taken yet came, every add-on together: its lag to this step.
    pub fn take_news_at(&self) -> Option<Duration> {
        (self.list.iter())
            .filter_map(|(_, _, s)| lock(&s.link).take_news_at())
            .min()
    }
}

impl Drop for Addons {
    /// Every add-on's stdin closed (each ends by itself), killed if not in time. While a panic unwinds nothing waits and
    /// nothing is killed: our process ending closes their stdin, and each puts the axes it set to their rest before it
    /// ends (K11 on a panic; an add-on that ignores its stdin closing would be left running: ours
    /// don't).
    fn drop(&mut self) {
        if !std::thread::panicking() {
            // The held commands stopped first, while each writer still runs (K11 at a clean Off).
            self.stop_held(Duration::ZERO);
        }
        self.stop.store(true, Ordering::Relaxed);
        if std::thread::panicking() {
            return;
        }
        // The supervisor ends them (it never waits on a pipe: its join is bounded by GRACE_TO_END and a tick).
        if let Some(supervisor) = self.supervisor.take() {
            let _ = supervisor.join();
        }
    }
}

/// The supervisor thread: starts what the profiles want, notices a crash, starts it again after its wait.
struct Supervisor {
    found: Vec<Addon>,
    /// The bindings file this run reads: the picks ("Find it…") are read there at each start.
    bindings: PathBuf,
    shared: Vec<Arc<Shared>>,
    wake: Arc<WakeEvent>,
    wanted: Arc<Mutex<BTreeSet<DeviceId>>>,
    slots: Arc<Mutex<Vec<Slot>>>,
    start: Instant,
    /// This PC's names of the user's ("Type a name"), by signature, and the bindings file's time when read: read again when
    /// it changes (a name added while On reaches its add-on at once: IDEAS.md point 3).
    typed: std::cell::RefCell<(Option<std::time::SystemTime>, Typed)>,
    /// The drops to write in the session log, off the engine's thread.
    sends: Arc<Mutex<SendLog>>,
    /// The bindings file's time when it was last said unreadable: said once per change, tried each tick.
    unreadable_said: std::cell::Cell<Option<std::time::SystemTime>>,
}

/// This PC's names of the user's, by an add-on's signature.
type Typed = BTreeMap<String, Vec<sidestick_core::game::typed::TypedName>>;

impl Supervisor {
    fn run(&self, stop: &AtomicBool) {
        while !stop.load(Ordering::Relaxed) {
            let wanted = lock(&self.wanted).clone();
            self.typed_changed();
            self.trials();
            for i in 0..self.found.len() {
                // Nothing started once Off (or a panic) began.
                if stop.load(Ordering::Relaxed) {
                    break;
                }
                self.look(i, wanted.contains(&self.found[i].device));
            }
            SendLog::say(&self.sends);
            std::thread::sleep(TICK);
        }
        self.end_all();
        // The last stops' too (Off).
        SendLog::say(&self.sends);
    }

    /// One add-on, once a tick.
    fn look(&self, i: usize, wanted: bool) {
        let addon = &self.found[i];
        let shared = &self.shared[i];
        let now = self.start.elapsed();
        let mut slots = lock(&self.slots);
        let slot = &mut slots[i];
        let run = *lock(&shared.run);
        // "Start it again": stopped (or broken, the user may have fixed its folder) starts afresh.
        if shared.again.swap(false, Ordering::Relaxed)
            && matches!(run, Run::Stopped | Run::Broken | Run::NeedsFile(_))
        {
            session_log::quiet(&format!(
                "game: {} started again by the user",
                addon.file.game
            ));
            slot.restarts.reset();
            slot.again_at = None;
            *lock(&shared.run) = Run::Idle;
            return;
        }
        // Broken (its reader heard another signature than its file's, say): ended, never started again. Its file not
        // found: ended by itself, waits for the user.
        if matches!(run, Run::Broken | Run::NotWhileAdmin | Run::NeedsFile(_)) {
            if let Some(mut child) = slot.child.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
            lock(&shared.writer).take();
            return;
        }
        // Its game closed: the waits start again (point 7: counted per run of its game).
        let closes = lock(&shared.link).closes();
        if closes != slot.closes {
            slot.closes = closes;
            slot.restarts.reset();
        }
        if !wanted {
            let child = slot.child.take();
            slot.again_at = None;
            if !matches!(run, Run::Stopped | Run::NeedsFile(_)) {
                *lock(&shared.run) = Run::Idle;
            }
            // Its writer dropped: its stdin closes, it ends by itself, letting go of what it holds.
            lock(&shared.writer).take();
            if child.is_some() {
                lock(&shared.owed).ended();
            }
            // Not holding the slots while it ends: a panic's Drop kills the others at once.
            drop(slots);
            if let Some(child) = child {
                end(child, &addon.file.game);
            }
            return;
        }
        if let Some(child) = &mut slot.child {
            let trouble = |code: std::process::ExitStatus| {
                file_trouble(code.code(), addon.file.needs.is_some())
            };
            match child.try_wait() {
                Ok(None) => {}
                // It can't use the file it needs (not found, or it doesn't load): no crash counted, no restart.
                Ok(Some(code)) if trouble(code).is_some() => {
                    let trouble = trouble(code).unwrap_or(FileTrouble::NotFound);
                    slot.child = None;
                    lock(&shared.writer).take();
                    let what = match trouble {
                        FileTrouble::NotFound => "can't find",
                        FileTrouble::WontLoad => "can't load",
                    };
                    session_log::quiet(&format!(
                        "game: {} {what} the file it needs: waits for \"Find it…\"",
                        addon.file.game
                    ));
                    *lock(&shared.run) = Run::NeedsFile(trouble);
                    self.wake.set();
                }
                _ => {
                    slot.child = None;
                    // Its writer goes with it: no line waits for a process that's gone.
                    lock(&shared.writer).take();
                    lock(&shared.owed).died(now);
                    self.crashed(addon, shared, slot, now, "ended by itself");
                }
            }
            return;
        }
        let due = match run {
            Run::Idle => true,
            Run::Restarting { .. } => slot.again_at.is_none_or(|at| now >= at),
            _ => false,
        };
        if due {
            // Its names first: the link knows them before the add-on can answer.
            if addon.file.typed_names {
                lock(&shared.link).sync(&self.names_for(&addon.file));
            }
            match spawn(addon, shared, &self.wake, self.start, &self.bindings) {
                Some(child) => {
                    tell_start(shared);
                    slot.child = Some(child);
                    slot.again_at = None;
                    slot.restarts.started(now);
                    *lock(&shared.run) = Run::Running;
                }
                // Its exe gone: retrying can't fix it. Otherwise (an antivirus holding a fresh exe a moment, the folder
                // briefly away) a crash: its waits, then stopped with its flag.
                None if !addon.exe.is_file() => {
                    session_log::quiet(&format!(
                        "game: {} not started: {} isn't there",
                        addon.file.game,
                        addon.exe.display()
                    ));
                    *lock(&shared.run) = Run::Broken;
                }
                None => self.crashed(addon, shared, slot, now, "didn't start"),
            }
        }
    }

    /// The "+ Add…" form's name asked of each add-on since the last look ([`Addons::try_name`]): the link's lines on its
    /// stdin while it runs; not running, the link keeps it for its next run's `watch` lines.
    fn trials(&self) {
        for (addon, shared) in self.found.iter().zip(&self.shared) {
            write_own_tries(shared, &addon.file.signature, self.start.elapsed());
        }
        for i in 0..self.found.len() {
            let Some(def) = lock(&self.shared[i].trial).take() else {
                continue;
            };
            // A command's name, only to an add-on that takes commands of the user's (format 7).
            let file = &self.found[i].file;
            let def = def.filter(|d| file.typed_commands || !d.kind.is_command());
            let lines = lock(&self.shared[i].link).try_name(def.as_ref());
            if lines.is_empty() {
                continue;
            }
            if lock(&self.slots)[i].child.is_some() {
                say(&self.shared[i], &lines);
            }
        }
    }

    /// This PC's names read again when the bindings file changed, and each add-on that takes them told what changed
    /// (its link's `watch` and `forget` lines on its stdin, while it runs).
    fn typed_changed(&self) {
        let modified = std::fs::metadata(&self.bindings)
            .and_then(|m| m.modified())
            .ok();
        {
            let mut typed = self.typed.borrow_mut();
            if typed.0 == modified && modified.is_some() {
                return;
            }
            // Unreadable (caught half written, or broken): the names kept as they were, tried again each tick (a write in
            // place may keep its date), said once per date.
            let bindings = match crate::bindings::load(&self.bindings) {
                Ok(b) => b,
                Err(e) => {
                    if modified.is_some() && self.unreadable_said.get() != modified {
                        self.unreadable_said.set(modified);
                        session_log::quiet(&format!(
                            "game: bindings.toml unreadable, the names of the user's kept as they were: {e}"
                        ));
                    }
                    return;
                }
            };
            // A name it couldn't read: skipped, the rest kept (said at each change of the file).
            for skipped in &bindings.skipped {
                session_log::quiet(&format!("game: a name of the user's skipped: {skipped}"));
            }
            *typed = (modified, bindings.addon_typed);
        }
        for (i, addon) in self.found.iter().enumerate() {
            if !addon.file.typed_names {
                continue;
            }
            let lines = lock(&self.shared[i].link).sync(&self.names_for(&addon.file));
            if lines.is_empty() {
                continue;
            }
            if lock(&self.slots)[i].child.is_some() {
                say(&self.shared[i], &lines);
            }
        }
    }

    /// This PC's names for an add-on that takes them, but one of its own keys (never asked: the form refuses it).
    fn names_for(&self, file: &AddonFile) -> Vec<sidestick_core::game::typed::TypedName> {
        let typed = self.typed.borrow();
        (typed.1.get(&file.signature).into_iter().flatten())
            .filter(|t| file.typed_names && !file.has_key(&t.name))
            // The commands are named by the profile that sends them ([`Addons::name_commands`]).
            .filter(|t| !t.kind.is_command())
            .cloned()
            .collect()
    }

    /// It ended by itself or didn't start (`what`): started again after its wait, or stopped after its restarts.
    fn crashed(&self, addon: &Addon, shared: &Shared, slot: &mut Slot, now: Duration, what: &str) {
        match slot.restarts.crashed(now) {
            Some(wait) => {
                let crashes = slot.restarts.crashes();
                session_log::quiet(&format!(
                    "game: {} {what} ({crashes} so far), started again in {} s",
                    addon.file.game,
                    wait.as_secs()
                ));
                slot.again_at = Some(now + wait);
                *lock(&shared.run) = Run::Restarting { crashes };
            }
            None => {
                session_log::quiet(&format!(
                    "game: {} {what} again after 3 restarts: stopped",
                    addon.file.game
                ));
                slot.again_at = None;
                *lock(&shared.run) = Run::Stopped;
            }
        }
        self.wake.set();
    }

    /// Off: every stdin closed, then each waited for at most [`GRACE_TO_END`] in all, the rest killed.
    fn end_all(&self) {
        // Every game axis glides to its rest first (K11), over a handover as vJoy's axes at a clean Off; then every writer
        // dropped: each stdin closes once its writer has written what it holds (its thread ends, holding it).
        let gliding: Vec<&Arc<Shared>> = (self.shared.iter().zip(&self.found))
            .filter(|(shared, _)| lock(&shared.axes).begin_glide())
            .map(|(shared, addon)| {
                session_log::quiet(&format!(
                    "game: {}: its axes to their rest",
                    addon.file.game
                ));
                shared
            })
            .collect();
        if !gliding.is_empty() {
            let start = Instant::now();
            let handover =
                sidestick_gui::default_times::of(sidestick_core::times::TimeOf::Handover);
            loop {
                let t = start.elapsed().as_secs_f64() / handover.as_secs_f64();
                for shared in &gliding {
                    let mut axes = lock(&shared.axes);
                    if axes.glide(t) && !wake_writer(shared) {
                        axes.wake_lost();
                    }
                }
                if t >= 1.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
        }
        for shared in &self.shared {
            lock(&shared.writer).take();
        }
        let mut slots = lock(&self.slots);
        let mut children: Vec<(Child, &str)> = (slots.iter_mut().zip(&self.found))
            .filter_map(|(s, a)| s.child.take().map(|c| (c, a.file.game.as_str())))
            .collect();
        for (child, _) in &mut children {
            drop(child.stdin.take());
        }
        let until = Instant::now() + GRACE_TO_END;
        while Instant::now() < until
            && children
                .iter_mut()
                .any(|(c, _)| matches!(c.try_wait(), Ok(None)))
        {
            std::thread::sleep(Duration::from_millis(10));
        }
        for (mut child, game) in children {
            if matches!(child.try_wait(), Ok(None)) {
                let _ = child.kill();
                session_log::quiet(&format!("game: {game} didn't end with its stdin, killed"));
            }
            let _ = child.wait();
        }
    }
}

/// An add-on no profile wants any more: its stdin closed, killed if it doesn't end in time. Rare (a profile edited):
/// the supervisor may wait that long.
fn end(mut child: Child, game: &str) {
    drop(child.stdin.take());
    let until = Instant::now() + GRACE_TO_END;
    while Instant::now() < until && matches!(child.try_wait(), Ok(None)) {
        std::thread::sleep(Duration::from_millis(10));
    }
    if matches!(child.try_wait(), Ok(None)) {
        let _ = child.kill();
        session_log::quiet(&format!("game: {game} didn't end with its stdin, killed"));
    }
    let _ = child.wait();
}

/// Starts an add-on and its reader thread (never joined: a helper of the add-on may hold its stdout after it's gone;
/// it holds only its `Arc`s). Such a reader would then share the link with the next start's: not reachable with our own
/// add-ons (none starts a helper); a generation per start, its stale lines dropped, would close it.
fn spawn(
    addon: &Addon,
    shared: &Arc<Shared>,
    wake: &Arc<WakeEvent>,
    start: Instant,
    bindings: &Path,
) -> Option<Child> {
    use std::os::windows::process::CommandExt;
    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
    let mut command = Command::new(&addon.exe);
    command.args(&addon.args);
    if let Some(path) = needs_path(addon, bindings) {
        command.arg("--needs").arg(path);
    }
    if let Some(dir) = &addon.dir {
        command.current_dir(dir);
    }
    let mut child = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .ok()?;
    let stdout = child.stdout.take()?;
    let reader = std::thread::Builder::new()
        .name("add-on reader".into())
        .spawn({
            let (shared, wake) = (Arc::clone(shared), Arc::clone(wake));
            let signature = addon.file.signature.clone();
            move || read(stdout, &shared, &signature, &wake, start)
        });
    if reader.is_err() {
        let _ = child.kill();
        return None;
    }
    // Its stdin to a writer thread of its own (output to the game): ends when its sender is dropped (a new start, the end)
    // or the pipe goes.
    let Some(mut stdin) = child.stdin.take() else {
        let _ = child.kill();
        return None;
    };
    let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
    let game = addon.file.game.clone();
    let axes_of = Arc::clone(shared);
    let writer = std::thread::Builder::new()
        .name("add-on writer".into())
        .spawn(move || write_to_addon(rx, &axes_of, &mut stdin, &game));
    if writer.is_err() {
        let _ = child.kill();
        return None;
    }
    *lock(&shared.writer) = Some(tx);
    // A new start: its game axes' values all go again (the add-on knows none of them). After the writer is stored: a value
    // set before found no writer and lost its wake, this sends it.
    if lock(&shared.axes).restarted() {
        wake_writer(shared);
    }
    session_log::quiet(&format!("game: {} started", addon.file.game));
    Some(child)
}

/// An add-on's writer thread: each line, and at "its axes changed" the latest value of each axis that changed, in the
/// order they came (a command queued before a wake goes first). Ends when its sender is dropped or the pipe goes.
fn write_to_addon(
    rx: std::sync::mpsc::Receiver<ToAddon>,
    shared: &Shared,
    out: &mut impl std::io::Write,
    game: &str,
) {
    for message in rx {
        let lines = match message {
            ToAddon::Line(line) => {
                session_log::quiet(&format!("game: {game}: {line}"));
                vec![line]
            }
            // The latest values only: never logged (as many as the game reads).
            ToAddon::Axes => {
                let lines = lock(&shared.axes).take_lines();
                (shared.axes_sent).fetch_add(lines.len() as u64, Ordering::Relaxed);
                lines
            }
        };
        for line in lines {
            if writeln!(out, "{line}").is_err() {
                return;
            }
        }
        if out.flush().is_err() {
            return;
        }
    }
}

/// "Its axes changed" to an add-on's writer. False when it couldn't go (not running, or its writer gone): its slots keep
/// the values for its next start.
fn wake_writer(shared: &Shared) -> bool {
    lock(&shared.writer)
        .as_ref()
        .is_some_and(|tx| tx.send(ToAddon::Axes).is_ok())
}

/// Lines for an add-on's stdin (its names of the user's, `watch` and `forget`; game commands), through its writer thread:
/// never a wait here. Not running, or its pipe gone (its end, which the supervisor notices as any other): dropped.
/// True when every line was queued (false: no writer, or its thread gone).
fn say(shared: &Shared, lines: &[String]) -> bool {
    let Some(tx) = lock(&shared.writer).as_ref().cloned() else {
        return false;
    };
    lines
        .iter()
        .all(|line| tx.send(ToAddon::Line(line.clone())).is_ok())
}

/// Why a value of the user's own isn't sent: too many named since Switch on ([`sidestick_core::game::own::MAX_OWN`]).
const NO_ROOM: &str = "no room, too many of the user's own values since Switch on";

/// [`GameLink::sync_own`]'s lines, and the names it had no room for that weren't said yet.
fn sync_own(
    link: &mut GameLink,
    defs: &[sidestick_core::game::own::UserValue],
) -> (Vec<String>, Vec<String>) {
    let before = link.own_no_room().len();
    let lines = link.sync_own(defs);
    (lines, link.own_no_room()[before..].to_vec())
}

/// Said in the session log, with no lock held.
fn say_no_room(signature: &str, names: &[String]) {
    for name in names {
        session_log::quiet(&format!("game: {signature}: {name} not sent: {NO_ROOM}"));
    }
}

/// "Try it"'s numbers on the add-on's stdin: a value not named yet is, with no ends (a button's `put` needs none; its axis's
/// come with the profile driving it). Its add-on or its game gone meanwhile: dropped, never played later.
fn write_own_tries(shared: &Shared, signature: &str, now: Duration) {
    for (name, to) in std::mem::take(&mut *lock(&shared.own_tries)) {
        let mut link = lock(&shared.link);
        if !link.takes_commands(now) {
            continue;
        }
        let (mut lines, mut left_out) = (Vec::new(), Vec::new());
        if link.own_key(&name).is_none() {
            let def = sidestick_core::game::own::UserValue::new(&name);
            (lines, left_out) = sync_own(&mut link, &[def]);
        }
        let key = link.own_key(&name).map(|(k, _)| k.to_string());
        lines.extend(key.map(|key| format!("put {key} {to}")));
        // Queued while its link is held, as [`Addons::name_commands`]: never before its name.
        say(shared, &lines);
        drop(link);
        say_no_room(signature, &left_out);
    }
}

/// Every name a new run of an add-on is asked, once its writer is there, its link held meanwhile: a command the run loop
/// names at that moment ([`Addons::name_commands`]) is never lost between the two.
fn tell_start(shared: &Shared) {
    let link = lock(&shared.link);
    say(shared, &link.watch_lines());
}

/// The file the user pointed at for `addon` ("Find it…", kept in `bindings.toml`): read at each start, so a pick made
/// while On reaches the next one (a rare read, on the supervisor's thread). An absolute path only, for an add-on that
/// declares `[needs]`.
fn needs_path(addon: &Addon, bindings: &Path) -> Option<PathBuf> {
    addon.file.needs.as_ref()?;
    let bindings = crate::bindings::load(bindings).ok()?;
    let path = PathBuf::from(bindings.addon_needs.get(&addon.file.signature)?);
    path.is_absolute().then_some(path)
}

/// Where an add-on stands: the supervisor's side, then its link's.
fn state_of(shared: &Shared, now: Duration) -> AddonState {
    // Copied out: never `run` held while `link` is locked (the reader locks them the other way round).
    let run = *lock(&shared.run);
    match run {
        Run::Idle => AddonState::Idle,
        Run::NotWhileAdmin => AddonState::NotWhileAdmin,
        Run::Broken => AddonState::Broken,
        Run::NeedsFile(trouble) => AddonState::NeedsFile(trouble),
        Run::Stopped => AddonState::Stopped,
        Run::Restarting { crashes } => AddonState::Restarting { crashes },
        Run::Running => {
            let link = lock(&shared.link);
            if let Some(theirs) = link.other_version() {
                AddonState::OtherVersion { theirs }
            } else if link.alive(now) {
                AddonState::Connected {
                    quiet: link.quiet(),
                }
            } else {
                AddonState::Waiting
            }
        }
    }
}

/// The add-ons in the folder: each subfolder's `addon.toml` read, known signatures only, a signature claimed twice
/// refused for both.
fn scan(folder: &Path, known: &[&str]) -> Found {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Found::default();
    };
    let mut found: Vec<Addon> = Vec::new();
    let mut refused: Vec<(String, Refusal)> = Vec::new();
    let mut twice: BTreeSet<String> = BTreeSet::new();
    let mut twice_dirs: Vec<(String, String)> = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if !dir.is_dir() {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(dir.join("addon.toml")) else {
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let file = match AddonFile::parse(&text) {
            Ok(f) => f,
            Err(problems) => {
                refused.push((name, Refusal::Unreadable(problems.join("; "))));
                continue;
            }
        };
        if !known.contains(&file.signature.as_str()) {
            refused.push((name, Refusal::NotOurs(file.signature)));
            continue;
        }
        twice_dirs.push((name, file.signature.clone()));
        if found.iter().any(|a| a.file.signature == file.signature) {
            twice.insert(file.signature.clone());
            continue;
        }
        let exe = dir.join(&file.exe);
        found.push(Addon {
            device: DeviceId::game(&file.signature),
            exe,
            args: Vec::new(),
            dir: Some(dir),
            file,
        });
    }
    for (name, signature) in twice_dirs {
        if twice.contains(&signature) {
            refused.push((name, Refusal::Twice(signature)));
        }
    }
    found.retain(|a| !twice.contains(&a.file.signature));
    refused.sort();
    Found {
        addons: found,
        refused,
    }
}

/// What the add-ons folder holds: the add-ons SideStick runs (with the fake one in a dev build), and the folders it won't.
#[derive(Debug, Default, Clone)]
pub struct Found {
    pub addons: Vec<Addon>,
    /// Each folder SideStick won't run, by its name: a gray info row in the doctor.
    pub refused: Vec<(String, Refusal)>,
}

/// "Delete it" on a folder SideStick won't run: to the Recycle Bin, so a slip can be undone. Only a folder right inside
/// the add-ons folder, by its name.
pub fn recycle_folder(name: &str) -> Result<(), String> {
    let path = folder().join(name);
    let plain = !name.is_empty() && !name.contains(['/', '\\', ':']) && name != "." && name != "..";
    if !plain || !path.is_dir() {
        return Err(format!("\"{name}\" isn't a folder of the add-ons folder"));
    }
    recycle(&path)
}

/// A folder to the Recycle Bin.
pub fn recycle(path: &Path) -> Result<(), String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::{
        FO_DELETE, FOF_ALLOWUNDO, FOF_NOCONFIRMATION, FOF_NOERRORUI, FOF_SILENT, SHFILEOPSTRUCTW,
        SHFileOperationW,
    };
    // A list of paths ends with two nuls.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut op = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: from.as_ptr(),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_NOERRORUI | FOF_SILENT) as u16,
        ..Default::default()
    };
    // SAFETY: `op` points at `from`, alive and double-nul terminated for the call.
    let r = unsafe { SHFileOperationW(&mut op) };
    match (r, op.fAnyOperationsAborted) {
        (0, 0) => Ok(()),
        _ => Err(format!(
            "\"{}\" wasn't moved to the Recycle Bin (error {r})",
            path.display()
        )),
    }
}

/// SideStick runs as administrator (asked once: it can't change while it runs). No add-on starts then.
pub fn admin() -> bool {
    static ADMIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ADMIN.get_or_init(sidestick_doctor::windows::app_elevated)
}

/// An add-on's state while Off (no engine runs it): what would stop it from starting, or idle. Its card and the doctor's
/// row read the same.
pub fn off_state(addon: &Addon, admin: bool) -> AddonState {
    match () {
        _ if admin => AddonState::NotWhileAdmin,
        _ if !addon.exe.is_file() => AddonState::Broken,
        _ => AddonState::Idle,
    }
}

/// What to warn of before `addon`'s real try, from `bindings`: its kept pick gone (`pick_on_disk`, by signature:
/// looked at by the caller, never at each card refresh) or its last try failed. None for an add-on without `[needs]`.
pub fn file_warning(
    addon: &Addon,
    bindings: &sidestick_core::bindings::Bindings,
    pick_on_disk: impl Fn(&str) -> Option<bool>,
) -> Option<sidestick_core::game::addon::FileWarning> {
    addon.file.needs.as_ref()?;
    let signature = addon.file.signature.as_str();
    let pick = (bindings.addon_needs.contains_key(signature))
        .then(|| pick_on_disk(signature))
        .flatten();
    let last = bindings.addon_last.get(signature).copied();
    sidestick_core::game::addon::file_warning(pick, last)
}

/// Whether a kept pick is on disk, from the last look (`looked`: the path looked at, and whether it was there); None:
/// not looked at yet, or the look was of an older pick.
pub fn pick_on_disk(needs: Option<&str>, looked: Option<&(String, bool)>) -> Option<bool> {
    let (path, there) = looked?;
    (needs? == path).then_some(*there)
}

/// Whether a kept pick is forgotten: its add-on connected (`last`) while the look says that very pick is gone.
pub fn forget_pick(last: sidestick_core::game::addon::LastTry, pick_on_disk: Option<bool>) -> bool {
    last == sidestick_core::game::addon::LastTry::Found && pick_on_disk == Some(false)
}

/// The doctor's add-on facts (told, not probed: IDEAS.md "Step 1, PR 3", point 6): each add-on the profile lists
/// (`[[game]]`, also when only a condition reads it: it runs then too) with its state and missing names, and the
/// folders SideStick won't run.
pub fn doctor_facts(
    profile: Option<&Profile>,
    states: impl IntoIterator<Item = (DeviceId, String, AddonState, Vec<String>, Option<String>)>,
    refused: &[(String, Refusal)],
) -> AddonFacts {
    let used = (states.into_iter())
        .filter_map(|(device, game, state, missing, needs)| {
            let p = profile.filter(|p| p.addons().contains(&device))?;
            // "Loading", "paused" and "menu" say nothing in the doctor: kept out, a flip doesn't check again (the key).
            let state = match state {
                AddonState::Connected {
                    quiet: Some(Quiet::Loading | Quiet::Paused | Quiet::Menu),
                } => AddonState::Connected { quiet: None },
                s => s,
            };
            Some(AddonFact {
                device,
                game,
                required: !p.is_optional(device),
                state,
                missing,
                needs,
            })
        })
        .collect();
    AddonFacts {
        used,
        refused: refused.to_vec(),
    }
}

/// The add-ons folder as it is now (read while Off too: the cards show at all times).
pub fn found() -> Found {
    let mut found = scan(&folder(), &known());
    // The fake one from SIDESTICK_FAKE_GAME, unless a test's folder has it (then its script comes from there too).
    if let Some(fake) = fake_from_env()
        && !found
            .addons
            .iter()
            .any(|a| a.file.signature == fake.file.signature)
    {
        found.addons.push(fake);
    }
    found
}

/// The fake add-on, from `SIDESTICK_FAKE_GAME` (its words: `close-after=30`, `die-after=20`), in a dev build only: it
/// goes through the supervisor as a folder's add-on does, its list file from its script.
fn fake_from_env() -> Option<Addon> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let words = std::env::var("SIDESTICK_FAKE_GAME").ok()?;
    let script = crate::fake_addon::Script::from_words(&words);
    let exe = std::env::current_exe().ok()?;
    let mut args = vec!["fake-addon".to_string()];
    args.extend(script.args());
    let mut file = crate::fake_addon::list_file();
    if script.needs {
        file.needs = Some(crate::fake_addon::needs());
    }
    Some(Addon {
        device: DeviceId::game(&file.signature),
        exe,
        args,
        dir: None,
        file,
    })
}

/// An add-on's inputs and commands as this PC numbers them ([`AddonFile::seed_with`]): home's copies and the engine's, one
/// numbering.
pub fn seed(
    file: &AddonFile,
    mine: &sidestick_core::bindings::Bindings,
) -> sidestick_core::game::GameInputs {
    let typed = mine.addon_typed.get(&file.signature);
    let controls = mine.addon_controls.get(&file.signature);
    let mut g = file.seed_with(typed.map_or(&[], Vec::as_slice), controls);
    let own = mine.addon_values.get(&file.signature);
    file.seed_own(&mut g, own.map_or(&[], Vec::as_slice));
    g
}

/// A missing name, as the session log says it.
/// The names `profile` reads from `file`'s add-on that its link didn't list (point 8), once it said hello as itself.
fn missing_in(profile: &Profile, file: &AddonFile, link: &GameLink) -> Vec<String> {
    (profile.games.iter())
        .find(|g| g.signature == file.signature)
        .filter(|_| link.signature() == Some(file.signature.as_str()))
        .map(|g| {
            let reads = profile.game_reads();
            let mine = reads.iter().filter(|i| i.device == g.device);
            (link.missing(g, mine.map(|i| i.control)).iter())
                .map(name_of)
                .collect()
        })
        .unwrap_or_default()
}

fn name_of(input: &sidestick_core::game::GameInput) -> String {
    match input {
        sidestick_core::game::GameInput::Value(v) => (*v).to_string(),
        sidestick_core::game::GameInput::Number(n) => (*n).to_string(),
        sidestick_core::game::GameInput::State { state, is } => format!("{state} is {is}"),
    }
}

/// A lock, even after a panic elsewhere held it: what each holds stays valid (a line applies whole or not at all).
fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The reader thread: each line to the link, the run loop woken when it says something new. Never panics on what
/// the add-on sends: lines are capped ([`MAX_LINE`]), anything refused is counted (and the first few logged).
fn read(stdout: impl Read, shared: &Shared, signature: &str, wake: &WakeEvent, start: Instant) {
    let link = &shared.link;
    let mut lines = BufReader::new(stdout);
    let mut buf = Vec::with_capacity(256);
    let mut logged = 0u32;
    loop {
        buf.clear();
        // One line, at most MAX_LINE + 1 bytes: longer, the rest is skipped and the line refused.
        let n = match lines
            .by_ref()
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut buf)
        {
            Ok(0) | Err(_) => break,
            Ok(n) => n,
        };
        if n > MAX_LINE && buf.last() != Some(&b'\n') && skip_line(&mut lines).is_err() {
            break;
        }
        let text = String::from_utf8_lossy(&buf);
        let text = text.trim_end_matches(['\n', '\r']);
        // Written once the link is let go: a press never waits behind the log's file.
        let mut unknown_now: Vec<String> = Vec::new();
        let result = {
            let mut link = lock(link);
            let unknown = text.starts_with("unknown ");
            let before: Vec<String> = if unknown {
                link.unknown().into_iter().map(String::from).collect()
            } else {
                Vec::new()
            };
            let result = link.line(text, start.elapsed());
            // A name of the user's the game doesn't know ("Type a name", point 4): said in the session log, once, the new
            // one only (its orange is the GUI's).
            if result == Ok(true) && unknown {
                unknown_now = (link.unknown().into_iter())
                    .filter(|n| !before.iter().any(|b| b == n))
                    .map(String::from)
                    .collect();
            }
            // Another signature than its file's: not this add-on (a copied folder, a mix-up): never fed, ended.
            if let Some(said) = link.signature()
                && said != signature
            {
                let said = said.to_string();
                *link = GameLink::default();
                *lock(&shared.run) = Run::Broken;
                drop(link);
                session_log::quiet(&format!(
                    "game: an add-on said it is \"{said}\", its file \"{signature}\": ended"
                ));
                wake.set();
                return;
            }
            result
        };
        for name in unknown_now {
            session_log::quiet(&format!("game: {signature} doesn't know {name}"));
        }
        match result {
            Ok(true) => wake.set(),
            Ok(false) => {}
            Err(why) if logged < REFUSED_LOGGED => {
                logged += 1;
                let shown: String = text.chars().take(80).collect();
                session_log::quiet(&format!("game: a line refused ({why:?}): {shown}"));
            }
            Err(_) => {}
        }
    }
    lock(link).eof();
    session_log::quiet("game: an add-on's output closed");
}

/// Reads to the end of an over-long line.
fn skip_line(lines: &mut impl BufRead) -> std::io::Result<()> {
    let mut sink = Vec::new();
    loop {
        sink.clear();
        let n = lines.by_ref().take(4096).read_until(b'\n', &mut sink)?;
        if n == 0 || sink.last() == Some(&b'\n') {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drop is noted for the supervisor to write (never a file from the engine's step), once per command and reason.
    #[test]
    fn a_drop_is_said_once_until_it_changes() {
        let command = GameCommand::new("fake", "gear").unwrap();
        let mut log = SendLog::default();
        for _ in 0..3 {
            log.note(&command, Err(Dropped::NotConnected));
        }
        assert_eq!(log.to_say.len(), 1);
        log.note(&command, Err(Dropped::Unknown));
        log.note(&command, Ok(()));
        log.note(&command, Err(Dropped::Unknown));
        assert_eq!(
            log.to_say.len(),
            3,
            "another reason, then again after a send"
        );
        let log = Mutex::new(log);
        SendLog::say(&log);
        assert!(lock(&log).to_say.is_empty(), "written once");
        assert_eq!(lock(&log).take(), (1, 5));
    }
    use sidestick_core::game::link::Feed;

    /// Output to the game, its axes, through the writer: a value set before the writer exists (Switch on) goes at its
    /// start; commands keep their order; an axes wake takes the latest value when the writer gets to it (here after
    /// everything was queued: one line, 0.7, never the older ones).
    #[test]
    fn the_writer_sends_axes_in_order_and_the_latest() {
        let shared = Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(None),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        };
        let throttle = GameAxis::new("fake", "throttle").unwrap();
        let at = lock(&shared.axes).place(&throttle);
        // Before the writer: the wake is lost, not stuck.
        {
            let mut slots = lock(&shared.axes);
            assert!(slots.set_at(at, 0.25));
            assert!(!wake_writer(&shared), "no writer yet");
            slots.wake_lost();
        }
        let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
        *lock(&shared.writer) = Some(tx);
        if lock(&shared.axes).restarted() {
            assert!(wake_writer(&shared));
        }
        say(&shared, &["send lights_toggle".to_string()]);
        for v in [0.5, 0.6, 0.7] {
            let woken = lock(&shared.axes).set_at(at, v);
            if woken {
                assert!(wake_writer(&shared));
            }
        }
        say(&shared, &["send boost".to_string()]);
        lock(&shared.writer).take();
        let mut out = Vec::new();
        write_to_addon(rx, &shared, &mut out, "Fake game");
        let text = String::from_utf8(out).unwrap();
        assert_eq!(
            text.lines().collect::<Vec<_>>(),
            ["axis throttle 0.70000", "send lights_toggle", "send boost"]
        );
        assert_eq!(shared.axes_sent.load(Ordering::Relaxed), 1);
    }

    /// A command to an add-on whose writer is gone (it just died) isn't queued: `say` says so, so `send` counts it dropped.
    #[test]
    fn say_tells_when_nothing_was_queued() {
        let shared = Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(None),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        };
        let line = ["send lights_toggle".to_string()];
        assert!(!say(&shared, &line), "no writer");
        let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
        *lock(&shared.writer) = Some(tx);
        assert!(say(&shared, &line), "queued");
        drop(rx);
        assert!(!say(&shared, &line), "its writer thread gone");
    }

    /// A command the profile names just as its add-on starts (before its writer is there, or after) reaches it, before the
    /// `send` that follows; a profile switch while one is held forgets nothing, its stop still finds its key.
    #[test]
    fn a_profiles_commands_are_named_whenever_its_add_on_starts() {
        let file = crate::fake_addon::list_file();
        let profile = |to: &str| {
            let text = format!(
                "format = 1\n\n[[game]]\nname = \"fake\"\n\n[[typed]]\ngame = \"fake\"\nname = \"THEIRS\"\nsends = \"event\"\nmark = \"while-held\"\n\n\
                 [profile]\nname = \"P\"\n\n[[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
                 [[stack.action]]\nto = {{ game = \"fake\", {to} }}\n"
            );
            sidestick_core::config::parse_profile_seeded(&text, &[file.seed()]).unwrap()
        };
        let shared = Arc::new(Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Idle),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(None),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        });
        let addons = Addons {
            list: vec![(DeviceId::game("fake"), file.clone(), Arc::clone(&shared))],
            sends: Arc::default(),
            wake: Arc::new(WakeEvent::new().unwrap()),
            wanted: Arc::default(),
            stop: Arc::default(),
            supervisor: None,
            missing: Mutex::default(),
            unlisted: Mutex::default(),
            routes: Mutex::default(),
            held: Mutex::default(),
            held_places: Mutex::default(),
        };
        let name = |to: &str| {
            let p = profile(to);
            let mut e = sidestick_core::eval::Evaluator::default();
            e.step(&p, &InputState::new(), Duration::ZERO);
            addons.name_commands(&p, e.commands());
            e.commands().to_vec()
        };
        // The old key, before it runs: kept for its start.
        let gear = name("command = \"lights_toggle\"");
        let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
        *lock(&shared.writer) = Some(tx);
        // Another profile's, its writer there, its start not told yet: a copy this PC's catalogue lacks.
        let theirs = name("name = \"THEIRS\"");
        tell_start(&shared);
        let ms = Duration::from_millis;
        for line in ["hello 1 fake", "beat"] {
            lock(&shared.link).line(line, ms(0)).unwrap();
        }
        let one = BTreeMap::from([(0, None)]);
        assert_eq!(addons.hold(&one, &theirs, 1, ms(1)), (1, 0));
        // Back to the first one: the held one let go by its own key.
        assert_eq!(name("command = \"lights_toggle\""), gear);
        assert_eq!(addons.hold(&BTreeMap::new(), &gear, 2, ms(2)), (1, 0));
        let press = [GameSend {
            command: 0,
            on: true,
            act: Default::default(),
        }];
        assert_eq!(addons.send(&press, &gear, ms(3)), (1, 0));
        let told: Vec<String> = (rx.try_iter())
            .filter_map(|m| match m {
                ToAddon::Line(l) => Some(l),
                ToAddon::Axes => None,
            })
            .collect();
        assert_eq!(
            told,
            [
                // Named as the profile came, then again with the start's: the same to the add-on.
                "map typed-2 THEIRS",
                "mark typed-2 while-held",
                "map typed-1 FAKE_LIGHTS_TOGGLE",
                "map typed-2 THEIRS",
                "mark typed-2 while-held",
                "start typed-2",
                "stop typed-2",
                "send typed-1",
            ]
        );
    }

    /// The user's own values: named with an axis's ends as the profile comes, before anything on them; the axis under the link's
    /// key; a hold with where it lets go, told again first when the add-on died holding it.
    #[test]
    fn the_users_own_values_go_under_their_keys() {
        let file = crate::fake_addon::list_file();
        let device = "device = \"00000000-0000-0000-0000-000000000001\"";
        let text = format!(
            "format = 1\n\n[[game]]\nname = \"fake\"\n\n[profile]\nname = \"P\"\n\n\
             [[value]]\ngame = \"fake\"\nname = \"COWL_SET\"\nfor = \"axis\"\nrange = [0, 200]\n\n\
             [[value]]\ngame = \"fake\"\nname = \"L:DIAL\"\nfor = \"button\"\n\n\
             [[stack]]\nfrom = {{ {device}, axis = \"x\" }}\n[[stack.action]]\nto = {{ game = \"fake\", game_axis = \"COWL_SET\" }}\n\n\
             [[stack]]\nfrom = {{ {device}, button = 1 }}\n[[stack.action]]\nto = {{ game = \"fake\", name = \"L:DIAL\", hold = 1, then = 0.5 }}\n"
        );
        let profile = sidestick_core::config::parse_profile_seeded(&text, &[file.seed()]).unwrap();
        let mut e = sidestick_core::eval::Evaluator::default();
        e.step(&profile, &InputState::new(), Duration::ZERO);
        let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
        let shared = Arc::new(Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(Some(tx)),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        });
        let addon = DeviceId::game("fake");
        let addons = Addons {
            list: vec![(addon, file, Arc::clone(&shared))],
            sends: Arc::default(),
            wake: Arc::new(WakeEvent::new().unwrap()),
            wanted: Arc::default(),
            stop: Arc::default(),
            supervisor: None,
            missing: Mutex::default(),
            unlisted: Mutex::default(),
            routes: Mutex::default(),
            held: Mutex::default(),
            held_places: Mutex::default(),
        };
        let ms = Duration::from_millis;
        let hello = || {
            for line in ["hello 1 fake", "beat"] {
                lock(&shared.link).line(line, ms(0)).unwrap();
            }
        };
        hello();
        addons.name_commands(&profile, e.commands());
        addons.route_axes(e.game_axes(), e.game_rests(), &e.game_axes_driven());
        addons.set_axes(&[0.25], &[]);
        assert_eq!(
            lock(&shared.axes).take_lines(),
            ["axis typed-1 0.25000"],
            "its slot"
        );
        assert!(lock(&addons.unlisted).is_empty());
        let one = sidestick_core::game::value::Amount::thousandths(1000);
        let held = BTreeMap::from([(
            0,
            Some(HoldAt {
                at: one,
                then: Some(sidestick_core::game::value::Amount::thousandths(500)),
            }),
        )]);
        assert_eq!(addons.hold(&held, e.commands(), 1, ms(1)), (1, 0));
        // "Try it": one it uses under its key, another named first, once; nothing once its game is gone.
        let five = sidestick_core::game::value::Amount::thousandths(5000);
        for name in ["cowl_set", "NEW_SET", "NEW_SET"] {
            addons.try_own(addon, name, five);
        }
        write_own_tries(&shared, "fake", ms(2));
        addons.try_own(addon, "NEW_SET", five);
        write_own_tries(&shared, "fake", ms(5000));
        // It dies holding it, let go meanwhile.
        lock(&shared.link).eof();
        lock(&shared.owed).died(ms(4));
        addons.hold(&BTreeMap::new(), e.commands(), 1, ms(5));
        hello();
        addons.retell_held(addon, ms(7));
        let told: Vec<String> = (rx.try_iter())
            .filter_map(|m| match m {
                ToAddon::Line(l) => Some(l),
                ToAddon::Axes => None,
            })
            .collect();
        assert_eq!(
            told,
            [
                "value typed-1 COWL_SET",
                "ends typed-1 0 200 0",
                "value typed-2 L:DIAL",
                "start typed-2 1 0.5",
                "put typed-1 5",
                "value typed-3 NEW_SET",
                "put typed-3 5",
                "put typed-3 5",
                "start typed-2 1 0.5",
                "stop typed-2",
            ]
        );
    }

    /// A value held: another number is a second `start`, never a `stop` between (the brakes don't let go); told again with
    /// its number to an add-on that connects; a set and a step beside it; stopped at Off.
    #[test]
    fn a_held_value_changes_its_number_without_letting_go() {
        use sidestick_core::game::value::StepAct;
        let file = crate::fake_addon::list_file();
        let (tx, rx) = std::sync::mpsc::channel::<ToAddon>();
        let shared = Arc::new(Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(Some(tx)),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        });
        let device = DeviceId::game("fake");
        let addons = Addons {
            list: vec![(device, file, Arc::clone(&shared))],
            sends: Arc::default(),
            wake: Arc::new(WakeEvent::new().unwrap()),
            wanted: Arc::default(),
            stop: Arc::default(),
            supervisor: None,
            missing: Mutex::default(),
            unlisted: Mutex::default(),
            routes: Mutex::default(),
            held: Mutex::default(),
            held_places: Mutex::default(),
        };
        let ms = Duration::from_millis;
        for line in ["hello 1 fake", "beat"] {
            lock(&shared.link).line(line, ms(0)).unwrap();
        }
        let commands = ["brake", "heading"].map(|k| GameCommand::new("fake", k).unwrap());
        let a = |v: f64| sidestick_core::game::value::Amount::new(v).unwrap();
        let at = |v: f64| BTreeMap::from([(0, Some(a(v).into()))]);
        for (held, sent) in [(at(60.0), 1), (at(60.0), 0), (at(100.0), 1)] {
            assert_eq!(addons.hold(&held, &commands, 1, ms(1)), (sent, 0));
        }
        addons.retell_held(device, ms(2));
        let step = StepAct::Step {
            by: a(-5.0),
            wrap: true,
        };
        let sends = [step, StepAct::Set(a(90.0)), StepAct::Send].map(|act| GameSend {
            command: 1,
            on: true,
            act,
        });
        assert_eq!(
            addons.send(&sends, &commands, ms(3)),
            (2, 1),
            "no number: dropped"
        );
        // It dies holding it, the button is let go meanwhile: told once it's back, before anything else, once.
        lock(&shared.link).eof();
        lock(&shared.owed).died(ms(4));
        assert_eq!(addons.hold(&BTreeMap::new(), &commands, 1, ms(5)), (0, 1));
        for line in ["hello 1 fake", "beat"] {
            lock(&shared.link).line(line, ms(6)).unwrap();
        }
        addons.retell_held(device, ms(7));
        addons.retell_held(device, ms(8));
        addons.hold(&at(60.0), &commands, 1, ms(9));
        addons.stop_held(ms(10));
        let told: Vec<String> = (rx.try_iter())
            .filter_map(|m| match m {
                ToAddon::Line(l) => Some(l),
                ToAddon::Axes => None,
            })
            .collect();
        assert_eq!(
            told,
            [
                "start brake 60",
                "start brake 100",
                "start brake 100",
                "step heading -5 wrap",
                "put heading 90",
                "stop brake",
                "start brake 60",
                "stop brake",
            ]
        );
    }

    /// Lines past the cap are refused, the next line still read.
    #[test]
    fn a_long_line_is_refused_and_reading_goes_on() {
        let long = "x".repeat(MAX_LINE * 3);
        let text = format!("hello 1 fake\n{long}\nvalue hull 0 100\nset hull 50\n");
        let shared = Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(None),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        };
        let link = &shared.link;
        let wake = WakeEvent::new().unwrap();
        read(text.as_bytes(), &shared, "fake", &wake, Instant::now());
        let mut game = sidestick_core::game::GameInputs::new("fake");
        game.value("hull");
        let mut out = InputState::new();
        assert_eq!(
            lock(link).feed(&game, game.controls(), Duration::ZERO, &mut out),
            Feed::Live
        );
        assert_eq!(out.len(), 2, "the hull and the heartbeat");
        assert_eq!(lock(link).take_counts(), (4, 1));
    }

    /// The folder: a known add-on taken with its exe beside its file; an unknown signature, a list file that doesn't
    /// read, a folder without one: not; a signature claimed by two folders: neither.
    #[test]
    fn the_folder_takes_known_add_ons_only() {
        let dir = std::env::temp_dir().join(format!("sidestick-addons-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let write = |sub: &str, text: &str| {
            std::fs::create_dir_all(dir.join(sub)).unwrap();
            std::fs::write(dir.join(sub).join("addon.toml"), text).unwrap();
        };
        let file = |signature: &str| {
            format!(
                "format = 1\nsignature = \"{signature}\"\ngame = \"G\"\nreads = \"1\"\nexe = \"g.exe\"\n"
            )
        };
        write("fake", crate::fake_addon::LIST_FILE);
        write("unknown", &file("someone-elses"));
        write("broken", "format = 1\n");
        std::fs::create_dir_all(dir.join("empty")).unwrap();
        let Found {
            addons: found,
            refused,
        } = scan(&dir, &["fake", "twice"]);
        assert!(
            matches!(refused[0].1, Refusal::Unreadable(_)),
            "{refused:?}"
        );
        assert_eq!(found.len(), 1);
        assert_eq!(
            refused,
            [
                ("broken".into(), refused[0].1.clone()),
                ("unknown".into(), Refusal::NotOurs("someone-elses".into())),
            ]
        );
        assert_eq!(found[0].file, crate::fake_addon::list_file());
        assert_eq!(found[0].exe, dir.join("fake").join("fake-addon.exe"));
        assert_eq!(found[0].dir.as_deref(), Some(dir.join("fake").as_path()));
        assert_eq!(found[0].device, DeviceId::game("fake"));
        assert!(
            found[0].args.is_empty(),
            "a folder's add-on gets no arguments"
        );
        write("twice-a", &file("twice"));
        write("twice-b", &file("twice"));
        let Found {
            addons: found,
            refused,
        } = scan(&dir, &["fake", "twice"]);
        assert_eq!(found.len(), 1, "\"twice\" claimed by two folders: neither");
        assert!(refused.contains(&("twice-a".into(), Refusal::Twice("twice".into()))));
        assert!(refused.contains(&("twice-b".into(), Refusal::Twice("twice".into()))));
        assert!(scan(&dir, KNOWN).addons.is_empty(), "nothing ships yet");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(
            scan(&dir, &["fake"]).addons.is_empty(),
            "no folder: nothing"
        );
    }

    /// A `hello` with another signature than its file's: never fed, the add-on marked broken (ended by the supervisor).
    #[test]
    fn another_signature_than_its_files_is_refused() {
        let shared = Shared {
            link: Mutex::new(GameLink::default()),
            run: Mutex::new(Run::Running),
            again: AtomicBool::new(false),
            trial: Mutex::new(None),
            own_tries: Mutex::default(),
            writer: Mutex::new(None),
            axes: Mutex::default(),
            axes_sent: Default::default(),
            owed: Mutex::default(),
        };
        let wake = WakeEvent::new().unwrap();
        let text = "hello 1 star-citizen\nvalue hull 0 100\nset hull 50\n";
        read(text.as_bytes(), &shared, "fake", &wake, Instant::now());
        assert_eq!(*lock(&shared.run), Run::Broken);
        assert_eq!(lock(&shared.link).signature(), None);
    }

    /// A kept pick forgotten only when its add-on connected and the look says that very pick is gone.
    #[test]
    fn a_gone_pick_is_forgotten_once_connected() {
        use sidestick_core::game::addon::{FileTrouble, LastTry};
        let looked = |path: &str, there| Some((path.to_string(), there));
        assert_eq!(
            pick_on_disk(Some("a.dll"), looked("a.dll", false).as_ref()),
            Some(false)
        );
        assert_eq!(
            pick_on_disk(Some("b.dll"), looked("a.dll", false).as_ref()),
            None,
            "an older pick's look"
        );
        assert_eq!(pick_on_disk(Some("a.dll"), None), None, "not looked at yet");
        assert_eq!(
            pick_on_disk(None, looked("a.dll", false).as_ref()),
            None,
            "no pick"
        );
        assert!(forget_pick(LastTry::Found, Some(false)));
        assert!(!forget_pick(LastTry::Found, Some(true)), "still there");
        assert!(!forget_pick(LastTry::Found, None), "no answer yet");
        assert!(
            !forget_pick(LastTry::Failed(FileTrouble::NotFound), Some(false)),
            "not connected"
        );
    }
}
