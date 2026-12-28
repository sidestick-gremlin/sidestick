//! SideStick's own update (DESIGN.md "Settings", Updates; `docs/gui/app-update.html`): its window, opened by the title bar's pill, and
//! Settings' "Updates". Their words: `app_update_words.rs`.

use eframe::egui::{self, Align, Layout, RichText};
use sidestick_core::level::Level;

use crate::app_update_words::{self as words, Beside, Line, Tone};
use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{AddonsView, Command, GuiChoice, UpdateView};
use crate::theme::{self, DARK, Hint, SizedText};

/// The window's state, kept by the main window.
#[derive(Debug, Default)]
pub(crate) struct AppUpdate {
    pub open: bool,
    /// The controller's last "open it" followed ([`UpdateView::opened`]).
    followed: u32,
}

fn say(ui: &mut egui::Ui, line: &Line) {
    let plain = |color| RichText::new(&line.text).color(color);
    match line.tone {
        Tone::Orange => ui.add(theme::Signed::new(Level::Orange, line.text.as_str()).wrap()),
        Tone::Muted => ui.label(plain(DARK.muted)),
        Tone::Good => ui.label(plain(DARK.ok)),
        Tone::Plain => ui.label(plain(DARK.text)),
    };
}

/// Settings' "Updates": one check for SideStick and the add-ons.
pub(crate) fn card(
    ui: &mut egui::Ui,
    w: &Words,
    app: &UpdateView,
    addons: &AddonsView,
    state: &mut AppUpdate,
    out: &mut Vec<Command>,
) {
    let t = |key: &str| w.get(&format!("updates.{key}"), &[]);
    let running = app.checking
        || addons.checking
        || app.busy.is_some()
        || addons.rows.iter().any(|r| r.busy.is_some());
    let mut lines = words::check(w, app, addons).into_iter();
    let mut one = |ui: &mut egui::Ui, line: &Line| {
        say(ui, line);
        match line.beside {
            Some(Beside::WhatsNew) if ui.link(t("whats_new_in")).clicked() => state.open = true,
            Some(Beside::GetApp) if ui.link(w.get("addon_ask.get_app", &[])).clicked() => {
                out.push(Command::GetApp);
            }
            _ => {}
        }
    };
    let clicked = ui
        .horizontal_wrapped(|ui| {
            let button = egui::Button::new(t("check"));
            let button = ui
                .add_enabled(!running && !addons.no_network, button)
                .hint(t("check_hint"))
                .disabled_hint(match addons.no_network {
                    true => t("no_network"),
                    false => w.get("addon_list.one_at_a_time", &[]),
                });
            // The first line beside the button, the others under it. An orange one always under: it's long.
            if let Some(line) = lines.as_slice().first()
                && line.tone != Tone::Orange
            {
                one(ui, line);
                lines.next();
            }
            button.clicked()
        })
        .inner;
    for line in lines {
        ui.horizontal_wrapped(|ui| one(ui, &line));
    }
    if clicked {
        out.push(Command::UpdatesCheck);
    }
    let mut at_start = app.at_start;
    ui.checkbox(&mut at_start, t("at_start"))
        .hint(t("at_start_hint"));
    if at_start != app.at_start {
        out.push(Command::GuiChoice(GuiChoice::CheckAtStart(at_start)));
    }
    if app.dev_build {
        ui.label(RichText::new(t("why.dev_build")).color(DARK.faint));
    }
}

/// The window, over everything, while it's open: what's new since the user's version, then Update.
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &UpdateView,
    on: bool,
    state: &mut AppUpdate,
    out: &mut Vec<Command>,
) {
    if view.opened != state.followed {
        state.followed = view.opened;
        state.open = true;
    }
    let Some(new) = view.out.as_deref().filter(|_| state.open) else {
        state.open = false;
        return;
    };
    let t = |key: &str| w.get(&format!("updates.{key}"), &[]);
    let (note, can) = words::note(w, view, on);
    let busy = view.busy.is_some();
    let room = (ctx.content_rect().height() - 330.0).clamp(140.0, 400.0);
    // While it downloads, a click beside it stops nothing.
    let kind = match busy {
        true => crate::dialog::Kind::Form,
        false => crate::dialog::Kind::Overlay,
    };
    let mut close = false;
    let shown = crate::dialog::show(ctx, "app-update", DARK.muted, 640.0, kind, |ui| {
        ui.label(
            RichText::new(w.get("updates.title", &[("version", &new.version)]))
                .sized(TextSize::Title)
                .strong(),
        );
        ui.add_space(2.0);
        ui.label(RichText::new(w.get("updates.have", &[("version", &new.have)])).color(DARK.muted));
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height(room)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 12.0;
                crate::opening_ui::change_log(ui, &new.news);
                if new.older {
                    ui.label(RichText::new(t("older")).color(DARK.muted));
                }
            });
        ui.add_space(8.0);
        ui.separator();
        ui.add_space(8.0);
        say(ui, &note);
        if let Some(download) = &view.busy {
            ui.add_space(4.0);
            ui.add(
                egui::ProgressBar::new(download.bar().unwrap_or(0.0))
                    .desired_height(4.0)
                    .fill(theme::HINT),
            );
        }
        ui.add_space(12.0);
        ui.horizontal(|ui| {
            if !busy {
                let page = ui.link(t("by_hand")).hint(t("by_hand_hint"));
                if page.clicked() {
                    out.push(Command::OpenRelease(new.version.clone()));
                }
            }
            // Right to left: the last one first.
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if busy {
                    close = ui.button(w.get("home.cancel", &[])).clicked();
                    return;
                }
                let go = ui
                    .add_enabled_ui(can, |ui| theme::suggested(ui, t("go")))
                    .inner;
                if go.disabled_hint(note.text.clone()).clicked() {
                    out.push(Command::UpdateGo);
                }
                close = ui.button(t("later")).clicked();
                if !view.skipped && ui.button(t("skip")).hint(t("skip_hint")).clicked() {
                    out.push(Command::GuiChoice(GuiChoice::SkipUpdate(
                        new.version.clone(),
                    )));
                    close = true;
                }
            });
        });
        !close
    });
    if busy {
        ctx.request_repaint_after(std::time::Duration::from_millis(50));
    }
    if !shown {
        state.open = false;
        if busy {
            out.push(Command::UpdateCancel);
        }
    }
}
