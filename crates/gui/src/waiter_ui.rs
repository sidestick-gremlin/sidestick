//! The launch's waiter, drawn (DESIGN.md "GUI", "Loading at launch"; sketch `docs/gui/spool-up-doctor.html`): the
//! turbine gauge beside the status rows, a line under them. Its timing is `loading.rs`'s.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use eframe::egui::{self, Color32, CornerRadius, Frame, Pos2, Stroke, Vec2};
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;
use sidestick_doctor::report::Status;
use sidestick_doctor::{Group, Report};

use crate::doctor_words as dw;
use crate::i18n::Words;
use crate::loading::{Gauge, Phase, Row, Shown, Waiter};
use crate::look::{RowSign, TextSize};
use crate::model::{HomeView, LaunchView};
use crate::theme::{self, DARK, OUTLINE, RADIUS};

/// The waiter is over for this launch: a window back from the tray (or reopened after a crash) goes straight home.
static OVER: AtomicBool = AtomicBool::new(false);

/// The rows' name column.
const NAME_WIDTH: f32 = 104.0;
/// The rows' width.
const ROWS_WIDTH: f32 = 420.0;
/// The gauge's box.
const GAUGE: f32 = 180.0;
/// How long it fades out over home once it ended.
const FADE: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
pub(crate) struct WaiterUi {
    waiter: Waiter,
    gauge: Gauge,
    /// The last frame's time (the gauge's easing).
    last: Option<f64>,
    /// The line under the gauge as last drawn: what's slow, all in.
    slow: Option<Row>,
    hold: bool,
    /// When it ended (the window's clock): it fades out over home from there.
    fade_from: Option<f64>,
}

/// What the waiter hands home as it ends.
pub(crate) struct Ended {
    /// The launch's whole report, when it's in (the doctor opens on its first red group).
    pub report: Option<Report>,
}

impl WaiterUi {
    /// Over for this launch (or never shown).
    pub fn over(&self) -> bool {
        OVER.load(Ordering::Relaxed)
    }

    /// The first run: the opening words just closed, the waiter replays the launch.
    pub fn replay(&mut self, now: Duration) {
        self.waiter.replay(now);
    }

    /// Draws this frame. `now`: since the window opened. `Some` once it's over: home from this frame on.
    pub fn show(
        &mut self,
        ui: &mut egui::Ui,
        w: &Words,
        launch: &LaunchView,
        home: &HomeView,
        home_ready: bool,
        now: Duration,
    ) -> Option<Ended> {
        // No waiter (the tray start, `--on`): the plain wheel until home is built, as before the waiter.
        if !launch.shown {
            if home_ready {
                OVER.store(true, Ordering::Relaxed);
                return Some(Ended { report: None });
            }
            plain_wheel(ui, w, now >= crate::loading::SLOW_AFTER);
            return None;
        }
        // A press, never a key held down repeating.
        let clicked = ui.input(|i| {
            i.pointer.any_click()
                || (i.events.iter()).any(|e| {
                    matches!(
                        e,
                        egui::Event::Key {
                            pressed: true,
                            repeat: false,
                            ..
                        }
                    )
                })
        });
        let p = &launch.progress;
        let phase = self.waiter.phase(now, p, home_ready, clicked);
        let Phase::Waiter { slow, hold } = phase else {
            OVER.store(true, Ordering::Relaxed);
            self.fade_from = Some(ui.input(|i| i.time));
            let report = (launch.landing.as_ref())
                .filter(|l| l.landed.len() == Group::ALL.len())
                .map(|l| l.report.clone());
            return Some(Ended { report });
        };
        if hold {
            // The launch's time as before the waiter: "the GUI filled" comes after the hold now.
            crate::launch::once("the waiter: every row in");
        }
        self.step(ui.input(|i| i.time), p);
        (self.slow, self.hold) = (slow, hold);
        egui::CentralPanel::default()
            .frame(Frame::new().fill(DARK.bg))
            .show(ui, |ui| self.paint(ui, w, launch, home));
        ui.ctx().request_repaint();
        None
    }

