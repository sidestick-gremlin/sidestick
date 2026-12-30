//! The vJoy backend, through `vJoyInterface.dll`.
//!
//! The DLL is loaded from vJoy's install folder by its full path, never through the DLL search path (which
//! another program could plant a DLL in). Works with the original vJoy 2.1.9 and the maintained
//! BrunnerInnovation fork: both ship the same interface.
//!
//! vJoy allows one feeder per device: [`VJoyOutput::open`] takes the devices a profile needs and refuses
//! any that another program (Joystick Gremlin, for example) holds. Dropping it sets everything it drove
//! back to neutral and gives the devices back.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};
use sidestick_core::eval::Outputs;
use sidestick_core::input::{Axis, HatValue};
use sidestick_core::output::{VJoyAxis, VJoyId};
use windows::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegGetValueW,
};
use windows::core::w;

use crate::{
    HatKind, Holds, OutputBackend, OutputError, VJoyDevice, VJoyEvent, VJoyStatus, axis_to_raw,
    axis_usage, hat_to_continuous, hat_to_discrete, raw_to_axis,
};

/// `VjdStat` in vJoy's header.
const VJD_STAT_OWN: i32 = 0;
const VJD_STAT_FREE: i32 = 1;
const VJD_STAT_BUSY: i32 = 2;
const VJD_STAT_MISS: i32 = 3;

type FnVoid = unsafe extern "C" fn() -> i32;
type FnId = unsafe extern "C" fn(u32) -> i32;
type FnAxisExist = unsafe extern "C" fn(u32, u32) -> i32;
type FnAxisRange = unsafe extern "C" fn(u32, u32, *mut i32) -> i32;
type FnSetAxis = unsafe extern "C" fn(i32, u32, u32) -> i32;
type FnSetBtn = unsafe extern "C" fn(i32, u32, u8) -> i32;
type FnSetDiscPov = unsafe extern "C" fn(i32, u32, u8) -> i32;
type FnSetContPov = unsafe extern "C" fn(u32, u32, u8) -> i32;
type FnDriverMatch = unsafe extern "C" fn(*mut u16, *mut u16) -> i32;
type FnRelinquish = unsafe extern "C" fn(u32);

/// The functions we use. Copied out of the library, which [`VJoy`] keeps loaded as long as they live.
struct Api {
    enabled: FnVoid,
    driver_match: FnDriverMatch,
    exists: FnId,
    status: FnId,
    owner_pid: FnId,
    acquire: FnId,
    relinquish: FnRelinquish,
    buttons: FnId,
    disc_povs: FnId,
    cont_povs: FnId,
    axis_exist: FnAxisExist,
    axis_min: FnAxisRange,
    axis_max: FnAxisRange,
    set_axis: FnSetAxis,
    set_btn: FnSetBtn,
    set_disc_pov: FnSetDiscPov,
    set_cont_pov: FnSetContPov,
}

/// The loaded vJoy interface.
pub struct VJoy {
    api: Api,
    path: PathBuf,
    // Last, so the functions above are never called after the library is unloaded.
    _library: Library,
}

impl std::fmt::Debug for VJoy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VJoy").field("path", &self.path).finish()
    }
}

/// The DLL and driver versions, as vJoy reports them (`0x219` = 2.1.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Versions {
    pub dll: u16,
    pub driver: u16,
}

impl Versions {
    pub fn matching(self) -> bool {
        self.dll == self.driver
    }
}

/// `0x219` → "2.1.9".
pub fn version_string(v: u16) -> String {
    format!("{}.{}.{}", v >> 8, (v >> 4) & 0xF, v & 0xF)
}

impl VJoy {
    /// Loads `vJoyInterface.dll` from vJoy's install folder, once per process: every later call shares it, and it
    /// stays loaded for the app's life. Loaded a second time after it was let go, the DLL fails to start (its hidden
    /// window's class is still registered: "Call to RegisterClassEx failed!" in a message box that
    /// waits), which hung the GUI's helper restarted after a crash.
    pub fn load() -> Result<Arc<Self>, OutputError> {
        static LOADED: std::sync::Mutex<Option<Arc<VJoy>>> = std::sync::Mutex::new(None);
        let mut loaded = LOADED
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(vjoy) = loaded.as_ref() {
            return Ok(Arc::clone(vjoy));
        }
        let vjoy = Self::load_once()?;
        *loaded = Some(Arc::clone(&vjoy));
        Ok(vjoy)
    }

