//! A zone's range bar (DESIGN.md "The stack editor", point 8; sketch `docs/gui/zone-editor.html`): the axis's
//! whole travel as a thin pill, the zone a slightly thicker bar over it with square ends, a thin solid handle at
//! each end sticking out below, its value under it. Drag a handle to resize, the bar to move it (same size);
//! double-click a value to type it; a clicked handle takes the arrow keys (1 % a press). Whole %. **A change
//! applies on release** (live, a zone crossing the axis would press its button in the game): the bar returns the
//! new range once, when the drag ends, and shows it until the view catches up.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Sense, Stroke, Vec2};
use sidestick_core::stack_edit::StackAt;

use crate::look::TextSize;
use crate::theme::{DARK, ZONE};

/// A zone: its axis's stack and the zone action's place in it.
pub type ZoneKey = (StackAt, usize);

/// How long a range sent stays on screen while the view catches up (a refused one then snaps back).
const PENDING_FOR: Duration = Duration::from_millis(1500);
/// How far outside the range (points) a press still grabs a handle.
const HANDLE_REACH: f32 = 8.0;

/// A bar: its zone, and whether it's the panel's bigger one (the inline bar and the panel's keep apart, else they make
/// each other jump).
type BarKey = (ZoneKey, bool);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Low,
    High,
}

#[derive(Debug, Clone, Copy)]
enum Grab {
    End(End),
    /// The bar, grabbed at this value, the range then.
    Bar(f64, f64, f64),
}

/// What the bars keep between frames.
#[derive(Debug, Default)]
pub struct Bars {
    /// The range being dragged, and which part.
    drag: Option<(BarKey, Grab, f64, f64)>,
    /// Ranges sent, shown until the view has them.
    pending: HashMap<BarKey, (f64, f64, Instant)>,
    /// What the arrow keys move: a handle, or the whole range (None).
    focus: Option<(BarKey, Option<End>)>,
    /// The handle under the pointer (drawn thicker: what a press would grab).
    hover: Option<(BarKey, End)>,
    /// A value being typed.
    typing: Option<(BarKey, End, String)>,
    /// While Off, whether each zone's axis was in it (the lit zone's hysteresis, as the engine keeps it).
    was_in: HashMap<ZoneKey, bool>,
}

/// The live view on a bar (DESIGN.md "GUI", point 8): where the axis is (as shown) and whether
/// the zone's button is on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Live {
    pub at: f64,
    pub on: bool,
}

impl Bars {
    /// While Off: whether the zone is on now, `test` given whether it was (kept for the next frame).
    pub fn held(&mut self, key: ZoneKey, test: impl FnOnce(bool) -> bool) -> bool {
        let was = self.was_in.entry(key).or_insert(false);
        *was = test(*was);
        *was
    }

    /// Nothing active any more (a panel closed: its bar's handle shouldn't keep the arrow keys).
    pub fn release(&mut self) {
        self.focus = None;
        self.drag = None;
        self.typing = None;
    }
}

