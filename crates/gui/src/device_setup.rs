//! One device's setup, its window (DESIGN.md "The doctor" point 9, step 4; sketch, a guide only:
//! `docs/gui/device-setup.html`): floating over home like the other editors, opened by a card's "···" › Setup, Off
//! only (H13). The axes section: a few slides, the capture's four moves (a pad for each X / Y pair, the stick seen
//! from above, bars for the other axes), then the device's axes view with our findings, the user's choices and a live
//! dot; "Apply" writes the device's calibration. Then its LEDs: the LED canvas on this device alone. The logic is in
//! [`crate::setup_flow`].

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, FontId, Frame, Layout, Margin, Pos2, Rect,
    RichText, Sense, Shape, Stroke, StrokeKind, Vec2,
};
use sidestick_core::calibration::{AxisKind, DeviceCalibration};
use sidestick_core::input::{Axis, DeviceId};
use sidestick_core::level::Level;

use crate::describe;
use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{Command, DeviceCard, GuiSide};
use crate::setup_flow::{AxisResult, Flow, LET_GOS, Move, PASSES, Page, Progress, SLIDES};
use crate::theme::SizedText;
use crate::theme::{self, DARK, OUTLINE, RADIUS};

const WIDTH: f32 = 860.0;
const BODY: f32 = 440.0;
const PAD: f32 = 190.0;
const BAR: f32 = 18.0;
/// The pads (each X / Y pair seen from above) on the capture: hidden, the bars alone.
const PADS: bool = false;
/// The findings' own colors (point 9, step 4: apart from the levels; the sketch's proposal), each with a hatch of
/// its own so color is never alone.
const BAND: Color32 = Color32::from_rgb(0x9f, 0xd8, 0xc8);
const JUMP: Color32 = Color32::from_rgb(0xc7, 0x7d, 0xff);
const NOISE: Color32 = Color32::from_rgb(0xff, 0x8f, 0xb1);
const SHORT: Color32 = Color32::from_rgb(0x8a, 0xa1, 0xff);
/// The narrowest a dragged rest zone gets (raw: 0.1 % of the travel): its handles stay apart.
const MIN_DRAG: f64 = 0.002;
/// Pad buckets: how far the stick went in each direction (the reached disc).
const BUCKETS: usize = 48;

#[derive(Default)]
pub(crate) struct SetupUi {
    flow: Option<Flow>,
    label: String,
    color: sidestick_core::led::Color,
    before: DeviceCalibration,
    /// The axis opened on the results.
    open_axis: Option<Axis>,
    /// These results already opened their first axis left to do (the user sees it at once).
    opened_first: bool,
    /// What a press on an axis's zoom strip took (an edge or its rest zone).
    grab: Option<(Axis, Grab)>,
    /// The axes ticked "Capture again" on the results: the footer's Capture again takes those.
    ticked: BTreeSet<Axis>,
    /// Per axis: the part of the travel its zoom strip shows (kept while the edges move; Ctrl + wheel zooms, a drag outside the zone moves it).
    zoom: BTreeMap<Axis, (f64, f64)>,
    /// The capture asked of the controller (sent when it changes).
    sent: Option<DeviceId>,
    /// Per pad: the reached disc, and the let-go landings.
    reach: BTreeMap<(Axis, Axis), [f32; BUCKETS]>,
    landings: BTreeMap<(Axis, Axis), Vec<Pos2>>,
    /// Per pad: where the dot was still since (the GUI's clock), for a landing.
    still: BTreeMap<(Axis, Axis), (f64, Pos2, bool)>,
    /// "Apply" clicked: the window shows the card's green "Setup done" once the setup is closed.
    pub(crate) applied: Option<DeviceId>,
    /// Just closed: finished (Apply, Skip) or not (Close, Escape: a walk ends there).
    pub(crate) closed: Option<bool>,
    /// Opened from the doctor's "Axes to calibrate" card, one device after the other: this one's place in the turn ("1 of 3").
    pub(crate) turn: Option<(usize, usize)>,
}

impl SetupUi {
    pub(crate) fn open(&mut self, card: &DeviceCard, now: f64) {
        *self = Self {
            // Set up already: its saved results, to tweak; else the whole setup.
            flow: Some(match card.calibration.is_empty() {
                true => Flow::new(card.id, card.axis_list.clone(), false, now),
                false => Flow::reopen(card.id, card.axis_list.clone(), &card.calibration, now),
            }),
            label: card.label.clone(),
            color: card.color,
            before: card.calibration.clone(),
            ..Self::default()
        };
    }

    pub(crate) fn is_open(&self) -> bool {
        self.flow.is_some()
    }

    /// Closed: `finished` by Apply or Skip, else by Close or Escape.
    fn close(&mut self, finished: bool, out: &mut Vec<Command>) {
        self.flow = None;
        self.closed = Some(finished);
        self.sync(true, out);
    }

    /// The capture the controller should run: only while a move or the results show, and Off. Asked again at Off
    /// after an On (the finder stops at On: not asked again, the dots would stay frozen).
    fn sync(&mut self, off: bool, out: &mut Vec<Command>) {
        let want = (self.flow.as_ref())
            .filter(|f| off && f.capturing())
            .map(|f| f.device);
        if want != self.sent {
            self.sent = want;
            out.push(Command::Capture(want));
        }
    }
}

pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    gui: &GuiSide,
    off: bool,
    su: &mut SetupUi,
    out: &mut Vec<Command>,
) {
    if su.flow.is_none() {
        su.sync(off, out);
        return;
    }
    let now = ctx.input(|i| i.time);
    let samples = gui.take_captured();
    if let Some(f) = &mut su.flow {
        f.feed(&samples, now);
        f.tick(now);
    }
    track_pads(su, now);
    // Hands off moves on by itself once its time is up.
    if let Some(f) = &mut su.flow
        && f.page == Page::Capture(Move::Rest)
        && f.left(now).is_none()
    {
        f.next(now);
    }
    // The move shown, for the finder's record of the readings (1 to 4, 5 the results).
    let phase = match su.flow.as_ref().map(|f| f.page) {
        Some(Page::Capture(m)) => Move::ALL
            .iter()
            .position(|&x| x == m)
            .map_or(0, |i| i as u8 + 1),
        Some(Page::Results) => 5,
        _ => 0,
    };
    gui.set_capture_phase(phase, su.flow.as_ref().map_or(&[], |f| f.only()));
    gui.set_capture_round(su.flow.as_ref().map_or(0, |f| f.round));
    su.sync(off, out);
    if su.flow.as_ref().is_some_and(Flow::capturing) {
        ctx.request_repaint_after(std::time::Duration::from_millis(33));
    } else if su.flow.as_ref().is_some_and(|f| f.left(now).is_some()) {
        ctx.request_repaint_after(std::time::Duration::from_millis(100));
    }
    let asking = su.flow.as_ref().is_some_and(|f| f.asking_free);
    if asking {
        nothing_let_go(ctx, w, su, now);
    } else if su.grab.is_none() && theme::escape_closes(ctx) {
        su.close(false, out);
        return;
    }
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("setup-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, _) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        });
    let width = WIDTH.min(screen.width() - 48.0).max(560.0);
    egui::Area::new(egui::Id::unique("setup"))
        .order(egui::Order::Foreground)
        .pivot(Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(20, 16))
                .show(ui, |ui| {
                    ui.set_width(width - 40.0);
                    header(ui, w, su);
                    ui.add_space(14.0);
                    let body = (screen.height() - 220.0).clamp(300.0, BODY + 120.0);
                    if !off {
                        // Off only (H13): switched on meanwhile, a move under way stops; the results keep the user's
                        // choices (stopped on every frame, they would be lost).
                        ui.allocate_ui(Vec2::new(ui.available_width(), body), |ui| {
                            ui.label(
                                RichText::new(w.get("device_setup.off_only", &[]))
                                    .color(theme::YELLOW),
                            );
                        });
                        if let Some(f) = &mut su.flow
                            && matches!(f.page, Page::Capture(_))
                        {
                            f.stop();
                        }
                    } else {
                        egui::ScrollArea::vertical()
                            .max_height(body)
                            .auto_shrink([false, true])
                            .show(ui, |ui| {
                                ui.set_min_height(body.min(BODY));
                                body_ui(ui, w, su, now);
                            });
                    }
                    ui.add_space(10.0);
                    ui.separator();
                    footer(ui, w, su, off, now, out);
                });
        });
}

