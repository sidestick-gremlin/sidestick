//! The sun's slider in the title bar (DESIGN.md "Brightness", 9): the wheel's steps, and which level it shows. Pure, tested
//! anywhere; the sun itself is in `title_bar.rs` (Windows).

use std::time::{Duration, Instant};

use sidestick_core::brightness::Level;

/// A trackpad's scroll for one step, in points: a wheel's notch is about that.
const POINTS: f32 = 40.0;
/// How long the window shows its own last pick: the app says it back within a turn of its loop (100 ms).
const MINE: Duration = Duration::from_millis(400);

/// The window's side of the slider.
#[derive(Debug, Default)]
pub struct Sun {
    /// What a trackpad scrolled short of a step.
    left: f32,
    /// The level picked here and when: shown until the app says it back, or a drag would jump to where it was.
    mine: Option<(Level, Instant)>,
}

impl Sun {
    /// The steps of a scroll, up positive: a wheel's notches (`lines`) as they are, a trackpad's points added up.
    pub fn scrolled(&mut self, delta: f32, lines: bool) -> i32 {
        if lines {
            self.left = 0.0;
            // A fast wheel can send a part of a notch: a step at least.
            return match delta {
                d if d > 0.0 => d.round().max(1.0) as i32,
                d if d < 0.0 => d.round().min(-1.0) as i32,
                _ => 0,
            };
        }
        self.left += delta / POINTS;
        let steps = self.left.trunc();
        self.left -= steps;
        steps as i32
    }

    /// The level to show, the app's being `now`.
    pub fn shown(&self, now: Level, at: Instant) -> Level {
        match self.mine {
            Some((mine, since)) if at.saturating_duration_since(since) < MINE => mine,
            _ => now,
        }
    }

    /// A level picked here.
    pub fn picked(&mut self, level: Level, at: Instant) {
        self.mine = Some((level, at));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_notch_is_a_step_and_a_trackpad_adds_up() {
        let mut s = Sun::default();
        assert_eq!(s.scrolled(1.0, true), 1);
        assert_eq!(s.scrolled(-3.0, true), -3);
        assert_eq!(s.scrolled(0.2, true), 1);
        assert_eq!(s.scrolled(0.0, true), 0);
        let steps: Vec<i32> = [15.0, 15.0, 15.0, -10.0, -80.0]
            .map(|d| s.scrolled(d, false))
            .into();
        assert_eq!(steps, [0, 0, 1, 0, -2]);
    }

    #[test]
    fn its_own_pick_shows_until_the_app_says_it_back() {
        let mut s = Sun::default();
        let t = Instant::now();
        let (three, nine) = (Level::from(3), Level::from(9));
        assert_eq!(s.shown(nine, t), nine);
        s.picked(three, t);
        assert_eq!(s.shown(nine, t + Duration::from_millis(100)), three);
        assert_eq!(s.shown(nine, t + MINE), nine, "a button moved it since");
    }
}
