//! "Tell them apart" (DESIGN.md "Identical devices", point 1; sketch `docs/gui/tell-them-apart.html`; EDGE_CASES D19 to
//! D21): the twins side by side as small cards in the live output's look, each in its color; the one the user moves
//! glows (press to find's touch, per device), the user says which it is. The style guide's Dialog (gray, as the
//! other panels) and the card's "moved" state. The rules are `sidestick_core::tell_apart`'s, the
//! words `tell_apart_words`'s.

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, Pos2, RichText, Sense, Stroke, Vec2,
};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::tell_apart::Naming;

use crate::i18n::Words;
use crate::model::{Command, EngineState, LiveInputs, TellApartView, Touch};
use crate::tell_apart_words as tw;
use crate::theme::{self, DARK, OUTLINE};

/// The window's width with two cards; each more card adds a card's width (the window's room permitting).
const WIDTH: f32 = 640.0;
const CARD_WIDTH: f32 = 290.0;
/// How many buttons a card shows as dots, at most (enough to see one pressed; the WarBRD has 30).
const DOTS: u16 = 32;

/// What the window keeps between frames: its own copy of the picks, the card that moved last.
#[derive(Debug, Default)]
pub(crate) struct TellApartUi {
    /// The opening shown (`TellApartView::opened`) and the picks since.
    opened: u32,
    naming: Option<Naming>,
    /// The card that moved last, and the touch it came from (a touch is seen once).
    moving: Option<usize>,
    touch_seen: u64,
    /// The name field of the card that just moved takes the focus once.
    focus: Option<usize>,
    /// The opening just closed here (Done, Cancel, Escape): the controller's view may linger a few frames (Done writes
    /// first), not shown again (as the pre-map's `pre_map_closing`).
    closed: Option<u32>,
}

/// The window, while the controller has it open (`HomeView::tell_apart`). Cancel and Escape close it (nothing
/// written); Done sends its plan, then closes. Switching on closes it (Off only, D19).
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&TellApartView>,
    state: EngineState,
    (touch, inputs): (Option<Touch>, &LiveInputs),
    tui: &mut TellApartUi,
    out: &mut Vec<Command>,
) {
    let Some(view) = view else {
        tui.naming = None;
        return;
    };
    if tui.closed == Some(view.opened) {
        return;
    }
    if state != EngineState::Off {
        out.push(Command::TellApart(None));
        tui.naming = None;
        tui.closed = Some(view.opened);
        return;
    }
    if tui.opened != view.opened || tui.naming.is_none() {
        *tui = TellApartUi {
            closed: tui.closed,
            opened: view.opened,
            naming: Some(view.naming.clone()),
            touch_seen: touch.map_or(0, |t| t.n),
            ..TellApartUi::default()
        };
    }
    let Some(naming) = tui.naming.as_mut() else {
        return;
    };
    // A touch on one of the cards' devices: that card moved (press to find's own touch, per device).
    if let Some(t) = touch
        && t.n != tui.touch_seen
    {
        tui.touch_seen = t.n;
        if let Some(k) = naming.cards().iter().position(|c| c.hardware == t.device) {
            if tui.moving != Some(k) {
                tui.focus = Some(k);
            }
            tui.moving = Some(k);
        }
    }
    let cards = naming.cards().len();
    let width = (WIDTH + CARD_WIDTH * cards.saturating_sub(2) as f32)
        .min(ctx.content_rect().width() - 48.0)
        .max(WIDTH.min(ctx.content_rect().width() - 16.0));
    let n = w.number(cards as f64, 0);
    let mut done = false;
    let mut cancel = false;
    let stays = crate::dialog::show(
        ctx,
        "tell-apart",
        DARK.muted,
        width,
        crate::dialog::Kind::Form,
        |ui| {
            crate::dialog::title(
                ui,
                w.get(tw::title(naming), &[("n", &n), ("product", &view.product)]),
            );
            ui.add_space(4.0);
            ui.label(RichText::new(w.get(tw::prompt(naming, tui.moving), &[])).color(DARK.muted));
            ui.add_space(12.0);
            // One column per card, top to bottom inside each (a row's child would lay the card out sideways, its dots in one
            // tall column).
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.columns(cards.max(1), |columns| {
                    for (k, ui) in columns.iter_mut().enumerate().take(cards) {
                        let moving = tui.moving == Some(k);
                        card(ui, w, view, naming, k, moving, &mut tui.focus, inputs);
                    }
                });
            });
            ui.add_space(12.0);
            ui.label(RichText::new(w.get(tw::foot(naming), &[])).color(DARK.faint));
            // Where to find it again: swapped cables can't be noticed, a wrong pick has no undo.
            ui.label(RichText::new(w.get("tell_apart.again", &[])).color(DARK.faint));
            ui.add_space(10.0);
            let ready = naming.ready();
            let ((), cancelled) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                let button =
                    ui.add_enabled(ready, egui::Button::new(w.get("tell_apart.done", &[])));
                if button.clicked() {
                    done = true;
                }
            });
            cancel = cancelled;
            true
        },
    );
    // Shown through the window's glow: a moving card animates its marker as the values come.
    if done {
        out.push(Command::TellApartDone(naming.plan()));
        out.push(Command::TellApart(None));
        tui.naming = None;
        tui.closed = Some(view.opened);
    } else if cancel || !stays {
        out.push(Command::TellApart(None));
        tui.naming = None;
        tui.closed = Some(view.opened);
    }
}

