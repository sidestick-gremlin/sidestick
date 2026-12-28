//! "Which device is this?", its words without egui (tested anywhere; the window is `which_device.rs`): what differs from the
//! one we know, and what the pick does. The rules are `sidestick_core::which_device`'s. Sketch
//! `docs/gui/confirm-device.html`.

use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::which_device::{Differs, SerialSays};

use crate::i18n::Words;
use crate::model::{KnownDevice, WhichDevice};

/// The user's answer: a known device, or a new one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Known(DeviceId),
    New,
}

/// The line under the title: one plugged in, or several that may each be the one.
pub fn intro(w: &Words, plugged: usize) -> String {
    match plugged {
        0 | 1 => w.get("which_device.intro", &[]),
        n => w.get("which_device.intro_many", &[("n", &n.to_string())]),
    }
}

/// What differs, a line each: what it's about, and what it says. The known device picked, else what's true of all of them.
pub fn lines(w: &Words, d: &WhichDevice, answer: Option<Answer>) -> Vec<(String, String)> {
    let differs = match answer {
        Some(Answer::Known(id)) => (d.known.iter())
            .find(|k| k.id == id)
            .map(|k| k.differs.clone())
            .unwrap_or_default(),
        _ => sidestick_core::which_device::shared(
            &(d.known.iter())
                .map(|k| k.differs.clone())
                .collect::<Vec<_>>(),
        ),
    };
    differs.iter().map(|d| line(w, d)).collect()
}

fn line(w: &Words, d: &Differs) -> (String, String) {
    let was = |is: String, was: String| w.get("which_device.was", &[("is", &is), ("was", &was)]);
    let usb = |(vid, pid): (u16, u16)| format!("{vid:04X}:{pid:04X}");
    match d {
        Differs::Name { was } => (
            w.get("which_device.name", &[]),
            w.get("which_device.name_was", &[("name", was)]),
        ),
        Differs::UsbId { was: old, is } => {
            (w.get("which_device.usb_id", &[]), was(usb(*is), usb(*old)))
        }
        // As many as before but not the same ones: their names.
        Differs::Axes { was: old, is } => {
            let say = |axes: &[Axis]| match old.len() == is.len() {
                true => (axes.iter())
                    .map(|a| crate::describe::axis(w, *a))
                    .collect::<Vec<_>>()
                    .join(" "),
                false => axes.len().to_string(),
            };
            (w.get("which_device.axes", &[]), was(say(is), say(old)))
        }
        Differs::Buttons { was: old, is } => (
            w.get("which_device.buttons", &[]),
            was(is.to_string(), old.to_string()),
        ),
        Differs::Hats { was: old, is } => (
            w.get("which_device.hats", &[]),
            was(is.to_string(), old.to_string()),
        ),
        Differs::Port => (
            w.get("which_device.port", &[]),
            w.get("which_device.another_port", &[]),
        ),
        Differs::Serial(says) => (
            w.get("which_device.serial", &[]),
            match says {
                SerialSays::Same => w.get("which_device.serial_same", &[]),
                SerialSays::None => w.get("which_device.serial_none", &[]),
                SerialSays::Added => w.get("which_device.serial_added", &[]),
                SerialSays::Lost => w.get("which_device.serial_lost", &[]),
            },
        ),
    }
}

