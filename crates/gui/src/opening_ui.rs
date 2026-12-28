//! The opening words' screen (DESIGN.md "The doctor" point 9, step 4, the onboarding, 1; its logic: `opening.rs`).
//! Shown by itself: the whole window, before anything else (the launch's scan runs behind it). From the title
//! bar's version: the same card over the darkened GUI.

use std::sync::atomic::{AtomicBool, Ordering};

use eframe::egui::{self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use crate::i18n::Words;
use crate::look::TextSize;
use crate::opening::{self, Tab};
use crate::theme::SizedText;
use crate::theme::{self, DARK, OUTLINE, RADIUS};

/// Shown by itself already this launch: a window back from the tray doesn't show it again (the setting is saved by
/// then, but this window was handed the settings of the launch).
static SHOWN_BY_ITSELF: AtomicBool = AtomicBool::new(false);

#[derive(Debug)]
pub(crate) struct OpeningUi {
    tabs: [Tab; 2],
    tab: Tab,
    /// Shown by itself at the launch (the whole window, "Continue"), not from About (a card, "Close").
    by_itself: bool,
    /// The guide is beside the exe: the screen shows "The guide" (set by the window each frame).
    pub(crate) guide: bool,
    /// "The guide" clicked: the window sends it on.
    pub(crate) open_guide: bool,
}

impl OpeningUi {
    /// At the launch: due when the version wasn't seen yet (`opening::due`), once per launch.
    pub(crate) fn at_launch(last_seen: Option<&str>) -> Option<Self> {
        let tabs = opening::due(last_seen, &opening::version())?;
        if SHOWN_BY_ITSELF.swap(true, Ordering::Relaxed) {
            return None;
        }
        Some(Self {
            tabs,
            tab: tabs[0],
            by_itself: true,
            guide: false,
            open_guide: false,
        })
    }

    /// From the title bar's version.
    pub(crate) fn about() -> Self {
        Self {
            tabs: opening::ABOUT,
            tab: opening::ABOUT[0],
            by_itself: false,
            guide: false,
            open_guide: false,
        }
    }

    /// From our own title bar's version: what's new first.
    pub(crate) fn whats_new() -> Self {
        Self {
            tab: Tab::WhatsNew,
            ..Self::about()
        }
    }

    pub(crate) fn by_itself(&self) -> bool {
        self.by_itself
    }
}

/// The card's width: roomy, never wider than the window allows (under ~470 px, the window's width less the margins,
/// not 420).
fn width(ctx: &egui::Context) -> f32 {
    let room = (ctx.content_rect().width() - 48.0).max(200.0);
    room.clamp(420.0_f32.min(room), 680.0)
}

/// Shown by itself: the whole window. True once "Continue" was clicked (the caller saves the version seen).
pub(crate) fn full(ui: &mut egui::Ui, w: &Words, o: &mut OpeningUi) -> bool {
    let rect = ui.ctx().content_rect();
    ui.painter().rect_filled(rect, 0.0, DARK.bg);
    let mut done = false;
    let width = width(ui.ctx());
    egui::Area::new(egui::Id::unique("opening"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(rect.center())
        .show(ui.ctx(), |ui| {
            done = card(ui, w, o, width);
        });
    done
}

/// From About: the card over the darkened GUI. True once closed (its button, Escape or a click beside it).
pub(crate) fn over(ctx: &egui::Context, w: &Words, o: &mut OpeningUi) -> bool {
    let width = width(ctx);
    let shown = egui::Modal::new(egui::Id::unique("opening-about"))
        .frame(Frame::NONE)
        .backdrop_color(Color32::from_black_alpha(140))
        .show(ctx, |ui| card(ui, w, o, width));
    let escape = shown.is_top_modal
        && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    shown.inner || escape || shown.backdrop_response.clicked()
}

/// A paragraph of the disclaimer: its lead ("What it does:") sky blue, the rest white; one without a lead (the
/// thanks) gray.
fn paragraph(ui: &mut egui::Ui, text: &str) {
    let font = crate::theme::font(TextSize::Heading);
    let mut job = egui::text::LayoutJob::default();
    let mut add = |s: &str, color: Color32| {
        job.append(s, 0.0, egui::TextFormat::simple(font.clone(), color));
    };
    match text.split_once(':') {
        Some((lead, rest)) => {
            add(&format!("{lead}:"), theme::HINT);
            add(rest, DARK.text);
        }
        None => add(text, DARK.muted),
    }
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

/// A change log (SideStick's `CHANGELOG.md`, built in, or an add-on's): its headings, paragraphs and bullets, bold words in the hint's color as
/// the disclaimer's leads. English only for now (its French draft comes with the guide's).
pub(crate) fn change_log(ui: &mut egui::Ui, text: &str) {
    use crate::changelog::{Block, Span};
    for block in crate::changelog::blocks(text) {
        let (spans, size, indent, base) = match &block {
            Block::Heading(2, s) => (s, TextSize::Title, 0.0, DARK.text),
            Block::Heading(_, s) => (s, TextSize::Heading, 0.0, theme::HINT),
            Block::Paragraph(s) => (s, TextSize::Heading, 0.0, DARK.muted),
            Block::Bullet(depth, s) => (
                s,
                TextSize::Heading,
                14.0 + 18.0 * f32::from(*depth),
                DARK.text,
            ),
        };
        let font = crate::theme::font(size);
        let mut job = egui::text::LayoutJob::default();
        if matches!(block, Block::Bullet(..)) {
            job.append(
                "•  ",
                0.0,
                egui::TextFormat::simple(font.clone(), DARK.muted),
            );
        }
        for span in spans {
            let (text, format) = match span {
                Span::Plain(t) => (t, egui::TextFormat::simple(font.clone(), base)),
                Span::Bold(t) => (t, egui::TextFormat::simple(font.clone(), theme::HINT)),
                // The text's own font, in gray: egui lines pieces up by their boxes, not their baseline, so a monospace
                // font sits off the line whatever its alignment.
                Span::Code(t) => (t, egui::TextFormat::simple(font.clone(), DARK.muted)),
            };
            job.append(text, 0.0, format);
        }
        // The card's width, measured before the row: a row's own room has no end, the text would never wrap.
        job.wrap.max_width = (ui.available_width() - indent).max(100.0);
        ui.horizontal_top(|ui| {
            ui.add_space(indent);
            ui.add(egui::Label::new(job).wrap());
        });
    }
}

/// The card: the title and the language on top, the two tabs, the text, the version and the button.
fn card(ui: &mut egui::Ui, w: &Words, o: &mut OpeningUi, width: f32) -> bool {
    let mut done = false;
    Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE, DARK.muted))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(28, 22))
        .show(ui, |ui| {
            ui.set_width(width - 56.0);
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(w.get("opening.title", &[]))
                        .sized(TextSize::Title)
                        .strong(),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // Each language named in its own words; picked, the window follows at its next frame (and saves it).
                    let now = crate::i18n::language();
                    egui::ComboBox::from_id_salt("opening-language")
                        .selected_text(w.get("language.name", &[]))
                        .show_ui(ui, |ui| {
                            for l in crate::i18n::Language::ALL {
                                let name = l.words().get("language.name", &[]);
                                if ui.selectable_label(l == now, name).clicked() && l != now {
                                    crate::i18n::set_language(l);
                                }
                            }
                        });
                    ui.label(RichText::new(w.get("opening.language", &[])).color(DARK.muted));
                });
            });
            // A sky blue line under the title (the three main colors, sky blue, white, gray).
            ui.add_space(6.0);
            let (line, _) = ui.allocate_exact_size(egui::vec2(64.0, 3.0), egui::Sense::hover());
            ui.painter().rect_filled(line, 2.0, theme::HINT);
            ui.add_space(14.0);
            // The two tabs, in this showing's order: the open one sky blue and underlined, the other gray.
            ui.horizontal(|ui| {
                for (i, tab) in o.tabs.into_iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("·").color(DARK.faint));
                    }
                    let open = o.tab == tab;
                    let color = if open { theme::HINT } else { DARK.muted };
                    let text = RichText::new(w.get(&format!("opening.{}.tab", tab.key()), &[]))
                        .sized(TextSize::Heading)
                        .color(color);
                    let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                    if open {
                        let under = egui::Rect::from_min_max(
                            r.rect.left_bottom() + egui::vec2(0.0, 2.0),
                            r.rect.right_bottom() + egui::vec2(0.0, 4.0),
                        );
                        ui.painter().rect_filled(under, 1.0, theme::HINT);
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        o.tab = tab;
                    }
                }
            });
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            let room = (ui.ctx().content_rect().height() - 260.0).clamp(200.0, 460.0);
            egui::ScrollArea::vertical()
                .max_height(room)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 12.0;
                    match o.tab {
                        Tab::Disclaimer => {
                            for part in opening::disclaimer(sidestick_core::build::VERSION) {
                                let text = w.get(&format!("opening.disclaimer.{part}"), &[]);
                                paragraph(ui, &text);
                            }
                            ui.add_space(4.0);
                            levels_legend(ui, w);
                        }
                        Tab::WhatsNew => change_log(ui, crate::changelog::TEXT),
                    }
                });
            ui.add_space(12.0);
            ui.separator();
            ui.horizontal(|ui| {
                let version = w.get(
                    "opening.version",
                    &[("version", &sidestick_core::build::describe())],
                );
                ui.label(RichText::new(version).color(DARK.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let clicked = match o.by_itself {
                        true => theme::suggested(ui, w.get("opening.continue", &[])).clicked(),
                        false => ui.button(w.get("opening.close", &[])).clicked(),
                    };
                    done |= clicked;
                    // The guide's home in the browser, at the launch and from About, beside Continue / Close ("?" stays the
                    // tutorials).
                    if o.guide {
                        let guide = ui
                            .button(w.get("opening.guide", &[]))
                            .on_hover_text(w.get("opening.guide_hint", &[]));
                        o.open_guide |= guide.clicked();
                    }
                });
            });
        });
    done
}

/// The levels' legend (DESIGN.md "Onboarding made strict"; the style guide's piece "The levels' legend"): every level,
/// the problems first, each with its sign, its name in its color, its meaning muted. Right after the opening words, and
/// at the top of the doctor on first run.
pub(crate) fn levels_legend(ui: &mut egui::Ui, w: &Words) {
    use sidestick_core::level::Level;
    ui.label(RichText::new(w.get("legend.title", &[])).strong());
    egui::Grid::new(ui.next_auto_id())
        .num_columns(3)
        .spacing([10.0, 6.0])
        .show(ui, |ui| {
            for (l, key) in [
                (Level::Red, "red"),
                (Level::Orange, "orange"),
                (Level::Yellow, "yellow"),
                (Level::Blue, "blue"),
                (Level::Gray, "gray"),
                (Level::Green, "green"),
            ] {
                theme::sign_px(ui, &crate::look::sign(l), theme::level(l), 17.0);
                ui.label(
                    RichText::new(w.get(&format!("legend.{key}.name"), &[]))
                        .color(theme::level(l))
                        .strong(),
                );
                ui.label(
                    RichText::new(w.get(&format!("legend.{key}.means"), &[])).color(DARK.muted),
                );
                ui.end_row();
            }
        });
}
