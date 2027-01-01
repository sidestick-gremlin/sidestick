//! The pre-map dialog (DESIGN.md "Pre-map", sketch `docs/gui/pre-map.html`): each device of the profile on a vJoy
//! device, each vJoy device's room, Do it. What it shows comes from the app ([`PreMapView`]): the core's Do it run
//! on a copy. Its words live in [`crate::pre_map_form`].

use eframe::egui::{self, CornerRadius, Frame, Margin, RichText, Stroke};
use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{Command, PreMapCommand, PreMapLine, PreMapView, VJoyControl};
use crate::pre_map_form::{self, Ink, Tone};
use crate::theme::SizedText;
use crate::theme::{self, DARK, OUTLINE, RADIUS};

const WIDTH: f32 = 760.0;
/// The vJoy devices' boxes per row: an even grid, whatever their number.
const PER_ROW: usize = 3;

/// The dialog, this frame; `closing` once Cancel, Escape or Do it was clicked (its view may linger a frame).
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &PreMapView,
    closing: &mut bool,
    warning: &mut bool,
    out: &mut Vec<Command>,
) {
    if *closing {
        return;
    }
    let kind = crate::dialog::Kind::Form;
    let open = crate::dialog::show(ctx, "pre-map", DARK.muted, WIDTH, kind, |ui| {
        // Room around everything.
        ui.spacing_mut().item_spacing.y = 6.0;
        crate::dialog::title(ui, w.get("pre_map.title", &[]));
        ui.label(RichText::new(w.get("pre_map.sub", &[])).color(DARK.faint));
        // A line under the title and its text.
        ui.add_space(10.0);
        ui.separator();
        ui.add_space(10.0);
        // settings.toml doesn't read: said first, nothing proposed until it's fixed.
        if let Some(why) = &view.settings_error {
            ui.label(
                RichText::new(w.get("pre_map.settings_broken", &[]))
                    .color(theme::level(Level::Red)),
            );
            ui.label(RichText::new(why).color(DARK.faint));
            ui.add_space(12.0);
        }
        if view.no_tools {
            crate::dialog::text(ui, w.get("pre_map.no_vjoy_tools", &[]));
            ui.add_space(12.0);
        } else if view.set_up().next().is_none() {
            crate::dialog::text(ui, w.get("pre_map.no_vjoy", &[]));
            ui.add_space(12.0);
        }
        for line in &view.lines {
            line_ui(ui, w, view, line, out);
            ui.add_space(10.0);
        }
        for (label, from, to, swap) in &view.offline {
            offline_ui(ui, w, label, *from, *to, *swap);
            ui.add_space(10.0);
        }
        ui.add_space(8.0);
        rooms(ui, w, view, out);
        if !view.over.is_empty() {
            let list: Vec<String> = view.over.iter().map(u8::to_string).collect();
            ui.add_space(6.0);
            ui.label(
                RichText::new(w.get("pre_map.over", &[("list", &w.list(&list))]))
                    .color(theme::level(Level::Red)),
            );
        }
        if !view.gone.is_empty() {
            let list: Vec<String> = view.gone.iter().map(u8::to_string).collect();
            ui.add_space(6.0);
            ui.label(
                RichText::new(w.get("pre_map.gone", &[("list", &w.list(&list))]))
                    .color(theme::level(Level::Red)),
            );
        }
        if !view.others_short.is_empty() {
            let list: Vec<String> = view.others_short.iter().map(u8::to_string).collect();
            ui.add_space(6.0);
            ui.label(
                RichText::new(w.get("pre_map.others_short", &[("list", &w.list(&list))]))
                    .color(theme::level(Level::Red)),
            );
        }
        vjoy_side(ui, w, view, warning, out);
        ui.add_space(18.0);
        let mut open = true;
        ui.horizontal(|ui| {
            ui.label(RichText::new(pre_map_form::footer(w, view)).color(DARK.faint));
            ui.spacing_mut().item_spacing.x = 10.0;
            // Not while vJoy is being changed: what fits where is about to change.
            let idle = view.busy.is_none();
            let (go, cancel) = crate::dialog::buttons(ui, w.get("pre_map.cancel", &[]), |ui| {
                let go = ui
                    .add_enabled_ui(view.can_do() && idle, |ui| {
                        theme::suggested(ui, w.get("pre_map.do_it", &[]))
                    })
                    .inner
                    .clicked();
                if ui
                    .add_enabled(idle, egui::Button::new(w.get("pre_map.propose_again", &[])))
                    .clicked()
                {
                    out.push(Command::PreMap(PreMapCommand::ProposeAgain));
                }
                go
            });
            if go {
                out.push(Command::PreMapDo);
                open = false;
            }
            if cancel {
                out.push(Command::PreMap(PreMapCommand::Close));
                open = false;
            }
        });
        open
    });
    if !open {
        // Escape: closed too (Do it and Cancel sent their own command).
        if !out
            .iter()
            .any(|c| matches!(c, Command::PreMapDo | Command::PreMap(PreMapCommand::Close)))
        {
            out.push(Command::PreMap(PreMapCommand::Close));
        }
        *closing = true;
    }
}

