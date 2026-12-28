//! "Add or update an add-on…": the dialog on the zip picked (its words: `addon_ask_words.rs`).

use eframe::egui::{self, RichText};

use crate::addon_ask_words::{Link, Main, dialog, this_app};
use crate::i18n::Words;
use crate::model::{AddonAsk, Command};
use crate::theme::{self, DARK};

/// `online`: this build has the add-ons' list ([`crate::model::AddonsView::online`]).
pub(crate) fn show(
    ctx: &egui::Context,
    w: &Words,
    ask: Option<&AddonAsk>,
    online: bool,
    out: &mut Vec<Command>,
) {
    let Some(ask) = ask else {
        return;
    };
    let words = dialog(w, ask, &this_app(w), online);
    let mut answer = None;
    let open = crate::dialog::show(
        ctx,
        "addon-ask",
        DARK.muted,
        480.0,
        crate::dialog::Kind::Question,
        |ui| {
            crate::dialog::title(ui, words.title);
            ui.add_space(6.0);
            crate::dialog::text(ui, words.body);
            ui.add_space(4.0);
            ui.label(RichText::new(&ask.file).color(DARK.faint));
            ui.add_space(10.0);
            let cancel = w.get("home.cancel", &[]);
            let (go, cancelled) = match words.main {
                Main::Go {
                    text,
                    suggested: true,
                } => crate::dialog::buttons(ui, cancel, |ui| theme::suggested(ui, text).clicked()),
                Main::Go { text, .. } => {
                    crate::dialog::buttons_cancel_suggested(ui, cancel, |ui| {
                        ui.button(text).clicked()
                    })
                }
                Main::Open { text, link } => {
                    let close = w.get("addon_ask.close", &[]);
                    let (opened, closed) =
                        crate::dialog::buttons_cancel_suggested(ui, close, |ui| {
                            ui.button(text).clicked()
                        });
                    if opened {
                        out.push(match link {
                            Link::App => Command::OpenReleases,
                            Link::Addons => Command::OpenAddonsPage,
                        });
                    }
                    (false, opened || closed)
                }
                Main::Close => {
                    let close = w.get("addon_ask.close", &[]);
                    crate::dialog::buttons_cancel_suggested(ui, close, |_| false)
                }
            };
            if go || cancelled {
                answer = Some(go);
            }
            true
        },
    );
    if let Some(a) = answer.or((!open).then_some(false)) {
        out.push(Command::AddonAnswer(a));
    }
}
