//! The unknown LED model's share (DESIGN.md "LED control", unknown devices; sketch `docs/gui/led-share.html`): the toast
//! that asks, only while Off; the dialog that shows the whole file before it goes, "Copy" or "Send by email". The
//! doctor's card asks with the same words and buttons (`doctor_window`).
//!
//! The report's dialog is the same one (DESIGN.md "The missing helpers' planning pass", "Send a report… in the
//! doctor"), with "What happened?" over the text.

use eframe::egui::{self, Align2, Margin, RichText};
use sidestick_core::level::Level;
use sidestick_core::setup::Problem;

use crate::i18n::Words;
use crate::led_share_words::Sent;
use crate::model::{Command, DoctorView, LedShare, ReportView, ShareOf};
use crate::theme::{self, DARK, HINT, Hint};

/// The share's state in the window.
#[derive(Debug, Default)]
pub(crate) struct ShareUi {
    /// The dialog, open on this model.
    pub open: Option<(u16, u16)>,
    clicks: Clicks,
    /// The toasts answered or opened this launch: never shown again until the next one.
    toasted: Vec<(u16, u16)>,
}

impl ShareUi {
    /// Opens the dialog on this model ("Help us add it…", from the toast or the doctor's card).
    pub fn open(&mut self, usb: (u16, u16)) {
        self.open = Some(usb);
        self.clicks.opened();
        self.toasted.push(usb);
    }
}

/// The models the report still asks about ("help us add it?" never answered), in its order.
fn asking(view: &DoctorView) -> Vec<(u16, u16)> {
    (view.report.results.iter())
        .flat_map(|r| match &r.outcome {
            sidestick_doctor::report::Outcome::Checked(found) => found.as_slice(),
            sidestick_doctor::report::Outcome::Waits(_) => &[],
        })
        .filter_map(|f| match &f.problem {
            Problem::LedUnknown { usb, ask: true, .. } => Some(*usb),
            _ => None,
        })
        .collect()
}

fn share(view: &DoctorView, usb: (u16, u16)) -> Option<&LedShare> {
    view.led_shares.iter().find(|s| s.usb == usb)
}

/// The toast that asks, bottom left over the others, only while Off (never while flying, as every doctor's note):
/// "No thanks" left, "Help us add it…" right (one order everywhere). Its height, for the toasts
/// over it; 0 when none shows. `quiet`: the doctor's window, first run or a dialog is up.
pub(crate) fn toast(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&DoctorView>,
    st: &mut ShareUi,
    quiet: bool,
    offset: f32,
    out: &mut Vec<Command>,
) -> f32 {
    let Some(view) = view else {
        return 0.0;
    };
    if quiet || st.open.is_some() {
        return 0.0;
    }
    let Some(usb) = (asking(view).into_iter()).find(|m| !st.toasted.contains(m)) else {
        return 0.0;
    };
    let Some(share) = share(view, usb) else {
        return 0.0;
    };
    let color = theme::level(Level::Orange);
    let area = egui::Area::new(egui::Id::unique(("led-share-toast", usb)))
        .anchor(Align2::LEFT_BOTTOM, [16.0, offset])
        .order(egui::Order::Foreground);
    let shown = area.show(ctx, |ui| {
        crate::window::notice_frame(color, DARK.card)
            .inner_margin(Margin::symmetric(12, 10))
            .show(ui, |ui| {
                ui.set_width(crate::window::TOAST_WIDTH);
                let title = w.get("setup.led_unknown.title", &[("product", &share.product)]);
                ui.add(theme::Signed::new(Level::Orange, title).wrap());
                let detail = w.get("setup.led_unknown.detail", &[("product", &share.product)]);
                ui.add(egui::Label::new(RichText::new(detail).color(DARK.text)).wrap());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button(w.get("doctor.helper.no_thanks", &[])).clicked() {
                        st.toasted.push(usb);
                        out.push(Command::LedAsked(usb.0, usb.1));
                    }
                    if theme::suggested(ui, w.get("doctor.helper.share_led", &[])).clicked() {
                        st.open(usb);
                    }
                });
            })
    });
    shown.response.rect.height() + 10.0
}