/// One device: its name, tag and size on the left; its vJoy device and "Ignore" (a device with nothing on vJoy)
/// in the middle; the note on the right.
fn line_ui(
    ui: &mut egui::Ui,
    w: &Words,
    view: &PreMapView,
    line: &PreMapLine,
    out: &mut Vec<Command>,
) {
    // Top-aligned, each column from the line's top: the note level with the picker.
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.vertical(|ui| {
            ui.set_width(270.0);
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.horizontal(|ui| {
                ui.add(egui::Label::new(RichText::new(&line.label)).truncate());
                let tag = if line.new {
                    Some(("pre_map.new", theme::HINT))
                } else {
                    line.from.map(|_| ("pre_map.mapped", DARK.faint))
                };
                // Not plugged in: planned from its last known inputs.
                let offline = line
                    .offline
                    .then_some(("pre_map.offline", theme::level(Level::Orange)));
                for (tag, color) in [tag, offline].into_iter().flatten() {
                    let r = Frame::new()
                        .stroke(Stroke::new(OUTLINE * 0.5, color))
                        .corner_radius(CornerRadius::same(3))
                        .inner_margin(Margin::symmetric(4, 0))
                        .show(ui, |ui| {
                            ui.label(
                                RichText::new(w.get(tag, &[]))
                                    .color(color)
                                    .sized(TextSize::Small),
                            );
                        })
                        .response;
                    if tag == "pre_map.offline" {
                        r.on_hover_text(w.get("pre_map.offline_hint", &[]));
                    }
                }
            });
            ui.label(RichText::new(pre_map_form::size(w, line)).color(DARK.faint));
        });
        // "Ignore" in the line, not in the list (too deep there).
        let ignorable = line.from.is_none();
        let ignored = ignorable && line.ignored;
        ui.vertical(|ui| {
            ui.set_width(200.0);
            ui.horizontal(|ui| {
                ui.add_enabled_ui(!ignored && view.set_up().next().is_some(), |ui| {
                    vjoy_picker(ui, w, view, line, out);
                });
                if ignorable {
                    let mut on = ignored;
                    if ui
                        .checkbox(&mut on, w.get("pre_map.ignore", &[]))
                        .on_hover_text(w.get("pre_map.ignore_hint", &[]))
                        .changed()
                    {
                        out.push(Command::PreMap(PreMapCommand::Ignore(line.device, on)));
                    }
                }
            });
        });
        if let Some((text, tone)) = pre_map_form::note(w, line) {
            let color = match tone {
                Tone::Plain => DARK.faint,
                Tone::Orange => theme::level(Level::Orange),
                Tone::Red => theme::level(Level::Red),
                Tone::Green => theme::level(Level::Green),
            };
            ui.vertical(|ui| {
                // Centered on the picker's height, the text being shorter.
                let gap = (ui.spacing().interact_size.y
                    - ui.text_style_height(&egui::TextStyle::Body))
                    / 2.0;
                ui.add_space(gap.max(0.0));
                ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
            });
        }
    });
}

