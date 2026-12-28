//! Settings › Add-ons: the list, its question before a Remove and its change logs (its words: `addon_list_words.rs`).

use std::sync::Arc;

use eframe::egui::{self, Align, Layout, RichText};
use sidestick_core::level::Level;

use crate::addon_list_words::{self as words, Main};
use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{AddonRow, AddonsView, Command};
use crate::theme::{self, DARK, Hint, SizedText};

/// The list's own state, kept by the window.
#[derive(Debug, Default)]
pub(crate) struct AddonList {
    /// "Remove" clicked on this add-on: asked.
    removing: Option<String>,
    /// A change log open: the add-on's name and the text.
    log: Option<(String, Arc<str>)>,
    /// A toast's "What's new" on this add-on: its log opens at the next frame.
    pub show_log_of: Option<String>,
    /// Settings was open last frame.
    open: bool,
}

/// An add-on's version as a quiet link: underlined and lit under the mouse, as the title bar's.
fn version(ui: &mut egui::Ui, text: &str, color: egui::Color32, tip: Option<String>) -> bool {
    let label = |ui: &mut egui::Ui, text: RichText| {
        ui.add(egui::Label::new(text).sense(egui::Sense::click()))
    };
    let plain = RichText::new(text).color(color);
    let Some(tip) = tip else {
        ui.label(plain);
        return false;
    };
    let id = ui.next_auto_id().with("hover");
    let lit = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let r = label(
        ui,
        match lit {
            true => plain.color(DARK.text).underline(),
            false => plain,
        },
    );
    ui.data_mut(|d| d.insert_temp(id, r.hovered()));
    if lit != r.hovered() {
        ui.ctx().request_repaint();
    }
    (r.on_hover_cursor(egui::CursorIcon::PointingHand))
        .hint(tip)
        .clicked()
}

/// The category's content.
pub(crate) fn show(
    ui: &mut egui::Ui,
    w: &Words,
    view: &AddonsView,
    on: bool,
    state: &mut AddonList,
    out: &mut Vec<Command>,
) {
    let t = |key: &str| w.get(&format!("addon_list.{key}"), &[]);
    let busy = view.checking || view.rows.iter().any(|r| r.busy.is_some());
    if view.online {
        ui.horizontal(|ui| {
            let check = egui::Button::new(t("check"));
            let check = (ui.add_enabled(!busy && !view.no_network, check))
                .hint(t("check_hint"))
                .disabled_hint(match view.no_network {
                    true => t("no_network"),
                    false => t("one_at_a_time"),
                });
            if check.clicked() {
                out.push(Command::AddonsCheck);
            }
            match (view.checking, view.trouble, view.said) {
                (true, ..) => {
                    ui.label(RichText::new(t("checking")).color(DARK.muted));
                }
                _ if view.no_network => {
                    ui.label(RichText::new(t("no_network")).color(DARK.muted));
                }
                (_, None, Some(said)) => {
                    let color = match said {
                        crate::model::AddonsSaid::UpToDate => DARK.ok,
                        crate::model::AddonsSaid::Nothing => DARK.muted,
                    };
                    ui.label(RichText::new(words::said(w, said)).color(color));
                }
                _ => {}
            }
        });
        if let Some(trouble) = view.trouble.filter(|_| !view.checking) {
            orange(ui, w, &words::trouble(w, trouble), out);
        }
    }
    if on {
        ui.label(RichText::new(t("off_first")).color(DARK.faint));
    }
    for row in &view.rows {
        ui.separator();
        one(ui, w, view, row, on, state, out);
    }
    // News, nothing wrong: no orange. Its button only opens our page, so it works while On too.
    for (i, new) in view.fresh.iter().enumerate() {
        ui.separator();
        ui.push_id(("new", i), |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&new.name).strong());
                ui.label(RichText::new(t("new")).color(theme::HINT));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(w.get("addon_ask.get_app", &[])).clicked() {
                        out.push(Command::OpenReleases);
                    }
                });
            });
            let what = words::fresh_what(new, crate::i18n::language());
            ui.label(RichText::new(what).color(DARK.muted));
            ui.label(RichText::new(t("needs_newer_app")).color(DARK.muted));
        });
    }
    ui.separator();
    ui.horizontal_wrapped(|ui| {
        let zip = ui.add_enabled(!on && !busy, egui::Link::new(t("from_zip")));
        let why = if on { "off_first" } else { "one_at_a_time" };
        if zip.hint(t("from_zip_hint")).disabled_hint(t(why)).clicked() {
            out.push(Command::PickAddon);
        }
        let folder = ui.link(w.get("home.addons_folder", &[]));
        if folder.hint(w.get("home.addons_folder_hint", &[])).clicked() {
            out.push(Command::OpenAddonsFolder);
        }
    });
    if busy {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(50));
    }
}

