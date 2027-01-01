//! The Screen action's window (DESIGN.md "The Screen action"; sketch `docs/gui/screen-looks.html`): where it shows, its look ([`crate::screen_looks_ui`]), a
//! text or its value and a second text, each under a picture of the key; beside them what lights each part of it, a strip's color; the LED
//! editors over it. Its body, in the action editor's frame; its rules are in [`crate::screen_form`] and [`crate::key_lights`].

use std::time::Duration;

use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::led::{Color, DeviceLed, KeyPart, LedState};
use sidestick_core::level::Level;
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::screen::{
    DeviceScreen, Face, LINES, NAME_MOST, Screen, ScreenId, ScreenShow, Shows, Source, TEXT_MOST,
};
use sidestick_core::stack_edit::StackAt;
use sidestick_core::times::TimeOf;
use sidestick_draw::{Columns, KeyLight, Look};

use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::key_lights::{self as lights, Answer, LightAt, LightsState, Note, Refused as Refusal};
use crate::led_action_editor::{LedEditState, LedView};
use crate::model::{Command, DeviceView, KeyLit, LiveInputs, SCREENS_PER_ROW, ScreenValue};
use crate::saturation_form::Amount;
use crate::screen_form::{self as form, Refused, ScreenState};
use crate::screen_looks::{self, Pick};
use crate::screen_looks_ui;
use crate::screen_picture;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

pub const WIDTH: f32 = 620.0;
/// The picture over each text: big enough to judge the words on their color.
const PICTURE: f32 = 130.0;
const GAP: f32 = 16.0;
/// What's beside the pictures: the lights' lists, a strip's color.
const LISTS: f32 = WIDTH - PICTURE - GAP;
/// The picture beside an LED editor's title.
const SMALL: f32 = 90.0;
/// A light's line in a list, and its colors.
const ROW: f32 = 27.0;
const SWATCH: f32 = 14.0;
/// The lists' height before they scroll.
const LISTS_HIGH: f32 = 460.0;

/// What the window reads from the device view.
#[derive(Clone)]
pub struct ScreenView<'a> {
    pub view: &'a DeviceView,
    pub live: &'a LiveInputs,
    /// Its input in words: "Rz axis".
    pub input: String,
    /// The stack it's in.
    pub stack: StackAt,
    /// Its stack's own input: a zone's is a button, on its axis.
    pub control: Control,
    pub of: ScreenValue,
    /// The axis now, in device space.
    pub axis: Option<f64>,
    /// A saturation's or a trim's own: what it says now, its input's value aside.
    pub amount: Option<Amount>,
    /// Its value's last seconds, a graph's.
    pub past: Option<Columns>,
}

impl<'a> ScreenView<'a> {
    /// With the past the window has kept.
    pub fn since(&self, state: &ScreenState) -> Self {
        Self {
            past: state.trace.columns(),
            ..self.clone()
        }
    }

    /// The unit of a game's number, after most numbers. Empty: none.
    pub fn unit(&self) -> &'a str {
        let line = crate::game_lines::find(&self.view.games, self.stack.input);
        (line.and_then(|g| g.unit.as_ref())).map_or("", |u| u.many.as_str())
    }
}

/// The picture beside "Show on" in a saturation's or a trim's window.
const OWN: f32 = 90.0;

/// The "Screen" part of a saturation's or a trim's window (DESIGN.md "A built-in screen"): the key that shows the real amount, a live
/// picture of it and "Name and lights…". `same`: that its preset's other axes show there too.
pub fn built_in(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    same: Option<String>,
) {
    if v.view.screens.devices.is_empty() && Screen::of(action).is_none() {
        return;
    }
    hear(ui.ctx(), v, &[], this, action, state);
    let v = &v.since(state);
    ui.add_space(10.0);
    ui.separator();
    ui.add_space(6.0);
    ui.label(RichText::new(w.get("screen.name", &[])).strong());
    ui.add_space(4.0);
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let (place, _) = ui.allocate_exact_size(Vec2::splat(OWN), Sense::hover());
        match Screen::of(action) {
            Some(s) => {
                let stacks = KeyPart::ALL.map(|p| lights::stacked(v.view, s, this, false, None, p));
                picture(ui, place, v, &[], this, s, false, &stacks);
            }
            None => {
                let corners = [
                    place.left_top(),
                    place.right_top(),
                    place.right_bottom(),
                    place.left_bottom(),
                    place.left_top(),
                ];
                let edge = Stroke::new(OUTLINE * 0.5, DARK.line);
                (ui.painter()).extend(egui::Shape::dashed_line(&corners, edge, 4.0, 4.0));
            }
        }
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            let rest = match Screen::of(action) {
                Some(_) => same.unwrap_or_else(|| " ".into()),
                None => match &action.kind {
                    ActionKind::Trim(_) => w.get("trim.screen_none", &[]),
                    _ => w.get("saturation.screen_none", &[]),
                },
            };
            show_on(ui, w, v, this, action, state, WIDTH - OWN - GAP, Some(rest));
            ui.add_space(4.0);
            if Screen::of(action).is_some() && ui.button(w.get("screen.name_lights", &[])).clicked()
            {
                (state.window, state.fresh, state.recording) = (true, true, false);
            }
        });
    });
}

/// "Name and lights…" of a saturation's or a trim's own screen, over its window: the Screen's own, with nothing to pick of what it
/// shows. Changes apply at once.
#[allow(clippy::too_many_arguments)]
pub fn name_window(
    ctx: &egui::Context,
    w: &Words,
    v: &ScreenView,
    title: &str,
    same: Option<String>,
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    out: &mut Vec<Command>,
) {
    if Screen::of(action).is_none() {
        // Its key taken off by an undo.
        state.window = false;
        return;
    }
    let v = &v.since(state);
    let fresh = std::mem::take(&mut state.fresh);
    let busy = state.light.is_some() || state.lights.busy();
    let done = framed(ctx, "screen-name", WIDTH, busy, fresh, |ui| {
        ui.label(RichText::new(title).strong());
        if let Some(same) = same {
            ui.label(RichText::new(same).color(DARK.muted));
        }
        ui.add_space(12.0);
        if let Some(s) = action.kind.screen_mut() {
            screen_looks_ui::show(ui, w, v, &[], this, s, state, out);
        }
        pictures_and_lights(ui, w, v, &[], this, action, state, out);
        ui.add_space(10.0);
        ui.separator();
        let right = egui::Layout::right_to_left(egui::Align::Center);
        (ui.with_layout(right, |ui| {
            ui.button(w.get("device.editor.done", &[])).clicked()
        }))
        .inner
    });
    if done || state.go.is_some() {
        state.window = false;
    }
}

