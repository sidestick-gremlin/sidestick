//! The Screen action's window (DESIGN.md "The Screen action"; sketch `docs/gui/screen-light.html`): where it shows,
//! a text or its value and a second text, each beside a picture of the key, what else lights it, a strip's color; its LED's editor
//! over it. Its body, in the action editor's frame; its rules are in [`crate::screen_form`].

use std::time::Duration;

use eframe::egui::{self, Align2, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use sidestick_core::input::Control;
use sidestick_core::led::{Color, LedState};
use sidestick_core::level::Level;
use sidestick_core::profile::{Action, ActionKind};
use sidestick_core::screen::layout::{HEIGHT, layout, seen};
use sidestick_core::screen::{
    DECIMALS_MOST, DeviceScreen, LINES, NAME_MOST, Screen, ScreenId, ScreenShow, Shows, TEXT_MOST,
};
use sidestick_core::stack_edit::StackAt;
use sidestick_core::times::TimeOf;

use crate::i18n::Words;
use crate::input_field::{self, Asked};
use crate::led_action_editor::{LedEditState, LedView};
use crate::model::{Command, DeviceView, LiveInputs, SCREENS_PER_ROW, ScreenValue};
use crate::screen_form::{self as form, Refused, ScreenState};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

pub const WIDTH: f32 = 620.0;
/// The picture beside each text: big enough to judge the words on their color.
const PICTURE: f32 = 130.0;
const GAP: f32 = 16.0;
/// What's beside a picture.
const FIELD: f32 = WIDTH - PICTURE - GAP;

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
    ui.add_space(12.0);
    if Screen::of(action).is_none() {
        return;
    }
    show_on(ui, w, v, this, action, state);
    ui.add_space(GAP);
    let ActionKind::Screen(s) = &mut action.kind else {
        return;
    };
    kinds(ui, w, v, s);
    with_picture(ui, v, outputs, this, s, Some(false), |ui, s| {
        shows(ui, w, v, s);
    });
    if form::has_again(v.control) {
        ui.add_space(GAP);
        let second = s.again.is_some().then_some(true);
        with_picture(ui, v, outputs, this, s, second, |ui, s| {
            again(ui, w, v, this, s, state);
        });
    }
    strips(ui, w, s);
    also_lit(ui, w, v, this, s, state);
}

fn faint(ui: &mut egui::Ui, w: &Words, key: &str) {
    ui.label(RichText::new(w.get(key, &[])).color(DARK.faint));
}

/// A text's row: the key as it shows with it (`text`: the second or the first; None: its place, empty), then its fields.
fn with_picture(
    ui: &mut egui::Ui,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &mut Screen,
    text: Option<bool>,
    fields: impl FnOnce(&mut egui::Ui, &mut Screen),
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let height = if text.is_some() { PICTURE } else { 0.0 };
        let (place, _) = ui.allocate_exact_size(Vec2::new(PICTURE, height), Sense::hover());
        if let Some(second) = text {
            picture(ui, place, v, outputs, this, s, second);
        }
        ui.add_space(GAP);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.set_width(FIELD);
            fields(ui, s);
        });
    });
}

/// The screen as it shows in `place`: its words where the device draws them, its value now, on its light or on what's under it.
fn picture(
    ui: &mut egui::Ui,
    place: Rect,
    v: &ScreenView,
    outputs: &[Action],
    this: (StackAt, usize),
    s: &Screen,
    second: bool,
) {
    let raw = matches!(s.shows, Shows::Value { raw: true, .. });
    let (number, unit, limits) = form::value_now(v.view, v.live, this.0, v.axis, raw, outputs);
    let show = form::preview(s, second, number, &unit, limits);
    // A strip's part: as high, two thirds as wide.
    let rect = match form::on_strip(s) {
        true => Rect::from_center_size(place.center(), Vec2::new(PICTURE * 2.0 / 3.0, PICTURE)),
        false => place,
    };
    // A blink blinks, its other half what's under.
    let now = Duration::from_secs_f64(ui.input(|i| i.time).max(0.0));
    let under = (s.on.and_then(|on| form::under(v.view, on))).map(|p| &p.show);
    let light = form::light(v.view, s, second);
    let seen = |show: &LedState, under| show.color_at(now, under);
    let below = under.map(|u| seen(u, Color::OFF));
    let color = (light.as_ref().map(|l| seen(l, below.unwrap_or(Color::OFF)))).or(below);
    for next in ([light.as_ref(), under].into_iter().flatten()).filter_map(|l| l.next_change(now)) {
        ui.request_repaint_after(next.saturating_sub(now));
    }
    paint(ui, rect, &show, color);
}

