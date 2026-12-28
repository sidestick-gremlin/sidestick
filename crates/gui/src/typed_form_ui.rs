//! The "+ Add…" form drawn (IDEAS.md "Type a name" point 8; `docs/gui/typed-name-form.html`): a floating card as the zone
//! panel, its state and words in [`crate::typed_form`]. And the bin's question.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, RichText, Stroke, Vec2,
};
use sidestick_core::game::addon::AddonState;
use sidestick_core::level::Level;

use crate::i18n::Words;
use crate::model::{Command, GameName, LiveInputs, TypedView};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};
use crate::typed_form::{self as tf, Form, ReadsAs};

/// The form's width, roomy.
const WIDTH: f32 = 500.0;
/// The labels' column.
const LABEL: f32 = 80.0;

/// What the form needs from the window besides the view: the running state of its add-on (None: Off or not running) and
/// what it says now (the trial's answer).
pub struct Around<'a> {
    /// The view's game inputs: the add-on's own names (a name taken).
    pub games: &'a [crate::model::GameLine],
    pub state: Option<&'a AddonState>,
    pub live: &'a LiveInputs,
    /// The engine is On: a name is asked of the game only then.
    pub on: bool,
}

/// The form, while open. Returns false once closed (Cancel, Escape, its Add or Save done); its name is forgotten by the
/// add-on then.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    typed: &TypedView,
    form: &mut Form,
    around: &Around,
    ask: &mut u32,
    out: &mut Vec<Command>,
) -> bool {
    let device = form.device;
    // Its Add or Save went: closed; refused: said, the form stays.
    let mut close = form.outcome(typed.outcome.as_ref());
    // Escape: a field's first (its text back), a second closes.
    // The catalogue's list open: Escape closes it first, the name kept as typed.
    let list_escaped = form.listing && ctx.input(|i| i.key_pressed(egui::Key::Escape));
    if list_escaped {
        form.listing = false;
    } else {
        close |= theme::escape_closes(ctx);
    }
    let game = typed.game.as_str();
    let now_time = ctx.input(|i| i.time);
    let now = around
        .live
        .games
        .get(&device)
        .and_then(|g| g.trial.as_ref());
    let trial_now = form.now(now);
    let (running, quiet) = match around.state {
        Some(AddonState::Connected { quiet }) => (true, *quiet),
        _ => (false, None),
    };
    let running = running && around.on;
    // A name the add-on has: its own keys, the user's others on this PC.
    let own: Vec<&str> = (around.games.iter())
        .filter(|g| g.input.device == device && !g.yours)
        .map(|g| match &g.name {
            GameName::Value(k) | GameName::Number(k) | GameName::State { state: k, .. } => {
                k.as_str()
            }
        })
        .collect();
    let taken =
        |n: &str| own.contains(&n) || (typed.names.iter()).any(|t| t.here && t.def.name == n);
    let checked = form.check(taken);
    let mut send = false;
    let mut left = false;
    let mut typed_now = false;
    let mut name_typed = false;
    let mut name_rect = None;
    // The shade under it: a click beside it does nothing (a form: DESIGN.md "Dialogs and the keys").
    let screen = ctx.content_rect();
    egui::Area::new(egui::Id::unique("typed-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (r, _) = ui.allocate_exact_size(screen.size(), egui::Sense::click());
            ui.painter()
                .rect_filled(r, 0.0, Color32::from_black_alpha(140));
        });
    egui::Area::new(egui::Id::unique("typed-form"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .default_pos(screen.center())
        .movable(true)
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(WIDTH - 36.0);
                    ui.spacing_mut().item_spacing.y = 8.0;
                    // The context: what it is, and when editing which profiles a rename follows in.
                    let title = match &form.old {
                        Some(old) => w.get("typed_form.title_edit", &[("name", old)]),
                        None => w.get("typed_form.title_add", &[]),
                    };
                    ui.label(RichText::new(title).color(DARK.text));
                    let read_by = (form.old.as_ref())
                        .and_then(|old| typed.names.iter().find(|t| t.def.name == *old))
                        .and_then(|t| tf::read_by_words(w, &t.read_by));
                    let context =
                        read_by.unwrap_or_else(|| w.get("typed_form.context", &[("game", game)]));
                    ui.label(RichText::new(context).color(DARK.muted));
                    ui.add_space(4.0);
                    // The name, and what the game says of it.
                    let example = typed.form.example.as_ref();
                    let hint = match example {
                        Some(e) => w.get("typed_form.name_example", &[("example", e)]),
                        None => w.get("typed_form.name_neutral", &[]),
                    };
                    let line = tf::trial_line(form, running, quiet, trial_now);
                    row(ui, &w.get("typed_form.name", &[]), |ui| {
                        let r = field(ui, &mut form.name, 320.0, &hint, form.focus, !list_escaped);
                        form.focus = false;
                        name_typed |= r.changed();
                        // Empty, the list browses the categories as the field takes the focus; a name already
                        // there (the pen) opens it only at a key.
                        if r.gained_focus()
                            && typed.catalogue.is_some()
                            && form.name.trim().is_empty()
                        {
                            form.listing = true;
                        }
                        name_rect = Some(r.rect);
                        // Left for a click in the list: not asked of the game (the pick is, after it).
                        left |= r.lost_focus() && !form.listing;
                    });
                    let (said, orange) = tf::trial_words(w, game, &line);
                    if !said.is_empty() {
                        row(ui, "", |ui| {
                            let color = if orange {
                                theme::level(Level::Orange)
                            } else {
                                DARK.muted
                            };
                            ui.label(RichText::new(said).color(color));
                        });
                    }
                    if form.numbered {
                        row(ui, "", |ui| {
                            ui.add(
                                egui::Label::new(
                                    RichText::new(w.get("typed_form.numbered", &[]))
                                        .color(DARK.faint),
                                )
                                .wrap(),
                            );
                        });
                    }
                    if let Some(hint) = tf::unchecked_hint(&typed.form, &form.name, &line) {
                        row(ui, "", |ui| {
                            ui.add(egui::Label::new(RichText::new(hint).color(DARK.faint)).wrap());
                        });
                    }
                    // "Reads as", picked.
                    {
                        let options = [
                            w.get("typed_form.number", &[]),
                            w.get("typed_form.values", &[]),
                            w.get("typed_form.range", &[]),
                        ];
                        let at = match form.reads {
                            ReadsAs::Number => 0,
                            ReadsAs::Values => 1,
                            ReadsAs::Range => 2,
                        };
                        row(ui, &w.get("typed_form.reads_as", &[]), |ui| {
                            if let Some(i) = theme::segmented(ui, &options, at) {
                                form.reads = [ReadsAs::Number, ReadsAs::Values, ReadsAs::Range][i];
                                form.touched();
                            }
                        });
                        let kind_hint = match form.reads {
                            ReadsAs::Number => "typed_form.number_hint",
                            ReadsAs::Values => "typed_form.values_hint",
                            ReadsAs::Range => "typed_form.range_hint",
                        };
                        row(ui, "", |ui| {
                            ui.label(RichText::new(w.get(kind_hint, &[])).color(DARK.faint));
                        });
                        match form.reads {
                            ReadsAs::Number => {}
                            ReadsAs::Range => {
                                for (label, text) in [
                                    ("typed_form.min", &mut form.min),
                                    ("typed_form.max", &mut form.max),
                                ] {
                                    let mut changed = false;
                                    row(ui, &w.get(label, &[]), |ui| {
                                        changed = field(ui, text, 100.0, "", false, true).changed();
                                    });
                                    if changed {
                                        form.refused = None;
                                    }
                                }
                            }
                            ReadsAs::Values => values(ui, w, form, trial_now, running),
                        }
                    }
                    // The result line: what it makes, or the first thing wrong (orange).
                    let (result, flagged) = match (&form.refused, &checked) {
                        (Some(r), _) => {
                            (tf::refusal_words(w, game, &typed.form, &form.name, r), true)
                        }
                        (None, Err(problems)) => (
                            (problems.first())
                                .map(|p| tf::problem_words(w, game, &typed.form, &form.name, p))
                                .unwrap_or_default(),
                            true,
                        ),
                        (None, Ok(def)) => (result_words(w, def), false),
                    };
                    Frame::new()
                        .fill(DARK.panel)
                        .corner_radius(CornerRadius::same(RADIUS))
                        .inner_margin(Margin::symmetric(10, 6))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            let color = if flagged {
                                theme::level(Level::Orange)
                            } else {
                                DARK.muted
                            };
                            ui.add(egui::Label::new(RichText::new(result).color(color)).wrap());
                        });
                    // Advanced: the unit, hidden by default (point 2); a command has none.
                    if form.advanced {
                        let hint = (typed.form.unit_hint.clone())
                            .unwrap_or_else(|| w.get("typed_form.unit_neutral", &[]));
                        row(ui, &w.get("typed_form.unit", &[]), |ui| {
                            let r = field(ui, &mut form.unit, 200.0, &hint, false, true);
                            typed_now |= r.changed();
                            left |= r.lost_focus();
                        });
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        let advanced = ui.add(
                            egui::Button::new(w.get("typed_form.advanced", &[]))
                                .selected(form.advanced),
                        );
                        if advanced.clicked() {
                            form.advanced = !form.advanced;
                        }
                        // The main button first, Cancel last on the right.
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button(w.get("typed_form.cancel", &[])).clicked() {
                                close = true;
                            }
                            let main = if form.old.is_some() {
                                "typed_form.save"
                            } else {
                                "typed_form.add_button"
                            };
                            let go = checked.is_ok() && form.waiting.is_none();
                            if ui
                                .add_enabled(go, egui::Button::new(w.get(main, &[])))
                                .clicked()
                            {
                                send = true;
                            }
                        });
                    });
                });
        });
    if name_typed {
        form.typed_by_hand(now_time, typed.catalogue.as_deref());
    }
    // Enter while the list is open closes it; the next one adds (never a half-typed name added by a key meant for the
    // list).
    let enter = ctx.input(|i| i.key_pressed(egui::Key::Enter));
    let enter_closed_list = enter && form.listing;
    if enter_closed_list {
        form.listing = false;
    }
    // The catalogue's list under the name (point 3), over the rest of the form.
    if let (true, Some(catalogue), Some(at)) = (form.listing, typed.catalogue.as_deref(), name_rect)
    {
        listing(ctx, w, game, catalogue, form, at, now_time, out);
    }
    if typed_now {
        form.typed_name(now_time);
    }
    // Enter is Add when Add can go.
    if enter && !enter_closed_list && form.enter_adds(checked.is_ok()) {
        send = true;
    }
    if send && let Ok(def) = checked {
        *ask += 1;
        form.sent(*ask);
        out.push(Command::TypedPut {
            device,
            ask: *ask,
            old: form.old.clone(),
            def,
            words: form.words(),
        });
    }
    // The name asked of the game while On, after a pause or the field left; while it waits, a frame at its end.
    if around.on {
        if let Some(def) = form.trial_due(now_time, left) {
            out.push(Command::TypedTry { device, def });
        } else if form.trial_waits() {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(tf::PAUSE));
        }
    }
    if close {
        if let Some(def) = form.closing() {
            out.push(Command::TypedTry { device, def });
        }
        return false;
    }
    true
}

