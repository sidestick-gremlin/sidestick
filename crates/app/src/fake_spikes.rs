//! Fake spikes, for testing live health's notice and the device's file without a spiky device (DESIGN.md "Live health,
//! its first case"; the WarBRD it was seen on hasn't spiked since its recalibration). Dev builds only:
//! `SIDESTICK_FAKE_SPIKES=ry` makes that axis of every watched device read exactly 1.0 in one report every few seconds,
//! then its real value again at the next one: the real watch, filter, notice and session counts see it as a spike.
//! Never in a release build.

use std::time::Duration;

use sidestick_core::input::Axis;

/// How often a fake spike is laid.
const EVERY: Duration = Duration::from_secs(4);

#[derive(Debug)]
pub struct FakeSpikes {
    axis: Axis,
    next: Duration,
}

impl FakeSpikes {
    /// From `SIDESTICK_FAKE_SPIKES` (an axis's name, "ry"), in a dev build only.
    pub fn from_env() -> Option<Self> {
        if !cfg!(debug_assertions) {
            return None;
        }
        let name = std::env::var("SIDESTICK_FAKE_SPIKES").ok()?;
        let axis = Axis::ALL
            .into_iter()
            .find(|&a| sidestick_core::config::axis_name(a) == name.trim())?;
        crate::session_log::quiet(&format!(
            "health: fake spikes on {name} every {} s (SIDESTICK_FAKE_SPIKES, a dev build)",
            EVERY.as_secs()
        ));
        Some(Self { axis, next: EVERY })
    }

    /// Whether a spike is due at `now` (once each [`EVERY`]): then [`Self::lay`] on this wake's reports.
    pub fn due(&mut self, now: Duration) -> bool {
        if now < self.next {
            return false;
        }
        self.next = now + EVERY;
        true
    }

    /// The spike laid on one report: its axis at an end.
    pub fn lay(&self, axes: &mut [(Axis, f64)]) {
        for (a, v) in axes {
            if *a == self.axis {
                *v = 1.0;
            }
        }
    }
}
