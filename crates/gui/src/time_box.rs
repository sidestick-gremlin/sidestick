//! The box of a time that can follow this PC's default (DESIGN.md "Default times"): faint while it does, typed the user's own,
//! right-click: "Back to default" (DESIGN.md "Faint or own values").

use std::time::Duration;

use eframe::egui;
use sidestick_core::times::TimeOf;

use crate::default_times;
use crate::i18n::Words;
use crate::theme::{DARK, Hint};

/// `own`: None follows the default `of`. A hand-written value outside the range shows as it is, never clamped by opening the
/// editor (DESIGN.md "Opening an editor never changes a saved file by itself").
pub fn show(
    ui: &mut egui::Ui,
    w: &Words,
    own: &mut Option<Duration>,
    of: TimeOf,
) -> egui::Response {
    let hint = w.get("times.faint_hint", &[]);
    over(ui, w, own, of, default_times::of(of), Some(hint))
}

/// [`show`] over any `default`; `hint`: what a faint one says.
pub fn over(
    ui: &mut egui::Ui,
    w: &Words,
    own: &mut Option<Duration>,
    of: TimeOf,
    default: Duration,
    hint: Option<String>,
) -> egui::Response {
    let faint = own.is_none();
    let mut time = own.unwrap_or(default);
    let r = ui
        .scope(|ui| {
            if faint {
                // Every state of the value faint, its text too.
                let v = ui.visuals_mut();
                v.override_text_color = Some(DARK.faint);
                for state in [
                    &mut v.widgets.inactive,
                    &mut v.widgets.hovered,
                    &mut v.widgets.active,
                ] {
                    state.fg_stroke.color = DARK.faint;
                }
            }
            number(ui, &mut time, of)
        })
        .inner;
    if r.changed() {
        *own = Some(time);
    }
    let r = match hint {
        Some(hint) if faint => r.hint(hint),
        _ => r,
    };
    r.context_menu(|ui| {
        let back = egui::Button::new(w.get("times.back_to_default", &[]));
        if ui.add_enabled(!faint, back).clicked() {
            *own = None;
            ui.close();
        }
    });
    r
}

/// A time's number, in ms or in seconds as its kind is said.
fn number(ui: &mut egui::Ui, time: &mut Duration, of: TimeOf) -> egui::Response {
    let range = of.range_ms();
    if default_times::in_seconds(of) {
        let mut secs = time.as_secs_f64();
        let r = ui.add(
            egui::DragValue::new(&mut secs)
                .range(*range.start() as f64 / 1000.0..=*range.end() as f64 / 1000.0)
                .clamp_existing_to_range(false)
                .speed(0.05)
                .max_decimals(1)
                .suffix(" s"),
        );
        if r.changed() {
            *time = Duration::from_millis((secs * 1000.0).round() as u64);
        }
        return r;
    }
    let mut ms = u64::try_from(time.as_millis()).unwrap_or(*range.end());
    let r = ui.add(
        egui::DragValue::new(&mut ms)
            .range(range)
            .clamp_existing_to_range(false)
            .speed(1.0)
            .suffix(" ms"),
    );
    if r.changed() {
        *time = Duration::from_millis(ms);
    }
    r
}
