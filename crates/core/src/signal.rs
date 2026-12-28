//! App signals on the LEDs (DESIGN.md "The LED canvas", point 17): the app telling the user something on the devices
//! themselves, over everything. The first: "Inputs held" (Hold inputs).
//!
//! **A signal is a built-in LED preset**: its lines are the app's default until the user edits them, then one file
//! (`presets\signals\<key>.toml`); "Reset to default" drops the file. Its lines are an LED action's, with one more
//! target, "All LEDs" ([`LedTarget::All`]), and **a blink's dark half is dark** ([`darken`]), never what's under.
//!
//! **How it plays** (the engine's internals): `run` tells the LED thread a signal starts or ends, with its lines
//! worked out per LED ([`plan`]) against the bindings at that moment (a device set up since is in "All LEDs"); the
//! thread draws them over everything, so nothing runs on the update path and time runs on underneath (G9).

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::bindings::Bindings;
use crate::led::{Brightness, Color, DeviceLed, LedSequence, LedState, LedStep};
use crate::profile::{LedLine, LedTarget};
use crate::times::Period;

/// One app signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AppSignal {
    /// Hold inputs (Ctrl+Shift+A): every axis held where it is.
    InputsHeld,
}

impl AppSignal {
    /// Every signal, in the list's order.
    pub const ALL: [AppSignal; 1] = [AppSignal::InputsHeld];

    /// Its file's name and its key in the file: never translated, never shown.
    pub fn key(self) -> &'static str {
        match self {
            AppSignal::InputsHeld => "inputs-held",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    /// The app's default: "Inputs held", every LED medium orange, a slow blink to dark.
    pub fn default_lines(self) -> Vec<LedLine> {
        match self {
            AppSignal::InputsHeld => vec![LedLine::Show {
                targets: vec![LedTarget::All],
                show: LedState::Blink {
                    color: Color::rgb(255, 128, 0).at(Brightness::Medium),
                    period: Period::Slow,
                    between: None,
                },
            }],
        }
    }
}

/// Every signal's lines: the user's where they edited it (its file), else the default.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Signals {
    edited: BTreeMap<AppSignal, Vec<LedLine>>,
}

impl Signals {
    pub fn lines(&self, signal: AppSignal) -> Vec<LedLine> {
        self.edited
            .get(&signal)
            .cloned()
            .unwrap_or_else(|| signal.default_lines())
    }

    /// No file: the app's default.
    pub fn is_default(&self, signal: AppSignal) -> bool {
        !self.edited.contains_key(&signal)
    }

    /// Its lines as edited, or None: back to the default ("Reset to default").
    pub fn set(&mut self, signal: AppSignal, lines: Option<Vec<LedLine>>) {
        match lines {
            Some(l) => self.edited.insert(signal, l),
            None => self.edited.remove(&signal),
        };
    }

    /// A device's group deleted (G14, G17): it leaves every signal's lines (a line left with no target goes; a signal
    /// left naming nothing is back to its default). The signals whose lines changed, with their lines now (None: the
    /// default, no file).
    pub fn forget_group(
        &mut self,
        device: crate::input::DeviceId,
        id: crate::profile::ItemId,
    ) -> Vec<(AppSignal, Option<Vec<LedLine>>)> {
        let gone = LedTarget::Group { device, id };
        let mut changed = Vec::new();
        for (signal, lines) in &mut self.edited {
            if lines.iter().any(|l| l.targets().contains(&gone)) {
                let empty = crate::led_layout::drop_target(lines, &mut Vec::new(), |t| *t == gone);
                changed.push((*signal, (!empty).then(|| lines.clone())));
            }
        }
        for (signal, lines) in &changed {
            if lines.is_none() {
                self.edited.remove(signal);
            }
        }
        changed
    }
}

/// A target's LEDs as the bindings have them: an LED itself; a device group's LEDs (a signal is the PC's, so the
/// device's groups, never a profile's copy); "All LEDs": every placed LED of every device whose LED setup is done
/// (a device without one gets nothing: its real LEDs are unknown; an address not placed gets nothing).
pub fn leds_of(bindings: &Bindings, target: &LedTarget) -> Vec<DeviceLed> {
    match *target {
        LedTarget::Led(l) => vec![l],
        LedTarget::Group { device, id } => (bindings.get(device))
            .and_then(|b| b.led_groups.iter().find(|g| g.id == id))
            .map(|g| {
                g.leds
                    .iter()
                    .map(|&led| DeviceLed { device, led })
                    .collect()
            })
            .unwrap_or_default(),
        LedTarget::All => (bindings.devices.iter())
            .filter(|b| !b.no_leds)
            .flat_map(|b| {
                (b.led_layout.iter())
                    .filter(|(_, place)| place.at.is_some())
                    .map(|(&led, _)| DeviceLed { device: b.id, led })
            })
            .collect(),
    }
}

/// A signal's lines per LED, against the bindings now: each LED's look (its blinks' dark halves dark) and when it
/// starts after the signal's own start.
pub fn plan(bindings: &Bindings, lines: &[LedLine]) -> Vec<(DeviceLed, Duration, LedState)> {
    crate::eval::signal_plan(lines, &|t| leds_of(bindings, t))
        .into_iter()
        .map(|(led, at, show)| (led, at, darken(&show)))
        .collect()
}

/// [`plan`] on the active profile's devices only (one out of it may be offline anyway).
pub fn plan_on(
    bindings: &Bindings,
    lines: &[LedLine],
    members: &std::collections::BTreeSet<crate::input::DeviceId>,
) -> Vec<(DeviceLed, Duration, LedState)> {
    let mut leds = plan(bindings, lines);
    leds.retain(|(led, _, _)| members.contains(&led.device));
    leds
}

/// A look with every blink's dark half dark (in a signal, never what's under). "Show on the
/// device" uses it too, so the preview is the signal.
pub fn darken(show: &LedState) -> LedState {
    match show {
        LedState::Blink {
            color,
            period,
            between: None,
        } => LedState::Blink {
            color: *color,
            period: *period,
            between: Some(Color::OFF),
        },
        LedState::Sequence(seq) => LedState::Sequence(Arc::new(LedSequence {
            name: seq.name.clone(),
            steps: (seq.steps.iter())
                .map(|s| LedStep {
                    show: darken(&s.show),
                    length: s.length,
                })
                .collect(),
        })),
        other => other.clone(),
    }
}

#[cfg(test)]
mod tests;