/// One bar. `others`: the axis's other zones, drawn faint behind (the panel's bigger bar). Returns the new
/// range when the user lets go, a value typed or a nudge.
#[allow(clippy::too_many_arguments)]
pub fn bar(
    ui: &mut egui::Ui,
    bars: &mut Bars,
    key: ZoneKey,
    (low, high): (f64, f64),
    one_sided: bool,
    big: bool,
    others: &[(f64, f64, String)],
    editable: bool,
    live: Option<Live>,
) -> Option<(f64, f64)> {
    let key: BarKey = (key, big);
    let (min, max) = if one_sided {
        (0.0, 100.0)
    } else {
        (-100.0, 100.0)
    };
    // The range shown: being dragged, else sent and not back yet, else the view's.
    if let Some((_, _, at)) = bars.pending.get(&key)
        && (at.elapsed() > PENDING_FOR)
    {
        bars.pending.remove(&key);
    }
    if let Some(&(l, h, _)) = bars.pending.get(&key)
        && l == low
        && h == high
    {
        bars.pending.remove(&key);
    }
    let (mut lo, mut hi) = match (bars.drag, bars.pending.get(&key)) {
        (Some((k, _, l, h)), _) if k == key => (l, h),
        (_, Some(&(l, h, _))) => (l, h),
        _ => (low, high),
    };
    let travel_h = if big { 8.0 } else { 6.0 };
    let top_pad = if big && !others.is_empty() { 18.0 } else { 6.0 };
    let width = ui.available_width() - 8.0;
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(width + 8.0, top_pad + travel_h + 26.0),
        Sense::hover(),
    );
    let travel = Rect::from_min_size(
        Pos2::new(rect.left() + 4.0, rect.top() + top_pad),
        Vec2::new(width, travel_h),
    );
    let x_of = |v: f64| travel.left() + ((v - min) / (max - min)) as f32 * travel.width();
    let value_at = |x: f32| {
        let t = ((x - travel.left()) / travel.width()).clamp(0.0, 1.0);
        (min + f64::from(t) * (max - min)).round()
    };
    let id = egui::Id::unique(("zone-bar", key.0.0, key.0.1, key.1));
    let mut sent = None;

    // Interactions first, so this frame draws their result.
    if editable {
        // One area for the whole bar; where the press lands decides. A handle is caught
        // from the outside of the range (up to HANDLE_REACH beyond it, only a point inside), so the whole inside
        // of even a small zone moves it; elsewhere, nothing.
        let area = Rect::from_min_max(
            Pos2::new(travel.left() - HANDLE_REACH, travel.top() - 4.0),
            Pos2::new(travel.right() + HANDLE_REACH, travel.bottom() + 9.0),
        );
        let resp = ui.interact(area, id.with("bar"), Sense::click_and_drag());
        let part = |x: f32| {
            let (xl, xh) = (x_of(lo), x_of(hi));
            if x > xl + 1.0 && x < xh - 1.0 {
                Some(Grab::Bar(value_at(x), lo, hi))
            } else if x <= xl + 1.0 && x >= xl - HANDLE_REACH {
                Some(Grab::End(End::Low))
            } else if x >= xh - 1.0 && x <= xh + HANDLE_REACH {
                Some(Grab::End(End::High))
            } else {
                None
            }
        };
        let under = resp
            .hover_pos()
            .filter(|_| bars.drag.is_none())
            .and_then(|p| part(p.x));
        match under {
            Some(Grab::End(end)) => {
                ui.ctx().set_cursor_icon(CursorIcon::ResizeHorizontal);
                bars.hover = Some((key, end));
            }
            Some(Grab::Bar(..)) => ui.ctx().set_cursor_icon(CursorIcon::Grab),
            None => {}
        }
        if !matches!(under, Some(Grab::End(_))) && bars.hover.is_some_and(|(k, _)| k == key) {
            bars.hover = None;
        }
        // Where the button went down, not where the drag started (a few points later): that's what was grabbed.
        let origin = ui.input(|i| i.pointer.press_origin()).map(|p| p.x);
        // A press makes a handle or the range active (the arrow keys move it), a press anywhere else lets it go.
        if ui.input(|i| i.pointer.any_pressed()) {
            let here = resp
                .contains_pointer()
                .then_some(origin)
                .flatten()
                .and_then(part);
            match here {
                Some(grab) => {
                    bars.focus = Some((
                        key,
                        match grab {
                            Grab::End(end) => Some(end),
                            Grab::Bar(..) => None,
                        },
                    ));
                }
                None if bars.focus.is_some_and(|(k, _)| k == key) => bars.focus = None,
                None => {}
            }
        }
        if resp.drag_started()
            && let Some(grab) = origin.and_then(part)
        {
            bars.drag = Some((key, grab, lo, hi));
        }
        // The drag under way: follow the pointer; on release, send.
        if let Some((k, grab, _, _)) = bars.drag
            && k == key
        {
            let pointer = ui.input(|i| i.pointer.interact_pos());
            if let Some(p) = pointer {
                let v = value_at(p.x);
                match grab {
                    Grab::End(End::Low) => lo = v.min(hi - 1.0),
                    Grab::End(End::High) => hi = v.max(lo + 1.0),
                    Grab::Bar(at, l0, h0) => {
                        let d = (v - at).clamp(min - l0, max - h0);
                        lo = l0 + d;
                        hi = h0 + d;
                    }
                }
                bars.drag = Some((key, grab, lo, hi));
            }
            if ui.input(|i| i.pointer.any_released()) {
                bars.drag = None;
                if (lo, hi) != (low, high) {
                    sent = Some((lo, hi));
                }
            }
        }
        // Arrow keys nudge what was clicked last: a handle, or the whole range.
        if let Some((k, end)) = bars.focus
            && k == key
            && bars.typing.is_none()
            && bars.drag.is_none()
        {
            let step = ui.input_mut(|i| {
                if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowLeft) {
                    -1.0
                } else if i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowRight) {
                    1.0
                } else {
                    0.0
                }
            });
            if step != 0.0 {
                match end {
                    Some(End::Low) => lo = (lo + step).clamp(min, hi - 1.0),
                    Some(End::High) => hi = (hi + step).clamp(lo + 1.0, max),
                    None => {
                        let d = step.clamp(min - lo, max - hi);
                        lo += d;
                        hi += d;
                    }
                }
                if (lo, hi) != (low, high) {
                    sent = Some((lo, hi));
                }
            }
        }
    }

    // The look: the travel a thin pill, the other zones faint, the zone over it, the handles, the values.
    let p = ui.painter();
    p.rect_filled(travel, travel_h / 2.0, DARK.line);
    for (l, h, name) in others {
        let r = Rect::from_min_max(
            Pos2::new(x_of(*l), travel.top()),
            Pos2::new(x_of(*h), travel.bottom()),
        );
        p.rect_filled(
            r,
            travel_h / 2.0,
            Color32::from_rgba_unmultiplied(180, 178, 169, 76),
        );
        p.text(
            Pos2::new(r.left(), travel.top() - 4.0),
            egui::Align2::LEFT_BOTTOM,
            name,
            crate::theme::font(TextSize::Small),
            DARK.faint,
        );
    }
    let color = if editable { ZONE } else { DARK.faint };
    let thick = if big { 3.0 } else { 2.0 };
    let zone = Rect::from_min_max(
        Pos2::new(x_of(lo), travel.top() - thick),
        Pos2::new(x_of(hi), travel.bottom() + thick),
    );
    // Lit while its button is on: the full color, a soft glow around it.
    let lit = live.is_some_and(|l| l.on);
    if lit {
        p.rect_filled(zone.expand(2.0), 2.0, color.gamma_multiply(0.25));
    }
    p.rect_filled(zone, 0.0, color.gamma_multiply(if lit { 1.0 } else { 0.7 }));
    let hovered = bars
        .hover
        .filter(|(k, _)| *k == key)
        .map(|(_, e)| e)
        .or(bars.drag.and_then(|(k, g, _, _)| match g {
            Grab::End(e) if k == key => Some(e),
            _ => None,
        }));
    for (end, v) in [(End::Low, lo), (End::High, hi)] {
        let x = x_of(v);
        let below = if big { 9.0 } else { 7.0 };
        let width = if hovered == Some(end) { 4.0 } else { 2.0 };
        p.line_segment(
            [
                Pos2::new(x, travel.top() - thick),
                Pos2::new(x, travel.bottom() + below),
            ],
            Stroke::new(width, color),
        );
    }
    // The axis now: a dot on the travel, over everything (point 8).
    if let Some(l) = live {
        let r = if big { 4.5 } else { 3.5 };
        let center = Pos2::new(x_of(l.at.clamp(min, max)), travel.center().y);
        p.circle_filled(center, r + 1.0, DARK.bg);
        p.circle_filled(center, r, DARK.text);
    }
    // What the arrow keys move: a dot under that handle, or under the middle of the range.
    let focus = bars.focus.filter(|(k, _)| *k == key).map(|(_, e)| e);
    if let Some(end) = focus {
        let x = match end {
            Some(End::Low) => x_of(lo),
            Some(End::High) => x_of(hi),
            None => (x_of(lo) + x_of(hi)) / 2.0,
        };
        p.circle_filled(
            Pos2::new(x, travel.bottom() + if big { 9.0 } else { 7.0 }),
            2.0,
            color,
        );
    }

    // The values under their handles, kept inside the bar and pushed apart when they'd overlap.
    let font = crate::theme::font(TextSize::Small);
    let texts = [format_value(lo, false), format_value(hi, true)];
    let widths: Vec<f32> = texts
        .iter()
        .map(|t| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(t.clone(), font.clone(), DARK.muted)
                    .size()
                    .x
            })
        })
        .collect();
    let half = [widths[0] / 2.0, widths[1] / 2.0];
    let mut xs = [
        x_of(lo).max(travel.left() + half[0]),
        x_of(hi).min(travel.right() - half[1]),
    ];
    let gap = half[0] + half[1] + 6.0 - (xs[1] - xs[0]);
    if gap > 0.0 {
        xs[0] -= gap / 2.0;
        xs[1] += gap / 2.0;
        if xs[0] < travel.left() + half[0] {
            xs[1] += travel.left() + half[0] - xs[0];
            xs[0] = travel.left() + half[0];
        }
        if xs[1] > travel.right() - half[1] {
            xs[0] -= xs[1] - (travel.right() - half[1]);
            xs[1] = travel.right() - half[1];
        }
    }
    let y = travel.bottom() + if big { 12.0 } else { 9.0 };
    for (i, end) in [End::Low, End::High].into_iter().enumerate() {
        let r = Rect::from_center_size(Pos2::new(xs[i], y + 7.0), Vec2::new(widths[i] + 6.0, 15.0));
        let typing_here = matches!(&bars.typing, Some((k, e, _)) if *k == key && *e == end);
        if typing_here {
            let mut done = None;
            if let Some((_, _, text)) = &mut bars.typing {
                let edit = egui::TextEdit::singleline(text)
                    .desired_width(36.0)
                    .font(font.clone());
                let r = Rect::from_center_size(r.center(), Vec2::new(44.0, 18.0));
                let resp = ui.put(r, edit);
                resp.request_focus();
                if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                    done = Some(None);
                } else if resp.lost_focus() {
                    done = Some(text.trim().trim_end_matches('%').trim().parse::<f64>().ok());
                }
            }
            if let Some(typed) = done {
                bars.typing = None;
                if let Some(v) = typed {
                    let v = v.round().clamp(min, max);
                    match end {
                        End::Low if v < hi => lo = v,
                        End::High if v > lo => hi = v,
                        _ => {}
                    }
                    if (lo, hi) != (low, high) {
                        sent = Some((lo, hi));
                    }
                }
            }
            continue;
        }
        ui.painter().text(
            Pos2::new(xs[i], y),
            egui::Align2::CENTER_TOP,
            &texts[i],
            font.clone(),
            DARK.muted,
        );
        if editable {
            let resp = ui.interact(r, id.with(("value", i)), Sense::click());
            if resp.double_clicked() {
                let v = if end == End::Low { lo } else { hi };
                bars.typing = Some((key, end, format!("{v}")));
            }
        }
    }
    if let Some(range) = sent {
        bars.pending.insert(key, (range.0, range.1, Instant::now()));
    }
    sent
}

/// "90", "100 %": the % once, after the high value.
fn format_value(v: f64, last: bool) -> String {
    if last {
        format!("{v} %")
    } else {
        format!("{v}")
    }
}

#[cfg(test)]
mod tests {
    use super::format_value;

    #[test]
    fn values_read_as_the_sketch() {
        assert_eq!(format_value(90.0, false), "90");
        assert_eq!(format_value(100.0, true), "100 %");
        assert_eq!(format_value(-40.0, false), "-40");
    }
}