/// The dialog: "Share the details of [device]", "This is all that goes:" over the whole file, "Copy" on the left,
/// "Send by email" then Cancel ("Close" once the details went) on the right (the dialogs' one row). "Send by
/// email" puts the file on the clipboard (a `mailto:` can't carry it) and opens a new email to us; "Copy", for a webmail.
/// What each did is said once the controller sends it back: copied or not, a mail app
/// opened or none; a failed copy opens no email. Copied, the model is asked (we can't know the
/// email went).
pub(crate) fn dialog(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&DoctorView>,
    st: &mut ShareUi,
    out: &mut Vec<Command>,
) {
    let Some(usb) = st.open else {
        return;
    };
    let Some(share) = view.and_then(|v| share(v, usb)).cloned() else {
        // Unplugged meanwhile: nothing to show.
        st.open = None;
        return;
    };
    let what = ShareOf::Led(usb.0, usb.1);
    let title = w.get("led_share.title", &[("product", &share.product)]);
    let (stays, clicked) = share_dialog(
        ctx,
        w,
        "led-share",
        title,
        Some(&share.text),
        (&share).into(),
        &mut st.clicks,
        |_| {},
    );
    match clicked {
        Some(Clicked::Copy(click)) => out.push(Command::ShareCopy {
            what,
            click,
            text: share.text.clone(),
        }),
        Some(Clicked::Send(click)) => out.push(Command::SendEmail {
            what,
            click,
            subject: share.subject.clone(),
            text: share.text.clone(),
        }),
        Some(Clicked::Issue(click)) => out.push(Command::OpenIssue {
            what,
            click,
            url: crate::led_share_words::led_issue(
                &share.product,
                &sidestick_core::build::describe(),
            ),
            text: share.text.clone(),
        }),
        None => {}
    }
    if !stays {
        st.open = None;
    }
}

/// A share dialog's clicks, the LED model's and the report's alike.
#[derive(Debug, Default)]
pub(crate) struct Clicks {
    /// "Copy" clicked: its number (counted over the launch), "Copied" or why not beside it once its outcome is back.
    copied: Option<u32>,
    /// "Send by email" clicked: its number, the note showing once its outcome is back.
    sent: Option<u32>,
    /// The clicks on "Copy" and "Send by email" this launch.
    clicks: u32,
    /// The details went (an outcome said copied) since the dialog opened: "Close".
    went: bool,
}

impl Clicks {
    /// A dialog opening: nothing said yet (the clicks go on counting, so an older outcome is never taken for a new one).
    fn opened(&mut self) {
        self.copied = None;
        self.sent = None;
        self.went = false;
    }
}

/// What a share dialog's buttons asked for, with the click's number.
enum Clicked {
    Copy(u32),
    Send(u32),
    Issue(u32),
}

