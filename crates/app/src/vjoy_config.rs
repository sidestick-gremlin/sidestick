//! vJoy's own tools, run by the pre-map's second part (DESIGN.md "vJoy control", point 6): `vJoyConfig.exe` reads
//! the setup (no admin rights) and adds devices (admin rights: one UAC prompt per batch); `vJoyConf.exe` is vJoy's
//! own settings window. The tool always exits 0 and prints nothing when it fails (without admin rights, say), so a
//! change is checked by reading the setup again, never by its exit code.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use sidestick_core::output::VJoyId;
use sidestick_core::vjoy_setup::{self, VJoySetup};
use sidestick_gui::model::VJoyOutcome;
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_SUCCESS, GetLastError, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_ANY, RegGetValueW};
use windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows_sys::Win32::System::Threading::{INFINITE, WaitForSingleObject};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SW_HIDE, SW_SHOWNORMAL};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
/// How long the driver may take to come back after a change (~5 s seen).
const COMES_BACK: Duration = Duration::from_secs(20);
/// After this long the elevated batch is said "still running" (one restart per batch, `-l`); it's waited for until its
/// process ends anyway: it's elevated, so we can't end it, and vJoy mustn't be taken while it changes.
const BATCH: u32 = 60_000;

/// The elevated batch ran past [`BATCH`] and still runs: the pre-map says so instead of "setting up".
static STILL_RUNNING: AtomicBool = AtomicBool::new(false);

/// Whether vJoy's change runs past [`BATCH`] (the pre-map's busy line).
pub fn still_running() -> bool {
    STILL_RUNNING.load(Ordering::Relaxed)
}

/// How "Turn vJoy on" ended ([`Tools::enable`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnedOn {
    /// The driver answers enabled.
    On,
    /// Windows' admin prompt was declined: nothing changed.
    Declined,
    /// Still off, why in the CLI's English (the session log).
    Failed(String),
}

impl TurnedOn {
    /// What the doctor's card shows: nothing once on (the card goes).
    pub fn card(&self) -> Option<sidestick_gui::model::TurnVjoyOn> {
        match self {
            TurnedOn::On => None,
            TurnedOn::Declined => Some(sidestick_gui::model::TurnVjoyOn::Declined),
            TurnedOn::Failed(_) => Some(sidestick_gui::model::TurnVjoyOn::Failed),
        }
    }
}

/// Where vJoy's tools are.
#[derive(Debug, Clone)]
pub struct Tools {
    config: PathBuf,
    settings: PathBuf,
}

/// vJoy's tools, only from vJoy's trusted folders ([`sidestick_output::vjoy::vjoy_folders`]: HKLM's install folder
/// or the real Program Files, never the environment): `vJoyConfig.exe` runs as admin, so one planted elsewhere must
/// never be picked. None, with a line in the session log, when it isn't there.
pub fn tools() -> Option<Tools> {
    let folders = sidestick_output::vjoy::vjoy_folders();
    for folder in &folders {
        let folder = folder.join("x64");
        let config = folder.join("vJoyConfig.exe");
        if config.is_file() {
            return Some(Tools {
                config,
                settings: folder.join("vJoyConf.exe"),
            });
        }
    }
    // Once a run: the dialog asks every frame.
    static SAID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SAID.swap(true, std::sync::atomic::Ordering::Relaxed) {
        return None;
    }
    let looked: Vec<String> = folders.iter().map(|f| f.display().to_string()).collect();
    crate::session_log::quiet(&format!(
        "vjoy: no vJoyConfig.exe in vJoy's folders ({}): vJoy's tools refused anywhere else",
        looked.join(", ")
    ));
    None
}

/// `cmd.exe` by its full path in System32: never found through the search path or App Paths (both writable by any
/// program running as the user), since it runs as admin.
fn cmd_exe() -> Result<PathBuf, String> {
    let mut buffer = [0u16; 260];
    let len = unsafe { GetSystemDirectoryW(buffer.as_mut_ptr(), buffer.len() as u32) } as usize;
    if len == 0 || len >= buffer.len() {
        return Err("Windows' system folder not found".into());
    }
    Ok(PathBuf::from(String::from_utf16_lossy(&buffer[..len])).join("cmd.exe"))
}

