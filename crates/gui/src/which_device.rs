//! "Which device is this?" (DESIGN.md "Device identity"; sketch `docs/gui/confirm-device.html`; EDGE_CASES D1 to D3): a
//! plugged-in device that may be one we know, in "Tell them apart"'s pieces: its card live, what differs, a dropdown.
//! Nothing is picked beforehand. The rules are `sidestick_core::which_device`'s, the words `which_device_words`'s.

use eframe::egui::{self, Color32, CornerRadius, Frame, Margin, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::{Control, InputRef};

use crate::i18n::Words;
use crate::model::{Command, EngineState, LiveInputs, Touch, WhichDevice, WhichDeviceView};
use crate::tell_apart::{dots, mix, track};
use crate::theme::{self, DARK, OUTLINE};
use crate::which_device_words::{self as words, Answer};

const WIDTH: f32 = 470.0;
/// How long the card says "moving" after the last movement, in seconds.
const MOVING_FOR: f64 = 0.8;
/// How far an axis goes before it counts as moving: past a noisy one's rest.
const MOVED: f64 = 0.03;

#[derive(Debug, Default)]
pub(crate) struct WhichDeviceUi {
    /// The opening shown (`WhichDeviceView::opened`), and the one closed here: the controller's view may linger a few frames.
    opened: u32,
    closed: Option<u32>,
    /// The plugged-in device shown: the one moved last, until an answer.
    shown: usize,
    answer: Option<Answer>,
    touch_seen: u64,
    /// The shown device's axes when it last moved, and when that was.
    axes: Vec<f64>,
    moved_at: Option<f64>,
}

impl WhichDeviceUi {
    fn show_other(&mut self, k: usize) {
        self.shown = k;
        self.axes.clear();
    }

    /// The shown device moved: a touch on it, or an axis going somewhere.
    fn follow(&mut self, d: &WhichDevice, inputs: &LiveInputs, touched: bool, now: f64) -> bool {
        let axes: Vec<f64> = (d.fingerprint.axes.iter())
            .map(|&a| {
                let input = InputRef {
                    device: d.hardware,
                    control: Control::Axis(a),
                };
                inputs.axes.get(&input).copied().unwrap_or(0.0)
            })
            .collect();
        // The first readings are where it rests, not a movement.
        let read = (inputs.axes.keys()).any(|i| i.device == d.hardware);
        let went = self.axes.len() == axes.len()
            && (self.axes.iter().zip(&axes)).any(|(a, b)| (a - b).abs() > MOVED);
        if read && (went || self.axes.len() != axes.len()) {
            self.axes = axes;
        }
        if touched || went {
            self.moved_at = Some(now);
        }
        self.moved_at.is_some_and(|t| now - t < MOVING_FOR)
    }
}

/// The window, while the controller has it open (`HomeView::which_device`). Cancel and Escape close it, nothing written: asked
/// again later. Off only: switching on closes it.
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&WhichDeviceView>,
    state: EngineState,
    (touch, inputs): (Option<Touch>, &LiveInputs),
    tui: &mut WhichDeviceUi,
    out: &mut Vec<Command>,
) {
    let Some(view) = view.filter(|v| tui.closed != Some(v.opened) && !v.devices.is_empty()) else {
        return;
    };
    if state != EngineState::Off {
        out.push(Command::WhichDevice(None));
        tui.closed = Some(view.opened);
        return;
    }
    if tui.opened != view.opened {
        *tui = WhichDeviceUi {
            opened: view.opened,
            closed: tui.closed,
            touch_seen: touch.map_or(0, |t| t.n),
            ..WhichDeviceUi::default()
        };
    }
    let mut touched = false;
    if let Some(t) = touch
        && t.n != tui.touch_seen
    {
        tui.touch_seen = t.n;
        if let Some(k) = view.devices.iter().position(|d| d.hardware == t.device) {
            if k != tui.shown && tui.answer.is_none() {
                tui.show_other(k);
            }
            touched = k == tui.shown;
        }
    }
    let Some(device) = view.devices.get(tui.shown) else {
        return;
    };
    let now = ctx.input(|i| i.time);
    let moving = tui.follow(device, inputs, touched, now);
    if moving {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    let width = WIDTH.min(ctx.content_rect().width() - 16.0);
    let (mut done, mut cancel) = (false, false);
    let stays = crate::dialog::show(
        ctx,
        "which-device",
        DARK.muted,
        width,
        crate::dialog::Kind::Form,
        |ui| {
            crate::dialog::title(ui, w.get("which_device.title", &[]));
            ui.add_space(4.0);
            ui.label(RichText::new(words::intro(w, view.devices.len())).color(DARK.muted));
            ui.add_space(12.0);
            card(ui, w, view.opened, device, moving, inputs, &mut tui.answer);
            ui.add_space(8.0);
            // Its room kept before a pick, so nothing below jumps.
            let line = ui.text_style_height(&egui::TextStyle::Body);
            ui.scope(|ui| {
                ui.set_min_height(line * 2.0 + ui.spacing().item_spacing.y);
                ui.label(
                    RichText::new(words::then(w, &device.known, tui.answer)).color(DARK.muted),
                );
            });
            ui.add_space(8.0);
            let ready = tui.answer.is_some();
            let ((), cancelled) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                let button =
                    ui.add_enabled(ready, egui::Button::new(w.get("tell_apart.done", &[])));
                done = button.clicked();
            });
            cancel = cancelled;
            true
        },
    );
    if let Some(answer) = tui.answer.filter(|_| done) {
        out.push(Command::WhichDeviceDone {
            plugged: Box::new(device.fingerprint.clone()),
            known: match answer {
                Answer::Known(id) => Some(id),
                Answer::New => None,
            },
        });
        tui.closed = Some(view.opened);
    } else if cancel || !stays {
        out.push(Command::WhichDevice(None));
        tui.closed = Some(view.opened);
    }
}

