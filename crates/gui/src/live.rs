//! The live output display (DESIGN.md "Live output display", sketch `docs/gui/live-output.html`): the on-air
//! button by the switch, and the window of its own, "SideStick · live output", showing what vJoy holds.
//!
//! The window is an immediate egui viewport (a real Windows window of the same app), drawn inside the main window's
//! frame: one frame paints both. Deferred, the engine could wake it alone, but Windows serves one window's paint first
//! on the one UI thread, and the main window starved while an input moved (not so this way, with and without a game).
//! The cost: the main window is redrawn with it, ~60 times a second while an input moves (the engine hands over only a
//! change, `crate::handover`). Owned by the main window (Windows keeps it above its owner, no pin) and gone with it to
//! the tray (a viewport the main window doesn't show that frame closes).

use std::sync::{Arc, Mutex};

use eframe::egui::{
    self, Color32, CornerRadius, Frame, Margin, Pos2, RichText, Sense, Stroke, Vec2,
};

use crate::home::Place;
use crate::i18n::Words;
use crate::live_lines::{self, Chip};
use crate::model::{
    Command, EngineState, GuiSide, LiveDevice, LiveDriver, LiveHandle, LiveKeys, LiveMix,
};
use crate::theme::{DARK, Hint, OUTLINE};

/// The window's viewport.
pub fn viewport_id() -> egui::ViewportId {
    egui::ViewportId::from_hash_of("SideStick live output")
}

const SIZE: Vec2 = Vec2::new(460.0, 520.0);
const MIN_SIZE: Vec2 = Vec2::new(280.0, 200.0);
/// The chips' band: a fixed height, so the window doesn't jump as buttons come and go (point 3).
const CHIPS_HEIGHT: f32 = 26.0;
const CARD_RADIUS: u8 = 8;
const CARD_MARGIN: i8 = 14;
/// The line of driving devices on top of a card, and each mode layer's line under the title (points 3 and 4).
const LINE: f32 = 4.0;
const LAYER_LINE: f32 = 3.0;

/// What the window and the main window share: whether it's open, where it was (remembered for this session).
#[derive(Debug, Default)]
struct Shared {
    open: bool,
    /// Where it is (its outer corner) and its inside size, last frame, in points: where it opens again.
    place: Option<(Pos2, Vec2)>,
    /// The place it opened at, fixed while it's open: the builder stays the same each frame, so egui never
    /// resizes or moves it (a place applied each frame made it grow by its title bar every time).
    opened_at: Option<(Pos2, Vec2)>,
    /// The place last handed to the controller for `settings.toml` (or read from it): sent again only when moved.
    saved: Option<(Pos2, Vec2)>,
    /// Set as the main window's owned window (once per opening).
    owned: bool,
    /// It has the focus, and Ctrl is down in it: press to find works from it too.
    focused: bool,
    ctrl: bool,
    /// Opened at no remembered size: until then, it grows to show every card (an axis below the edge would be missed). A
    /// second is enough for the outputs and the mix to arrive.
    fit_until: Option<std::time::Instant>,
    /// Ctrl + click on an axis: where the main window goes (the input driving it), taken by the main window.
    jump: Option<Place>,
    /// The "output" tip to show in this window (DESIGN.md "Live output display", point 7): its texts, from the main
    /// window, which keeps the tips; its "Don't show this again", ticked by default.
    tip: Option<LiveTip>,
    tip_for_good: bool,
    /// Closed with "Got it" (and whether for good): taken by the main window.
    tip_closed: Option<bool>,
}

/// A tip shown in this window, its words ready (the tips live in the main window).
#[derive(Debug, Clone, PartialEq)]
pub struct LiveTip {
    pub title: String,
    pub body: String,
    pub never_again: String,
    pub got_it: String,
}

#[derive(Debug, Default)]
pub struct LiveUi {
    shared: Arc<Mutex<Shared>>,
    /// Hold inputs is on (the window sets it each frame, from the link): the headers' orange line.
    pub held: std::cell::Cell<bool>,
    /// Hold inputs' key combination as the user sees it ("Ctrl+Shift+Q" on AZERTY).
    pub hold_key: std::cell::RefCell<String>,
    /// What the controller was last told (sent on change only).
    asked: bool,
    /// Its own title bar (DESIGN.md "Our own title bar").
    bar: Arc<Mutex<crate::title_bar::TitleBar>>,
}