/// The share dialog itself (the LED model's, the report's): its title, `top` (the report's "What happened?"), "This is
/// all that goes:" over `text` (`None`: still being gathered, the buttons grayed), the note once "Send by email" is
/// back, then "Copy" and "Copied" left, "Send by email" and Cancel / Close right. Whether it stays open, and what was
/// clicked.
#[allow(clippy::too_many_arguments)]
fn share_dialog(
    ctx: &egui::Context,
    w: &Words,
    id: &str,
    title: String,
    text: Option<&str>,
    sent: Sent,
    st: &mut Clicks,
    top: impl FnOnce(&mut egui::Ui),
) -> (bool, Option<Clicked>) {
    let width = (ctx.content_rect().width() - 64.0).clamp(420.0, 640.0);
    let note = crate::led_share_words::sent_note(w, sent, st.sent);
    let beside = crate::led_share_words::copy_note(w, sent, st.copied);
    st.went |= crate::led_share_words::went(sent, st.copied, st.sent);
    let dismiss = crate::led_share_words::dismiss(w, st.went);
    let mut clicked = None;
    let stays = crate::dialog::show(ctx, id, HINT, width, crate::dialog::Kind::Form, |ui| {
        crate::dialog::title(ui, title);
        ui.add_space(6.0);
        top(ui);
        crate::dialog::text(ui, w.get("led_share.all_that_goes", &[]));
        ui.add_space(4.0);
        egui::Frame::new()
            .fill(DARK.panel)
            .stroke(egui::Stroke::new(theme::OUTLINE, DARK.line))
            .corner_radius(egui::CornerRadius::same(theme::RADIUS))
            .inner_margin(Margin::symmetric(10, 8))
            .show(ui, |ui| {
                egui::ScrollArea::vertical()
                    .id_salt((id, "all-that-goes"))
                    .max_height((ctx.content_rect().height() * 0.45).max(160.0))
                    .auto_shrink([false, true])
                    .show(ui, |ui| match text {
                        Some(text) => {
                            // Wrapped at the dialog's width: a long log line never widens it past the window.
                            ui.set_max_width(ui.available_width());
                            ui.add(egui::Label::new(RichText::new(text).monospace()).wrap());
                        }
                        None => {
                            let gathering = w.get("report.gathering", &[]);
                            ui.label(RichText::new(gathering).color(DARK.muted));
                        }
                    });
            });
        if let Some((note, opened)) = note {
            // No email opened: orange.
            let edge = match opened {
                true => HINT,
                false => theme::level(Level::Orange),
            };
            ui.add_space(8.0);
            egui::Frame::new()
                .stroke(egui::Stroke::new(theme::OUTLINE, edge))
                .corner_radius(egui::CornerRadius::same(theme::RADIUS))
                .inner_margin(Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.add(egui::Label::new(RichText::new(note)).wrap());
                });
        }
        ui.add_space(10.0);
        let mut keep = true;
        ui.horizontal(|ui| {
            let ready = text.is_some();
            if ui
                .add_enabled(ready, egui::Button::new(w.get("led_share.copy", &[])))
                .clicked()
            {
                st.clicks += 1;
                st.copied = Some(st.clicks);
                clicked = Some(Clicked::Copy(st.clicks));
            }
            if let Some((said, ok)) = &beside {
                let color = match ok {
                    true => DARK.muted,
                    false => theme::level(Level::Orange),
                };
                ui.label(RichText::new(said).color(color));
            }
            let ((), cancel) = crate::dialog::buttons(ui, dismiss, |ui| {
                // For GitHub users, beside the email (DESIGN.md "Releases and reporting", Reporting, point 7): email stays the
                // suggested one, it works for everyone.
                let issue = ui
                    .add_enabled(ready, egui::Button::new(w.get("led_share.issue", &[])))
                    .on_hover_text(w.get("led_share.issue_hint", &[]));
                if issue.clicked() {
                    st.clicks += 1;
                    st.sent = Some(st.clicks);
                    clicked = Some(Clicked::Issue(st.clicks));
                }
                let send = ui.add_enabled_ui(ready, |ui| {
                    theme::suggested(ui, w.get("led_share.send", &[])).clicked()
                });
                if send.inner {
                    st.clicks += 1;
                    st.sent = Some(st.clicks);
                    clicked = Some(Clicked::Send(st.clicks));
                }
            });
            if cancel {
                keep = false;
            }
        });
        keep
    });
    (stays, clicked)
}

/// The report's state in the window (DESIGN.md "The missing helpers' planning pass", "Send a report… in the doctor").
#[derive(Debug, Default)]
pub(crate) struct ReportUi {
    /// The dialog, open: its opening's number (the snapshot answering it is shown, an older one isn't).
    open: Option<u32>,
    /// The openings this launch.
    openings: u32,
    /// "What happened? (any language)": kept while the dialog is open, emptied at the next opening.
    note: String,
    clicks: Clicks,
}

impl ReportUi {
    /// Opens the dialog (the doctor's foot, the crash's card, the header's "Report a problem"): the controller gathers
    /// its snapshot now (`crash`: from the crash's card, the subject says so).
    pub fn open(&mut self, crash: bool, out: &mut Vec<Command>) {
        self.openings += 1;
        self.open = Some(self.openings);
        self.note.clear();
        self.clicks.opened();
        out.push(Command::ReportOpen {
            opened: self.openings,
            crash,
        });
    }
}

