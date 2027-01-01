//! The waits on the game in the editors (IDEAS.md "The waits on the game", point 1, and the second review's point 8): a
//! wait row already there gets a link icon when the profile has an add-on, opening that add-on's inputs: its states
//! with their values (the cycle's "Follows" list, the user's names under their heading) and the zones on its values and
//! numbers. Linked, the row reads "Until Gear is down, or 3 s". The pure part: what's offered, the words.

use sidestick_core::input::DeviceId;
use sidestick_core::macros::{Until, UntilReads};

use crate::cycle_sync::{Followable, followables};
use crate::i18n::Words;
use crate::model::{DeviceTab, GameLine, ZoneRef};

/// One add-on of the profile, what a wait can be linked to on it.
#[derive(Debug, Clone, PartialEq)]
pub struct WaitAddon {
    pub device: DeviceId,
    /// As a profile names it ("msfs").
    pub signature: String,
    /// Its tab's name ("MSFS").
    pub name: String,
    /// Its states with their values on this PC, its own first, the user's names after.
    pub states: Vec<Followable>,
    /// The zones on its values and numbers, by name ("Fast").
    pub zones: Vec<String>,
}

/// The profile's add-ons (P22: only those in it) with something to wait for.
pub fn addons(devices: &[DeviceTab], games: &[GameLine], zones: &[ZoneRef]) -> Vec<WaitAddon> {
    let all = followables(games);
    (devices.iter())
        .filter(|d| d.used)
        .filter_map(|d| {
            let signature = d.signature.clone()?;
            let name = if d.label.is_empty() {
                d.addon.clone().unwrap_or_else(|| signature.clone())
            } else {
                d.label.clone()
            };
            let states: Vec<Followable> = (all.iter())
                .filter(|f| f.device == d.id && f.here && !f.values.is_empty())
                .cloned()
                .collect();
            let zones: Vec<String> = (zones.iter())
                .filter(|z| z.axis.is_some_and(|a| a.device == d.id))
                .map(|z| z.name.clone())
                .collect();
            (!states.is_empty() || !zones.is_empty()).then_some(WaitAddon {
                device: d.id,
                signature,
                name,
                states,
                zones,
            })
        })
        .collect()
}

/// What a link waits for, in words: "Gear is down", "Gear is not down", "Fast", "not Fast". A name its add-on here doesn't
/// have (a preset's, used in another profile) as it's written.
pub fn words(w: &Words, until: &Until, addons: &[WaitAddon]) -> String {
    match &until.reads {
        UntilReads::State { game, state, is } => {
            let label = (addons.iter())
                .filter(|a| a.signature == *game)
                .flat_map(|a| &a.states)
                .find(|f| f.state == *state)
                .map_or(state.as_str(), |f| f.label.as_str());
            let key = if until.not {
                "wait_link.is_not"
            } else {
                "wait_link.is"
            };
            w.get(key, &[("input", label), ("value", is)])
        }
        UntilReads::Zone(zone) => {
            let key = if until.not {
                "wait_link.zone_not"
            } else {
                "wait_link.zone"
            };
            w.get(key, &[("zone", zone)])
        }
    }
}

/// A state's value picked in the menu, "Wait until it's not" ticked or not.
pub fn state(a: &WaitAddon, f: &Followable, is: &str, not: bool) -> Until {
    Until {
        reads: UntilReads::State {
            game: a.signature.clone(),
            state: f.state.clone(),
            is: is.to_string(),
        },
        not,
    }
}

/// A zone picked in the menu, "Wait until it's not" ticked or not.
pub fn zone(name: &str, not: bool) -> Until {
    Until {
        reads: UntilReads::Zone(name.to_string()),
        not,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{GameName, NameCheck};
    use sidestick_core::input::{Control, InputRef};

    fn tab(id: DeviceId, signature: Option<&str>, used: bool) -> DeviceTab {
        DeviceTab {
            id,
            label: String::new(),
            color: sidestick_core::profile::MODE_PALETTE[0],
            used,
            buttons: 0,
            hats: 0,
            stacked: Vec::new(),
            addon: signature.map(|_| "Fake game".to_string()),
            signature: signature.map(str::to_string),
            short: String::new(),
        }
    }

    fn gear(device: DeviceId, n: u16, is: &str) -> GameLine {
        GameLine {
            input: InputRef {
                device,
                control: Control::Button(n),
            },
            name: GameName::State {
                state: "gear".into(),
                is: is.into(),
            },
            check: NameCheck::There,
            label: Some("Gear".into()),
            plain: false,
            yours: false,
            unit: None,
        }
    }

    #[test]
    fn only_the_profiles_add_ons_with_something_to_wait_for() {
        let fake = DeviceId::game("fake");
        let away = DeviceId::game("away");
        let stick = DeviceId(uuid::Uuid::from_u128(1));
        let devices = [
            tab(stick, None, true),
            tab(fake, Some("fake"), true),
            tab(away, Some("away"), false),
        ];
        let games = [
            gear(fake, 1, "up"),
            gear(fake, 2, "down"),
            gear(away, 1, "up"),
        ];
        let zones = [
            ZoneRef {
                id: sidestick_core::profile::ItemId(1),
                name: "Fast".into(),
                axis: Some(InputRef {
                    device: fake,
                    control: Control::Number(1),
                }),
                range: (0.0, 1.0),
                enabled: true,
            },
            ZoneRef {
                id: sidestick_core::profile::ItemId(2),
                name: "Right".into(),
                axis: Some(InputRef {
                    device: stick,
                    control: Control::Axis(sidestick_core::input::Axis::X),
                }),
                range: (0.0, 1.0),
                enabled: true,
            },
        ];
        let found = addons(&devices, &games, &zones);
        assert_eq!(
            found.len(),
            1,
            "not the stick, not an add-on out of the profile (P22)"
        );
        assert_eq!(found[0].signature, "fake");
        assert_eq!(found[0].name, "Fake game");
        assert_eq!(found[0].states.len(), 1);
        assert_eq!(found[0].states[0].values.len(), 2);
        assert_eq!(found[0].zones, ["Fast"]);
    }

    #[test]
    fn a_link_reads_in_words() {
        let w = Words::english();
        let fake = DeviceId::game("fake");
        let a = WaitAddon {
            device: fake,
            signature: "fake".into(),
            name: "Fake".into(),
            states: followables(&[gear(fake, 1, "down")]),
            zones: vec!["Fast".into()],
        };
        let mut u = state(&a, &a.states[0], "down", false);
        assert_eq!(words(&w, &u, std::slice::from_ref(&a)), "Gear is down");
        u.not = true;
        assert_eq!(words(&w, &u, std::slice::from_ref(&a)), "Gear is not down");
        let picked = zone("Fast", true);
        assert_eq!(words(&w, &picked, &[]), "not Fast");
        // Another profile's name: as written.
        let other = Until::state("msfs", "GEAR HANDLE POSITION", "down");
        assert_eq!(words(&w, &other, &[a]), "GEAR HANDLE POSITION is down");
    }
}
