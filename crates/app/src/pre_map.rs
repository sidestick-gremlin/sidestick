//! The pre-map dialog, the app's side (DESIGN.md "Pre-map"): its choices while it's open, and its view worked out
//! by the core's Do it on a copy ([`sidestick_core::pre_map::apply`]), so the dialog shows exactly what Do it makes.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;

use sidestick_core::bindings::Bindings;
use sidestick_core::calibration::rests;
use sidestick_core::input::DeviceId;
use sidestick_core::output::VJoyId;
use sidestick_core::passthrough::Layout;
use sidestick_core::pre_map::{self, Line, PreMapped};
use sidestick_core::profile::Profile;
use sidestick_core::vjoy_setup::{self, VJoySetup};
use sidestick_gui::model::{
    PreMapLine, PreMapSwap, PreMapView, VJoyBusy, VJoyControl, VJoyOutcome, VJoyRefused, VJoyRoom,
};
use sidestick_output::vjoy::VJoy;

/// The dialog while it's open.
#[derive(Debug)]
pub struct Open {
    lines: Vec<Line>,
    choices: Vec<Option<VJoyId>>,
    vjoy: BTreeMap<VJoyId, Layout>,
    /// "Ignore" ticked, now or before (`mapped_by_hand`).
    ignored: BTreeSet<DeviceId>,
    /// vJoy devices left alone on this PC (`[vjoy] leave_alone`): never grown, no device proposed there.
    avoid: BTreeSet<VJoyId>,
    /// settings.toml doesn't read: its error, and nothing proposed meanwhile (every vJoy device counted as left alone,
    /// no vJoy change offered), or a device Star Citizen's bindings depend on could be grown.
    settings_error: Option<String>,
    /// A vJoy change or vJoy's settings, on a thread of its own (it waits for Windows' prompt and the driver).
    job: Option<(VJoyBusy, JoinHandle<VJoyOutcome>)>,
    outcome: Option<VJoyOutcome>,
}

/// What the view needs from outside the dialog (DESIGN.md "vJoy control", 3).
#[derive(Debug, Clone, Default)]
pub struct Outside {
    /// vJoy's tools are there.
    pub tools: bool,
    /// A linked game's exe running now.
    pub game: Option<String>,
    /// vJoy devices stored under vJoy's old value name: written again as they are by a change.
    pub old_keys: Vec<u8>,
}

/// The profile's devices, in the bindings' order, each with its layout: an offline one with its last known inputs,
/// tagged (left out, its vJoy device couldn't be planned).
pub fn lines(profile: &Profile, bindings: &Bindings, online: &BTreeSet<DeviceId>) -> Vec<Line> {
    let members = profile.members();
    let devices: Vec<(DeviceId, Layout)> = (bindings.devices.iter())
        .filter(|b| members.contains(&b.id))
        .map(|b| {
            let f = &b.fingerprint;
            let layout = Layout {
                axes: f.axes.clone(),
                buttons: f.buttons,
                hats: f.hats,
            };
            (b.id, layout)
        })
        .collect();
    let mut lines = pre_map::lines(profile, &devices);
    for l in &mut lines {
        l.offline = !online.contains(&l.device);
        l.rests = (bindings.get(l.device)).map_or_else(Default::default, |b| rests(&b.calibration));
    }
    lines
}

/// Every vJoy device set up on this PC (none when vJoy isn't there).
pub fn vjoy_layouts(vjoy: Option<&VJoy>) -> BTreeMap<VJoyId, Layout> {
    (vjoy.map(VJoy::devices).unwrap_or_default().into_iter())
        .map(|d| {
            let layout = Layout {
                axes: d.axes,
                buttons: d.buttons,
                hats: d.hats,
            };
            (d.id, layout)
        })
        .collect()
}

/// This PC's vJoy devices, for a new output's place, as last read: vJoy is asked on a thread of its own, so a frozen driver
/// never holds up the window's commands (Switch off first of all).
#[derive(Debug)]
pub struct Here {
    set_up: Arc<Mutex<BTreeMap<VJoyId, Layout>>>,
    left_alone: Result<BTreeSet<VJoyId>, String>,
    asking: Option<JoinHandle<()>>,
}

impl Default for Here {
    fn default() -> Self {
        Self {
            set_up: Arc::default(),
            left_alone: Ok(BTreeSet::new()),
            asking: None,
        }
    }
}

