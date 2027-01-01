//! "Look" in a Screen's window (DESIGN.md "The Screen action", point 11; sketch `docs/gui/screen-looks.html`): a row of live pictures of the
//! user's own key, a click picks one, and under it what there's to set on the one picked. Its rules: [`crate::screen_looks`].

use eframe::egui::{self, CornerRadius, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::Control;
use sidestick_core::led::KeyPart;
use sidestick_core::level::Level;
use sidestick_core::profile::Action;
use sidestick_core::screen::{DECIMALS_MOST, Icon, OwnPicture, Screen, Shows, Turned, ValueLook};
use sidestick_core::stack_edit::StackAt;

use crate::i18n::Words;
use crate::key_lights as lights;
use crate::model::{Command, PictureLine, PictureTrouble, Pictures, ScreenValue};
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
/// The list's height before it scrolls.
const HIGH: f32 = 380.0;

#[allow(clippy::too_many_arguments)]
pub fn show(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &mut Screen,
    state: &mut ScreenState,
    out: &mut Vec<Command>,
) {
    state.asked.hear(s, &v.view.pictures.added);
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
    if settings(ui, w, v, s, state, knob, out) {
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
    out: &mut Vec<Command>,
) -> bool {
    if Pick::of(&s.shows) == Pick::Icon {
        icons(ui, w, v, s, state, out);
        return true;
    }
    let number = matches!(v.control, Control::Number(_)) && v.amount.is_none();
    let (raw, decimals, look, ends) = match &mut s.shows {
        Shows::Text(_) | Shows::Icon { .. } | Shows::Picture { .. } => return false,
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

/// The icon or the pictures picked, each a list to click; under them what's wrong with them.
fn icons(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    s: &mut Screen,
    state: &mut ScreenState,
    out: &mut Vec<Command>,
) {
    let pictures = &v.view.pictures;
    let mut open = false;
    let mut picked = None;
    line(ui, |ui| {
        let now = match &s.shows {
            Shows::Icon { icon, .. } => looks::icon_words(w, icon.name()),
            _ => s.shows.pictures().next().map_or("", |p| p.words()).into(),
        };
        let now = format!("{now}  ▾");
        let first = ui.push_id("first", |ui| {
            list(ui, w, now, pictures, &s.shows, false, &mut state.icon_find)
        });
        open |= first.inner.0;
        picked = first.inner.1.map(|p| (false, p));
        // Another picture for the second text, when it has one.
        let Shows::Picture { second, .. } = &s.shows else {
            return;
        };
        if s.again.is_none() {
            return;
        }
        let now = match second {
            Some(p) => format!("{}  ▾", p.words()),
            None => w.get("screen.picture_second", &[]),
        };
        let other = ui.push_id("second", |ui| {
            list(ui, w, now, pictures, &s.shows, true, &mut state.icon_find)
        });
        open |= other.inner.0;
        picked = picked.take().or(other.inner.1.map(|p| (true, p)));
        if second.is_some() {
            let off = ui.small_button("✕");
            if off.hint(w.get("screen.picture_same", &[])).clicked() {
                picked = Some((true, Picked::Same));
            }
        }
    });
    if !open {
        state.icon_find.clear();
    }
    let trouble = state.asked.trouble.as_ref().map(|t| match t {
        PictureTrouble::TooBig => w.get("screen.picture_too_big", &[]),
        PictureTrouble::NotAPicture => w.get("screen.picture_not", &[]),
        PictureTrouble::Failed(why) => w.get("screen.picture_failed", &[("why", why)]),
    });
    let gone = (s
        .shows
        .pictures()
        .filter(|p| !sidestick_draw::pictures::have(p)))
    .map(|p| w.get("screen.picture_gone", &[("name", p.words())]));
    for says in trouble.into_iter().chain(gone) {
        ui.label(RichText::new(says).color(theme::level(Level::Orange)));
    }
    let Some((second, picked)) = picked else {
        return;
    };
    state.asked.trouble = None;
    match picked {
        Picked::Icon(icon) => looks::set_icon(s, icon),
        Picked::Own(picture) => looks::set_picture(s, second, &picture),
        Picked::Same => {
            if let Shows::Picture { second, .. } = &mut s.shows {
                *second = None;
            }
        }
        Picked::File => {
            state.asked.ask(second, &pictures.added);
            out.push(Command::AddPicture);
        }
        Picked::Remove(picture) => out.push(Command::RemovePicture(picture)),
    }
}

/// What a click in the icons' list says.
enum Picked {
    Icon(Icon),
    Own(OwnPicture),
    /// "A picture of yours…".
    File,
    /// A picture's ×: off the list.
    Remove(OwnPicture),
    /// The second's ✕: the first one for both.
    Same,
}

/// A button that opens the list: a file to add, the user's own pictures, then the ready-made ones (not for the `second` text alone), found by
/// their words. Whether it's open, and what was clicked.
fn list(
    ui: &mut egui::Ui,
    w: &Words,
    says: String,
    pictures: &Pictures,
    shows: &Shows,
    second: bool,
    find: &mut String,
) -> (bool, Option<Picked>) {
    let button = ui.button(says);
    let mut picked = None;
    let wide = CELL * ACROSS as f32;
    let shown = egui::Popup::menu(&button)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .width(wide)
        .show(|ui| {
            ui.set_width(wide);
            let add = ui.button(w.get("screen.picture_add", &[]));
            if add.hint(w.get("screen.picture_add_hint", &[])).clicked() {
                picked = Some(Picked::File);
            }
            ui.add_space(4.0);
            let hint = RichText::new(w.get("screen.icon_find", &[])).color(DARK.faint);
            let edit = egui::TextEdit::singleline(find).hint_text(hint);
            let edit = ui.add(edit.desired_width(f32::INFINITY));
            if ui.memory(|m| m.focused().is_none()) {
                edit.request_focus();
            }
            ui.add_space(6.0);
            let own = looks::own_found(&pictures.lines, find);
            let ready = if second {
                Vec::new()
            } else {
                looks::found(w, find)
            };
            if own.is_empty() && ready.is_empty() && !find.trim().is_empty() {
                faint(ui, w, "screen.light_none");
            }
            (egui::ScrollArea::vertical().max_height(HIGH)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                for line in own.chunks(ACROSS) {
                    ui.horizontal(|ui| {
                        for l in line {
                            picked = own_cell(ui, w, l, shows, second).or(picked.take());
                        }
                    });
                }
                if !own.is_empty() && !ready.is_empty() {
                    ui.add_space(5.0);
                    ui.separator();
                    ui.add_space(5.0);
                }
                let now = match shows {
                    Shows::Icon { icon, .. } => icon.name(),
                    _ => "",
                };
                for line in ready.chunks(ACROSS) {
                    ui.horizontal(|ui| {
                        for &name in line {
                            if cell(ui, w, name, now == name) {
                                picked = name.parse().ok().map(Picked::Icon);
                            }
                        }
                    });
                }
            });
            // One taken off: the list stays, to go on.
            if picked.is_some() && !matches!(picked, Some(Picked::Remove(_))) {
                ui.close();
            }
        });
    (shown.is_some(), picked)
}

/// One picture of the user's own; pointed at, its × when no profile shows it.
fn own_cell(
    ui: &mut egui::Ui,
    w: &Words,
    line: &PictureLine,
    shows: &Shows,
    second: bool,
) -> Option<Picked> {
    let picture = &line.picture;
    let same = |p: &OwnPicture| p.mark() == picture.mark();
    let on = shows.pictures().nth(usize::from(second)).is_some_and(same);
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    let over = ui.rect_contains_pointer(rect);
    let back = behind(ui, rect, over);
    screen_picture::own(ui, rect.shrink(4.0), picture, back);
    if on {
        outlined(ui, rect);
    }
    // The ones on this key aren't saved yet: in use as well.
    let free = line.used.is_empty() && !shows.pictures().any(same);
    if over && free {
        let corner =
            Rect::from_min_size(rect.right_top() - Vec2::new(17.0, -1.0), Vec2::splat(16.0));
        let id = r.id.with("remove");
        let off = ui.interact(corner, id, Sense::click());
        let ink = if off.hovered() { DARK.text } else { DARK.muted };
        ui.painter()
            .rect_filled(corner, CornerRadius::same(RADIUS), back);
        let font = theme::font(crate::look::TextSize::Small);
        (ui.painter()).text(corner.center(), egui::Align2::CENTER_CENTER, "✕", font, ink);
        let off = off.on_hover_cursor(egui::CursorIcon::PointingHand);
        if off.hint(w.get("screen.picture_remove", &[])).clicked() {
            return Some(Picked::Remove(picture.clone()));
        }
    }
    let says = match line.used.is_empty() {
        true => picture.words().to_string(),
        false => {
            let profiles = line.used.join(", ");
            let what = [("name", picture.words()), ("profiles", &profiles)];
            w.get("screen.picture_used", &what)
        }
    };
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    (r.hint(says).clicked()).then(|| Picked::Own(picture.clone()))
}

/// What's behind a picture of the list.
fn behind(ui: &egui::Ui, rect: Rect, over: bool) -> egui::Color32 {
    let back = match over {
        true => ui.visuals().widgets.hovered.weak_bg_fill,
        false => ui.visuals().window_fill,
    };
    let round = CornerRadius::same(RADIUS);
    ui.painter().rect_filled(rect.shrink(1.0), round, back);
    back
}

/// The one picked.
fn outlined(ui: &egui::Ui, rect: Rect) {
    let edge = Stroke::new(OUTLINE, theme::HINT);
    let (round, inside) = (CornerRadius::same(RADIUS), egui::StrokeKind::Inside);
    (ui.painter()).rect_stroke(rect.shrink(1.0), round, edge, inside);
}

/// One icon of the list. True: clicked.
fn cell(ui: &mut egui::Ui, w: &Words, name: &'static str, on: bool) -> bool {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(CELL), Sense::click());
    let back = behind(ui, rect, r.hovered());
    screen_picture::icon(ui, rect.shrink(7.0), name, DARK.text, back);
    if on {
        outlined(ui, rect);
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.hint(looks::icon_words(w, name)).clicked()
}
