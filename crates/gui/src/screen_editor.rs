//! The Screen action's window (DESIGN.md "The Screen action"; sketch `docs/gui/screen-action.html`): the screen as it shows, where
//! it shows, a text or its value, its colors. Its body, in the action editor's frame; its rules are in [`crate::screen_form`].

use std::time::Duration;

use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::Control;
use sidestick_core::led::Color;
use sidestick_core::level::Level;
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::screen::layout::{HEIGHT, layout};
use sidestick_core::screen::{
    Blink, DECIMALS_MOST, DeviceScreen, LINES, NAME_MOST, Screen, ScreenId, ScreenShow, Shows,
    TEXT_MOST,
};
use sidestick_core::stack_edit::StackAt;
use sidestick_core::times::TimeOf;

use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::model::{DeviceView, LiveInputs, SCREENS_PER_ROW, ScreenValue};
use crate::screen_form::{self as form, ScreenState};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

pub const WIDTH: f32 = 620.0;
/// The preview: the screen at twice its size.
const PREVIEW: f32 = 2.0 * HEIGHT;
/// The right side: everything lines up.
const FIELD: f32 = 400.0;
const GAP: f32 = 14.0;

/// What the window reads from the device view.
pub struct ScreenView<'a> {
    pub view: &'a DeviceView,
    pub live: &'a LiveInputs,
    /// Its input in words: "Rz axis".
    pub input: String,
    /// Its stack's own input: a zone's is a button, on its axis.
    pub control: Control,
    pub of: ScreenValue,
    /// The axis now, in device space.
    pub axis: Option<f64>,
}

/// The whole body.
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
) {
    let title = w.get("screen.title", &[("input", &v.input)]);
    ui.label(RichText::new(title).strong());
    ui.add_space(10.0);
    let Some(now) = Screen::of(action).cloned() else {
        return;
    };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(PREVIEW);
            picture(ui, v, outputs, this, &now);
            ui.add_space(4.0);
            faint(
                ui,
                w,
                on_strip(&now, "screen.preview_strip", "screen.preview"),
            );
        });
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.set_width(FIELD);
            show_on(ui, w, v, this, action, state);
            ui.add_space(GAP);
            if let ActionKind::Screen(s) = &mut action.kind {
                shows(ui, w, v, s);
                ui.add_space(GAP);
                looks(ui, w, this, s);
            }
        });
    });
}

/// The words for a strip's part, or a key's.
fn on_strip<'a>(s: &Screen, strip: &'a str, key: &'a str) -> &'a str {
    if form::on_strip(s) { strip } else { key }
}

fn faint(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

/// The screen as it shows: its words where the device draws them, its value now, its colors swapped while a finger is on the key.
fn picture(
    ui: &mut egui::Ui,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &Screen,
) {
    let raw = matches!(s.shows, Shows::Value { raw: true, .. });
    let (number, unit, limits) = form::value_now(v.view, v.live, this.0, v.axis, raw, outputs);
    let show = form::preview(&v.view.screens, this, s, number, &unit, limits);
    let down = (s.on.and_then(DeviceScreen::input)).is_some_and(|i| v.live.buttons.contains(&i));
    let now = Duration::from_secs_f64(ui.input(|i| i.time).max(0.0));
    let blinked = show.blink.is_some_and(|b| {
        let (period, half) = (b.as_millis(), b.as_millis() / 2);
        let left = half - now.as_millis() % half;
        ui.ctx()
            .request_repaint_after(Duration::from_millis(left as u64));
        now.as_millis() % period >= half
    });
    // A strip's part: as high, two thirds as wide.
    let width = if form::on_strip(s) {
        PREVIEW * 2.0 / 3.0
    } else {
        PREVIEW
    };
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, PREVIEW), Sense::hover());
    paint(ui, rect, &show, down || blinked);
}