/// Next in "let go from each side" with no axis let go: every axis would stay where left, sticks and pedals too (a
/// confirmation that says so). "Go on anyway" moves on; "Go back" (or Escape, or a click beside) stays.
fn nothing_let_go(ctx: &egui::Context, w: &Words, su: &mut SetupUi, now: f64) {
    let Some(f) = &mut su.flow else {
        return;
    };
    let mut go = false;
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(
        ctx,
        "setup-nothing-let-go",
        theme::YELLOW,
        452.0,
        kind,
        |ui| {
            crate::dialog::title(ui, w.get("device_setup.nothing_let_go_title", &[]));
            ui.add_space(6.0);
            crate::dialog::text(ui, w.get("device_setup.nothing_let_go_body", &[]));
            ui.add_space(12.0);
            let (anyway, back) =
                crate::dialog::buttons(ui, w.get("device_setup.nothing_let_go_back", &[]), |ui| {
                    ui.button(w.get("device_setup.nothing_let_go_go", &[]))
                        .clicked()
                });
            go = anyway;
            !anyway && !back
        },
    );
    if go {
        f.asking_free = false;
        f.next(now);
    } else if !open {
        f.asking_free = false;
    }
}

/// The device's name in its color, "Calibrate axes", its place in a walk.
fn header(ui: &mut egui::Ui, w: &Words, su: &SetupUi) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(&su.label)
                .color(theme::device(su.color))
                .sized(TextSize::Title)
                .strong(),
        );
        ui.label(RichText::new(w.get("device_setup.setup", &[])).color(DARK.faint));
        if let Some((n, of)) = su.turn {
            let turn = w.get(
                "device_setup.turn",
                &[("n", &n.to_string()), ("of", &of.to_string())],
            );
            ui.label(RichText::new(turn).color(DARK.muted));
        }
    });
}

fn body_ui(ui: &mut egui::Ui, w: &Words, su: &mut SetupUi, now: f64) {
    let Some(page) = su.flow.as_ref().map(|f| f.page) else {
        return;
    };
    match page {
        Page::Slide(i) => slide(ui, w, i),
        Page::Capture(m) => capture(ui, w, su, m, now),
        Page::Results => results(ui, w, su),
    }
}

fn slide(ui: &mut egui::Ui, w: &Words, i: usize) {
    ui.vertical_centered(|ui| {
        ui.set_max_width(580.0);
        ui.add_space(30.0);
        if i == 0 {
            ui.label(
                RichText::new(w.get("device_setup.slide1_title", &[]))
                    .sized(TextSize::Title)
                    .strong(),
            );
            ui.add_space(12.0);
            for line in w.get("device_setup.slide1_body", &[]).lines() {
                ui.label(RichText::new(line).color(DARK.muted));
                ui.add_space(4.0);
            }
        } else {
            // The four moves as a real list, then the vendor's app.
            ui.label(
                RichText::new(w.get("device_setup.slide2_title", &[]))
                    .sized(TextSize::Title)
                    .strong(),
            );
            ui.add_space(12.0);
            ui.with_layout(Layout::top_down(Align::Min), |ui| {
                for (k, m) in Move::ALL.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(110.0);
                        ui.label(
                            RichText::new(format!("{}.", k + 1))
                                .color(theme::HINT)
                                .strong(),
                        );
                        ui.label(RichText::new(w.get(move_name(*m), &[])).strong());
                        ui.label(RichText::new(w.get(move_line(*m), &[])).color(DARK.muted));
                    });
                    ui.add_space(2.0);
                }
            });
            ui.add_space(10.0);
            ui.label(RichText::new(w.get("device_setup.slide2_body", &[])).color(DARK.muted));
            ui.add_space(18.0);
            ui.label(RichText::new(w.get("device_setup.slide3_title", &[])).strong());
            ui.add_space(4.0);
            ui.label(RichText::new(w.get("device_setup.slide3_body", &[])).color(DARK.muted));
            ui.add_space(10.0);
            Frame::new()
                .stroke(Stroke::new(OUTLINE, theme::HINT))
                .corner_radius(CornerRadius::same(8))
                .inner_margin(Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.label(RichText::new(w.get("device_setup.slide3_tip", &[])).color(DARK.text))
                });
        }
        ui.add_space(24.0);
        // Where we are among the slides.
        let (rect, _) =
            ui.allocate_exact_size(Vec2::new(SLIDES as f32 * 14.0, 8.0), Sense::hover());
        for k in 0..SLIDES {
            let c = Pos2::new(rect.left() + 4.0 + k as f32 * 14.0, rect.center().y);
            let color = if k == i { DARK.muted } else { DARK.line };
            ui.painter().circle_filled(c, 3.5, color);
        }
    });
}

fn move_line(m: Move) -> &'static str {
    match m {
        Move::Rest => "device_setup.list_rest",
        Move::Limits => "device_setup.list_limits",
        Move::LetGo => "device_setup.list_let_go",
        Move::Slow => "device_setup.list_slow",
    }
}