impl Tools {
    /// A read-only call: what the tool prints.
    fn read(&self, args: &[String]) -> Result<String, String> {
        let out = std::process::Command::new(&self.config)
            .args(args)
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("couldn't run {}: {e}", self.config.display()))?;
        Ok(String::from_utf8_lossy(&out.stdout).into_owned())
    }

    /// `vJoyConfig -t`: each device there or missing.
    pub fn status(&self) -> Result<Vec<(VJoyId, bool)>, String> {
        let status = vjoy_setup::parse_status(&self.read(&["-t".into()])?);
        if status.is_empty() {
            return Err("vJoy's tool listed no device (is the vJoy driver there?)".into());
        }
        Ok(status)
    }

    /// `vJoyConfig -t -c 1 … 16`: the report (each device as the command that makes it again), and its reading.
    pub fn report(&self) -> Result<(String, Vec<(VJoyId, VJoySetup)>), String> {
        let mut args = vec!["-t".to_string(), "-c".to_string()];
        args.extend((VJoyId::MIN..=VJoyId::MAX).map(|n| n.to_string()));
        let text = self.read(&args)?;
        let setups = vjoy_setup::parse_report(&text)?;
        Ok((text, setups))
    }

    /// Grows `grow` (vJoy devices set up here, only up: their extra axes, force feedback and kind of hats as they
    /// are now) and adds `add` (only where `-t` says the device is missing), DESIGN.md "vJoy control" point 4, in one
    /// elevated batch: the setup saved first (the way back), then read again to check.
    pub fn set_up(&self, grow: &[(VJoyId, VJoySetup)], add: &[(VJoyId, VJoySetup)]) -> VJoyOutcome {
        let failed = |why: String, backup: Option<String>| VJoyOutcome::Failed { why, backup };
        let status = match self.status() {
            Ok(s) => s,
            Err(why) => return failed(why, None),
        };
        let missing = vjoy_setup::missing(&status);
        let there: Vec<VJoyId> = (status.iter())
            .filter(|(_, here)| *here)
            .map(|(id, _)| *id)
            .collect();
        let (text, now) = match self.report() {
            Ok(r) => r,
            Err(why) => return failed(why, None),
        };
        let backup = match save_backup(&text) {
            Ok(file) => file,
            Err(why) => {
                return failed(
                    format!("vJoy's setup not saved, so not changed: {why}"),
                    None,
                );
            }
        };
        // Stored under vJoy's old value name, a device would vanish at the restart: written again first, as it is.
        let keep: Vec<(VJoyId, VJoySetup)> = (now.iter())
            .filter(|(id, _)| there.contains(id) && old_key(*id))
            .filter(|(id, _)| !grow.iter().any(|(g, _)| g == id))
            .cloned()
            .collect();
        let count = keep.len() + grow.len() + add.len();
        let mut calls = Vec::new();
        let mut wanted = Vec::new();
        for (id, setup) in &keep {
            let deferred = calls.len() + 1 < count;
            if let Some(args) = vjoy_setup::keep_args(*id, setup, deferred, &there) {
                calls.push(args);
                wanted.push((*id, setup.clone()));
            }
        }
        for (id, planned) in grow {
            let Some(current) = now.iter().find(|(i, _)| i == id).map(|(_, s)| s) else {
                return failed(format!("vJoy {} isn't there to grow", id.0), Some(backup));
            };
            let mut to = current.clone();
            to.axes.clone_from(&planned.axes);
            to.buttons = planned.buttons.max(current.buttons);
            to.hats = planned.hats.max(current.hats);
            if current.hats == 0 {
                to.hat_kind = planned.hat_kind;
            }
            let deferred = calls.len() + 1 < count;
            match vjoy_setup::grow_args(*id, current, &to, deferred, &there) {
                Some(args) => calls.push(args),
                None => {
                    return failed(
                        format!("vJoy {} would lose something: never made smaller", id.0),
                        Some(backup),
                    );
                }
            }
            wanted.push((*id, to));
        }
        for (id, setup) in add {
            let deferred = calls.len() + 1 < count;
            match vjoy_setup::create_args(*id, setup, deferred, &missing) {
                Some(args) => calls.push(args),
                None => {
                    return failed(format!("vJoy {} is already there", id.0), Some(backup));
                }
            }
            wanted.push((*id, setup.clone()));
        }
        if calls.is_empty() {
            return failed("nothing to set up".into(), Some(backup));
        }
        // One prompt for the batch: cmd runs each call, the deferred ones (-l) applied with the last.
        let tool = self.config.display().to_string();
        let batch: Vec<String> = (calls.iter())
            .map(|args| format!("\"{tool}\" {}", args.join(" ")))
            .collect();
        let parameters = format!("/s /c \"{}\"", batch.join(" & "));
        crate::session_log::quiet(&format!(
            "vjoy: setting up, as admin: {}",
            batch.join(" & ")
        ));
        let cmd = match cmd_exe() {
            Ok(cmd) => cmd,
            Err(why) => return failed(why, Some(backup)),
        };
        match shell(&cmd, Some(&parameters), true, Some(BATCH)) {
            Ok(()) => {}
            Err(Shell::Declined) => return VJoyOutcome::Declined,
            Err(Shell::Failed(why)) => return failed(why, Some(backup)),
        }
        let mut ids: Vec<u8> = grow.iter().chain(add).map(|(id, _)| id.0).collect();
        ids.sort_unstable();
        match self.check(&wanted) {
            Ok(()) => VJoyOutcome::Added { ids, backup },
            Err(why) => failed(why, Some(backup)),
        }
    }

    /// Read back until every device is there as asked (the driver restarts first: a grown one reads as it was for a
    /// moment), or say which isn't.
    fn check(&self, wanted: &[(VJoyId, VJoySetup)]) -> Result<(), String> {
        let start = Instant::now();
        loop {
            let setups = self.report().map(|(_, s)| s).unwrap_or_default();
            let wrong: Vec<String> = (wanted.iter())
                .filter(|(id, want)| {
                    let got = setups.iter().find(|(i, _)| i == id).map(|(_, s)| s);
                    !got.is_some_and(|g| {
                        want.axes.iter().all(|a| g.axes.contains(a))
                            && g.buttons == want.buttons
                            && g.hats == want.hats
                    })
                })
                .map(|(id, _)| format!("vJoy {}", id.0))
                .collect();
            if wrong.is_empty() {
                return Ok(());
            }
            if start.elapsed() > COMES_BACK {
                return Err(format!(
                    "{} not set up as asked after {} s (was the admin prompt answered?)",
                    wrong.join(", "),
                    COMES_BACK.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// "Turn vJoy on" (the doctor's "vJoy disabled" card): `vJoyConfig enable on` as admin (the fork's command, read in
    /// its source: it enables vJoy's device node, its devices untouched: R6), then read back until the driver answers
    /// enabled. The tool says nothing either way, so only the read back tells.
    pub fn enable(&self) -> TurnedOn {
        // A device stored under vJoy's old value name only vanishes at a driver restart ([`old_key`]), and its setup
        // can't be read while vJoy is off to write it again: said in the session log, so a lost device has a trace.
        let old = old_keys((VJoyId::MIN..=VJoyId::MAX).map(VJoyId));
        if !old.is_empty() {
            crate::session_log::note(&format!(
                "vjoy: turning on with vJoy {old:?} under the old value name only: they may vanish at the restart"
            ));
        }
        crate::session_log::quiet(&format!(
            "vjoy: turning on, as admin: \"{}\" enable on",
            self.config.display()
        ));
        match shell(&self.config, Some("enable on"), true, Some(BATCH)) {
            Ok(()) => {}
            Err(Shell::Declined) => return TurnedOn::Declined,
            Err(Shell::Failed(why)) => return TurnedOn::Failed(why),
        }
        let start = Instant::now();
        loop {
            if sidestick_output::vjoy::VJoy::load().is_ok_and(|v| v.enabled()) {
                crate::session_log::quiet(&format!(
                    "vjoy: on after {:.1} s",
                    start.elapsed().as_secs_f32()
                ));
                return TurnedOn::On;
            }
            if start.elapsed() > COMES_BACK {
                return TurnedOn::Failed(format!(
                    "vJoy still off {} s after vJoyConfig enable on",
                    COMES_BACK.as_secs()
                ));
            }
            std::thread::sleep(Duration::from_millis(500));
        }
    }

    /// vJoy's own settings, until they close (its own UAC prompt, if it asks for one).
    pub fn settings(&self) -> VJoyOutcome {
        if !self.settings.is_file() {
            return VJoyOutcome::Failed {
                why: format!("no {}", self.settings.display()),
                backup: None,
            };
        }
        match shell(&self.settings, None, false, None) {
            Ok(()) | Err(Shell::Declined) => VJoyOutcome::SettingsClosed,
            Err(Shell::Failed(why)) => VJoyOutcome::Failed { why, backup: None },
        }
    }
}

/// vJoy's setup before a change, in Documents\SideStick backups: each line the command that makes a device again.
fn save_backup(report: &str) -> Result<String, String> {
    let folder = crate::backup::default_folder();
    std::fs::create_dir_all(&folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    let file = folder.join(format!("vJoy setup {}.txt", crate::backup::stamp()));
    let text = format!(
        "# vJoy's setup before SideStick changed it. To put a device back as it was: run its line as admin, from\n\
         # vJoy's folder (vJoyConfig.exe). Its devices: vJoyConfig -t.\n{report}"
    );
    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;
    Ok(file.display().to_string())
}

enum Shell {
    Declined,
    Failed(String),
}

/// Runs `file` through the shell (elevated with `runas`) and waits for it to end (`slow_after`: past so many ms, it's
/// said [`still_running`] and waited for on).
fn shell(
    file: &Path,
    parameters: Option<&str>,
    runas: bool,
    slow_after: Option<u32>,
) -> Result<(), Shell> {
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let file_w = wide(&file.display().to_string());
    let params_w = parameters.map(wide);
    let verb_w = wide("runas");
    let mut info: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    info.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    // The prompt belongs to our window, so it comes up in front.
    info.hwnd = unsafe { GetForegroundWindow() };
    if runas {
        info.lpVerb = verb_w.as_ptr();
    }
    info.lpFile = file_w.as_ptr();
    if let Some(p) = &params_w {
        info.lpParameters = p.as_ptr();
    }
    info.nShow = if runas { SW_HIDE } else { SW_SHOWNORMAL };
    if unsafe { ShellExecuteExW(&mut info) } == 0 {
        let error = unsafe { GetLastError() };
        if error == ERROR_CANCELLED {
            return Err(Shell::Declined);
        }
        return Err(Shell::Failed(format!(
            "Windows couldn't start {} (error {error})",
            file.display()
        )));
    }
    if info.hProcess.is_null() {
        return Ok(());
    }
    let waited = unsafe { WaitForSingleObject(info.hProcess, slow_after.unwrap_or(INFINITE)) };
    if waited == WAIT_TIMEOUT {
        crate::session_log::note(&format!(
            "vjoy: {} still runs after {} s: waited for until it ends",
            file.display(),
            slow_after.unwrap_or(0) / 1000
        ));
        STILL_RUNNING.store(true, Ordering::Relaxed);
        unsafe { WaitForSingleObject(info.hProcess, INFINITE) };
        STILL_RUNNING.store(false, Ordering::Relaxed);
    }
    unsafe { CloseHandle(info.hProcess) };
    Ok(())
}

/// Whether vJoy device `id` is stored under vJoy's old value name only (`HidReportDesctiptor`, sic, the default
/// device's key on a PC after the 2.2.2.0 upgrade): it vanishes at the next driver restart, so a change writes it again
/// as it is.
fn old_key(id: VJoyId) -> bool {
    let key = format!(
        r"SYSTEM\CurrentControlSet\services\vjoy\Parameters\Device{:02}",
        id.0
    );
    let has = |value: &str| {
        let key_w: Vec<u16> = key.encode_utf16().chain([0]).collect();
        let value_w: Vec<u16> = value.encode_utf16().chain([0]).collect();
        let result = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                key_w.as_ptr(),
                value_w.as_ptr(),
                RRF_RT_ANY,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        result == ERROR_SUCCESS
    };
    has("HidReportDesctiptor") && !has("HidReportDescriptor")
}

/// The vJoy devices stored under the old value name ([`old_key`]): the warning says they're written again.
pub fn old_keys(ids: impl IntoIterator<Item = VJoyId>) -> Vec<u8> {
    ids.into_iter()
        .filter(|&id| old_key(id))
        .map(|id| id.0)
        .collect()
}
