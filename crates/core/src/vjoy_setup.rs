//! The vJoy devices' setup, as vJoy's command-line tool reads and writes it (DESIGN.md "vJoy control"): pure, so
//! it's tested anywhere; the app runs the tool (`vJoyConfig.exe`, with admin rights for a change).
//!
//! - `vJoyConfig -t -c 1 2 3` reports each device as the command that makes it again
//!   (`vJoyConfig 1 -f -a X Y Z Rx Ry Rz Sl0 Sl1 -b 125  -e all`): [`parse_report`] reads it, a backup before a
//!   change and a way back after one.
//! - `vJoyConfig 4 -f -a … -b 128 -p 4` makes a device: [`create_args`], only where the device is missing; `vJoyConfig
//!   -t` says which ([`parse_status`]). A device set up here is only made bigger ([`grown`], [`grow_args`], point 4).
//! - A new device is **full size** ([`full_size`]): every axis, 4 continuous hats (8 ways: the discrete kind has only
//!   4), and the most buttons no other vJoy device has ([`buttons_for_new`], point 5).

use crate::input::Axis;
use crate::output::VJoyId;
use crate::passthrough::Layout;

/// The axes vJoy 2.2.2.0 added beside the 8 usual ones (its report lists them).
pub const EXTRA_AXES: [&str; 8] = [
    "Wheel",
    "Accelerator",
    "Brake",
    "Clutch",
    "Steering",
    "Aileron",
    "Rudder",
    "Throttle",
];

/// The most buttons, hats and devices vJoy allows.
pub const MAX_BUTTONS: u16 = 128;
pub const MAX_HATS: u8 = 4;

/// How a vJoy device's hats work: continuous (any angle, 8 ways and more) or discrete (4 ways, no diagonals).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum HatKind {
    #[default]
    Continuous,
    Discrete,
}

/// One vJoy device's setup.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct VJoySetup {
    pub axes: Vec<Axis>,
    pub buttons: u16,
    pub hats: u8,
    pub hat_kind: HatKind,
    /// Force-feedback effects, as the tool names them (`all`, `Const`, …), kept to write them back as they were.
    /// The axes vJoy 2.2.2.0 added (Wheel, Accelerator, Brake, Clutch, Steering, Aileron, Rudder, Throttle), as the tool
    /// names them: kept to write them back, not driven (the engine has the 8 usual ones).
    pub extra_axes: Vec<String>,
    pub effects: Vec<String>,
}

impl VJoySetup {
    /// Its controls, as the pre-map counts them.
    pub fn layout(&self) -> Layout {
        Layout {
            axes: self.axes.clone(),
            buttons: self.buttons,
            hats: self.hats,
        }
    }
}

/// The tool's axis names (`X`, `Rx`, `Sl0`, …), case-insensitive.
fn axis(name: &str) -> Option<Axis> {
    let a = match name.to_ascii_lowercase().as_str() {
        "x" => Axis::X,
        "y" => Axis::Y,
        "z" => Axis::Z,
        "rx" => Axis::Rx,
        "ry" => Axis::Ry,
        "rz" => Axis::Rz,
        "sl0" => Axis::Slider0,
        "sl1" => Axis::Slider1,
        _ => return None,
    };
    Some(a)
}

fn axis_name(a: Axis) -> &'static str {
    match a {
        Axis::X => "X",
        Axis::Y => "Y",
        Axis::Z => "Z",
        Axis::Rx => "Rx",
        Axis::Ry => "Ry",
        Axis::Rz => "Rz",
        Axis::Slider0 => "Sl0",
        Axis::Slider1 => "Sl1",
    }
}