impl LiveUi {
    /// Opening where it was at the last launch (`[gui] live_window`).
    pub fn remembering(
        place: Option<sidestick_core::config::WindowPlace>,
        bar: crate::title_bar::TitleBar,
    ) -> Self {
        let place = place.map(|p| {
            let corner = Pos2::new(p.x as f32, p.y as f32);
            (corner, Vec2::new(p.width as f32, p.height as f32))
        });
        let shared = Shared {
            place,
            saved: place,
            ..Shared::default()
        };
        Self {
            shared: Arc::new(Mutex::new(shared)),
            asked: false,
            held: Default::default(),
            hold_key: Default::default(),
            bar: Arc::new(Mutex::new(bar)),
        }
    }

    /// Its place for `settings.toml`, when it moved since it was last saved: sent as it closes (or the app does).
    pub fn save(&self, gui: &GuiSide) {
        let Ok(mut s) = self.shared.lock() else {
            return;
        };
        if s.place == s.saved {
            return;
        }
        s.saved = s.place;
        if let Some((corner, size)) = s.place {
            gui.send(Command::LiveWindow(sidestick_core::config::WindowPlace {
                x: corner.x.round() as i32,
                y: corner.y.round() as i32,
                width: size.x.round().max(0.0) as u32,
                height: size.y.round().max(0.0) as u32,
                maximized: false,
            }));
        }
    }

    pub fn open(&self) -> bool {
        self.shared.lock().map(|s| s.open).unwrap_or(false)
    }

    /// Whether it has the focus, and whether Ctrl is down in it (press to find, from this window).
    pub fn focus(&self) -> (bool, bool) {
        self.shared
            .lock()
            .map(|s| (s.open && s.focused, s.open && s.ctrl))
            .unwrap_or_default()
    }

    /// The tip to show in this window, or none (asked each frame of the main window).
    pub fn ask_tip(&self, tip: Option<LiveTip>) {
        if let Ok(mut s) = self.shared.lock()
            && s.tip != tip
        {
            if s.tip.is_none() {
                s.tip_for_good = true;
            }
            s.tip = tip;
        }
    }

    /// The tip closed with "Got it" in this window, once: whether for good.
    pub fn take_tip_closed(&self) -> Option<bool> {
        self.shared
            .lock()
            .ok()
            .and_then(|mut s| s.tip_closed.take())
    }

    /// Where Ctrl + click on an axis asked the main window to go, once.
    pub fn take_jump(&self) -> Option<Place> {
        self.shared.lock().ok().and_then(|mut s| s.jump.take())
    }

    fn toggle(&self) {
        if let Ok(mut s) = self.shared.lock() {
            s.open = !s.open;
            s.owned = false;
            s.opened_at = s.place;
            s.focused = false;
            s.fit_until = (s.open && s.place.is_none())
                .then(|| std::time::Instant::now() + std::time::Duration::from_secs(1));
        }
    }

    /// The controller hears when the engine should hand over the outputs: while the window shows (never from
    /// the tray, where it's gone with the main window).
    pub fn sync(&mut self, shows: bool, gui: &GuiSide) {
        if shows != self.asked {
            self.asked = shows;
            // Shown again later, it's a new window: owned again.
            if !shows && let Ok(mut s) = self.shared.lock() {
                s.owned = false;
                s.focused = false;
            }
            if !shows {
                self.save(gui);
            }
            gui.send(Command::LiveOutput(shows));
        }
    }

    /// The window, while open: called each frame of the main window (a viewport not called for closes).
    pub fn show(&self, ctx: &egui::Context, w: &Words, gui: &GuiSide) {
        let Ok(shared) = self.shared.lock() else {
            return;
        };
        if !shared.open {
            return;
        }
        let place = shared.opened_at;
        drop(shared);
        // Our own title bar says the app's name (no Windows frame: DESIGN.md "Our own title bar");
        // "Live output" is our own header, under it. The Windows title stays the app's name: `own`
        // finds the window by it. One title, Off or On: the builder never changes.
        let title = w.get("app.name", &[]);
        let mut builder = egui::ViewportBuilder::default()
            .with_title(title)
            .with_decorations(false)
            .with_min_inner_size(MIN_SIZE)
            .with_taskbar(false);
        builder = match place {
            Some((corner, size)) => builder.with_position(corner).with_inner_size(size),
            None => builder.with_inner_size(SIZE),
        };
        let words = w.clone();
        let handle = gui.live_handle();
        let shared = Arc::clone(&self.shared);
        let bar = Arc::clone(&self.bar);
        let trace = Arc::clone(&gui.watch().trace);
        // Immediate: drawn inside the main window's frame, the two windows have one paint to wait for (this file's header).
        ctx.show_viewport_immediate(viewport_id(), builder, move |ui, _class| {
            let _frame_timed = trace.frame(crate::frame_trace::Window::Live);
            if trace.is_on() {
                trace.causes(
                    crate::frame_trace::Window::Live,
                    crate::window::cause_names(ui.ctx()),
                );
            }
            window(ui, &words, &handle, &shared, &bar);
        });
    }
}

