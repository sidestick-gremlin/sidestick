//! The LED canvas (N steps 2 and 3; DESIGN.md "The LED canvas"; EDGE_CASES G7 to G12), floating over the view as the
//! other editors. Two ways in:
//! - **the device's setup**, from a device card's "Setup LEDs": the devices with LEDs in the left column, one canvas
//!   per device on a dotted snap grid, the LEDs as rounded squares (drag to move, Ctrl+click or a box to select,
//!   "Group": the device's groups), the closed "Not placed" tray, Find my LEDs, "This device has no LEDs";
//! - **a layer's colors**, from the mode tree editor's "LED layer" (point 14): the modes then the device's own colors in the
//!   left column, then the devices set up; the places and names read-only, a color picker, colors from a layer
//!   below muted with where they come from, the live buttons' marks; the profile's own copy of a device's groups
//!   made, edited and dropped here.
//!
//! A click on a square blinks it on the device either way. Every edit is a [`LedCommand`]; what it shows on the
//! devices is a [`LedCover`] the controller hands to the one LED writer. The pure logic is in [`crate::led_canvas`].

use std::time::{Duration, Instant};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, RichText, Sense,
    Shape, Stroke, StrokeKind, Vec2,
};
use sidestick_core::input::DeviceId;
use sidestick_core::led::{Color, DeviceLed, LedId};
use sidestick_core::level::Level;
use sidestick_core::profile::{ItemId, LedTarget};

use crate::i18n::Words;
use crate::led_canvas::{self as logic, BLINK_FOR, Shows};
use crate::look::TextSize;
use crate::model::{
    Command, DeviceView, LedCanvas, LedCommand, LedCover, LedGroupLine, LedLayer, LedPaint,
    LedSpot, PaintFrom,
};
use crate::theme::SizedText;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

/// One grid cell, and the square in it.
const CELL: f32 = 52.0;
const SQUARE: f32 = 28.0;
const LEFT_WIDTH: f32 = 180.0;
const PANEL_WIDTH: f32 = 230.0;
/// The canvas's room at least: 12 by 7 cells.
const MIN_CELLS: (i32, i32) = (12, 7);
const CHIP: f32 = 22.0;
/// Room above the grid's first row, for a group's name.
const TOP: f32 = 16.0;

/// What the canvas edits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Layer {
    /// The device's setup: places, names, the device's groups and its own colors (its baseline, under every profile).
    #[default]
    Setup,
    /// The view's mode's colors (the profile's), and the profile's own copy of the groups.
    Mode,
}

#[derive(Default)]
pub(crate) struct LedUi {
    open: bool,
    /// Its walk's spots and its "?" (DESIGN.md "Each editor's help" point 6): the setup's canvas only.
    pub(crate) walk: crate::walk_spots::WalkSpots,
    layer: Layer,
    /// A device's setup opened from a layer ("Set up its LEDs"): "← Back" goes back to it.
    back: Option<Layer>,
    /// A mode clicked in the left column: the window looks through it (its hidden ID).
    pub(crate) look: Option<ItemId>,
    device: Option<DeviceId>,
    selection: Vec<LedId>,
    /// The group whose frame was clicked: its panel shows.
    group: Option<ItemId>,
    drag: Option<Drag>,
    /// A box dragged on the empty canvas: where it started, in cells.
    boxing: Option<(f32, f32)>,
    tray_open: bool,
    /// Find my LEDs' page while it runs.
    find: Option<usize>,
    /// A click's blink and when it started.
    blink: Option<(DeviceLed, Instant)>,
    /// The last cover sent.
    sent: LedCover,
    /// The selected LED's name being typed, for which LED.
    name: Option<(LedId, String)>,
    /// "Group" clicked: the new group's name; or a group being renamed.
    group_name: Option<(Option<ItemId>, String, bool)>,
    ask_delete: Option<ItemId>,
    /// "Use the device's groups" asked: the copy has groups the device hasn't.
    ask_drop: bool,
    /// Where the canvas and the tray were drawn this frame (a drop's target).
    canvas_rect: Option<Rect>,
    tray_rect: Option<Rect>,
    /// "← Home": the window closes the editors and goes home.
    pub(crate) go_home: bool,
    /// Opened by a device's setup (DESIGN.md "The doctor" point 9, step 4): this device alone, trimmed (no left column,
    /// no location bar: the device's name is the title; no app signals: app-wide, not the device's).
    single: bool,
    /// Opened from the doctor's "LEDs to set up" card, one device after the other: this one's place ("1 of 3").
    pub(crate) turn: Option<(usize, usize)>,
    /// The setup just closed: finished ("Done") or not (Escape: a walk ends there).
    pub(crate) closed: Option<bool>,
    /// The setup just closed, on this device: its card's "Setup done" once its LEDs are set up.
    pub(crate) single_closed: Option<DeviceId>,
}

/// LEDs being dragged: from the canvas (moved together) or from the tray / Find my LEDs' strip (one).
struct Drag {
    leds: Vec<LedId>,
    from_canvas: bool,
    start: Pos2,
}

impl LedUi {
    /// Opened on a device (its card's "Setup LEDs"): global, every device with LEDs in the left column, the same in
    /// every mode.
    pub(crate) fn open(&mut self, device: DeviceId, out: &mut Vec<Command>) {
        *self = Self {
            open: true,
            device: Some(device),
            ..Self::default()
        };
        out.push(Command::LedCanvas(true));
    }

    /// Opened by a device's setup, its LED section: the canvas trimmed to that device (point 9, step 4).
    pub(crate) fn open_single(&mut self, device: DeviceId, out: &mut Vec<Command>) {
        self.open(device, out);
        self.single = true;
    }

    /// Opened by the mode tree editor's "LED layer" (point 14): the mode's colors (the window looks through it).
    pub(crate) fn open_layer(&mut self, out: &mut Vec<Command>) {
        *self = Self {
            open: true,
            layer: Layer::Mode,
            ..Self::default()
        };
        out.push(Command::LedCanvas(true));
    }

    /// Open as a device's LED setup (not the canvas from a mode's layer).
    pub(crate) fn is_setup_open(&self) -> bool {
        self.open && self.single
    }

    pub(crate) fn is_open(&self) -> bool {
        self.open
    }

