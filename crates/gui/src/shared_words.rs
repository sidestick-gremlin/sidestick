//! The words of a preset's shared condition (DESIGN.md "A preset's condition, shared in a profile"; EDGE_CASES A7):
//! the curve editor's "Conditional: Button 2 or Button 3 · same on 6 axes", the yellow "centered unless Button 2 or Button 3 is
//! held". Pure: tested anywhere.

use sidestick_core::condition::{Conditions, Reads, Test};
use sidestick_core::input::{Control, DeviceId};
use sidestick_core::profile::zone_of;

use crate::condition_form::arrow;
use crate::i18n::Words;

/// How the words name what a condition reads: the device view's tabs and zones, or home's cards and a finding's
/// zone names.
pub struct Names<'a> {
    /// A device's label; None when it has none to show (a merge, a device not in the profile).
    pub device: &'a dyn Fn(DeviceId) -> Option<String>,
    /// A zone's name and the device of its axis, by its place in the profile's zones.
    pub zone: &'a dyn Fn(usize) -> Option<(String, Option<DeviceId>)>,
}

impl std::fmt::Debug for Names<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Names")
    }
}

/// The conditions as one short list: "Stick · Button 2 or Button 3" (the device once when they all share it), "and"
/// for all of them. A `not` says so ("Button 2 not held", "zone Hard off").
pub fn list(w: &Words, when: &Conditions, names: &Names) -> String {
    let items: Vec<(Option<String>, String)> = (when.list.iter())
        .map(|c| {
            let not = |key: &str| {
                if c.not {
                    format!(" {}", w.get(key, &[]))
                } else {
                    String::new()
                }
            };
            match &c.input {
                Reads::Gone(g) => (
                    None,
                    w.get("conditions.gone_zone", &[("name", &g.name)]) + &not("conditions.off"),
                ),
                Reads::Input(input) => match zone_of(*input) {
                    Some(z) => {
                        let (name, device) = (names.zone)(z).unwrap_or_default();
                        (
                            device.and_then(names.device),
                            w.get("conditions.zone", &[("name", &name)]) + &not("conditions.off"),
                        )
                    }
                    None => {
                        let what = match (input.control, c.test) {
                            (Control::Hat(n), Test::Toward(d)) => w.get(
                                "conditions.hat",
                                &[("n", &n.to_string()), ("way", &arrow(d))],
                            ),
                            (control, _) => crate::describe::input(w, control),
                        };
                        (
                            (names.device)(input.device),
                            what + &not("conditions.not_held"),
                        )
                    }
                },
            }
        })
        .collect();
    let join = w.get(if when.any { "shared.or" } else { "shared.and" }, &[]);
    let one_device = items.first().and_then(|(d, _)| d.clone()).filter(|d| {
        items
            .iter()
            .all(|(other, _)| other.as_deref() == Some(d.as_str()))
    });
    match one_device {
        Some(device) => {
            let whats: Vec<&str> = items.iter().map(|(_, what)| what.as_str()).collect();
            format!("{device} · {}", whats.join(&join))
        }
        None => {
            let each: Vec<String> = (items.into_iter())
                .map(|(device, what)| match device {
                    Some(d) => format!("{d} · {what}"),
                    None => what,
                })
                .collect();
            each.join(&join)
        }
    }
}

/// The curve editor's footnote on a linked action: "Conditional: Stick · Button 2 or Button 3 · same on 6 axes" ("Conditional: …"
/// alone when it's the only one linked).
pub fn card(w: &Words, when: &Conditions, uses: usize, names: &Names) -> String {
    w.count("shared.card", uses, &[("list", &list(w, when, names))])
}

/// A7's yellow line: "centered unless Stick · Button 2 or Button 3 is held"; "are held"
/// when all of them must be; anything but held buttons and hats: "centered unless: …".
pub fn alone(w: &Words, when: &Conditions, names: &Names) -> String {
    let held = (when.list.iter()).all(|c| {
        !c.not
            && matches!(c.test, Test::Held | Test::Toward(_))
            && c.input.input().is_some_and(|i| zone_of(i).is_none())
    });
    let key = match (held, when.any || when.list.len() < 2) {
        (true, true) => "shared.alone_held",
        (true, false) => "shared.alone_all_held",
        (false, _) => "shared.alone",
    };
    w.get(key, &[("list", &list(w, when, names))])
}

#[cfg(test)]
mod tests {
    use sidestick_core::condition::{Condition, Gone, HatDirection};
    use sidestick_core::input::InputRef;
    use sidestick_core::profile::{ItemId, zone_input};

    use super::*;

    fn stick() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(1))
    }

    fn pedals() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(2))
    }

    fn on(device: DeviceId, control: Control, test: Test) -> Condition {
        Condition {
            input: Reads::Input(InputRef { device, control }),
            test,
            not: false,
        }
    }

    fn button(device: DeviceId, n: u16) -> Condition {
        on(device, Control::Button(n), Test::Held)
    }

    fn check(when: Conditions, card: &str, uses: usize, alone: &str) {
        let w = Words::english();
        let device = |d: DeviceId| {
            (d == stick())
                .then(|| "Stick".to_string())
                .or((d == pedals()).then(|| "Pedals".to_string()))
        };
        let zone = |z: usize| (z == 0).then(|| ("Hard".to_string(), Some(pedals())));
        let names = Names {
            device: &device,
            zone: &zone,
        };
        assert_eq!(super::card(&w, &when, uses, &names), card);
        assert_eq!(super::alone(&w, &when, &names), alone);
    }

    #[test]
    fn a_precision_curve_reads_as_one_would_say_it() {
        check(
            Conditions {
                light: Vec::new(),
                light_preset: None,
                light_was_preset: None,
                any: true,
                list: vec![button(stick(), 2), button(stick(), 3)],
            },
            "Conditional: Stick · Button 2 or Button 3 · same on 6 axes",
            6,
            "centered unless Stick · Button 2 or Button 3 is held",
        );
    }

    #[test]
    fn two_devices_a_not_a_zone_and_a_hat_name_each_place() {
        let mut not = button(stick(), 2);
        not.not = true;
        check(
            Conditions {
                light: Vec::new(),
                light_preset: None,
                light_was_preset: None,
                any: false,
                list: vec![
                    not,
                    Condition {
                        input: Reads::Input(zone_input(0)),
                        test: Test::Held,
                        not: false,
                    },
                ],
            },
            "Conditional: Stick · Button 2 not held and Pedals · zone Hard",
            1,
            "centered unless: Stick · Button 2 not held and Pedals · zone Hard",
        );
        check(
            Conditions {
                light: Vec::new(),
                light_preset: None,
                light_was_preset: None,
                any: false,
                list: vec![
                    on(stick(), Control::Hat(1), Test::Toward(HatDirection::Up)),
                    button(pedals(), 1),
                ],
            },
            "Conditional: Stick · Hat 1 ↑ and Pedals · Button 1 · same on 2 axes",
            2,
            "centered unless Stick · Hat 1 ↑ and Pedals · Button 1 are held",
        );
        // A gone zone: its name, no device.
        check(
            Conditions {
                light: Vec::new(),
                light_preset: None,
                light_was_preset: None,
                any: false,
                list: vec![Condition {
                    input: Reads::Gone(Gone {
                        id: ItemId(7),
                        name: "Soft".into(),
                    }),
                    test: Test::Held,
                    not: false,
                }],
            },
            "Conditional: zone Soft (gone)",
            1,
            "centered unless: zone Soft (gone)",
        );
    }
}