/// The report's dialog: the share's, "What happened? (any language)" over "This is all that goes:" (the whole text,
/// the user's words in it as they type). Its snapshot is gathered when it opens: "Gathering…" until it's back.
pub(crate) fn report_dialog(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&ReportView>,
    st: &mut ReportUi,
    out: &mut Vec<Command>,
) {
    let Some(opened) = st.open else {
        return;
    };
    let view = view.filter(|v| v.opened == opened);
    let sent = match view {
        Some(v) => v.into(),
        None => Sent {
            copy: None,
            send: None,
            to: "",
        },
    };
    // The text as it stood when drawn: what a click this frame sends is what the box showed.
    let text = view.map(|v| crate::report_words::compose(&st.note, &v.body));
    let subject = view.map(|v| crate::report_words::subject(&v.subject, &v.short, &st.note));
    let note = &mut st.note;
    let (stays, clicked) = share_dialog(
        ctx,
        w,
        "report",
        w.get("report.title", &[]),
        text.as_deref(),
        sent,
        &mut st.clicks,
        |ui| {
            crate::dialog::text(ui, w.get("report.what_happened", &[]));
            ui.add_space(4.0);
            ui.add(
                egui::TextEdit::multiline(note)
                    .desired_rows(3)
                    .desired_width(f32::INFINITY),
            );
            ui.add_space(8.0);
        },
    );
    if let (Some(text), Some(subject)) = (text, subject) {
        match clicked {
            Some(Clicked::Copy(click)) => out.push(Command::ShareCopy {
                what: ShareOf::Report,
                click,
                text,
            }),
            Some(Clicked::Send(click)) => out.push(Command::SendEmail {
                what: ShareOf::Report,
                click,
                subject,
                text,
            }),
            Some(Clicked::Issue(click)) => out.push(Command::OpenIssue {
                what: ShareOf::Report,
                click,
                url: crate::led_share_words::report_issue(
                    &view.map(|v| v.subject.clone()).unwrap_or_default(),
                    &sidestick_core::build::describe(),
                ),
                text,
            }),
            None => {}
        }
    }
    if !stays {
        st.open = None;
    }
}

/// The report's button where it isn't on a card: a beetle, its hover saying what it does (the
/// doctor's footer; drawn, as the font's bug is a caterpillar).
pub(crate) fn bug_button(ui: &mut egui::Ui, w: &Words, height: f32) -> egui::Response {
    let b = egui::Button::new("").min_size(egui::vec2(height, height));
    let response = ui.add(b).hint(w.get("report.button_hint", &[]));
    let look = ui.style().interact(&response);
    let icon =
        egui::Rect::from_center_size(response.rect.center(), egui::Vec2::splat(height * 0.8));
    // In the hints' sky blue.
    beetle(ui.painter(), icon, HINT, look.weak_bg_fill);
    response
}

/// A beetle seen from above, in `rect` (square): a round head, the shell split down the middle, six legs and two
/// antennae. `gap`: the color under it, for the lines between head, shell and halves.
pub(crate) fn beetle(
    painter: &egui::Painter,
    rect: egui::Rect,
    color: egui::Color32,
    gap: egui::Color32,
) {
    let s = rect.width();
    let at = |x: f32, y: f32| rect.min + egui::vec2(x * s, y * s);
    let line = egui::Stroke::new((s * 0.07).max(1.0), color);
    // The legs and antennae first, the body over their inner ends.
    for side in [-1.0_f32, 1.0] {
        let x = |dx: f32| 0.5 + side * dx;
        let legs = [
            [at(x(0.16), 0.50), at(x(0.30), 0.44), at(x(0.32), 0.34)],
            [at(x(0.16), 0.64), at(x(0.36), 0.64), at(x(0.36), 0.64)],
            [at(x(0.16), 0.78), at(x(0.30), 0.84), at(x(0.32), 0.94)],
        ];
        for leg in legs {
            painter.add(egui::Shape::line(leg.to_vec(), line));
        }
        painter.line_segment([at(x(0.06), 0.26), at(x(0.12), 0.14)], line);
        painter.circle_filled(at(x(0.13), 0.12), s * 0.05, color);
    }
    painter.circle_filled(at(0.5, 0.36), s * 0.15, color);
    painter.add(egui::Shape::ellipse_filled(
        at(0.5, 0.66),
        egui::vec2(s * 0.24, s * 0.29),
        color,
    ));
    let split = egui::Stroke::new((s * 0.05).max(1.0), gap);
    painter.line_segment([at(0.27, 0.42), at(0.73, 0.42)], split);
    painter.line_segment([at(0.5, 0.42), at(0.5, 0.95)], split);
}