/// The catalogue list's height, scrolled past it.
const LIST_HEIGHT: f32 = 340.0;

/// The catalogue's list under the name field at `at` (point 3): the categories to browse while the name is empty, what
/// it finds while typed; each name with its unit and category, an ⓘ to the game's page. A click elsewhere closes it.
#[allow(clippy::too_many_arguments)]
fn listing(
    ctx: &egui::Context,
    w: &Words,
    game: &str,
    catalogue: &sidestick_core::game::catalogue::Catalogue,
    form: &mut Form,
    at: egui::Rect,
    now: f64,
    out: &mut Vec<Command>,
) {
    use sidestick_core::game::catalogue::Hit;
    let width = 440.0;
    let mut pick: Option<Hit> = None;
    let mut browse: Option<Option<usize>> = None;
    let shown = form.listed(catalogue);
    let area = egui::Area::new(egui::Id::unique("typed-catalogue"))
        .order(egui::Order::Tooltip)
        .fixed_pos(at.left_bottom() + Vec2::new(0.0, 4.0))
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.panel)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::same(6))
                .show(ui, |ui| {
                    ui.set_width(width);
                    let info = |ui: &mut egui::Ui, url: String, out: &mut Vec<Command>| {
                        let r = theme::list_icon(ui, "ⓘ", DARK.muted)
                            .on_hover_text(w.get("typed_form.page", &[("game", game)]));
                        if r.clicked() {
                            out.push(Command::OpenCataloguePage(url));
                        }
                    };
                    let faint = |ui: &mut egui::Ui, text: String| {
                        ui.label(RichText::new(text).color(DARK.faint));
                    };
                    egui::ScrollArea::vertical()
                        // A real list, about twelve rows (three are too few): egui's 64 px floor
                        // is what showed, the popup offering little room to grow into.
                        .min_scrolled_height(LIST_HEIGHT)
                        .max_height(LIST_HEIGHT)
                        .auto_shrink([false, true])
                        .show(ui, |ui| match &shown {
                            tf::Listed::Categories => {
                                for (i, c) in catalogue
                                    .categories_of(sidestick_core::game::catalogue::Side::Reads)
                                {
                                    let line = theme::list_row(
                                        ui,
                                        ("cat", i),
                                        width - 12.0,
                                        false,
                                        true,
                                        |ui| {
                                            ui.label(RichText::new(&c.name).color(DARK.text));
                                            ui.with_layout(
                                                Layout::right_to_left(Align::Center),
                                                |ui| {
                                                    info(ui, catalogue.category_page(i), out);
                                                    faint(
                                                        ui,
                                                        w.count(
                                                            "typed_form.cat_names",
                                                            c.entries.len(),
                                                            &[],
                                                        ),
                                                    );
                                                },
                                            );
                                        },
                                    );
                                    if line.clicked() {
                                        browse = Some(Some(i));
                                    }
                                }
                            }
                            tf::Listed::Category(ci) => {
                                let back =
                                    theme::list_row(ui, "back", width - 12.0, false, true, |ui| {
                                        ui.label(
                                            RichText::new(w.get("typed_form.back", &[]))
                                                .color(DARK.muted),
                                        );
                                        ui.with_layout(
                                            Layout::right_to_left(Align::Center),
                                            |ui| {
                                                info(ui, catalogue.category_page(*ci), out);
                                                faint(ui, catalogue.categories[*ci].name.clone());
                                            },
                                        );
                                    });
                                if back.clicked() {
                                    browse = Some(None);
                                }
                                for ei in 0..catalogue.categories[*ci].entries.len() {
                                    let hit = Hit {
                                        category: *ci,
                                        entry: ei,
                                    };
                                    if suggestion(ui, catalogue, hit, width, false, &info, out) {
                                        pick = Some(hit);
                                    }
                                }
                            }
                            tf::Listed::Hits { hits, more } => {
                                for &hit in hits {
                                    if suggestion(ui, catalogue, hit, width, true, &info, out) {
                                        pick = Some(hit);
                                    }
                                }
                                if *more > 0 {
                                    faint(ui, w.count("typed_form.more", *more, &[]));
                                }
                            }
                            tf::Listed::NotListed => {
                                faint(ui, w.get("typed_form.not_listed", &[("game", game)]));
                            }
                        });
                });
        });
    if let Some(hit) = pick {
        form.pick(
            catalogue.entry(hit),
            now,
            &w.get("typed_form.no", &[]),
            &w.get("typed_form.yes", &[]),
        );
    } else if let Some(b) = browse {
        form.browsing = b;
    } else if ctx.input(|i| i.pointer.any_pressed())
        && let Some(p) = ctx.input(|i| i.pointer.interact_pos())
        && !area.response.rect.contains(p)
        && !at.contains(p)
    {
        // A click elsewhere: closed (the field's own click keeps it open).
        form.listing = false;
    }
}

