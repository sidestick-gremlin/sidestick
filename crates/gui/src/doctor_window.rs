//! The doctor's window (DESIGN.md "The doctor (Valentino)", point 5; sketch `docs/gui/doctor.html`): opened from its
//! status bar's setup words (or go / no-go's setup line), centered, always the same size, over the darkened GUI;
//! never while On. One line per group in the fixed order; its button opens the group's cards under it (no second
//! layer); a fixed footer under them. First run (point 9, step 3): it opens by itself, mandatory
//! until nothing is red ("Close for now" the way out), then "Continue" ends it: "+ New" next (`first_run.rs`). Its words
//! are `doctor_words.rs`.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke};
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;
use sidestick_doctor::report::Button;
use sidestick_doctor::{Group, Helper, LastSession, Problem};

use crate::doctor_words as dw;
use crate::first_run::{self, Bottom};
use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{Command, DoctorView, HomeView, PreMapCommand};
use crate::theme::SizedText;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};
use crate::what_happened::Block;

/// First run opened the window by itself already this launch (a window back from the tray doesn't open it again).
static OPENED_BY_ITSELF: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Default)]
pub(crate) struct DoctorUi {
    pub open: bool,
    /// The line whose cards are open under it.
    open_line: Option<Group>,
    /// First run sent the user to our vJoy control: the doctor comes back once it closes.
    back_after: BackAfter,
    /// "Make it optional…": the device whose "Optional" tick home points out (taken by the window).
    pub menu_for: Option<DeviceId>,
    /// A stop by itself in this session and the "What happened" block (DESIGN.md "The doctor" point 9, step 5).
    pub live: crate::what_happened::Live,
    /// When the devices' veil first showed (the window's clock): it lifts after `VEIL_AT_MOST` whatever the report says.
    veil_since: Option<f64>,
    /// "Axes to calibrate · Calibrate" or "LEDs to set up · Set up": these devices' setup, one after the other (taken by
    /// the window); during first run the doctor comes back once the walk is over, to Continue (DESIGN.md "The doctor"
    /// point 9, step 4, the onboarding).
    pub setups: Option<(crate::setup_flow::Part, Vec<DeviceId>)>,
    /// The doctor opens again once the setups asked are over (first run).
    pub back_after_setups: bool,
    /// "Help us add it…": the share's dialog on this model (taken by the window).
    pub share_led: Option<(u16, u16)>,
    /// "Send a report…" (the foot's, or the crash's card: `true`): the report's dialog, over the doctor (taken by the
    /// window).
    pub send_report: Option<bool>,
    /// The checkup's dialog, over the doctor (its row's "Run").
    pub checkup: crate::checkup_dialog::CheckupUi,
    /// "Tell them apart…" on the twins card: the window on these twins, over home (taken by the window).
    pub tell_apart: Option<DeviceId>,
    /// First run: the levels' legend shown as a splash before the doctor, closed by "OK, I get it"; once a launch.
    pub legend_seen: bool,
    /// First run's "Continue" clicked this launch: home's hard stops, "+ New" then its pre-map; first run ends once the
    /// profile is pre-mapped (DESIGN.md "The doctor", first run, "How it ends").
    pub continued: bool,
    /// "Continue" just clicked: home (taken by the window).
    pub go_home: bool,
    /// First run's "Close for now": the app quits (taken by the window).
    pub quit_app: bool,
}

