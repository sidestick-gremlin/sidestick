//! The checkup's file, `%APPDATA%\SideStick\checkup.toml` (format 1): the last checkup's results and each unit's
//! baseline (a file of its own beside the bindings, so neither a checkup nor a
//! calibration's measure rewrites them; keyed as the calibration is, by unit, else by place). Mirrored by private
//! `File*` types, as the other files.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use sidestick_core::bindings::Unit;
use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::output::VJoyId;

use crate::checkup::{Baseline, BaselineKey, DeviceResult, Kept, ReadBack, Results, VjoyResult};

const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileKept {
    format: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last: Option<FileResults>,
    #[serde(default, rename = "baseline", skip_serializing_if = "Vec::is_empty")]
    baselines: Vec<FileBaseline>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileResults {
    at: String,
    version: String,
    start_ms: f64,
    list_ms: f64,
    #[serde(default, rename = "device", skip_serializing_if = "Vec::is_empty")]
    devices: Vec<FileDevice>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    vjoy: Vec<FileVjoy>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileDevice {
    id: String,
    name: String,
    open_ms: f64,
    poll_us: f64,
    /// Its noise at rest during the checkup's hands off.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    noise: BTreeMap<String, f64>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileVjoy {
    device: u8,
    /// "seen", "rescaled", "not_seen", "held", "not_asked".
    read_back: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    ms: Option<f64>,
    /// What was read, when it didn't pass on target.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    values: Option<String>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileBaseline {
    /// The unit: its vendor ID and serial; else `device`, the place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vid: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    /// When the calibration measured it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    calibrated: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rate: Option<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    rate_at_least: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    signals: Option<bool>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    noise: BTreeMap<String, f64>,
    /// When the checkup timed it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    checked: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    open_ms: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    poll_us: Option<f64>,
}

pub(crate) fn axis_of(name: &str) -> Option<Axis> {
    Axis::ALL
        .into_iter()
        .find(|&a| sidestick_core::config::axis_name(a) == name)
}

fn noise_in(noise: &BTreeMap<String, f64>, at: &str) -> Result<BTreeMap<Axis, f64>, String> {
    noise
        .iter()
        .map(|(n, v)| match axis_of(n) {
            Some(a) => Ok((a, *v)),
            None => Err(format!("{at}: `{n}` isn't an axis")),
        })
        .collect()
}

fn noise_out(noise: &BTreeMap<Axis, f64>) -> BTreeMap<String, f64> {
    (noise.iter())
        .map(|(a, v)| (sidestick_core::config::axis_name(*a).to_string(), *v))
        .collect()
}

pub(crate) fn device_id(s: &str, at: &str) -> Result<DeviceId, String> {
    uuid::Uuid::parse_str(s)
        .map(DeviceId)
        .map_err(|_| format!("{at}: `{s}` isn't a device ID"))
}

/// Reads the checkup's file. Any problem: the whole file is refused (the caller starts afresh and says so in the
/// session log: a calibration or a checkup writes a good one again).
pub fn parse(text: &str) -> Result<Kept, String> {
    let f: FileKept = toml::from_str(text).map_err(|e| e.to_string())?;
    if f.format != FORMAT {
        return Err(format!("format {} isn't one this version reads", f.format));
    }
    let last = match f.last {
        None => None,
        Some(r) => {
            let mut devices = Vec::new();
            for (n, d) in r.devices.iter().enumerate() {
                let at = format!("device {}", n + 1);
                devices.push(DeviceResult {
                    id: device_id(&d.id, &at)?,
                    name: d.name.clone(),
                    open_ms: d.open_ms,
                    poll_us: d.poll_us,
                    noise: noise_in(&d.noise, &at)?,
                });
            }
            let mut vjoy = Vec::new();
            for v in &r.vjoy {
                let read_back = match (v.read_back.as_str(), v.ms) {
                    ("seen", Some(ms)) => ReadBack::Seen(ms),
                    ("rescaled", Some(ms)) => ReadBack::Rescaled(ms),
                    ("not_seen", _) => ReadBack::NotSeen,
                    ("held", _) => ReadBack::Held,
                    ("not_asked", _) => ReadBack::NotAsked,
                    (other, _) => {
                        return Err(format!("vJoy {}: read_back `{other}` unknown", v.device));
                    }
                };
                vjoy.push(VjoyResult {
                    device: VJoyId(v.device),
                    read_back,
                    values: v.values.clone(),
                });
            }
            Some(Results {
                at: r.at,
                version: r.version,
                start_ms: r.start_ms,
                list_ms: r.list_ms,
                devices,
                vjoy,
            })
        }
    };
    let mut baselines = BTreeMap::new();
    for (n, b) in f.baselines.iter().enumerate() {
        let at = format!("baseline {}", n + 1);
        let key = match (b.vid, &b.serial, &b.device) {
            (Some(vid), Some(serial), None) => BaselineKey::Unit(Unit {
                vid,
                serial: serial.clone(),
            }),
            (None, None, Some(d)) => BaselineKey::Place(device_id(d, &at)?),
            _ => return Err(format!("{at}: needs `vid` and `serial`, or `device`")),
        };
        let baseline = Baseline {
            calibrated: b.calibrated.clone(),
            rate: b.rate,
            rate_at_least: b.rate_at_least,
            signals: b.signals,
            noise: noise_in(&b.noise, &at)?,
            checked: b.checked.clone(),
            open_ms: b.open_ms,
            poll_us: b.poll_us,
        };
        if baselines.insert(key, baseline).is_some() {
            return Err(format!("{at}: listed twice"));
        }
    }
    Ok(Kept { last, baselines })
}

pub fn write(kept: &Kept) -> String {
    let f = FileKept {
        format: FORMAT,
        last: kept.last.as_ref().map(|r| FileResults {
            at: r.at.clone(),
            version: r.version.clone(),
            start_ms: r.start_ms,
            list_ms: r.list_ms,
            devices: (r.devices.iter())
                .map(|d| FileDevice {
                    id: d.id.0.to_string(),
                    name: d.name.clone(),
                    open_ms: d.open_ms,
                    poll_us: d.poll_us,
                    noise: noise_out(&d.noise),
                })
                .collect(),
            vjoy: (r.vjoy.iter())
                .map(|v| {
                    let (word, ms) = match v.read_back {
                        ReadBack::Seen(ms) => ("seen", Some(ms)),
                        ReadBack::Rescaled(ms) => ("rescaled", Some(ms)),
                        ReadBack::NotSeen => ("not_seen", None),
                        ReadBack::Held => ("held", None),
                        ReadBack::NotAsked => ("not_asked", None),
                    };
                    FileVjoy {
                        device: v.device.0,
                        read_back: word.to_string(),
                        ms,
                        values: v.values.clone(),
                    }
                })
                .collect(),
        }),
        baselines: (kept.baselines.iter())
            .map(|(k, b)| {
                let (vid, serial, device) = match k {
                    BaselineKey::Unit(u) => (Some(u.vid), Some(u.serial.clone()), None),
                    BaselineKey::Place(d) => (None, None, Some(d.0.to_string())),
                };
                FileBaseline {
                    vid,
                    serial,
                    device,
                    calibrated: b.calibrated.clone(),
                    rate: b.rate,
                    rate_at_least: b.rate_at_least,
                    signals: b.signals,
                    noise: noise_out(&b.noise),
                    checked: b.checked.clone(),
                    open_ms: b.open_ms,
                    poll_us: b.poll_us,
                }
            })
            .collect(),
    };
    let body = toml::to_string(&f).unwrap_or_default();
    format!(
        "# The doctor's checkup and each unit's baseline (from its calibration). Written by SideStick.\n{body}"
    )
}
