//! The app signals (DESIGN.md "The LED canvas", point 17): their list, each edited in the LED action editor trimmed
//! ([`crate::led_action_editor::signal_body`]), in the title bar's big overlay, its App signals tab.
//! Changes apply at once (a file written, played at once while the signal plays); Cancel puts every signal back as it
//! was when the tab opened; "Reset to default" drops the file.

use eframe::egui::{self, RichText};
use sidestick_core::input::DeviceId;
use sidestick_core::profile::LedLine;
use sidestick_core::signal::AppSignal;

use crate::i18n::Words;
use crate::led_action_editor::{self as editor, LedEditState, LedView};
use crate::model::{Command, DeviceView, LedCanvas};
use crate::theme::{DARK, Hint};

/// The tab's editor while shown.
#[derive(Debug, Default)]
pub struct SignalsUi {
    open: Option<Open>,
}

#[derive(Debug)]
struct Open {
    signal: AppSignal,
    /// Every signal as it was when the window opened (None: the default): Cancel puts them back.
    start: Vec<(AppSignal, Option<Vec<LedLine>>)>,
    /// The signal's lines as edited, and as last sent.
    lines: Vec<LedLine>,
    sent: Vec<LedLine>,
    st: LedEditState,
    pending: Vec<Command>,
}

impl SignalsUi {
    /// The tab left or the overlay closed: the editor lets go (its preview stops), the changes stay.
    pub fn leave_tab(&mut self, out: &mut Vec<Command>) {
        if let Some(o) = &mut self.open {
            o.st.stop(&mut o.pending);
            out.append(&mut o.pending);
        }
        self.open = None;
    }

    /// Opens on `signal`, every signal's lines as the view has them.
    fn open(&mut self, view: &DeviceView, signal: AppSignal) {
        if self.open.is_some() {
            return;
        }
        let start = (view.signals.iter())
            .map(|s| (s.signal, (!s.default).then(|| s.lines.clone())))
            .collect();
        let lines = lines_of(view, signal);
        self.open = Some(Open {
            signal,
            start,
            sent: lines.clone(),
            lines,
            st: LedEditState::default(),
            pending: Vec::new(),
        });
    }
}

fn lines_of(view: &DeviceView, signal: AppSignal) -> Vec<LedLine> {
    (view.signals.iter())
        .find(|s| s.signal == signal)
        .map_or_else(|| signal.default_lines(), |s| s.lines.clone())
}

pub(crate) fn name(w: &Words, signal: AppSignal) -> String {
    match signal {
        AppSignal::InputsHeld => w.get("signals.inputs_held", &[]),
    }
}

/// The LED view a signal is edited in: the device's own groups, never a profile's copy (point 17).
fn canvases(view: &DeviceView) -> Vec<LedCanvas> {
    (view.leds.iter())
        .map(|c| LedCanvas {
            copy: None,
            ..c.clone()
        })
        .collect()
}

/// What the body's buttons asked this frame.
#[derive(Default)]
struct Ends {
    cancel: bool,
    reset: bool,
}

