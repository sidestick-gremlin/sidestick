//! The Games dialog (DESIGN.md "The Games dialog", sketch `docs/gui/games-dialog.html`): the profile's links, the
//! programs running to link, the same-exe question, Watch the launch, Browse. What it shows comes from the app
//! ([`GamesView`]); each click is a [`GamesCommand`].

use eframe::egui::{
    self, Align, Color32, Frame, Layout, Margin, RichText, Stroke, text::LayoutJob,
};
use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::model::{Command, GamesCommand, GamesView, RunningProgram};
use crate::theme::{self, DARK, HINT, Hint, OUTLINE, RADIUS};

const WIDTH: f32 = 640.0;

/// The dialog, this frame. `closing` once closed (its view may linger a frame); `show_all`: the tools shown too.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &GamesView,
    closing: &mut bool,
    show_all: &mut bool,
    out: &mut Vec<Command>,
) {
    if *closing {
        return;
    }
    let send = |out: &mut Vec<Command>, c: GamesCommand| out.push(Command::Games(c));
    let kind = crate::dialog::Kind::Form;
    let open = crate::dialog::show(ctx, "games", DARK.muted, WIDTH, kind, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        crate::dialog::title(ui, w.get("games.title", &[("profile", &view.profile)]));
        ui.label(RichText::new(w.get("games.sub", &[])).color(DARK.faint));
        ui.add_space(10.0);
        ui.separator();

        heading(ui, w.get("games.linked", &[]));
        if view.links.is_empty() {
            ui.label(RichText::new(w.get("games.none_linked", &[])).color(DARK.faint));
        }
        for (i, link) in view.links.iter().enumerate() {
            boxed(ui, Stroke::new(0.5, DARK.line), |ui| {
                ui.horizontal(|ui| {
                    dot(
                        ui,
                        if link.running {
                            theme::level(Level::Green)
                        } else {
                            DARK.faint
                        },
                    );
                    ui.label(RichText::new(&link.name).strong());
                    if link.running {
                        ui.label(
                            RichText::new(w.get("games.running_now", &[]))
                                .color(theme::level(Level::Green)),
                        );
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let x = egui::Button::new(RichText::new("✕").color(DARK.muted))
                            .frame_when_inactive(false);
                        if ui.add(x).hint(w.get("games.unlink_hint", &[])).clicked() {
                            send(out, GamesCommand::Unlink(i));
                        }
                    });
                });
                ui.label(pattern_job(&link.pattern, None));
                if link.not_found {
                    ui.add(theme::Signed::new(
                        Level::Orange,
                        w.get("games.not_found", &[]),
                    ));
                } else if !link.found.is_empty() {
                    ui.label(RichText::new(w.list(&link.found)).color(DARK.muted));
                }
            });
        }

        heading(ui, w.get("games.add", &[]));
        let hint = if view.watching.is_some() {
            None
        } else if view.running.iter().all(|p| p.tool) && !view.running.is_empty()
            || view.running.is_empty()
        {
            Some(w.get("games.nothing_running", &[]))
        } else {
            Some(w.get("games.add_hint", &[]))
        };
        if let Some(hint) = hint {
            ui.label(RichText::new(hint).color(DARK.faint));
        }
        let tools = view.running.iter().filter(|p| p.tool).count();
        for p in view.running.iter().filter(|p| *show_all || !p.tool) {
            program(ui, w, p, out);
        }
        if let Some(ask) = &view.ask {
            boxed(ui, Stroke::new(OUTLINE, HINT), |ui| {
                ui.label(w.get("games.ask", &[("exe", &ask.exe)]));
                ui.label(pattern_job(
                    &ask.with,
                    Some(&w.get("games.any_folder", &[])),
                ));
                ui.label(RichText::new(w.get("games.ask_sub", &[])).color(DARK.faint));
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 10.0;
                    if theme::suggested(ui, w.get("games.every_folder", &[])).clicked() {
                        send(out, GamesCommand::Generalize(Some(true)));
                    }
                    if ui.button(w.get("games.only_this", &[])).clicked() {
                        send(out, GamesCommand::Generalize(Some(false)));
                    }
                    if ui.button(w.get("games.cancel", &[])).clicked() {
                        send(out, GamesCommand::Generalize(None));
                    }
                });
            });
        }
        if view.watching.is_some() {
            boxed(ui, Stroke::new(OUTLINE, DARK.line), |ui| {
                ui.label(w.get("games.watching", &[]));
                ui.label(RichText::new(w.get("games.watching_sub", &[])).color(DARK.faint));
            });
        }
        if view.browsing {
            ui.label(RichText::new(w.get("games.browsing", &[])).color(DARK.muted));
        }
        ui.add_space(8.0);
        let mut open = true;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            if tools > 0 {
                let label = if *show_all {
                    w.get("games.show_likely", &[])
                } else {
                    w.get("games.show_all", &[("n", &tools.to_string())])
                };
                if ui.button(label).clicked() {
                    *show_all = !*show_all;
                }
            }
            let idle = view.watching.is_none() && !view.browsing;
            if ui
                .add_enabled(idle, egui::Button::new(w.get("games.browse", &[])))
                .hint(w.get("games.browse_hint", &[]))
                .clicked()
            {
                send(out, GamesCommand::Browse);
            }
            // One button, on and off where it stands: Stop in Watch's place, outlined
            // in orange while it records.
            let watch = match view.watching {
                Some(s) => egui::Button::new(w.get("games.stop", &[("s", &s.to_string())]))
                    .stroke(Stroke::new(OUTLINE, theme::level(Level::Orange))),
                None => egui::Button::new(w.get("games.watch", &[])),
            };
            if ui
                .add_enabled(!view.browsing, watch)
                .hint(w.get("games.watch_hint", &[]))
                .clicked()
            {
                send(out, GamesCommand::Watch(view.watching.is_none()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ui.button(w.get("games.close", &[])).clicked() {
                    open = false;
                }
            });
        });
        open
    });
    if !open {
        send(out, GamesCommand::Close);
        *closing = true;
    }
}