/// One twin's card: its color bar on top, its name and "moving" or "still", its axes as tracks with a marker, its
/// buttons as dots, then the dropdown or its name field. The card that moved glows in its color; one not named yet and
/// not moving is dimmed a little.
#[allow(clippy::too_many_arguments)]
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    view: &TellApartView,
    naming: &mut Naming,
    k: usize,
    moving: bool,
    focus: &mut Option<usize>,
    inputs: &LiveInputs,
) {
    let Some(c) = naming.cards().get(k).cloned() else {
        return;
    };
    let role = naming.role_of(k).unwrap_or(c.hardware);
    let color = (view.colors.get(&role)).map_or(DARK.line, |c| theme::device(*c));
    let named = naming.named(k);
    let idle = !moving && !named;
    let fill = mix(DARK.card, color, 0.10);
    let stroke = match moving {
        true => Stroke::new(OUTLINE * 1.5, color),
        false => Stroke::new(OUTLINE, mix(DARK.line, color, 0.45)),
    };
    let fade = |c: Color32| if idle { c.gamma_multiply(0.75) } else { c };
    let shown = Frame::new()
        .fill(fill)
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
            // The color bar, edge to edge over the card's top.
            let (bar, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), 5.0), Sense::hover());
            let bar = bar.expand2(Vec2::new(12.0, 0.0));
            ui.painter().rect_filled(
                bar,
                CornerRadius {
                    nw: theme::RADIUS,
                    ne: theme::RADIUS,
                    sw: 0,
                    se: 0,
                },
                fade(color),
            );
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new(&view.product).strong().color(fade(DARK.text)));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (word, tint) = match (moving, named) {
                        (true, _) => (w.get("tell_apart.moving", &[]), DARK.text),
                        (false, false) => (w.get("tell_apart.still", &[]), DARK.faint),
                        (false, true) => (String::new(), DARK.faint),
                    };
                    ui.label(RichText::new(word).small().color(tint));
                });
            });
            ui.add_space(6.0);
            for &axis in &c.fingerprint.axes {
                let value = inputs.axes.get(&InputRef {
                    device: c.hardware,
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
                    track(ui, value.copied().unwrap_or(0.0), fade(color));
                });
            }
            ui.add_space(4.0);
            dots(ui, &c, inputs, fade(color));
            ui.add_space(8.0);
            which(ui, w, view, naming, k, moving || named, focus);
        });
    if moving {
        // The glow: a soft ring in the card's color around it.
        let r = shown.response.rect.expand(2.0);
        ui.painter().rect_stroke(
            r,
            CornerRadius::same(theme::RADIUS + 2),
            Stroke::new(2.0, color.gamma_multiply(0.35)),
            egui::StrokeKind::Outside,
        );
    }
}