/// The window's content, in its own viewport.
fn window(
    ui: &mut egui::Ui,
    w: &Words,
    handle: &LiveHandle,
    shared: &Mutex<Shared>,
    bar: &Mutex<crate::title_bar::TitleBar>,
) {
    let ctx = ui.ctx().clone();
    let (close, outer, inner, monitor, focused, ctrl) = ctx.input(|i| {
        let v = i.viewport();
        (
            v.close_requested(),
            v.outer_rect,
            v.inner_rect,
            v.monitor_size,
            i.focused,
            i.modifiers.ctrl,
        )
    });
    let fitting = (shared.lock().ok())
        .and_then(|s| s.fit_until)
        .is_some_and(|t| std::time::Instant::now() < t);
    if let Ok(mut s) = shared.lock() {
        if close {
            s.open = false;
        }
        s.focused = focused && !close;
        s.ctrl = ctrl;
        if let (Some(outer), Some(inner)) = (outer, inner) {
            s.place = Some((outer.min, inner.size()));
        }
        if !s.owned {
            s.owned = own(&w.get("app.name", &[]));
        }
    }
    let state = handle.state();
    let off = state != EngineState::On;
    let outputs = handle.outputs();
    let mix = handle.mix();
    let mut jump = None;
    if let Ok(mut bar) = bar.lock() {
        crate::title_bar::show(ui, w, &mut bar, crate::title_bar::Kind::Live, None, None);
    }
    header(ui, w, &mix, off);
    egui::CentralPanel::default()
        .frame(Frame::new().inner_margin(Margin::same(16)).fill(DARK.bg))
        .show(ui, |ui| {
            if outputs.devices.is_empty() && outputs.keys.is_none() {
                let line = if off { "live.off" } else { "live.none" };
                ui.label(RichText::new(w.get(line, &[])).color(DARK.muted));
                return;
            }
            // A solid scroll bar, there whenever something is below the edge, not one that shows only on hover: nothing
            // hides unseen.
            // Bright enough to catch the eye: the handle in the text colors.
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                foreground_color: true,
                bar_width: 8.0,
                ..egui::style::ScrollStyle::solid()
            };
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.inactive.fg_stroke.color = DARK.muted;
            widgets.hovered.fg_stroke.color = DARK.text;
            widgets.active.fg_stroke.color = DARK.text;
            let scroll = egui::ScrollArea::vertical().show(ui, |ui| {
                if let Some(keys) = &outputs.keys {
                    keys_card(ui, w, keys, off);
                    ui.add_space(18.0);
                }
                for device in &outputs.devices {
                    // Off: what vJoy holds once let go (point 5), grayed.
                    let neutral;
                    let shown = if off {
                        neutral = device.neutral();
                        &neutral
                    } else {
                        device
                    };
                    card(ui, w, shown, &mix, &mut jump, off);
                    // The cards well apart (point 2: room to spare, readability first).
                    ui.add_space(18.0);
                }
            });
            // Just opened: taller until every card shows, within the screen (a one-time size, never the builder's).
            let missing = scroll.content_size.y - scroll.inner_rect.height();
            if fitting
                && missing > 0.5
                && let Some(inner) = inner
            {
                let most = monitor.map_or(f32::INFINITY, |m| m.y - 80.0);
                let height = (inner.height() + missing).min(most);
                if height > inner.height() + 0.5 {
                    ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(Vec2::new(
                        inner.width(),
                        height,
                    )));
                }
            }
        });
    if jump.is_some()
        && let Ok(mut s) = shared.lock()
    {
        s.jump = jump;
        // The main window takes it at its next frame: now. It comes forward from here, at once: from its own frame,
        // it could wait (tray.rs, `focus_main`).
        crate::tray::focus_main();
        ctx.request_repaint_of(egui::ViewportId::ROOT);
    }
    tip(&ctx, shared);
    // Woken by the engine while On; a look now and then for On / Off (its title follows from the main window).
    ctx.request_repaint_after(std::time::Duration::from_millis(250));
}