/// The capture: the four moves on a strip, what to do now with its timer (a countdown for hands off, an open one
/// after), then the pads and a range bar per axis with what it still needs.
fn capture(ui: &mut egui::Ui, w: &Words, su: &mut SetupUi, m: Move, now: f64) {
    let Some(f) = su.flow.as_ref() else {
        return;
    };
    // The moves' strip.
    ui.horizontal(|ui| {
        let each = (ui.available_width() - 18.0) / 4.0;
        for (k, mv) in Move::ALL.iter().enumerate() {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(each, 26.0), Sense::hover());
            let color = match mv.cmp(&m) {
                std::cmp::Ordering::Less => DARK.ok,
                std::cmp::Ordering::Equal => theme::HINT,
                std::cmp::Ordering::Greater => DARK.line,
            };
            ui.painter()
                .line_segment([rect.left_top(), rect.right_top()], Stroke::new(3.0, color));
            ui.painter().text(
                rect.left_top() + Vec2::new(0.0, 8.0),
                Align2::LEFT_TOP,
                format!("{}. {}", k + 1, w.get(move_name(*mv), &[])),
                crate::theme::font(TextSize::Body),
                if *mv == m { DARK.text } else { DARK.faint },
            );
        }
    });
    ui.add_space(10.0);
    let (say, sub) = move_words(m);
    // No reading for a second: the device's open is slow, or it was unplugged.
    let silent = f.silent(now);
    // Hands off: nothing for the user to do, so nothing else to see: its words as a title, centered both ways, over a
    // ring that empties as the time runs out, then the next move by itself. Its countdown
    // waits for the first reading.
    if m == Move::Rest {
        let total = m.least().as_secs_f64();
        let left = f.left(now).unwrap_or(0.0);
        // Touched last time: started again, the axes named (DESIGN.md "Live health", point 11).
        let touched: Vec<String> = f.touched.iter().map(|&a| describe::axis(w, a)).collect();
        let sub = match (silent, touched.is_empty()) {
            (true, _) => w.get("device_setup.no_readings", &[]),
            (false, false) => w.get("device_setup.rest_touched", &[("axes", &w.list(&touched))]),
            (false, true) => w.get(sub, &[]),
        };
        hands_off(ui, &w.get(say, &[]), &sub, (left / total) as f32);
        return;
    }
    // No timer on the other moves: each axis says what it still needs.
    ui.label(RichText::new(w.get(say, &[])).sized(TextSize::Heading));
    ui.label(RichText::new(w.get(sub, &[])).color(DARK.muted));
    if silent {
        ui.label(RichText::new(w.get("device_setup.no_readings", &[])).color(theme::YELLOW));
    }
    ui.add_space(14.0);
    ui.horizontal_top(|ui| {
        let pads = if PADS { f.pads.clone() } else { Vec::new() };
        if !pads.is_empty() {
            ui.vertical(|ui| {
                for pad in pads {
                    pad_ui(ui, w, su, pad, m);
                    ui.add_space(10.0);
                }
            });
            ui.add_space(16.0);
        }
        let Some(f) = su.flow.as_ref() else {
            return;
        };
        // Every axis on a range bar, on every move, the pads' axes too.
        ui.vertical(|ui| {
            let label_w = 70.0;
            let state_w = 220.0;
            for &a in &f.axes {
                ui.horizontal(|ui| {
                    ui.allocate_ui(Vec2::new(label_w, BAR), |ui| {
                        ui.label(RichText::new(describe::axis(w, a)).color(DARK.muted));
                    });
                    let bar_w = (ui.available_width() - state_w).max(120.0);
                    let (rect, _) = ui.allocate_exact_size(Vec2::new(bar_w, BAR), Sense::hover());
                    track(ui, rect);
                    if let Some(&(lo, hi)) = f.seen.get(&a) {
                        ui.painter().rect_filled(
                            span(rect, lo, hi),
                            CornerRadius::same(3),
                            Color32::from_white_alpha(26),
                        );
                    }
                    if let Some(&v) = f.last.get(&a) {
                        dot(ui, rect, v);
                    }
                    let p = f.progress(a, m);
                    // Left alone in "let go": gray, not a green tick (it stays where left, H10).
                    let (text, done) = (progress_words(w, p), p.done() && !p.left_alone());
                    let color = if done { DARK.ok } else { DARK.faint };
                    let text = if done && m != Move::Rest {
                        format!("✓ {text}")
                    } else {
                        text
                    };
                    ui.label(RichText::new(text).color(color));
                });
                ui.add_space(6.0);
            }
        });
    });
}

/// Hands off's page: the title and its line centered in the room left, a ring under them, `left` of it still lit (1
/// full, 0 gone), emptying clockwise from the top.
pub(crate) fn hands_off(ui: &mut egui::Ui, title: &str, line: &str, left: f32) {
    let room = ui.available_size().max(Vec2::new(300.0, 300.0));
    let (rect, _) = ui.allocate_exact_size(room, Sense::hover());
    let p = ui.painter();
    let r = 46.0;
    // Title, line, then the ring: centered as one block.
    let block = 34.0 + 26.0 + 30.0 + 2.0 * r;
    let top = rect.center().y - block / 2.0;
    p.text(
        Pos2::new(rect.center().x, top),
        Align2::CENTER_TOP,
        title,
        FontId::proportional(24.0),
        DARK.text,
    );
    p.text(
        Pos2::new(rect.center().x, top + 38.0),
        Align2::CENTER_TOP,
        line,
        crate::theme::font(TextSize::Heading),
        DARK.muted,
    );
    let c = Pos2::new(rect.center().x, top + 34.0 + 26.0 + 30.0 + r);
    ring_arc(p, c, r, 0.0, std::f32::consts::TAU, DARK.line);
    let left = left.clamp(0.0, 1.0);
    if left > 0.0 {
        // From the top, clockwise, over what's left.
        let start = -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (1.0 - left);
        ring_arc(p, c, r, start, std::f32::consts::TAU * left, theme::HINT);
    }
}

/// A waiter's ring, or a piece of it: `sweep` radians from `start`, clockwise, 6 px wide. The back ring and its lit
/// arc both drawn by it, so they sit on the same pixels (a circle and a line don't).
pub(crate) fn ring_arc(p: &egui::Painter, c: Pos2, r: f32, start: f32, sweep: f32, color: Color32) {
    let n = ((64.0 * sweep / std::f32::consts::TAU).ceil() as usize).max(2);
    let points: Vec<Pos2> = (0..=n)
        .map(|k| {
            let t = start + sweep * k as f32 / n as f32;
            c + Vec2::new(t.cos(), t.sin()) * r
        })
        .collect();
    p.add(Shape::line(points, Stroke::new(6.0, color)));
}

fn move_name(m: Move) -> &'static str {
    match m {
        Move::Rest => "device_setup.move_rest",
        Move::Limits => "device_setup.move_limits",
        Move::LetGo => "device_setup.move_let_go",
        Move::Slow => "device_setup.move_slow",
    }
}

fn move_words(m: Move) -> (&'static str, &'static str) {
    match m {
        Move::Rest => ("device_setup.rest_say", "device_setup.rest_sub"),
        Move::Limits => ("device_setup.limits_say", "device_setup.limits_sub"),
        Move::LetGo => ("device_setup.let_go_say", "device_setup.let_go_sub"),
        Move::Slow => ("device_setup.slow_say", "device_setup.slow_sub"),
    }
}

/// What an axis still needs in this move, in words.
fn progress_words(w: &Words, p: Progress) -> String {
    match p {
        Progress::Still => String::new(),
        Progress::NotNeeded => w.get("device_setup.nothing_here", &[]),
        Progress::Ends {
            low: true,
            high: true,
            ..
        } => w.get("device_setup.ends_reached", &[]),
        Progress::Ends { moved: false, .. } => w.get("device_setup.not_moved", &[]),
        Progress::Ends { low, .. } => w.get(
            if low {
                "device_setup.high_end_left"
            } else {
                "device_setup.low_end_left"
            },
            &[],
        ),
        p if p.left_alone() => w.get("device_setup.let_go_alone", &[]),
        Progress::LetGos {
            below,
            above,
            need_below,
            need_above,
        } => {
            let n = |k: usize| k.min(LET_GOS).to_string();
            let need = LET_GOS.to_string();
            match (need_below, need_above) {
                (true, true) => w.get(
                    "device_setup.let_gos",
                    &[("low", &n(below)), ("high", &n(above)), ("need", &need)],
                ),
                _ => w.get(
                    "device_setup.let_gos_one",
                    &[("n", &n(below.max(above))), ("need", &need)],
                ),
            }
        }
        Progress::Passes(k) => w.get(
            "device_setup.passes",
            &[
                ("n", &k.min(PASSES).to_string()),
                ("need", &PASSES.to_string()),
            ],
        ),
    }
}