/// What's seen of a screen in `rect`, as big as it is, on its key's `light`.
fn paint(ui: &egui::Ui, rect: Rect, show: &ScreenShow, light: Option<Color>) {
    let width = HEIGHT * rect.width() / rect.height();
    let seen = seen(width);
    let scale = rect.height() / seen.height;
    let (color, background) = show.colors(light);
    let (color, background) = (theme::device(color), theme::device(background));
    let painter = ui.painter().with_clip_rect(rect);
    painter.rect_filled(rect, CornerRadius::ZERO, background);
    let font = |size: f32| egui::FontId::proportional(size * scale);
    let measure = |text: &str, size: f32| {
        let galley = painter.layout_no_wrap(text.to_string(), font(size), color);
        galley.size().x / scale
    };
    for words in layout(&show.face, width, measure) {
        let at = rect.min + Vec2::new(words.x - seen.x, words.y - seen.y) * scale;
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

/// "Show on": the field, its device's grid, and under it how to fill it, who has the key picked or what else shows there.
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
    let place = |on: DeviceScreen| {
        let device = v.view.devices.iter().find(|d| d.id == on.device);
        let device = device.map_or_else(|| w.get("screen.device_away", &[]), |d| d.label.clone());
        form::place(w, &device, on.screen)
    };
    let input = on.map(place);
    let empty = w.get("screen.no_screen", &[]);
    let recording = state.recording;
    let (asked, field) =
        input_field::show_list(ui, w, WIDTH, input.as_deref(), &empty, recording, true);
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
            state.refused = None;
        }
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
    let mut says = " ".to_string();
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

/// "Its value" or "A text", on what has a value.
fn kinds(ui: &mut egui::Ui, w: &Words, v: &ScreenView, s: &mut Screen) {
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
}

/// A text field of a screen's words, `empty` said in it when it has none.
fn words(ui: &mut egui::Ui, text: &mut String, empty: String) {
    let edit = egui::TextEdit::multiline(text)
        .desired_rows(LINES)
        .desired_width(FIELD - 12.0)
        .hint_text(RichText::new(empty).color(DARK.faint))
        .char_limit(TEXT_MOST);
    if ui.add(edit).changed() && text.lines().count() > LINES {
        *text = text.lines().take(LINES).collect::<Vec<_>>().join("\n");
    }
}

/// The second text's box and its words (DESIGN.md "The Screen action", point 6).
fn again(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    s: &mut Screen,
    state: &mut ScreenState,
) {
    let mut on = s.again.is_some();
    if (ui.checkbox(&mut on, w.get(form::again_word(this.0), &[]))).changed() {
        let link = s.light.preset.as_ref();
        let preset = link.and_then(|l| v.view.led_presets.iter().find(|p| l.is(&p.preset)));
        state.set_again(s, on, preset.map(|p| &p.preset));
    }
    if let Some(text) = &mut s.again {
        ui.add_space(4.0);
        ui.push_id("again", |ui| words(ui, text, w.get("screen.the_same", &[])));
    }
}

/// Its first text, or what goes with its value.
fn shows(ui: &mut egui::Ui, w: &Words, v: &ScreenView, s: &mut Screen) {
    let words_hint = match form::on_strip(s) {
        true => "screen.words_hint_strip",
        false => "screen.words_hint",
    };
    match &mut s.shows {
        Shows::Text(text) => {
            faint(ui, w, "screen.words");
            words(ui, text, String::new());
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

/// On a strip: how long it stays.
fn strips(ui: &mut egui::Ui, w: &Words, s: &mut Screen) {
    if !form::on_strip(s) {
        return;
    }
    ui.add_space(GAP);
    faint(ui, w, "screen.stays");
    crate::time_box::show(ui, w, &mut s.stays, TimeOf::Strip);
    ui.add_space(4.0);
    faint(ui, w, "screen.preview_strip");
}

/// How many of the lights a key's window names before "+N others".
const LIT_SHOWN: usize = 4;

/// What else lights the key, and the color under it all: so one the user didn't ask for says where it comes from.
fn also_lit(
    ui: &mut egui::Ui,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    s: &Screen,
    state: &mut ScreenState,
) {
    let Some(on) = s.on else {
        return;
    };
    let under = form::under(v.view, on);
    let lit: Vec<_> = form::lit(&v.view.screens, on, this).collect();
    if lit.is_empty() && under.is_none() {
        return;
    }
    let said = |l: &crate::model::KeyLit| {
        let look = crate::led_steps::look_words(w, &l.show);
        let from = form::from(w, v.view, &l.from, l.at.input);
        w.get("screen.from", &[("what", &look), ("from", &from)])
    };
    let swatch = |ui: &mut egui::Ui, show: &LedState| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
        let round = CornerRadius::same(3);
        let color = theme::device(crate::led_steps::first_color(show));
        ui.painter().rect_filled(rect, round, color);
        let edge = Stroke::new(1.0, DARK.muted);
        (ui.painter()).rect_stroke(rect, round, edge, egui::StrokeKind::Inside);
    };
    ui.add_space(GAP);
    faint(ui, w, "screen.also_lit");
    ui.add_space(2.0);
    for l in lit.iter().take(LIT_SHOWN) {
        ui.horizontal(|ui| {
            swatch(ui, &l.show);
            let text = RichText::new(said(l)).color(DARK.muted);
            let r = ui.add(egui::Label::new(text).sense(Sense::click()).truncate());
            let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
            if r.hint(w.get("screen.go", &[])).clicked() {
                state.go = Some((l.mode, l.place));
            }
        });
    }
    if let Some(more) = lit.get(LIT_SHOWN..).filter(|m| !m.is_empty()) {
        let text = w.count("leds_action.more_targets", more.len(), &[]);
        let all: Vec<_> = more.iter().map(|l| said(l)).collect();
        (ui.label(RichText::new(text).color(DARK.muted))).hint(all.join("\n"));
    }
    if let Some(p) = under {
        ui.horizontal(|ui| {
            swatch(ui, &p.show);
            ui.label(RichText::new(form::under_words(w, v.view, p)).color(DARK.muted));
        });
    }
}

/// The window's foot, beside Done: "+ LED", or its light with its bin; on a strip, "Color…".
pub fn foot(ui: &mut egui::Ui, w: &Words, action: &mut Action, state: &mut ScreenState) {
    let ActionKind::Screen(s) = &mut action.kind else {
        return;
    };
    if form::on_strip(s) {
        color_button(ui, w, &mut s.background);
        return;
    }
    let has = form::has_light(s);
    let mut job = egui::text::LayoutJob::default();
    let mut add = |text: &str, color| {
        let font = theme::font(crate::look::TextSize::Body);
        job.append(text, 0.0, egui::TextFormat::simple(font, color));
    };
    let hint = if has {
        // A dot per text, in the order they show; an empty one: no light, what's under shows.
        for list in form::lists(s) {
            match crate::led_steps::swatch(list).map(crate::led_steps::first_color) {
                Some(c) if c != Color::OFF => add("● ", theme::device(c)),
                _ => add("○ ", DARK.muted),
            }
        }
        let words = match &s.light.preset {
            Some(l) => w.get("screen.led_named", &[("name", &l.name)]),
            None => w.get("screen.led", &[]),
        };
        add(&words, DARK.text);
        "screen.led_edit_hint"
    } else {
        add(&w.get("screen.led_add", &[]), DARK.text);
        "screen.led_hint"
    };
    // No key picked yet: nothing for "This key" to be.
    let r = ui.add_enabled(s.key_light().is_some(), egui::Button::new(job));
    let r = r.hint(w.get(hint, &[]));
    if r.disabled_hint(w.get("screen.led_no_key", &[])).clicked() {
        state.open_light(s);
    }
    if has && (theme::bin(ui).hint(w.get("screen.led_remove", &[]))).clicked() {
        state.remove_light(s);
    }
}

/// Its LED's editor, over the window ([`crate::led_action_editor::screen_body`]): changes apply at once, Cancel puts the light back.
#[allow(clippy::too_many_arguments)]
pub fn light_editor(
    ctx: &egui::Context,
    w: &Words,
    v: &ScreenView,
    this: (StackAt, usize),
    action: &mut Action,
    sent: &mut Action,
    state: &mut ScreenState,
    st: &mut LedEditState,
    out: &mut Vec<Command>,
) {
    let Some(fresh) = state.light.as_mut().map(|l| std::mem::take(&mut l.fresh)) else {
        return;
    };
    let on = Screen::of(action).and_then(|s| Some((s.on?, s.key_light()?)));
    let Some((on, key)) = on else {
        // Its key taken off by an undo: nothing left to light.
        state.light = None;
        st.stop(out);
        *st = LedEditState::default();
        return;
    };
    let device = v.view.devices.iter().find(|d| d.id == on.device);
    let device = device.map_or_else(|| w.get("screen.device_away", &[]), |d| d.label.clone());
    let place = form::place(w, &device, on.screen);
    let led = LedView {
        canvases: &v.view.leds,
        presets: &v.view.led_presets,
        input: place.clone(),
        device: on.device,
        signal: false,
        this_key: Some(key),
        values: Vec::new(),
    };
    let id = egui::Id::unique("screen-light");
    let own = egui::LayerId::new(egui::Order::Foreground, id);
    // Escape is a preset name's while one is typed.
    let mut cancel = !st.typing() && theme::escape_closes_layer(ctx, Some(own));
    let mut done = false;
    crate::action_editor::shade(ctx, None, "screen-light-shade");
    let area = egui::Area::new(id)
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
                    ui.set_width(crate::led_action_editor::WIDTH);
                    let title = w.get("screen.led_title", &[("place", &place)]);
                    ui.label(RichText::new(title).strong());
                    ui.add_space(8.0);
                    let again = form::has_again(v.control);
                    crate::led_action_editor::screen_body(
                        ui, w, &led, this, again, action, sent, state, st, out,
                    );
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let (go, no) =
                            crate::dialog::buttons(ui, w.get("device.editor.cancel", &[]), |ui| {
                                ui.button(w.get("device.editor.done", &[])).clicked()
                            });
                        done |= go;
                        cancel |= no;
                    });
                });
        });
    if fresh {
        ctx.move_to_top(area.response.layer_id);
    }
    // The window under it takes no click while it's open.
    theme::block_under(ctx, area.response.layer_id);
    if !(done || cancel) {
        return;
    }
    let editing = st.editing_preset();
    if cancel {
        // A preset edited for all back too (its file, outside the profiles' Ctrl+Z).
        out.extend(st.cancel_preset());
    }
    let linked = Screen::of(action).and_then(|s| s.light.preset.clone());
    if let ActionKind::Screen(s) = &mut action.kind {
        state.close_light(s, cancel);
    }
    // Still that preset: its lists come back through its file, not as this Screen's edit.
    if editing && Screen::of(action).is_some_and(|s| s.light.preset == linked) {
        *sent = action.clone();
    }
    st.stop(out);
    *st = LedEditState::default();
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
