//! The Loupedeck's screen shows some colors as others (seen on a Live): a pure red leans to orange, an orange to yellow, a purple
//! is a plain blue, a magenta violet. So what's drawn on it is corrected here, by eye on the device: the colors of the profiles,
//! of the window and of every other light stay as they are, the Loupedeck's round buttons included (real LEDs).

use sidestick_core::led::Color;

/// Round the color wheel from red, a color each 30 or 60 degrees: what to send for the brightest one. The yellow, the green
/// and the blue are right as they are; the cyan, not looked at, stays.
const WHEEL: [(f32, [f32; 3]); 9] = [
    (0.0, [208.0, 0.0, 0.0]),
    (30.0, [255.0, 80.0, 0.0]),
    (60.0, [255.0, 255.0, 0.0]),
    (120.0, [0.0, 255.0, 0.0]),
    (180.0, [0.0, 255.0, 255.0]),
    (240.0, [0.0, 0.0, 255.0]),
    (270.0, [176.0, 0.0, 255.0]),
    (300.0, [255.0, 0.0, 144.0]),
    (360.0, [208.0, 0.0, 0.0]),
];
/// The brightest white.
const WHITE: [f32; 3] = [255.0, 224.0, 208.0];

/// What to send for `c`: its hue's own correction, mixed with the white's as far as it's pale, at its brightness.
pub fn shown(c: Color) -> Color {
    let [r, g, b] = [c.r, c.g, c.b].map(f32::from);
    let top = r.max(g).max(b);
    if top == 0.0 {
        return c;
    }
    let spread = top - r.min(g).min(b);
    let hue = match spread {
        0.0 => 0.0,
        _ if top == r => (60.0 * (g - b) / spread).rem_euclid(360.0),
        _ if top == g => 60.0 * (b - r) / spread + 120.0,
        _ => 60.0 * (r - g) / spread + 240.0,
    };
    let after = WHEEL.partition_point(|(h, _)| *h <= hue).clamp(1, 8);
    let ((from, a), (to, b)) = (WHEEL[after - 1], WHEEL[after]);
    let (along, pure) = ((hue - from) / (to - from), spread / top);
    let channel = |i: usize| {
        let vivid = a[i] + (b[i] - a[i]) * along;
        ((WHITE[i] + (vivid - WHITE[i]) * pure) * top / 255.0).round() as u8
    };
    Color::rgb(channel(0), channel(1), channel(2))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Color {
        s.parse().unwrap()
    }

    /// The pairs picked by eye on a Loupedeck Live.
    #[test]
    fn the_colors_seen_wrong_are_corrected() {
        for (color, sent) in [
            ("#FF0000", "#D00000"),
            ("#FF8000", "#FF5000"),
            ("#8000FF", "#B000FF"),
            ("#FF00FF", "#FF0090"),
            ("#FFFFFF", "#FFE0D0"),
            // "Inputs held"'s medium orange.
            ("#AA5500", "#AA3000"),
        ] {
            let (got, sent) = (shown(hex(color)), hex(sent));
            let near = |a: u8, b: u8| a.abs_diff(b) <= 5;
            assert!(
                near(got.r, sent.r) && near(got.g, sent.g) && near(got.b, sent.b),
                "{color}: {got}, not {sent}"
            );
        }
    }

    #[test]
    fn the_colors_seen_right_stay() {
        for color in [
            "#000000", "#00FF00", "#0000FF", "#FFFF00", "#00FFFF", "#0000AA", "#555500",
        ] {
            assert_eq!(shown(hex(color)), hex(color), "{color}");
        }
    }

    /// No jump from a color to the next one, all round the wheel and from pale to vivid, and never brighter than asked.
    #[test]
    fn close_colors_stay_close() {
        let far = |a: Color, b: Color| {
            (a.r.abs_diff(b.r))
                .max(a.g.abs_diff(b.g))
                .max(a.b.abs_diff(b.b))
        };
        for n in 0..=254 {
            for ends in [
                [Color::rgb(255, n, 0), Color::rgb(255, n + 1, 0)],
                [Color::rgb(255, 0, n), Color::rgb(255, 0, n + 1)],
                [Color::rgb(n, 0, 255), Color::rgb(n + 1, 0, 255)],
                [Color::rgb(n, 255, 0), Color::rgb(n + 1, 255, 0)],
                [Color::rgb(255, n, n), Color::rgb(255, n + 1, n + 1)],
                [Color::rgb(n, n, n), Color::rgb(n + 1, n + 1, n + 1)],
            ] {
                let [a, b] = ends.map(shown);
                assert!(far(a, b) <= 5, "{} to {}: {a} to {b}", ends[0], ends[1]);
                let top = |c: Color| c.r.max(c.g).max(c.b);
                assert!(top(a) <= top(ends[0]));
            }
        }
    }
}