/// A pad: the stick seen from above, its dot, the disc it reached ("to the limits"), its let-go landings.
fn pad_ui(ui: &mut egui::Ui, w: &Words, su: &SetupUi, pad: (Axis, Axis), m: Move) {
    let Some(f) = su.flow.as_ref() else {
        return;
    };
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(PAD), Sense::hover());
        let p = ui.painter();
        let c = rect.center();
        let r = PAD / 2.0 - 6.0;
        p.rect_filled(
            rect,
            CornerRadius::same(8),
            Color32::from_rgb(0x23, 0x23, 0x21),
        );
        p.rect_stroke(
            rect,
            CornerRadius::same(8),
            Stroke::new(0.5, DARK.line),
            StrokeKind::Inside,
        );
        p.line_segment(
            [
                Pos2::new(c.x, rect.top() + 6.0),
                Pos2::new(c.x, rect.bottom() - 6.0),
            ],
            Stroke::new(0.5, DARK.line),
        );
        p.line_segment(
            [
                Pos2::new(rect.left() + 6.0, c.y),
                Pos2::new(rect.right() - 6.0, c.y),
            ],
            Stroke::new(0.5, DARK.line),
        );
        if let Some(reach) = su.reach.get(&pad) {
            let points: Vec<Pos2> = (0..BUCKETS)
                .map(|k| {
                    let t = k as f32 / BUCKETS as f32 * std::f32::consts::TAU;
                    c + Vec2::new(t.cos(), -t.sin()) * reach[k] * r
                })
                .collect();
            if reach.iter().any(|&d| d > 0.05) {
                p.add(Shape::convex_polygon(
                    points,
                    theme::HINT.gamma_multiply(0.18),
                    Stroke::new(1.0, theme::HINT.gamma_multiply(0.6)),
                ));
            }
        }
        if m >= Move::LetGo
            && let Some(l) = su.landings.get(&pad)
        {
            for &q in l {
                p.circle_filled(c + q.to_vec2() * r, 3.0, BAND);
            }
        }
        if let (Some(&x), Some(&y)) = (f.last.get(&pad.0), f.last.get(&pad.1)) {
            let q = c + Vec2::new(x as f32, y as f32) * r;
            p.circle_filled(q, 5.0, DARK.text);
        }
        ui.label(
            RichText::new(w.get(
                "device_setup.pad",
                &[
                    ("x", &describe::axis(w, pad.0)),
                    ("y", &describe::axis(w, pad.1)),
                ],
            ))
            .color(DARK.faint),
        );
    });
}

/// The pads' disc and landings, from the latest readings (the GUI's frames are plenty for a drawing).
fn track_pads(su: &mut SetupUi, now: f64) {
    let Some(f) = su.flow.as_ref() else {
        return;
    };
    let Page::Capture(m) = f.page else {
        return;
    };
    for &pad in &f.pads {
        let (Some(&x), Some(&y)) = (f.last.get(&pad.0), f.last.get(&pad.1)) else {
            continue;
        };
        let q = Pos2::new(x as f32, y as f32);
        if m == Move::Limits {
            let d = q.to_vec2().length().min(1.0);
            let t = (-q.y).atan2(q.x).rem_euclid(std::f32::consts::TAU);
            let k = ((t / std::f32::consts::TAU * BUCKETS as f32) as usize).min(BUCKETS - 1);
            let reach = su.reach.entry(pad).or_insert([0.0; BUCKETS]);
            reach[k] = reach[k].max(d);
        }
        if m == Move::LetGo {
            let still = su.still.entry(pad).or_insert((now, q, false));
            if (q - still.1).length() > 0.02 {
                *still = (now, q, false);
            } else if !still.2 && now - still.0 >= 0.25 {
                still.2 = true;
                su.landings.entry(pad).or_default().push(q);
            }
        }
    }
}

/// The device's axes view: every axis with its findings drawn on its range, a tick or a warning sign; one opened.
/// Every card the same width; an opened card puts its kind on top, its own range bar shows the zoomed part, and a
/// Done closes it.
fn results(ui: &mut egui::Ui, w: &Words, su: &mut SetupUi) {
    // A grab ends with the press, even when its strip went.
    if !ui.input(|i| i.pointer.any_down()) {
        su.grab = None;
    }
    let Some(f) = su.flow.as_mut() else {
        return;
    };
    let (stopped, reopened) = (f.stopped, f.reopened);
    let last = f.last.clone();
    let Some(r) = f.results.as_mut() else {
        return;
    };
    // The first axis left to do (yellow: not measured, a dead sensor) opened, once per results.
    if !su.opened_first {
        su.opened_first = true;
        if su.open_axis.is_none() {
            su.open_axis = r.axes.iter().find(|a| !a.done()).map(|a| a.axis);
        }
    }
    let mut summary = match reopened {
        true => w.get("device_setup.saved_summary", &[]),
        false => w.get("device_setup.results_summary", &[]),
    };
    if stopped {
        summary = format!("{} {summary}", w.get("device_setup.stopped_early", &[]));
    }
    ui.label(RichText::new(summary).color(DARK.muted));
    ui.add_space(6.0);
    legend(ui, w);
    ui.add_space(10.0);
    let card_w = ui.available_width() - 24.0;
    for a in &mut r.axes {
        let open = su.open_axis == Some(a.axis);
        let raw = last.get(&a.axis).copied();
        // The zoomed part, kept still while the edges move (Ctrl + wheel zooms it).
        let window = match (open, a.band()) {
            (true, Some(band)) => Some(*su.zoom.entry(a.axis).or_insert_with(|| zoom_around(band))),
            _ => None,
        };
        let mut close = false;
        Frame::new()
            .fill(Color32::from_rgb(0x34, 0x33, 0x31))
            .stroke(Stroke::new(0.5, if open { DARK.muted } else { DARK.line }))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(card_w);
                let mut bar_rect = Rect::NOTHING;
                let mut tick_left = f32::INFINITY;
                let row = ui
                    .horizontal(|ui| {
                        let level = if a.ignored {
                            Level::Gray
                        } else if a.done() {
                            Level::Green
                        } else {
                            Level::Yellow
                        };
                        theme::sign(ui, level, TextSize::Body);
                        ui.allocate_ui(Vec2::new(64.0, BAR), |ui| {
                            ui.label(RichText::new(describe::axis(w, a.axis)).strong());
                        });
                        let bar_w = (ui.available_width() - 300.0).max(160.0);
                        let (rect, _) =
                            ui.allocate_exact_size(Vec2::new(bar_w, BAR + 4.0), Sense::hover());
                        range_bar(ui, rect, a, (-1.0, 1.0), raw);
                        bar_rect = rect;
                        ui.label(RichText::new(kind_words(w, a)).color(DARK.faint));
                        // Ticked: captured again by the footer's button.
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            let mut on = su.ticked.contains(&a.axis);
                            let tick = ui
                                .checkbox(&mut on, w.get("device_setup.capture_again", &[]))
                                .on_hover_text(w.get("device_setup.capture_axis_hint", &[]));
                            if tick.changed() {
                                match on {
                                    true => su.ticked.insert(a.axis),
                                    false => su.ticked.remove(&a.axis),
                                };
                            }
                            tick_left = tick.rect.left();
                        });
                    })
                    .response;
                if let Some(win) = window {
                    ui.painter().rect_stroke(
                        span(bar_rect, win.0, win.1).expand(2.0),
                        CornerRadius::same(3),
                        Stroke::new(1.0, theme::HINT),
                        StrokeKind::Outside,
                    );
                }
                if ui
                    .interact(
                        row.rect.with_max_x(row.rect.right().min(tick_left - 4.0)),
                        egui::Id::unique(("setup-row", a.axis)),
                        Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    su.open_axis = if open { None } else { Some(a.axis) };
                }
                if open {
                    ui.add_space(6.0);
                    close =
                        axis_details(ui, w, a, raw, bar_rect, window, &mut su.zoom, &mut su.grab);
                }
            });
        if close {
            su.open_axis = None;
        }
        ui.add_space(6.0);
    }
}

/// The part of the travel the zoom shows at first: the rest zone in the middle, four times its width (at least 12 %).
fn zoom_around((lo, hi): (f64, f64)) -> (f64, f64) {
    let half = ((hi - lo) * 2.0).max(0.12);
    let mid = (lo + hi) / 2.0;
    let (a, b) = (mid - half, mid + half);
    // Kept inside the travel, its width kept.
    if a < -1.0 {
        (-1.0, (b - a - 1.0).min(1.0))
    } else if b > 1.0 {
        ((1.0 - (b - a)).max(-1.0), 1.0)
    } else {
        (a, b)
    }
}