/// The last session's finding, if it has one.
fn last_session(view: &DoctorView) -> Option<LastSession> {
    (view.report.cards(Group::LastSession).iter()).find_map(|c| match &c.finding.problem {
        Problem::LastSession(s) => Some(*s),
        _ => None,
    })
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum BackAfter {
    #[default]
    No,
    /// Asked, the pre-map not open yet.
    Asked,
    /// The pre-map is open.
    Open,
}

impl DoctorUi {
    /// Opens it, unless On (the light check still colors the icon). A light check runs as it opens (point 3).
    pub fn open(&mut self, on: bool, out: &mut Vec<Command>) {
        if on {
            return;
        }
        self.open = true;
        self.open_line = None;
        out.push(Command::DoctorLook);
    }

    /// Opens it on this group, its cards open (the launch's red: DESIGN.md "GUI", "Loading at launch").
    pub fn open_on(&mut self, group: Group, out: &mut Vec<Command>) {
        self.open(false, out);
        self.open_line = Some(group);
    }

    fn close(&mut self) {
        self.open = false;
        self.open_line = None;
        self.checkup.open = false;
    }

    /// The "What happened" block opens the window by itself (`what_happened.rs`: once Off, once per stop).
    fn follow_block(&mut self, view: &DoctorView, on: bool, out: &mut Vec<Command>) {
        if self.live.opens(last_session(view), on, view.first_run) {
            self.open(on, out);
        }
    }

    /// First run opens it by itself, once per launch; back from our vJoy control during first run, again.
    fn follow_first_run(&mut self, home: &HomeView, on: bool, out: &mut Vec<Command>) {
        let Some(view) = home.doctor.as_deref() else {
            return;
        };
        let opened = OPENED_BY_ITSELF.load(Ordering::Relaxed);
        if first_run::opens_by_itself(view.first_run, opened, on) {
            OPENED_BY_ITSELF.store(true, Ordering::Relaxed);
            self.open(on, out);
        }
        self.back_after = match (self.back_after, home.pre_map.is_some()) {
            (BackAfter::Asked, true) => BackAfter::Open,
            (BackAfter::Open, false) => {
                if view.first_run && !on {
                    self.open(on, out);
                }
                BackAfter::No
            }
            (b, _) => b,
        };
    }
}

/// The window's size: the same always, from the room the GUI has (point 5).
fn size(ctx: &egui::Context) -> egui::Vec2 {
    let room = ctx.content_rect().size();
    egui::vec2(
        (room.x * 0.7).clamp(520.0, 760.0),
        (room.y - 140.0).clamp(380.0, 600.0),
    )
}

/// The stethoscope, painted in `color` (no icon font: Windows' own fonts only).
pub(crate) fn stethoscope(painter: &egui::Painter, rect: egui::Rect, color: Color32) {
    let s = rect.height().min(rect.width());
    let c = rect.center();
    let stroke = Stroke::new((s * 0.1).max(1.4), color);
    let p = |x: f32, y: f32| egui::pos2(c.x + x * s, c.y + y * s);
    // The ear tubes: a U from the two earpieces.
    let mut u = vec![p(-0.3, -0.42), p(-0.3, -0.12)];
    for i in 0..=12 {
        let a = std::f32::consts::PI * (i as f32 / 12.0);
        u.push(p(-0.3 * a.cos(), -0.12 + 0.3 * a.sin()));
    }
    u.extend([p(0.3, -0.12), p(0.3, -0.42)]);
    painter.add(egui::Shape::line(u, stroke));
    // The tube down from the U's bottom to the chest piece, right.
    let tube = vec![
        p(0.0, 0.18),
        p(0.0, 0.32),
        p(0.12, 0.42),
        p(0.3, 0.38),
        p(0.34, 0.2),
    ];
    painter.add(egui::Shape::line(tube, stroke));
    painter.circle_stroke(p(0.34, 0.08), s * 0.12, stroke);
}

/// Where a line's cards start, under its name: past the status icon (they open under their line).
const CARD_INDENT: f32 = 30.0;

/// The rows' name column, so their texts line up.
const NAME_WIDTH: f32 = 120.0;

/// The window: its lines, a line's cards open under it. Closes itself when switched on.
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    doc: &mut DoctorUi,
    on: bool,
    out: &mut Vec<Command>,
) {
    doc.follow_first_run(home, on, out);
    if let Some(view) = home.doctor.as_deref() {
        doc.follow_block(view, on, out);
    }
    if on {
        doc.close();
    }
    if !doc.open {
        doc.checkup.sync(out);
        return;
    }
    let Some(view) = home.doctor.as_deref() else {
        return;
    };
    let first_run = view.first_run;
    let label = |id: DeviceId| crate::home::device_label(w, home, id);
    let report = &view.report;
    let size = size(ctx);
    let level = report.summary().level;
    let id = egui::Id::unique("doctor-window");
    let frame = Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, DARK.muted))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(20, 16));
    // A line whose cards are all gone (fixed meanwhile) closes.
    if doc.open_line.is_some_and(|g| report.cards(g).is_empty()) {
        doc.open_line = None;
    }
    // The devices on their way (just whitelisted): the whole window waits under a veil, nothing to click, Escape
    // included (a gray line would leave Continue inviting a click).
    // Never longer than its wait, as a safety net.
    let now = ctx.input(|i| i.time);
    let looking = dw::veil_up(dw::arriving_any(report), &mut doc.veil_since, now);
    if looking {
        ctx.request_repaint_after(std::time::Duration::from_millis(500));
    }
    // First run: the levels' legend first, a splash of its own; the doctor once it's closed.
    if first_run && !doc.legend_seen {
        egui::Modal::new(egui::Id::unique("doctor-legend"))
            .frame(frame)
            .backdrop_color(Color32::from_black_alpha(140))
            .show(ctx, |ui| {
                ui.set_max_width(480.0);
                crate::opening_ui::levels_legend(ui, w);
                ui.add_space(16.0);
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if theme::suggested(ui, w.get("legend.got_it", &[])).clicked() {
                        doc.legend_seen = true;
                    }
                });
            });
        return;
    }
    let shown = egui::Modal::new(id)
        .frame(frame)
        .backdrop_color(Color32::from_black_alpha(140))
        .show(ctx, |ui| {
            ui.set_min_size(size - egui::vec2(40.0, 32.0));
            ui.set_max_size(size - egui::vec2(40.0, 32.0));
            if looking {
                ui.disable();
            }
            let mut done = false;
            // The stethoscope in the status color and the summary, alone on its line: Done and first run's buttons sit
            // in the footer.
            // A stop in this session shows: the stethoscope red and its words for title, until "Got it" (it's now, as the
            // notification, red too).
            let stopped = matches!(doc.live.block(None), Some(Block::Live(_)));
            let (color, summary) = match stopped {
                true => (
                    theme::level(Level::Red),
                    w.get("notice.run_stopped.title", &[]),
                ),
                false => (theme::level(level), dw::summary(w, report)),
            };
            ui.horizontal(|ui| {
                let (rect, _) =
                    ui.allocate_exact_size(egui::vec2(26.0, 26.0), egui::Sense::hover());
                stethoscope(ui.painter(), rect, color);
                ui.add_space(6.0);
                ui.label(RichText::new(summary).sized(TextSize::Title).strong());
            });
            // First run: what this is, in a line.
            if first_run {
                ui.add_space(4.0);
                let welcome = RichText::new(w.get("doctor.first_run.welcome", &[]))
                    .sized(TextSize::Heading)
                    .color(DARK.muted);
                ui.label(welcome);
            }
            let lines = report.lines();
            // Room under the window's title.
            ui.add_space(20.0);
            let last_line = lines.iter().find(|l| l.group == Group::LastSession);
            broken_bindings(ui, w, view, doc, out);
            sessions(ui, w, view, last_line, doc, out);
            ui.add_space(8.0);
            ui.separator();
            // The lines scroll when a line's cards are open, down to the footer.
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - FOOTER_HEIGHT)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.add_space(6.0);
                    for line in &lines {
                        // These sit at the top, never a line here.
                        if matches!(line.group, Group::LastSession | Group::Bindings) {
                            continue;
                        }
                        row(ui, w, view, line, &label, doc, out);
                        ui.add_space(5.0);
                    }
                });
            let bottom = first_run::bottom(first_run, report);
            if footer(ui, w, doc, bottom, theme::level(level)) {
                done = true;
            }
            if looking {
                let card = ui.max_rect().expand2(egui::vec2(20.0, 16.0));
                let (title, line) = crate::wording::setup(
                    w,
                    &sidestick_core::setup::Problem::DevicesArriving,
                    &label,
                );
                looking_veil(ui, card, &title, &line);
            }
            done && !looking
        });
    // First run before Continue: no Escape ("Close for now" quits the app; a stray key mustn't
    // land the user on an empty home either).
    let escape = shown.is_top_modal
        && !looking
        && !(first_run && !doc.continued)
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    if shown.inner || escape {
        doc.close();
    }
    // The checkup's dialog, over the doctor (egui's modals stack: the top one takes Escape).
    crate::checkup_dialog::show(
        ctx,
        w,
        &view.checkup,
        &view.report,
        &label,
        &mut doc.checkup,
        out,
    );
}