    /// Its walk while its canvas shows LEDs (`tutorial::WALKS`): the setup's, or "LEDs in a mode" in a mode's layer.
    pub(crate) fn walk_name(&self) -> Option<&'static str> {
        let name = match self.in_layer() {
            true => "walk_led_layer",
            false => "walk_leds",
        };
        self.walk.at(0).is_some().then_some(name)
    }

    /// Its "?" clicked: its walk again.
    pub(crate) fn take_walk_again(&mut self) -> Option<&'static str> {
        let walk = self.walk_name()?;
        self.walk.take_again().then_some(walk)
    }

    fn in_layer(&self) -> bool {
        self.layer != Layer::Setup
    }

    /// The layer a color picked goes to: the mode's, or the device's own colors in its setup.
    fn paint_layer(&self, view: &DeviceView) -> LedLayer {
        match self.layer {
            Layer::Setup => LedLayer::AllProfiles,
            Layer::Mode => LedLayer::Mode(view.mode),
        }
    }

    /// The groups shown: in a mode's layer the profile's own copy if it has one, else the device's.
    fn groups<'a>(&self, c: &'a LedCanvas) -> &'a [LedGroupLine] {
        match (&c.copy, self.layer) {
            (Some(copy), Layer::Mode) => copy,
            _ => &c.groups,
        }
    }

    /// An LED's group among the ones shown.
    fn group_of(&self, c: &LedCanvas, s: &LedSpot) -> Option<ItemId> {
        if self.layer == Layer::Mode && c.copy.is_some() {
            s.copy_group
        } else {
            s.group
        }
    }

    /// Groups can be edited here: the device's in its setup, the profile's copy in a mode's layer (point 14).
    fn groups_editable(&self, c: &LedCanvas) -> bool {
        match self.layer {
            Layer::Setup => true,
            Layer::Mode => c.copy.is_some(),
        }
    }

    /// A group edit goes to the profile's copy (a mode's layer), else to the device's.
    fn copy(&self) -> bool {
        self.layer == Layer::Mode
    }

    /// The devices the left column lists: every device with LEDs in the setup; in a layer, not the ones with no LEDs
    /// (point 14, G12); in a mode's, the profile's only (its colors never reach another), as the LED action's picker; one
    /// that left it stays listed while this layer colors it, so those colors can be cleared, and while it's shown (its last
    /// color cleared, the canvas doesn't jump away).
    fn listed<'a>(&self, view: &'a DeviceView) -> impl Iterator<Item = &'a LedCanvas> {
        let layer = self.in_layer();
        let mode = self.layer == Layer::Mode;
        let shown = self.device;
        (view.leds.iter()).filter(move |c| {
            let kept = c.member || c.painted_here() || shown == Some(c.device);
            !(layer && c.no_leds) && !(mode && !kept)
        })
    }

    /// Closed by "Done" (`finished`), Escape or "← Home".
    fn close_as(&mut self, finished: bool, out: &mut Vec<Command>) {
        if self.single {
            self.closed = Some(finished);
            self.single_closed = self.device;
        }
        self.close(out);
    }

    fn close(&mut self, out: &mut Vec<Command>) {
        self.open = false;
        self.find = None;
        self.blink = None;
        self.sent = LedCover::default();
        // The controller clears the cover: the LEDs are handed back (point 9).
        out.push(Command::LedCanvas(false));
    }
}

fn color(c: Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// The floating card, while open.
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    profile: &str,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    lu.walk.clear();
    if !lu.open {
        return;
    }
    if lu
        .device
        .is_none_or(|d| !lu.listed(view).any(|c| c.device == d))
    {
        let first = lu.listed(view).next().map(|c| c.device);
        lu.device = first;
        lu.selection.clear();
        lu.find = None;
    }
    let canvas = lu
        .device
        .and_then(|d| view.leds.iter().find(|c| c.device == d));
    if let Some(c) = canvas {
        lu.selection.retain(|l| c.spots.iter().any(|s| s.led == *l));
        if lu
            .group
            .is_some_and(|g| !lu.groups(c).iter().any(|x| x.id == g))
        {
            lu.group = None;
        }
    }
    send_cover(ctx, canvas, lu, out);
    // Not while a group is named, a field typed in or a dropdown open, nor under a question or App signals (else both
    // close at once).
    if lu.ask_delete.is_none()
        && !lu.ask_drop
        && lu.group_name.is_none()
        && theme::escape_closes(ctx)
    {
        lu.close_as(false, out);
        return;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("leds-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        });
    let room = (screen.size() - Vec2::new(LEFT_WIDTH + PANEL_WIDTH + 140.0, 260.0)).max(Vec2::new(
        MIN_CELLS.0 as f32 * CELL,
        MIN_CELLS.1 as f32 * CELL,
    ));
    let mut walk_here = false;
    let card = egui::Area::new(egui::Id::unique("leds"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    header(ui, w, view, profile, canvas, lu, out);
                    ui.add_space(12.0);
                    ui.horizontal_top(|ui| {
                        if !lu.single {
                            ui.vertical(|ui| {
                                ui.set_width(LEFT_WIDTH);
                                left_column(ui, w, view, lu);
                            });
                            ui.add_space(12.0);
                        }
                        let layer = lu.in_layer();
                        ui.vertical(|ui| match canvas {
                            Some(c) if c.no_leds && !layer => {
                                ui.set_min_size(room);
                                ui.label(
                                    RichText::new(w.get("leds.no_leds_said", &[]))
                                        .color(DARK.muted),
                                );
                                ui.add_space(8.0);
                                if ui.button(w.get("leds.has_leds", &[])).clicked() {
                                    out.push(Command::Led(LedCommand::NoLeds {
                                        device: c.device,
                                        no: false,
                                    }));
                                }
                            }
                            // Point 14: a device without its LED setup can't be colored yet.
                            Some(c) if !c.setup_done && layer => {
                                ui.set_min_size(room);
                                ui.label(
                                    RichText::new(w.get("leds.set_up_first_line", &[]))
                                        .color(theme::YELLOW),
                                );
                                ui.add_space(8.0);
                                if ui.button(w.get("leds.set_up_first", &[])).clicked() {
                                    set_up(lu, c.device);
                                }
                            }
                            Some(c) => {
                                if lu.find.is_some() {
                                    find_bar(ui, w, c, lu);
                                }
                                let b = ui.scope(|ui| board(ui, w, c, room, lu)).response.rect;
                                // Its walk: the setup's (LEDs to place) or a mode's layer's ("LEDs in a mode").
                                walk_here = true;
                                lu.walk.mark(0, b);
                                if layer {
                                    ui.add_space(8.0);
                                    ui.label(
                                        RichText::new(w.get("leds.layer_places", &[]))
                                            .color(DARK.faint),
                                    );
                                } else {
                                    tray(ui, w, c, lu);
                                }
                            }
                            None => {
                                ui.set_min_size(room);
                                ui.label(
                                    RichText::new(w.get("leds.no_device", &[])).color(DARK.muted),
                                );
                            }
                        });
                        if let Some(c) =
                            canvas.filter(|c| if layer { c.setup_done } else { !c.no_leds })
                        {
                            ui.add_space(16.0);
                            let panel = ui.vertical(|ui| {
                                ui.set_width(PANEL_WIDTH);
                                side_panel(ui, w, view, c, lu, out);
                            });
                            lu.walk.mark(1, panel.response.rect);
                        }
                    });
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        let hint = if lu.in_layer() {
                            "leds.layer_hint"
                        } else {
                            "leds.hint"
                        };
                        ui.label(RichText::new(w.get(hint, &[])).color(DARK.muted));
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            // In a walk, "Done" goes on to the next device; a "Close" beside it ends the walk.
                            if ui.button(w.get("leds.done", &[])).clicked() {
                                lu.close_as(true, out);
                            }
                            // Its walk again, before Done (as every editor's).
                            if walk_here {
                                let help = ui
                                    .button(w.get("tip.help", &[]))
                                    .hint(w.get("tip.walk.again", &[]));
                                // The last step: the setup's third, the layer's fourth.
                                let last = if lu.in_layer() { 3 } else { 2 };
                                lu.walk.mark(last, help.rect);
                                if help.clicked() {
                                    lu.walk.ask_again();
                                }
                            }
                            if lu.turn.is_some()
                                && ui.button(w.get("device_setup.close", &[])).clicked()
                            {
                                lu.close_as(false, out);
                            }
                        });
                    });
                });
        });
    if walk_here {
        lu.walk.whole(card.response.rect);
    }
    if let Some(c) = canvas {
        drop_dragged(ctx, c, lu, out);
        ask_delete(ctx, w, c, lu, out);
        ask_drop(ctx, w, c, lu, out);
    }
}

/// What the devices should show now (Find my LEDs' page, a click's blink): sent when it changes.
fn send_cover(
    ctx: &egui::Context,
    canvas: Option<&LedCanvas>,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    if lu.blink.is_some_and(|(_, at)| at.elapsed() >= BLINK_FOR) {
        lu.blink = None;
    }
    let mut cover = match (canvas, lu.find) {
        (Some(c), Some(page)) => logic::find_cover(c.device, &addresses(c), page),
        _ => LedCover::default(),
    };
    if let Some((led, at)) = lu.blink {
        cover = logic::with_blink(cover, led);
        ctx.request_repaint_after(
            BLINK_FOR.saturating_sub(at.elapsed()) + Duration::from_millis(20),
        );
    }
    if cover != lu.sent {
        lu.sent = cover.clone();
        out.push(Command::LedCover(cover));
    }
}