/// The list of signals, the one picked in the trimmed editor, then Reset to default and Cancel (no Done: the changes
/// apply as they're made; the tab's name is the title).
fn body(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    hold_key: &str,
    o: &mut Open,
    beside: &mut dyn FnMut(&mut egui::Ui, AppSignal),
) -> Ends {
    let canvases = canvases(view);
    let first = (canvases.iter())
        .find(|c| c.setup_done && !c.no_leds)
        .map_or(DeviceId::ZONES, |c| c.device);
    let v = LedView {
        canvases: &canvases,
        presets: &[],
        input: String::new(),
        device: first,
        signal: true,
        this_key: None,
        values: Vec::new(),
        picture: None,
        title: None,
        note: None,
    };
    let mut ends = Ends::default();
    ui.label(RichText::new(w.get("signals.intro", &[])).color(DARK.faint));
    ui.add_space(8.0);
    // The list (one signal today; more to come: IDEAS.md).
    // One row per signal: its name on the left, what goes beside it on the right.
    for s in AppSignal::ALL {
        ui.horizontal(|ui| {
            let edited = (view.signals.iter()).any(|l| l.signal == s && !l.default);
            let state = if edited {
                w.get("signals.edited", &[])
            } else {
                w.get("signals.default", &[])
            };
            let text = format!("{} · {state}", name(w, s));
            if ui.selectable_label(o.signal == s, text).clicked() && o.signal != s {
                o.st.stop(&mut o.pending);
                o.signal = s;
                o.lines = lines_of(view, s);
                o.sent = o.lines.clone();
                o.st = LedEditState::default();
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                beside(ui, s)
            });
        });
    }
    ui.add_space(4.0);
    let about = match o.signal {
        AppSignal::InputsHeld => w.get("signals.inputs_held_hint", &[("key", hold_key)]),
    };
    ui.label(RichText::new(about).color(DARK.muted));
    ui.add_space(6.0);
    let when = match o.signal {
        AppSignal::InputsHeld => w.get("signals.inputs_held_when", &[]),
    };
    editor::signal_body(ui, w, &v, &when, &mut o.lines, &mut o.st, &mut o.pending);
    ui.add_space(6.0);
    ui.label(RichText::new(w.get("signals.on_top", &[])).color(DARK.faint));
    ui.add_space(10.0);
    ui.separator();
    ui.horizontal(|ui| {
        let default = !(view.signals.iter()).any(|l| l.signal == o.signal && !l.default);
        if ui
            .add_enabled(
                !default || o.lines != o.signal.default_lines(),
                egui::Button::new(w.get("signals.reset", &[])),
            )
            .hint(w.get("signals.reset_hint", &[]))
            .clicked()
        {
            ends.reset = true;
        }
        let hint = w.get("signals.cancel_hint", &[]);
        let text = w.get("device.editor.cancel", &[]);
        // Applied as they change: the tab only offers to put them back as they were when it opened.
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let r = ui.button(text);
            if r.hint(hint).clicked() {
                ends.cancel = true;
            }
        });
    });
    ends
}

/// After the body: Reset, the lines sent once the mouse is up, Cancel putting every signal back; `closing`: the
/// editor lets go (its preview stops).
fn settle(ctx: &egui::Context, o: &mut Open, ends: &Ends, closing: bool, out: &mut Vec<Command>) {
    if ends.reset {
        o.lines = o.signal.default_lines();
        o.sent = o.lines.clone();
        o.pending.push(Command::SetSignal {
            signal: o.signal,
            lines: None,
        });
    }
    // Sent once the mouse is up (a drag, a wait's value), as the action editor's.
    let held = ctx.input(|i| i.pointer.any_down());
    if !ends.cancel && o.lines != o.sent && (!held || closing) {
        o.sent = o.lines.clone();
        o.pending.push(Command::SetSignal {
            signal: o.signal,
            lines: Some(o.lines.clone()),
        });
    }
    if ends.cancel {
        for (signal, lines) in o.start.clone() {
            o.pending.push(Command::SetSignal { signal, lines });
        }
    }
    if closing {
        o.st.stop(&mut o.pending);
    }
    out.append(&mut o.pending);
}

/// The overlay's App signals tab: the same editor, in place. Opens on the first signal; the
/// changes apply as they're made; Cancel puts every signal back as it was when the tab opened. `beside`: drawn in a
/// signal's row after its name (Inputs held: its key combination).
pub fn tab(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    hold_key: &str,
    ui_state: &mut SignalsUi,
    beside: &mut dyn FnMut(&mut egui::Ui, AppSignal),
    out: &mut Vec<Command>,
) {
    if ui_state.open.is_none() {
        ui_state.open(view, AppSignal::InputsHeld);
    }
    let Some(o) = &mut ui_state.open else {
        return;
    };
    let ends = ui
        .horizontal(|ui| {
            // Centered in the tab, the editor's width.
            ui.add_space(((ui.available_width() - editor::WIDTH) / 2.0).max(0.0));
            ui.vertical(|ui| {
                ui.set_width(editor::WIDTH);
                body(ui, w, view, hold_key, o, beside)
            })
            .inner
        })
        .inner;
    // Cancel ends this editing: its preview stops too.
    settle(ui.ctx(), o, &ends, ends.cancel, out);
    if ends.cancel {
        // Back as when the tab opened: start again from there.
        ui_state.open = None;
    }
}