fn heading(ui: &mut egui::Ui, text: String) {
    ui.add_space(10.0);
    ui.label(
        RichText::new(text.to_uppercase())
            .color(DARK.muted)
            .strong(),
    );
}

fn boxed(ui: &mut egui::Ui, stroke: Stroke, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .stroke(stroke)
        .corner_radius(RADIUS)
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}

pub(crate) fn dot(ui: &mut egui::Ui, color: Color32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(rect.center(), 4.0, color);
    response
}

/// A pattern as stored, its `*` folders in sky blue, or as `any` when given; a leading `**` as `…`.
fn pattern_job(pattern: &str, any: Option<&str>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = egui::FontId::monospace(crate::look::TextSize::Body.px());
    let plain = |job: &mut LayoutJob, s: &str| {
        job.append(s, 0.0, egui::TextFormat::simple(font.clone(), DARK.muted));
    };
    let star = |job: &mut LayoutJob, s: &str| {
        job.append(s, 0.0, egui::TextFormat::simple(font.clone(), HINT));
    };
    let sep = if pattern.contains('\\') { '\\' } else { '/' };
    let parts: Vec<&str> = pattern.split(['\\', '/']).collect();
    for (n, part) in parts.iter().enumerate() {
        if n > 0 {
            plain(&mut job, &sep.to_string());
        }
        match (*part, any) {
            ("**", Some(_)) => plain(&mut job, "…"),
            ("*", Some(any)) => star(&mut job, any),
            (p, _) if p.contains('*') => {
                for (k, bit) in p.split('*').enumerate() {
                    if k > 0 {
                        star(&mut job, "*");
                    }
                    plain(&mut job, bit);
                }
            }
            (p, _) => plain(&mut job, p),
        }
    }
    job
}

/// One running program: its exe, game and title, its folder; Link (or "linked").
fn program(ui: &mut egui::Ui, w: &Words, p: &RunningProgram, out: &mut Vec<Command>) {
    let stroke = if p.likely {
        Stroke::new(OUTLINE, HINT)
    } else {
        Stroke::new(0.0, Color32::TRANSPARENT)
    };
    let text = if p.tool { DARK.faint } else { DARK.text };
    boxed(ui, stroke, |ui| {
        // Link on the right first, so a long window title (a browser tab's) is cut short, never wider than the
        // dialog; its whole text on hover.
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if p.linked_here {
                    ui.label(
                        RichText::new(w.get("games.already", &[]))
                            .color(theme::level(Level::Green)),
                    );
                } else {
                    let clicked = if p.likely {
                        theme::suggested(ui, w.get("games.link", &[])).clicked()
                    } else {
                        ui.button(w.get("games.link", &[])).clicked()
                    };
                    if clicked {
                        out.push(Command::Games(GamesCommand::Link(p.pid)));
                    }
                }
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    ui.label(RichText::new(&p.exe).strong().color(text));
                    if p.likely {
                        ui.label(RichText::new(w.get("games.most_likely", &[])).color(HINT));
                    }
                    let mut what: Vec<&str> = Vec::new();
                    if let Some(g) = &p.game {
                        what.push(g);
                    }
                    if !p.title.is_empty() && p.game.as_deref() != Some(p.title.as_str()) {
                        what.push(&p.title);
                    }
                    if !what.is_empty() {
                        let what = what.join(" · ");
                        ui.add(egui::Label::new(RichText::new(&what).color(DARK.faint)).truncate());
                    }
                });
            });
        });
        let orange = theme::level(Level::Orange);
        match &p.folder {
            Some(folder) => {
                ui.label(RichText::new(folder).color(if p.tool { DARK.faint } else { DARK.muted }));
            }
            None => {
                ui.label(RichText::new(w.get("games.by_name", &[("exe", &p.exe)])).color(orange));
            }
        }
        if !p.linked_here && !p.linked_elsewhere.is_empty() {
            let list = p.linked_elsewhere.join("\", \"");
            ui.label(RichText::new(w.get("games.elsewhere", &[("list", &list)])).color(orange));
        }
    });
}