/// One name in the catalogue's list: the name (a numbered one as `NAME:n`), its unit, its category when `category`
/// (a search's: a browsed category's names are all its own), the ⓘ. True: picked.
fn suggestion(
    ui: &mut egui::Ui,
    catalogue: &sidestick_core::game::catalogue::Catalogue,
    hit: sidestick_core::game::catalogue::Hit,
    width: f32,
    category: bool,
    info: &dyn Fn(&mut egui::Ui, String, &mut Vec<Command>),
    out: &mut Vec<Command>,
) -> bool {
    let e = catalogue.entry(hit);
    let line = theme::list_row(
        ui,
        ("name", hit.category, hit.entry),
        width - 12.0,
        false,
        true,
        |ui| {
            ui.label(RichText::new(e.shown()).color(DARK.text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                info(ui, catalogue.entry_page(hit), out);
                let mut said = e.unit.clone();
                if category {
                    said = format!("{} · {said}", catalogue.categories[hit.category].name);
                }
                ui.label(RichText::new(said).color(DARK.faint));
            });
        },
    );
    line.clicked()
}

/// A labeled row: the label in the labels' column (faint), then `add`.
fn row(ui: &mut egui::Ui, label: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.horizontal(|ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(LABEL, 18.0), egui::Sense::hover());
        ui.painter().text(
            r.left_center(),
            egui::Align2::LEFT_CENTER,
            label,
            theme::font(crate::look::TextSize::Body),
            DARK.faint,
        );
        add(ui);
    });
}