/// A device of the profile not plugged in, moving with its whole vJoy device: no choice, only said (DESIGN.md
/// "Pre-map", 5: "offline, moves too").
fn offline_ui(ui: &mut egui::Ui, w: &Words, label: &str, from: u8, to: u8, swap: bool) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        ui.horizontal(|ui| {
            ui.set_width(270.0);
            ui.add(egui::Label::new(RichText::new(label).color(DARK.faint)).truncate());
            Frame::new()
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.faint))
                .corner_radius(CornerRadius::same(3))
                .inner_margin(Margin::symmetric(4, 0))
                .show(ui, |ui| {
                    let tag = w.get("pre_map.offline", &[]);
                    ui.label(RichText::new(tag).color(DARK.faint).sized(TextSize::Small));
                });
        });
        let (text, tone) = pre_map_form::offline_note(w, from, to, swap);
        let color = match tone {
            Tone::Orange => theme::level(Level::Orange),
            _ => DARK.faint,
        };
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
}

fn vjoy_picker(
    ui: &mut egui::Ui,
    w: &Words,
    view: &PreMapView,
    line: &PreMapLine,
    out: &mut Vec<Command>,
) {
    let word = |to: Option<u8>| match to {
        Some(n) => w.get("pre_map.vjoy", &[("n", &n.to_string())]),
        None => w.get("pre_map.nowhere", &[]),
    };
    let shown = if line.short {
        RichText::new(word(line.to)).color(theme::level(Level::Red))
    } else {
        RichText::new(word(line.to))
    };
    egui::ComboBox::from_id_salt(("pre-map", line.device))
        .selected_text(shown)
        .width(90.0)
        .show_ui(ui, |ui| {
            for v in view.set_up() {
                if ui
                    .selectable_label(line.to == Some(v.id), word(Some(v.id)))
                    .clicked()
                {
                    out.push(Command::PreMap(PreMapCommand::Choose(line.device, v.id)));
                }
            }
        });
}

/// Each vJoy device's room after Do it, on an even grid (else the boxes' margins grow one
/// after the other): who's on it, then "axes 6/8 · buttons 40/128 · hats 1/4".
fn rooms(ui: &mut egui::Ui, w: &Words, view: &PreMapView, out: &mut Vec<Command>) {
    let idle = view.busy.is_none();
    for row in view.vjoy.chunks(PER_ROW) {
        ui.columns(PER_ROW, |columns| {
            for (ui, r) in columns.iter_mut().zip(row) {
                Frame::new()
                    .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
                    .corner_radius(CornerRadius::same(RADIUS))
                    .inner_margin(Margin::symmetric(10, 8))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.spacing_mut().item_spacing.y = 4.0;
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(w.get("pre_map.vjoy", &[("n", &r.id.to_string())]))
                                    .strong(),
                            );
                            let who = if r.who.is_empty() {
                                w.get("pre_map.empty", &[])
                            } else {
                                w.list(&r.who)
                            };
                            ui.add(
                                egui::Label::new(RichText::new(who).color(DARK.faint)).truncate(),
                            );
                        });
                        let font = egui::TextStyle::Body.resolve(ui.style());
                        let mut line = egui::text::LayoutJob::default();
                        for (text, ink) in pre_map_form::room(w, r) {
                            let color = match ink {
                                Ink::Word => DARK.muted,
                                Ink::Count => theme::HINT,
                                Ink::Over => theme::level(Level::Red),
                            };
                            let format = egui::TextFormat::simple(font.clone(), color);
                            line.append(&text, 0.0, format);
                        }
                        ui.add(egui::Label::new(line).truncate());
                        // "Leave alone": never grown, no device proposed on it, on this PC. Not on
                        // a vJoy device that's gone: there's nothing to leave alone.
                        if r.missing {
                            return;
                        }
                        ui.add_space(2.0);
                        let mut on = r.left_alone;
                        let label = RichText::new(w.get("pre_map.leave_alone", &[]));
                        if ui
                            .add_enabled(idle, egui::Checkbox::new(&mut on, label))
                            .on_hover_text(w.get("pre_map.leave_alone_hint", &[]))
                            .changed()
                        {
                            out.push(Command::PreMap(PreMapCommand::LeaveAlone(r.id, on)));
                        }
                    });
            }
        });
        ui.add_space(8.0);
    }
}

