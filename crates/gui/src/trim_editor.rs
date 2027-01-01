//! A trim's window (DESIGN.md "Trim", point 7): the saturation's without presets. The graph with the curve alone dashed under
//! it, what moves it, its maximum and "Inverted". Its body, in the action editor's frame; its pieces are
//! [`crate::saturation_editor`]'s, its rules [`crate::saturation_form`]'s.

use std::time::Duration;

use eframe::egui::{self, RichText};
use sidestick_core::profile::{Action, ActionKind};

use crate::i18n::Words;
use crate::saturation_editor::{FIELD, GRAPH, SaturationView, faint, graph, max_slider, moved_by};
use crate::saturation_form::{self as form, SaturationState};
use crate::theme::{DARK, Hint};

/// The whole body.
pub fn whole(
    ui: &mut egui::Ui,
    w: &Words,
    v: &SaturationView,
    action: &mut Action,
    state: &mut SaturationState,
) {
    ui.label(RichText::new(w.get("trim.title", &[("target", &v.target)])).strong());
    ui.add_space(10.0);
    let ActionKind::Trim(t) = &action.kind else {
        return;
    };
    // Its own clock, as the saturation's.
    let now = Duration::from_secs_f64(ui.input(|i| i.time).max(0.0));
    let (moved, trim) = (t.by.is_some(), t.clone());
    let (knob, next) = match t.by {
        Some(by) => state.knob(v.view, v.live, by, now),
        None => (None, None),
    };
    if let Some(next) = next {
        ui.ctx().request_repaint_after(next.saturating_sub(now));
    }
    let decimals = form::amount_decimals(v.view, trim.by, trim.max);
    let offset = trim.offset(knob.unwrap_or(0.0));
    state.amount = form::Amount {
        now: offset * 100.0,
        max: trim.max,
        decimals,
    };
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(GRAPH);
            graph(ui, w, v, decimals, |curve, raw| curve.trimmed(raw, offset));
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(FIELD);
            moved_by(ui, w, v.view, action, state, None);
            ui.add_space(14.0);
            if let ActionKind::Trim(t) = &mut action.kind {
                max_slider(ui, w, &mut t.max, state);
                ui.add_space(4.0);
                for (key, knob) in [("trim.end_up", 1.0), ("trim.end_down", -1.0)] {
                    let amount = form::signed(w, t.offset(knob), 0);
                    let text = w.get(key, &[("amount", &amount)]);
                    ui.label(RichText::new(text).color(DARK.faint));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    faint(ui, w, "trim.invert");
                    ui.checkbox(&mut t.invert, "")
                        .hint(w.get("trim.invert_hint", &[]));
                });
            }
            ui.add_space(14.0);
            if v.curve.is_some() {
                ui.label(form::now_trimmed(w, moved, offset, decimals));
            }
        });
    });
}