fn legend(ui: &mut egui::Ui, w: &Words) {
    ui.horizontal_wrapped(|ui| {
        for (color, key) in [
            (BAND, "device_setup.f_band"),
            (JUMP, "device_setup.f_jump"),
            (NOISE, "device_setup.f_noise"),
            (SHORT, "device_setup.f_short"),
        ] {
            let (rect, _) = ui.allocate_exact_size(Vec2::new(16.0, 10.0), Sense::hover());
            swatch(ui, rect, color, key);
            ui.label(RichText::new(w.get(key, &[])).color(DARK.muted));
            ui.add_space(10.0);
        }
    });
}

/// A finding's swatch: its color and its hatch (color is never alone).
fn swatch(ui: &egui::Ui, rect: Rect, color: Color32, key: &str) {
    let p = ui.painter();
    match key {
        "device_setup.f_band" => {
            p.rect_filled(rect, CornerRadius::same(2), color.gamma_multiply(0.4));
            p.rect_stroke(
                rect,
                CornerRadius::same(2),
                Stroke::new(1.5, color),
                StrokeKind::Inside,
            );
        }
        "device_setup.f_jump" => hatch(p, rect, color, 1.0),
        "device_setup.f_noise" => comb(p, rect, color),
        _ => hatch(p, rect, color, -1.0),
    }
}

fn kind_words(w: &Words, a: &AxisResult) -> String {
    if a.ignored {
        return w.get("device_setup.ignored", &[]);
    }
    if a.skipped {
        return w.get("device_setup.skipped", &[]);
    }
    match a.kind() {
        None if a.dead => w.get("device_setup.no_reading", &[]),
        None => w.get("device_setup.not_measured", &[]),
        Some(AxisKind::Centered) => w.get("device_setup.kind_centered", &[]),
        Some(AxisKind::SpringsToEnd { .. }) => w.get("device_setup.kind_springs", &[]),
        Some(AxisKind::Free) => w.get("device_setup.kind_free", &[]),
    }
}

/// "This axis": its kind, our guess first, on top of the opened card.
fn kind_row(
    ui: &mut egui::Ui,
    w: &Words,
    a: &mut AxisResult,
    zoom: &mut BTreeMap<Axis, (f64, f64)>,
) {
    let Some(findings) = a.findings.clone() else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("device_setup.this_axis", &[])).color(DARK.muted));
        let kind = a.kind();
        let rest_high = findings.rest.0 + findings.rest.1 > 0.0;
        for (k, key) in [
            (AxisKind::Centered, "device_setup.kind_centered"),
            (
                AxisKind::SpringsToEnd { high: rest_high },
                "device_setup.kind_springs",
            ),
            (AxisKind::Free, "device_setup.kind_free"),
        ] {
            let on = match (kind, k) {
                (Some(AxisKind::SpringsToEnd { .. }), AxisKind::SpringsToEnd { .. }) => true,
                (Some(x), y) => x == y,
                _ => false,
            };
            if ui.selectable_label(on, w.get(key, &[])).clicked() && !on {
                a.set_kind(k);
                // Its band moved with the kind: the zoom follows once.
                zoom.remove(&a.axis);
            }
        }
        ui.label(RichText::new(w.get("device_setup.our_guess", &[])).color(DARK.faint));
    });
    // A free axis: no rest zone unless the user adds one for a detent.
    if a.kind() == Some(AxisKind::Free) {
        ui.horizontal(|ui| {
            let (key, hint) = match a.has_zone() {
                true => ("device_setup.remove_zone", "device_setup.remove_zone_hint"),
                false => ("device_setup.add_zone", "device_setup.add_zone_hint"),
            };
            if ui
                .button(w.get(key, &[]))
                .on_hover_text(w.get(hint, &[]))
                .clicked()
            {
                match a.has_zone() {
                    true => a.remove_zone(),
                    false => a.add_zone(),
                }
                zoom.remove(&a.axis);
            }
        });
    }
}

/// An axis opened: the zoomed strip (edges and zone dragged, Ctrl + wheel zooms), each finding with Apply / Leave it,
/// the response graph with a live dot (now vs with our fix), Skip and Done. Returns true on Done.
#[allow(clippy::too_many_arguments)]
fn axis_details(
    ui: &mut egui::Ui,
    w: &Words,
    a: &mut AxisResult,
    raw: Option<f64>,
    bar_rect: Rect,
    window: Option<(f64, f64)>,
    zoom: &mut BTreeMap<Axis, (f64, f64)>,
    grab: &mut Option<(Axis, Grab)>,
) -> bool {
    let Some(findings) = a.findings.clone() else {
        // A dead sensor (H25): said, never ignored for the user; the Ignore box is below, by Skip.
        let key = match (a.ignored, a.dead) {
            (true, _) => "device_setup.ignored_why",
            (false, true) => "device_setup.dead_line",
            (false, false) => "device_setup.not_measured_why",
        };
        ui.label(
            RichText::new(w.get(key, &[("axis", &describe::axis(w, a.axis))])).color(DARK.muted),
        );
        return done_row(ui, w, a, zoom);
    };
    if a.touched_at_rest {
        // H22: hands off went on after its third try.
        ui.label(
            RichText::new(w.get(
                "device_setup.touched_at_rest",
                &[("axis", &describe::axis(w, a.axis))],
            ))
            .color(DARK.muted),
        );
        ui.add_space(4.0);
    }
    if let Some(win) = window.filter(|_| a.has_zone()) {
        zoom_strip(ui, w, a, raw, bar_rect, win, zoom, grab);
        ui.add_space(6.0);
    }
    // The findings, each with Apply / Leave it (the rest zone is the calibration itself: no choice there).
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            let pct = |v: f64| format!("{} %", w.number((v + 1.0) * 50.0, 1));
            if let Some((lo, hi)) = a.band().filter(|_| a.has_zone()) {
                finding(
                    ui,
                    BAND,
                    "device_setup.f_band",
                    &w.get(
                        "device_setup.band_line",
                        &[("lo", &pct(lo)), ("hi", &pct(hi))],
                    ),
                );
            }
            // The jump folds in only for the kind the capture found: no dead choice.
            if findings.has_jump() && a.kind() == Some(findings.kind) {
                let (lo, hi) = findings.jump;
                let text = w.get(
                    "device_setup.jump_line",
                    &[
                        ("lo", &lo.map_or("—".into(), pct)),
                        ("hi", &hi.map_or("—".into(), pct)),
                    ],
                );
                let mut on = a.choices.jump;
                finding_choice(ui, w, JUMP, "device_setup.f_jump", &text, &mut on);
                a.choices.jump = on;
            }
            // The vendor's app holds the center: said, with the advice; our rest zone applies anyway.
            if findings.held_center {
                finding(
                    ui,
                    JUMP,
                    "device_setup.f_jump",
                    &w.get(
                        "device_setup.held_center_line",
                        &[("axis", &describe::axis(w, a.axis))],
                    ),
                );
            }
            if findings.noisy() {
                let text = w.get(
                    "device_setup.noise_line",
                    &[
                        ("axis", &describe::axis(w, a.axis)),
                        ("noise", &w.number(findings.noise * 50.0, 1)),
                        ("filter", &w.number(findings.filter() * 50.0, 1)),
                    ],
                );
                let mut on = a.choices.filter;
                finding_choice(ui, w, NOISE, "device_setup.f_noise", &text, &mut on);
                a.choices.filter = on;
            }
            let (short_lo, short_hi) = findings.short();
            if short_lo || short_hi {
                let text = w.get(
                    "device_setup.short_line",
                    &[("lo", &pct(findings.ends.0)), ("hi", &pct(findings.ends.1))],
                );
                let mut on = a.choices.ends;
                finding_choice(ui, w, SHORT, "device_setup.f_short", &text, &mut on);
                a.choices.ends = on;
            }
            if !findings.has_jump()
                && !findings.held_center
                && !findings.noisy()
                && !short_lo
                && !short_hi
            {
                ui.label(RichText::new(w.get("device_setup.all_good", &[])).color(DARK.ok));
            }
        });
        ui.add_space(12.0);
        // The response graph isn't shown ([`response_graph`], kept in case it's missed).
    });
    done_row(ui, w, a, zoom)
}