/// The tip the main window asked for (DESIGN.md "Live output display", point 7): it's about the whole window, so
/// the cards stay readable under a light shade and the tip sits in the middle, as the main window's tips look.
fn tip(ctx: &egui::Context, shared: &Mutex<Shared>) {
    let Some((tip, mut for_good)) =
        (shared.lock().ok()).and_then(|s| Some((s.tip.clone()?, s.tip_for_good)))
    else {
        return;
    };
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("live-tip-shade"))
        .order(egui::Order::Tooltip)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            // Takes every click: the cards wait.
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click_and_drag());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(110));
        });
    let width = (screen.width() - 32.0).min(340.0);
    let mut closed = false;
    egui::Area::new(egui::Id::unique("live-tip"))
        .order(egui::Order::Debug)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE, DARK.muted))
                .corner_radius(CornerRadius::same(CARD_RADIUS))
                .inner_margin(Margin::symmetric(16, 14))
                .show(ui, |ui| {
                    ui.set_width(width - 32.0);
                    crate::theme::tip_title(ui, tip.title.as_str());
                    ui.add_space(6.0);
                    crate::theme::tip_body(ui, &tip.body);
                    ui.add_space(10.0);
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut for_good, &tip.never_again);
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui.button(&tip.got_it).clicked() {
                                closed = true;
                            }
                        });
                    });
                });
        });
    if let Ok(mut s) = shared.lock() {
        s.tip_for_good = for_good;
        if closed {
            s.tip = None;
            s.tip_closed = Some(for_good);
            // The main window keeps the tips: it hears it now.
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

/// The keyboard and mouse: the keys and mouse buttons held, as chips; held while the
/// profile's game isn't in front, they're not sent, and the card says so. Off: nothing held.
fn keys_card(ui: &mut egui::Ui, w: &Words, keys: &LiveKeys, off: bool) {
    let fade = |c: Color32| if off { c.gamma_multiply(0.45) } else { c };
    Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(w.get("live.keys", &[]))
                    .strong()
                    .color(fade(DARK.text)),
            );
            ui.add_space(8.0);
            let texts: Vec<String> = if off {
                Vec::new()
            } else {
                (keys.keys.iter().map(ToString::to_string))
                    .chain(keys.mouse.iter().map(|&b| {
                        w.get("live.mouse", &[("button", &crate::describe::mouse(w, b))])
                    }))
                    .collect()
            };
            let held = !texts.is_empty();
            let _ = chip_band(ui, texts, &fade);
            // Its line always takes its room, shown or not, so the card never changes height.
            let color = if held && !keys.sent {
                DARK.muted
            } else {
                Color32::TRANSPARENT
            };
            ui.add(
                egui::Label::new(RichText::new(w.get("live.not_sent", &[])).color(color))
                    .truncate(),
            );
        });
}