/// The devices' wait over the whole window: a veil of the card's own color (egui can't blur), the title and its
/// line centered, a ring under them with an arc going round (like Hands off's ring, but endless: the devices come
/// when they come, ten seconds at most).
fn looking_veil(ui: &egui::Ui, card: egui::Rect, title: &str, line: &str) {
    use egui::{Align2, FontId, Pos2};
    let p = ui.ctx().layer_painter(ui.layer_id());
    p.rect_filled(
        card,
        CornerRadius::same(RADIUS),
        DARK.card.gamma_multiply(0.9),
    );
    let r = 46.0;
    let block = 34.0 + 26.0 + 30.0 + 2.0 * r;
    let top = card.center().y - block / 2.0;
    let x = card.center().x;
    p.text(
        Pos2::new(x, top),
        Align2::CENTER_TOP,
        title,
        FontId::proportional(24.0),
        DARK.text,
    );
    p.text(
        Pos2::new(x, top + 38.0),
        Align2::CENTER_TOP,
        line,
        crate::theme::font(TextSize::Heading),
        DARK.muted,
    );
    let c = Pos2::new(x, top + 34.0 + 26.0 + 30.0 + r);
    use std::f32::consts::{FRAC_PI_2, TAU};
    crate::device_setup::ring_arc(&p, c, r, 0.0, TAU, DARK.line);
    // A quarter of the ring, once round every 1.2 s.
    let start = (ui.input(|i| i.time) as f32 / 1.2).fract() * TAU;
    crate::device_setup::ring_arc(&p, c, r, start, FRAC_PI_2, theme::HINT);
    ui.ctx().request_repaint();
}

