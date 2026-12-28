//! Live health's file, `%APPDATA%\SideStick\health.toml` (format 1; DESIGN.md "Live health, its first case", point
//! 8): beside `checkup.toml` and keyed as it is (the unit, else the place). Mirrored by private `File*` types, as the
//! other files.
//!
//! ```toml
//! format = 1
//!
//! [[unit]]
//! vid = 13124
//! serial = "03456E00"
//! switch = { ry = "treat" }
//! since = { ry = "2026-11-27" }
//!
//! [[unit.session]]
//! at = "2026-11-27 18:40"
//! spikes = { ry = { caught = 14, dropped = 14, at_end = 14 } }
//! ```

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use sidestick_core::bindings::Unit;
use sidestick_core::health::SpikeCounts;

use crate::checkup_file::{axis_of, device_id};
use crate::health::{Health, HealthKey, Session, Switch, UnitHealth};

const FORMAT: u32 = 1;

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileHealth {
    format: u32,
    #[serde(default, rename = "unit", skip_serializing_if = "Vec::is_empty")]
    units: Vec<FileUnit>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileUnit {
    /// The unit: its vendor ID and serial; else `device`, the place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    vid: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    serial: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    device: Option<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    ignore_health: bool,
    /// Per axis: "ignore" or "treat".
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    switch: BTreeMap<String, String>,
    /// Per axis: when its switch was moved there.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    since: BTreeMap<String, String>,
    #[serde(default, rename = "session", skip_serializing_if = "Vec::is_empty")]
    sessions: Vec<FileSession>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileSession {
    at: String,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    spikes: BTreeMap<String, FileCounts>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FileCounts {
    caught: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    dropped: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    got_through: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    at_end: u32,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

/// Reads the file. Any problem: the whole file is refused (the caller keeps it aside and starts afresh, as
/// `checkup.toml`).
pub fn parse(text: &str) -> Result<Health, String> {
    let f: FileHealth = toml::from_str(text).map_err(|e| e.to_string())?;
    if f.format != FORMAT {
        return Err(format!("format {} isn't one this version reads", f.format));
    }
    let mut units = BTreeMap::new();
    for (n, u) in f.units.iter().enumerate() {
        let at = format!("unit {}", n + 1);
        let key = match (u.vid, &u.serial, &u.device) {
            (Some(vid), Some(serial), None) => HealthKey::Unit(Unit {
                vid,
                serial: serial.clone(),
            }),
            (None, None, Some(d)) => HealthKey::Place(device_id(d, &at)?),
            _ => return Err(format!("{at}: needs `vid` and `serial`, or `device`")),
        };
        let mut switches = BTreeMap::new();
        for (name, word) in &u.switch {
            let axis = axis_of(name).ok_or_else(|| format!("{at}: `{name}` isn't an axis"))?;
            let switch = match word.as_str() {
                "ignore" => Switch::Ignore,
                "treat" => Switch::Treat,
                other => return Err(format!("{at}: switch `{other}` unknown")),
            };
            switches.insert(axis, switch);
        }
        let mut since = BTreeMap::new();
        for (name, date) in &u.since {
            let axis = axis_of(name).ok_or_else(|| format!("{at}: `{name}` isn't an axis"))?;
            since.insert(axis, date.clone());
        }
        let mut sessions = Vec::new();
        for s in &u.sessions {
            let mut spikes = BTreeMap::new();
            for (name, c) in &s.spikes {
                let axis = axis_of(name).ok_or_else(|| format!("{at}: `{name}` isn't an axis"))?;
                spikes.insert(
                    axis,
                    SpikeCounts {
                        caught: c.caught,
                        dropped: c.dropped,
                        got_through: c.got_through,
                        at_end: c.at_end,
                    },
                );
            }
            sessions.push(Session {
                at: s.at.clone(),
                spikes,
            });
        }
        let unit = UnitHealth {
            ignored: u.ignore_health,
            switches,
            since,
            sessions,
        };
        if units.insert(key, unit).is_some() {
            return Err(format!("{at}: listed twice"));
        }
    }
    Ok(Health { units })
}

pub fn write(health: &Health) -> String {
    let name = |a| sidestick_core::config::axis_name(a).to_string();
    let f = FileHealth {
        format: FORMAT,
        units: (health.units.iter())
            .map(|(k, u)| {
                let (vid, serial, device) = match k {
                    HealthKey::Unit(u) => (Some(u.vid), Some(u.serial.clone()), None),
                    HealthKey::Place(d) => (None, None, Some(d.0.to_string())),
                };
                FileUnit {
                    vid,
                    serial,
                    device,
                    ignore_health: u.ignored,
                    switch: (u.switches.iter())
                        .map(|(&a, s)| {
                            let word = match s {
                                Switch::Ignore => "ignore",
                                Switch::Treat => "treat",
                            };
                            (name(a), word.to_string())
                        })
                        .collect(),
                    since: (u.since.iter())
                        .map(|(&a, d)| (name(a), d.clone()))
                        .collect(),
                    sessions: (u.sessions.iter())
                        .map(|s| FileSession {
                            at: s.at.clone(),
                            spikes: (s.spikes.iter())
                                .map(|(&a, c)| {
                                    let c = FileCounts {
                                        caught: c.caught,
                                        dropped: c.dropped,
                                        got_through: c.got_through,
                                        at_end: c.at_end,
                                    };
                                    (name(a), c)
                                })
                                .collect(),
                        })
                        .collect(),
                }
            })
            .collect(),
    };
    let body = toml::to_string(&f).unwrap_or_default();
    format!(
        "# Each device's health: its issues' switches and its last sessions. Written by SideStick.\n{body}"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::{Axis, DeviceId};

    #[test]
    fn round_trip() {
        let mut h = Health::default();
        let mut warbrd = UnitHealth::default();
        warbrd.switches.insert(Axis::Ry, Switch::Treat);
        warbrd.switches.insert(Axis::Rx, Switch::Ignore);
        warbrd.since.insert(Axis::Ry, "2026-11-27".into());
        warbrd.session_ended(Session {
            at: "2026-11-27 18:00".into(),
            spikes: [(
                Axis::Ry,
                SpikeCounts {
                    caught: 14,
                    dropped: 13,
                    got_through: 1,
                    at_end: 14,
                },
            )]
            .into(),
        });
        warbrd.session_ended(Session {
            at: "2026-11-27 19:00".into(),
            spikes: BTreeMap::new(),
        });
        h.units.insert(
            HealthKey::Unit(Unit {
                vid: 13124,
                serial: "03456E00".into(),
            }),
            warbrd,
        );
        h.units.insert(
            HealthKey::Place(DeviceId(uuid::Uuid::from_u128(7))),
            UnitHealth {
                ignored: true,
                ..Default::default()
            },
        );
        let text = write(&h);
        assert_eq!(parse(&text).unwrap(), h, "{text}");
    }

    #[test]
    fn refused_whole() {
        assert!(parse("format = 2").is_err());
        assert!(
            parse("format = 1\n[[unit]]\nvid = 1\n").is_err(),
            "a vid without its serial"
        );
        let bad_switch =
            "format = 1\n[[unit]]\nvid = 1\nserial = \"A\"\nswitch = { ry = \"maybe\" }\n";
        assert!(parse(bad_switch).is_err());
        assert_eq!(parse("format = 1").unwrap(), Health::default());
    }
}
