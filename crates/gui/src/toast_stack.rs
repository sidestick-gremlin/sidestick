//! The toast stack's shape (DESIGN.md "Notifications", point 7; sketch `docs/gui/toast-stack.html`): folded, the
//! newest toast in front, the older ones tucked behind it, smaller, their top edge peeking out; spread, a list. The
//! move between the two takes [`SPREAD_TIME`]. Pure geometry, tested anywhere; the window draws it.

/// How far each toast behind peeks out above the one before it (the sketch: 9 px a step).
pub const PEEK: f32 = 9.0;

/// How much narrower each step behind is (the sketch: 5 % a step).
pub const SHRINK: f32 = 0.05;

/// The gap between two spread toasts.
pub const GAP: f32 = 8.0;

/// How far past the stack the mouse may stray before it folds back (a jitter on the edge doesn't flap it).
pub const SLACK: f32 = 6.0;

/// How long spreading or folding takes, in seconds.
pub const SPREAD_TIME: f32 = 0.15;

/// A rectangle, `[left, top, right, bottom]` (y down, as on screen).
pub type Box4 = [f32; 4];

/// Smooth at both ends (smoothstep): `t` from 0 (folded) to 1 (spread).
pub fn ease(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The stack's height at `t`, for cards of these full heights (oldest first, the last in front).
pub fn height(heights: &[f32], t: f32) -> f32 {
    let Some(&front) = heights.last() else {
        return 0.0;
    };
    let n = heights.len() as f32;
    let folded = front + PEEK * (n - 1.0);
    let spread = heights.iter().sum::<f32>() + GAP * (n - 1.0);
    mix(folded, spread, t)
}

/// Card `k` (0 the oldest, the last in front) at `t`, from the stack's bottom-left corner (its top above, so
/// negative), `width` wide when full. Folded it is as tall as the front card, narrower by [`SHRINK`] a step around its
/// middle, [`PEEK`] higher a step; spread it is its own height, full width, newest at the bottom.
pub fn card(heights: &[f32], k: usize, width: f32, t: f32) -> Box4 {
    let n = heights.len();
    let step = (n - 1 - k) as f32;
    let front = heights[n - 1];
    let folded_bottom = -PEEK * step;
    let spread_bottom = -(heights[k + 1..].iter().sum::<f32>() + GAP * step);
    let bottom = mix(folded_bottom, spread_bottom, t);
    let tall = mix(front, heights[k], t);
    let wide = width * mix(1.0 - SHRINK * step, 1.0, t);
    let middle = width / 2.0;
    [
        middle - wide / 2.0,
        bottom - tall,
        middle + wide / 2.0,
        bottom,
    ]
}

/// Whether the mouse spreads the stack: over it as last drawn, with [`SLACK`] around.
pub fn hovered(stack: Option<Box4>, mouse: Option<[f32; 2]>) -> bool {
    match (stack, mouse) {
        (Some([left, top, right, bottom]), Some([x, y])) => {
            (left - SLACK..=right + SLACK).contains(&x)
                && (top - SLACK..=bottom + SLACK).contains(&y)
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEIGHTS: [f32; 3] = [50.0, 80.0, 60.0];

    fn close(a: Box4, b: Box4) -> bool {
        a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-3)
    }

    #[test]
    fn folded_the_cards_behind_peek_out_and_shrink() {
        assert!(
            close(card(&HEIGHTS, 2, 300.0, 0.0), [0.0, -60.0, 300.0, 0.0]),
            "the front"
        );
        let one = card(&HEIGHTS, 1, 300.0, 0.0);
        assert!(
            close(one, [7.5, -69.0, 292.5, -9.0]),
            "9 px up, 5 % narrower, as tall as the front: {one:?}"
        );
        let two = card(&HEIGHTS, 0, 300.0, 0.0);
        assert!(close(two, [15.0, -78.0, 285.0, -18.0]), "{two:?}");
        assert_eq!(height(&HEIGHTS, 0.0), 78.0);
    }

    #[test]
    fn spread_they_are_a_list_newest_at_the_bottom() {
        assert!(close(
            card(&HEIGHTS, 2, 300.0, 1.0),
            [0.0, -60.0, 300.0, 0.0]
        ));
        assert!(close(
            card(&HEIGHTS, 1, 300.0, 1.0),
            [0.0, -148.0, 300.0, -68.0]
        ));
        assert!(close(
            card(&HEIGHTS, 0, 300.0, 1.0),
            [0.0, -206.0, 300.0, -156.0]
        ));
        assert_eq!(height(&HEIGHTS, 1.0), 206.0);
    }

    #[test]
    fn halfway_is_between() {
        let half = card(&HEIGHTS, 1, 300.0, 0.5);
        assert!(close(half, [3.75, -108.5, 296.25, -38.5]), "{half:?}");
        assert_eq!(height(&HEIGHTS, 0.5), 142.0);
        assert_eq!(height(&[], 0.5), 0.0);
    }

    #[test]
    fn the_move_eases_in_and_out() {
        assert_eq!(ease(0.0), 0.0);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(0.5), 0.5);
        assert!(ease(0.1) < 0.1 && ease(0.9) > 0.9);
        assert_eq!(ease(2.0), 1.0);
    }

    #[test]
    fn the_mouse_spreads_it_with_some_slack() {
        let stack = Some([16.0, 500.0, 316.0, 560.0]);
        assert!(hovered(stack, Some([100.0, 530.0])));
        assert!(hovered(stack, Some([320.0, 497.0])), "just past the edge");
        assert!(!hovered(stack, Some([330.0, 530.0])));
        assert!(!hovered(None, Some([100.0, 530.0])), "no stack");
        assert!(!hovered(stack, None), "no mouse");
    }
}
