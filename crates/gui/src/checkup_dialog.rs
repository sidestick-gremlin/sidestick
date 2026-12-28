//! The checkup's dialog (DESIGN.md "The checkup is the deep probes"), over the doctor from its Checkup row's "Run":
//! what it does, the vJoy test's tick, "Run the checkup", then the last results: Windows' device list, each vJoy
//! device's read-back and each device's numbers from its calibration (`checkup_words.rs`). The dialog piece of
//! style.html (`dialog::show`); each result a line with its level's sign, as the doctor's rows.

use eframe::egui::{self, RichText};
use sidestick_core::input::DeviceId;
use sidestick_core::level::Level;

use crate::checkup_words as cw;
use crate::i18n::Words;
use crate::look::{RowSign, TextSize};
use crate::model::{CheckupStep, CheckupView, Command};

use crate::theme::{self, DARK, HINT, SizedText};

#[derive(Debug, Default)]
pub(crate) struct CheckupUi {
    pub open: bool,
    /// What the controller was told last ([`Command::CheckupDialog`]).
    told: bool,
}

impl CheckupUi {
    /// Tells the controller when it opened or closed (the doctor closing closes it too).
    pub(crate) fn sync(&mut self, out: &mut Vec<Command>) {
        if self.told != self.open {
            self.told = self.open;
            out.push(Command::CheckupDialog(self.open));
        }
    }
}

const WIDTH: f32 = 560.0;

pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &CheckupView,
    report: &sidestick_doctor::Report,
    label: &dyn Fn(DeviceId) -> String,
    ui_state: &mut CheckupUi,
    out: &mut Vec<Command>,
) {
    ui_state.sync(out);
    if !ui_state.open {
        return;
    }
    let mut run = None;
    let stays = crate::dialog::show(
        ctx,
        "checkup",
        HINT,
        WIDTH,
        crate::dialog::Kind::Form,
        |ui| {
            crate::dialog::title(ui, w.get("checkup.title", &[]));
            ui.add_space(6.0);
            ui.add(
                egui::Label::new(RichText::new(w.get("checkup.intro", &[])).color(DARK.text))
                    .wrap(),
            );
            ui.add_space(10.0);
            ui.add_space(12.0);
            // Hands off: the calibration's own page, its ring emptying, nothing else to see.
            match (view.running, view.progress.get()) {
                (true, CheckupStep::HandsOff(left)) => {
                    let total = sidestick_doctor::checkup::HANDS_OFF.as_millis() as f32;
                    ui.allocate_ui(egui::vec2(ui.available_width(), 300.0), |ui| {
                        crate::device_setup::hands_off(
                            ui,
                            &w.get("checkup.hands_off", &[]),
                            &w.get("checkup.hands_off_line", &[]),
                            left as f32 / total,
                        );
                    });
                    ctx.request_repaint();
                }
                (true, _) => {
                    ctx.request_repaint_after(std::time::Duration::from_millis(50));
                    found(ui, w, report, label, out);
                    results(ui, w, view, label);
                }
                (false, _) => {
                    found(ui, w, report, label, out);
                    results(ui, w, view, label);
                }
            }
            ui.add_space(14.0);
            // vJoy is always tested: while a linked game runs, Run grays and says why before any click, as "Turn vJoy
            // on".
            if let Some(game) = &view.game {
                ui.add(
                    egui::Label::new(
                        RichText::new(w.get("checkup.game", &[("game", game)])).color(DARK.text),
                    )
                    .wrap(),
                );
                ui.add_space(8.0);
            }
            let mut keep = true;
            ui.horizontal(|ui| {
                if view.running {
                    let (rect, _) =
                        ui.allocate_exact_size(egui::vec2(18.0, 18.0), egui::Sense::hover());
                    theme::paint_row_sign(ui, rect.center(), 16.0, RowSign::Running);
                    ui.label(RichText::new(w.get("checkup.running", &[])).color(DARK.muted));
                }
                let ((), cancel) = crate::dialog::buttons(ui, w.get("checkup.close", &[]), |ui| {
                    let key = match view.last.is_some() {
                        true => "checkup.again",
                        false => "checkup.run",
                    };
                    let clicked = ui.add_enabled_ui(!view.running && view.game.is_none(), |ui| {
                        theme::suggested(ui, w.get(key, &[])).clicked()
                    });
                    if clicked.inner {
                        run = Some(());
                    }
                });
                if cancel {
                    keep = false;
                }
            });
            keep
        },
    );
    if run.is_some() {
        out.push(Command::RunCheckup);
    }
    if !stays {
        ui_state.open = false;
    }
}