/// What the pick does, under the dropdown; nothing before one.
pub fn then(w: &Words, known: &[KnownDevice], answer: Option<Answer>) -> String {
    match answer {
        None => String::new(),
        Some(Answer::New) => match known {
            [one] => w.get("which_device.new_then", &[("device", &one.label)]),
            _ => w.get("which_device.new_then_many", &[]),
        },
        Some(Answer::Known(id)) => {
            let keeps = w.get("which_device.keeps", &[]);
            match known.iter().find(|k| k.id == id).map_or(0, |k| k.lost) {
                0 => keeps,
                n => format!("{keeps} {}", w.count("which_device.lost", n, &[])),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::led::Color;

    fn id(n: u128) -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(n))
    }

    fn known(n: u128, label: &str, differs: Vec<Differs>, lost: usize) -> KnownDevice {
        KnownDevice {
            id: id(n),
            label: label.into(),
            color: Color::rgb(1, 2, 3),
            differs,
            lost,
        }
    }

    fn device(known: Vec<KnownDevice>) -> WhichDevice {
        WhichDevice {
            hardware: id(99),
            fingerprint: sidestick_core::bindings::Fingerprint {
                vid: 0x3344,
                pid: 0x0196,
                name: "VMAX Throttle".into(),
                serial: None,
                interface: None,
                path: None,
                axes: Vec::new(),
                buttons: 48,
                hats: 0,
            },
            known,
            new_color: Color::rgb(4, 5, 6),
        }
    }

    #[test]
    fn a_changed_device_says_what_changed_and_what_the_pick_keeps() {
        let w = Words::english();
        let d = device(vec![known(
            1,
            "Throttle",
            vec![
                Differs::Name {
                    was: "VPC VMAX".into(),
                },
                Differs::Buttons { was: 55, is: 48 },
                Differs::Serial(SerialSays::Same),
            ],
            2,
        )]);
        // One known device: the same lines before and after the pick.
        for answer in [None, Some(Answer::Known(id(1))), Some(Answer::New)] {
            let said: Vec<String> = (lines(&w, &d, answer).into_iter())
                .map(|(a, b)| format!("{a}: {b}"))
                .collect();
            assert_eq!(
                said,
                [
                    "Name: was \"VPC VMAX\"",
                    "Buttons: 48, was 55",
                    "Serial number: the same"
                ]
            );
        }
        assert_eq!(then(&w, &d.known, None), "");
        assert_eq!(
            then(&w, &d.known, Some(Answer::Known(id(1)))),
            "It keeps its mappings, LEDs and calibration. 2 mappings use inputs it no longer has: they stay, marked \"gone\"."
        );
        assert_eq!(
            then(&w, &d.known, Some(Answer::New)),
            "It gets a card of its own, with nothing set up yet. Throttle stays offline."
        );
    }

    #[test]
    fn several_known_ones_share_only_what_is_true_of_all() {
        let w = Words::english();
        let port = Differs::Port;
        let serial = Differs::Serial(SerialSays::None);
        let d = device(vec![
            known(1, "Mine", vec![port.clone(), serial.clone()], 0),
            known(
                2,
                "The kids'",
                vec![Differs::Buttons { was: 14, is: 15 }, port, serial],
                0,
            ),
        ]);
        assert_eq!(lines(&w, &d, None).len(), 2);
        assert_eq!(lines(&w, &d, Some(Answer::Known(id(2)))).len(), 3);
        assert_eq!(
            then(&w, &d.known, Some(Answer::New)),
            "It gets a card of its own, with nothing set up yet. The devices you know stay offline."
        );
        assert_eq!(
            then(&w, &d.known, Some(Answer::Known(id(1)))),
            "It keeps its mappings, LEDs and calibration."
        );
    }

    /// Every line has its words (French too: the translation files hold the same keys, their own test).
    #[test]
    fn every_difference_is_worded() {
        let w = Words::english();
        let axes = |a: &[Axis]| a.to_vec();
        for d in [
            Differs::UsbId {
                was: (0x3344, 0x0196),
                is: (0x3344, 0x0197),
            },
            Differs::Axes {
                was: axes(&[Axis::X, Axis::Y]),
                is: axes(&[Axis::X]),
            },
            Differs::Axes {
                was: axes(&[Axis::X]),
                is: axes(&[Axis::Y]),
            },
            Differs::Hats { was: 1, is: 0 },
            Differs::Port,
            Differs::Serial(SerialSays::Added),
            Differs::Serial(SerialSays::Lost),
        ] {
            let (a, b) = line(&w, &d);
            assert!(!a.is_empty() && !b.is_empty());
            assert!(!a.contains("which_device") && !b.contains("which_device"));
        }
        let (_, axes) = line(
            &w,
            &Differs::Axes {
                was: axes(&[Axis::X]),
                is: axes(&[Axis::Y]),
            },
        );
        assert_eq!(axes, "Y, was X");
    }
}