/// The footer's height, under the lines.
const FOOTER_HEIGHT: f32 = 38.0;

/// The doctor's own buttons (Done, the footer's), the dialogs' size.
const BUTTON_HEIGHT: f32 = 26.0;

/// The footer: "Done", bottom right, the report's bug just before it (like the editors' "?" before "Done"). The
/// startup choices, App signals, Back up and Restore are in the title bar's big overlay.
/// First run's "Continue" and "Close for now" in Done's place. True when one of them was clicked.
fn footer(
    ui: &mut egui::Ui,
    w: &Words,
    doc: &mut DoctorUi,
    bottom: Bottom,
    level: egui::Color32,
) -> bool {
    let mut done = false;
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        // The report, one for the whole doctor, bottom right (DESIGN.md "The missing helpers' planning pass": a
        // report is global; only the crash's card has its own): a bug, not a second "Send a report…" beside the
        // card's.
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let button = |key: &str| {
                egui::Button::new(w.get(key, &[])).min_size(egui::vec2(100.0, BUTTON_HEIGHT))
            };
            // Done, or first run's buttons in its place (on the summary's line they would make first
            // run look like a window of its own).
            match bottom {
                Bottom::Done => {
                    if ui.add(button("doctor.done")).clicked() {
                        done = true;
                    }
                }
                // First run goes on to "+ New" and its pre-map, the tips pointing the way; it ends once the profile
                // is pre-mapped (by state, the window writes the mark).
                Bottom::Continue => {
                    // Green when all is green, orange while notes are left.
                    let edge = Stroke::new(OUTLINE, level);
                    if ui
                        .add(button("doctor.first_run.continue").stroke(edge))
                        .clicked()
                    {
                        doc.continued = true;
                        doc.go_home = true;
                        done = true;
                    }
                }
                // Something red: Continue shown greyed, saying what to aim for, and the quiet way out.
                Bottom::CloseForNow => {
                    ui.add_enabled(false, button("doctor.first_run.continue"))
                        .disabled_hint(w.get("doctor.first_run.continue_red", &[]));
                    let close = egui::Button::new(
                        RichText::new(w.get("doctor.first_run.close_for_now", &[]))
                            .color(DARK.muted),
                    )
                    .min_size(egui::vec2(100.0, BUTTON_HEIGHT));
                    if ui
                        .add(close)
                        .hint(w.get("doctor.first_run.close_hint", &[]))
                        .clicked()
                    {
                        // Quits the app (home without a working setup teaches nothing); first
                        // run again at the next launch.
                        doc.quit_app = true;
                        done = true;
                    }
                }
            }
            if crate::led_share::bug_button(ui, w, BUTTON_HEIGHT).clicked() {
                doc.send_report = Some(false);
            }
        });
    });
    done
}

/// One group's status row (DESIGN.md "The doctor"; style.html "Status row", doctor-rows.html): its circle, its name,
/// what's fine or its worst finding, its button's word as a badge; a click on the row opens its cards under it, inside
/// the row (no second layer).
fn row(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DoctorView,
    line: &sidestick_doctor::report::Line,
    label: &dyn Fn(DeviceId) -> String,
    doc: &mut DoctorUi,
    out: &mut Vec<Command>,
) {
    let report = &view.report;
    let open = doc.open_line == Some(line.group);
    let name = dw::group_name(w, line.group);
    let state = dw::line_state(w, report, line, label);
    // A vJoy change runs: no Fix badge, the line spins (the row still opens on its gray card).
    let badge = (line.button.filter(|_| !dw::changing(report, line.group))).map(|b| {
        let (level, key) = dw::badge(b);
        (level, w.get(key, &[]))
    });
    // The checkup's Run opens its dialog over the doctor, not cards under the line: the dialog says its findings.
    let run = line.button == Some(Button::Run);
    let opens = line.button.is_some() && !run;
    let r = theme::StatusRow {
        sign: dw::row_sign(report, line),
        name: &name,
        name_width: NAME_WIDTH,
        badge_width: theme::badge_column(ui, &dw::badge_words(w)),
        text: &state,
        badge: badge.as_ref().map(|(l, word)| (*l, word.as_str())),
        chevron: opens.then_some(open),
        clickable: line.button.is_some(),
    }
    .show(ui, |ui| cards(ui, w, view, line.group, label, doc, out));
    if r.clicked() {
        match run {
            true => doc.checkup.open = true,
            false => doc.open_line = (!open).then_some(line.group),
        }
    }
}