fn addresses(c: &LedCanvas) -> Vec<LedId> {
    c.spots.iter().map(|s| s.led).collect()
}

fn spot(c: &LedCanvas, led: LedId) -> Option<&LedSpot> {
    c.spots.iter().find(|s| s.led == led)
}

/// "Set up its LEDs" from a layer: that device's setup, "← Back" to the layer.
fn set_up(lu: &mut LedUi, device: DeviceId) {
    lu.back = Some(lu.layer);
    lu.layer = Layer::Setup;
    lu.device = Some(device);
    lu.selection.clear();
    lu.group = None;
}

/// The mode's name (the location bar's first part in a layer).
fn layer_name(view: &DeviceView, lu: &LedUi) -> Option<(String, Color32)> {
    match lu.layer {
        Layer::Setup => None,
        Layer::Mode => view
            .modes
            .iter()
            .find(|l| l.mode.id == view.mode)
            .map(|l| (l.mode.name.clone(), mode_color(l.mode.color))),
    }
}

fn mode_color(c: Color) -> Color32 {
    color(c)
}

/// "← Home" ("← Back" in a setup opened from a layer), the location bar ("Combat › VMAX throttle › LEDs"); in the
/// setup, Find my LEDs and "This device has no LEDs".
fn header(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    profile: &str,
    canvas: Option<&LedCanvas>,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    ui.horizontal(|ui| {
        if lu.single {
            // The device's setup, its LED section: the device's name is the title.
            if let Some(c) = canvas {
                ui.label(
                    RichText::new(&c.label)
                        .color(theme::device(c.color))
                        .sized(TextSize::Title)
                        .strong(),
                );
            }
            ui.label(RichText::new(w.get("leds.setup_title", &[])).color(DARK.faint));
            if let Some((n, of)) = lu.turn {
                let turn = w.get(
                    "device_setup.turn",
                    &[("n", &n.to_string()), ("of", &of.to_string())],
                );
                ui.label(RichText::new(turn).color(DARK.muted));
            }
        } else if let Some(back) = lu.back.filter(|_| lu.layer == Layer::Setup) {
            if ui.button(w.get("leds.back", &[])).clicked() {
                lu.layer = back;
                lu.back = None;
                lu.find = None;
                lu.selection.clear();
                lu.group = None;
            }
        } else if ui.button(w.get("leds.home", &[])).clicked() {
            lu.close(out);
            lu.go_home = true;
        }
        if lu.single {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                find_buttons(ui, w, canvas, lu, out)
            });
            return;
        }
        ui.add_space(8.0);
        // The profile edited, in a mode's layer: it may not be the one running.
        if lu.in_layer() && !profile.is_empty() {
            ui.label(RichText::new(profile).color(DARK.muted));
            ui.label(RichText::new("›").color(DARK.muted));
        }
        if let Some((name, tint)) = layer_name(view, lu) {
            ui.label(RichText::new(name).color(tint));
            ui.label(RichText::new("›").color(DARK.muted));
        }
        if let Some(c) = canvas {
            ui.label(RichText::new(&c.label).color(theme::device(c.color)));
            ui.label(RichText::new("›").color(DARK.muted));
        }
        ui.label(RichText::new(w.get("leds.title", &[])).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            find_buttons(ui, w, canvas, lu, out);
        });
    });
}

/// "This device has no LEDs" and Find my LEDs, right to left.
fn find_buttons(
    ui: &mut egui::Ui,
    w: &Words,
    canvas: Option<&LedCanvas>,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    // "This device has no LEDs" (point 14, G12): a setup answer, the device's; taken back on the canvas.
    if let Some(c) = canvas.filter(|c| !c.no_leds && !c.fixed && !lu.in_layer()) {
        if ui.button(w.get("leds.no_leds", &[])).clicked() {
            lu.find = None;
            lu.selection.clear();
            out.push(Command::Led(LedCommand::NoLeds {
                device: c.device,
                no: true,
            }));
        }
        let finding = lu.find.is_some();
        let text = if finding {
            "leds.find_stop"
        } else {
            "leds.find"
        };
        // The hints' sky blue outline, as the pre-map's lit button: it catches the eye.
        let button = egui::Button::new(w.get(text, &[])).stroke(Stroke::new(OUTLINE, theme::HINT));
        let button = ui.add(button);
        lu.walk.mark(0, button.rect);
        if button.clicked() {
            lu.find = (!finding).then_some(0);
            lu.tray_open = false;
        }
    }
}

/// In a layer: the layers (the profile's modes as in the device view), then the
/// devices set up (the others grayed with "Set up its LEDs"; point 14). In the setup: the devices with LEDs.
fn left_column(ui: &mut egui::Ui, w: &Words, view: &DeviceView, lu: &mut LedUi) {
    ui.spacing_mut().item_spacing.y = 4.0;
    if lu.in_layer() {
        ui.label(RichText::new(w.get("leds.layers", &[])).color(DARK.muted));
        for l in &view.modes {
            let selected = lu.layer == Layer::Mode && l.mode.id == view.mode;
            let tint = mode_color(l.mode.color);
            let r = row(ui, selected.then_some(tint), |ui| {
                ui.add_space(l.depth as f32 * 12.0);
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                ui.painter().circle_filled(dot.center(), 4.0, tint);
                let text = RichText::new(&l.mode.name);
                ui.label(if selected { text.color(tint) } else { text });
            });
            if r.clicked() && !selected {
                lu.layer = Layer::Mode;
                lu.look = Some(l.mode.key);
                lu.selection.clear();
                lu.group = None;
            }
        }
        ui.add_space(10.0);
    }
    ui.label(RichText::new(w.get("leds.devices", &[])).color(DARK.muted));
    let listed: Vec<&LedCanvas> = lu.listed(view).collect();
    for c in listed {
        let selected = lu.device == Some(c.device);
        let tint = theme::device(c.color);
        let grayed = lu.in_layer() && !c.setup_done;
        let r = row(ui, selected.then_some(tint), |ui| {
            ui.vertical(|ui| {
                let text = RichText::new(&c.label);
                ui.label(match (selected, grayed) {
                    (true, _) => text.color(tint),
                    (false, true) => text.color(DARK.faint),
                    (false, false) => text,
                });
                if grayed {
                    ui.label(
                        RichText::new(w.get("leds.set_up_first", &[]))
                            .color(theme::YELLOW)
                            .small(),
                    );
                }
            });
        });
        let r = if grayed {
            r.hint(w.get("leds.set_up_first_hint", &[]))
        } else {
            r
        };
        if r.clicked() && !selected {
            lu.device = Some(c.device);
            lu.selection.clear();
            lu.group = None;
            lu.find = None;
        }
    }
}

