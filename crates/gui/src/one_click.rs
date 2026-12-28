//! Ctrl + press in an editor, a moment after the press: one click on some devices (a Virpil's two-stage button, a hat's
//! push) presses two buttons, so taking the first at once would leave no way to pick the second. The buttons of one
//! click are gathered for [`WAIT`]; the last one is taken and the same click again gives the other. Pure, tested anywhere.

use std::time::{Duration, Instant};

use sidestick_core::input::InputRef;

/// How long a click's buttons are waited for: 30 ms, and the time between two looks at a device while Off
/// (8 ms), which can set two presses that much further apart.
pub const WAIT: Duration = Duration::from_millis(40);

#[derive(Debug, Clone, Default)]
pub struct OneClick {
    /// Pressed in this click, in order.
    pressed: Vec<InputRef>,
    /// Its first press.
    since: Option<Instant>,
    /// The last click with several buttons (in no order), and the one taken.
    before: Option<(Vec<InputRef>, InputRef)>,
}

impl OneClick {
    pub fn press(&mut self, input: InputRef, at: Instant) {
        self.since.get_or_insert(at);
        if !self.pressed.contains(&input) {
            self.pressed.push(input);
        }
    }

    /// The button this click gives, once its wait is over.
    pub fn take(&mut self, now: Instant) -> Option<InputRef> {
        if self.left(now)? > Duration::ZERO {
            return None;
        }
        self.since = None;
        let mut click = std::mem::take(&mut self.pressed);
        let last = *click.last()?;
        if click.len() == 1 {
            return Some(last);
        }
        click.sort_by_key(|i| (i.device, i.control));
        let input = match &self.before {
            Some((same, taken)) if *same == click => {
                let i = click.iter().position(|c| c == taken).unwrap_or(0);
                click[(i + 1) % click.len()]
            }
            _ => last,
        };
        self.before = Some((click, input));
        Some(input)
    }

    /// How long until [`OneClick::take`] has something. None: no click waits.
    pub fn left(&self, now: Instant) -> Option<Duration> {
        Some((self.since? + WAIT).saturating_duration_since(now))
    }

    /// The editor closed: a press still waiting is nobody's.
    pub fn forget(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::{Control, DeviceId};

    use super::*;

    fn b(n: u16) -> InputRef {
        InputRef {
            device: DeviceId(uuid::Uuid::from_u128(1)),
            control: Control::Button(n),
        }
    }

    const MS: Duration = Duration::from_millis(1);

    #[test]
    fn a_lone_press_is_given_after_the_wait_each_time() {
        let (mut c, t) = (OneClick::default(), Instant::now());
        assert_eq!((c.take(t), c.left(t)), (None, None));
        for start in [t, t + 500 * MS] {
            c.press(b(5), start);
            assert_eq!(c.take(start + 39 * MS), None);
            assert_eq!(c.left(start + 30 * MS), Some(10 * MS));
            assert_eq!(c.take(start + WAIT), Some(b(5)));
            assert_eq!(c.take(start + WAIT), None, "once");
        }
    }

    #[test]
    fn a_click_with_two_buttons_gives_the_last_then_the_other() {
        let (mut c, t) = (OneClick::default(), Instant::now());
        let mut click = |at: Instant, first, second| {
            c.press(b(first), at);
            c.press(b(second), at + 25 * MS);
            // A bounce counts once, and the wait runs from the first press.
            c.press(b(first), at + 30 * MS);
            c.take(at + WAIT)
        };
        assert_eq!(click(t, 3, 4), Some(b(4)));
        // Again, in whatever order they come this time.
        assert_eq!(click(t + 900 * MS, 3, 4), Some(b(3)));
        assert_eq!(click(t + 1800 * MS, 4, 3), Some(b(4)));
        // Another click starts from its last one.
        assert_eq!(click(t + 2700 * MS, 8, 7), Some(b(7)));
    }

    #[test]
    fn two_presses_further_apart_are_two_clicks() {
        let (mut c, t) = (OneClick::default(), Instant::now());
        c.press(b(3), t);
        assert_eq!(c.take(t + 60 * MS), Some(b(3)));
        c.press(b(4), t + 80 * MS);
        assert_eq!(c.take(t + 130 * MS), Some(b(4)));
        c.press(b(3), t + 200 * MS);
        c.forget();
        assert_eq!(c.take(t + 300 * MS), None);
    }
}