/// A text field with a faint hint in it; Escape puts back its text (as `name_field`) when `put_back` (not when it
/// closed the catalogue's list).
fn field(
    ui: &mut egui::Ui,
    text: &mut String,
    width: f32,
    hint: &str,
    focus: bool,
    put_back: bool,
) -> egui::Response {
    let r = egui::TextEdit::singleline(text)
        .desired_width(width)
        .hint_text(RichText::new(hint).color(DARK.faint))
        .show(ui)
        .response
        .response;
    if put_back {
        theme::put_back_on_escape(ui, &r, text);
    }
    if focus {
        r.request_focus();
    }
    r
}

/// The value rows: a number and its word each, a quiet ✕, "Add row ›" at the reading now while the game answers.
fn values(
    ui: &mut egui::Ui,
    w: &Words,
    form: &mut Form,
    now: Option<sidestick_core::game::link::TrialNow>,
    running: bool,
) {
    use sidestick_core::game::link::TrialNow;
    // Each heading over its own field.
    row(ui, "", |ui| {
        let (r, _) = ui.allocate_exact_size(Vec2::new(64.0, 16.0), egui::Sense::hover());
        ui.painter().text(
            r.left_center() + Vec2::new(4.0, 0.0),
            egui::Align2::LEFT_CENTER,
            w.get("typed_form.value", &[]),
            theme::font(crate::look::TextSize::Body),
            DARK.faint,
        );
        ui.add_space(4.0);
        ui.label(RichText::new(w.get("typed_form.word", &[])).color(DARK.faint));
    });
    let mut gone = None;
    let mut changed = false;
    for (i, r) in form.rows.iter_mut().enumerate() {
        row(ui, "", |ui| {
            changed |= field(ui, &mut r.at, 64.0, "", false, true).changed();
            changed |= field(ui, &mut r.word, 180.0, "", false, true).changed();
            if theme::bin(ui)
                .hint(w.get("typed_form.remove_row", &[]))
                .clicked()
            {
                gone = Some(i);
            }
        });
    }
    if let Some(i) = gone {
        form.rows.remove(i);
        changed = true;
    }
    if changed {
        form.touched();
    }
    let reading = match now {
        Some(TrialNow::Reading(x)) if running => Some(x),
        _ => None,
    };
    row(ui, "", |ui| {
        let full = form.rows.len() >= sidestick_core::game::typed::MAX_VALUES;
        let hint = if reading.is_some() {
            "typed_form.add_row_now"
        } else {
            "typed_form.add_row_off"
        };
        let b = ui.add_enabled(!full, egui::Button::new(w.get("typed_form.add_row", &[])));
        if b.hint(w.get(hint, &[])).clicked() {
            form.add_row(reading);
        }
    });
}