/// The whole body. `this`: where the view has the Screen.
#[allow(clippy::too_many_arguments)]
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    out: &mut Vec<Command>,
) {
    let title = w.get("screen.title", &[("input", &v.input)]);
    ui.label(RichText::new(title).strong());
    ui.add_space(12.0);
    if Screen::of(action).is_none() {
        return;
    }
    hear(ui.ctx(), v, outputs, this, action, state);
    let v = &v.since(state);
    show_on(ui, w, v, this, action, state, WIDTH, None);
    ui.add_space(4.0);
    if let ActionKind::Screen(s) = &mut action.kind {
        screen_looks_ui::show(ui, w, v, outputs, this, s, state, out);
    }
    pictures_and_lights(ui, w, v, outputs, this, action, state, out);
}

/// The value now, for a graph: its last seconds are kept as long as the window is open, whatever the look.
fn hear(
    ctx: &egui::Context,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &Action,
    state: &mut ScreenState,
) {
    let now = now(ctx);
    let show = Screen::of(action)
        .filter(|_| v.control.reads_as_axis() || v.amount.is_some())
        .map(|s| {
            let mut graph = s.clone();
            graph.shows = state
                .aside
                .with(s, Pick::Graph, state.raw(v.view, this.0.input));
            show_now(v, outputs, this, &graph, false)
        });
    state.trace.hear(show.as_ref(), now);
    if let Some(at) = state.trace.wake(now) {
        ctx.request_repaint_after(at.saturating_sub(now));
    }
}

/// Its pictures and their words, beside them what lights each part of the key, or a strip's color.
#[allow(clippy::too_many_arguments)]
fn pictures_and_lights(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    out: &mut Vec<Command>,
) {
    let mut lists = Lists::default();
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_width(PICTURE);
            if let Some(s) = action.kind.screen_mut() {
                pictures(ui, w, v, outputs, this, s, state, &mut lists);
            }
        });
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_width(LISTS);
            match action.kind.screen_mut() {
                Some(s) if form::on_strip(s) => strip(ui, w, s),
                Some(s) if s.key_light().is_none() => {
                    faint(ui, w, "screen.led_no_key");
                }
                _ => {
                    (egui::ScrollArea::vertical().max_height(LISTS_HIGH))
                        .show(ui, |ui| lights(ui, w, v, this, action, state, lists, out));
                }
            }
        });
    });
}