fn row(
    ui: &mut egui::Ui,
    selected: Option<Color32>,
    add: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let frame = Frame::new()
        .inner_margin(Margin::symmetric(8, 4))
        .corner_radius(CornerRadius::same(RADIUS))
        .stroke(Stroke::new(
            OUTLINE,
            selected.unwrap_or(Color32::TRANSPARENT),
        ))
        .fill(selected.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(0.12)));
    let width = ui.available_width();
    frame
        .show(ui, |ui| {
            ui.set_width(width - 20.0);
            ui.horizontal(add);
        })
        .response
        .interact(Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Find my LEDs' bar: which page, the page's 7 squares in their colors (the ones not placed yet dragged from
/// here), Previous (dimmed on the first page) and Next.
fn find_bar(ui: &mut egui::Ui, w: &Words, c: &LedCanvas, lu: &mut LedUi) {
    let Some(page) = lu.find else { return };
    let all = addresses(c);
    let pages = logic::pages(all.len());
    let page_n = (page + 1).to_string();
    let pages_n = pages.to_string();
    ui.label(w.get("leds.find_page", &[("page", &page_n), ("pages", &pages_n)]));
    ui.label(RichText::new(w.get("leds.find_how", &[])).color(DARK.muted));
    ui.horizontal(|ui| {
        for (led, lit) in logic::page(&all, page) {
            let placed = spot(c, led).is_some_and(|s| s.at.is_some());
            let (rect, r) =
                ui.allocate_exact_size(Vec2::new(SQUARE + 30.0, SQUARE + 16.0), Sense::drag());
            let square = Rect::from_center_size(
                rect.center_top() + Vec2::new(0.0, SQUARE / 2.0),
                Vec2::splat(SQUARE),
            );
            let painter = ui.painter();
            painter.rect_filled(
                square,
                CornerRadius::same(5),
                color(lit).gamma_multiply(if placed { 0.35 } else { 1.0 }),
            );
            painter.text(
                rect.center_bottom(),
                Align2::CENTER_BOTTOM,
                led.to_string(),
                crate::theme::font(TextSize::Small),
                DARK.muted,
            );
            if !placed {
                let r = r.on_hover_cursor(egui::CursorIcon::Grab);
                if r.drag_started() {
                    start_drag(ui, lu, vec![led], false);
                }
            }
        }
        ui.add_space(8.0);
        // Back a page, for one missed (else Find my LEDs starts over); always there, dimmed on
        // the first page (the buttons don't move).
        let previous = egui::Button::new(w.get("leds.find_previous", &[]));
        if ui.add_enabled(page > 0, previous).clicked() {
            lu.find = Some(page - 1);
        }
        let last = page + 1 >= pages;
        let next = if last {
            "leds.find_done"
        } else {
            "leds.find_next"
        };
        if theme::suggested(ui, w.get(next, &[])).clicked() {
            lu.find = (!last).then_some(page + 1);
        }
    });
    ui.add_space(6.0);
}

fn start_drag(ui: &egui::Ui, lu: &mut LedUi, leds: Vec<LedId>, from_canvas: bool) {
    if let Some(start) = ui.ctx().pointer_interact_pos() {
        lu.drag = Some(Drag {
            leds,
            from_canvas,
            start,
        });
    }
}

/// What a square shows: in a mode's layer its color, full when set here, muted from a layer below (point 6); in the
/// setup the device's own color (its baseline); None: nothing set, the device shows Virpil's color.
fn layer_paint<'a>(lu: &LedUi, s: &'a LedSpot) -> Option<&'a LedPaint> {
    match lu.layer {
        Layer::Setup => s.base.as_ref(),
        Layer::Mode => s.mode.as_ref(),
    }
}

fn paint_fill(p: &LedPaint) -> Color32 {
    let (c, _) = logic::shown(&p.show);
    let full = if c == Color::OFF {
        Color32::from_rgb(8, 8, 8)
    } else {
        color(c)
    };
    match p.from {
        PaintFrom::Here => full,
        _ => full.gamma_multiply(0.4),
    }
}

