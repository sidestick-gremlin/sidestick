//! "Look" in a Screen's window (DESIGN.md "The Screen action", point 11; sketch `docs/gui/screen-looks.html`): a row of live pictures of the
//! user's own key, a click picks one, and under it what there's to set on the one picked. Its rules: [`crate::screen_looks`].

use eframe::egui::{self, CornerRadius, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::Control;
use sidestick_core::led::KeyPart;
use sidestick_core::level::Level;
use sidestick_core::profile::Action;
use sidestick_core::screen::{DECIMALS_MOST, Icon, Screen, Shows, Turned, ValueLook};
use sidestick_core::stack_edit::StackAt;

use crate::i18n::Words;
use crate::key_lights as lights;
use crate::model::ScreenValue;
use crate::screen_editor::{ScreenView, faint, picture};
use crate::screen_form::{self as form, ScreenState};
use crate::screen_looks::{self as looks, EndsNote, Pick};
use crate::screen_picture;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

/// A look's picture, and its word under it.
const PICTURE: f32 = 66.0;
const WORD: f32 = 20.0;
const GAP: f32 = 8.0;
/// How high a line of settings is: as a choice.
const LINE: f32 = 27.0;
/// An icon of the list, and how many on a line.
const CELL: f32 = 38.0;
const ACROSS: usize = 8;

pub fn show(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &mut Screen,
    state: &mut ScreenState,
) {
    let knob = state.raw(v.view, this.0.input);
    let offered = looks::offered(v.control, form::on_strip(s), v.amount.is_some());
    // A button on a strip's part: a text, nothing to pick.
    if offered.len() > 1 {
        faint(ui, w, "screen.look");
        ui.add_space(2.0);
        let stacks = KeyPart::ALL.map(|p| lights::stacked(v.view, s, this, false, None, p));
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for pick in offered {
                let mut with = s.clone();
                with.shows = state.aside.with(s, pick, knob);
                let (rect, r) =
                    ui.allocate_exact_size(Vec2::new(PICTURE, PICTURE + WORD), Sense::click());
                let place = Rect::from_min_size(rect.min, Vec2::splat(PICTURE));
                picture(ui, place, v, outputs, this, &with, false, &stacks);
                let on = Pick::of(&s.shows) == pick;
                if on || r.hovered() {
                    let edge = if on { theme::HINT } else { DARK.muted };
                    let edge = Stroke::new(OUTLINE, edge);
                    let round = CornerRadius::same(2);
                    let out = egui::StrokeKind::Outside;
                    (ui.painter()).rect_stroke(place.expand(1.0), round, edge, out);
                }
                let ink = if on { DARK.text } else { DARK.faint };
                (ui.painter()).text(
                    rect.center_bottom(),
                    egui::Align2::CENTER_BOTTOM,
                    w.get(pick.key(), &[]),
                    theme::font(crate::look::TextSize::Small),
                    ink,
                );
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    picked = Some(pick);
                }
            }
        });
        if let Some(pick) = picked {
            state.aside.pick(s, pick, knob);
        }
        ui.add_space(10.0);
    }
    if settings(ui, w, v, s, state, knob) {
        ui.add_space(10.0);
    }
}