/// The plugged-in device's small card: its color bar (the answer's, gray before one), its name, its axes and buttons live,
/// what differs, the dropdown.
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    opened: u32,
    d: &WhichDevice,
    moving: bool,
    inputs: &LiveInputs,
    answer: &mut Option<Answer>,
) {
    let color = match *answer {
        Some(Answer::Known(id)) => (d.known.iter())
            .find(|k| k.id == id)
            .map_or(DARK.faint, |k| theme::device(k.color)),
        Some(Answer::New) => theme::device(d.new_color),
        None => DARK.faint,
    };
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
                ui.label(RichText::new(&d.fingerprint.name).strong().color(DARK.text));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let (key, tint) = match moving {
                        true => ("tell_apart.moving", DARK.text),
                        false => ("tell_apart.still", DARK.faint),
                    };
                    ui.label(RichText::new(w.get(key, &[])).small().color(tint));
                });
            });
            ui.add_space(6.0);
            live(ui, w, d, inputs, color);
            ui.add_space(8.0);
            egui::Grid::new(("which-device-differs", opened))
                .num_columns(2)
                .spacing(Vec2::new(14.0, 2.0))
                .show(ui, |ui| {
                    for (about, says) in words::lines(w, d, *answer) {
                        ui.label(RichText::new(about).color(DARK.faint));
                        ui.label(RichText::new(says).color(DARK.text));
                        ui.end_row();
                    }
                });
            ui.add_space(8.0);
            pick(ui, w, opened, d, answer);
        });
    if moving {
        ui.painter().rect_stroke(
            shown.response.rect.expand(2.0),
            CornerRadius::same(theme::RADIUS + 2),
            Stroke::new(2.0, color.gamma_multiply(0.35)),
            egui::StrokeKind::Outside,
        );
    }
}

/// Its axes as tracks and its buttons as dots, as "Tell them apart"'s cards.
fn live(ui: &mut egui::Ui, w: &Words, d: &WhichDevice, inputs: &LiveInputs, color: Color32) {
    for &axis in &d.fingerprint.axes {
        let value = inputs.axes.get(&InputRef {
            device: d.hardware,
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
    let card = sidestick_core::tell_apart::Card {
        hardware: d.hardware,
        fingerprint: d.fingerprint.clone(),
        bound: false,
    };
    dots(ui, &card, inputs, color);
}

/// The dropdown: the known devices it may be, each with its color, then "A new device".
fn pick(ui: &mut egui::Ui, w: &Words, opened: u32, d: &WhichDevice, answer: &mut Option<Answer>) {
    let rows: Vec<(Answer, String, Option<Color32>)> = (d.known.iter())
        .map(|k| {
            (
                Answer::Known(k.id),
                k.label.clone(),
                Some(theme::device(k.color)),
            )
        })
        .chain([(Answer::New, w.get("which_device.new", &[]), None)])
        .collect();
    let shown = (rows.iter())
        .find(|(a, _, _)| Some(*a) == *answer)
        .map_or_else(|| w.get("tell_apart.its", &[]), |(_, l, _)| l.clone());
    let width = ui.available_width();
    egui::ComboBox::from_id_salt(("which-device", opened))
        .selected_text(shown)
        .width(width)
        .show_ui(ui, |ui| {
            for (a, label, swatch) in rows {
                let text = RichText::new(format!("      {label}")).color(DARK.text);
                let row = ui.selectable_label(Some(a) == *answer, text);
                if let Some(color) = swatch {
                    let at = row.rect.left_center() + Vec2::new(10.0, 0.0);
                    ui.painter().rect_filled(
                        egui::Rect::from_center_size(at, Vec2::splat(10.0)),
                        CornerRadius::same(3),
                        color,
                    );
                }
                if row.clicked() {
                    *answer = Some(a);
                }
            }
        });
}