/// The canvas: the dotted grid, the groups' dashed frames, the squares.
fn board(ui: &mut egui::Ui, w: &Words, c: &LedCanvas, room: Vec2, lu: &mut LedUi) {
    // Places are the device's: moved in its setup only (point 14).
    let movable = !lu.in_layer();
    let placed: Vec<(&LedSpot, (i32, i32))> = c
        .spots
        .iter()
        .filter_map(|s| s.at.map(|at| (s, at)))
        .collect();
    let extent = placed.iter().fold(MIN_CELLS, |(x, y), (_, at)| {
        (x.max(at.0 + 3), y.max(at.1 + 3))
    });
    let size = Vec2::new(extent.0 as f32 * CELL, extent.1 as f32 * CELL + TOP);
    let lit: Vec<(LedId, Color)> = lu
        .find
        .map_or_else(Vec::new, |p| logic::page(&addresses(c), p));
    egui::ScrollArea::both()
        .id_salt("led-canvas")
        .max_width(room.x)
        .max_height(room.y)
        .auto_shrink([true, true])
        .show(ui, |ui| {
            let (area, bg) = ui.allocate_exact_size(size, Sense::click_and_drag());
            lu.canvas_rect = Some(area);
            let painter = ui.painter_at(area);
            painter.rect_filled(area, CornerRadius::same(RADIUS), DARK.bg);
            for x in 0..extent.0 {
                for y in 0..extent.1 {
                    painter.circle_filled(center(area, (x, y)), 1.2, DARK.faint);
                }
            }
            let to_cells = |p: Pos2| {
                (
                    (p.x - origin(area).x) / CELL - 0.5,
                    (p.y - origin(area).y) / CELL - 0.5,
                )
            };
            // A box on the empty canvas selects; a click there selects nothing.
            if bg.drag_started()
                && let Some(p) = bg.interact_pointer_pos()
            {
                lu.boxing = Some(to_cells(p));
            }
            if let (Some(a), Some(p)) = (lu.boxing, ui.ctx().pointer_latest_pos()) {
                let b = to_cells(p);
                let rect = Rect::from_two_pos(cell_pos(area, a), cell_pos(area, b));
                painter.rect_filled(rect, 0.0, theme::HINT.gamma_multiply(0.1));
                painter.rect_stroke(
                    rect,
                    0.0,
                    Stroke::new(OUTLINE, theme::HINT),
                    StrokeKind::Inside,
                );
                if bg.drag_stopped() {
                    let ctrl = ui.input(|i| i.modifiers.command);
                    if !ctrl {
                        lu.selection.clear();
                    }
                    for (s, at) in &placed {
                        if logic::in_box(a, b, *at) && !lu.selection.contains(&s.led) {
                            lu.selection.push(s.led);
                        }
                    }
                    lu.group = None;
                    lu.boxing = None;
                }
            }
            if bg.clicked() {
                lu.selection.clear();
                lu.group = None;
            }
            // Where the dragged squares would land: shown snapped while dragging.
            let moving: Option<(Vec<LedId>, (i32, i32))> =
                lu.drag.as_ref().filter(|d| d.from_canvas).and_then(|d| {
                    let p = ui.ctx().pointer_latest_pos()?;
                    let by = ((p - d.start) / CELL).round();
                    Some((d.leds.clone(), (by.x as i32, by.y as i32)))
                });
            let shown_at = |s: &LedSpot, at: (i32, i32)| -> (i32, i32) {
                match &moving {
                    Some((leds, by)) if leds.contains(&s.led) => {
                        let from: Vec<(i32, i32)> = placed
                            .iter()
                            .filter(|(p, _)| leds.contains(&p.led))
                            .map(|(_, a)| *a)
                            .collect();
                        let to = logic::shifted(&from, *by);
                        let i = placed
                            .iter()
                            .filter(|(p, _)| leds.contains(&p.led))
                            .position(|(p, _)| p.led == s.led)
                            .unwrap_or(0);
                        to.get(i).copied().unwrap_or(at)
                    }
                    _ => at,
                }
            };
            // The groups' dashed frames, named; the name drags the whole group (in the setup).
            let use_copy = lu.layer == Layer::Mode && c.copy.is_some();
            let gid = |s: &LedSpot| if use_copy { s.copy_group } else { s.group };
            let label_height = painter
                .layout_no_wrap("Ag".into(), crate::theme::font(TextSize::Small), DARK.text)
                .size()
                .y;
            for g in lu.groups(c) {
                let cells: Vec<(i32, i32)> = placed
                    .iter()
                    .filter(|(s, _)| gid(s) == Some(g.id))
                    .map(|(s, at)| shown_at(s, *at))
                    .collect();
                let Some((lo, hi)) = logic::frame(&cells) else {
                    continue;
                };
                // Room for the labels under the bottom row's squares (else the line runs
                // through them), 2 more each side for a long name.
                let under = SQUARE / 2.0 + 2.0 + label_height + 4.0;
                let rect = Rect::from_min_max(
                    center(area, lo) - Vec2::new(CELL / 2.0 - 2.0, CELL / 2.0 - 4.0),
                    center(area, hi) + Vec2::new(CELL / 2.0 - 2.0, under),
                );
                let chosen = lu.group == Some(g.id);
                let stroke = Stroke::new(
                    if chosen { 1.6 } else { 1.0 },
                    if chosen { DARK.text } else { DARK.muted },
                );
                dashed(&painter, rect, stroke);
                let label = painter.text(
                    rect.left_top() + Vec2::new(6.0, -1.0),
                    Align2::LEFT_BOTTOM,
                    &g.name,
                    crate::theme::font(TextSize::Small),
                    stroke.color,
                );
                let r = ui
                    .interact(
                        label.expand(3.0),
                        ui.scope_id().with(("group", g.id.0)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(if movable {
                        egui::CursorIcon::Grab
                    } else {
                        egui::CursorIcon::PointingHand
                    });
                if r.clicked() {
                    lu.group = Some(g.id);
                    lu.selection = placed
                        .iter()
                        .filter(|(s, _)| gid(s) == Some(g.id))
                        .map(|(s, _)| s.led)
                        .collect();
                }
                if movable && r.drag_started() {
                    let leds = placed
                        .iter()
                        .filter(|(s, _)| gid(s) == Some(g.id))
                        .map(|(s, _)| s.led)
                        .collect();
                    start_drag(ui, lu, leds, true);
                }
            }
            let tint = theme::device(c.color);
            for (s, at) in &placed {
                let at_now = shown_at(s, *at);
                let rect = Rect::from_center_size(center(area, at_now), Vec2::splat(SQUARE));
                let r = ui
                    .interact(
                        rect,
                        ui.scope_id().with(("led", s.led)),
                        Sense::click_and_drag(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                let selected = lu.selection.contains(&s.led);
                let find = lit.iter().find(|(l, _)| *l == s.led).map(|(_, c)| *c);
                let fill = match (find, lu.find.is_some()) {
                    (Some(c), _) => color(c),
                    (None, true) => DARK.panel.gamma_multiply(0.6),
                    (None, false) => layer_paint(lu, s).map_or(DARK.panel, paint_fill),
                };
                // A live button uses it in this mode: its light wins (point 6).
                let used = lu.layer == Layer::Mode && s.used_by.is_some();
                let r = if used {
                    r.hint(w.get("leds.live_mark", &[]))
                } else {
                    r
                };
                let painter = ui.painter();
                painter.rect_filled(rect, CornerRadius::same(6), fill);
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(6),
                    Stroke::new(
                        if selected { 2.0 } else { OUTLINE },
                        if selected { DARK.text } else { tint },
                    ),
                    StrokeKind::Inside,
                );
                if used {
                    let at = rect.right_top() + Vec2::new(-1.0, 1.0);
                    painter.circle_filled(at, 4.5, DARK.card);
                    painter.circle_filled(at, 3.0, theme::HINT);
                }
                if lu
                    .blink
                    .is_some_and(|(b, _)| b.led == s.led && b.device == c.device)
                {
                    painter.rect_stroke(
                        rect.expand(3.0),
                        CornerRadius::same(8),
                        Stroke::new(1.0, theme::HINT),
                        StrokeKind::Outside,
                    );
                }
                let label = s
                    .name
                    .clone()
                    .unwrap_or_else(|| logic::short_address(w, s.led));
                painter.text(
                    rect.center_bottom() + Vec2::new(0.0, 2.0),
                    Align2::CENTER_TOP,
                    label,
                    crate::theme::font(TextSize::Small),
                    if s.name.is_some() {
                        DARK.text
                    } else {
                        DARK.muted
                    },
                );
                if r.clicked() {
                    let ctrl = ui.input(|i| i.modifiers.command);
                    logic::click(&mut lu.selection, s.led, ctrl);
                    lu.group = None;
                    if !ctrl {
                        // Click: it blinks on the device for 6 s (point 2).
                        lu.blink = Some((
                            DeviceLed {
                                device: c.device,
                                led: s.led,
                            },
                            Instant::now(),
                        ));
                    }
                }
                if movable && r.drag_started() {
                    if !lu.selection.contains(&s.led) {
                        lu.selection = vec![s.led];
                        lu.group = None;
                    }
                    let leds = lu
                        .selection
                        .iter()
                        .copied()
                        .filter(|l| placed.iter().any(|(p, _)| p.led == *l))
                        .collect();
                    start_drag(ui, lu, leds, true);
                }
            }
        });
}

/// The grid's top left: room above the first row for a group's name.
fn origin(area: Rect) -> Pos2 {
    area.min + Vec2::new(0.0, TOP)
}

fn center(area: Rect, at: (i32, i32)) -> Pos2 {
    origin(area) + Vec2::new((at.0 as f32 + 0.5) * CELL, (at.1 as f32 + 0.5) * CELL)
}

fn cell_pos(area: Rect, at: (f32, f32)) -> Pos2 {
    origin(area) + Vec2::new((at.0 + 0.5) * CELL, (at.1 + 0.5) * CELL)
}

/// A group's frame: dashed, with rounded corners like the squares.
fn dashed(painter: &egui::Painter, rect: Rect, stroke: Stroke) {
    const R: f32 = 8.0;
    const STEPS: usize = 6;
    let r = R.min(rect.width() / 2.0).min(rect.height() / 2.0);
    // Each corner's center and the angle its arc starts at, clockwise from the top left.
    let corners = [
        (rect.left_top() + Vec2::splat(r), std::f32::consts::PI),
        (
            rect.right_top() + Vec2::new(-r, r),
            1.5 * std::f32::consts::PI,
        ),
        (rect.right_bottom() - Vec2::splat(r), 0.0),
        (
            rect.left_bottom() + Vec2::new(r, -r),
            0.5 * std::f32::consts::PI,
        ),
    ];
    let mut path: Vec<Pos2> = corners
        .iter()
        .flat_map(|&(c, from)| {
            (0..=STEPS).map(move |i| {
                let a = from + std::f32::consts::FRAC_PI_2 * i as f32 / STEPS as f32;
                c + r * Vec2::angled(a)
            })
        })
        .collect();
    path.push(path[0]);
    painter.extend(Shape::dashed_line(&path, stroke, 5.0, 4.0));
}

/// "Not placed": the addresses off the canvas, closed by default (point 2); dragged onto the canvas from here.
fn tray(ui: &mut egui::Ui, w: &Words, c: &LedCanvas, lu: &mut LedUi) {
    let unplaced: Vec<&LedSpot> = c.spots.iter().filter(|s| s.at.is_none()).collect();
    ui.add_space(8.0);
    let n = unplaced.len().to_string();
    let arrow = if lu.tray_open { "▾" } else { "▸" };
    let r = ui
        .add(
            egui::Label::new(
                RichText::new(format!("{arrow} {}", w.get("leds.tray", &[("n", &n)])))
                    .color(DARK.muted),
            )
            .sense(Sense::click()),
        )
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if r.clicked() {
        lu.tray_open = !lu.tray_open;
    }
    lu.tray_rect = Some(r.rect);
    if !lu.tray_open {
        return;
    }
    let inner = ui.horizontal_wrapped(|ui| {
        ui.set_max_width(lu.canvas_rect.map_or(400.0, |r| r.width().max(400.0)));
        for s in unplaced {
            let label = crate::led_steps::led_name(w, s.name.as_deref(), s.led);
            let (rect, r) = ui.allocate_exact_size(Vec2::new(CHIP + 70.0, CHIP), Sense::drag());
            let square = Rect::from_min_size(rect.min, Vec2::splat(CHIP));
            let painter = ui.painter();
            painter.rect_filled(square, CornerRadius::same(4), DARK.panel);
            painter.rect_stroke(
                square,
                CornerRadius::same(4),
                Stroke::new(OUTLINE, theme::device(c.color)),
                StrokeKind::Inside,
            );
            painter.text(
                square.right_center() + Vec2::new(6.0, 0.0),
                Align2::LEFT_CENTER,
                label,
                crate::theme::font(TextSize::Small),
                DARK.muted,
            );
            let r = r.on_hover_cursor(egui::CursorIcon::Grab);
            if r.drag_started() {
                start_drag(ui, lu, vec![s.led], false);
            }
        }
    });
    lu.tray_rect = Some(r.rect.union(inner.response.rect));
}

/// A drag let go: onto the canvas (snapped, refused onto another LED), back onto the tray (not placed).
fn drop_dragged(ctx: &egui::Context, c: &LedCanvas, lu: &mut LedUi, out: &mut Vec<Command>) {
    let Some(d) = &lu.drag else { return };
    let Some(p) = ctx.pointer_latest_pos() else {
        return;
    };
    // Drawn under the pointer while it moves (from the tray: there's no square on the canvas yet).
    if !d.from_canvas {
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("led-drag"),
        ));
        painter.rect_filled(
            Rect::from_center_size(p, Vec2::splat(SQUARE)),
            CornerRadius::same(6),
            theme::device(c.color).gamma_multiply(0.7),
        );
    }
    ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
    if ctx.input(|i| i.pointer.any_down()) {
        return;
    }
    let Some(d) = lu.drag.take() else { return };
    let placed = |l: &LedId| spot(c, *l).and_then(|s| s.at);
    let others: Vec<(i32, i32)> = c
        .spots
        .iter()
        .filter(|s| !d.leds.contains(&s.led))
        .filter_map(|s| s.at)
        .collect();
    let device = c.device;
    let to_tray = lu.tray_rect.is_some_and(|r| r.expand(6.0).contains(p))
        && !lu.canvas_rect.is_some_and(|r| r.contains(p));
    if d.from_canvas && to_tray {
        let moves = d
            .leds
            .iter()
            .map(|&led| (DeviceLed { device, led }, None))
            .collect();
        out.push(Command::Led(LedCommand::Place(moves)));
        lu.selection.clear();
        return;
    }
    if d.from_canvas {
        let by = ((p - d.start) / CELL).round();
        let by = (by.x as i32, by.y as i32);
        let from: Vec<(i32, i32)> = d.leds.iter().filter_map(placed).collect();
        let to = logic::shifted(&from, by);
        if to != from && logic::fits(&to, &others) {
            let moves = d
                .leds
                .iter()
                .zip(to)
                .map(|(&led, at)| (DeviceLed { device, led }, Some(at)))
                .collect();
            out.push(Command::Led(LedCommand::Place(moves)));
        }
    } else if let Some(area) = lu.canvas_rect.filter(|r| r.contains(p)) {
        let at = logic::snap(
            (p.x - origin(area).x) / CELL - 0.5,
            (p.y - origin(area).y) / CELL - 0.5,
        );
        if logic::fits(&[at], &others) {
            let moves = d
                .leds
                .iter()
                .map(|&led| (DeviceLed { device, led }, Some(at)))
                .collect();
            out.push(Command::Led(LedCommand::Place(moves)));
            lu.selection = d.leds;
        }
    }
}

/// The selection's panel. In the setup: one LED's name (its address in gray beside) and group; several: "Group"; a
/// group's frame clicked: its name, Rename, Delete. In a layer (point 14): the name read-only, the color with where
/// it's set, the picker, the live button's line; the group edits only on the profile's own copy (a mode's layer).
fn side_panel(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    c: &LedCanvas,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    ui.spacing_mut().item_spacing.y = 6.0;
    let device = c.device;
    let layer = lu.paint_layer(view);
    let editable = lu.groups_editable(c);
    let copy = lu.copy();
    let groups = lu.groups(c);
    if lu.layer == Layer::Mode {
        groups_source(ui, w, c, lu, out);
        ui.separator();
    }
    // A new group's name, or a group renamed.
    if let Some((id, name, select)) = &mut lu.group_name {
        let id = *id;
        ui.label(
            RichText::new(w.get(
                if id.is_some() {
                    "leds.group_rename"
                } else {
                    "leds.group_new"
                },
                &[],
            ))
            .color(DARK.muted),
        );
        let others = (groups.iter())
            .filter(|g| Some(g.id) != id)
            .map(|g| g.name.as_str());
        let ok_free = sidestick_core::name_free(name, others);
        let taken = !name.trim().is_empty() && !ok_free;
        let mut ok = false;
        ui.horizontal(|ui| {
            let edit = theme::name_field(ui, name, PANEL_WIDTH - 50.0, *select);
            *select = false;
            if !edit.has_focus() && !edit.lost_focus() {
                edit.request_focus();
            }
            ok = ui
                .add_enabled(ok_free, egui::Button::new(w.get("leds.ok", &[])))
                .clicked();
        });
        if taken {
            ui.label(
                RichText::new(w.get("leds.group_taken", &[])).color(theme::level(Level::Orange)),
            );
        }
        let (enter, escape) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::Enter),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if (ok || enter) && ok_free {
            let name = name.trim().to_string();
            out.push(Command::Led(match id {
                Some(id) => LedCommand::RenameGroup {
                    device,
                    id,
                    name,
                    copy,
                },
                None => LedCommand::Group {
                    device,
                    leds: lu.selection.clone(),
                    name,
                    copy,
                },
            }));
            lu.group_name = None;
        } else if escape {
            lu.group_name = None;
        }
        return;
    }
    if let Some(g) = lu.group.and_then(|id| groups.iter().find(|g| g.id == id)) {
        ui.label(RichText::new(w.get("leds.group", &[])).color(DARK.muted));
        ui.label(RichText::new(&g.name).strong());
        let n = (c.spots.iter())
            .filter(|s| lu.group_of(c, s) == Some(g.id))
            .count();
        ui.label(RichText::new(w.count("leds.group_leds", n, &[])).color(DARK.muted));
        if editable {
            ui.horizontal(|ui| {
                if ui.button(w.get("leds.rename", &[])).clicked() {
                    lu.group_name = Some((Some(g.id), g.name.clone(), true));
                }
                if ui
                    .button(
                        RichText::new(w.get("leds.group_delete", &[]))
                            .color(theme::level(Level::Red)),
                    )
                    .clicked()
                {
                    lu.ask_delete = Some(g.id);
                }
            });
        }
        {
            // The group's own color in this layer, or the device's (an LED's own beats it, G7).
            let set = match layer {
                LedLayer::Mode(_) => g.here.as_ref().map(logic::shown),
                LedLayer::AllProfiles => g.base.map(|c| (c, Shows::Solid)),
            };
            ui.add_space(6.0);
            color_block(
                ui,
                w,
                set,
                &if set.is_some() {
                    w.get("leds.from_here", &[])
                } else {
                    w.get("leds.group_nothing", &[])
                },
            );
            picker(
                ui,
                w,
                layer,
                vec![LedTarget::Group { device, id: g.id }],
                set.map(|s| s.0),
                set.is_some(),
                out,
            );
        }
        return;
    }
    match lu.selection.as_slice() {
        [] => {
            let text = if lu.in_layer() {
                "leds.layer_nothing"
            } else {
                "leds.nothing"
            };
            ui.label(RichText::new(w.get(text, &[])).color(DARK.muted));
        }
        [one] => {
            let one = *one;
            let Some(s) = spot(c, one) else { return };
            if lu.in_layer() {
                // The name is the device's (its setup), shown only.
                ui.horizontal(|ui| {
                    ui.label(RichText::new(s.name.as_deref().unwrap_or("—")).strong());
                    ui.label(RichText::new(one.to_string()).color(DARK.faint));
                });
            } else {
                let text = match &mut lu.name {
                    Some((led, text)) if *led == one => text,
                    _ => {
                        lu.name = Some((one, s.name.clone().unwrap_or_default()));
                        &mut lu.name.as_mut().expect("just set").1
                    }
                };
                ui.label(RichText::new(w.get("leds.name", &[])).color(DARK.muted));
                ui.horizontal(|ui| {
                    let edit = egui::TextEdit::singleline(text)
                        .hint_text(w.get("leds.name_hint", &[]))
                        .desired_width(PANEL_WIDTH - 90.0)
                        .show(ui)
                        .response;
                    ui.label(RichText::new(one.to_string()).color(DARK.faint));
                    // Escape puts its name back, the canvas stays.
                    if theme::escaped(ui, &edit) {
                        *text = s.name.clone().unwrap_or_default();
                    } else if edit.lost_focus() && text.trim() != s.name.as_deref().unwrap_or("") {
                        out.push(Command::Led(LedCommand::Name {
                            led: DeviceLed { device, led: one },
                            name: text.trim().to_string(),
                        }));
                    }
                });
            }
            // A pad's LEDs come placed and are few: no groups, no "Not placed".
            match lu
                .group_of(c, s)
                .and_then(|g| groups.iter().find(|x| x.id == g))
                .filter(|_| !c.fixed)
            {
                Some(g) => {
                    ui.label(
                        RichText::new(w.get("leds.in_group", &[("group", &g.name)]))
                            .color(DARK.muted),
                    );
                    if editable && ui.button(w.get("leds.leave_group", &[])).clicked() {
                        out.push(Command::Led(LedCommand::Ungroup {
                            device,
                            leds: vec![one],
                            copy,
                        }));
                    }
                }
                None if c.fixed => {}
                None => {
                    ui.label(RichText::new(w.get("leds.no_group", &[])).color(DARK.muted));
                    if editable && ui.button(w.get("leds.make_group", &[])).clicked() {
                        lu.group_name = Some((None, w.get("leds.group_default", &[]), true));
                    }
                }
            }
            {
                let paint = layer_paint(lu, s);
                let set = paint.map(|p| logic::shown(&p.show));
                ui.add_space(6.0);
                color_block(ui, w, set, &logic::where_from(w, paint));
                // Its own color here, if any: what the picker marks and Clear takes away.
                let own = paint.filter(|p| p.from == PaintFrom::Here && p.group.is_none());
                picker(
                    ui,
                    w,
                    layer,
                    vec![LedTarget::Led(DeviceLed { device, led: one })],
                    own.map(|p| logic::shown(&p.show).0),
                    own.is_some(),
                    out,
                );
                if let Some(by) = s.used_by.filter(|_| lu.layer == Layer::Mode) {
                    ui.add_space(4.0);
                    ui.label(RichText::new(logic::shown_by(w, &by)).color(theme::HINT))
                        .hint(w.get("leds.shown_by_hint", &[]));
                }
            }
            if !lu.in_layer()
                && !c.fixed
                && s.at.is_some()
                && ui.button(w.get("leds.unplace", &[])).clicked()
            {
                out.push(Command::Led(LedCommand::Place(vec![(
                    DeviceLed { device, led: one },
                    None,
                )])));
                lu.selection.clear();
            }
        }
        many => {
            let n = many.len();
            ui.label(RichText::new(w.count("leds.selected", n, &[])).strong());
            if editable && !c.fixed && ui.button(w.get("leds.make_group", &[])).clicked() {
                lu.group_name = Some((None, w.get("leds.group_default", &[]), true));
            }
            if editable
                && !c.fixed
                && many
                    .iter()
                    .any(|l| spot(c, *l).is_some_and(|s| lu.group_of(c, s).is_some()))
                && ui.button(w.get("leds.leave_group", &[])).clicked()
            {
                out.push(Command::Led(LedCommand::Ungroup {
                    device,
                    leds: many.to_vec(),
                    copy,
                }));
            }
            {
                // Each LED's own color (point 6): over its group's.
                let own_set = many.iter().any(|l| {
                    spot(c, *l)
                        .and_then(|s| layer_paint(lu, s))
                        .is_some_and(|p| p.from == PaintFrom::Here && p.group.is_none())
                });
                ui.add_space(6.0);
                picker(
                    ui,
                    w,
                    layer,
                    many.iter()
                        .map(|&led| LedTarget::Led(DeviceLed { device, led }))
                        .collect(),
                    None,
                    own_set,
                    out,
                );
            }
            if !lu.in_layer() && !c.fixed && ui.button(w.get("leds.unplace", &[])).clicked() {
                let moves = many
                    .iter()
                    .map(|&led| (DeviceLed { device, led }, None))
                    .collect();
                out.push(Command::Led(LedCommand::Place(moves)));
                lu.selection.clear();
            }
        }
    }
}