/// The devices in `vJoyConfig -t -c …`'s report: each `vJoyConfig N …` line, the rest ignored. A line it can't read
/// is an error naming it (better stop than change vJoy on a wrong reading).
pub fn parse_report(text: &str) -> Result<Vec<(VJoyId, VJoySetup)>, String> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut words = line.split_whitespace();
        if words.next() != Some("vJoyConfig") {
            continue;
        }
        let words: Vec<&str> = words.collect();
        let bad = || format!("can't read vJoy's report line \"{}\"", line.trim());
        let id = (words.first())
            .and_then(|w| w.parse::<u8>().ok())
            .filter(|n| (VJoyId::MIN..=VJoyId::MAX).contains(n))
            .ok_or_else(bad)?;
        // vJoy's defaults when a flag is missing: every axis, 8 buttons, no hat, no force feedback.
        let mut setup = VJoySetup {
            axes: Axis::ALL.to_vec(),
            buttons: 8,
            ..VJoySetup::default()
        };
        let mut i = 1;
        while i < words.len() {
            let flag = words[i];
            // The values after a flag: up to the next flag.
            let values: Vec<&str> = (words[i + 1..].iter())
                .take_while(|w| !w.starts_with('-'))
                .copied()
                .collect();
            let number = || {
                values
                    .first()
                    .and_then(|v| v.parse::<u16>().ok())
                    .ok_or_else(bad)
            };
            match flag {
                "-f" | "-l" => {}
                "-a" => {
                    setup.axes.clear();
                    for v in &values {
                        match axis(v) {
                            Some(a) => setup.axes.push(a),
                            None if EXTRA_AXES.iter().any(|e| e.eq_ignore_ascii_case(v)) => {
                                setup.extra_axes.push(v.to_string());
                            }
                            None => return Err(bad()),
                        }
                    }
                }
                "-b" => setup.buttons = number()?.min(MAX_BUTTONS),
                "-p" | "-s" => {
                    setup.hats = u8::try_from(number()?).map_err(|_| bad())?.min(MAX_HATS);
                    setup.hat_kind = if flag == "-p" {
                        HatKind::Continuous
                    } else {
                        HatKind::Discrete
                    };
                }
                "-e" => setup.effects = values.iter().map(|v| v.to_string()).collect(),
                _ => return Err(bad()),
            }
            i += 1 + values.len();
        }
        out.push((VJoyId(id), setup));
    }
    Ok(out)
}

/// The tool's arguments making vJoy device `id` with `setup`, **only where `vJoyConfig -t` says the device is
/// missing** (`missing`, from [`parse_status`]): None anywhere else, so we never replace a live device (point 4).
/// There it forces (`-f`): after an upgrade to 2.2.2.0 an old setup's key can outlive its device, and the tool then
/// refuses a plain create ("Device already exists"). `deferred` (`-l`): applied with the next
/// change that isn't, one driver restart for several devices.
pub fn create_args(
    id: VJoyId,
    setup: &VJoySetup,
    deferred: bool,
    missing: &[VJoyId],
) -> Option<Vec<String>> {
    if !missing.contains(&id) {
        return None;
    }
    Some(args(id, setup, deferred))
}

/// The tool's arguments making vJoy device `id`, there now as `from`, into `to` (`-f` replaces it): **only where
/// `vJoyConfig -t` says the device is there** (`there`) **and only up** ([`grows`]): None otherwise.
pub fn grow_args(
    id: VJoyId,
    from: &VJoySetup,
    to: &VJoySetup,
    deferred: bool,
    there: &[VJoyId],
) -> Option<Vec<String>> {
    if !there.contains(&id) || !grows(from, to) || from == to {
        return None;
    }
    Some(args(id, to, deferred))
}

/// The tool's arguments writing vJoy device `id` again **as it is** (`setup`, from the report), only where `-t`
/// says it's there: a device stored under vJoy's old value name (`HidReportDesctiptor`, sic) vanishes at the next
/// driver restart (vJoy 1 left alone, gone after vJoy 2, 3 and 4 were made); written again in the same batch, it's stored
/// under the name 2.2.2.0's driver reads.
pub fn keep_args(
    id: VJoyId,
    setup: &VJoySetup,
    deferred: bool,
    there: &[VJoyId],
) -> Option<Vec<String>> {
    there.contains(&id).then(|| args(id, setup, deferred))
}