/// A screen's picture in `rect`, as big as it is.
fn paint(ui: &egui::Ui, rect: Rect, show: &ScreenShow, swapped: bool) {
    let scale = rect.height() / HEIGHT;
    let (mut color, mut background) = (theme::device(show.color), theme::device(show.background));
    if swapped {
        std::mem::swap(&mut color, &mut background);
    }
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, background);
    let font = |size: f32| egui::FontId::proportional(size * scale);
    let measure = |text: &str, size: f32| {
        let galley = painter.layout_no_wrap(text.to_string(), font(size), color);
        galley.size().x / scale
    };
    for words in layout(&show.face, rect.width() / scale, measure) {
        let at = rect.min + Vec2::new(words.x, words.y) * scale;
        painter.text(
            at,
            Align2::CENTER_CENTER,
            &words.text,
            font(words.size),
            color,
        );
    }
    ui.painter().rect_stroke(
        rect,
        CornerRadius::ZERO,
        Stroke::new(OUTLINE * 0.5, DARK.line),
        egui::StrokeKind::Outside,
    );
}

/// "Show on": the field, its device's grid, and under it how to fill it or what else shows there.
fn show_on(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
) {
    let screens = &v.view.screens;
    faint(ui, w, "screen.show_on");
    let Some(on) = Screen::of(action).map(|s| s.on) else {
        return;
    };
    let device = |on: DeviceScreen| {
        let device = v.view.devices.iter().find(|d| d.id == on.device);
        device.map_or_else(|| w.get("screen.device_away", &[]), |d| d.label.clone())
    };
    let input = on.map(|on| form::place(w, &device(on), on.screen));
    let empty = w.get("screen.no_screen", &[]);
    let recording = state.recording;
    let (asked, field) =
        input_field::show_list(ui, w, FIELD, input.as_deref(), &empty, recording, true);
    let mut picked = None;
    egui::Popup::menu(&field)
        .width(field.rect.width())
        .show(|ui| {
            picked = grid(ui, w, v, this, on);
        });
    match asked {
        Some(Asked::Record) => state.record(),
        Some(Asked::Clear) => {
            if let ActionKind::Screen(s) = &mut action.kind {
                s.on = None;
            }
            state.refused = false;
        }
        None => {}
    }
    if let (Some(to), ActionKind::Screen(s)) = (picked, &mut action.kind) {
        s.on = Some(to);
        (state.recording, state.refused) = (false, false);
    }
    ui.add_space(4.0);
    let of = |l: &crate::model::ScreenLine| {
        let what = form::what(w, &l.screen, l.of);
        let from = form::from(w, v.view, l);
        [what, from]
    };
    let mut orange = (state.refused && state.recording).then(|| w.get("screen.refused", &[]));
    let mut says = " ".to_string();
    if state.recording {
        says = w.get("screen.record", &[]);
    } else if let Some(on) = on {
        if let Some(l) = form::hidden(screens, on, this, action) {
            let [what, from] = of(l);
            orange = Some(w.get("screen.hidden", &[("what", &what), ("from", &from)]));
        } else if let Some(l) = form::others(screens, on, this).find(|l| l.input != this.0.input) {
            let [what, from] = of(l);
            says = w.get("screen.also", &[("what", &what), ("from", &from)]);
        }
    }
    input_field::says(ui, &says, orange);
}

/// The devices' screens, each as its rows; a dot on one that already shows something. The one picked.
fn grid(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    on: Option<DeviceScreen>,
) -> Option<DeviceScreen> {
    const CELL: Vec2 = Vec2::new(52.0, 40.0);
    // A strip's part: two thirds as wide, as on the device.
    const PART: Vec2 = Vec2::new(35.0, 40.0);
    let mut picked = None;
    for device in &v.view.screens.devices {
        ui.label(RichText::new(&device.label).color(DARK.faint));
        for row in device.screens.chunks(SCREENS_PER_ROW) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for &screen in row {
                    let here = DeviceScreen {
                        device: device.id,
                        screen,
                    };
                    let used = form::others(&v.view.screens, here, this).next().is_some();
                    let size = if screen.is_strip() { PART } else { CELL };
                    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
                    cell(ui, rect, screen, on == Some(here), r.hovered(), used);
                    let name = form::place(w, &device.label, screen);
                    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand).hint(name);
                    if r.clicked() {
                        picked = Some(here);
                        ui.close();
                    }
                }
            });
        }
        ui.add_space(2.0);
    }
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        dot(ui, rect.center());
        faint(ui, w, "screen.used");
    });
    picked
}