pub fn faint(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

/// What the pictures said this frame, for the lists beside them.
#[derive(Default)]
struct Lists {
    /// A part pointed at.
    hot: Option<KeyPart>,
    /// A part clicked, on the second text's picture or the first's.
    clicked: Option<(KeyPart, bool)>,
}

/// A picture per text, its words under it.
#[allow(clippy::too_many_arguments)]
fn pictures(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &mut Screen,
    state: &mut ScreenState,
    lists: &mut Lists,
) {
    one_picture(ui, v, outputs, this, s, false, state, lists);
    first_words(ui, w, s);
    if !form::has_again(v.control) {
        return;
    }
    ui.add_space(8.0);
    let mut on = s.again.is_some();
    if (ui.checkbox(&mut on, w.get(form::again_word(this.0), &[]))).changed() {
        let link = s.light.preset.as_ref();
        let preset = link.and_then(|l| v.view.led_presets.iter().find(|p| l.is(&p.preset)));
        state.set_again(s, on, preset.map(|p| &p.preset));
    }
    if s.again.is_some() {
        ui.add_space(4.0);
        one_picture(ui, v, outputs, this, s, true, state, lists);
        if let Some(text) = &mut s.again {
            let same = w.get("screen.the_same", &[]);
            let drawn = matches!(s.shows, Shows::Icon { .. } | Shows::Picture { .. });
            ui.push_id("again", |ui| match drawn {
                true => one_line(ui, text, same),
                false => words(ui, text, same),
            });
        }
    }
}

/// A text's picture: its part pointed at lights its list's name, a click opens what lights it.
#[allow(clippy::too_many_arguments)]
fn one_picture(
    ui: &mut egui::Ui,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &Screen,
    second: bool,
    state: &ScreenState,
    lists: &mut Lists,
) {
    let (place, r) = ui.allocate_exact_size(Vec2::splat(PICTURE), Sense::click());
    let pointed = state.lights.pointed;
    let stacks = KeyPart::ALL.map(|p| lights::stacked(v.view, s, this, second, pointed, p));
    picture(ui, place, v, outputs, this, s, second, &stacks);
    if let Some(at) = r.hover_pos().filter(|_| s.key_light().is_some()) {
        let at = (at - place.min) / PICTURE;
        let part = lights::part_at(s, at.x, at.y);
        lists.hot = Some(part);
        if r.clicked() {
            lists.clicked = Some((part, second));
        }
        r.on_hover_cursor(egui::CursorIcon::PointingHand);
    }
    ui.add_space(4.0);
}

/// The screen as it shows in `place`: its words where the device draws them, its value now, on its lights (`stacks`: a part each, the one
/// on top first).
#[allow(clippy::too_many_arguments)]
pub fn picture(
    ui: &mut egui::Ui,
    place: Rect,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &Screen,
    second: bool,
    stacks: &[Vec<LedState>; 3],
) {
    let show = show_now(v, outputs, this, s, second);
    // A strip's part: as high, two thirds as wide.
    let rect = match form::on_strip(s) {
        true => {
            let size = Vec2::new(place.height() * 2.0 / 3.0, place.height());
            Rect::from_center_size(place.center(), size)
        }
        false => place,
    };
    // A blink blinks, its other half what's under.
    let now = now(ui.ctx());
    let [background, data, ring] = stacks.each_ref().map(|stack| {
        let (color, next) = lights::color(stack, now);
        if let Some(next) = next {
            ui.request_repaint_after(next.saturating_sub(now));
        }
        color
    });
    let light = KeyLight {
        background,
        data,
        ring,
    };
    let mut look = Look::of(&show, light);
    if s.shows.is_graph() {
        look.trace = v.past.clone();
    }
    screen_picture::paint(ui, rect, look);
}

/// What the screen says now, its `second` text or its first.
fn show_now(
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &Screen,
    second: bool,
) -> ScreenShow {
    // What it's of, as the engine's.
    let StackAt { mode, input, .. } = this.0;
    let raw = matches!(s.shows, Shows::Value { raw: true, .. });
    let source = match v.of {
        _ if v.amount.is_some() => Source::Made(mode, input, None),
        ScreenValue::Output if !raw => Source::Made(mode, input, None),
        ScreenValue::Amount(of) => Source::Made(mode, input, Some(of)),
        _ => Source::Input(input),
    };
    match v.amount {
        Some(a) => {
            let max = i64::from(a.max);
            let limits = Some((-max, max));
            let mut show = form::preview(s, second, source, Some(a.now), "%", limits, a.decimals);
            if let Face::Value { plus, .. } = &mut show.face {
                *plus = true;
            }
            show
        }
        None => {
            let (number, unit, limits) =
                form::value_now(v.view, v.live, this.0, v.axis, raw, outputs);
            let clicks = form::click_decimals(v.view, this.0.input, raw, outputs);
            let mut show = form::preview(s, second, source, number, &unit, limits, clicks);
            if let Face::Value {
                look,
                marks,
                decimals,
                ..
            } = &mut show.face
                && look.has_marks()
            {
                *marks = screen_looks::marks(v.view, this.0, v.of, raw, *decimals);
            }
            show
        }
    }
}

fn now(ctx: &egui::Context) -> Duration {
    Duration::from_secs_f64(ctx.input(|i| i.time).max(0.0))
}

/// "Show on": the field, `width` wide, its device's grid, and under it how to fill it, who has the key picked or what else shows there.
/// `rest`: on a saturation's or a trim's, which may have none, what it says with nothing of that.
#[allow(clippy::too_many_arguments)]
fn show_on(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    width: f32,
    rest: Option<String>,
) {
    let screens = &v.view.screens;
    faint(ui, w, "screen.show_on");
    let on = Screen::of(action).and_then(|s| s.on);
    let place = |on: DeviceScreen| {
        let device = v.view.devices.iter().find(|d| d.id == on.device);
        let device = device.map_or_else(|| w.get("screen.device_away", &[]), |d| d.label.clone());
        form::place(w, &device, on.screen)
    };
    let input = on.map(place);
    let empty = match rest {
        Some(_) => w.get("input_field.empty", &[]),
        None => w.get("screen.no_screen", &[]),
    };
    let recording = state.recording;
    let (asked, field) =
        input_field::show_list(ui, w, width, input.as_deref(), &empty, recording, true);
    let mut picked = None;
    egui::Popup::menu(&field)
        .width(field.rect.width())
        .show(|ui| {
            picked = grid(ui, w, v, this, on);
        });
    match asked {
        Some(Asked::Record) => state.record(),
        Some(Asked::Clear) => state.clear(action),
        None => {}
    }
    if let Some(to) = picked {
        state.pick(screens, this, to, action);
    }
    ui.add_space(4.0);
    let of = |l: &crate::model::ScreenLine| {
        let what = form::what(w, &l.screen, l.of);
        let from = form::from(w, v.view, &l.from, l.input);
        [what, from]
    };
    // One made by hand or imported on a key another has: one hides the other (G27).
    let hidden = (on.and_then(|on| form::taken(screens, on, this)))
        .filter(|_| action.enabled)
        .map(|l| (l, "screen.hidden", on));
    let taken = match state.refused {
        Some(Refused::Taken(to)) => {
            form::taken(screens, to, this).map(|l| (l, "screen.taken", Some(to)))
        }
        _ => None,
    };
    if let Some((l, key, at)) = taken.or(hidden) {
        let [what, from] = of(l);
        let place = at.map(place).unwrap_or_default();
        let text = w.get(key, &[("place", &place), ("what", &what), ("from", &from)]);
        input_field::says(ui, "", Some(text));
        if ui.link(w.get("screen.go", &[])).clicked() {
            state.go = Some((l.mode, l.place));
        }
        if !state.recording {
            return;
        }
    }
    let mut orange = None;
    let mut says = rest.unwrap_or_else(|| " ".to_string());
    if state.recording {
        says = w.get("screen.record", &[]);
        orange = (state.refused == Some(Refused::NoScreen)).then(|| w.get("screen.refused", &[]));
    } else if let Some(l) =
        on.and_then(|on| form::others(screens, on, this).find(|l| l.input != this.0.input))
    {
        let [what, from] = of(l);
        says = w.get("screen.also", &[("what", &what), ("from", &from)]);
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
                    let taken =
                        on != Some(here) && form::taken(&v.view.screens, here, this).is_some();
                    let size = if screen.is_strip() { PART } else { CELL };
                    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
                    let edge = match (on == Some(here), r.hovered()) {
                        (true, _) => Stroke::new(OUTLINE, DARK.text),
                        (false, true) => Stroke::new(OUTLINE * 0.5, DARK.muted),
                        (false, false) => Stroke::new(OUTLINE * 0.5, DARK.line),
                    };
                    cell(ui, rect, screen, edge, used, taken);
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

/// One of the grid's screens. `taken`: another has it in this mode, its number grayed.
fn cell(ui: &egui::Ui, rect: Rect, screen: ScreenId, edge: Stroke, used: bool, taken: bool) {
    let round = CornerRadius::same(RADIUS);
    (ui.painter()).rect(rect, round, DARK.panel, edge, egui::StrokeKind::Inside);
    if let Some(n) = screen.number() {
        let font = theme::font(crate::look::TextSize::Body);
        let center = rect.center();
        let ink = if taken { DARK.faint } else { DARK.text };
        (ui.painter()).text(center, Align2::CENTER_CENTER, n, font, ink);
    } else {
        // The strip's bar goes through its three parts.
        let bar = Rect::from_center_size(rect.center(), Vec2::new(8.0, rect.height() - 12.0));
        (ui.painter()).rect_filled(bar, CornerRadius::ZERO, DARK.line);
    }
    if used {
        dot(ui, rect.right_top() + Vec2::new(-8.0, 8.0));
    }
}

/// A text field of a screen's words, `empty` said in it when it has none.
fn words(ui: &mut egui::Ui, text: &mut String, empty: String) -> egui::Response {
    let edit = egui::TextEdit::multiline(text)
        .desired_rows(2)
        .desired_width(PICTURE - 8.0)
        .hint_text(RichText::new(empty).color(DARK.faint))
        .char_limit(TEXT_MOST);
    let r = ui.add(edit);
    if r.changed() && text.lines().count() > LINES {
        *text = text.lines().take(LINES).collect::<Vec<_>>().join("\n");
    }
    r
}

/// A name's field, `empty` said in it when it has none.
fn one_line(ui: &mut egui::Ui, name: &mut String, empty: String) -> egui::Response {
    let empty = RichText::new(empty).color(DARK.faint);
    let edit = egui::TextEdit::singleline(name).hint_text(empty);
    ui.add(edit.desired_width(PICTURE - 8.0).char_limit(NAME_MOST))
}

/// Its first text, or its value's or its icon's name.
fn first_words(ui: &mut egui::Ui, w: &Words, s: &mut Screen) {
    let [empty, hint] = match form::on_strip(s) {
        true => ["screen.its_bar", "screen.words_hint_strip"],
        false => ["screen.its_number", "screen.words_hint"],
    };
    match &mut s.shows {
        Shows::Text(text) => {
            words(ui, text, w.get(empty, &[])).hint(w.get(hint, &[]));
        }
        Shows::Icon { name, .. } | Shows::Picture { name, .. } | Shows::Value { name, .. } => {
            one_line(ui, name, w.get("screen.no_name", &[])).hint(w.get("screen.above", &[]));
        }
    }
}

/// On a strip, which isn't an LED: its one plain color, and how long it stays.
fn strip(ui: &mut egui::Ui, w: &Words, s: &mut Screen) {
    color_button(ui, w, &mut s.background);
    ui.add_space(GAP);
    faint(ui, w, "screen.stays");
    crate::time_box::show(ui, w, &mut s.stays, TimeOf::Strip);
    ui.add_space(4.0);
    faint(ui, w, "screen.preview_strip");
}

/// What a click in the lists asks for.
enum Asks {
    /// A light's editor, on the step that lights the part.
    Open(LightAt, KeyPart),
    /// The Screen's own light's, on that part, from its second text's list or the first's.
    Own(KeyPart, bool),
    TakeOff(LightAt, KeyPart),
    TakeOffOwn(KeyPart),
    Add(InputRef),
}

/// What lights each part of the key, a list per part (DESIGN.md "The Screen action", point 8).
#[allow(clippy::too_many_arguments)]
fn lights(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    action: &mut Action,
    state: &mut ScreenState,
    said: Lists,
    out: &mut Vec<Command>,
) {
    let Some(s) = Screen::of(action) else {
        return;
    };
    if std::mem::take(&mut state.lights.close) {
        egui::Popup::close_all(ui.ctx());
    }
    let mut asks = None;
    // A part clicked on a picture: its own light, else the first, else its "+".
    if let Some((part, second)) = said.clicked {
        let rows = lights::rows(v.view, s, this, part);
        if form::own_step(v.view, s, part, second, s.again.is_some()).is_some()
            || rows.first().is_some_and(|r| r.lit.is_none())
        {
            asks = Some(Asks::Own(part, second));
        } else if let Some(l) = rows.first().and_then(|r| r.lit) {
            asks = Some(Asks::Open(lights::at(l), part));
        } else {
            state.lights.open = Some(part);
        }
    }
    let mut pointed = None;
    for part in lights::parts(s) {
        ui.push_id(part.word(), |ui| {
            let hot = said.hot == Some(part);
            list(ui, w, v, this, s, part, hot, state, &mut pointed, &mut asks);
        });
        ui.add_space(14.0);
    }
    if state.lights.pointed != pointed {
        // The pictures are drawn before the lists: again, with it.
        state.lights.pointed = pointed;
        ui.request_repaint();
    }
    let Some(s) = action.kind.screen_mut() else {
        return;
    };
    let find = |at: LightAt, part| {
        let on = s.on?;
        form::lit(&v.view.screens, on, this).find(|l| lights::at(l) == at && l.part == part)
    };
    match asks {
        None => {}
        Some(Asks::Own(part, second)) => {
            state.open_light(s, None);
            if let Some(light) = &mut state.light {
                light.at = Some((part, second));
            }
        }
        Some(Asks::TakeOffOwn(part)) => state.take_off(s, part),
        Some(Asks::Open(at, part)) => {
            let Some(l) = find(at, part) else {
                return;
            };
            match lights::editable(v.view, l) {
                Some(led) => {
                    state.recording = false;
                    state.lights.other = Some(lights::Other::open(l, led));
                }
                None => state.go = Some((l.mode, l.place)),
            }
        }
        Some(Asks::TakeOff(at, part)) => {
            if let Some(l) = find(at, part) {
                state.lights.take_off(v.view, l, out);
            }
        }
        Some(Asks::Add(input)) => state.add_light(v.view, this, input, action, out),
    }
}

/// One part's list: its name and "+", what lights it, the winner first, then the color under the background's.
#[allow(clippy::too_many_arguments)]
fn list(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    s: &Screen,
    part: KeyPart,
    hot: bool,
    state: &mut ScreenState,
    pointed: &mut Option<LightAt>,
    asks: &mut Option<Asks>,
) {
    let [word, hint] = crate::led_steps::part_words(part);
    ui.horizontal(|ui| {
        let ink = if hot { theme::HINT } else { DARK.text };
        let name = ui.label(RichText::new(w.get(word, &[])).strong().color(ink));
        name.hint(w.get(hint, &[]));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let plus = theme::list_icon(ui, "+", DARK.muted);
            let plus = plus.on_hover_cursor(egui::CursorIcon::PointingHand);
            let id = egui::Popup::default_response_id(&plus);
            if state.lights.open.take_if(|p| *p == part).is_some() {
                egui::Popup::open_id(ui.ctx(), id);
            }
            let shown = egui::Popup::menu(&plus)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
                .width(MENU)
                .show(|ui| menu(ui, w, v, this, s, part, state, asks));
            let lights = &mut state.lights;
            if shown.is_some() {
                if lights.adding != Some(part) {
                    (lights.find, lights.refused) = (String::new(), None);
                }
                (lights.adding, state.recording) = (Some(part), false);
            } else if lights.adding == Some(part) {
                lights.adding = None;
            }
            plus.hint(w.get("screen.light_add", &[]));
        });
    });
    for (n, row) in lights::rows(v.view, s, this, part).iter().enumerate() {
        ui.push_id(n, |ui| match row.lit {
            None => {
                let takes = s.light.preset.is_none() && not_grouped(v.view, s, part);
                let line = Line {
                    name: v.input.clone(),
                    looks: &row.looks,
                    faint: false,
                    takes_off: takes,
                    hint: own_hint(w, this.0, s, row),
                };
                match line.show(ui, w) {
                    Some(true) => *asks = Some(Asks::Own(part, s.again.is_some())),
                    Some(false) => *asks = Some(Asks::TakeOffOwn(part)),
                    None => {}
                }
            }
            Some(l) => {
                let mut name = lights::name(w, v.view, this.0, l);
                if let Some(group) = &l.group {
                    name = w.get("screen.light_group", &[("name", &name), ("group", group)]);
                }
                let line = Line {
                    hint: lit_hint(w, v.view, l, &name),
                    name,
                    looks: &row.looks,
                    faint: false,
                    takes_off: lights::can_take_off(v.view, l),
                };
                let r = ui.scope(|ui| line.show(ui, w));
                if r.response.contains_pointer() {
                    *pointed = Some(lights::at(l));
                }
                match r.inner {
                    Some(true) => *asks = Some(Asks::Open(lights::at(l), part)),
                    Some(false) => *asks = Some(Asks::TakeOff(lights::at(l), part)),
                    None => {}
                }
            }
        });
    }
    // The color under them all: so one the user didn't ask for says where it comes from.
    let under =
        (s.on.and_then(|on| form::under(v.view, on))).filter(|_| part == KeyPart::Background);
    if let Some(p) = under {
        let line = Line {
            name: form::under_words(w, v.view, p),
            looks: &[Some(p.show.clone())],
            faint: true,
            takes_off: false,
            hint: crate::led_steps::look_words(w, &p.show),
        };
        line.show(ui, w);
    }
}

/// Whether "×" takes its own light off a part: not when it comes from a group.
fn not_grouped(view: &DeviceView, s: &Screen, part: KeyPart) -> bool {
    let mut left = s.clone();
    ScreenState::default().take_off(&mut left, part);
    form::own_step(view, &left, part, true, false).is_none()
}

/// What each look of its own light goes with: its texts.
fn own_hint(w: &Words, at: StackAt, s: &Screen, row: &lights::Row) -> String {
    let cards = form::cards(w, at, s);
    // One color with two texts: the second's.
    let from = cards.len() - row.looks.len().min(cards.len());
    let lines = (cards[from..].iter().zip(&row.looks)).map(|((name, _), look)| {
        let look = look_said(w, look.as_ref());
        w.get("screen.look_of", &[("name", name), ("look", &look)])
    });
    lines.collect::<Vec<_>>().join("\n")
}

fn look_said(w: &Words, look: Option<&LedState>) -> String {
    look.map_or_else(
        || w.get("screen.look_none", &[]),
        |l| crate::led_steps::look_words(w, l),
    )
}

/// A light's whole name, the mode it's in when it isn't this one, its colors, and why it can't be taken off here.
fn lit_hint(w: &Words, view: &DeviceView, l: &KeyLit, name: &str) -> String {
    let mut lines = vec![name.to_string()];
    let mode = view.modes.iter().find(|m| m.mode.key == l.mode);
    if let Some(m) = mode.filter(|m| m.mode.id != view.mode) {
        lines.push(w.get("screen.under_mode", &[("mode", &m.mode.name)]));
    }
    let [off, on] = &l.looks;
    let said =
        |key: &str, look: &Option<LedState>| w.get(key, &[("look", &look_said(w, look.as_ref()))]);
    // "MSFS Gear is Up": "While it is", never "is Off … While it's on".
    let state = l.at.input.device.is_game() && matches!(l.at.input.control, Control::Button(_));
    let keys = match state {
        true => ["screen.look_is", "screen.look_is_not"],
        false => ["screen.look_on", "screen.look_off"],
    };
    lines.push(said(keys[0], on));
    if off.is_some() {
        lines.push(said(keys[1], off));
    }
    lines.push(match lights::editable(view, l) {
        None => w.get("screen.go", &[]),
        Some(_) if l.group.is_some() => w.get("screen.light_group_hint", &[]),
        Some(_) if l.preset => w.get("screen.light_preset_hint", &[]),
        Some(_) => w.get("screen.light_hint", &[]),
    });
    lines.join("\n")
}

/// A line of a list: a name, its colors, "×" while it's pointed at.
struct Line<'a> {
    name: String,
    looks: &'a [Option<LedState>],
    /// Only said, nothing to click.
    faint: bool,
    takes_off: bool,
    hint: String,
}