/// Skip on the left, Done on the right (closes the card). True on Done.
fn done_row(
    ui: &mut egui::Ui,
    w: &Words,
    a: &mut AxisResult,
    zoom: &mut BTreeMap<Axis, (f64, f64)>,
) -> bool {
    // Its kind, just above Skip and Done.
    if a.findings.is_some() {
        ui.add_space(8.0);
        kind_row(ui, w, a, zoom);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        // "Ignore this axis" (H25), apart from Skip: Skip is "not now" and keeps the yellow, Ignore is "dead or unused".
        if ui
            .checkbox(&mut a.ignored, w.get("device_setup.ignore_axis", &[]))
            .changed()
            && a.ignored
        {
            a.skipped = false;
        }
        if !a.ignored {
            let key = if a.skipped {
                "device_setup.unskip"
            } else {
                "device_setup.skip_axis"
            };
            if ui.button(w.get(key, &[])).clicked() {
                a.skipped = !a.skipped;
            }
        }
        if a.skipped {
            ui.label(RichText::new(w.get("device_setup.skipped_why", &[])).color(DARK.faint));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            theme::suggested(ui, w.get("device_setup.done", &[])).clicked()
        })
        .inner
    })
    .inner
}

fn finding(ui: &mut egui::Ui, color: Color32, key: &str, text: &str) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(14.0, 10.0), Sense::hover());
        swatch(ui, rect.translate(Vec2::new(0.0, 4.0)), color, key);
        ui.add(egui::Label::new(RichText::new(text).color(DARK.text)).wrap());
    });
    ui.add_space(4.0);
}

fn finding_choice(
    ui: &mut egui::Ui,
    w: &Words,
    color: Color32,
    key: &str,
    text: &str,
    on: &mut bool,
) {
    finding(ui, color, key, text);
    ui.horizontal(|ui| {
        ui.add_space(20.0);
        if ui
            .selectable_label(*on, w.get("device_setup.apply_it", &[]))
            .clicked()
        {
            *on = true;
        }
        if ui
            .selectable_label(!*on, w.get("device_setup.leave_it", &[]))
            .clicked()
        {
            *on = false;
        }
    });
    ui.add_space(6.0);
}

/// What a press on the zoom strip took: an edge, or the zone (where it was grabbed, its edges then).
#[derive(Debug, Clone, Copy)]
pub(crate) enum Grab {
    Low,
    High,
    Zone(f64, f64, f64),
    /// The strip's empty part: where it was pressed (x) and the zoomed part then.
    Pan(f32, f64, f64),
}