fn dot(ui: &egui::Ui, at: Pos2) {
    ui.painter().circle_filled(at, 3.0, theme::HINT);
}

fn cell(ui: &egui::Ui, rect: Rect, screen: ScreenId, on: bool, hovered: bool, used: bool) {
    let edge = match (on, hovered) {
        (true, _) => Stroke::new(OUTLINE, DARK.text),
        (false, true) => Stroke::new(OUTLINE * 0.5, DARK.muted),
        (false, false) => Stroke::new(OUTLINE * 0.5, DARK.line),
    };
    let round = CornerRadius::same(RADIUS);
    (ui.painter()).rect(rect, round, DARK.panel, edge, egui::StrokeKind::Inside);
    if let Some(n) = screen.number() {
        let font = theme::font(crate::look::TextSize::Body);
        let center = rect.center();
        (ui.painter()).text(center, Align2::CENTER_CENTER, n, font, DARK.text);
    } else {
        // The strip's bar goes through its three parts.
        let bar = Rect::from_center_size(rect.center(), Vec2::new(8.0, rect.height() - 12.0));
        (ui.painter()).rect_filled(bar, CornerRadius::ZERO, DARK.line);
    }
    if used {
        dot(ui, rect.right_top() + Vec2::new(-8.0, 8.0));
    }
}

/// "Its value" or "A text" on what has a value, then its words.
fn shows(ui: &mut egui::Ui, w: &Words, v: &ScreenView, s: &mut Screen) {
    let words_hint = on_strip(s, "screen.words_hint_strip", "screen.words_hint");
    let said = |key: &str| w.get(key, &[]);
    if v.control.reads_as_axis() {
        ui.horizontal(|ui| {
            let kinds = [said("screen.value"), said("screen.text")];
            let at = usize::from(!s.shows.is_value());
            match theme::segmented(ui, &kinds, at) {
                Some(0) => {
                    s.shows = Shows::Value {
                        name: String::new(),
                        raw: false,
                        decimals: 0,
                    }
                }
                Some(_) => s.shows = Shows::Text(String::new()),
                None => {}
            }
            if let (Shows::Value { raw, .. }, ScreenValue::Output) = (&mut s.shows, v.of) {
                ui.add_space(8.0);
                let which = [said("screen.game"), said("screen.where_it_is")];
                ui.push_id("which", |ui| {
                    if let Some(at) = theme::segmented(ui, &which, usize::from(*raw)) {
                        *raw = at == 1;
                    }
                });
            }
        });
        ui.add_space(GAP);
    }
    match &mut s.shows {
        Shows::Text(text) => {
            faint(ui, w, "screen.words");
            let edit = egui::TextEdit::multiline(text)
                .desired_rows(LINES)
                .desired_width(FIELD - 12.0)
                .char_limit(TEXT_MOST);
            if ui.add(edit).changed() && text.lines().count() > LINES {
                *text = text.lines().take(LINES).collect::<Vec<_>>().join("\n");
            }
            ui.add_space(4.0);
            faint(ui, w, words_hint);
        }
        Shows::Value { name, decimals, .. } => {
            let number = matches!(v.control, Control::Number(_));
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    faint(ui, w, "screen.above");
                    let width = if number { 200.0 } else { FIELD - 12.0 };
                    let edit = egui::TextEdit::singleline(name);
                    ui.add(edit.desired_width(width).char_limit(NAME_MOST));
                });
                if number {
                    ui.add_space(8.0);
                    ui.vertical(|ui| {
                        faint(ui, w, "screen.decimals");
                        let all: Vec<_> = (0..=DECIMALS_MOST).map(|n| n.to_string()).collect();
                        if let Some(n) = theme::segmented(ui, &all, usize::from(*decimals)) {
                            *decimals = n as u8;
                        }
                    });
                }
            });
        }
    }
}