/// The color shown, its name and where it's set (point 10: close together like a card's name and subtext).
fn color_block(ui: &mut egui::Ui, w: &Words, set: Option<(Color, Shows)>, from: &str) {
    ui.label(RichText::new(w.get("leds.color_title", &[])).color(DARK.muted));
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
        let painter = ui.painter();
        match set {
            Some((c, _)) => {
                painter.rect_filled(rect, CornerRadius::same(5), swatch(c));
            }
            None => {
                painter.rect_stroke(
                    rect,
                    CornerRadius::same(5),
                    Stroke::new(OUTLINE, DARK.faint),
                    StrokeKind::Inside,
                );
            }
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            if let Some((c, _)) = set {
                ui.label(logic::color_name(w, c));
            }
            ui.label(RichText::new(from).color(DARK.muted).small());
        });
    });
    match set.map(|s| s.1) {
        Some(Shows::Blinks) => {
            ui.label(
                RichText::new(w.get("leds.blinks", &[]))
                    .color(DARK.faint)
                    .small(),
            );
        }
        Some(Shows::Sequence) => {
            ui.label(
                RichText::new(w.get("leds.sequence", &[]))
                    .color(DARK.faint)
                    .small(),
            );
        }
        _ => {}
    }
}

/// A color on screen: `off` as near black, so it shows apart from "not set".
fn swatch(c: Color) -> Color32 {
    if c == Color::OFF {
        Color32::from_rgb(8, 8, 8)
    } else {
        color(c)
    }
}