/// The zoomed strip, linked by two lines to the window drawn on the axis's own bar: the rest zone as a zone's range
/// (a bar over a thin travel, a thin handle at each end sticking out below, its value under it). Drag an edge or the
/// zone; the window stays put; Ctrl + wheel zooms around the pointer, a drag outside the zone moves it.
#[allow(clippy::too_many_arguments)]
fn zoom_strip(
    ui: &mut egui::Ui,
    w: &Words,
    a: &mut AxisResult,
    raw: Option<f64>,
    bar_rect: Rect,
    window: (f64, f64),
    zoom: &mut BTreeMap<Axis, (f64, f64)>,
    grab: &mut Option<(Axis, Grab)>,
) {
    let Some((lo, hi)) = a.band() else {
        return;
    };
    let has_zone = a.has_zone();
    ui.label(RichText::new(w.get("device_setup.zoom_hint", &[])).color(DARK.faint));
    ui.add_space(4.0);
    let width = bar_rect.width();
    let (rect, response) = ui.allocate_exact_size(
        Vec2::new(ui.available_width(), 52.0),
        Sense::click_and_drag(),
    );
    let strip = Rect::from_min_size(
        Pos2::new(bar_rect.left(), rect.top() + 12.0),
        Vec2::new(width, 10.0),
    );
    let (w0, w1) = window;
    let x_of = |v: f64| strip.left() + ((v - w0) / (w1 - w0)) as f32 * strip.width();
    let value_at = |x: f32| w0 + f64::from((x - strip.left()) / strip.width()) * (w1 - w0);
    let p = ui.painter();
    let win = span(bar_rect, w0, w1);
    p.line_segment(
        [win.left_bottom() + Vec2::new(-2.0, 2.0), strip.left_top()],
        Stroke::new(0.5, theme::HINT),
    );
    p.line_segment(
        [win.right_bottom() + Vec2::new(2.0, 2.0), strip.right_top()],
        Stroke::new(0.5, theme::HINT),
    );

    // Ctrl + wheel zooms around the pointer, the window kept inside the travel; the wheel alone scrolls the page.
    // egui turns Ctrl + wheel into its zoom delta (the scroll is then none).
    if response.hovered() {
        let zoom_by = ui.input(egui::InputState::zoom_delta);
        if zoom_by != 1.0
            && let Some(q) = response.hover_pos()
        {
            let at = value_at(q.x).clamp(w0, w1);
            let k = 1.0 / f64::from(zoom_by);
            let span = ((w1 - w0) * k).clamp(0.02, 2.0);
            let t = (at - w0) / (w1 - w0);
            let mut a0 = at - t * span;
            let mut a1 = a0 + span;
            if a0 < -1.0 {
                a1 += -1.0 - a0;
                a0 = -1.0;
            }
            if a1 > 1.0 {
                a0 -= a1 - 1.0;
                a1 = 1.0;
            }
            zoom.insert(a.axis, (a0.max(-1.0), a1.min(1.0)));
        }
    }

    // Dragging: an edge, or the zone (its width kept).
    let part = |x: f32| {
        let (xl, xh) = (x_of(lo), x_of(hi));
        if has_zone && (x - xl).abs() <= 6.0 && (x - xl).abs() <= (x - xh).abs() {
            Some(Grab::Low)
        } else if has_zone && (x - xh).abs() <= 6.0 {
            Some(Grab::High)
        } else if x > xl && x < xh && has_zone {
            Some(Grab::Zone(value_at(x), lo, hi))
        } else {
            // Elsewhere: a drag moves the zoomed part.
            Some(Grab::Pan(x, w0, w1))
        }
    };
    if let Some(q) = response.hover_pos().filter(|_| grab.is_none()) {
        match part(q.x) {
            Some(Grab::Low | Grab::High) => {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal)
            }
            Some(Grab::Zone(..)) => ui.ctx().set_cursor_icon(egui::CursorIcon::Grab),
            Some(Grab::Pan(..)) | None => {}
        }
    }
    if response.drag_started()
        && let Some(g) = ui
            .input(|i| i.pointer.press_origin())
            .and_then(|q| part(q.x))
    {
        *grab = Some((a.axis, g));
    }
    let (mut l, mut h) = (lo, hi);
    if let Some((axis, g)) = *grab
        && axis == a.axis
    {
        if let Some(q) = ui.input(|i| i.pointer.interact_pos()) {
            let v = value_at(q.x).clamp(-1.0, 1.0);
            match g {
                // The handles never meet: a zero-wide zone is none on a free axis.
                Grab::Low => l = v.min(h - MIN_DRAG),
                Grab::High => h = v.max(l + MIN_DRAG),
                // Its width kept to where a live side would get too short.
                Grab::Zone(at, l0, h0) => {
                    if let Some(c) = a.calibration() {
                        (l, h) = sidestick_core::calibration::move_zone(
                            c.kind(),
                            c.ends(),
                            (l0, h0),
                            v - at,
                        );
                    }
                }
                Grab::Pan(x0, p0, p1) => {
                    let d = f64::from((x0 - q.x) / strip.width()) * (p1 - p0);
                    let d = d.clamp(-1.0 - p0, 1.0 - p1);
                    zoom.insert(a.axis, (p0 + d, p1 + d));
                }
            }
            if (l, h) != (lo, hi) {
                a.choices.band = Some((l, h));
            }
        }
        if !ui.input(|i| i.pointer.any_down()) {
            *grab = None;
        }
    }

    // The look, as a zone's range bar.
    let p = ui.painter();
    p.rect_filled(strip, 5.0, DARK.line);
    if let Some(f) = &a.findings {
        let part_rect = |x0: f64, x1: f64| {
            Rect::from_x_y_ranges(
                x_of(x0.max(w0)).max(strip.left())..=x_of(x1.min(w1)).min(strip.right()),
                strip.y_range(),
            )
        };
        if let Some(j) = f.jump.0 {
            hatch(p, part_rect(j, f.rest.0), JUMP, 1.0);
        }
        if let Some(j) = f.jump.1 {
            hatch(p, part_rect(f.rest.1, j), JUMP, 1.0);
        }
        if f.noisy() {
            let mid = (f.rest.0 + f.rest.1) / 2.0;
            comb(
                p,
                part_rect(mid - 2.0 * f.noise, mid + 2.0 * f.noise),
                NOISE,
            );
        }
    }
    if a.kind() == Some(AxisKind::Centered) && w0 < 0.0 && w1 > 0.0 {
        p.line_segment(
            [
                Pos2::new(x_of(0.0), strip.top() - 4.0),
                Pos2::new(x_of(0.0), strip.bottom() + 4.0),
            ],
            Stroke::new(0.5, DARK.faint),
        );
    }
    let (xl, xh) = (x_of(l).max(strip.left()), x_of(h).min(strip.right()));
    let zone = Rect::from_min_max(
        Pos2::new(xl, strip.top() - 3.0),
        Pos2::new(xh.max(xl + 1.0), strip.bottom() + 3.0),
    );
    p.rect_filled(zone, 0.0, BAND.gamma_multiply(0.7));
    let held = grab.filter(|(axis, _)| *axis == a.axis).map(|(_, g)| g);
    for (x, is_low) in [(x_of(l), true), (x_of(h), false)] {
        if x < strip.left() - 1.0 || x > strip.right() + 1.0 {
            continue;
        }
        let thick = match held {
            Some(Grab::Low) if is_low => 4.0,
            Some(Grab::High) if !is_low => 4.0,
            _ => 2.0,
        };
        p.line_segment(
            [
                Pos2::new(x, strip.top() - 3.0),
                Pos2::new(x, strip.bottom() + 10.0),
            ],
            Stroke::new(thick, BAND),
        );
    }
    if let Some(v) = raw.filter(|v| (w0..=w1).contains(v)) {
        let c = Pos2::new(x_of(v), strip.center().y);
        p.circle_filled(c, 5.0, DARK.bg);
        p.circle_filled(c, 4.0, DARK.text);
    }
    // The values under their handles, pushed apart when they'd overlap; the window's ends at the far sides.
    let font = crate::theme::font(TextSize::Small);
    let pct = |v: f64| format!("{} %", w.number((v + 1.0) * 50.0, 1));
    let y = strip.bottom() + 12.0;
    let (mut xa, mut xb) = (x_of(l), x_of(h));
    if xb - xa < 64.0 {
        let mid = (xa + xb) / 2.0;
        xa = mid - 32.0;
        xb = mid + 32.0;
    }
    p.text(
        Pos2::new(xa, y),
        Align2::CENTER_TOP,
        pct(l),
        font.clone(),
        BAND,
    );
    p.text(
        Pos2::new(xb, y),
        Align2::CENTER_TOP,
        pct(h),
        font.clone(),
        BAND,
    );
    p.text(
        Pos2::new(strip.left(), strip.top() - 4.0),
        Align2::LEFT_BOTTOM,
        pct(w0),
        font.clone(),
        DARK.faint,
    );
    p.text(
        Pos2::new(strip.right(), strip.top() - 4.0),
        Align2::RIGHT_BOTTOM,
        pct(w1),
        font,
        DARK.faint,
    );
}

/// An axis's range: the travel reached, its findings, the middle, a live dot; `window` is the part shown (raw).
fn range_bar(ui: &egui::Ui, rect: Rect, a: &AxisResult, window: (f64, f64), raw: Option<f64>) {
    let at = |v: f64| {
        rect.left()
            + (((v - window.0) / (window.1 - window.0)).clamp(0.0, 1.0)) as f32 * rect.width()
    };
    let part = |lo: f64, hi: f64| Rect::from_x_y_ranges(at(lo)..=at(hi), rect.y_range());
    track(ui, rect);
    let p = ui.painter();
    let Some(f) = &a.findings else {
        return;
    };
    p.rect_filled(
        part(f.ends.0, f.ends.1),
        CornerRadius::ZERO,
        Color32::from_white_alpha(18),
    );
    if a.kind() == Some(AxisKind::Centered) && window.0 < 0.0 && window.1 > 0.0 {
        p.line_segment(
            [
                Pos2::new(at(0.0), rect.top()),
                Pos2::new(at(0.0), rect.bottom()),
            ],
            Stroke::new(0.5, DARK.faint),
        );
    }
    let (s_lo, s_hi) = f.short();
    if s_lo {
        hatch(p, part(-1.0, f.ends.0), SHORT, -1.0);
    }
    if s_hi {
        hatch(p, part(f.ends.1, 1.0), SHORT, -1.0);
    }
    if let (Some(j), true) = (f.jump.0, a.choices.jump || window != (-1.0, 1.0)) {
        hatch(p, part(j, f.rest.0), JUMP, 1.0);
    }
    if let Some(j) = f.jump.1 {
        hatch(p, part(f.rest.1, j), JUMP, 1.0);
    }
    if let Some((lo, hi)) = a.band().filter(|_| a.has_zone()) {
        let b = part(lo, hi);
        let b = if b.width() < 2.0 {
            Rect::from_center_size(b.center(), Vec2::new(2.0, b.height()))
        } else {
            b
        };
        p.rect_filled(b, CornerRadius::ZERO, BAND.gamma_multiply(0.35));
        p.line_segment([b.left_top(), b.left_bottom()], Stroke::new(1.5, BAND));
        p.line_segment([b.right_top(), b.right_bottom()], Stroke::new(1.5, BAND));
    }
    if f.noisy() {
        let mid = (f.rest.0 + f.rest.1) / 2.0;
        comb(
            p,
            part(mid - 2.0 * f.noise, mid + 2.0 * f.noise).shrink2(Vec2::new(0.0, 3.0)),
            NOISE,
        );
    }
    if let Some(v) = raw.filter(|v| (window.0..=window.1).contains(v)) {
        dot_at(p, Pos2::new(at(v), rect.center().y), rect.height());
    }
}

