//! "Default times" in the big overlay's Settings (DESIGN.md "Default times"): one line per time an action
//! can be left at and one for the start screen, this PC's. Those of the app's own feel (the axis handover, a "Step" held down) are `settings.toml`'s only.

use std::time::Duration;

use eframe::egui;
use sidestick_core::times::{TimeOf, Times};

use crate::default_times;
use crate::i18n::Words;
use crate::model::Command;
use crate::theme::Hint;

/// The lines, in order, each with its words' key.
const LINES: [(TimeOf, &str); 12] = [
    (TimeOf::ButtonPress, "button_press"),
    (TimeOf::LongPress, "long_press"),
    (TimeOf::MacroTap, "macro_tap"),
    (TimeOf::MacroWait, "macro_wait"),
    (TimeOf::MacroRepeat, "macro_repeat"),
    (TimeOf::CycleReset, "cycle_reset"),
    (TimeOf::LedWait, "led_wait"),
    (TimeOf::SlowBlink, "slow_blink"),
    (TimeOf::FastBlink, "fast_blink"),
    (TimeOf::Strip, "strip"),
    (TimeOf::Smoothing, "smoothing"),
    (TimeOf::StartScreen, "start_screen"),
];

/// The times as the boxes hold them: taken once the hand is off (a drag, a number being typed), not at each step of it.
#[derive(Debug, Default)]
pub struct Draft(Option<Times>);

impl Draft {
    /// What the boxes hold becomes this PC's, saved, and the engine follows if it's On.
    pub fn settle(&mut self, out: &mut Vec<Command>) {
        let Some(times) = self.0.take() else { return };
        let changed = times.changed_from(&default_times::now());
        if !changed.is_empty() {
            default_times::set(times);
            out.push(Command::DefaultTimes(changed));
        }
    }
}

pub fn show(ui: &mut egui::Ui, w: &Words, draft: &mut Draft, out: &mut Vec<Command>) {
    let mut times = draft.0.unwrap_or_else(default_times::now);
    let mut busy = false;
    egui::Grid::new("default times")
        .num_columns(2)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            for (of, key) in LINES {
                ui.label(w.get(&format!("times.{key}"), &[]))
                    .hint(w.get(&format!("times.{key}_hint"), &[]));
                // Faint at the app's own; right-click: back to it.
                let mut own: Option<Duration> = own_of(&times, of);
                let r = crate::time_box::over(ui, w, &mut own, of, of.built_in(), None);
                busy |= r.has_focus() || r.dragged();
                times.set(of, own.unwrap_or(of.built_in()));
                ui.end_row();
            }
        });
    ui.add_space(2.0);
    let changed = LINES.iter().any(|(of, _)| own_of(&times, *of).is_some());
    let all = egui::Button::new(w.get("times.all_back", &[]));
    // In a row of its own: as wide as its words.
    if ui
        .horizontal(|ui| ui.add_enabled(changed, all))
        .inner
        .clicked()
    {
        for (of, _) in LINES {
            times.set(of, of.built_in());
        }
    }
    draft.0 = Some(times);
    if !busy {
        draft.settle(out);
    }
}

/// The user's, if it isn't the app's own.
fn own_of(times: &Times, of: TimeOf) -> Option<Duration> {
    let t = times.get(of);
    (t != of.built_in()).then_some(t)
}