impl Here {
    /// Reads those left alone now and asks vJoy for its devices (`ask`: not while it's being changed), one question at a time.
    pub fn read(&mut self, ask: bool) {
        self.left_alone = left_alone();
        if !ask || self.asking.as_ref().is_some_and(|t| !t.is_finished()) {
            return;
        }
        let set_up = Arc::clone(&self.set_up);
        self.asking = std::thread::Builder::new()
            .name("vjoy devices".into())
            .spawn(move || {
                let layouts = vjoy_layouts(VJoy::load().ok().as_deref());
                *set_up.lock().unwrap_or_else(PoisonError::into_inner) = layouts;
            })
            .ok();
    }

    /// With where each device's axes rest, by its calibration in `bindings`.
    pub fn vjoys(&self, bindings: &Bindings) -> sidestick_core::stack_edit::ThisPc {
        let layouts = self.set_up.lock().unwrap_or_else(PoisonError::into_inner);
        let (left_alone, _) = avoiding(self.left_alone.clone(), &layouts);
        sidestick_core::stack_edit::ThisPc {
            set_up: (layouts.iter().map(|(id, l)| (*id, l.axes.clone()))).collect(),
            left_alone,
            rests: (bindings.devices.iter())
                .map(|b| (b.id, rests(&b.calibration)))
                .collect(),
        }
    }
}

impl Open {
    /// Opened: the proposal.
    pub fn new(
        profile: &Profile,
        lines: Vec<Line>,
        vjoy: BTreeMap<VJoyId, Layout>,
        avoid: Result<BTreeSet<VJoyId>, String>,
    ) -> Self {
        let (avoid, settings_error) = avoiding(avoid, &vjoy);
        let choices = pre_map::propose_avoiding(profile, &lines, &vjoy, &avoid);
        let ignored = lines
            .iter()
            .filter(|l| l.by_hand)
            .map(|l| l.device)
            .collect();
        Self {
            lines,
            choices,
            vjoy,
            ignored,
            avoid,
            settings_error,
            job: None,
            outcome: None,
        }
    }

    pub fn choose(&mut self, device: DeviceId, to: Option<u8>) {
        if let Some(i) = self.lines.iter().position(|l| l.device == device) {
            self.choices[i] = to.map(VJoyId);
        }
    }

    /// "Ignore": nothing mapped; unticked, the line takes its proposal again (beside the others' choices).
    pub fn ignore(&mut self, profile: &Profile, device: DeviceId, on: bool) {
        let Some(i) = self.lines.iter().position(|l| l.device == device) else {
            return;
        };
        self.choices[i] = None;
        if on {
            self.ignored.insert(device);
        } else {
            self.ignored.remove(&device);
            // Proposed as if it were new, the others staying where they were put (their outputs, on the copy).
            let mut lines = self.lines.clone();
            lines[i].new = true;
            let others = pre_map::apply(profile, &self.lines, &self.choices, &self.vjoy).profile;
            let only: Vec<Line> = lines
                .iter()
                .filter(|l| l.device == device)
                .cloned()
                .collect();
            self.choices[i] = pre_map::propose_avoiding(&others, &only, &self.vjoy, &self.avoid)[0];
        }
    }

    pub fn propose_again(&mut self, profile: &Profile) {
        self.choices = pre_map::propose_avoiding(profile, &self.lines, &self.vjoy, &self.avoid);
        // A ticked "Ignore" stays ticked.
        for (l, c) in self.lines.iter().zip(&mut self.choices) {
            if self.ignored.contains(&l.device) {
                *c = None;
            }
        }
    }

    /// "Leave alone" ticked or unticked on a vJoy card: proposed again around it.
    pub fn leave_alone(&mut self, profile: &Profile, avoid: Result<BTreeSet<VJoyId>, String>) {
        (self.avoid, self.settings_error) = avoiding(avoid, &self.vjoy);
        self.propose_again(profile);
    }

    /// The vJoy devices read again (after a change or vJoy's settings): proposed again on them.
    pub fn reload_vjoy(&mut self, profile: &Profile, vjoy: BTreeMap<VJoyId, Layout>) {
        self.vjoy = vjoy;
        if self.settings_error.is_some() {
            self.avoid = self.vjoy.keys().copied().collect();
        }
        self.propose_again(profile);
    }

    /// The vJoy setups the pre-map counts on, for [`pre_map::needed`].
    fn setups(&self) -> BTreeMap<VJoyId, VJoySetup> {
        (self.vjoy.iter())
            .map(|(id, l)| {
                let setup = VJoySetup {
                    axes: l.axes.clone(),
                    buttons: l.buttons,
                    hats: l.hats,
                    ..VJoySetup::default()
                };
                (*id, setup)
            })
            .collect()
    }