/// One vJoy device: its name, every axis it drives as a bar, then what's pressed (point 3).
/// Ctrl + click on an axis puts where it's driven from in `jump`.
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    device: &LiveDevice,
    mix: &LiveMix,
    jump: &mut Option<Place>,
    off: bool,
) {
    let drivers = mix.drivers.get(&device.vjoy);
    let fade = |c: Color32| if off { c.gamma_multiply(0.45) } else { c };
    Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, DARK.line))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(Margin::same(CARD_MARGIN))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if let Some(drivers) = drivers {
                driver_line(ui, drivers, &fade);
            }
            let name = w.get("live.vjoy", &[("n", &device.vjoy.to_string())]);
            ui.label(RichText::new(name).strong().color(fade(DARK.text)));
            ui.add_space(8.0);
            for axis in &device.axes {
                let row = ui.horizontal(|ui| {
                    let label = crate::describe::axis(w, axis.axis);
                    ui.add_sized(
                        [64.0, 18.0],
                        egui::Label::new(RichText::new(label).color(fade(DARK.muted))),
                    );
                    let value = live_lines::percent(axis.value, axis.one_sided, axis.decimals);
                    let value = format!("{} %", w.number(value, axis.decimals.into()));
                    // Room for "-100 %", or "-12.6 %".
                    let room = if axis.decimals == 0 { 48.0 } else { 66.0 };
                    let bar_width = (ui.available_width() - room - 8.0).max(40.0);
                    bar(ui, bar_width, axis.value, axis.one_sided, fade);
                    ui.add_sized(
                        [room, 18.0],
                        egui::Label::new(RichText::new(value).color(fade(DARK.text)).monospace()),
                    );
                });
                // Ctrl + click jumps to the input driving it in the active modes, said on hover
                // (not while Off); no hint where nothing drives it. vJoy's own number isn't shown.
                let target = sidestick_core::output::VJoyAxis {
                    device: sidestick_core::output::VJoyId(device.vjoy),
                    axis: axis.axis,
                };
                let place = (mix.places)
                    .get(&sidestick_core::output::Output::VJoyAxis(target))
                    .copied();
                let response = row.response.interact(Sense::click());
                let response = if off || place.is_none() {
                    response
                } else {
                    response.hint(w.get("live.jump", &[]))
                };
                if response.clicked() && ui.input(|i| i.modifiers.ctrl) && place.is_some() {
                    *jump = place;
                }
            }
            ui.add_space(8.0);
            chips(ui, w, device, mix, jump, fade);
        });
}

/// An axis's bar: the track, a center tick, the value filled from the middle; one-sided, filled from the left, no
/// tick (its rest is the left end).
fn bar(
    ui: &mut egui::Ui,
    width: f32,
    value: f64,
    one_sided: bool,
    fade: impl Fn(Color32) -> Color32,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, 10.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(3), fade(DARK.panel));
    let mid = if one_sided {
        rect.left()
    } else {
        rect.center().x
    };
    let x = egui::lerp(
        rect.left()..=rect.right(),
        ((value.clamp(-1.0, 1.0) + 1.0) / 2.0) as f32,
    );
    let fill = egui::Rect::from_x_y_ranges(mid.min(x)..=mid.max(x), rect.y_range());
    p.rect_filled(fill, CornerRadius::same(2), fade(DARK.ok));
    if one_sided {
        return;
    }
    p.line_segment(
        [
            Pos2::new(mid, rect.top() - 3.0),
            Pos2::new(mid, rect.bottom() + 3.0),
        ],
        Stroke::new(1.0, fade(DARK.faint)),
    );
}

/// The buttons and hats pressed, in number order. Ctrl + click on one puts where it's driven from in `jump` (as for an
/// axis; held inputs, later, keep them there to click).
fn chips(
    ui: &mut egui::Ui,
    w: &Words,
    device: &LiveDevice,
    mix: &LiveMix,
    jump: &mut Option<Place>,
    fade: impl Fn(Color32) -> Color32,
) {
    use sidestick_core::output::{Output, VJoyButton, VJoyHat, VJoyId};
    let vjoy = VJoyId(device.vjoy);
    let chips = live_lines::chips(device);
    let texts = (chips.iter())
        .map(|chip| match *chip {
            Chip::Button(n) => n.to_string(),
            Chip::Hat(n, arrow) => w.get(
                "live.hat",
                &[("n", &n.to_string()), ("arrow", &arrow.to_string())],
            ),
        })
        .collect();
    let ctrl = ui.input(|i| i.modifiers.ctrl);
    for (chip, response) in chips.iter().zip(chip_band(ui, texts, &fade)) {
        let output = match *chip {
            Chip::Button(button) => Output::VJoyButton(VJoyButton {
                device: vjoy,
                button,
            }),
            Chip::Hat(hat, _) => Output::VJoyHat(VJoyHat { device: vjoy, hat }),
        };
        let Some(&place) = mix.places.get(&output) else {
            continue;
        };
        let response = response.hint(w.get("live.jump", &[]));
        if response.clicked() && ctrl {
            *jump = Some(place);
        }
    }
}