#[allow(dead_code)] // not shown today, back if it's missed
/// What the game gets: now (the straight diagonal, faint) and with our fix (the calibration's map), a live dot on
/// each (point 9, step 4: the user moves the stick to feel it).
fn response_graph(ui: &mut egui::Ui, w: &Words, a: &AxisResult, raw: Option<f64>) {
    let Some(cal) = a.calibration() else {
        return;
    };
    ui.vertical(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(230.0, 130.0), Sense::hover());
        let p = ui.painter();
        p.rect_filled(
            rect,
            CornerRadius::same(4),
            Color32::from_rgb(0x23, 0x23, 0x21),
        );
        p.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(0.5, DARK.line),
            StrokeKind::Inside,
        );
        let pt = |x: f64, y: f64| {
            Pos2::new(
                rect.left() + ((x + 1.0) / 2.0) as f32 * rect.width(),
                rect.bottom() - ((y + 1.0) / 2.0) as f32 * rect.height(),
            )
        };
        p.line_segment([pt(-1.0, -1.0), pt(1.0, 1.0)], Stroke::new(1.0, DARK.faint));
        let line: Vec<Pos2> = (0..=200)
            .map(|i| {
                let x = -1.0 + 2.0 * f64::from(i) / 200.0;
                pt(x, cal.map(x))
            })
            .collect();
        p.add(Shape::line(line, Stroke::new(1.8, BAND)));
        if let Some(v) = raw {
            p.circle_filled(pt(v, v), 3.5, DARK.faint);
            dot_at(p, pt(v, cal.map(v)), 10.0);
        }
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(w.get("device_setup.graph_now", &[]))
                    .sized(TextSize::Small)
                    .color(DARK.faint),
            );
            ui.label(
                RichText::new(w.get("device_setup.graph_fixed", &[]))
                    .sized(TextSize::Small)
                    .color(BAND),
            );
        });
    });
}

fn track(ui: &egui::Ui, rect: Rect) {
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(4),
        Color32::from_rgb(0x23, 0x23, 0x21),
    );
    ui.painter().rect_stroke(
        rect,
        CornerRadius::same(4),
        Stroke::new(0.5, DARK.line),
        StrokeKind::Inside,
    );
}

fn span(rect: Rect, lo: f64, hi: f64) -> Rect {
    let at = |v: f64| rect.left() + ((v + 1.0) / 2.0).clamp(0.0, 1.0) as f32 * rect.width();
    Rect::from_x_y_ranges(at(lo)..=at(hi), rect.y_range())
}

fn dot(ui: &egui::Ui, rect: Rect, v: f64) {
    let x = rect.left() + ((v + 1.0) / 2.0).clamp(0.0, 1.0) as f32 * rect.width();
    dot_at(ui.painter(), Pos2::new(x, rect.center().y), rect.height());
}

fn dot_at(p: &egui::Painter, at: Pos2, height: f32) {
    let r = Rect::from_center_size(at, Vec2::new(3.0, height + 6.0));
    p.rect_filled(r, CornerRadius::same(2), DARK.text);
}

/// Diagonal stripes in a rect (`dir` 1: rising, -1: falling).
fn hatch(p: &egui::Painter, rect: Rect, color: Color32, dir: f32) {
    if rect.width() < 1.0 {
        return;
    }
    let p = p.with_clip_rect(rect);
    let h = rect.height();
    let mut x = rect.left() - h;
    while x < rect.right() + h {
        let (a, b) = if dir > 0.0 {
            (Pos2::new(x, rect.bottom()), Pos2::new(x + h, rect.top()))
        } else {
            (Pos2::new(x, rect.top()), Pos2::new(x + h, rect.bottom()))
        };
        p.line_segment([a, b], Stroke::new(1.5, color.gamma_multiply(0.85)));
        x += 6.0;
    }
}

/// Short vertical ticks: noise.
fn comb(p: &egui::Painter, rect: Rect, color: Color32) {
    let p = p.with_clip_rect(rect.expand(1.0));
    let mut x = rect.left();
    while x <= rect.right() {
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(1.0, color),
        );
        x += 3.0;
    }
}

/// Close; per page: Back / Next, Skip the axes, Stop, Capture again, Apply all suggestions, Apply.
fn footer(
    ui: &mut egui::Ui,
    w: &Words,
    su: &mut SetupUi,
    off: bool,
    now: f64,
    out: &mut Vec<Command>,
) {
    let Some(page) = su.flow.as_ref().map(|f| f.page) else {
        return;
    };
    ui.horizontal(|ui| {
        if ui.button(w.get("device_setup.close", &[])).clicked() {
            su.close(false, out);
            return;
        }
        match page {
            // In a walk, on to the next device (Close ends the walk).
            Page::Slide(_) if su.turn.is_some() => {
                if ui.button(w.get("device_setup.skip", &[])).clicked() {
                    su.close(true, out);
                    return;
                }
            }
            Page::Slide(_) => {}
            Page::Capture(_) => {
                if ui.button(w.get("device_setup.stop", &[])).clicked()
                    && let Some(f) = &mut su.flow
                {
                    f.stop();
                }
            }
            Page::Results => {
                if ui
                    .button(w.get("device_setup.capture_again", &[]))
                    .clicked()
                    && let Some(f) = &mut su.flow
                {
                    // The axes ticked, or every one.
                    let ticked: Vec<Axis> = std::mem::take(&mut su.ticked).into_iter().collect();
                    f.again(&ticked, now);
                    // Nothing ticked takes every axis: every zoom window goes.
                    if ticked.is_empty() {
                        su.zoom.clear();
                    }
                    for a in &ticked {
                        su.zoom.remove(a);
                    }
                    su.open_axis = None;
                    su.opened_first = false;
                    su.reach.clear();
                    su.landings.clear();
                    su.still.clear();
                }
                if ui.button(w.get("device_setup.apply_all", &[])).clicked()
                    && let Some(r) = su.flow.as_mut().and_then(|f| f.results.as_mut())
                {
                    r.apply_all();
                }
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let Some(f) = su.flow.as_mut() else {
                return;
            };
            match page {
                Page::Slide(i) => {
                    let key = if i + 1 < SLIDES {
                        "device_setup.next"
                    } else {
                        "device_setup.start"
                    };
                    if theme::suggested(ui, w.get(key, &[])).clicked() {
                        f.next(now);
                    }
                    if i > 0 && ui.button(w.get("device_setup.back", &[])).clicked() {
                        f.back();
                    }
                }
                Page::Capture(Move::Rest) => {}
                Page::Capture(m) => {
                    let key = if m == Move::Slow {
                        "device_setup.see_results"
                    } else {
                        "device_setup.next"
                    };
                    let can = f.can_next(now);
                    // Hands off counts down on the button itself, which waits for it (a countdown up in the corner isn't
                    // clear).
                    let text = match f.left(now) {
                        Some(left) => w.get(
                            "device_setup.next_in",
                            &[("s", &(left.ceil() as u32).to_string())],
                        ),
                        None => w.get(key, &[]),
                    };
                    let button = if f.move_done(now) && can {
                        theme::suggested(ui, text)
                    } else {
                        ui.add_enabled(can, egui::Button::new(text))
                    };
                    if button.clicked() {
                        f.next_or_ask(now);
                    }
                }
                Page::Results => {
                    let left = f.results.as_ref().map_or(0, |r| r.left());
                    let text = match left {
                        0 => w.get("device_setup.apply", &[]),
                        n => w.count("device_setup.apply_left", n, &[]),
                    };
                    if ui.add_enabled(off, egui::Button::new(text)).clicked()
                        && let Some(r) = &f.results
                    {
                        out.push(Command::SetCalibration {
                            device: f.device,
                            calibration: r.calibration(&su.before),
                            no_noise: (r.axes.iter())
                                .filter(|a| a.touched_at_rest)
                                .map(|a| a.axis)
                                .collect(),
                        });
                        su.applied = Some(f.device);
                        su.close(true, out);
                    }
                }
            }
        });
    });
}
