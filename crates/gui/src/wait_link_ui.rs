//! A wait row's link icon and its menu (IDEAS.md "The waits on the game", point 1): each add-on of the profile › its
//! states › their values, the user's names under their heading, then its zones; linked, "Wait until it's not" and
//! "Unlink". The pure part: [`crate::wait_link`].

use eframe::egui::{self, RichText};
use sidestick_core::macros::Until;

use crate::i18n::Words;
use crate::theme::{DARK, Hint};
use crate::wait_link::{self, WaitAddon};

/// The link icon at the end of a wait's row, faint until linked; its menu. True when the link changed.
pub fn link(ui: &mut egui::Ui, w: &Words, addons: &[WaitAddon], until: &mut Option<Until>) -> bool {
    // Offered with an add-on in the profile, or kept on a wait already linked (a preset's, its add-on away: P23).
    if addons.is_empty() && until.is_none() {
        return false;
    }
    let color = if until.is_some() {
        crate::theme::ZONE
    } else {
        DARK.faint
    };
    let hint = if until.is_some() {
        "wait_link.linked_hint"
    } else {
        "wait_link.hint"
    };
    let r = rings(ui, color).hint(w.get(hint, &[]));
    let mut picked: Option<Option<Until>> = None;
    // "Wait until it's not" is there before a pick too, and a tick keeps the menu open (tick it
    // and pick a value in one go). Before a pick, the tick is kept with the icon until the value comes.
    let pending = r.id.with("not");
    let mut not = match until.as_ref() {
        Some(u) => u.not,
        None => ui.data(|d| d.get_temp(pending)).unwrap_or(false),
    };
    egui::Popup::menu(&r)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show(|ui| {
            if ui.checkbox(&mut not, w.get("wait_link.not", &[])).changed() {
                match until.as_ref() {
                    Some(u) => picked = Some(Some(Until { not, ..u.clone() })),
                    None => {
                        ui.data_mut(|d| d.insert_temp(pending, not));
                    }
                }
            }
            if until.is_some() && ui.button(w.get("wait_link.unlink", &[])).clicked() {
                picked = Some(None);
                ui.close();
            }
            ui.separator();
            for a in addons {
                ui.menu_button(&a.name, |ui| {
                    let mine = a.states.iter().filter(|f| !f.yours);
                    let yours: Vec<_> = a.states.iter().filter(|f| f.yours).collect();
                    let mut state = |ui: &mut egui::Ui, f: &crate::cycle_sync::Followable| {
                        ui.menu_button(&f.label, |ui| {
                            for (is, _) in &f.values {
                                if ui.button(is).clicked() {
                                    picked = Some(Some(wait_link::state(a, f, is, not)));
                                    ui.close();
                                }
                            }
                        });
                    };
                    for f in mine {
                        state(ui, f);
                    }
                    if !yours.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new(w.get("wait_link.yours", &[]))
                                .color(DARK.faint)
                                .small(),
                        );
                        for f in yours {
                            state(ui, f);
                        }
                    }
                    if !a.zones.is_empty() {
                        ui.separator();
                        ui.label(
                            RichText::new(w.get("wait_link.zones", &[]))
                                .color(DARK.faint)
                                .small(),
                        );
                        for z in &a.zones {
                            if ui.button(z).clicked() {
                                picked = Some(Some(wait_link::zone(z, not)));
                                ui.close();
                            }
                        }
                    }
                });
            }
        });
    match picked {
        Some(new) if new != *until => {
            *until = new;
            true
        }
        _ => false,
    }
}

/// The link drawn as two ovals through each other (the font's 🔗 is unreadable), in `color`,
/// brighter on hover; a click opens the menu.
fn rings(ui: &mut egui::Ui, color: egui::Color32) -> egui::Response {
    let size = egui::vec2(22.0, 18.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let color = if r.hovered() { DARK.text } else { color };
    let painter = ui.painter();
    if r.hovered() {
        painter.rect_filled(rect, 4.0, egui::Color32::from_white_alpha(14));
    }
    let c = rect.center();
    // Two links of a chain, ovals overlapping by a third.
    let stroke = egui::Stroke::new(1.8, color);
    for dx in [-3.6, 3.6] {
        painter.add(egui::Shape::ellipse_stroke(
            c + egui::vec2(dx, 0.0),
            egui::vec2(5.6, 3.6),
            stroke,
        ));
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}
