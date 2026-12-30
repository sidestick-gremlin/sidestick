//! The LED canvas's pure logic (DESIGN.md "The LED canvas"), tested anywhere: the grid's snapping, the
//! selection box, moving LEDs together, Find my LEDs' pages and what each one shows on the device, a click's
//! blink. The egui side is `led_editor.rs` (Windows only).

use std::collections::BTreeMap;
use std::time::Duration;

use sidestick_core::input::DeviceId;
use sidestick_core::led::{Color, DeviceLed, LedId, LedState, VirpilLed};
use sidestick_core::times::Period;

use crate::i18n::Words;
use crate::model::{LedCover, LedPaint, LedUse, PaintFrom};

/// Find my LEDs lights this many addresses at a time (point 2: the eye tells 7 or 8 colors apart, not 20).
pub const PAGE: usize = 7;

/// Find my LEDs' colors, one per address of a page, in this order.
pub const FIND_COLORS: [(&str, Color); PAGE] = [
    ("red", Color::rgb(255, 0, 0)),
    ("green", Color::rgb(0, 255, 0)),
    ("blue", Color::rgb(0, 0, 255)),
    ("yellow", Color::rgb(255, 255, 0)),
    ("cyan", Color::rgb(0, 255, 255)),
    ("magenta", Color::rgb(255, 0, 255)),
    ("white", Color::rgb(255, 255, 255)),
];

/// A click on a square blinks that LED this long, by itself (point 2).
pub const BLINK_FOR: Duration = Duration::from_secs(6);
/// The click's blink: white, on and off twice a second.
const BLINK: Duration = Duration::from_millis(500);

/// Every address a Virpil device may have (addon 4, onboard 20, slave 20, extra 10): it doesn't say which are real.
pub fn virpil_addresses() -> Vec<LedId> {
    VirpilLed::all().into_iter().map(LedId::Virpil).collect()
}

/// How many pages Find my LEDs has for these addresses.
pub fn pages(addresses: usize) -> usize {
    addresses.div_ceil(PAGE)
}

/// Page `page`'s addresses, each with its color.
pub fn page(addresses: &[LedId], page: usize) -> Vec<(LedId, Color)> {
    addresses
        .iter()
        .skip(page * PAGE)
        .take(PAGE)
        .zip(FIND_COLORS)
        .map(|(&led, (_, color))| (led, color))
        .collect()
}

/// What Find my LEDs shows on the device for a page: its addresses in their colors, every other one off (point
/// 2: the rest of the device stays off meanwhile).
pub fn find_cover(device: DeviceId, addresses: &[LedId], page_index: usize) -> LedCover {
    let lit: BTreeMap<LedId, Color> = page(addresses, page_index).into_iter().collect();
    LedCover {
        leds: addresses
            .iter()
            .map(|&led| {
                let color = lit.get(&led).copied().unwrap_or(Color::OFF);
                (DeviceLed { device, led }, LedState::Solid(color))
            })
            .collect(),
    }
}

/// A click's blink on `led`, over `under` (Find my LEDs' page, if it runs).
pub fn with_blink(mut under: LedCover, led: DeviceLed) -> LedCover {
    under.leds.insert(
        led,
        LedState::Blink {
            color: Color::rgb(255, 255, 255),
            period: Period::Own(BLINK),
            between: Some(Color::OFF),
        },
    );
    under
}

/// A point on the canvas, in grid cells from its top left, to the cell it snaps to (rounding: point 1). Never
/// left of or above the first cell.
pub fn snap(x: f32, y: f32) -> (i32, i32) {
    ((x.round() as i32).max(0), (y.round() as i32).max(0))
}

/// LEDs at `from` moved together by `by` cells: the move is cut so none goes left of or above the first cell.
/// Returns the new spots, in the same order.
pub fn shifted(from: &[(i32, i32)], by: (i32, i32)) -> Vec<(i32, i32)> {
    let min_x = from.iter().map(|p| p.0).min().unwrap_or(0);
    let min_y = from.iter().map(|p| p.1).min().unwrap_or(0);
    let by = (by.0.max(-min_x), by.1.max(-min_y));
    from.iter().map(|p| (p.0 + by.0, p.1 + by.1)).collect()
}

/// Whether LEDs can go to `to` (each one's new spot) without landing on an LED that doesn't move (`others`), nor
/// two on one spot.
pub fn fits(to: &[(i32, i32)], others: &[(i32, i32)]) -> bool {
    let mut seen = to.to_vec();
    seen.sort_unstable();
    seen.dedup();
    seen.len() == to.len() && !to.iter().any(|p| others.contains(p))
}