/// What the look picked has to set. False: nothing, no line taken.
fn settings(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    s: &mut Screen,
    state: &mut ScreenState,
    knob: bool,
) -> bool {
    let number = matches!(v.control, Control::Number(_)) && v.amount.is_none();
    let (raw, decimals, look, ends) = match &mut s.shows {
        Shows::Text(_) | Shows::Picture { .. } => return false,
        Shows::Icon { icon, .. } => {
            icon_button(ui, w, icon, &mut state.icon_find);
            return true;
        }
        Shows::Value {
            raw,
            decimals,
            look,
            ends,
            ..
        } => (raw, decimals, look, ends),
    };
    let output = v.of == ScreenValue::Output && v.amount.is_none() && !knob;
    let dial = matches!(look, ValueLook::Dial(_));
    if !(output || number || dial) {
        return false;
    }
    line(ui, |ui| {
        if let ValueLook::Dial(turned) = look {
            faint(ui, w, "screen.turned");
            let arrows = ["↑", "→", "↓", "←"].map(String::from);
            let at = Turned::ALL.iter().position(|t| t == turned).unwrap_or(0);
            ui.push_id("turned", |ui| {
                if let Some(n) = theme::segmented(ui, &arrows, at) {
                    *turned = Turned::ALL[n];
                }
            });
            ui.add_space(GAP);
        }
        if output {
            let which = ["screen.game", "screen.where_it_is"].map(|k| w.get(k, &[]));
            ui.push_id("which", |ui| {
                if let Some(at) = theme::segmented(ui, &which, usize::from(*raw)) {
                    *raw = at == 1;
                }
            });
        }
        if number {
            faint(ui, w, "screen.decimals");
            let all: Vec<_> = (0..=DECIMALS_MOST).map(|n| n.to_string()).collect();
            ui.push_id("decimals", |ui| {
                if let Some(n) = theme::segmented(ui, &all, usize::from(*decimals)) {
                    *decimals = n as u8;
                }
            });
        }
    });
    if number && *look != ValueLook::Number {
        ui.add_space(6.0);
        let fields = &mut state.ends;
        fields.follow(*ends);
        let mut changed = false;
        line(ui, |ui| {
            for (key, text) in [
                ("screen.ends_from", &mut fields.from),
                ("screen.ends_to", &mut fields.to),
            ] {
                faint(ui, w, key);
                let edit = egui::TextEdit::singleline(text).desired_width(64.0);
                changed |= ui.push_id(key, |ui| ui.add(edit)).inner.changed();
            }
            ui.label(RichText::new(v.unit()).color(DARK.faint));
        });
        let (read, note) = fields.read();
        if let Some(read) = read.filter(|_| changed) {
            *ends = read;
        }
        let empty = match look {
            ValueLook::Graph => "screen.ends_fits",
            _ => "screen.ends_grows",
        };
        // Always a line: nothing under it jumps as one is typed.
        let (says, ink) = match note {
            Some(n @ (EndsNote::Bad | EndsNote::Order)) => {
                (w.get(n.key(), &[]), theme::level(Level::Orange))
            }
            Some(n) => (w.get(n.key(), &[]), DARK.faint),
            None if ends.is_empty() => (w.get(empty, &[]), DARK.faint),
            None => (" ".into(), DARK.faint),
        };
        ui.label(RichText::new(says).color(ink));
    }
    true
}

/// A line of settings, its words level with its fields.
fn line(ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) {
    let size = Vec2::new(ui.available_width(), LINE);
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(size, layout, |ui| {
        ui.spacing_mut().item_spacing.x = GAP;
        body(ui);
    });
}

/// The icon picked; a click opens them all, found by their words.
fn icon_button(ui: &mut egui::Ui, w: &Words, icon: &mut Icon, find: &mut String) {
    let text = format!("{}  ▾", looks::icon_words(w, icon.name()));
    let button = ui.button(text);
    let shown = egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(CELL * ACROSS as f32)
        .show(|ui| {
            ui.set_width(CELL * ACROSS as f32);
            let hint = RichText::new(w.get("screen.icon_find", &[])).color(DARK.faint);
            let edit = egui::TextEdit::singleline(find).hint_text(hint);
            let edit = ui.add(edit.desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            ui.add_space(6.0);
            let found = looks::found(w, find);
            if found.is_empty() {
                faint(ui, w, "screen.light_none");
            }
            let mut picked = None;
            for line in found.chunks(ACROSS) {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for &name in line {
                        if cell(ui, w, name, icon.name() == name) {
                            picked = name.parse().ok();
                        }
                    }
                });
            }
            if let Some(name) = picked {
                *icon = name;
                ui.close();
            }
        });
    if shown.is_none() {
        find.clear();
    }
}

/// One icon of the list. True: clicked.
fn cell(ui: &mut egui::Ui, w: &Words, name: &'static str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    let back = match r.hovered() {
        true => ui.visuals().widgets.hovered.weak_bg_fill,
        false => ui.visuals().window_fill,
    };
    let round = CornerRadius::same(RADIUS);
    ui.painter().rect_filled(rect.shrink(1.0), round, back);
    screen_picture::icon(ui, rect.shrink(7.0), name, DARK.text, back);
    if on {
        let edge = Stroke::new(OUTLINE, theme::HINT);
        let inside = egui::StrokeKind::Inside;
        (ui.painter()).rect_stroke(rect.shrink(1.0), round, edge, inside);
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.hint(looks::icon_words(w, name)).clicked()
}
