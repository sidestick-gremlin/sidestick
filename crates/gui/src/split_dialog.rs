//! The Split creator (sketch `docs/gui/merges-and-splits.html` view 4; DESIGN.md "Merged and split axes"): the
//! axis's travel with four handles, the two parts, Cancel / Split. Its rules are in [`crate::split_form`].

use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};

use crate::i18n::Words;
use crate::model::Command;
use crate::split_form::SplitForm;
use crate::theme::{DARK, Hint, OUTLINE, RADIUS, YELLOW, ZONE};

/// The high part's color (the sketch's orange), the low part the editors' blue.
const HIGH: Color32 = Color32::from_rgb(0xe8, 0xa3, 0x3d);

/// Shows the creator; false once it closes.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    place: &str,
    driven: &[sidestick_core::output::VJoyAxis],
    form: &mut SplitForm,
    out: &mut Vec<Command>,
) -> bool {
    let kind = crate::dialog::Kind::Form;
    crate::dialog::show(ctx, "split-dialog", DARK.muted, 600.0, kind, |ui| {
        crate::dialog::title(ui, w.get("split.title", &[("place", place)]));
        ui.label(RichText::new(w.get("split.context", &[])).color(DARK.muted));
        ui.add_space(30.0);
        travel(ui, w, form);
        ui.add_space(30.0);
        ui.label(RichText::new(w.get("split.hint", &[])).color(DARK.faint));
        ui.add_space(8.0);
        let taken = form.taken(driven);
        ui.columns(2, |cols| {
            part(&mut cols[0], w, &taken, form, 0, ZONE);
            part(&mut cols[1], w, &taken, form, 2, HIGH);
        });
        ui.add_space(6.0);
        ui.label(RichText::new(w.get("split.outputs", &[])).color(DARK.faint));
        if let Some(loses) = form.loses(w) {
            ui.label(RichText::new(loses).color(DARK.faint));
        }
        ui.add_space(6.0);
        ui.separator();
        let (split, cancel) = crate::dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            ui.button(w.get("split.split", &[])).clicked()
        });
        if split {
            let (at, edit) = form.edit();
            out.push(Command::StackEdit { at, edit });
        }
        !split && !cancel
    })
}

/// One part's card: its range as the axis reads, where it rests.
fn part(
    ui: &mut egui::Ui,
    w: &Words,
    driven: &[sidestick_core::output::VJoyAxis],
    form: &mut SplitForm,
    first: usize,
    color: Color32,
) {
    let (a, b) = (form.shown(first), form.shown(first + 1));
    let (lo, hi) = (a.min(b), a.max(b));
    let name = if first == 0 {
        "split.low"
    } else {
        "split.high"
    };
    let rest = if first == 0 { b } else { a };
    egui::Frame::new()
        .stroke(Stroke::new(OUTLINE, color))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(egui::Margin::symmetric(10, 6))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            // Its range, then its output on the same line, picked on a click like an output line in the stack.
            let n = first / 2;
            ui.horizontal_wrapped(|ui| {
                ui.label(
                    RichText::new(w.get(
                        name,
                        &[("from", &w.number(lo, 0)), ("to", &w.number(hi, 0))],
                    ))
                    .strong(),
                );
                let target = crate::model::Target::VJoyAxis(form.to[n]);
                let text = RichText::new(format!("→ {}", crate::describe::target(w, &target)));
                let r = crate::theme::picker(ui, text).hint(w.get("split.output_hint", &[]));
                if let Some(to) = crate::device::axis_output_menu(w, &r, form.to[n], driven) {
                    form.to[n] = to;
                }
            });
            ui.label(
                RichText::new(w.get("split.rests", &[("at", &w.number(rest, 0))]))
                    .color(DARK.muted),
            );
        });
}

/// The travel bar: the two parts filled, the split handles yellow, the outer ones white, the values under them
/// (as the axis reads), "rest" over the split point.
fn travel(ui: &mut egui::Ui, w: &Words, form: &mut SplitForm) {
    let width = ui.available_width() - 12.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width + 12.0, 8.0), Sense::hover());
    let bar = rect.shrink2(Vec2::new(6.0, 0.0));
    let x = |p: f64| bar.left() + bar.width() * (p as f32 / 100.0);
    let painter = ui.painter().clone();
    painter.rect_filled(bar, 4.0, DARK.line);
    let e = form.ends;
    for (from, to, color) in [(e[0], e[1], ZONE), (e[2], e[3], HIGH)] {
        let part = Rect::from_min_max(
            Pos2::new(x(from), bar.top() - 3.0),
            Pos2::new(x(to), bar.bottom() + 3.0),
        );
        painter.rect_filled(part, 0.0, color.gamma_multiply(0.7));
    }
    let font = crate::theme::font(crate::look::TextSize::Small);
    let rest = w.get("split.rest", &[]);
    painter.text(
        Pos2::new(x(e[1]) - 3.0, bar.top() - 8.0),
        egui::Align2::RIGHT_BOTTOM,
        &rest,
        font.clone(),
        ZONE,
    );
    painter.text(
        Pos2::new(x(e[2]) + 3.0, bar.top() - 8.0),
        egui::Align2::LEFT_BOTTOM,
        &rest,
        font.clone(),
        HIGH,
    );
    for n in 0..4 {
        let hx = x(form.ends[n]);
        let handle = Rect::from_min_max(
            Pos2::new(hx - 1.5, bar.top() - 4.0),
            Pos2::new(hx + 1.5, bar.bottom() + 10.0),
        );
        let grab = handle.expand2(Vec2::new(6.0, 4.0));
        let r = ui
            .interact(grab, ui.scope_id().with(("split-handle", n)), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
        if r.dragged()
            && let Some(p) = r.interact_pointer_pos()
        {
            form.drag(n, f64::from((p.x - bar.left()) / bar.width() * 100.0));
        }
        let color = if n == 1 || n == 2 { YELLOW } else { DARK.text };
        painter.rect_filled(handle, 2.0, color);
        // The values under the handles; the split ones pushed apart so they don't overlap.
        let (anchor, dx) = match n {
            1 => (egui::Align2::RIGHT_TOP, -3.0),
            2 => (egui::Align2::LEFT_TOP, 3.0),
            _ => (egui::Align2::CENTER_TOP, 0.0),
        };
        painter.text(
            Pos2::new(hx + dx, bar.bottom() + 12.0),
            anchor,
            format!("{} %", w.number(form.shown(n), 0)),
            font.clone(),
            DARK.muted,
        );
    }
}
