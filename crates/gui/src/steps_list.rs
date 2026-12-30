//! A steps list (DESIGN.md "The stack editor", point 9; the macro editor's sketch `docs/gui/macro-editor.html`): the
//! LED action's lines. In the macro editor's look: plain rows between two thin lines, lit under the pointer,
//! 🗑 on hover; a row drags by any empty part of it, a right click offers Move up, Move down and Delete. The rows'
//! content is the caller's; the moves are [`crate::led_steps::move_step`].

use eframe::egui::{self, Color32, CornerRadius, RichText, Sense, Stroke};

use crate::i18n::Words;
use crate::theme::{DARK, Hint, OUTLINE, ZONE};

/// A row's height, the macro editor's.
const ROW: f32 = 28.0;

/// What the user did to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListEdit {
    Move {
        from: usize,
        to: usize,
    },
    Delete(usize),
    /// A double click on the row (the cycle editor opens its picker; the LED action's list does nothing with it).
    Open(usize),
}

/// A row dragged: its list and its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Dragged {
    list: egui::Id,
    from: usize,
}

/// `n` rows, each its icon (`icon(i)`) then `row(ui, i)` on the same line; `under(ui, i)` below it (an open panel).
/// Not `enabled`: drawn, nothing moves. `empty`: the words key shown when there are none. `deletable(i)`: false grays
/// its 🗑 and its Delete, saying `keep` (the key of why it stays).
#[allow(clippy::too_many_arguments)]
pub fn rows(
    ui: &mut egui::Ui,
    w: &Words,
    list: egui::Id,
    n: usize,
    (empty, keep): (&str, &str),
    enabled: bool,
    icon: impl Fn(usize) -> RichText,
    deletable: impl Fn(usize) -> bool,
    mut row: impl FnMut(&mut egui::Ui, usize),
    mut under: impl FnMut(&mut egui::Ui, usize),
) -> Option<ListEdit> {
    let mut edit = None;
    let width = ui.available_width();
    line(ui, width);
    for i in 0..n {
        // Its background takes the drag before the row's own buttons are laid on it (last frame's place), so a chip
        // or a value still takes its own clicks.
        let id = list.with(("step", i));
        let last: Option<egui::Rect> = ui.data(|d| d.get_temp(id));
        let sense = if enabled {
            Sense::click_and_drag()
        } else {
            Sense::hover()
        };
        let bg = last.map(|r| ui.interact(r, id, sense));
        // Lit while the pointer is anywhere on it, its chips included (the macro editor's rule).
        let hovered = enabled
            && (last.is_some_and(|r| ui.rect_contains_pointer(r))
                || bg.as_ref().is_some_and(|b| b.dragged()));
        if let (true, Some(r)) = (hovered, last) {
            ui.painter()
                .rect_filled(r, CornerRadius::same(4), Color32::from_white_alpha(14));
        }
        let can_delete = deletable(i);
        let row_ui = ui.horizontal(|ui| {
            ui.set_width(ui.available_width());
            ui.set_min_height(ROW);
            ui.add_space(6.0);
            ui.label(icon(i));
            row(ui, i);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let bin = egui::Button::new(RichText::new("🗑").color(DARK.muted))
                    .frame_when_inactive(false);
                let r = ui
                    .add_enabled_ui(can_delete, |ui| ui.add_visible(hovered, bin))
                    .inner;
                if r.hint(w.get("steps.delete_hint", &[]))
                    .disabled_hint(w.get(keep, &[]))
                    .clicked()
                {
                    edit = Some(ListEdit::Delete(i));
                }
            });
        });
        let rect = row_ui.response.rect;
        ui.data_mut(|d| d.insert_temp(id, rect));
        if let (true, Some(bg)) = (enabled, &bg) {
            let bg = bg.clone().hint(w.get("steps.handle_hint", &[]));
            bg.dnd_set_drag_payload(Dragged { list, from: i });
            if bg.double_clicked() {
                edit = Some(ListEdit::Open(i));
            }
            if bg.dragged() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
            } else if bg.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
            }
            bg.context_menu(|ui| {
                if ui
                    .add_enabled(i > 0, egui::Button::new(w.get("steps.up", &[])))
                    .clicked()
                {
                    edit = Some(ListEdit::Move { from: i, to: i - 1 });
                }
                if ui
                    .add_enabled(i + 1 < n, egui::Button::new(w.get("steps.down", &[])))
                    .clicked()
                {
                    edit = Some(ListEdit::Move { from: i, to: i + 1 });
                }
                if ui
                    .add_enabled(can_delete, egui::Button::new(w.get("steps.delete", &[])))
                    .clicked()
                {
                    edit = Some(ListEdit::Delete(i));
                }
            });
        }
        // A row dragged over this one: a line where it would land, the move on release.
        let r = bg.unwrap_or(row_ui.response);
        let fits = |d: &Dragged| d.list == list && d.from != i;
        if let Some(d) = r.dnd_hover_payload::<Dragged>().filter(|d| fits(d)) {
            let y = if d.from > i {
                r.rect.top() - 1.0
            } else {
                r.rect.bottom() + 1.0
            };
            ui.painter()
                .hline(r.rect.x_range(), y, Stroke::new(2.0, ZONE));
        }
        if let Some(d) = r.dnd_release_payload::<Dragged>().filter(|d| fits(d)) {
            edit = Some(ListEdit::Move {
                from: d.from,
                to: i,
            });
        }
        under(ui, i);
    }
    if n == 0 {
        ui.horizontal(|ui| {
            ui.set_min_height(ROW);
            ui.add_space(6.0);
            let words = RichText::new(w.get(empty, &[])).color(DARK.faint);
            // Wrapped: a longer language would widen the whole window.
            ui.add(egui::Label::new(words).wrap());
        });
    }
    line(ui, width);
    edit
}

/// The list's thin line, above and below (the macro editor's).
fn line(ui: &mut egui::Ui, width: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(OUTLINE * 0.5, DARK.line),
    );
}