/// A line's cards, worst first, under it: each the finding, what to do, its helpers and "Check again".
fn cards(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DoctorView,
    group: Group,
    label: &dyn Fn(DeviceId) -> String,
    doc: &mut DoctorUi,
    out: &mut Vec<Command>,
) {
    // The cards' width, fixed: the window keeps its size (the room right of the indent, the frame's margins off).
    let width = ui.available_width() - CARD_INDENT - 36.0;
    // The note under the cards only when one sends the user to HidHide or our vJoy control.
    let sends_away = (view.report.cards(group).iter()).any(|card| {
        dw::shown(&card.helpers, view.guide).iter().any(|h| {
            matches!(
                h,
                Helper::OpenVjoyControl | Helper::OpenHidHide | Helper::CopyPathAndOpenHidHide
            )
        })
    });
    for card in view.report.cards(group) {
        let level = card.finding.level;
        // Gray while "Turn vJoy on" runs: nothing to do but wait.
        let waits = dw::card_waits(&card.finding.problem, view.turn_vjoy_on.as_ref());
        let edge = match level.to_fix() && !waits {
            true => theme::level(level),
            false => DARK.line,
        };
        ui.horizontal(|ui| {
            ui.add_space(CARD_INDENT);
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE, edge))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.set_width(width);
                    // Compact: the title, then the text with its helpers on the same line, right; no
                    // "Check again" (the doctor checks again by itself: a device back, the focus back, the window opening).
                    ui.vertical(|ui| {
                        let (title, detail) =
                            crate::wording::setup(w, &card.finding.problem, label);
                        let detail = dw::card_detail(
                            w,
                            &card.finding.problem,
                            detail,
                            view.turn_vjoy_on.as_ref(),
                        );
                        // No sign here: its row has it. The title keeps its level's color.
                        let title =
                            RichText::new(title)
                                .sized(TextSize::Heading)
                                .color(match waits {
                                    true => DARK.muted,
                                    false => theme::level(level),
                                });
                        ui.add(egui::Label::new(title).wrap().selectable(false));
                        ui.add_space(2.0);
                        // The pretend switch (dev builds): a faked card, fixed by its helper or by hand.
                        let pretend = view.pretend.contains(&card.check);
                        let helpers =
                            dw::card_helpers(&card.helpers, view.turn_vjoy_on.as_ref(), view.guide);
                        // The text justified on its left, the buttons at the card's bottom right: the buttons measured first, the
                        // text wrapped in the room left.
                        let mut words: Vec<String> = helpers
                            .iter()
                            .map(|h| dw::helper_button(w, h, view.turn_vjoy_on.as_ref()).0)
                            .collect();
                        if pretend {
                            words.push(w.get("doctor.pretend_fixed", &[]));
                        }
                        // "Turn vJoy on" wears Windows' UAC shield, as the pre-map's admin buttons: room for it.
                        let shields = helpers.iter().filter(|h| **h == Helper::TurnVjoyOn).count();
                        let buttons = buttons_width(ui, &words)
                            + shields as f32 * (16.0 + ui.spacing().icon_spacing);
                        let gap = match words.is_empty() {
                            true => 0.0,
                            false => ui.spacing().item_spacing.x * 2.0,
                        };
                        let text_width = (ui.available_width() - buttons - gap).max(120.0);
                        let job = egui::text::LayoutJob::simple(
                            detail,
                            egui::TextStyle::Body.resolve(ui.style()),
                            DARK.text,
                            text_width,
                        );
                        let galley = ui.fonts_mut(|f| f.layout_job(job));
                        let button_height = ui.spacing().interact_size.y;
                        let height = galley.size().y.max(button_height);
                        let (row, _) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), height),
                            egui::Sense::hover(),
                        );
                        ui.painter().galley(row.left_top(), galley, DARK.text);
                        let at = egui::Rect::from_min_max(
                            egui::pos2(row.left(), row.bottom() - button_height),
                            row.right_bottom(),
                        );
                        ui.scope_builder(
                            egui::UiBuilder::new()
                                .max_rect(at)
                                .layout(Layout::right_to_left(Align::Center)),
                            |ui| {
                                if pretend {
                                    let fixed = egui::Button::new(
                                        RichText::new(w.get("doctor.pretend_fixed", &[]))
                                            .color(DARK.muted),
                                    );
                                    if ui.add(fixed).clicked() {
                                        out.push(Command::PretendFixed(card.check));
                                    }
                                }
                                for helper in helpers.iter().rev() {
                                    let (word, clickable) =
                                        dw::helper_button(w, helper, view.turn_vjoy_on.as_ref());
                                    let button = match helper {
                                        // It asks for admin rights: the UAC shield, as the pre-map's.
                                        Helper::TurnVjoyOn => crate::pre_map_dialog::shield_button(
                                            ui, clickable, word,
                                        ),
                                        _ => ui.add_enabled(clickable, egui::Button::new(word)),
                                    };
                                    if button.clicked() {
                                        match (pretend, helper) {
                                            // Inside the app, nothing to come back from: fixed at once. Our vJoy
                                            // control opens as usual: its changes are faked (R6).
                                            (
                                                true,
                                                Helper::GotIt(_)
                                                | Helper::GotItWait(_)
                                                | Helper::LastSessionSeen,
                                            ) => out.push(Command::PretendFixed(card.check)),
                                            // HidHide's own window: fixed once ours gets the focus back.
                                            (
                                                true,
                                                Helper::OpenHidHide
                                                | Helper::CopyPathAndOpenHidHide,
                                            ) => {
                                                help(view, helper, doc, out);
                                                out.push(Command::PretendHelper(card.check));
                                            }
                                            _ => help(view, helper, doc, out),
                                        }
                                    }
                                }
                            },
                        );
                    });
                });
        });
        ui.add_space(6.0);
    }
    if sends_away {
        ui.horizontal(|ui| {
            ui.add_space(CARD_INDENT);
            let note = RichText::new(w.get("doctor.checks_by_itself", &[])).color(DARK.muted);
            ui.label(note);
        });
    }
}

