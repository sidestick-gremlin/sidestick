//! An import's ties (DESIGN.md "Files, storage and import / export", devices point 3, "Ask at
//! import"): two or more of this PC's devices fit one of the profile's. The Tell them apart window's look
//! (`tell_apart`): this PC's devices as the cards, each glowing when moved, its axes and buttons live; under each, which
//! of the profile's devices it is, or "None of them". A device of the profile no card names stays missing. Never a guess.

use std::collections::BTreeMap;

use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::{Control, DeviceId, InputRef};

use crate::i18n::Words;
use crate::model::{Command, EngineState, ImportTiesView, LiveInputs, Touch};
use crate::tell_apart::{dots, mix, track};
use crate::theme::{self, DARK, OUTLINE};

const CARD_WIDTH: f32 = 290.0;
const WIDTH: f32 = 640.0;

/// The window's state: which of the profile's devices each card is.
#[derive(Debug, Default)]
pub(crate) struct ImportTiesUi {
    opened: u32,
    closed: Option<u32>,
    /// Card → the profile's device it is (its ID in the file).
    said: BTreeMap<usize, DeviceId>,
    moving: Option<usize>,
    touch_seen: u64,
}

impl ImportTiesUi {
    /// The answers: each of the profile's devices said on a card → that card's device here; the others None.
    fn picks(&self, view: &ImportTiesView) -> BTreeMap<DeviceId, Option<DeviceId>> {
        let mut out: BTreeMap<DeviceId, Option<DeviceId>> =
            view.ties.iter().map(|(id, _)| (*id, None)).collect();
        for (k, tie) in &self.said {
            if let Some(c) = view.cards.get(*k) {
                out.insert(*tie, Some(c.card.hardware));
            }
        }
        out
    }
}

pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&ImportTiesView>,
    state: EngineState,
    (touch, inputs): (Option<Touch>, &LiveInputs),
    tui: &mut ImportTiesUi,
    out: &mut Vec<Command>,
) {
    let Some(view) = view else {
        return;
    };
    if tui.closed == Some(view.opened) {
        return;
    }
    if tui.opened != view.opened {
        *tui = ImportTiesUi {
            opened: view.opened,
            closed: tui.closed,
            touch_seen: touch.map_or(0, |t| t.n),
            ..ImportTiesUi::default()
        };
    }
    // Switched on meanwhile: the import waits for Off, nothing written.
    if state != EngineState::Off {
        out.push(Command::ImportTies(None));
        tui.closed = Some(view.opened);
        return;
    }
    if let Some(t) = touch
        && t.n != tui.touch_seen
    {
        tui.touch_seen = t.n;
        if let Some(k) = view.cards.iter().position(|c| c.card.hardware == t.device) {
            tui.moving = Some(k);
        }
    }
    let cards = view.cards.len();
    let width = (WIDTH + CARD_WIDTH * cards.saturating_sub(2) as f32)
        .min(ctx.content_rect().width() - 48.0)
        .max(WIDTH.min(ctx.content_rect().width() - 16.0));
    let (mut done, mut cancel) = (false, false);
    let stays = crate::dialog::show(
        ctx,
        "import-ties",
        DARK.muted,
        width,
        crate::dialog::Kind::Form,
        |ui| {
            crate::dialog::title(ui, w.get("import_ties.title", &[]));
            ui.add_space(4.0);
            let prompt = w.get("import_ties.prompt", &[("profile", &view.profile)]);
            ui.label(RichText::new(prompt).color(DARK.muted));
            ui.add_space(12.0);
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.columns(cards.max(1), |columns| {
                    for (k, ui) in columns.iter_mut().enumerate().take(cards) {
                        card(ui, w, view, tui, k, inputs);
                    }
                });
            });
            ui.add_space(12.0);
            ui.label(RichText::new(w.get("import_ties.foot", &[])).color(DARK.faint));
            ui.add_space(10.0);
            let ((), cancelled) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                if theme::suggested(ui, w.get("import_ties.import", &[])).clicked() {
                    done = true;
                }
            });
            cancel = cancelled;
            true
        },
    );
    if done {
        out.push(Command::ImportTies(Some(tui.picks(view))));
        tui.closed = Some(view.opened);
    } else if cancel || !stays {
        out.push(Command::ImportTies(None));
        tui.closed = Some(view.opened);
    }
}