/// The vJoy side (DESIGN.md "vJoy control"): while something doesn't fit, what's missing and the two ways to add it;
/// the warning before every change, every time; then what's running and how it went.
fn vjoy_side(
    ui: &mut egui::Ui,
    w: &Words,
    view: &PreMapView,
    warning: &mut bool,
    out: &mut Vec<Command>,
) {
    let red = theme::level(Level::Red);
    let idle = view.busy.is_none();
    if let Some(c) = &view.control {
        ui.add_space(14.0);
        Frame::new()
            .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(Margin::symmetric(16, 14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                for needs in pre_map_form::needs(w, c) {
                    ui.add(egui::Label::new(RichText::new(needs).strong()).wrap());
                }
                if c.has_work() {
                    ui.label(RichText::new(w.get("pre_map.full_size", &[])).color(DARK.faint));
                }
                for line in pre_map_form::too_big(w, c) {
                    ui.add(egui::Label::new(RichText::new(line).color(red)).wrap());
                }
                if !c.has_work() {
                    // Only a device too big: nothing vJoy can do for it.
                    return;
                }
                ui.add_space(4.0);
                if *warning && c.refused.is_none() && idle {
                    warning_ui(ui, w, c, warning, out);
                } else {
                    *warning = false;
                    buttons(ui, w, c, idle, warning, out);
                }
            });
    }
    if let Some(busy) = view.busy {
        ui.add_space(10.0);
        ui.horizontal(|ui| {
            ui.spinner();
            let text = RichText::new(pre_map_form::busy(w, busy)).color(DARK.muted);
            ui.add(egui::Label::new(text).wrap());
        });
    } else if let Some(outcome) = &view.outcome {
        ui.add_space(10.0);
        let (lines, tone) = pre_map_form::outcome(w, outcome);
        let color = match tone {
            Tone::Green => theme::level(Level::Green),
            Tone::Red => red,
            Tone::Orange => theme::level(Level::Orange),
            Tone::Plain => DARK.muted,
        };
        for (i, line) in lines.into_iter().enumerate() {
            let text = if i == 0 {
                RichText::new(line).color(color)
            } else {
                RichText::new(line).color(DARK.faint)
            };
            ui.add(egui::Label::new(text).wrap());
        }
    }
}

/// "Open vJoy's settings" and "Let SideStick do it" (with the UAC shield), and why the latter is grayed.
fn buttons(
    ui: &mut egui::Ui,
    w: &Words,
    c: &VJoyControl,
    idle: bool,
    warning: &mut bool,
    out: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if ui
            .add_enabled(idle, egui::Button::new(w.get("pre_map.open_settings", &[])))
            .on_hover_text(w.get("pre_map.open_settings_hint", &[]))
            .clicked()
        {
            out.push(Command::PreMap(PreMapCommand::VJoySettings));
        }
        let lit = idle && c.refused.is_none();
        if shield_button(ui, lit, w.get("pre_map.let_us", &[]))
            .on_hover_text(w.get("pre_map.let_us_hint", &[]))
            .clicked()
        {
            *warning = true;
        }
    });
    if let Some(why) = pre_map_form::refused(w, c) {
        ui.add(egui::Label::new(RichText::new(why).color(DARK.faint)).wrap());
    }
}

/// The warning before every vJoy change (point 3), in place of the two buttons: Back, or go (the UAC shield).
fn warning_ui(
    ui: &mut egui::Ui,
    w: &Words,
    c: &VJoyControl,
    warning: &mut bool,
    out: &mut Vec<Command>,
) {
    let orange = theme::level(Level::Orange);
    let (title, points, go) = pre_map_form::warning(w, c);
    Frame::new()
        .stroke(Stroke::new(OUTLINE, orange))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.label(RichText::new(title).strong().color(orange));
            ui.add_space(2.0);
            for point in points {
                ui.horizontal_top(|ui| {
                    ui.label(RichText::new("•").color(orange));
                    ui.add(egui::Label::new(point).wrap());
                });
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if shield_button(ui, true, go).clicked() {
                    out.push(Command::PreMap(PreMapCommand::VJoyAdd));
                    *warning = false;
                }
                if ui.button(w.get("pre_map.warn_back", &[])).clicked() {
                    *warning = false;
                }
            });
        });
}

/// A button with Windows' UAC shield before its text: this step asks for admin rights.
pub(crate) fn shield_button(ui: &mut egui::Ui, enabled: bool, text: String) -> egui::Response {
    let button = match crate::shield::texture(ui.ctx()) {
        Some(shield) => egui::Button::image_and_text(
            egui::Image::new(&shield).fit_to_exact_size(egui::vec2(16.0, 16.0)),
            text,
        ),
        None => egui::Button::new(text),
    };
    ui.add_enabled(enabled, button)
}