/// The sessions at the top of the window, never a line in the list: a stop in this session first ("This session", the
/// "What happened" block), then "Last session" always, its sign (a green check when it ended normally), and a card only
/// when there's something to say: orange while its block shows (DESIGN.md "The doctor" point 9, step 5), a gray note
/// once seen or for a session that ended badly.
fn sessions(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DoctorView,
    line: Option<&sidestick_doctor::report::Line>,
    doc: &mut DoctorUi,
    out: &mut Vec<Command>,
) {
    // Red: it's now, nothing is remapped until switched on again (the notification is red
    // too); the last session's are past, orange.
    if let Some(block @ Block::Live(_)) = doc.live.block(None) {
        heading(
            ui,
            crate::look::RowSign::Level(Level::Red),
            &w.get("doctor.this_session", &[]),
        );
        card(ui, w, view, block, theme::level(Level::Red), doc, out);
        ui.add_space(10.0);
    }
    let sign = match line {
        Some(line) => dw::row_sign(&view.report, line),
        None => crate::look::RowSign::Waiting,
    };
    let last = last_session(view);
    // A note's sign is its gray, not the list's green (it's the only thing on this title).
    let sign = match last {
        Some(s) if !s.has_block() => crate::look::RowSign::Level(Level::Gray),
        _ => sign,
    };
    heading(ui, sign, &dw::group_name(w, Group::LastSession));
    if let Some(s) = last {
        let edge = match s.has_block() {
            true => theme::level(Level::Orange),
            false => DARK.muted,
        };
        card(ui, w, view, Block::Last(s), edge, doc, out);
    }
}

/// `bindings.toml` doesn't load: a red card above the sessions, as a session's (nothing shown while it does).
fn broken_bindings(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DoctorView,
    doc: &mut DoctorUi,
    out: &mut Vec<Command>,
) {
    for found in view.report.cards(Group::Bindings) {
        let level = found.finding.level;
        heading(
            ui,
            crate::look::RowSign::Level(level),
            &dw::group_name(w, Group::Bindings),
        );
        let (title, detail) = crate::wording::setup(w, &found.finding.problem, &|_| String::new());
        let helpers = dw::shown(&found.helpers, view.guide);
        if let Some(i) = framed(ui, w, (&title, &detail), theme::level(level), &helpers) {
            help(view, &helpers[i], doc, out);
        }
        ui.add_space(10.0);
    }
}