    /// Home's opacity while the waiter fades out: home fades in under it, over the same [`FADE`] (else it pops in at the
    /// fade's end); 1 otherwise.
    pub fn home_opacity(&self, ctx: &egui::Context) -> f32 {
        match self.fade_from {
            Some(from) => {
                let t = ctx.input(|i| i.time);
                (((t - from) / FADE.as_secs_f64()) as f32).clamp(0.0, 1.0)
            }
            None => 1.0,
        }
    }

    /// The gauge eased to `t` (the window's clock, in seconds).
    fn step(&mut self, t: f64, p: &crate::loading::Progress) {
        let dt = self.last.map_or(0.0, |l| (t - l) as f32);
        self.last = Some(t);
        self.gauge.step(self.waiter.target(p), dt);
    }

    /// The waiter just ended: it fades out over home ([`FADE`]) instead of going at once.
    /// Call every frame after it ended; nothing once faded.
    pub fn fade(&mut self, ctx: &egui::Context, w: &Words, launch: &LaunchView, home: &HomeView) {
        let Some(from) = self.fade_from else {
            return;
        };
        let t = ctx.input(|i| i.time);
        let alpha = 1.0 - ((t - from) / FADE.as_secs_f64()) as f32;
        if alpha <= 0.0 || !launch.shown {
            self.fade_from = None;
            return;
        }
        self.step(t, &launch.progress);
        let rect = ctx.content_rect();
        egui::Area::new(egui::Id::unique("waiter-fade"))
            .order(egui::Order::Foreground)
            .fixed_pos(rect.min)
            .interactable(false)
            .show(ctx, |ui| {
                ui.multiply_opacity(alpha);
                ui.painter().rect_filled(rect, 0.0, DARK.bg);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    self.paint(ui, w, launch, home)
                });
            });
        ctx.request_repaint();
    }

    /// The gauge, the rows and the line under them, in `ui`'s room.
    fn paint(&self, ui: &mut egui::Ui, w: &Words, launch: &LaunchView, home: &HomeView) {
        let (slow, hold) = (self.slow, self.hold);
        let rows = self.waiter.rows(&launch.progress);
        let red = hold && red_found(launch, home);
        let room = ui.max_rect();
        let height: f32 = 7.0 * 32.0 + 30.0;
        let block = egui::Rect::from_center_size(
            room.center() - Vec2::new(0.0, 20.0),
            Vec2::new(GAUGE + 30.0 + ROWS_WIDTH, height.max(GAUGE)),
        );
        let gauge = egui::Rect::from_center_size(
            Pos2::new(block.left() + GAUGE / 2.0, block.center().y),
            Vec2::splat(GAUGE),
        );
        let label = match () {
            _ if hold && red => w.get("waiter.needs_fix", &[]),
            _ if hold => w.get("waiter.ready", &[]),
            _ => w.get("waiter.spooling", &[]),
        };
        paint_gauge(ui.painter(), gauge, &self.gauge, &label);
        let list = egui::Rect::from_min_size(
            Pos2::new(block.right() - ROWS_WIDTH, block.top()),
            Vec2::new(ROWS_WIDTH, height),
        );
        let used = ui
            .scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
                ui.set_width(ROWS_WIDTH);
                ui.spacing_mut().item_spacing.y = 5.0;
                for (row, shown) in rows {
                    status_row(ui, w, launch, home, row, shown);
                    if row == Row::Devices && !launch.devices.is_empty() {
                        chips(ui, launch, shown);
                    }
                }
            })
            .response
            .rect;
        // Under it all: what's slow, or "Click to go on".
        let mut lines = Vec::new();
        if let Some(row) = slow {
            lines.push(w.get(slow_key(row), &[]));
        }
        if hold {
            lines.push(w.get("waiter.click", &[]));
        }
        let at = Pos2::new(room.center().x, used.bottom().max(gauge.bottom()) + 28.0);
        for (k, line) in lines.iter().enumerate() {
            ui.painter().text(
                at + Vec2::new(0.0, 20.0 * k as f32),
                egui::Align2::CENTER_TOP,
                line,
                theme::font(TextSize::Body),
                DARK.muted,
            );
        }
    }
}