/// Its two colors and its blink, then when it shows and, on a strip, for how long.
fn looks(ui: &mut egui::Ui, w: &Words, this: (StackAt, usize), s: &mut Screen) {
    let strip = form::on_strip(s);
    let under = on_strip(s, "screen.under_hint_strip", "screen.under_hint");
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        for (key, color) in [
            ("screen.color", &mut s.color),
            ("screen.background", &mut s.background),
        ] {
            ui.vertical(|ui| {
                faint(ui, w, key);
                ui.push_id(key, |ui| color_button(ui, w, color, under));
            });
        }
        ui.vertical(|ui| {
            faint(ui, w, "screen.blink");
            let all = [None, Some(Blink::Slow), Some(Blink::Fast)];
            let words = ["no", "slow", "fast"].map(|b| w.get(&format!("screen.blinks.{b}"), &[]));
            let at = all.iter().position(|b| *b == s.blink).unwrap_or(0);
            ui.push_id("blink", |ui| {
                if let Some(n) = theme::segmented(ui, &words, at) {
                    s.blink = all[n];
                }
            });
        });
    });
    let pressed = !this.0.input.control.reads_as_axis();
    if !pressed && !strip {
        return;
    }
    ui.add_space(GAP);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 12.0;
        if pressed {
            ui.vertical(|ui| {
                faint(ui, w, "screen.when");
                let held = w.get(form::held_key(this.0.input), &[]);
                let words = [w.get("screen.always", &[]), held];
                ui.push_id("when", |ui| {
                    if let Some(n) = theme::segmented(ui, &words, usize::from(s.held)) {
                        s.held = n == 1;
                    }
                });
            });
        }
        if strip {
            ui.vertical(|ui| {
                faint(ui, w, "screen.stays");
                crate::time_box::show(ui, w, &mut s.stays, TimeOf::Strip);
            });
        }
    });
}

/// A color's button: its swatch and its word, its menu "What's under" (`hint`: what that is) then the LEDs' picker.
fn color_button(ui: &mut egui::Ui, w: &Words, color: &mut Option<Color>, hint: &str) {
    let word = form::color_word(w, *color);
    let r = ui.button(format!("      {word} ▾"));
    let at = Pos2::new(r.rect.left() + 14.0, r.rect.center().y);
    let square = Rect::from_center_size(at, Vec2::splat(12.0));
    let round = CornerRadius::same(3);
    if let Some(c) = *color {
        ui.painter().rect_filled(square, round, theme::device(c));
    }
    let edge = Stroke::new(1.0, DARK.muted);
    (ui.painter()).rect_stroke(square, round, edge, egui::StrokeKind::Inside);
    egui::Popup::menu(&r).show(|ui| {
        let under = ui.selectable_label(color.is_none(), w.get("screen.under_pick", &[]));
        if under.hint(w.get(hint, &[])).clicked() {
            *color = None;
            ui.close();
        }
        ui.add_space(4.0);
        for row in crate::led_canvas::picker() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for c in row {
                    let Some(c) = c else {
                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        continue;
                    };
                    let r = theme::swatch(ui, c, *color == Some(c));
                    if c == Color::OFF {
                        let edge = Stroke::new(1.0, DARK.faint);
                        let round = CornerRadius::same(4);
                        (ui.painter()).rect_stroke(r.rect, round, edge, egui::StrokeKind::Inside);
                    }
                    if r.hint(form::color_word(w, Some(c))).clicked() {
                        *color = Some(c);
                        ui.close();
                    }
                }
            });
        }
    });
}

/// "This key also shows" on a key's own stack ([`form::on_key`]): each a link. The one clicked.
pub fn also_here<'a>(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    lines: &[&'a crate::model::ScreenLine],
) -> Option<&'a crate::model::ScreenLine> {
    let shared = form::two_always(lines);
    let mut to = None;
    ui.set_width(ui.available_width());
    ui.label(RichText::new(w.get("screen.also_here", &[])).color(DARK.text));
    for &l in lines {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let what = form::what(w, &l.screen, l.of);
            let from = form::from(w, view, l);
            let text = w.get("screen.from", &[("what", &what), ("from", &from)]);
            let text = RichText::new(text).color(DARK.muted);
            let r = ui.add(egui::Label::new(text).sense(Sense::click()).truncate());
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hint(w.get("screen.go", &[])).clicked() {
                to = Some(l);
            }
        });
    }
    if shared {
        let text = w.get("screen.shared", &[]);
        ui.add(theme::Signed::new(Level::Orange, text).wrap());
    }
    to
}