    /// What's missing for the new devices not ignored: the full-size vJoy devices to add, the devices too big.
    pub fn needed(&self, profile: &Profile) -> pre_map::Needed {
        let lines: Vec<Line> = (self.lines.iter())
            .map(|l| Line {
                new: l.new && !self.ignored.contains(&l.device),
                ..l.clone()
            })
            .collect();
        pre_map::needed(profile, &lines, &self.setups(), &self.avoid)
    }

    /// A vJoy job started (one at a time).
    pub fn start(&mut self, what: VJoyBusy, job: impl FnOnce() -> VJoyOutcome + Send + 'static) {
        if self.job.is_some() {
            return;
        }
        self.outcome = None;
        match std::thread::Builder::new()
            .name("vjoy-tool".into())
            .spawn(job)
        {
            Ok(handle) => self.job = Some((what, handle)),
            Err(e) => {
                self.outcome = Some(VJoyOutcome::Failed {
                    why: format!("couldn't start its thread: {e}"),
                    backup: None,
                });
            }
        }
    }

    /// Every new device has a vJoy device or is ignored: otherwise Do it would take "nowhere" for "Ignore".
    pub fn placed_all(&self) -> bool {
        (self.lines.iter().zip(&self.choices))
            .all(|(l, c)| !l.new || c.is_some() || self.ignored.contains(&l.device))
    }