/// One of this PC's devices: its color bar, its label, its axes and buttons live, then which of the profile's it is.
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    view: &ImportTiesView,
    tui: &mut ImportTiesUi,
    k: usize,
    inputs: &LiveInputs,
) {
    let Some(c) = view.cards.get(k) else {
        return;
    };
    let moving = tui.moving == Some(k);
    let color = theme::device(c.color);
    let stroke = match moving {
        true => Stroke::new(OUTLINE * 1.5, color),
        false => Stroke::new(OUTLINE, mix(DARK.line, color, 0.45)),
    };
    let shown = Frame::new()
        .fill(mix(DARK.card, color, 0.10))
        .stroke(stroke)
        .corner_radius(CornerRadius::same(theme::RADIUS))
        .inner_margin(Margin {
            left: 12,
            right: 12,
            top: 0,
            bottom: 10,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
            ui.painter().rect_filled(
                bar.expand2(Vec2::new(12.0, 0.0)),
                CornerRadius {
                    nw: theme::RADIUS,
                    ne: theme::RADIUS,
                    sw: 0,
                    se: 0,
                },
                color,
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&c.label).strong().color(DARK.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (word, tint) = match moving {
                        true => (w.get("tell_apart.moving", &[]), DARK.text),
                        false => (w.get("tell_apart.still", &[]), DARK.faint),
                    };
                    ui.label(RichText::new(word).small().color(tint));
                });
            });
            ui.add_space(6.0);
            for &axis in &c.card.fingerprint.axes {
                let value = inputs.axes.get(&InputRef {
                    device: c.card.hardware,
                    control: Control::Axis(axis),
                });
                ui.horizontal(|ui| {
                    ui.add_sized(
                        [28.0, 14.0],
                        egui::Label::new(
                            RichText::new(crate::describe::axis(w, axis))
                                .small()
                                .color(DARK.faint),
                        ),
                    );
                    track(ui, value.copied().unwrap_or(0.0), color);
                });
            }
            ui.add_space(4.0);
            dots(ui, &c.card, inputs, color);
            ui.add_space(8.0);
            which(ui, w, view, tui, k);
        });
    if moving {
        let r = shown.response.rect.expand(2.0);
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(theme::RADIUS + 2),
            Stroke::new(2.0, color.gamma_multiply(0.35)),
            egui::StrokeKind::Outside,
        );
    }
}

/// Which of the profile's devices this card is: the ones it fits, or "None of them". One said on two cards moves to
/// the last.
fn which(ui: &mut egui::Ui, w: &Words, view: &ImportTiesView, tui: &mut ImportTiesUi, k: usize) {
    let Some(c) = view.cards.get(k) else {
        return;
    };
    let label_of = |id: &DeviceId| {
        (view.ties.iter())
            .find(|(t, _)| t == id)
            .map_or(String::new(), |(_, l)| l.clone())
    };
    let shown = match tui.said.get(&k) {
        Some(id) => label_of(id),
        None => w.get("import_ties.its", &[]),
    };
    let mut picked: Option<Option<DeviceId>> = None;
    egui::ComboBox::from_id_salt(("import-ties", view.opened, k))
        .selected_text(shown)
        .width(180.0)
        .show_ui(ui, |ui| {
            for id in &c.fits {
                let current = tui.said.get(&k) == Some(id);
                if ui.selectable_label(current, label_of(id)).clicked() {
                    picked = Some(Some(*id));
                }
            }
            if ui
                .selectable_label(false, w.get("import_ties.none", &[]))
                .clicked()
            {
                picked = Some(None);
            }
        });
    match picked {
        Some(Some(id)) => {
            tui.said.retain(|_, t| *t != id);
            tui.said.insert(k, id);
        }
        Some(None) => {
            tui.said.remove(&k);
        }
        None => {}
    }
}