/// What the checkup and the calibrations found (the Checkup line's cards, their notes but "not run yet"): each its
/// title and what to do, in its level's outline, above the numbers (the line opens no cards of its own). A card's
/// button that opens a Windows panel is there too ("Open Game Controllers").
fn found(
    ui: &mut egui::Ui,
    w: &Words,
    report: &sidestick_doctor::Report,
    label: &dyn Fn(DeviceId) -> String,
    out: &mut Vec<Command>,
) {
    use sidestick_core::setup::Problem;
    for card in report.cards(sidestick_doctor::Group::Checkup) {
        let problem = &card.finding.problem;
        if matches!(problem, Problem::CheckupNotRun | Problem::CheckupLater) {
            continue;
        }
        let (title, detail) = crate::wording::setup(w, problem, label);
        let edge = match card.finding.level {
            Level::Gray => DARK.line,
            l => theme::level(l),
        };
        egui::Frame::new()
            .stroke(egui::Stroke::new(theme::OUTLINE, edge))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS))
            .inner_margin(egui::Margin::symmetric(12, 8))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new(title).strong().color(DARK.text));
                ui.add(egui::Label::new(RichText::new(detail).color(DARK.muted)).wrap());
                for helper in &card.helpers {
                    if *helper == sidestick_doctor::Helper::OpenGameControllers {
                        ui.add_space(6.0);
                        if ui
                            .button(crate::doctor_words::helper_word(w, helper))
                            .clicked()
                        {
                            out.push(Command::OpenGameControllers);
                        }
                    }
                }
            });
        ui.add_space(6.0);
    }
}

/// The last results: when, Windows, vJoy, then the devices (their calibration's numbers).
fn results(ui: &mut egui::Ui, w: &Words, view: &CheckupView, label: &dyn Fn(DeviceId) -> String) {
    match &view.last {
        Some(r) => {
            heading(ui, w.get("checkup.last", &[("at", &r.at)]));
            section(ui, w.get("checkup.windows", &[]));
            line(ui, None, cw::list(w, r));
            section(ui, w.get("checkup.vjoy_section", &[]));
            if r.vjoy.is_empty() {
                line(ui, None, (w.get("checkup.vjoy_none", &[]), Level::Gray));
            }
            for v in &r.vjoy {
                line(ui, None, cw::vjoy(w, v));
            }
        }
        None => heading(ui, w.get("checkup.never", &[])),
    }
    section(ui, w.get("checkup.devices", &[]));
    ui.label(RichText::new(w.get("checkup.devices_note", &[])).color(DARK.muted));
    ui.add_space(2.0);
    for (id, baseline) in &view.devices {
        let now = (view.last.as_ref()).and_then(|r| {
            (r.devices.iter())
                .find(|d| d.id == *id)
                .map(|d| (d, r.at.as_str()))
        });
        line(ui, Some(label(*id)), cw::device(w, baseline.as_ref(), now));
    }
}

fn heading(ui: &mut egui::Ui, text: String) {
    ui.label(
        RichText::new(text)
            .sized(TextSize::Body)
            .strong()
            .color(DARK.text),
    );
}

fn section(ui: &mut egui::Ui, text: String) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).color(DARK.muted).strong());
}

/// One result: its sign (a gray ring when not known yet), its name, its
/// words.
fn line(ui: &mut egui::Ui, name: Option<String>, (text, level): cw::Line) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(16.0, 16.0), egui::Sense::hover());
        let sign = match level {
            Level::Gray => RowSign::Waiting,
            l => RowSign::Level(l),
        };
        theme::paint_row_sign(ui, rect.center(), 14.0, sign);
        if let Some(name) = name {
            ui.allocate_ui(egui::vec2(210.0, 18.0), |ui| {
                ui.add(egui::Label::new(RichText::new(name).color(DARK.text)).truncate());
            });
        }
        let color = match level {
            Level::Gray => DARK.muted,
            Level::Green => DARK.text,
            l => theme::level(l),
        };
        ui.add(egui::Label::new(RichText::new(text).color(color)).wrap());
    });
}