/// An axis's track with its marker in the card's color (the sketch's: a dot on a thin track, centered at rest).
pub(crate) fn track(ui: &mut egui::Ui, value: f64, color: Color32) {
    let width = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
    let p = ui.painter();
    let line = egui::Rect::from_center_size(rect.center(), Vec2::new(rect.width(), 6.0));
    p.rect_filled(line, CornerRadius::same(3), DARK.panel);
    let x = egui::lerp(
        rect.left() + 2.0..=rect.right() - 2.0,
        ((value.clamp(-1.0, 1.0) + 1.0) / 2.0) as f32,
    );
    let marker = egui::Rect::from_center_size(Pos2::new(x, rect.center().y), Vec2::new(4.0, 10.0));
    p.rect_filled(marker, CornerRadius::same(2), color);
}

/// Its buttons as dots, the pressed ones filled in the card's color (and its hats, pushed, the same).
pub(crate) fn dots(
    ui: &mut egui::Ui,
    c: &sidestick_core::tell_apart::Card,
    inputs: &LiveInputs,
    color: Color32,
) {
    let count = c.fingerprint.buttons.min(DOTS);
    let hat_pushed = (1..=c.fingerprint.hats).any(|h| {
        inputs.hats.contains_key(&InputRef {
            device: c.hardware,
            control: Control::Hat(h),
        })
    });
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(4.0);
        for b in 1..=count {
            let on = inputs.buttons.contains(&InputRef {
                device: c.hardware,
                control: Control::Button(b),
            });
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            let p = ui.painter();
            match on {
                true => {
                    p.circle_filled(rect.center(), 5.0, color);
                }
                false => {
                    p.circle_stroke(rect.center(), 4.5, Stroke::new(OUTLINE, DARK.line));
                }
            }
        }
        if hat_pushed {
            let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
            ui.painter().circle_filled(rect.center(), 5.0, color);
        }
    });
}

/// Which one it is: the dropdown of the twins' labels (D20: when they all differ), else a name field. Grayed until the
/// card moved (or is named): the user says which one they moved, never a card they didn't.
fn which(
    ui: &mut egui::Ui,
    w: &Words,
    view: &TellApartView,
    naming: &mut Naming,
    k: usize,
    can: bool,
    focus: &mut Option<usize>,
) {
    if naming.dropdown {
        let shown = match naming.named(k) {
            true => naming.label_of(k).to_string(),
            false => w.get("tell_apart.its", &[]),
        };
        let labels: Vec<_> = naming.labels().map(|(id, l)| (id, l.to_string())).collect();
        let mut picked = None;
        ui.add_enabled_ui(can, |ui| {
            egui::ComboBox::from_id_salt(("tell-apart", view.opened, k))
                .selected_text(shown)
                .width(160.0)
                .show_ui(ui, |ui| {
                    for (id, label) in &labels {
                        let current = naming.named(k) && naming.role_of(k) == Some(*id);
                        let swatch = view.colors.get(id).map_or(DARK.line, |c| theme::device(*c));
                        let text = RichText::new(format!("      {label}"));
                        let row = ui.selectable_label(current, text.color(DARK.text));
                        // The label's color, as a swatch left of its name.
                        let at = row.rect.left_center() + Vec2::new(10.0, 0.0);
                        ui.painter().rect_filled(
                            egui::Rect::from_center_size(at, Vec2::splat(10.0)),
                            CornerRadius::same(3),
                            swatch,
                        );
                        if row.clicked() {
                            picked = Some(*id);
                        }
                    }
                });
        });
        if let Some(id) = picked {
            naming.pick(k, id);
        }
        return;
    }
    let mut text = naming.label_of(k).to_string();
    let take_focus = can && *focus == Some(k);
    if take_focus {
        *focus = None;
    }
    ui.horizontal(|ui| {
        let field = ui
            .add_enabled_ui(can, |ui| {
                theme::name_field(ui, &mut text, 160.0, take_focus)
            })
            .inner;
        // Typed, or Enter on the prefilled name: said.
        let entered = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if field.changed() || (entered && !naming.named(k)) {
            naming.name(k, &text);
        }
        if naming.clashes(k) {
            ui.label(
                RichText::new(w.get("tell_apart.taken", &[]))
                    .color(theme::level(sidestick_core::level::Level::Yellow)),
            );
        }
    });
}

/// `a` with `t` of `b` mixed in (the card's tint of its color).
pub(crate) fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}