/// The color picker (point 7): the 10 colors (`off` first), a row per brightness; `picked` marked; "Clear" when
/// something is set here (`clear`). A click sets every target in `layer`. Only on and off for LEDs that show nothing else
/// (a DualSense's player LEDs, DESIGN.md "LED control", Brands).
fn picker(
    ui: &mut egui::Ui,
    w: &Words,
    layer: LedLayer,
    targets: Vec<LedTarget>,
    picked: Option<Color>,
    clear: bool,
    out: &mut Vec<Command>,
) {
    const SWATCH: f32 = 18.0;
    let mut chosen: Option<Option<Color>> = None;
    ui.add_space(2.0);
    let on_off = !targets.is_empty()
        && targets.iter().all(|t| {
            matches!(t, LedTarget::Led(l) if l.led.shows() == sidestick_core::led::LedShows::OnOff)
        });
    // A DualSense lights its player LEDs in pairs (1 with 5, 2 with 4): the pair is set together.
    let mut targets = targets;
    if on_off {
        let mirrors: Vec<LedTarget> = (targets.iter())
            .filter_map(|t| match t {
                LedTarget::Led(DeviceLed {
                    device,
                    led: LedId::Sony(l),
                }) => l.mirror().map(|m| {
                    LedTarget::Led(DeviceLed {
                        device: *device,
                        led: LedId::Sony(m),
                    })
                }),
                _ => None,
            })
            .filter(|m| !targets.contains(m))
            .collect();
        targets.extend(mirrors);
    }
    let rows = if on_off {
        logic::picker_on_off()
    } else {
        logic::picker()
    };
    for row in rows {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            for c in row {
                let (rect, r) = ui.allocate_exact_size(Vec2::splat(SWATCH), Sense::click());
                let Some(c) = c else { continue };
                let painter = ui.painter();
                painter.rect_filled(rect, CornerRadius::same(4), swatch(c));
                if c == Color::OFF {
                    painter.rect_stroke(
                        rect,
                        CornerRadius::same(4),
                        Stroke::new(OUTLINE, DARK.faint),
                        StrokeKind::Inside,
                    );
                }
                if picked == Some(c) {
                    painter.rect_stroke(
                        rect.expand(2.0),
                        CornerRadius::same(5),
                        Stroke::new(1.6, DARK.text),
                        StrokeKind::Outside,
                    );
                }
                let r = r
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .hint(logic::color_name(w, c));
                if r.clicked() && picked != Some(c) {
                    chosen = Some(Some(c));
                }
            }
        });
    }
    ui.add_space(2.0);
    if ui
        .add_enabled(clear, egui::Button::new(w.get("leds.clear", &[])))
        .hint(w.get("leds.clear_hint", &[]))
        .clicked()
    {
        chosen = Some(None);
    }
    if let Some(color) = chosen {
        out.push(Command::Led(LedCommand::Paint {
            layer,
            targets,
            color,
        }));
    }
}