/// A session's title: its sign and its name, as a line's but no line (nothing to open).
fn heading(ui: &mut egui::Ui, sign: crate::look::RowSign, name: &str) {
    ui.horizontal(|ui| {
        let d = crate::look::sign_px(TextSize::Heading.px());
        let (rect, _) = ui.allocate_exact_size(egui::vec2(d, d), egui::Sense::hover());
        theme::paint_row_sign(ui, rect.center(), d, sign);
        ui.label(RichText::new(name).sized(TextSize::Heading).strong());
    });
    ui.add_space(4.0);
}

/// A session's card: what happened and what to try, in one short sentence each, then its buttons ("Show in folder", "Send
/// a report…", "Got it": the crash files counted as seen, the card a gray note until the next session).
fn card(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DoctorView,
    block: Block,
    edge: Color32,
    doc: &mut DoctorUi,
    out: &mut Vec<Command>,
) {
    let (title, detail, helpers) = match block {
        Block::Live(cause) => (
            // Its words are the window's title already.
            String::new(),
            crate::wording::stop_cause(w, cause),
            vec![Helper::SendReport, Helper::LastSessionSeen],
        ),
        Block::Last(s) => {
            let (title, detail) = crate::wording::last_session(w, &s);
            let helpers = sidestick_doctor::problem::helpers(
                &Problem::LastSession(s),
                sidestick_doctor::Check::LastSession,
            );
            (title, detail, dw::shown(&helpers, view.guide))
        }
    };
    let Some(clicked) = framed(ui, w, (&title, &detail), edge, &helpers) else {
        return;
    };
    let pretend = view.pretend.contains(&sidestick_doctor::Check::LastSession);
    match (block, &helpers[clicked]) {
        // A stop now: its crash files (a helper crashed twice) counted as seen too, never shown again
        // at the next start ("never a second block for them").
        (Block::Live(_), Helper::LastSessionSeen) => {
            doc.live.got_it();
            out.push(Command::LastSessionSeen { live: true });
        }
        // The pretend switch (dev builds): its faked last session goes.
        (Block::Last(_), Helper::LastSessionSeen) if pretend => {
            out.push(Command::PretendFixed(sidestick_doctor::Check::LastSession))
        }
        // A stop's report isn't a crash's (its subject: the doctor's summary, not a crash's error).
        (Block::Live(_), Helper::SendReport) => doc.send_report = Some(false),
        (_, helper) => help(view, helper, doc, out),
    }
}

/// A card at the top of the window: its title (none: the window's title says it), its sentence, its buttons at the bottom right.
/// The one clicked, by its place in `helpers`.
fn framed(
    ui: &mut egui::Ui,
    w: &Words,
    (title, detail): (&str, &str),
    edge: Color32,
    helpers: &[Helper],
) -> Option<usize> {
    let mut clicked = None;
    Frame::new()
        .stroke(Stroke::new(OUTLINE, edge))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.add(egui::Label::new(RichText::new(title).strong()).wrap());
            }
            ui.add(egui::Label::new(RichText::new(detail).color(DARK.text)).wrap());
            if helpers.is_empty() {
                return;
            }
            ui.add_space(6.0);
            // One row's height: a right-to-left layout would take all the height left.
            let row = egui::vec2(ui.available_width(), ui.spacing().interact_size.y);
            ui.allocate_ui_with_layout(row, Layout::right_to_left(Align::Center), |ui| {
                for (i, helper) in helpers.iter().enumerate().rev() {
                    if ui.button(dw::helper_word(w, helper)).clicked() {
                        clicked = Some(i);
                    }
                }
            });
        });
    clicked
}

/// The width of a row of plain buttons with these words, their spacing included.
fn buttons_width(ui: &egui::Ui, words: &[String]) -> f32 {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let pad = ui.spacing().button_padding.x * 2.0;
    let each: f32 = (words.iter())
        .map(|t| {
            ui.fonts_mut(|f| {
                f.layout_no_wrap(t.clone(), font.clone(), DARK.text)
                    .size()
                    .x
            }) + pad
        })
        .sum();
    each + ui.spacing().item_spacing.x * words.len().saturating_sub(1) as f32
}

