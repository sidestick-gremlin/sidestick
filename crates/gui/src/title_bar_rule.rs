//! Our own title bar's rules (DESIGN.md GUI "Our own title bar"): where the window's edges resize it and what the
//! strip drops when the window is narrow. Pure, tested anywhere; the strip itself is `title_bar.rs` (Windows).

/// Where a press resizes the window from: one of its four sides or four corners.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    South,
    East,
    West,
    NorthEast,
    NorthWest,
    SouthEast,
    SouthWest,
}

/// The resize zones of a window `width` × `height` (points): a band `border` wide along each side, the corners squares
/// twice that (easier to hit), the corners winning where they overlap the sides. Each as `(edge, [x, y, w, h])`.
/// None for a window too small to hold them (it never is: the window's minimum size is far bigger).
pub fn zones(width: f32, height: f32, border: f32) -> Vec<(Edge, [f32; 4])> {
    let corner = border * 2.0;
    if width < corner * 2.0 || height < corner * 2.0 || border <= 0.0 {
        return Vec::new();
    }
    let (right, bottom) = (width - border, height - border);
    let (inner_w, inner_h) = (width - corner * 2.0, height - corner * 2.0);
    vec![
        (Edge::NorthWest, [0.0, 0.0, corner, corner]),
        (Edge::NorthEast, [width - corner, 0.0, corner, corner]),
        (Edge::SouthWest, [0.0, height - corner, corner, corner]),
        (
            Edge::SouthEast,
            [width - corner, height - corner, corner, corner],
        ),
        (Edge::North, [corner, 0.0, inner_w, border]),
        (Edge::South, [corner, bottom, inner_w, border]),
        (Edge::West, [0.0, corner, border, inner_h]),
        (Edge::East, [right, corner, border, inner_h]),
    ]
}

/// The edge under a point (`x`, `y` from the window's top left), as [`zones`] lays them out.
pub fn edge_at(x: f32, y: f32, width: f32, height: f32, border: f32) -> Option<Edge> {
    zones(width, height, border)
        .into_iter()
        .find(|(_, [zx, zy, zw, zh])| x >= *zx && x < zx + zw && y >= *zy && y < zy + zh)
        .map(|(edge, _)| edge)
}

/// What the strip shows on its right, after what always shows (the cog, "?", the bug's icon and the window buttons).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Shown {
    /// The version, in plain text.
    pub version: bool,
    /// "Report a bug" in words beside its icon (the icon alone without).
    pub report_word: bool,
}

/// What fits in `free` points (the strip's width less the app's name and what always shows): the version goes first,
/// then the pill's word.
pub fn shown(free: f32, version: f32, report_word: f32) -> Shown {
    if free >= version + report_word {
        Shown {
            version: true,
            report_word: true,
        }
    } else {
        Shown {
            version: false,
            report_word: free >= report_word,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_corners_win_over_the_sides() {
        let (w, h, b) = (800.0, 600.0, 6.0);
        assert_eq!(edge_at(1.0, 1.0, w, h, b), Some(Edge::NorthWest));
        // Inside the corner's square, past the side's band: still the corner.
        assert_eq!(edge_at(10.0, 2.0, w, h, b), Some(Edge::NorthWest));
        assert_eq!(edge_at(799.0, 599.0, w, h, b), Some(Edge::SouthEast));
        assert_eq!(edge_at(795.0, 3.0, w, h, b), Some(Edge::NorthEast));
        assert_eq!(edge_at(2.0, 595.0, w, h, b), Some(Edge::SouthWest));
    }

    #[test]
    fn the_sides_and_the_middle() {
        let (w, h, b) = (800.0, 600.0, 6.0);
        assert_eq!(edge_at(400.0, 2.0, w, h, b), Some(Edge::North));
        assert_eq!(edge_at(400.0, 597.0, w, h, b), Some(Edge::South));
        assert_eq!(edge_at(1.0, 300.0, w, h, b), Some(Edge::West));
        assert_eq!(edge_at(798.0, 300.0, w, h, b), Some(Edge::East));
        assert_eq!(edge_at(400.0, 300.0, w, h, b), None);
        // Just inside the band's end.
        assert_eq!(edge_at(400.0, 6.0, w, h, b), None);
    }

    #[test]
    fn every_zone_inside_the_window_and_none_overlapping() {
        let (w, h) = (720.0, 460.0);
        let z = zones(w, h, 6.0);
        assert_eq!(z.len(), 8);
        for (i, (_, [x, y, zw, zh])) in z.iter().enumerate() {
            assert!(*x >= 0.0 && *y >= 0.0 && x + zw <= w && y + zh <= h);
            for (_, [x2, y2, w2, h2]) in &z[i + 1..] {
                let apart = x + zw <= *x2 || x2 + w2 <= *x || y + zh <= *y2 || y2 + h2 <= *y;
                assert!(apart);
            }
        }
    }

    #[test]
    fn a_tiny_window_has_no_zones() {
        assert!(zones(10.0, 10.0, 6.0).is_empty());
        assert!(zones(800.0, 600.0, 0.0).is_empty());
    }

    #[test]
    fn the_version_goes_first_then_the_word() {
        assert_eq!(
            shown(200.0, 60.0, 90.0),
            Shown {
                version: true,
                report_word: true
            }
        );
        assert_eq!(
            shown(120.0, 60.0, 90.0),
            Shown {
                version: false,
                report_word: true
            }
        );
        assert_eq!(
            shown(50.0, 60.0, 90.0),
            Shown {
                version: false,
                report_word: false
            }
        );
    }
}