impl Line<'_> {
    /// Some(true): clicked; Some(false): its "×".
    fn show(self, ui: &mut egui::Ui, w: &Words) -> Option<bool> {
        let sense = match self.faint {
            true => Sense::hover(),
            false => Sense::click(),
        };
        let (rect, r) = ui.allocate_exact_size(Vec2::new(ui.available_width(), ROW), sense);
        let edge = Stroke::new(OUTLINE * 0.5, DARK.line);
        ui.painter().hline(rect.x_range(), rect.top(), edge);
        // "×" keeps its column, so every line's colors are under each other.
        let (who, end) = rect.split_left_right_at_x(rect.right() - ROW);
        let hovered = ui.rect_contains_pointer(rect);
        if hovered && !self.faint {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            (ui.painter()).rect_filled(who.shrink2(Vec2::new(0.0, 1.0)), 4.0, fill);
        }
        let mut x = who.right() - 6.0;
        let now = now(ui.ctx());
        for look in self.looks.iter().rev() {
            let at = Pos2::new(x - SWATCH / 2.0, who.center().y);
            swatch(
                ui,
                Rect::from_center_size(at, Vec2::splat(SWATCH)),
                look.as_ref(),
                now,
            );
            x -= SWATCH + 6.0;
        }
        let ink = if self.faint { DARK.faint } else { DARK.text };
        let inside = Rect::from_min_max(who.min + Vec2::new(6.0, 0.0), Pos2::new(x, who.bottom()));
        let inside = (egui::UiBuilder::new().max_rect(inside))
            .layout(egui::Layout::left_to_right(egui::Align::Center));
        let name = egui::Label::new(RichText::new(self.name).color(ink)).selectable(false);
        ui.new_child(inside).add(name.truncate());
        let mut clicked = None;
        if self.takes_off {
            let x = ui.interact(end, ui.scope_id().with("off"), Sense::click());
            if hovered {
                let ink = if x.hovered() { theme::HINT } else { DARK.muted };
                let font = theme::font(crate::look::TextSize::Body);
                (ui.painter()).text(end.center(), Align2::CENTER_CENTER, "✕", font, ink);
            }
            let x = x.on_hover_cursor(egui::CursorIcon::PointingHand);
            if x.hint(w.get("screen.light_off", &[])).clicked() {
                clicked = Some(false);
            }
        }
        if !self.faint && r.clicked() {
            clicked = Some(true);
        }
        let r = match self.faint {
            true => r,
            false => r.on_hover_cursor(egui::CursorIcon::PointingHand),
        };
        r.hint(self.hint);
        clicked
    }
}