    fn load_once() -> Result<Arc<Self>, OutputError> {
        let candidates = dll_candidates();
        let path = candidates.iter().find(|p| p.is_file()).ok_or_else(|| {
            let looked: Vec<String> = candidates.iter().map(|p| p.display().to_string()).collect();
            OutputError::NotInstalled(format!("no vJoyInterface.dll in {}", looked.join(", ")))
        })?;
        unsafe {
            // vJoy's folder joins the search path for the DLL's own dependencies (its C runtime), only.
            let library = Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH)
                .map_err(|e| OutputError::NotInstalled(format!("{}: {e}", path.display())))?;
            let missing = |e: libloading::Error| {
                OutputError::NotInstalled(format!("{}: {e}", path.display()))
            };
            macro_rules! get {
                ($name:literal) => {
                    *library.get($name).map_err(missing)?
                };
            }
            let api = Api {
                enabled: get!("vJoyEnabled"),
                driver_match: get!("DriverMatch"),
                exists: get!("isVJDExists"),
                status: get!("GetVJDStatus"),
                owner_pid: get!("GetOwnerPid"),
                acquire: get!("AcquireVJD"),
                relinquish: get!("RelinquishVJD"),
                buttons: get!("GetVJDButtonNumber"),
                disc_povs: get!("GetVJDDiscPovNumber"),
                cont_povs: get!("GetVJDContPovNumber"),
                axis_exist: get!("GetVJDAxisExist"),
                axis_min: get!("GetVJDAxisMin"),
                axis_max: get!("GetVJDAxisMax"),
                set_axis: get!("SetAxis"),
                set_btn: get!("SetBtn"),
                set_disc_pov: get!("SetDiscPov"),
                set_cont_pov: get!("SetContPov"),
            };
            Ok(Arc::new(Self {
                api,
                path: path.clone(),
                _library: library,
            }))
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Whether the vJoy driver is enabled.
    pub fn enabled(&self) -> bool {
        unsafe { (self.api.enabled)() != 0 }
    }

    pub fn versions(&self) -> Versions {
        let (mut dll, mut driver) = (0, 0);
        unsafe { (self.api.driver_match)(&mut dll, &mut driver) };
        Versions { dll, driver }
    }

    /// Every configured vJoy device.
    pub fn devices(&self) -> Vec<VJoyDevice> {
        (VJoyId::MIN..=VJoyId::MAX)
            .map(VJoyId)
            .filter(|&id| self.exists(id))
            .map(|id| self.device(id))
            .collect()
    }

    /// Whether this vJoy device is set up, without reading its layout: go / no-go at launch needs no more.
    pub fn exists(&self, id: VJoyId) -> bool {
        unsafe { (self.api.exists)(id.0.into()) != 0 }
    }

    pub fn device(&self, id: VJoyId) -> VJoyDevice {
        let n = u32::from(id.0);
        let api = &self.api;
        unsafe {
            let status = match (api.status)(n) {
                VJD_STAT_OWN => VJoyStatus::Ours,
                VJD_STAT_FREE => VJoyStatus::Free,
                VJD_STAT_BUSY => {
                    let pid = (api.owner_pid)(n);
                    VJoyStatus::Busy {
                        owner: u32::try_from(pid).ok().filter(|&p| p > 0),
                    }
                }
                VJD_STAT_MISS => VJoyStatus::Missing,
                _ => VJoyStatus::Unknown,
            };
            // vJoy's own descriptor first (what Windows gives the device): vJoyInterface's answer can be all 8 axes
            // for a device set smaller. The DLL when the registry can't be read.
            let axes = match registry_axes(n) {
                Some(usages) => (Axis::ALL.into_iter())
                    .filter(|&a| usages.contains(&axis_usage(a)))
                    .collect(),
                None => (Axis::ALL.into_iter())
                    .filter(|&a| (api.axis_exist)(n, axis_usage(a)) != 0)
                    .collect(),
            };
            let cont = (api.cont_povs)(n).max(0);
            let disc = (api.disc_povs)(n).max(0);
            let (hats, hat_kind) = if disc > 0 {
                (disc, HatKind::Discrete)
            } else {
                (cont, HatKind::Continuous)
            };
            VJoyDevice {
                id,
                status,
                axes,
                buttons: (api.buttons)(n).max(0) as u16,
                hats: hats as u8,
                hat_kind,
            }
        }
    }
}

/// Where vJoy keeps its DLL: `x64` in [`vjoy_folders`].
fn dll_candidates() -> Vec<PathBuf> {
    (vjoy_folders().into_iter())
        .map(|f| f.join("x64").join("vJoyInterface.dll"))
        .collect()
}

/// vJoy's folders we trust, for its DLL and its tools (run as admin by the pre-map, DESIGN.md "vJoy control", 6):
/// the install folder from its uninstall entry in HKLM (written by its installer, admin only; the same entry for
/// 2.1.9 and the 2.2.2.0 fork), else `vJoy` in the real Program Files (the known folder, from HKLM). Never the
/// `ProgramFiles` environment variable, nor a folder found some other way: any program running as the user can set
/// those, and would get its own `vJoyConfig.exe` run through our admin prompt.
pub fn vjoy_folders() -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = install_location().into_iter().map(PathBuf::from).collect();
    if let Some(program_files) = program_files() {
        folders.push(program_files.join("vJoy"));
    }
    folders.dedup();
    folders
}