/// What the name makes, said in the result line.
fn result_words(w: &Words, def: &sidestick_core::game::typed::TypedName) -> String {
    use sidestick_core::game::typed::TypedKind;
    match &def.kind {
        // Never a command: those are the controls catalogue's.
        TypedKind::Plain | TypedKind::Command(_) => w.get("typed_form.result_number", &[]),
        TypedKind::Values(v) => w.count("typed_form.result_values", v.len(), &[]),
        TypedKind::Range { min, max } => w.get(
            "typed_form.result_range",
            &[
                ("min", &crate::number_zone::shown(w, *min)),
                ("max", &crate::number_zone::shown(w, *max)),
            ],
        ),
    }
}

/// The bin's question when profiles read the name (point 7): the quiet answer first. Some(true): remove it.
pub fn bin_question(ctx: &egui::Context, w: &Words, question: &str) -> Option<bool> {
    let mut answer = None;
    let open = crate::dialog::show(
        ctx,
        "typed-bin",
        theme::level(Level::Orange),
        460.0,
        crate::dialog::Kind::Question,
        |ui| {
            ui.add(egui::Label::new(RichText::new(question).color(DARK.text)).wrap());
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.button(w.get("typed_form.bin_keep", &[])).clicked() {
                        answer = Some(false);
                    }
                    if ui.button(w.get("typed_form.bin_remove", &[])).clicked() {
                        answer = Some(true);
                    }
                });
            });
            answer.is_none()
        },
    );
    if !open && answer.is_none() {
        return Some(false);
    }
    answer
}

/// What a click on the list's "Your readings" asks.
pub enum ListClick {
    /// The pen: the form on it.
    Edit(sidestick_core::game::typed::TypedName),
    /// The bin: removed, asked first when a profile reads it.
    Remove { name: String, read_by: Vec<String> },
    /// "Add it" on a profile's copy this PC lacks: added as the profile has it.
    AddIt(sidestick_core::game::typed::TypedName),
    /// The bin on a table that can't be read.
    RemoveKept(usize),
    /// "+ Add…".
    Add,
}