fn one(
    ui: &mut egui::Ui,
    w: &Words,
    view: &AddonsView,
    row: &AddonRow,
    on: bool,
    state: &mut AddonList,
    out: &mut Vec<Command>,
) {
    let t = |key: &str| w.get(&format!("addon_list.{key}"), &[]);
    let line = words::line(w, view, row, on);
    let progress = row.busy.as_ref().map(|b| b.bar());
    ui.push_id(&row.signature, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(&line.name).strong());
            let tip = row.log.as_ref().map(|_| t("whats_new"));
            if version(ui, &line.version, DARK.faint, tip) {
                state.log = row.log.clone().map(|l| (line.name.clone(), l));
            }
            if let Some(is_out) = &line.out {
                ui.label(RichText::new("·").color(DARK.faint));
                let tip = row.news.as_ref().map(|_| t("whats_new_in"));
                if version(ui, is_out, theme::HINT, tip) {
                    state.log = row.news.clone().map(|l| (line.name.clone(), l));
                }
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if line.remove {
                    let off = !on && row.busy.is_none() && !view.checking;
                    let remove = ui.add_enabled(off, egui::Button::new(t("remove")));
                    let why = if on { "off_first" } else { "one_at_a_time" };
                    if remove.disabled_hint(t(why)).clicked() {
                        state.removing = Some(row.signature.clone());
                    }
                }
                let Some(main) = line.main else {
                    return;
                };
                // A download just started: its button grayed at once, "Cancel" with the bar.
                let (word, enabled) = match (main, progress) {
                    (Main::Cancel, Some(None)) => (words::started(row).word(), false),
                    _ => (main.word(), line.grayed.is_none()),
                };
                let button = ui.add_enabled(enabled, egui::Button::new(w.get(word, &[])));
                let button = match (&line.grayed, main) {
                    (Some(why), _) => button.disabled_hint(why.clone()),
                    (None, Main::Update) => button.hint(t("update_hint")),
                    _ => button,
                };
                if button.clicked() {
                    out.push(match main {
                        Main::Cancel => Command::AddonsCancel,
                        Main::FromZip => Command::PickAddon,
                        _ => Command::AddonsGet(row.signature.clone()),
                    });
                }
            });
        });
        if let Some(what) = &line.what {
            ui.label(RichText::new(what).color(DARK.muted));
        }
        if let Some(Some(part)) = progress {
            ui.add(
                egui::ProgressBar::new(part)
                    .desired_height(4.0)
                    .fill(theme::HINT),
            );
        }
        for o in &line.orange {
            orange(ui, w, o, out);
        }
    });
}

/// An orange line, "Get SideStick…" beside it when that's the way out.
fn orange(ui: &mut egui::Ui, w: &Words, line: &words::Orange, out: &mut Vec<Command>) {
    ui.horizontal_wrapped(|ui| {
        ui.add(theme::Signed::new(Level::Orange, line.text.as_str()).wrap());
        if line.get_app && ui.link(w.get("addon_ask.get_app", &[])).clicked() {
            out.push(Command::OpenReleases);
        }
    });
}

impl AddonList {
    /// Settings opened or closed since the last frame, told; its dialogs, over it.
    pub(crate) fn after(
        &mut self,
        ctx: &egui::Context,
        w: &Words,
        view: &AddonsView,
        open: bool,
        out: &mut Vec<Command>,
    ) {
        if open != self.open {
            self.open = open;
            out.push(Command::AddonsOpen(open));
            if !open {
                self.removing = None;
            }
        }
        let of = |s: &str| view.rows.iter().find(|r| r.signature == s);
        if let Some(row) = self.show_log_of.take().as_deref().and_then(of) {
            self.log = row.log.clone().map(|l| (words::name(w, row), l));
        }
        if let Some(row) = self.removing.as_deref().and_then(of) {
            let (title, text) = words::remove(w, row);
            let mut answer = None;
            let shown = crate::dialog::show(
                ctx,
                "addon-remove",
                DARK.muted,
                440.0,
                crate::dialog::Kind::Question,
                |ui| {
                    crate::dialog::title(ui, title);
                    ui.add_space(6.0);
                    crate::dialog::text(ui, text);
                    ui.add_space(10.0);
                    let cancel = w.get("home.cancel", &[]);
                    let (go, no) = crate::dialog::buttons_cancel_suggested(ui, cancel, |ui| {
                        ui.button(w.get("addon_list.remove", &[])).clicked()
                    });
                    answer = (go || no).then_some(go);
                    true
                },
            );
            if answer == Some(true) {
                out.push(Command::AddonRemove(row.signature.clone()));
            }
            if answer.is_some() || !shown {
                self.removing = None;
            }
        }
        if let Some((name, text)) = &self.log {
            let mut closed = false;
            let room = (ctx.content_rect().height() - 260.0).clamp(200.0, 460.0);
            let shown = crate::dialog::show(
                ctx,
                "addon-log",
                DARK.muted,
                640.0,
                crate::dialog::Kind::Overlay,
                |ui| {
                    ui.label(
                        RichText::new(w.get("addon_list.log_title", &[("name", name)]))
                            .sized(TextSize::Title)
                            .strong(),
                    );
                    ui.add_space(8.0);
                    ui.separator();
                    ui.add_space(8.0);
                    egui::ScrollArea::vertical()
                        .max_height(room)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.spacing_mut().item_spacing.y = 12.0;
                            crate::opening_ui::change_log(ui, text);
                        });
                    ui.add_space(10.0);
                    let close = w.get("addon_ask.close", &[]);
                    closed = crate::dialog::buttons(ui, close, |_| ()).1;
                    true
                },
            );
            if closed || !shown {
                self.log = None;
            }
        }
    }
}
