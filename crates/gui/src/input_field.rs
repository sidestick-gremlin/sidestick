//! A device's input in a dialog: the one it has, a record button and a delete one, never a list. Recording, it's blue,
//! and Ctrl + press (or move, or turn) on the device fills it. Shared by the merge's dialog and the one of an axis moved
//! by steps.

use eframe::egui::{self, Align, CornerRadius, Layout, RichText, Sense, Stroke, vec2};
use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::theme::{self, DARK, Hint, Icon, OUTLINE, RADIUS};

/// Every field's height in these dialogs, the name's too: room around the text.
const HEIGHT: f32 = 28.0;
/// From the field's side to its text.
const SIDE: f32 = 10.0;

/// The dialog's name, as high as the fields under it.
pub fn name(ui: &mut egui::Ui, text: &mut String, width: f32) -> egui::Response {
    let font = theme::font(crate::look::TextSize::Body);
    let line = ui.fonts_mut(|f| f.row_height(&font));
    let above = ((HEIGHT - line) / 2.0).round() as i8;
    let margin = egui::Margin::symmetric(SIDE as i8, above);
    theme::name_field_in(ui, text, width, false, margin)
}

/// What was clicked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    /// Record, or stop recording.
    Record,
    Clear,
}

/// The field, `width` wide with its two buttons. `input`: what it has, in words; `empty`: what it says without.
pub fn show(
    ui: &mut egui::Ui,
    w: &Words,
    width: f32,
    input: Option<&str>,
    empty: &str,
    recording: bool,
) -> Option<Asked> {
    show_list(ui, w, width, input, empty, recording, false).0
}

/// [`show`], its field opening a list when `list`: a "▾" at its end, a click anywhere on it. With the field, for the list's popup.
pub fn show_list(
    ui: &mut egui::Ui,
    w: &Words,
    width: f32,
    input: Option<&str>,
    empty: &str,
    recording: bool,
    list: bool,
) -> (Option<Asked>, egui::Response) {
    const ICON: f32 = 20.0;
    const GAP: f32 = 6.0;
    let mut asked = None;
    let mut field = None;
    ui.allocate_ui_with_layout(
        vec2(width, HEIGHT),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            let size = vec2(width - 2.0 * (ICON + GAP), HEIGHT);
            let sense = if list { Sense::click() } else { Sense::hover() };
            let (rect, mut r) = ui.allocate_exact_size(size, sense);
            if list {
                r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            }
            let edge = if recording {
                Stroke::new(OUTLINE * 0.75, theme::HINT)
            } else {
                Stroke::new(OUTLINE * 0.5, DARK.line)
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(RADIUS),
                egui::Color32::TRANSPARENT,
                edge,
                egui::StrokeKind::Inside,
            );
            let text = match input {
                Some(input) => RichText::new(input).color(DARK.text),
                None => RichText::new(empty).color(DARK.faint),
            };
            // Apart from the row, whose buttons stay in their column whatever the text.
            let inside = egui::UiBuilder::new()
                .max_rect(rect.shrink2(vec2(SIDE, 0.0)))
                .layout(Layout::left_to_right(Align::Center));
            let mut inside = ui.new_child(inside);
            if list {
                inside.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(
                        egui::Label::new(RichText::new("▾").color(DARK.muted)).selectable(false),
                    );
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.add(egui::Label::new(text).selectable(false).truncate());
                    });
                });
            } else {
                inside.add(egui::Label::new(text).truncate());
            }
            field = Some(r);
            let record = theme::icon(ui, Icon::Record);
            if recording {
                ui.painter().rect_stroke(
                    record.rect,
                    CornerRadius::same(3),
                    Stroke::new(OUTLINE * 0.5, theme::HINT),
                    egui::StrokeKind::Inside,
                );
            }
            let hint = if recording {
                "input_field.stop"
            } else {
                "input_field.record"
            };
            if record.hint(w.get(hint, &[])).clicked() {
                asked = Some(Asked::Record);
            }
            // Its place kept while there's nothing to clear.
            if input.is_some()
                && theme::bin(ui)
                    .hint(w.get("input_field.clear", &[]))
                    .clicked()
            {
                asked = Some(Asked::Clear);
            }
        },
    );
    (asked, field.expect("the field was drawn"))
}

/// The line under the fields: why the last input was refused, in orange, else `says`, what's between ** in the recording
/// field's blue.
pub fn says(ui: &mut egui::Ui, says: &str, refused: Option<String>) {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let font = theme::font(crate::look::TextSize::Body);
    let orange = refused.is_some();
    let text = refused.unwrap_or_else(|| says.to_string());
    for (n, part) in text.split("**").enumerate() {
        let color = match (orange, n % 2 == 1) {
            (true, _) => theme::level(Level::Orange),
            (false, true) => theme::HINT,
            (false, false) => DARK.muted,
        };
        job.append(part, 0.0, egui::TextFormat::simple(font.clone(), color));
    }
    ui.label(job);
}