/// A light's color, blinking if it does; an empty square: nothing.
fn swatch(ui: &egui::Ui, rect: Rect, look: Option<&LedState>, now: Duration) {
    let round = CornerRadius::same(3);
    if let Some(look) = look {
        let color = theme::device(look.color_at(now, Color::OFF));
        ui.painter().rect_filled(rect, round, color);
        if let Some(next) = look.next_change(now) {
            ui.request_repaint_after(next.saturating_sub(now));
        }
    }
    let edge = Stroke::new(
        1.0,
        if look.is_some() {
            DARK.muted
        } else {
            DARK.line
        },
    );
    (ui.painter()).rect_stroke(rect, round, edge, egui::StrokeKind::Inside);
}

const MENU: f32 = 320.0;

/// "+": Ctrl + press an input, or a game's state or a zone from the list, found by its name.
#[allow(clippy::too_many_arguments)]
fn menu(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    s: &Screen,
    part: KeyPart,
    state: &mut ScreenState,
    asks: &mut Option<Asks>,
) {
    ui.set_width(MENU);
    let refused = state.lights.refused.map(|r| {
        let key = match r {
            Refusal::Steps => "screen.light_steps",
            Refusal::Away => "screen.light_away",
        };
        w.get(key, &[])
    });
    input_field::says(ui, &w.get("screen.light_press", &[]), refused);
    ui.add_space(4.0);
    let find = &mut state.lights.find;
    let empty = RichText::new(w.get("screen.light_find", &[])).color(DARK.faint);
    let edit = egui::TextEdit::singleline(find).hint_text(empty);
    ui.add(edit.desired_width(MENU - 8.0));
    ui.add_space(4.0);
    let choices = lights::choices(w, v.view, s, this, &v.input, part, find);
    if choices.is_empty() {
        faint(ui, w, "screen.light_none");
    }
    (egui::ScrollArea::vertical().max_height(220.0)).show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 0.0;
        for (n, (input, name)) in choices.iter().enumerate() {
            let r = theme::list_row(ui, n, MENU - 12.0, false, true, |ui| {
                ui.add_space(6.0);
                ui.add(egui::Label::new(name).selectable(false).truncate());
            });
            if r.clicked() {
                *asks = Some(Asks::Add(*input));
                ui.close();
            }
        }
    });
}