/// Chips in a band of fixed height, so the window doesn't jump as they come and go (point 3); each chip's response,
/// clickable.
fn chip_band(
    ui: &mut egui::Ui,
    texts: Vec<String>,
    fade: &impl Fn(Color32) -> Color32,
) -> Vec<egui::Response> {
    let (rect, _) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), CHIPS_HEIGHT),
        Sense::hover(),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(rect)
            .layout(egui::Layout::left_to_right(egui::Align::Center).with_main_wrap(false)),
    );
    child.set_clip_rect(rect);
    let mut responses = Vec::new();
    for text in texts {
        let frame = Frame::new()
            .fill(fade(DARK.ok.gamma_multiply(0.25)))
            .stroke(Stroke::new(OUTLINE, fade(DARK.ok)))
            .corner_radius(CornerRadius::same(4))
            .inner_margin(Margin::symmetric(8, 2))
            .show(&mut child, |ui| {
                ui.label(RichText::new(text).color(fade(DARK.text)));
            });
        responses.push(frame.response.interact(Sense::click()));
    }
    responses
}

/// The on-air button, right of the switch (point 1): grayed and not clickable unless On, lit in the On green
/// while On, pressed while the window is open. A click opens or closes the window.
/// `anchors`: the window's tip anchors; the button is the "onair" tip's while it's lit (DESIGN.md "Live output
/// display", point 7).
pub fn on_air(
    ui: &mut egui::Ui,
    w: &Words,
    state: EngineState,
    live: &LiveUi,
    anchors: &mut std::collections::BTreeMap<&'static str, egui::Rect>,
) {
    let on = state == EngineState::On;
    let open = live.open();
    let size = Vec2::new(30.0, 26.0);
    let sense = if on { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    if on {
        anchors.insert("onair", rect);
    }
    let color = if on {
        DARK.ok
    } else {
        DARK.faint.gamma_multiply(0.6)
    };
    let p = ui.painter();
    if on && open {
        p.rect_filled(rect, CornerRadius::same(6), DARK.ok.gamma_multiply(0.15));
        p.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(OUTLINE * 2.0, DARK.ok),
            egui::StrokeKind::Inside,
        );
    } else if on && response.hovered() {
        p.rect_stroke(
            rect,
            CornerRadius::same(6),
            Stroke::new(OUTLINE, DARK.text),
            egui::StrokeKind::Inside,
        );
    }
    broadcast(p, rect.center(), color);
    let response = response.hint(w.get("live.button", &[]));
    if response.clicked() {
        live.toggle();
    }
}

/// `((•))`, drawn (crisp at every scale): a dot and two arcs on each side.
fn broadcast(p: &egui::Painter, c: Pos2, color: Color32) {
    p.circle_filled(c, 2.2, color);
    let stroke = Stroke::new(1.6, color);
    for radius in [5.5_f32, 9.5] {
        for side in [-1.0_f32, 1.0] {
            let points: Vec<Pos2> = (0..=8)
                .map(|i| {
                    let a = (-45.0 + 90.0 * i as f32 / 8.0).to_radians();
                    Pos2::new(c.x + side * radius * a.cos(), c.y + radius * a.sin())
                })
                .collect();
            p.add(egui::Shape::line(points, stroke));
        }
    }
}

/// Makes the live output window an owned window of the main one (Windows keeps an owned window above its owner:
/// "always above the main window", no pin). Found by its title; true once done.
fn own(title: &str) -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GWLP_HWNDPARENT, GetWindowThreadProcessId, SetWindowLongPtrW,
    };
    let Some(main) = crate::tray::main_hwnd() else {
        return false;
    };
    // The same title as the main window ("SideStick" in the Windows title bar): ours is the
    // other window of this process with it (a folder named SideStick in Explorer isn't).
    let wide: Vec<u16> = title.encode_utf16().chain([0]).collect();
    let mut hwnd = std::ptr::null_mut();
    loop {
        hwnd =
            unsafe { FindWindowExW(std::ptr::null_mut(), hwnd, std::ptr::null(), wide.as_ptr()) };
        if hwnd.is_null() {
            return false;
        }
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if hwnd != main && pid == std::process::id() {
            unsafe { SetWindowLongPtrW(hwnd, GWLP_HWNDPARENT, main as isize) };
            return true;
        }
    }
}