/// Whether `to` takes nothing away from `from`: every axis kept (the extra ones too), no fewer buttons or hats, the
/// same kind of hats when it had some, its force feedback kept.
pub fn grows(from: &VJoySetup, to: &VJoySetup) -> bool {
    from.axes.iter().all(|a| to.axes.contains(a))
        && from.extra_axes.iter().all(|a| to.extra_axes.contains(a))
        && to.buttons >= from.buttons
        && to.hats >= from.hats
        && (from.hats == 0 || to.hat_kind == from.hat_kind)
        && from.effects.iter().all(|e| to.effects.contains(e))
}

/// `current` made full size, only up: every axis (its extra ones kept), 4 hats (of its kind when it has some, else
/// continuous), the most buttons no other vJoy device has (`others_buttons`) when that's more than it has, its force
/// feedback kept. None when that changes nothing.
pub fn grown(current: &VJoySetup, others_buttons: &[u16]) -> Option<VJoySetup> {
    let mut s = current.clone();
    s.axes = Axis::ALL.to_vec();
    if s.hats == 0 {
        s.hat_kind = HatKind::Continuous;
    }
    s.hats = MAX_HATS;
    if let Some(b) = buttons_for_new(others_buttons)
        && b > s.buttons
    {
        s.buttons = b;
    }
    (s != *current).then_some(s)
}

fn args(id: VJoyId, setup: &VJoySetup, deferred: bool) -> Vec<String> {
    let mut args = vec![id.0.to_string(), "-f".into()];
    if deferred {
        args.push("-l".into());
    }
    args.push("-a".into());
    args.extend(setup.axes.iter().map(|&a| axis_name(a).to_string()));
    args.extend(setup.extra_axes.iter().cloned());
    args.push("-b".into());
    args.push(setup.buttons.to_string());
    if setup.hats > 0 {
        args.push(
            match setup.hat_kind {
                HatKind::Continuous => "-p",
                HatKind::Discrete => "-s",
            }
            .into(),
        );
        args.push(setup.hats.to_string());
    }
    if !setup.effects.is_empty() {
        args.push("-e".into());
        args.extend(setup.effects.iter().cloned());
    }
    args
}

/// What `vJoyConfig -t` says of each device: true when it's there (`FREE`, `OWN`, `BUSY`…), false when `MISSING`.
pub fn parse_status(text: &str) -> Vec<(VJoyId, bool)> {
    (text.lines())
        .filter_map(|line| {
            let rest = line.trim().strip_prefix("Device ")?;
            let (n, status) = rest.split_once(':')?;
            let id = n.trim().parse::<u8>().ok()?;
            let there = !status.contains("MISSING");
            Some((VJoyId(id), there))
        })
        .collect()
}

/// The devices `vJoyConfig -t` says are missing: where [`create_args`] may make one.
pub fn missing(status: &[(VJoyId, bool)]) -> Vec<VJoyId> {
    status
        .iter()
        .filter(|(_, there)| !there)
        .map(|(id, _)| *id)
        .collect()
}

/// A new vJoy device's buttons: the most that no other vJoy device has, so each one stays told apart by its button count
/// (V1). 125, 126, 127 taken: 128; then 124. None when every count is taken (more devices than vJoy allows anyway).
pub fn buttons_for_new(taken: &[u16]) -> Option<u16> {
    (1..=MAX_BUTTONS).rev().find(|n| !taken.contains(n))
}

/// The lowest vJoy device number not set up yet.
pub fn next_free(set_up: &[VJoyId]) -> Option<VJoyId> {
    (VJoyId::MIN..=VJoyId::MAX)
        .map(VJoyId)
        .find(|id| !set_up.contains(id))
}

/// A full-size vJoy device (point 4): every axis, 4 continuous hats, the most buttons free ([`buttons_for_new`]), no
/// force feedback. None when no button count is left.
pub fn full_size(taken_buttons: &[u16]) -> Option<VJoySetup> {
    Some(VJoySetup {
        axes: Axis::ALL.to_vec(),
        buttons: buttons_for_new(taken_buttons)?,
        hats: MAX_HATS,
        hat_kind: HatKind::Continuous,
        effects: Vec::new(),
        extra_axes: Vec::new(),
    })
}

#[cfg(test)]
mod tests;