/// An LED editor over the window: its body, then Done and Cancel. Whether each was clicked (Escape: Cancel, but a name being typed).
fn over(
    ctx: &egui::Context,
    w: &Words,
    id: &'static str,
    typing: bool,
    fresh: bool,
    body: impl FnOnce(&mut egui::Ui),
) -> (bool, bool) {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id));
    let mut cancel = !typing && theme::escape_closes_layer(ctx, Some(layer));
    let mut done = false;
    crate::action_editor::shade(ctx, None, "screen-light-shade");
    area(ctx, id, crate::led_action_editor::WIDTH, fresh, |ui| {
        body(ui);
        ui.add_space(10.0);
        ui.separator();
        ui.horizontal(|ui| {
            let (go, no) = crate::dialog::buttons(ui, w.get("device.editor.cancel", &[]), |ui| {
                ui.button(w.get("device.editor.done", &[])).clicked()
            });
            done |= go;
            cancel |= no;
        });
    });
    (done, cancel)
}

/// A window over the editor's, closed by what `body` says or Escape. `busy`: another one is open over it, which has the clicks and Escape.
fn framed(
    ctx: &egui::Context,
    id: &'static str,
    width: f32,
    busy: bool,
    fresh: bool,
    body: impl FnOnce(&mut egui::Ui) -> bool,
) -> bool {
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(id));
    let escape = !busy && theme::escape_closes_layer(ctx, Some(layer));
    let mut done = false;
    area(ctx, id, width, fresh, |ui| done = body(ui));
    done || escape
}