/// No waiter (the tray start, `--on`): a wheel turning on the background, what it waits for under it.
fn plain_wheel(ui: &mut egui::Ui, w: &Words, slow: bool) {
    egui::CentralPanel::default()
        .frame(Frame::new().fill(DARK.bg))
        .show(ui, |ui| {
            let c = ui.max_rect().center();
            let t = ui.input(|i| i.time) as f32;
            arc(
                ui.painter(),
                c,
                20.0,
                0.0,
                std::f32::consts::TAU,
                3.0,
                DARK.line,
            );
            arc(ui.painter(), c, 20.0, t * 5.0, 1.6, 3.0, theme::HINT);
            let key = match slow {
                true => "waiter.slow.devices",
                false => "waiter.looking",
            };
            ui.painter().text(
                c + Vec2::new(0.0, 40.0),
                egui::Align2::CENTER_TOP,
                w.get(key, &[]),
                theme::font(TextSize::Body),
                DARK.muted,
            );
        });
    ui.ctx().request_repaint();
}

/// Something red landed: the setup (the launch's report) or the profile.
fn red_found(launch: &LaunchView, home: &HomeView) -> bool {
    let setup = (launch.landing.as_ref())
        .is_some_and(|l| (l.landed.iter()).any(|g| l.report.line(*g).status == Status::Red));
    setup || profile_level(home) == Some(Level::Red)
}

/// The profile's worst finding (green when none); `None` with no profile.
fn profile_level(home: &HomeView) -> Option<Level> {
    home.selected?;
    let levels = (home.profile_check.iter())
        .filter(|r| crate::issues::is_profile(r))
        .map(sidestick_core::go::Reason::level);
    Some(Level::worst(levels))
}

fn slow_key(row: Row) -> &'static str {
    match row {
        Row::Devices => "waiter.slow.devices",
        Row::Vjoy => "waiter.slow.vjoy",
        Row::HidHide => "waiter.slow.hidhide",
        Row::Profile => "waiter.slow.profile",
        Row::Leds => "waiter.slow.leds",
        Row::Administrator => "waiter.slow.administrator",
        Row::LastSession => "waiter.slow.last_session",
    }
}

/// One row: its sign, its name, its result on the right (no badge: nothing to click here).
fn status_row(
    ui: &mut egui::Ui,
    w: &Words,
    launch: &LaunchView,
    home: &HomeView,
    row: Row,
    shown: Shown,
) {
    let name = match row.group() {
        Some(g) => dw::group_name(w, g),
        None => w.get("waiter.profile", &[]),
    };
    let label = |id: DeviceId| match launch.devices.iter().find(|d| d.0 == id) {
        Some((_, name, _)) if !name.is_empty() => name.clone(),
        _ => crate::home::device_label(w, home, id),
    };
    let (sign, text) = match shown {
        Shown::Waiting => (RowSign::Waiting, String::new()),
        Shown::Running => (RowSign::Running, String::new()),
        Shown::Landed => match row.group() {
            Some(group) => match &launch.landing {
                Some(l) => {
                    let line = l.report.line(group);
                    (
                        dw::row_sign(&l.report, &line),
                        dw::line_state(w, &l.report, &line, &label),
                    )
                }
                None => (RowSign::Running, String::new()),
            },
            None => profile_row(w, home),
        },
    };
    theme::StatusRow {
        sign,
        name: &name,
        name_width: NAME_WIDTH,
        text: &text,
        badge: None,
        badge_width: 0.0,
        chevron: None,
        clickable: false,
    }
    .show(ui, |_| {});
}

/// The profile's row: its name when all is well, how many problems otherwise, "none yet" with no profile.
fn profile_row(w: &Words, home: &HomeView) -> (RowSign, String) {
    let Some(level) = profile_level(home) else {
        return (RowSign::Level(Level::Gray), w.get("waiter.no_profile", &[]));
    };
    let problems = (home.profile_check.iter())
        .filter(|r| crate::issues::is_profile(r))
        .count();
    match problems {
        0 => {
            let name = (home.selected)
                .and_then(|i| home.profiles.get(i))
                .map_or_else(String::new, |p| p.name.clone());
            (RowSign::Level(Level::Green), name)
        }
        n => (
            RowSign::Level(level),
            w.count("waiter.profile_problems", n, &[]),
        ),
    }
}