/// Whose groups this mode's layer shows (DESIGN.md "The LED canvas", points 3 and 14): the device's,
/// shared by every profile (edited in its setup), or this profile's own copy, edited here; the button switches.
fn groups_source(
    ui: &mut egui::Ui,
    w: &Words,
    c: &LedCanvas,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    let device = c.device;
    let own = c.copy.is_some();
    let (line, button, hint) = if own {
        (
            "leds.groups_own",
            "leds.groups_use_device",
            "leds.groups_use_device_hint",
        )
    } else {
        (
            "leds.groups_device",
            "leds.groups_make_own",
            "leds.groups_make_own_hint",
        )
    };
    ui.label(RichText::new(w.get(line, &[])).color(DARK.muted));
    if ui
        .button(w.get(button, &[]))
        .hint(w.get(hint, &[]))
        .clicked()
    {
        if own && !c.copy_only.is_empty() {
            lu.ask_drop = true;
        } else {
            out.push(Command::Led(LedCommand::OwnGroups { device, own: !own }));
            lu.group = None;
        }
    }
}

/// Back to the device's groups when the copy has groups the device hasn't (point 13): what goes, Ctrl+Z.
fn ask_drop(ctx: &egui::Context, w: &Words, c: &LedCanvas, lu: &mut LedUi, out: &mut Vec<Command>) {
    if !lu.ask_drop {
        return;
    }
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "led-groups-drop", red, 392.0, kind, |ui| {
        ui.label(w.get("leds.drop_has", &[]));
        for (name, uses) in &c.copy_only {
            let used: Vec<String> = [
                (uses.actions > 0).then(|| w.count("leds.delete_actions", uses.actions, &[])),
                (uses.modes > 0).then(|| w.count("leds.delete_modes", uses.modes, &[])),
            ]
            .into_iter()
            .flatten()
            .collect();
            let line = if used.is_empty() {
                format!("  •  {name}")
            } else {
                format!("  •  {name}: {}", w.list(&used))
            };
            ui.label(line);
        }
        ui.add_space(4.0);
        ui.label(RichText::new(w.get("leds.drop_all_go", &[])).strong());
        ui.label(RichText::new(w.get("modes.delete_undo", &[])).color(DARK.muted));
        ui.add_space(8.0);
        let (yes, cancel) = crate::dialog::buttons(ui, w.get("modes.cancel", &[]), |ui| {
            ui.button(RichText::new(w.get("leds.groups_use_device", &[])).color(red))
                .clicked()
        });
        if yes {
            out.push(Command::Led(LedCommand::OwnGroups {
                device: c.device,
                own: false,
            }));
            lu.group = None;
        }
        !yes && !cancel
    });
    if !open {
        lu.ask_drop = false;
    }
}

/// G8: what uses the group, all of it going with it; Ctrl+Z brings it back.
fn ask_delete(
    ctx: &egui::Context,
    w: &Words,
    c: &LedCanvas,
    lu: &mut LedUi,
    out: &mut Vec<Command>,
) {
    let Some(id) = lu.ask_delete else { return };
    let copy = lu.copy();
    let Some(g) = lu.groups(c).iter().find(|g| g.id == id) else {
        lu.ask_delete = None;
        return;
    };
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "led-group-delete", red, 372.0, kind, |ui| {
        let name = [("group", g.name.as_str())];
        let has: Vec<String> = [
            (g.uses.actions > 0).then(|| w.count("leds.delete_actions", g.uses.actions, &[])),
            (g.uses.modes > 0).then(|| w.count("leds.delete_modes", g.uses.modes, &[])),
            // A device's group: over every profile that uses the device's groups.
            (!copy && g.uses.profiles > 0)
                .then(|| w.count("leds.delete_profiles", g.uses.profiles, &[])),
            // A device's group: its color in the device's own colors goes too (G8).
            g.base.map(|_| w.get("leds.delete_base", &[])),
            // A device's group: the PC's LED presets and app signals naming it, their files too (G17).
            (!copy && !g.presets.is_empty()).then(|| {
                let names = g
                    .presets
                    .iter()
                    .map(|n| format!("\"{n}\""))
                    .collect::<Vec<_>>();
                w.count(
                    "leds.delete_presets",
                    g.presets.len(),
                    &[("names", &w.list(&names))],
                )
            }),
            (!copy && !g.signals.is_empty()).then(|| {
                let names: Vec<_> = (g.signals.iter())
                    .map(|&s| format!("\"{}\"", crate::signals_ui::name(w, s)))
                    .collect();
                w.count(
                    "leds.delete_signals",
                    g.signals.len(),
                    &[("names", &w.list(&names))],
                )
            }),
        ]
        .into_iter()
        .flatten()
        .collect();
        if has.is_empty() {
            ui.label(RichText::new(w.get("leds.delete_sure", &name)).strong());
        } else {
            ui.label(w.get("leds.delete_has", &name));
            for s in &has {
                ui.label(format!("  •  {s}"));
            }
            ui.add_space(4.0);
            ui.label(RichText::new(w.get("leds.delete_all_go", &[])).strong());
        }
        ui.label(RichText::new(w.get("leds.delete_keep", &[])).color(DARK.muted));
        ui.label(RichText::new(w.get("modes.delete_undo", &[])).color(DARK.muted));
        ui.add_space(8.0);
        let (yes, cancel) = crate::dialog::buttons(ui, w.get("modes.cancel", &[]), |ui| {
            ui.button(RichText::new(w.get("modes.delete_confirm", &[])).color(red))
                .clicked()
        });
        if yes {
            out.push(Command::Led(LedCommand::DeleteGroup {
                device: c.device,
                id,
                copy,
            }));
            lu.group = None;
        }
        !yes && !cancel
    });
    if !open {
        lu.ask_delete = None;
    }
}