/// The window's own header (the Windows title bar only says "SideStick"): "Live output" on the
/// left ("· Off" while Off), the mix written out on the right in the modes' colors ("Combat + Missile"), then one line
/// per mode layer in its mode's color, the base on top, each temporary mode below it (point 4).
fn header(ui: &mut egui::Ui, w: &Words, mix: &LiveMix, off: bool) {
    let fade = |c: Color32| if off { c.gamma_multiply(0.45) } else { c };
    // A fixed height, drawn by hand: a panel sized by its content (resizable, remembering its height) made the
    // window grow taller by itself, frame after frame.
    const ROW: f32 = 32.0;
    const GAP: f32 = 2.0;
    let height = ROW + mix.layers.len() as f32 * (LAYER_LINE + GAP);
    egui::Panel::top("live mode layers")
        .frame(Frame::new().fill(DARK.panel))
        .resizable(false)
        .exact_size(height)
        .show_separator_line(false)
        .show(ui, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(ui.available_width(), height), Sense::hover());
            let font = egui::TextStyle::Body.resolve(ui.style());
            let mut job = egui::text::LayoutJob::default();
            for (i, layer) in mix.layers.iter().enumerate() {
                let format = |color| egui::TextFormat::simple(font.clone(), color);
                if i > 0 {
                    job.append(" + ", 0.0, format(fade(DARK.muted)));
                }
                job.append(&layer.name, 0.0, format(fade(color(layer.color))));
            }
            let p = ui.painter();
            let name = w.get(
                if off {
                    "live.header_off"
                } else {
                    "live.header"
                },
                &[],
            );
            // A heading, in the titles' gray (the style guide).
            let strong = crate::theme::font(crate::look::TextSize::Heading);
            let title = ui.fonts_mut(|f| f.layout_no_wrap(name, strong, fade(DARK.muted)));
            let title_at = Pos2::new(
                rect.left() + 16.0,
                rect.top() + (ROW - title.size().y) / 2.0,
            );
            p.galley(title_at, title, DARK.text);
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            let at = Pos2::new(
                rect.right() - 16.0 - galley.size().x,
                rect.top() + (ROW - galley.size().y) / 2.0,
            );
            p.galley(at, galley, DARK.text);
            for (i, layer) in mix.layers.iter().enumerate() {
                let y = rect.top() + ROW + i as f32 * (LAYER_LINE + GAP);
                let line = egui::Rect::from_x_y_ranges(rect.x_range(), y..=y + LAYER_LINE);
                p.rect_filled(line, CornerRadius::ZERO, fade(color(layer.color)));
            }
        });
}

/// On top of a card, edge to edge (point 3): one segment per real device driving it, in its color, its name on
/// hover. Drawn over the card's top margin, so the card's height never changes with it.
fn driver_line(ui: &mut egui::Ui, drivers: &[LiveDriver], fade: &impl Fn(Color32) -> Color32) {
    let inner = ui.max_rect();
    let margin = f32::from(CARD_MARGIN);
    let (left, right) = (inner.left() - margin, inner.right() + margin);
    let top = inner.top() - margin;
    let parts = live_lines::segments(left, right, drivers.len());
    let last = parts.len().saturating_sub(1);
    for (i, (driver, (x0, x1))) in drivers.iter().zip(parts).enumerate() {
        let rect = egui::Rect::from_min_max(Pos2::new(x0, top), Pos2::new(x1, top + LINE));
        let corners = CornerRadius {
            nw: if i == 0 { CARD_RADIUS } else { 0 },
            ne: if i == last { CARD_RADIUS } else { 0 },
            sw: 0,
            se: 0,
        };
        ui.painter()
            .rect_filled(rect, corners, fade(crate::theme::device(driver.color)));
        let _ = ui
            .interact(rect, ui.scope_id().with(("driver", i)), Sense::hover())
            .hint(driver.label.clone());
    }
}

fn color(c: sidestick_core::led::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// Hold inputs' orange line in the header while the inputs are held (DESIGN.md "Hold inputs" (2): never forgotten):
/// "Inputs held: Ctrl+Shift+A to let go" (the user's own combination). A click on it lets go too. Drawn right of the on-air button (the header runs right
/// to left).
pub fn held_line(ui: &mut egui::Ui, w: &Words, live: &LiveUi, out: &mut Vec<Command>) {
    if !live.held.get() {
        return;
    }
    let orange = crate::theme::level(sidestick_core::level::Level::Orange);
    let line = egui::Button::new(
        RichText::new(w.get("hold.held", &[("key", &live.hold_key.borrow())])).color(orange),
    )
    .fill(Color32::TRANSPARENT)
    .stroke(Stroke::new(OUTLINE * 2.0, orange))
    .corner_radius(CornerRadius::same(6));
    if ui.add(line).hint(w.get("hold.click", &[])).clicked() {
        out.push(Command::LetGo);
    }
    ui.add_space(4.0);
}
