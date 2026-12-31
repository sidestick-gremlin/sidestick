//! The live output window's pure part (DESIGN.md "Live output display", point 3): an axis's value in %, the
//! chips of what's pressed, in number order, the segments of the line of devices on top of each card. Tested
//! anywhere; the window itself is `live.rs` (Windows).

use sidestick_core::input::HatValue;

use crate::model::LiveDevice;

/// An axis's value as the card writes it: -100 … 100 %, or 0 … 100 % for a one-sided axis, rounded to this many
/// `decimals` ("-0" never shows).
pub fn percent(value: f64, one_sided: bool, decimals: u8) -> f64 {
    let v = value.clamp(-1.0, 1.0);
    let p = if one_sided {
        (v + 1.0) * 50.0
    } else {
        v * 100.0
    };
    let ten = 10f64.powi(decimals.into());
    let p = (p * ten).round() / ten;
    if p == 0.0 { 0.0 } else { p }
}

/// One chip on a card: a button or a hat, in number order (buttons first, then hats).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chip {
    Button(u16),
    /// A hat and its arrow ("↗").
    Hat(u8, char),
}

/// The chips of what a vJoy device holds pressed: buttons in number order, then hats (DESIGN.md, point 3: "3",
/// "12", "Hat 1 ↗").
pub fn chips(device: &LiveDevice) -> Vec<Chip> {
    let mut buttons = device.buttons.clone();
    buttons.sort_unstable();
    let mut hats = device.hats.clone();
    hats.sort_unstable_by_key(|&(n, _)| n);
    buttons
        .into_iter()
        .map(Chip::Button)
        .chain(
            hats.into_iter()
                .filter_map(|(n, v)| arrow(v).map(|a| Chip::Hat(n, a))),
        )
        .collect()
}

/// A hat's direction as an arrow, to the nearest of eight; none when centered.
pub fn arrow(value: HatValue) -> Option<char> {
    const ARROWS: [char; 8] = ['↑', '↗', '→', '↘', '↓', '↙', '←', '↖'];
    match value {
        HatValue::Centered => None,
        HatValue::Direction(d) => {
            let eighth = ((u32::from(d) % 36000 + 2250) / 4500) % 8;
            Some(ARROWS[eighth as usize])
        }
    }
}

/// The segments of a card's line (point 3): `n` equal parts of `left .. right`, edge to edge, the last one ending
/// exactly at `right` (no gap left by rounding).
pub fn segments(left: f32, right: f32, n: usize) -> Vec<(f32, f32)> {
    let width = (right - left).max(0.0);
    (0..n)
        .map(|i| {
            let at = |k: usize| left + width * k as f32 / n as f32;
            (at(i), if i + 1 == n { right } else { at(i + 1) })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn segments_share_the_line_edge_to_edge() {
        assert!(super::segments(0.0, 90.0, 0).is_empty());
        assert_eq!(super::segments(0.0, 90.0, 1), vec![(0.0, 90.0)]);
        assert_eq!(
            super::segments(10.0, 100.0, 3),
            vec![(10.0, 40.0), (40.0, 70.0), (70.0, 100.0)]
        );
    }

    use super::*;

    #[test]
    fn percent_rounds_and_never_shows_minus_zero() {
        assert_eq!(percent(-1.0, false, 0), -100.0);
        assert_eq!(percent(1.0, false, 0), 100.0);
        assert_eq!(percent(0.004, false, 0), 0.0);
        assert_eq!(percent(-0.004, false, 0), 0.0);
        assert_eq!(percent(0.335, false, 0), 34.0);
        assert_eq!(percent(3.0, false, 0), 100.0);
        // A click of 0.6 %.
        assert_eq!(percent(-0.006, false, 1), -0.6);
        // One-sided: its rest at 0 %, the middle of vJoy's range at 50 %.
        assert_eq!(percent(-1.0, true, 0), 0.0);
        assert_eq!(percent(0.0, true, 0), 50.0);
        assert_eq!(percent(1.0, true, 0), 100.0);
    }

    #[test]
    fn chips_are_buttons_then_hats_in_number_order() {
        let device = LiveDevice {
            vjoy: 1,
            axes: Vec::new(),
            buttons: vec![12, 3],
            hats: vec![
                (2, HatValue::Direction(27000)),
                (1, HatValue::Direction(4500)),
            ],
        };
        assert_eq!(
            chips(&device),
            [
                Chip::Button(3),
                Chip::Button(12),
                Chip::Hat(1, '↗'),
                Chip::Hat(2, '←'),
            ]
        );
    }

    #[test]
    fn arrows_go_to_the_nearest_eighth() {
        assert_eq!(arrow(HatValue::Centered), None);
        assert_eq!(arrow(HatValue::Direction(0)), Some('↑'));
        assert_eq!(arrow(HatValue::Direction(35000)), Some('↑'));
        assert_eq!(arrow(HatValue::Direction(9000)), Some('→'));
        assert_eq!(arrow(HatValue::Direction(13400)), Some('↘'));
        assert_eq!(arrow(HatValue::Direction(18000)), Some('↓'));
    }

    #[test]
    fn neutral_keeps_the_axes_and_lets_go_of_everything() {
        use crate::model::LiveAxis;
        use sidestick_core::input::Axis;
        let device = LiveDevice {
            vjoy: 2,
            axes: vec![
                LiveAxis {
                    axis: Axis::X,
                    value: 0.7,
                    rest: 0.0,
                    one_sided: false,
                    decimals: 0,
                },
                // A brake or throttle rests at its low end.
                LiveAxis {
                    axis: Axis::Z,
                    value: 0.4,
                    rest: -1.0,
                    one_sided: true,
                    decimals: 0,
                },
                // A calibrated throttle with a curve drawn on centered: at its low end too.
                LiveAxis {
                    axis: Axis::Rz,
                    value: 0.4,
                    rest: -1.0,
                    one_sided: false,
                    decimals: 0,
                },
            ],
            buttons: vec![1],
            hats: vec![(1, HatValue::Direction(0))],
        };
        let neutral = device.neutral();
        assert_eq!(neutral.axes.len(), 3);
        assert_eq!(neutral.axes[0].value, 0.0);
        assert_eq!(neutral.axes[1].value, -1.0);
        assert_eq!(neutral.axes[2].value, -1.0);
        assert!(chips(&neutral).is_empty());
    }
}