/// A helper clicked: it changes nothing itself (the doctor guides, the user changes: point 4), but "Turn vJoy on": the
/// click and Windows' admin prompt are the user's action.
fn help(view: &DoctorView, helper: &Helper, doc: &mut DoctorUi, out: &mut Vec<Command>) {
    match helper {
        // The pre-map, its second part: our vJoy control, over the GUI instead of the doctor.
        // On first run, the doctor comes back once it closes.
        Helper::OpenVjoyControl => {
            doc.close();
            if view.first_run {
                doc.back_after = BackAfter::Asked;
            }
            out.push(Command::PreMap(PreMapCommand::Open));
        }
        // Guarded at the controller as any vJoy change (Off only, no linked game running, one change at a time).
        Helper::TurnVjoyOn => out.push(Command::TurnVjoyOn),
        Helper::OpenHidHide => out.push(Command::OpenHidHide),
        Helper::OpenGameControllers => out.push(Command::OpenGameControllers),
        Helper::CopyPathAndOpenHidHide => {
            out.push(Command::CopyText(view.exe.clone()));
            out.push(Command::OpenHidHide);
        }
        Helper::ShowCrashFile => {
            if let Some(file) = &view.crash_file {
                out.push(Command::ShowFile(file.clone()));
            }
        }
        Helper::ShowFile(file) => out.push(Command::ShowFile(file.clone())),
        Helper::LastSessionSeen => out.push(Command::LastSessionSeen { live: false }),
        Helper::GotIt(device) => out.push(Command::DoctorGotIt(*device)),
        Helper::GotItWait(wait) => out.push(Command::DoctorGotItWait(*wait)),
        // Each device's setup in turn, over home; the doctor closes for them.
        Helper::CalibrateAxes(devices) => {
            doc.close();
            doc.setups = Some((crate::setup_flow::Part::Axes, devices.clone()));
            doc.back_after_setups = view.first_run;
        }
        Helper::SetUpLeds(devices) => {
            doc.close();
            doc.setups = Some((crate::setup_flow::Part::Leds, devices.clone()));
            doc.back_after_setups = view.first_run;
        }
        // Home, the device card's "Optional" tick pointed out: the doctor closes for it.
        Helper::NotNeeded(device) => {
            doc.close();
            doc.menu_for = Some(*device);
        }
        // The twins' window, over home: the doctor closes for it.
        Helper::TellApart(device) => {
            doc.close();
            doc.tell_apart = Some(*device);
        }
        Helper::NoThanksLed(vid, pid) => out.push(Command::LedAsked(*vid, *pid)),
        Helper::ShareLed(vid, pid) => doc.share_led = Some((*vid, *pid)),
        // A crash's report when there's a crash file to send (its subject: the crash's error).
        Helper::SendReport => doc.send_report = Some(view.crash_file.is_some()),
        // The browser, at the check's section (shown only with the guide beside the exe).
        Helper::OpenGuide(check) => out.push(Command::OpenGuide(Some(*check))),
        // An add-on's, as its card's band.
        Helper::AddonStartAgain(device) => out.push(Command::AddonStartAgain(*device)),
        Helper::AddonFindFile(device) => out.push(Command::AddonFindFile(*device)),
        Helper::OpenAddonsFolder => out.push(Command::OpenAddonsFolder),
        Helper::OpenReleases => out.push(Command::OpenReleases),
        Helper::DeleteAddonFolder(name) => out.push(Command::DeleteAddonFolder(name.clone())),
        // Not shown yet: the checkup's (`doctor_words::shown`).
        _ => {}
    }
}

/// The restore's question (DESIGN.md "Files, storage and import / export"): the backup picked replaces the whole setup,
/// the setup now zipped first; then the app closes and opens again. `file`: the zip's name, while asked.
pub(crate) fn restore_question(
    ctx: &egui::Context,
    w: &Words,
    file: Option<&str>,
    out: &mut Vec<Command>,
) {
    let Some(file) = file else {
        return;
    };
    let orange = theme::level(Level::Orange);
    let mut answer = None;
    let open = crate::dialog::show(
        ctx,
        "restore-setup",
        orange,
        480.0,
        crate::dialog::Kind::Question,
        |ui| {
            crate::dialog::title(ui, w.get("doctor.restore.title", &[]));
            ui.add_space(6.0);
            crate::dialog::text(ui, w.get("doctor.restore.effect", &[("file", file)]));
            ui.add_space(4.0);
            crate::dialog::text(ui, w.get("doctor.restore.restart", &[]));
            ui.add_space(10.0);
            let ((), cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                if theme::suggested(ui, w.get("doctor.restore.do", &[])).clicked() {
                    answer = Some(true);
                }
            });
            if cancel {
                answer = Some(false);
            }
            true
        },
    );
    match answer {
        Some(a) => out.push(Command::RestoreAnswer(a)),
        None if !open => out.push(Command::RestoreAnswer(false)),
        None => {}
    }
}