fn area(
    ctx: &egui::Context,
    id: &'static str,
    width: f32,
    fresh: bool,
    body: impl FnOnce(&mut egui::Ui),
) {
    let area = egui::Area::new(egui::Id::unique(id))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(ctx.content_rect().center())
        .show(ctx, |ui| {
            egui::Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(egui::Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(width);
                    body(ui);
                });
        });
    if fresh {
        ctx.move_to_top(area.response.layer_id);
    }
    // The window under it takes no click while it's open.
    theme::block_under(ctx, area.response.layer_id);
}

/// The keys that show a number, this one's as its Screen is now.
fn values(v: &ScreenView, s: &Screen) -> Vec<DeviceLed> {
    let own = s.key_light();
    let mut values = form::values(&v.view.screens);
    values.retain(|k| Some(*k) != own);
    values.extend(own.filter(|_| s.shows.has_data()));
    values
}

/// Its LED's editor, over the window ([`crate::led_action_editor::screen_body`]): changes apply at once, Cancel puts the light back.
#[allow(clippy::too_many_arguments)]
pub fn light_editor(
    ctx: &egui::Context,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    state: &mut ScreenState,
    st: &mut LedEditState,
    out: &mut Vec<Command>,
) {
    let v = &v.since(state);
    let Some(light) = state.light.as_mut() else {
        return;
    };
    let fresh = std::mem::take(&mut light.fresh);
    let (at, preset) = (light.at, light.preset);
    let on = Screen::of(action).and_then(|s| Some((s.on?, s.key_light()?, s.clone())));
    let Some((on, key, s)) = on else {
        // Its key taken off by an undo: nothing left to light.
        state.light = None;
        st.stop(out);
        *st = LedEditState::default();
        return;
    };
    let two = s.again.is_some();
    let linked = s.light.preset.is_some();
    if fresh {
        *st = LedEditState::default();
        let step = at.and_then(|(part, second)| form::own_step(v.view, &s, part, second, false));
        if let Some((second, i)) = step.filter(|_| !linked) {
            // The only text's list is drawn as a "Press".
            st.open_step((second || !two, i));
        }
    }
    let device = v.view.devices.iter().find(|d| d.id == on.device);
    let device = device.map_or_else(|| w.get("screen.device_away", &[]), |d| d.label.clone());
    let place = form::place(w, &device, on.screen);
    let small = |ui: &mut egui::Ui, step: Option<(bool, usize)>| {
        let second = two && step.is_none_or(|(press, _)| press);
        let list = if second { &s.light.lines } else { &s.light.off };
        let stacks = KeyPart::ALL.map(|part| {
            let led = crate::led_steps::part_led(key, part);
            let i = step.map(|(_, i)| i);
            let look = led.and_then(|led| lights::at_step(v.view, list, i, Some(key), led));
            (look.into_iter())
                .chain(lights::under(v.view, on, part))
                .collect()
        });
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(SMALL), Sense::hover());
        picture(ui, rect, v, outputs, this, &s, second, &stacks);
    };
    let led = LedView {
        canvases: &v.view.leds,
        presets: &v.view.led_presets,
        input: place.clone(),
        device: on.device,
        signal: false,
        this_key: Some(key),
        values: values(v, &s),
        picture: Some(&small),
        title: Some(w.get("screen.led_title", &[("place", &place)])),
        note: (preset && linked && !st.editing_preset())
            .then(|| w.get("screen.light_note_preset", &[])),
    };
    let (done, cancel) = over(ctx, w, "screen-light", st.typing(), fresh, |ui| {
        let again = form::has_again(v.control);
        crate::led_action_editor::screen_body(
            ui, w, &led, this, again, action, sent, state, st, out,
        );
    });
    if !(done || cancel) {
        return;
    }
    let editing = st.editing_preset();
    if cancel {
        // A preset edited for all back too (its file, outside the profiles' Ctrl+Z).
        out.extend(st.cancel_preset());
    }
    let linked = Screen::of(action).and_then(|s| s.light.preset.clone());
    if let Some(s) = action.kind.screen_mut() {
        state.close_light(s, cancel);
    }
    // Still that preset: its lists come back through its file, not as this Screen's edit.
    if editing && Screen::of(action).is_some_and(|s| s.light.preset == linked) {
        *sent = action.clone();
    }
    st.stop(out);
    *st = LedEditState::default();
}

