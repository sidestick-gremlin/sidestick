//! One kind of dialog for every question and form: centered, the app's card with
//! a colored outline, over a shade; built on egui's own modal, so a dialog over an editor blocks it and takes its keys
//! first. And one row of buttons: the main one first, Cancel always last on the right.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, Stroke};

use crate::look::TextSize;
use crate::theme::SizedText;
use crate::theme::{DARK, Hint, OUTLINE, RADIUS};

/// Whether a dialog can be dragged: one switch for every dialog, off.
const MOVABLE: bool = false;

/// What a click beside a dialog does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// It holds a form (a name, picks): a click beside it does nothing, so one slip of the mouse loses nothing.
    Form,
    /// A plain yes / no question: a click beside it is a Cancel.
    Question,
    /// Nothing in it waits to be saved (our own title bar's overlay: its choices save as clicked): a click beside it
    /// closes it.
    Overlay,
}

/// A dialog: `add` draws it and returns false to close it. Escape closes it too, unless a dropdown is open in it or a
/// field is being typed in (those take the first Escape) or another dialog is over it. Returns false once closed.
pub(crate) fn show(
    ctx: &egui::Context,
    id: &str,
    edge: Color32,
    width: f32,
    kind: Kind,
    add: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let typing = crate::theme::was_typing(ctx);
    let id = egui::Id::unique(("dialog", id));
    let area = if MOVABLE {
        egui::Area::new(id)
            .kind(egui::UiKind::Modal)
            .order(egui::Order::Foreground)
            .pivot(egui::Align2::CENTER_CENTER)
            .default_pos(ctx.content_rect().center())
            .movable(true)
    } else {
        egui::Modal::default_area(id)
    };
    let frame = Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, edge))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(16, 14));
    let shown = egui::Modal::new(id)
        .area(area)
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_width(width - 32.0);
            add(ui)
        });
    let beside =
        matches!(kind, Kind::Question | Kind::Overlay) && shown.backdrop_response.clicked();
    let escape = shown.is_top_modal
        && !shown.any_popup_open
        && !typing
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    shown.inner && !beside && !escape
}

/// A dialog's or an editor's buttons, right-aligned: `main` adds the main ones, left to right, the main one
/// first; Cancel comes last, on the right. Returns what `main` returned and whether Cancel was clicked.
pub(crate) fn buttons<R>(
    ui: &mut egui::Ui,
    cancel: impl Into<egui::WidgetText>,
    main: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    buttons_hinted(ui, cancel, None, main)
}

/// [`buttons`], Cancel the suggested one: the main one is the user's to insist on.
pub(crate) fn buttons_cancel_suggested<R>(
    ui: &mut egui::Ui,
    cancel: impl Into<egui::WidgetText>,
    main: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    row(ui, main, |ui| crate::theme::suggested(ui, cancel))
}

/// [`buttons`], Cancel with a hover hint.
pub(crate) fn buttons_hinted<R>(
    ui: &mut egui::Ui,
    cancel: impl Into<egui::WidgetText>,
    hint: Option<String>,
    main: impl FnOnce(&mut egui::Ui) -> R,
) -> (R, bool) {
    row(ui, main, |ui| {
        let cancel = ui.button(cancel);
        match hint {
            Some(hint) => cancel.hint(hint),
            None => cancel,
        }
    })
}

fn row<R>(
    ui: &mut egui::Ui,
    main: impl FnOnce(&mut egui::Ui) -> R,
    cancel: impl FnOnce(&mut egui::Ui) -> egui::Response,
) -> (R, bool) {
    ui.horizontal(|ui| {
        // Laid out left to right, pushed right by the row's width from the last frame (a new width redraws the
        // frame before it shows, so the row never jumps).
        let id = ui.scope_id().with("buttons-width");
        // Not known yet (its first frame): left-aligned, measured, drawn again.
        let known: Option<f32> = ui.data(|d| d.get_temp(id));
        if let Some(known) = known {
            ui.add_space((ui.available_width() - known).max(0.0));
        }
        let known = known.unwrap_or(0.0);
        let start = ui.cursor().min.x;
        let inner = main(ui);
        let cancelled = cancel(ui).clicked();
        let width = ui.min_rect().max.x - start;
        if (width - known).abs() > 0.5 {
            ui.data_mut(|d| d.insert_temp(id, width));
            ui.ctx().request_discard("the buttons' row width");
        }
        (inner, cancelled)
    })
    .inner
}

/// A dialog's title, in gray; its text under it in white ([`text`]): one style for every dialog, the outline carrying
/// the level (as the titled hints).
pub(crate) fn title(ui: &mut egui::Ui, text: String) {
    ui.label(
        egui::RichText::new(text)
            .color(DARK.muted)
            .strong()
            .sized(TextSize::Heading),
    );
}

/// A dialog's text, in white.
pub(crate) fn text(ui: &mut egui::Ui, text: String) {
    ui.label(egui::RichText::new(text).color(DARK.text));
}