/// The real Program Files folder (`FOLDERID_ProgramFiles`), not the environment variable.
fn program_files() -> Option<PathBuf> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_ProgramFiles, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text.filter(|s| !s.is_empty()).map(PathBuf::from)
    }
}

/// The axis usages vJoy device `n` declares, from the report descriptor vJoyConf writes (`…\vjoy\Parameters\
/// DeviceNN`, `HidReportDescriptor`). None when it can't be read (then vJoyInterface is asked).
fn registry_axes(n: u32) -> Option<std::collections::BTreeSet<u32>> {
    let key = windows::core::HSTRING::from(format!(
        r"SYSTEM\CurrentControlSet\Services\vjoy\Parameters\Device{n:02}"
    ));
    let mut buffer = vec![0u8; 4096];
    let mut size = buffer.len() as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            &key,
            w!("HidReportDescriptor"),
            RRF_RT_REG_BINARY,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result.is_err() {
        return None;
    }
    buffer.truncate(size as usize);
    Some(crate::descriptor_axis_usages(&buffer))
}

fn install_location() -> Option<String> {
    let mut buffer = [0u16; 520];
    let mut size = size_of_val(&buffer) as u32;
    let result = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(
                r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\{8E31F76F-74C3-47F1-9550-E041EEDC5FBB}_is1"
            ),
            w!("InstallLocation"),
            RRF_RT_REG_SZ,
            None,
            Some(buffer.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if result.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    Some(String::from_utf16_lossy(&buffer[..len])).filter(|s| !s.is_empty())
}

/// A vJoy device we hold, and what we last sent it.
#[derive(Debug)]
struct Held {
    info: VJoyDevice,
    /// Raw (min, max) of each axis the device has.
    ranges: BTreeMap<Axis, (i32, i32)>,
    axes: BTreeMap<Axis, i32>,
    buttons: BTreeMap<u16, bool>,
    hats: BTreeMap<u8, HatValue>,
    /// When we last wrote anything to it.
    last_write: Instant,
    /// A write failed (vJoy's driver restarted and the DLL let go of every device): since when and
    /// when we last tried to take it again. Writes only fill the cache meanwhile; taken again, the whole cache goes.
    lost: Option<Lost>,
}

#[derive(Debug, Clone, Copy)]
struct Lost {
    since: Instant,
    last_try: Instant,
}

/// The vJoy devices a profile writes to, held for as long as this lives.
#[derive(Debug)]
pub struct VJoyOutput {
    vjoy: Arc<VJoy>,
    held: BTreeMap<VJoyId, Held>,
    /// Where each axis rests, as the profile says (a one-sided one at its low end): neutral puts it
    /// there, a crash included. One the profile never named rests in the middle.
    rest: BTreeMap<VJoyAxis, f64>,
    /// What happened to the devices since the last [`VJoyOutput::take_events`] (for the session log).
    events: Vec<VJoyEvent>,
}

impl VJoyOutput {
    /// Where the axes rest from now on (the profile's, at a switch or an edit): what neutral writes.
    pub fn set_rest(&mut self, rest: BTreeMap<VJoyAxis, f64>) {
        self.rest = rest;
    }

    /// A clean Off: buttons and hats let go at once,
    /// the axes glide to their rest over `over`, then neutral as ever. Never on a crash: the fail-safe writes rest at
    /// once.
    pub fn ease_to_rest(&mut self, over: Duration) {
        const STEP: Duration = Duration::from_millis(5);
        let mut from = Outputs::default();
        for (&device, held) in &self.held {
            for (&axis, &raw) in &held.axes {
                if let Some(&(min, max)) = held.ranges.get(&axis) {
                    from.axes
                        .insert(VJoyAxis { device, axis }, crate::raw_to_axis(raw, min, max));
                }
            }
        }
        let start = Instant::now();
        let mut first = true;
        loop {
            let t = (start.elapsed().as_secs_f64() / over.as_secs_f64()).min(1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            let mut now = Outputs::default();
            for (target, &v) in &from.axes {
                let rest = self.rest.get(target).copied().unwrap_or(0.0);
                now.axes.insert(*target, v + (rest - v) * eased);
            }
            // The buttons and hats: up with the first frame.
            if std::mem::take(&mut first) {
                for (&device, held) in &self.held {
                    use sidestick_core::output::{VJoyButton, VJoyHat};
                    for &button in held.buttons.keys() {
                        now.buttons.insert(VJoyButton { device, button }, false);
                    }
                    for &hat in held.hats.keys() {
                        now.hats.insert(VJoyHat { device, hat }, HatValue::Centered);
                    }
                }
            }
            if self.write(&now).is_err() || t >= 1.0 {
                return;
            }
            std::thread::sleep(STEP);
        }
    }

    /// Takes these vJoy devices. Fails, giving back any already taken, if one is missing or in use.
    pub fn open(vjoy: Arc<VJoy>, ids: &[VJoyId]) -> Result<Self, OutputError> {
        if !vjoy.enabled() {
            return Err(OutputError::Disabled);
        }
        let mut out = Self {
            vjoy,
            held: BTreeMap::new(),
            rest: BTreeMap::new(),
            events: Vec::new(),
        };
        for &id in ids {
            if out.held.contains_key(&id) {
                continue;
            }
            let info = out.vjoy.device(id);
            match info.status {
                VJoyStatus::Free | VJoyStatus::Ours => {}
                VJoyStatus::Busy { owner } => return Err(OutputError::Busy { id, owner }),
                VJoyStatus::Missing | VJoyStatus::Unknown => return Err(OutputError::Missing(id)),
            }
            let n = u32::from(id.0);
            let api = &out.vjoy.api;
            if unsafe { (api.acquire)(n) } == 0 {
                return Err(OutputError::AcquireFailed(id));
            }
            if !crate::vjoy_window::guard() && !out.events.contains(&VJoyEvent::Unguarded) {
                out.events.push(VJoyEvent::Unguarded);
            }
            let ranges = info
                .axes
                .iter()
                .map(|&axis| {
                    let (mut min, mut max) = (0, 0x7FFF);
                    unsafe {
                        (api.axis_min)(n, axis_usage(axis), &mut min);
                        (api.axis_max)(n, axis_usage(axis), &mut max);
                    }
                    (axis, (min, max))
                })
                .collect();
            out.held.insert(
                id,
                Held {
                    info,
                    ranges,
                    axes: BTreeMap::new(),
                    buttons: BTreeMap::new(),
                    hats: BTreeMap::new(),
                    last_write: Instant::now(),
                    lost: None,
                },
            );
            // Every axis centered, the ones the profile doesn't use too (vJoy may hand them over at 0, which
            // is one end of the axis). They stay in the cache, so they go back to center on exit as well.
            let axes = out.held[&id].info.axes.clone();
            for axis in axes {
                out.set_axis(id, axis, 0.0)?;
            }
        }
        Ok(out)
    }

    /// Writes one value again to every device nothing was written to for `idle` (EDGE_CASES V4).
    ///
    /// vJoy only sends a report when it's written to, and a program that starts reading a vJoy device later
    /// (a game launched while we run) sees zeros until the next report. A report always carries the whole
    /// device, so one value written again is enough. Devices in use are written to anyway: they cost nothing.
    ///
    /// It also notices a device lost while nothing changes and tries lost devices again: an error once one
    /// stayed lost past [`VJOY_GIVE_UP`](crate::VJOY_GIVE_UP).
    pub fn keep_alive(&mut self, idle: Duration) -> Result<(), OutputError> {
        let api = &self.vjoy.api;
        for (&id, held) in &mut self.held {
            if held.lost.is_some() || held.last_write.elapsed() < idle {
                continue;
            }
            let n = id.0.into();
            let sent = if let Some((&axis, &raw)) = held.axes.iter().next() {
                unsafe { (api.set_axis)(raw, n, axis_usage(axis)) != 0 }
            } else if let Some((&button, &pressed)) = held.buttons.iter().next() {
                unsafe { (api.set_btn)(pressed.into(), n, button as u8) != 0 }
            } else {
                true
            };
            held.last_write = Instant::now();
            if !sent {
                mark_lost(&self.vjoy, &mut self.events, id, held);
            }
        }
        self.retake(false)
    }

    /// What happened to the devices since the last call: lost, taken again (the session log).
    pub fn take_events(&mut self) -> Vec<VJoyEvent> {
        std::mem::take(&mut self.events)
    }

    /// The devices held, as they were when taken.
    pub fn devices(&self) -> impl Iterator<Item = &VJoyDevice> {
        self.held.values().map(|h| &h.info)
    }

    /// What this device holds now, as last written (the live output window, DESIGN.md "Live output display"):
    /// read from our own cache, never from the driver. `None` if it isn't held.
    pub fn holds(&self, id: VJoyId) -> Option<Holds> {
        let held = self.held.get(&id)?;
        let axes = held
            .info
            .axes
            .iter()
            .map(|&axis| {
                let (min, max) = held.ranges.get(&axis).copied().unwrap_or((0, 0x7FFF));
                let raw = held.axes.get(&axis).copied().unwrap_or((min + max) / 2);
                let rest = (self.rest.get(&VJoyAxis { device: id, axis })).copied();
                (axis, raw_to_axis(raw, min, max), rest.unwrap_or(0.0))
            })
            .collect();
        Some(Holds {
            axes,
            buttons: (held.buttons.iter())
                .filter(|&(_, &pressed)| pressed)
                .map(|(&b, _)| b)
                .collect(),
            hats: (held.hats.iter())
                .filter(|&(_, &v)| v != HatValue::Centered)
                .map(|(&h, &v)| (h, v))
                .collect(),
        })
    }

    /// Tries to take every lost device again (at most every [`VJOY_RETRY`](crate::VJOY_RETRY), or at once when
    /// `now`), then sends it everything we hold, unchanged values too: a device back from a driver restart holds
    /// nothing of ours. An error for a device still lost past [`VJOY_GIVE_UP`](crate::VJOY_GIVE_UP).
    fn retake(&mut self, now: bool) -> Result<(), OutputError> {
        let api = &self.vjoy.api;
        for (&id, held) in &mut self.held {
            let Some(lost) = held.lost else {
                continue;
            };
            match crate::retake_due(lost.since.elapsed(), lost.last_try.elapsed(), now) {
                crate::Retake::Wait => continue,
                crate::Retake::GiveUp => return Err(OutputError::Lost(id)),
                crate::Retake::Try => {}
            }
            held.lost = Some(Lost {
                last_try: Instant::now(),
                ..lost
            });
            let n = u32::from(id.0);
            // The DLL may still think it holds the device: let go first, so it opens a fresh handle.
            unsafe { (api.relinquish)(n) };
            if !matches!(self.vjoy.device(id).status, VJoyStatus::Free)
                || unsafe { (api.acquire)(n) } == 0
            {
                continue;
            }
            if resend(api, id, held) {
                held.lost = None;
                held.last_write = Instant::now();
                self.events.push(VJoyEvent::Retaken {
                    id,
                    after: lost.since.elapsed(),
                });
            }
        }
        Ok(())
    }

    fn set_axis(&mut self, id: VJoyId, axis: Axis, v: f64) -> Result<(), OutputError> {
        let held = self.held.get_mut(&id).ok_or(OutputError::NotOpen(id))?;
        // An axis the device doesn't have: nothing to write (the health check reports it).
        let Some(&(min, max)) = held.ranges.get(&axis) else {
            return Ok(());
        };
        let raw = axis_to_raw(v, min, max);
        if held.axes.insert(axis, raw) != Some(raw) && held.lost.is_none() {
            held.last_write = Instant::now();
            if unsafe { (self.vjoy.api.set_axis)(raw, id.0.into(), axis_usage(axis)) } == 0 {
                mark_lost(&self.vjoy, &mut self.events, id, held);
            }
        }
        Ok(())
    }

    fn set_button(&mut self, id: VJoyId, button: u16, pressed: bool) -> Result<(), OutputError> {
        let held = self.held.get_mut(&id).ok_or(OutputError::NotOpen(id))?;
        let Ok(n) = u8::try_from(button) else {
            return Ok(());
        };
        if button == 0 || button > held.info.buttons {
            return Ok(());
        }
        if held.buttons.insert(button, pressed) != Some(pressed) && held.lost.is_none() {
            held.last_write = Instant::now();
            if unsafe { (self.vjoy.api.set_btn)(pressed.into(), id.0.into(), n) } == 0 {
                mark_lost(&self.vjoy, &mut self.events, id, held);
            }
        }
        Ok(())
    }

    fn set_hat(&mut self, id: VJoyId, hat: u8, value: HatValue) -> Result<(), OutputError> {
        let held = self.held.get_mut(&id).ok_or(OutputError::NotOpen(id))?;
        if hat == 0 || hat > held.info.hats {
            return Ok(());
        }
        if held.hats.insert(hat, value) != Some(value) && held.lost.is_none() {
            held.last_write = Instant::now();
            if !send_hat(&self.vjoy.api, id, held.info.hat_kind, hat, value) {
                mark_lost(&self.vjoy, &mut self.events, id, held);
            }
        }
        Ok(())
    }
}

/// A write to this device failed: it's lost until taken again.
fn mark_lost(vjoy: &VJoy, events: &mut Vec<VJoyEvent>, id: VJoyId, held: &mut Held) {
    if held.lost.is_none() {
        let now = Instant::now();
        held.lost = Some(Lost {
            since: now,
            last_try: now,
        });
        events.push(VJoyEvent::Lost {
            id,
            status: vjoy.device(id).status,
        });
    }
}

fn send_hat(api: &Api, id: VJoyId, kind: HatKind, hat: u8, value: HatValue) -> bool {
    let n = id.0.into();
    unsafe {
        match kind {
            HatKind::Discrete => (api.set_disc_pov)(hat_to_discrete(value), n, hat) != 0,
            HatKind::Continuous => (api.set_cont_pov)(hat_to_continuous(value), n, hat) != 0,
        }
    }
}

/// Everything held, sent again whatever vJoy had (a device taken again). False at the first write that fails.
fn resend(api: &Api, id: VJoyId, held: &Held) -> bool {
    let n = u32::from(id.0);
    let axes = (held.axes.iter())
        .all(|(&axis, &raw)| unsafe { (api.set_axis)(raw, n, axis_usage(axis)) != 0 });
    let buttons = || {
        (held.buttons.iter()).all(|(&b, &pressed)| match u8::try_from(b) {
            Ok(b) => unsafe { (api.set_btn)(pressed.into(), n, b) != 0 },
            Err(_) => true,
        })
    };
    let hats =
        || (held.hats.iter()).all(|(&hat, &v)| send_hat(api, id, held.info.hat_kind, hat, v));
    axes && buttons() && hats()
}

impl OutputBackend for VJoyOutput {
    fn write(&mut self, outputs: &Outputs) -> Result<(), OutputError> {
        for (target, &v) in &outputs.axes {
            self.set_axis(target.device, target.axis, v)?;
        }
        for (target, &pressed) in &outputs.buttons {
            self.set_button(target.device, target.button, pressed)?;
        }
        for (target, &value) in &outputs.hats {
            self.set_hat(target.device, target.hat, value)?;
        }
        self.retake(false)
    }

    fn neutral(&mut self) {
        let mut neutral = Outputs::default();
        for (&device, held) in &self.held {
            use sidestick_core::output::{VJoyButton, VJoyHat};
            for &axis in held.axes.keys() {
                let target = VJoyAxis { device, axis };
                neutral
                    .axes
                    .insert(target, self.rest.get(&target).copied().unwrap_or(0.0));
            }
            for &button in held.buttons.keys() {
                neutral.buttons.insert(VJoyButton { device, button }, false);
            }
            for &hat in held.hats.keys() {
                neutral
                    .hats
                    .insert(VJoyHat { device, hat }, HatValue::Centered);
            }
        }
        let _ = self.write(&neutral);
        // A device still lost: one last try now, so neutral lands if vJoy is back (the fail-safe).
        let _ = self.retake(true);
    }
}

impl Drop for VJoyOutput {
    fn drop(&mut self) {
        self.neutral();
        for &id in self.held.keys() {
            unsafe { (self.vjoy.api.relinquish)(id.0.into()) };
        }
    }
}