/// "Your readings", a faint divider under the add-on's own.
pub fn divider(ui: &mut egui::Ui, w: &Words) {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("typed_form.your_readings", &[])).color(DARK.faint));
        let (r, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 10.0), egui::Sense::hover());
        ui.painter().line_segment(
            [r.left_center() + Vec2::new(6.0, 0.0), r.right_center()],
            Stroke::new(OUTLINE * 0.5, DARK.line),
        );
    });
}

/// One of the user's names: its heading (a name with values, its words under it) or the tools on its one line (`rect`):
/// the pen and the bin, quiet; "Add it" for a profile's copy. Orange when the game doesn't know it or this PC lacks it.
pub fn name_tools(
    ui: &mut egui::Ui,
    w: &Words,
    typed: &TypedView,
    name: &str,
    unknown: bool,
    rect: Option<egui::Rect>,
) -> Option<ListClick> {
    let line = typed.names.iter().find(|t| t.def.name == name)?;
    let mut click = None;
    let mut tools = |ui: &mut egui::Ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if line.here {
                if theme::bin(ui).hint(w.get("typed_form.bin", &[])).clicked() {
                    click = Some(ListClick::Remove {
                        name: name.to_string(),
                        read_by: line.read_by.clone(),
                    });
                }
                if theme::icon(ui, theme::Icon::Pencil)
                    .hint(w.get("typed_form.pen", &[]))
                    .clicked()
                {
                    click = Some(ListClick::Edit(line.def.clone()));
                }
            } else if ui
                .small_button(w.get("typed_form.add_it", &[]))
                .hint(w.get("typed_form.add_it_hint", &[]))
                .clicked()
            {
                click = Some(ListClick::AddIt(line.def.clone()));
            }
        });
    };
    match rect {
        // On its own line, at its right.
        Some(rect) => {
            let at =
                egui::Rect::from_min_max(egui::pos2(rect.right() - 64.0, rect.top()), rect.max);
            ui.scope_builder(egui::UiBuilder::new().max_rect(at), |ui| tools(ui));
        }
        // A heading of its own.
        None => {
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).color(DARK.text));
                if let Some(tag) = tag(w, typed, line.here, unknown) {
                    ui.add(theme::Signed::new(Level::Orange, tag.0))
                        .on_hover_text(tag.1);
                }
                tools(ui);
            });
        }
    }
    click
}

/// The orange tag of one of the user's names, and its hover: the game doesn't know it, or this PC lacks it.
pub fn tag(w: &Words, typed: &TypedView, here: bool, unknown: bool) -> Option<(String, String)> {
    let game = typed.game.as_str();
    if !here {
        Some((
            w.get("typed_form.copy_line", &[]),
            w.get("typed_form.add_it_hint", &[]),
        ))
    } else if unknown {
        let said = w.get("typed_form.unknown_line", &[("game", game)]);
        Some((said.clone(), said))
    } else {
        None
    }
}

/// Under the list: the tables that can't be read (tester and dev builds: a version for everyone drops them by itself),
/// then "+ Add…", grayed at 64 names.
pub fn footer(ui: &mut egui::Ui, w: &Words, typed: &TypedView) -> Option<ListClick> {
    let mut click = None;

    for k in &typed.kept {
        ui.horizontal(|ui| {
            let text = match &k.name {
                Some(name) => w.get("typed_form.kept_named", &[("name", name)]),
                None => w.get("typed_form.kept", &[]),
            };
            ui.add(theme::Signed::new(Level::Orange, text));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::bin(ui).hint(w.get("typed_form.bin", &[])).clicked() {
                    click = Some(ListClick::RemoveKept(k.at));
                }
            });
        });
    }
    ui.add_space(4.0);
    let game = typed.game.as_str();
    let b = ui.add_enabled(!typed.full, egui::Button::new(w.get("typed_form.add", &[])));
    let b = if typed.full {
        b.disabled_hint(w.get(
            "typed_form.add_full",
            &[
                ("game", game),
                ("n", &sidestick_core::game::typed::MAX_TYPED.to_string()),
            ],
        ))
    } else {
        b.hint(w.get("typed_form.add_hint", &[("game", game)]))
    };
    if b.clicked() {
        click = Some(ListClick::Add);
    }
    click
}