/// The spots inside a box dragged on the canvas, corners in cells (any order): a square counts when its center
/// is inside.
pub fn in_box(a: (f32, f32), b: (f32, f32), spot: (i32, i32)) -> bool {
    let (x, y) = (spot.0 as f32, spot.1 as f32);
    (a.0.min(b.0)..=a.0.max(b.0)).contains(&x) && (a.1.min(b.1)..=a.1.max(b.1)).contains(&y)
}

/// A group's frame: the first and last cells its placed LEDs cover (None: none placed).
pub fn frame(spots: &[(i32, i32)]) -> Option<((i32, i32), (i32, i32))> {
    let first = spots.first()?;
    Some(spots.iter().fold((*first, *first), |(lo, hi), p| {
        (
            (lo.0.min(p.0), lo.1.min(p.1)),
            (hi.0.max(p.0), hi.1.max(p.1)),
        )
    }))
}

/// A click on a square: alone, it's the selection; with Ctrl, it joins or leaves it.
pub fn click(selection: &mut Vec<LedId>, led: LedId, ctrl: bool) {
    if !ctrl {
        selection.clear();
        selection.push(led);
    } else if let Some(i) = selection.iter().position(|&l| l == led) {
        selection.remove(i);
    } else {
        selection.push(led);
    }
}

// ---- A layer's colors (DESIGN.md "The LED canvas", points 6, 7 and 14) ----

/// How a layer's state shows on its square.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shows {
    Solid,
    /// A blink (written by hand: the GUI offers none in a layer, point 8): its lit color shows.
    Blinks,
    /// A sequence (written by hand): its first step's color shows.
    Sequence,
}

/// A layer's state on a square: its color and how it shows.
pub fn shown(state: &LedState) -> (Color, Shows) {
    match state {
        LedState::Solid(c) => (*c, Shows::Solid),
        LedState::Blink { color, .. } => (*color, Shows::Blinks),
        LedState::Sequence(s) => (
            s.steps
                .first()
                .map_or(Color::OFF, |step| shown(&step.show).0),
            Shows::Sequence,
        ),
    }
}

/// The color picker (point 7): a row per brightness (full, medium, dim), a column per named color (`off` first);
/// None where a color has no such level (orange and purple dim, off below full).
pub fn picker() -> Vec<Vec<Option<Color>>> {
    Color::BRIGHTNESS
        .iter()
        .map(|&b| {
            Color::NAMED
                .iter()
                .map(|&(name, c)| Color::brightness_levels(name).contains(&b).then(|| c.at(b)))
                .collect()
        })
        .collect()
}

/// The picker of an LED that is only on or off (a DualSense's player LEDs): off, then on (white: any color but black is on).
pub fn picker_on_off() -> Vec<Vec<Option<Color>>> {
    vec![vec![Some(Color::OFF), Some(Color::rgb(255, 255, 255))]]
}

/// A color in words: "red", "medium red", "dim red"; one written by hand that isn't named, as `#RRGGBB`.
pub fn color_name(w: &Words, c: Color) -> String {
    let Some((name, b)) = c.named() else {
        return c.to_string();
    };
    let name = w.get(&format!("leds.color.{name}"), &[]);
    match b.word() {
        Some(level) => w.get(&format!("leds.{level}"), &[("color", &name)]),
        None => name,
    }
}

/// An unnamed LED's label under its square: short enough for its cell (the full address runs into its neighbor's,
/// "onboard:4onboard:5"): an onboard LED its number alone, another board its name and number, a
/// pad's "player 3" or "lightbar".
pub fn short_address(w: &Words, led: LedId) -> String {
    use sidestick_core::led::{Board, LoupedeckLed, SonyLed};
    let (key, n) = match led {
        LedId::Virpil(VirpilLed { board, number }) => (
            match board {
                Board::OnBoard => "leds.short.onboard",
                Board::Slave => "leds.short.slave",
                Board::AddOn => "leds.short.addon",
                Board::Extra => "leds.short.extra",
            },
            number,
        ),
        LedId::Sony(SonyLed::Player(n)) => ("leds.short.player", n),
        LedId::Sony(SonyLed::Lightbar) => ("leds.short.lightbar", 0),
        LedId::Loupedeck(LoupedeckLed::Round(n)) => ("leds.short.round", n),
        LedId::Loupedeck(LoupedeckLed::Key(n)) => ("leds.short.key", n),
        // A brand to come: its address whole until it gets a short form.
        _ => return led.to_string(),
    };
    w.get(key, &[("n", &n.to_string())])
}