/// Another input's LED action, edited over the window: saved where it lives as it changes, Cancel puts it back. Before it, "+" on an
/// inherited input asks whose stack takes it (EDGE_CASES G31).
#[allow(clippy::too_many_arguments)]
pub fn other_light(
    ctx: &egui::Context,
    w: &Words,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    action: &Action,
    state: &mut LightsState,
    st: &mut LedEditState,
    held: bool,
    out: &mut Vec<Command>,
) {
    if let Some(ask) = &state.ask {
        if let Some(answer) = whose_stack(ctx, w, v, ask) {
            state.answer(answer, out);
        }
        return;
    }
    let (Some(s), Some(o)) = (Screen::of(action), &mut state.other) else {
        return;
    };
    let Some(key) = s.key_light() else {
        state.other = None;
        return;
    };
    let mut led = crate::device::led_view(w, v.view, o.at);
    // With its device: the window under it is another's.
    led.input = lights::input_name(w, v.view, o.at.input);
    let own = led.this_key;
    let fresh = std::mem::take(&mut o.fresh);
    let linked = |a: &Action| matches!(&a.kind, ActionKind::Led { preset, .. } if preset.is_some());
    if fresh {
        *st = LedEditState::default();
        let step = crate::led_steps::part_led(key, o.part)
            .and_then(|led| lights::step_of(v.view, &o.action, own, led));
        if let Some(step) = step.filter(|_| !linked(&o.action)) {
            st.open_step(step);
        }
    }
    let now = o.action.clone();
    let small = |ui: &mut egui::Ui, step: Option<(bool, usize)>| {
        let (lines, off) = now.kind.led_lists();
        let stacks = KeyPart::ALL.map(|part| {
            let led = crate::led_steps::part_led(key, part);
            let look = |press: bool, i| {
                let list = if press { lines } else { off };
                lights::at_step(v.view, list, i, own, led?)
            };
            let look = match step {
                Some((press, i)) => look(press, Some(i)),
                None => look(true, None).or_else(|| look(false, None)),
            };
            let under = lights::stacked(v.view, s, this, false, None, part);
            look.into_iter().chain(under).collect()
        });
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(SMALL), Sense::hover());
        picture(ui, rect, v, outputs, this, s, false, &stacks);
    };
    led.picture = Some(&small);
    led.values = values(v, s);
    led.note = match o.note {
        Some(Note::Preset) if linked(&o.action) && !st.editing_preset() => {
            Some(w.get("screen.light_note_preset", &[]))
        }
        Some(Note::Off) => Some(w.get("screen.light_note_off", &[])),
        _ => None,
    };
    let (done, cancel) = over(ctx, w, "screen-other-light", st.typing(), fresh, |ui| {
        let place = (o.at, o.index);
        crate::led_action_editor::whole(ui, w, &led, place, &mut o.action, &mut o.sent, st, out);
    });
    if cancel {
        let editing = st.editing_preset();
        out.extend(st.cancel_preset());
        out.extend(state.cancel_other(v.view, editing));
    } else {
        out.extend(o.change(held && !done));
        if done {
            state.close_other();
        }
    }
    if done || cancel {
        st.stop(out);
        *st = LedEditState::default();
    }
}

/// "+" on an input whose stack is another mode's: edited there, copied here or new here, as the stack column offers. None: still asked;
/// Some(None): Cancel.
fn whose_stack(
    ctx: &egui::Context,
    w: &Words,
    v: &ScreenView,
    ask: &lights::Ask,
) -> Option<Option<Answer>> {
    let there = ask.stack.mode.name.as_str();
    let here = v.view.modes.iter().find(|m| m.mode.id == v.view.mode);
    let here = here.map_or("", |m| m.mode.name.as_str());
    let input = lights::input_name(w, v.view, ask.stack.at.input);
    let args = [("input", input.as_str()), ("there", there), ("here", here)];
    let mut answer = None;
    let kind = crate::dialog::Kind::Question;
    let shown = crate::dialog::show(ctx, "whose-stack", theme::YELLOW, 460.0, kind, |ui| {
        crate::dialog::title(ui, w.get("screen.light_whose", &args));
        ui.add_space(6.0);
        crate::dialog::text(ui, w.get("screen.light_whose_why", &args));
        ui.add_space(10.0);
        let (_, cancel) = crate::dialog::buttons(ui, w.get("merge.cancel", &[]), |ui| {
            let edge = Stroke::new(OUTLINE, theme::YELLOW);
            let there = egui::Button::new(w.get("screen.light_there", &args)).stroke(edge);
            if ui.add(there).clicked() {
                answer = Some(Answer::There);
            }
            let hint = |key| w.get(key, &[("mode", here)]);
            let copy = ui.button(w.get("device.copy", &[]));
            if copy.hint(hint("device.copy_hint")).clicked() {
                answer = Some(Answer::Copy);
            }
            let new = ui.button(w.get("device.new", &[]));
            if new.hint(hint("device.new_hint")).clicked() {
                answer = Some(Answer::New);
            }
        });
        !cancel
    });
    match (answer, shown) {
        (Some(a), _) => Some(Some(a)),
        (None, false) => Some(None),
        (None, true) => None,
    }
}

/// A strip's "Color…", its swatch before it, its menu the LEDs' picker. None: black.
fn color_button(ui: &mut egui::Ui, w: &Words, color: &mut Option<Color>) {
    let now = color.unwrap_or(Color::OFF);
    let r = ui.button(format!("      {}", w.get("screen.color", &[])));
    let r = r.hint(w.get("screen.color_hint", &[("color", &form::color_word(w, now))]));
    let at = Pos2::new(r.rect.left() + 14.0, r.rect.center().y);
    let square = Rect::from_center_size(at, Vec2::splat(12.0));
    let round = CornerRadius::same(3);
    ui.painter().rect_filled(square, round, theme::device(now));
    let edge = Stroke::new(1.0, DARK.muted);
    (ui.painter()).rect_stroke(square, round, edge, egui::StrokeKind::Inside);
    egui::Popup::menu(&r).show(|ui| {
        for row in crate::led_canvas::picker() {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                for c in row {
                    let Some(c) = c else {
                        ui.allocate_exact_size(Vec2::splat(18.0), Sense::hover());
                        continue;
                    };
                    let r = theme::swatch(ui, c, now == c);
                    if c == Color::OFF {
                        let edge = Stroke::new(1.0, DARK.faint);
                        let round = CornerRadius::same(4);
                        (ui.painter()).rect_stroke(r.rect, round, edge, egui::StrokeKind::Inside);
                    }
                    if r.hint(form::color_word(w, c)).clicked() {
                        *color = (c != Color::OFF).then_some(c);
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
    let shared = (lines.first().and_then(|l| l.screen.on))
        .is_some_and(|on| form::two_in_one_mode(&view.screens, on));
    let mut to = None;
    ui.set_width(ui.available_width());
    ui.label(RichText::new(w.get("screen.also_here", &[])).color(DARK.text));
    for &l in lines {
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            let what = form::what(w, &l.screen, l.of);
            let from = form::from(w, view, &l.from, l.input);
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