/// The devices the start's look is after, each lit once found (all at once: DirectInput lists them in one go).
fn chips(ui: &mut egui::Ui, launch: &LaunchView, shown: Shown) {
    const INDENT: f32 = 30.0;
    const GAP: f32 = 6.0;
    // Room inside each chip.
    const PAD: Vec2 = Vec2::new(10.0, 4.0);
    let font = theme::font(TextSize::Small);
    let left = ui.max_rect().left() + INDENT;
    let right = ui.max_rect().right();
    let top = ui.cursor().top() + 2.0;
    // Each chip measured, placed on the row it fits in whole (a name never wraps inside its chip).
    let mut placed = Vec::new();
    let mut at = Pos2::new(left, top);
    let mut height: f32 = 0.0;
    for (_, name, found) in &launch.devices {
        let lit = *found && launch.progress.listed && shown != Shown::Waiting;
        let color = if lit { DARK.text } else { DARK.faint };
        let galley = ui
            .painter()
            .layout_no_wrap(name.clone(), font.clone(), color);
        let size = galley.size() + PAD * 2.0;
        if at.x + size.x > right && at.x > left {
            at = Pos2::new(left, at.y + size.y + GAP);
        }
        placed.push((egui::Rect::from_min_size(at, size), galley, lit));
        height = height.max(at.y + size.y - top);
        at.x += size.x + GAP;
    }
    let (_, _) =
        ui.allocate_exact_size(Vec2::new(right - left, height + 2.0), egui::Sense::hover());
    let p = ui.painter();
    for (rect, galley, lit) in placed {
        let (edge, fill) = match lit {
            true => (theme::GAUGE, DARK.card),
            false => (DARK.line, Color32::TRANSPARENT),
        };
        p.rect(
            rect,
            CornerRadius::same(RADIUS),
            fill,
            Stroke::new(OUTLINE, edge),
            egui::StrokeKind::Inside,
        );
        p.galley(rect.min + PAD, galley, DARK.text);
    }
}

/// The turbine gauge: the track, the arc of the rows landed, the fan winding up with it, the share and its word.
fn paint_gauge(p: &egui::Painter, rect: egui::Rect, g: &Gauge, label: &str) {
    use std::f32::consts::{PI, TAU};
    let s = rect.width() / 190.0;
    let c = rect.center();
    let r = 75.0 * s;
    let width = 12.0 * s;
    // From the lower left, over the top, to the lower right (the sketch's arc: 265 degrees).
    let start = 137.5_f32.to_radians();
    let sweep = 265.0_f32.to_radians();
    arc(p, c, r, start, sweep, width, DARK.card);
    let shown = g.shown.clamp(0.0, 1.0);
    arc(
        p,
        c,
        r,
        start,
        sweep * shown.max(0.004),
        width,
        theme::GAUGE,
    );
    // The fan: three blades, the hub.
    for k in 0..3 {
        let a = g.spin * TAU - PI / 2.0 + k as f32 * TAU / 3.0;
        let tip = c + Vec2::new(a.cos(), a.sin()) * 33.0 * s;
        p.line_segment([c, tip], Stroke::new(5.0 * s, DARK.line));
        p.circle_filled(tip, 2.5 * s, DARK.line);
    }
    p.circle_filled(c, 7.0 * s, DARK.faint);
    p.text(
        c + Vec2::new(0.0, 55.0 * s),
        egui::Align2::CENTER_CENTER,
        format!("{}%", (shown * 100.0).round() as u32),
        theme::font(TextSize::Title),
        DARK.text,
    );
    p.text(
        c + Vec2::new(0.0, 75.0 * s),
        egui::Align2::CENTER_CENTER,
        label,
        theme::font(TextSize::Small),
        DARK.faint,
    );
}

/// An arc with round ends.
fn arc(p: &egui::Painter, c: Pos2, r: f32, start: f32, sweep: f32, width: f32, color: Color32) {
    let n = ((96.0 * sweep / std::f32::consts::TAU).ceil() as usize).max(2);
    let points: Vec<Pos2> = (0..=n)
        .map(|k| {
            let t = start + sweep * k as f32 / n as f32;
            c + Vec2::new(t.cos(), t.sin()) * r
        })
        .collect();
    for end in [points[0], points[n]] {
        p.circle_filled(end, width / 2.0, color);
    }
    p.add(egui::Shape::line(points, Stroke::new(width, color)));
}