/// Where a layer's color is set, in words: "set here", "from Default", "from the device's setup", each with "through group
/// Weapons" when set on its group; None: nothing set, the device shows its own color.
pub fn where_from(w: &Words, paint: Option<&LedPaint>) -> String {
    let Some(p) = paint else {
        return w.get("leds.from_none", &[]);
    };
    let from = match &p.from {
        PaintFrom::Here => w.get("leds.from_here", &[]),
        PaintFrom::Mode(m) => w.get("leds.from_mode", &[("mode", &m.name)]),
        PaintFrom::AllProfiles => w.get("leds.from_all", &[]),
    };
    match &p.group {
        Some(g) => w.get("leds.through_group", &[("from", &from), ("group", g)]),
        None => from,
    }
}

/// The live button's line (point 6): "Shown by Button 5 here", or "while held" for one with no `off` color.
pub fn shown_by(w: &Words, by: &LedUse) -> String {
    let input = crate::describe::input(w, by.control);
    let key = if by.held_only {
        "leds.shown_by_held"
    } else {
        "leds.shown_by"
    };
    w.get(key, &[("input", &input)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every named color, at every brightness, has its words (built from the name while running).
    #[test]
    fn every_named_color_has_its_words() {
        let w = crate::i18n::Words::english();
        for (name, _) in Color::NAMED {
            assert!(
                w.keys().any(|k| k == format!("leds.color.{name}")),
                "{name}"
            );
        }
        for level in ["medium", "dim"] {
            assert!(w.keys().any(|k| k == format!("leds.{level}")), "{level}");
        }
    }

    fn led(s: &str) -> LedId {
        s.parse().unwrap()
    }

    #[test]
    fn a_virpil_device_has_54_addresses_in_8_pages() {
        let all = virpil_addresses();
        assert_eq!(all.len(), 54);
        assert_eq!(all[0], led("addon:1"));
        assert_eq!(all[4], led("onboard:1"));
        assert_eq!(pages(all.len()), 8);
        // The last page: 54 - 49 = 5 addresses, the first 5 colors.
        let last = page(&all, 7);
        assert_eq!(last.len(), 5);
        assert_eq!(last[0], (led("extra:6"), FIND_COLORS[0].1));
    }

    #[test]
    fn find_lights_a_page_and_switches_the_rest_off() {
        let device = DeviceId(uuid::Uuid::from_u128(1));
        let all = virpil_addresses();
        let cover = find_cover(device, &all, 1);
        assert_eq!(cover.leds.len(), 54);
        let at = |s: &str| {
            cover.leds[&DeviceLed {
                device,
                led: led(s),
            }]
                .clone()
        };
        // Page 2 starts at onboard:4 (4 addon, then onboard 1-3 on page 1).
        assert_eq!(at("onboard:4"), LedState::Solid(FIND_COLORS[0].1));
        assert_eq!(at("onboard:10"), LedState::Solid(FIND_COLORS[6].1));
        assert_eq!(at("onboard:11"), LedState::Solid(Color::OFF));
        assert_eq!(at("addon:1"), LedState::Solid(Color::OFF));
        // A click's blink sits over it.
        let blink = with_blink(
            cover,
            DeviceLed {
                device,
                led: led("addon:1"),
            },
        );
        assert!(matches!(
            blink.leds[&DeviceLed {
                device,
                led: led("addon:1")
            }],
            LedState::Blink { .. }
        ));
    }

    #[test]
    fn snapping_rounds_and_stays_on_the_grid() {
        assert_eq!(snap(2.4, 0.6), (2, 1));
        assert_eq!(snap(-0.8, 3.5), (0, 4));
    }

    #[test]
    fn a_move_together_stops_at_the_edge_and_refuses_a_taken_spot() {
        let from = [(1, 1), (3, 2)];
        assert_eq!(shifted(&from, (-4, 1)), vec![(0, 2), (2, 3)]);
        // Moving onto each other's spots within the selection is fine; onto another LED isn't.
        let to = shifted(&from, (2, 1));
        assert!(fits(&to, &[(0, 0)]));
        assert!(!fits(&to, &[(5, 3)]));
        assert!(!fits(&[(1, 1), (1, 1)], &[]));
    }

    #[test]
    fn a_box_selects_the_centers_inside() {
        assert!(in_box((2.6, 3.2), (0.5, 0.5), (1, 2)));
        assert!(!in_box((2.6, 3.2), (0.5, 0.5), (3, 2)));
    }

    #[test]
    fn a_frame_spans_its_leds() {
        assert_eq!(frame(&[(2, 1), (0, 3), (1, 1)]), Some(((0, 1), (2, 3))));
        assert_eq!(frame(&[]), None);
    }

    #[test]
    fn ctrl_click_adds_and_removes() {
        let mut sel = vec![led("onboard:1")];
        click(&mut sel, led("onboard:2"), true);
        assert_eq!(sel.len(), 2);
        click(&mut sel, led("onboard:1"), true);
        assert_eq!(sel, vec![led("onboard:2")]);
        click(&mut sel, led("onboard:5"), false);
        assert_eq!(sel, vec![led("onboard:5")]);
    }

    #[test]
    fn the_picker_has_10_colors_at_their_levels() {
        let rows = picker();
        assert_eq!(rows.len(), 3);
        assert!(rows.iter().all(|r| r.len() == 10));
        let count: usize = rows.iter().map(|r| r.iter().flatten().count()).sum();
        // off 1, orange and purple 2, the 7 others 3.
        assert_eq!(count, 1 + 2 * 2 + 7 * 3);
        assert_eq!(rows[0][0], Some(Color::OFF));
        assert_eq!(rows[2][0], None, "no dim off");
        assert_eq!(rows[2][1], Some(Color::rgb(85, 0, 0)), "dim red");
    }

    /// An unnamed LED's label fits its cell: an onboard LED its number alone.
    #[test]
    fn an_unnamed_led_shows_a_short_address() {
        use sidestick_core::led::SonyLed;
        let w = Words::english();
        let short = |s: &str| short_address(&w, LedId::Virpil(s.parse().unwrap()));
        assert_eq!(short("onboard:4"), "4");
        assert_eq!(short("slave:9"), "slave 9");
        assert_eq!(short("addon:1"), "add-on 1");
        assert_eq!(short("extra:3"), "extra 3");
        assert_eq!(
            short_address(&w, LedId::Sony(SonyLed::Player(3))),
            "player 3"
        );
        assert_eq!(
            short_address(&w, LedId::Sony(SonyLed::Lightbar)),
            "lightbar"
        );
    }

    #[test]
    fn colors_and_where_they_come_from_in_words() {
        use crate::model::ModeRef;
        let w = Words::english();
        assert_eq!(color_name(&w, Color::rgb(255, 0, 0)), "red");
        assert_eq!(color_name(&w, Color::rgb(0, 85, 0)), "dim green");
        assert_eq!(color_name(&w, Color::rgb(1, 2, 3)), "#010203");
        let paint = |from, group: Option<&str>| LedPaint {
            show: LedState::Solid(Color::OFF),
            from,
            group: group.map(str::to_string),
        };
        assert_eq!(where_from(&w, None), "not set: the device's built-in color");
        assert_eq!(
            where_from(&w, Some(&paint(PaintFrom::Here, None))),
            "set here"
        );
        let default = ModeRef {
            id: sidestick_core::profile::ModeId::DEFAULT,
            key: sidestick_core::profile::ItemId::DEFAULT_MODE,
            name: "Default".into(),
            color: Color::OFF,
        };
        assert_eq!(
            where_from(&w, Some(&paint(PaintFrom::Mode(default), Some("Weapons")))),
            "from Default, through group Weapons"
        );
        assert_eq!(
            where_from(&w, Some(&paint(PaintFrom::AllProfiles, None))),
            "from the device's setup"
        );
        let by = LedUse {
            control: sidestick_core::input::Control::Button(5),
            held_only: true,
        };
        assert_eq!(shown_by(&w, &by), "Shown by Button 5 while held");
    }

    #[test]
    fn a_blink_or_a_sequence_shows_its_first_color() {
        let red = Color::rgb(255, 0, 0);
        let blink = LedState::Blink {
            color: red,
            period: Period::Own(Duration::from_millis(500)),
            between: None,
        };
        assert_eq!(shown(&blink), (red, Shows::Blinks));
        let seq = LedState::Sequence(std::sync::Arc::new(sidestick_core::led::LedSequence {
            name: "gear".into(),
            steps: vec![sidestick_core::led::LedStep {
                show: blink,
                length: Some(Duration::from_secs(4)),
            }],
        }));
        assert_eq!(shown(&seq), (red, Shows::Sequence));
    }
}