    /// The vJoy devices set up on this PC.
    pub fn vjoy_ids(&self) -> Vec<VJoyId> {
        self.vjoy.keys().copied().collect()
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    /// The job just ended: true once (then the vJoy devices are read again), its outcome kept for the view.
    pub fn job_ended(&mut self) -> bool {
        if !self.job.as_ref().is_some_and(|(_, h)| h.is_finished()) {
            return false;
        }
        let Some((_, handle)) = self.job.take() else {
            return false;
        };
        let outcome = handle.join().unwrap_or_else(|_| VJoyOutcome::Failed {
            why: "vJoy's tool thread crashed".into(),
            backup: None,
        });
        crate::session_log::quiet(&format!("vjoy: {outcome:?}"));
        self.outcome = Some(outcome);
        true
    }

    /// The job still running as the dialog closes: it goes on alone (vJoy isn't left half done).
    pub fn into_job(self) -> Option<JoinHandle<VJoyOutcome>> {
        self.job.map(|(_, h)| h)
    }

    /// Do it, on a copy.
    pub fn apply(&self, profile: &Profile) -> PreMapped {
        pre_map::apply(profile, &self.lines, &self.choices, &self.vjoy)
    }

    pub fn view(&self, profile: &Profile, bindings: &Bindings, outside: &Outside) -> PreMapView {
        let done = self.apply(profile);
        let label = |id: DeviceId| {
            (bindings.devices.iter())
                .find(|b| b.id == id)
                .map_or_else(String::new, |b| b.label.clone())
        };
        let mut lines: Vec<PreMapLine> = (self.lines.iter().zip(&self.choices))
            .map(|(l, to)| PreMapLine {
                device: l.device,
                label: label(l.device),
                axes: l.layout.axes.len(),
                buttons: l.layout.buttons,
                hats: l.layout.hats,
                from: l.from.map(|v| v.0),
                to: to.map(|v| v.0),
                new: l.new,
                short: done.short.iter().any(|s| s.device == Some(l.device)),
                ignored: self.ignored.contains(&l.device),
                offline: l.offline,
                swap: None,
            })
            .collect();
        // Not plugged in, moving with their whole vJoy device ("offline, moves too").
        let offline: Vec<(String, u8, u8, bool)> = (done.offline.iter())
            .map(|&(d, from, to)| (label(d), from.0, to.0, done.swaps.contains_key(&from)))
            .collect();
        // A swap names who was on the vJoy device it takes, plugged in or not.
        let was_on = |at: u8| -> Vec<String> {
            (lines.iter())
                .filter(|l| l.from == Some(at))
                .map(|l| l.label.clone())
                .chain((offline.iter()).filter(|o| o.1 == at).map(|o| o.0.clone()))
                .collect()
        };
        let swaps: Vec<Option<PreMapSwap>> = (lines.iter())
            .map(|l| {
                let (from, to) = (l.from?, l.to?);
                (done.swaps.get(&VJoyId(from)) == Some(&VJoyId(to))).then(|| PreMapSwap {
                    with: was_on(to),
                    pair: done.swaps.get(&VJoyId(to)) == Some(&VJoyId(from)),
                })
            })
            .collect();
        for (l, s) in lines.iter_mut().zip(swaps) {
            l.swap = s;
        }
        let vjoy = (done.room.iter())
            .map(|(id, room)| VJoyRoom {
                id: id.0,
                // On it after Do it: the lines going there, then those staying (a mapped one left alone), then the
                // offline ones moving there.
                who: (lines.iter())
                    .filter(|l| l.to.or(l.from) == Some(id.0))
                    .map(|l| l.label.clone())
                    .chain(
                        (offline.iter())
                            .filter(|(_, _, to, _)| *to == id.0)
                            .map(|(name, _, _, _)| name.clone()),
                    )
                    .collect(),
                axes: room.axes,
                buttons: room.buttons,
                hats: room.hats,
                left_alone: self.settings_error.is_none() && self.avoid.contains(id),
                missing: false,
            })
            .collect::<Vec<_>>();
        // A vJoy device gone under what's mapped on it: its card, missing.
        let (over, gone): (Vec<u8>, Vec<u8>) = (done.over.iter())
            .map(|v| v.0)
            .partition(|id| done.room.contains_key(&VJoyId(*id)));
        let mut vjoy = vjoy;
        for &id in &gone {
            vjoy.push(VJoyRoom {
                id,
                who: (lines.iter())
                    .filter(|l| l.to.or(l.from) == Some(id))
                    .map(|l| l.label.clone())
                    .chain((offline.iter()).filter(|o| o.2 == id).map(|o| o.0.clone()))
                    .collect(),
                axes: (0, 0),
                buttons: (0, 0),
                hats: (0, 0),
                left_alone: false,
                missing: true,
            });
        }
        vjoy.sort_by_key(|r| r.id);
        let line_devices: Vec<DeviceId> = self.lines.iter().map(|l| l.device).collect();
        let mut others_short: Vec<u8> = (done.short.iter())
            .filter(|s| s.device.is_none_or(|d| !line_devices.contains(&d)))
            .map(|s| s.vjoy.0)
            .collect();
        others_short.dedup();
        let mut view = PreMapView {
            lines,
            vjoy,
            others_short,
            over,
            gone,
            busy: self.job.as_ref().map(|(what, _)| match what {
                VJoyBusy::Adding if crate::vjoy_config::still_running() => VJoyBusy::StillRunning,
                what => *what,
            }),
            outcome: self.outcome.clone(),
            no_tools: !outside.tools,
            offline,
            settings_error: self.settings_error.clone(),
            ..PreMapView::default()
        };
        if !view.fits() && outside.tools && self.settings_error.is_none() {
            view.control = Some(self.control(profile, &label, outside));
        }
        view
    }

    /// What's missing (DESIGN.md "vJoy control", 2 and 4): the vJoy devices to grow or add.
    fn control(
        &self,
        profile: &Profile,
        label: &dyn Fn(DeviceId) -> String,
        outside: &Outside,
    ) -> VJoyControl {
        let plan = self.plan(profile);
        let short = |list: &[(VJoyId, VJoySetup)]| -> Vec<(u8, u16)> {
            list.iter().map(|(id, s)| (id.0, s.buttons)).collect()
        };
        VJoyControl {
            grow: short(&plan.grow),
            add: short(&plan.add),
            too_big: plan.too_big.iter().map(|&d| label(d)).collect(),
            refused: outside.game.clone().map(VJoyRefused::Game),
            keep: (outside.old_keys.iter())
                .filter(|id| !plan.grow.iter().any(|(g, _)| g.0 == **id))
                .copied()
                .collect(),
        }
    }

    /// What "Let SideStick do it" sets up, worked out from the vJoy devices as they are: [`pre_map::needed`] for
    /// the proposal, and a vJoy device picked by hand that's too small for what's on it, made full size too (only up).
    pub fn plan(&self, profile: &Profile) -> pre_map::Needed {
        let mut plan = self.needed(profile);
        let done = self.apply(profile);
        let mut picked: Vec<VJoyId> = (self.lines.iter().zip(&self.choices))
            .filter(|(l, _)| done.short.iter().any(|s| s.device == Some(l.device)))
            .filter(|(l, _)| !plan.too_big.contains(&l.device))
            .filter_map(|(_, c)| *c)
            .collect();
        // Made smaller since what's on it was mapped: grown back too, if that's what fits it.
        picked.extend(done.over.iter().copied());
        picked.sort_unstable();
        picked.dedup();
        let mut setups = self.setups();
        for (id, s) in plan.grow.iter().chain(&plan.add) {
            setups.insert(*id, s.clone());
        }
        for id in picked {
            if self.avoid.contains(&id) || plan.grow.iter().any(|(g, _)| *g == id) {
                continue;
            }
            let others: Vec<u16> = (setups.iter())
                .filter(|(i, _)| **i != id)
                .map(|(_, s)| s.buttons)
                .collect();
            let Some(s) = setups.get(&id).and_then(|s| vjoy_setup::grown(s, &others)) else {
                continue;
            };
            // Only when that makes what's on it fit. What doesn't fit on it: short (to map) and over (mapped before it
            // was made smaller).
            let short_on = |setups: &BTreeMap<VJoyId, VJoySetup>| {
                let layouts = (setups.iter()).map(|(i, s)| (*i, s.layout())).collect();
                let done = pre_map::apply(profile, &self.lines, &self.choices, &layouts);
                let short = (done.short.iter()).filter(|s| s.vjoy == id).count();
                let over = pre_map::over_count(&done.profile, &layouts)
                    .get(&id)
                    .copied()
                    .unwrap_or(0);
                short + over
            };
            let mut tried = setups.clone();
            tried.insert(id, s.clone());
            if short_on(&tried) < short_on(&setups) {
                setups = tried;
                plan.grow.push((id, s));
            }
        }
        plan
    }
}

/// This PC's vJoy devices left alone (`settings.toml`, `[vjoy] leave_alone`), or why settings.toml doesn't read.
pub fn left_alone() -> Result<BTreeSet<VJoyId>, String> {
    crate::notify::load_settings().map(|s| s.vjoy.leave_alone.into_iter().map(VJoyId).collect())
}

/// The vJoy devices to avoid: those left alone, or every one while settings.toml doesn't read.
fn avoiding(
    avoid: Result<BTreeSet<VJoyId>, String>,
    vjoy: &BTreeMap<VJoyId, Layout>,
) -> (BTreeSet<VJoyId>, Option<String>) {
    match avoid {
        Ok(avoid) => (avoid, None),
        Err(why) => (vjoy.keys().copied().collect(), Some(why)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A new mapping knows where a calibrated axis rests, from the pre-map as from "+ Add".
    #[test]
    fn a_new_mapping_knows_where_its_axis_rests() {
        use sidestick_core::bindings::Fingerprint;
        use sidestick_core::calibration::{AxisCalibration, AxisSetupState, Rest};
        use sidestick_core::input::{Axis, Control, InputRef};
        use sidestick_core::profile::ProfileDevice;
        let mut bindings = Bindings::default();
        let device = bindings.add(
            "throttle".into(),
            Fingerprint {
                vid: 0x3344,
                pid: 1,
                name: "throttle".into(),
                serial: None,
                interface: None,
                path: None,
                axes: vec![Axis::X, Axis::Y],
                buttons: 0,
                hats: 0,
            },
        );
        // X calibrated, no spring, no rest zone: a throttle's lever. Y not calibrated.
        bindings.devices[0].calibration.insert(
            Axis::X,
            AxisSetupState::Calibrated(AxisCalibration::identity()),
        );
        let here = Here::default().vjoys(&bindings);
        let rest = |axis| {
            here.rest(InputRef {
                device,
                control: Control::Axis(axis),
            })
        };
        assert_eq!((rest(Axis::X), rest(Axis::Y)), (Some(Rest::Low), None));
        let mut profile = Profile::default();
        profile.device_list.push(ProfileDevice {
            id: device,
            optional: false,
            mapped_by_hand: false,
        });
        let lines = lines(&profile, &bindings, &[device].into());
        assert_eq!(lines[0].rests, [(Axis::X, Rest::Low)].into());
    }

    /// settings.toml unreadable: every vJoy device counts as left alone, as in the pre-map.
    #[test]
    fn a_new_output_avoids_those_left_alone() {
        let empty = Layout {
            axes: Vec::new(),
            buttons: 0,
            hats: 0,
        };
        let layouts = (1..=2).map(|d| (VJoyId(d), empty.clone())).collect();
        let mut here = Here {
            set_up: Arc::new(Mutex::new(layouts)),
            left_alone: Ok([VJoyId(2)].into()),
            asking: None,
        };
        let got = here.vjoys(&Bindings::default());
        assert!(got.set_up.keys().eq(&[VJoyId(1), VJoyId(2)]));
        assert_eq!(got.left_alone, [VJoyId(2)].into());
        here.left_alone = Err("bad".into());
        let got = here.vjoys(&Bindings::default());
        assert_eq!(got.left_alone, [VJoyId(1), VJoyId(2)].into());
    }
}
