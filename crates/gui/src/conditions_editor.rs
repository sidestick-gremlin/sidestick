//! The conditions editor (task K; DESIGN.md "GUI", the stack editor, point 5; sketches `docs/gui/conditions-where.html`,
//! `docs/gui/conditions-editor.html`): one editor at every level (a whole input, a zone, an action), centered over the
//! darkened GUI. ALL / ANY once there are two rows; one row per condition with its live state; "+ Condition" (a menu
//! by device) or Ctrl + press an input; "Now: …" at the bottom beside Done. Its logic lives in
//! [`crate::condition_form`]; nothing is sent before Done.

use eframe::egui::{
    self, Align, CornerRadius, Frame, Layout, Margin, RichText, Sense, Stroke, Vec2,
};
use sidestick_core::condition::{Conditions, HatDirection, Test};
use sidestick_core::input::{Control, InputRef};
use sidestick_core::level::Level;

use sidestick_core::profile::LedLine;

use crate::condition_form::{self, ConditionForm};
use crate::describe;
use crate::i18n::Words;
use crate::led_action_editor::{LedEditState, LedView};
use crate::model::{Command, DeviceView, LiveInputs};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};

/// Wide enough for a row with a device's name and its input (460 cuts them).
const WIDTH: f32 = 540.0;

/// What a row picked.
enum RowEdit {
    Not(usize),
    Turn(usize, HatDirection),
    Remove(usize),
    /// "Edit zone" on a zone's row: its panel, over the view, then back here.
    EditZone(usize),
}

/// The editor, this frame. False once it's closed (Done sends the conditions, Cancel or Escape nothing).
#[allow(clippy::too_many_arguments)] // the view's parts it reads, and its light's editor
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    form: &mut ConditionForm,
    line: Option<egui::Rect>,
    (led, light): (&LedView, &mut Option<LightEdit>),
    walk: &mut crate::walk_spots::WalkSpots,
    out: &mut Vec<Command>,
) -> bool {
    walk.clear();
    // Escape is the light editor's while it's open.
    let mut open = light.is_some() || !crate::theme::escape_closes(ctx);
    let mut done = false;
    form.follow(&view.zones);
    crate::action_editor::shade(ctx, line, "conditions-shade");
    let screen = ctx.content_rect();
    let card = egui::Area::new(egui::Id::unique("conditions-editor"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(WIDTH);
                    // Its walk's spots (DESIGN.md "Each editor's help" point 6): (1) the header, (2) adding one, (3) the
                    // rows, ALL / ANY and "Now:", (4) its "?".
                    let head = ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(w.get("conditions.title", &[])).strong());
                        ui.label(RichText::new(format!("· {}", form.title)).color(DARK.muted));
                    });
                    walk.mark(0, head.response.rect);
                    let rows_top = ui.cursor().top();
                    // Room between the header, the rows and the footer.
                    ui.add_space(14.0);
                    if form.shows_all_any() {
                        ui.horizontal(|ui| {
                            if ui
                                .selectable_label(!form.draft.any, w.get("conditions.all", &[]))
                                .clicked()
                            {
                                form.draft.any = false;
                            }
                            if ui
                                .selectable_label(form.draft.any, w.get("conditions.any", &[]))
                                .clicked()
                            {
                                form.draft.any = true;
                            }
                        });
                        ui.add_space(4.0);
                    }
                    if let Some(edit) = rows(ui, w, view, live, form) {
                        match edit {
                            RowEdit::Not(i) => form.toggle_not(i),
                            RowEdit::Turn(i, d) => form.turn(i, d),
                            RowEdit::Remove(i) => form.remove(i),
                            RowEdit::EditZone(z) => form.edit_zone = Some(z),
                        }
                    }
                    if let Some(axis) = form.axis {
                        axis_zones(ui, w, (view, live), form, axis, out);
                    }
                    let rows_bottom = ui.min_rect().bottom();
                    if rows_bottom > rows_top {
                        let left = ui.min_rect().left();
                        let rows = egui::Rect::from_min_max(
                            egui::pos2(left, rows_top),
                            egui::pos2(left + WIDTH, rows_bottom),
                        );
                        walk.mark(2, rows);
                    }
                    ui.add_space(6.0);
                    let add = ui.horizontal(|ui| {
                        ui.menu_button(w.get("conditions.add", &[]), |ui| {
                            add_menu(ui, w, view, form)
                        });
                        ui.label(
                            RichText::new(w.get("conditions.or_press", &[])).color(DARK.faint),
                        );
                    });
                    walk.mark(1, add.response.rect);
                    ui.add_space(14.0);
                    ui.separator();
                    ui.add_space(6.0);
                    let now_line = ui.horizontal(|ui| {
                        // "Now: true" in green, "false" in orange (red would frighten).
                        let (before, now, after, holds) =
                            condition_form::result(w, &form.draft, live, view);
                        let gap = ui.spacing().item_spacing.x;
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.label(RichText::new(before).color(DARK.muted));
                        ui.label(RichText::new(now).color(truth_color(holds)));
                        ui.label(RichText::new(after).color(DARK.muted));
                        ui.spacing_mut().item_spacing.x = gap;
                        // Its light, beside what it says now (DESIGN.md "A condition's light"): none until asked, never
                        // on no condition.
                        if !form.draft.is_empty() {
                            ui.add_space(10.0);
                            light_button(ui, w, form, light);
                        }
                        // Done first, Cancel last on the right.
                        let (go, cancel) =
                            crate::dialog::buttons(ui, w.get("device.editor.cancel", &[]), |ui| {
                                // Its walk again, before Done (as every editor's).
                                let help = ui
                                    .button(w.get("tip.help", &[]))
                                    .hint(w.get("tip.walk.again", &[]));
                                walk.mark(3, help.rect);
                                if help.clicked() {
                                    walk.ask_again();
                                }
                                ui.button(w.get("device.editor.done", &[])).clicked()
                            });
                        done |= go;
                        if cancel {
                            open = false;
                        }
                    });
                    walk.mark(2, now_line.response.rect);
                });
        });
    walk.whole(card.response.rect);
    // Its light's editor, over it.
    if light.is_some() {
        light_editor(ctx, w, led, form, light, out);
        done = false;
        open = true;
    }
    // The live states move by themselves.
    ctx.request_repaint_after(std::time::Duration::from_millis(50));
    if done {
        if let Some(edit) = form.done() {
            out.push(Command::StackEdit { at: form.at, edit });
        }
        open = false;
    }
    // Closed: a zone it made that nothing reads (Cancel, its row removed) goes as any dead zone.
    if !open {
        let names = form.made_names(&view.zones);
        if !names.is_empty() {
            out.push(Command::DropDeadZones(names));
        }
        // What it made, its conditions and the drop: one Ctrl+Z.
        if !form.made.is_empty() {
            out.push(Command::EditGroup(false));
        }
    }
    open
}

/// A condition's light being edited (DESIGN.md "A condition's light"), over the conditions editor. It edits the
/// draft's light in place, sent with the conditions at Done; Cancel puts it back as it was when opened.
#[derive(Debug, Default)]
pub struct LightEdit {
    /// The light as opened: its lines, its preset link and mark (the rest of the draft is the conditions editor's).
    before: Conditions,
    st: LedEditState,
    /// Just opened: put on top of the conditions editor.
    fresh: bool,
}

/// "+ Light", or the light's look with its ✕ (in this order: what it is, then what removes it).
fn light_button(
    ui: &mut egui::Ui,
    w: &Words,
    form: &mut ConditionForm,
    light: &mut Option<LightEdit>,
) {
    let open = |form: &ConditionForm| LightEdit {
        before: form.draft.clone(),
        st: LedEditState::default(),
        fresh: true,
    };
    if !form.draft.has_light() {
        if ui
            .button(w.get("conditions.light_add", &[]))
            .hint(w.get("conditions.light_hint", &[]))
            .clicked()
        {
            *light = Some(open(form));
        }
        return;
    }
    let (dot, mut words) = crate::led_action_editor::light_summary(w, &form.draft.light);
    // Linked: the preset's name says it best ("Light: Gear").
    if let Some(l) = &form.draft.light_preset {
        words.clone_from(&l.name);
    }
    let text = w.get("conditions.light", &[("look", &words)]);
    let mut job = egui::text::LayoutJob::default();
    if let Some(dot) = dot {
        job.append(
            "● ",
            0.0,
            egui::TextFormat::simple(crate::theme::font(crate::look::TextSize::Body), dot),
        );
    }
    job.append(
        &text,
        0.0,
        egui::TextFormat::simple(crate::theme::font(crate::look::TextSize::Body), DARK.text),
    );
    if ui
        .button(job)
        .hint(w.get("conditions.light_edit_hint", &[]))
        .clicked()
    {
        *light = Some(open(form));
    }
    if theme::bin(ui)
        .hint(w.get("conditions.light_remove", &[]))
        .clicked()
    {
        form.draft.clear_light();
    }
}

/// The LED action editor trimmed for a light ([`crate::led_action_editor::signal_body`]): one list, played while the
/// conditions hold; no "Press again", no toggle, no "On each press".
fn light_editor(
    ctx: &egui::Context,
    w: &Words,
    led: &LedView,
    form: &mut ConditionForm,
    light: &mut Option<LightEdit>,
    out: &mut Vec<Command>,
) {
    let Some(le) = light.as_mut() else {
        return;
    };
    let id = egui::Id::unique("condition-light");
    let own = egui::LayerId::new(egui::Order::Foreground, id);
    // Escape is a preset name's while one is typed.
    let mut open = le.st.typing() || !crate::theme::escape_closes_layer(ctx, Some(own));
    let mut cancel = !open;
    crate::action_editor::shade(ctx, None, "condition-light-shade");
    let screen = ctx.content_rect();
    let area = egui::Area::new(id)
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_CENTER)
        .fixed_pos(screen.center())
        .show(ctx, |ui| {
            Frame::new()
                .fill(DARK.card)
                .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(18, 16))
                .show(ui, |ui| {
                    ui.set_width(crate::led_action_editor::WIDTH);
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(w.get("conditions.light_title", &[])).strong());
                        ui.label(RichText::new(format!("· {}", form.title)).color(DARK.muted));
                    });
                    ui.label(RichText::new(w.get("conditions.light_intro", &[])).color(DARK.faint));
                    ui.add_space(8.0);
                    let when = w.get("conditions.light_when", &[]);
                    crate::led_action_editor::light_body(
                        ui,
                        w,
                        led,
                        &when,
                        &mut form.draft,
                        &mut le.st,
                        out,
                    );
                    ui.add_space(10.0);
                    ui.separator();
                    ui.horizontal(|ui| {
                        let (go, cancelled) =
                            crate::dialog::buttons(ui, w.get("device.editor.cancel", &[]), |ui| {
                                ui.button(w.get("device.editor.done", &[])).clicked()
                            });
                        if go {
                            open = false;
                        }
                        if cancelled {
                            cancel = true;
                            open = false;
                        }
                    });
                });
        });
    if std::mem::take(&mut le.fresh) {
        ctx.move_to_top(area.response.layer_id);
    }
    // Over the conditions editor and the LED canvas: they take no click while it's open.
    crate::theme::block_under(ctx, area.response.layer_id);
    if open {
        return;
    }
    if cancel {
        // A preset edited for all back too (its file, outside the profiles' Ctrl+Z).
        out.extend(le.st.cancel_preset());
        let before = std::mem::take(&mut le.before);
        form.draft.light = before.light;
        form.draft.light_preset = before.light_preset;
        form.draft.light_was_preset = before.light_was_preset;
    } else if form.draft.light_preset.is_none()
        && !(form.draft.light.iter()).any(|l| matches!(l, LedLine::Show { .. }))
    {
        // Nothing shown: no light (waits alone light nothing). A linked one stays: its preset may be missing here.
        form.draft.clear_light();
    }
    le.st.stop(out);
    *light = None;
}

/// The rows: the device's color bar, where it reads (a hat's name a picker for its way), its test, then on the
/// right its live state, "Invert" and the bin (a checkbox reads and applies better than
/// a menu item).
fn rows(
    ui: &mut egui::Ui,
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    form: &ConditionForm,
) -> Option<RowEdit> {
    let mut picked = None;
    for (i, c) in form.draft.list.iter().enumerate() {
        let words = condition_form::row_words(w, c, view);
        let holds = condition_form::row_holds(c, live, view);
        let (line, _) =
            ui.allocate_exact_size(Vec2::new(ui.available_width(), 0.5), Sense::hover());
        ui.painter()
            .hline(line.x_range(), line.center().y, Stroke::new(0.5, DARK.line));
        // The right side first (else a long zone name runs under the live state), then the rest
        // left to right in what's left, the name cut short if it must.
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if theme::bin(ui)
                    .hint(w.get("conditions.delete", &[]))
                    .clicked()
                {
                    picked = Some(RowEdit::Remove(i));
                }
                ui.add_space(6.0);
                // The box and its word apart, each centered on the row (the checkbox's own label sits a little off); a
                // click on either toggles it. Right to left: the word, then the box.
                let word = ui
                    .add(
                        egui::Label::new(RichText::new(w.get("conditions.invert", &[])))
                            .sense(Sense::click()),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .hint(w.get("conditions.invert_hint", &[]));
                let gap = ui.spacing().item_spacing.x;
                ui.spacing_mut().item_spacing.x = 4.0;
                let mut invert = c.not;
                let tick = ui
                    .checkbox(&mut invert, "")
                    .hint(w.get("conditions.invert_hint", &[]));
                ui.spacing_mut().item_spacing.x = gap;
                if tick.changed() || word.clicked() {
                    picked = Some(RowEdit::Not(i));
                }
                ui.add_space(18.0);
                // The live state in a slot as wide as its longer word, so "Edit zone" left of it never moves with it.
                let wide = [true, false]
                    .map(|h| {
                        let words = condition_form::truth(w, h);
                        ui.painter()
                            .layout_no_wrap(
                                words,
                                crate::theme::font(crate::look::TextSize::Body),
                                DARK.text,
                            )
                            .size()
                            .x
                    })
                    .into_iter()
                    .fold(0.0, f32::max);
                ui.allocate_ui_with_layout(
                    Vec2::new(wide, ui.available_height()),
                    Layout::right_to_left(Align::Center),
                    |ui| {
                        // The size above is only a most: the slot keeps it all the same.
                        ui.set_min_width(wide);
                        ui.label(
                            RichText::new(condition_form::truth(w, holds))
                                .color(truth_color(holds)),
                        );
                    },
                );
                ui.add_space(12.0);
                // "Edit zone" in a slot of its own, kept on every row (else it runs under the live
                // state): a zone's row shows the button there.
                let edit_word = RichText::new(w.get("conditions.edit_zone", &[])).color(DARK.muted);
                let slot = Vec2::new(
                    ui.painter()
                        .layout_no_wrap(
                            edit_word.text().to_string(),
                            crate::theme::font(crate::look::TextSize::Body),
                            DARK.muted,
                        )
                        .size()
                        .x
                        + 2.0 * ui.spacing().button_padding.x,
                    20.0,
                );
                let zone = c.input.input().and_then(sidestick_core::profile::zone_of);
                match zone.filter(|&z| z < view.zones.len()) {
                    Some(z) => {
                        let edit = egui::Button::new(edit_word).frame_when_inactive(false);
                        if ui.add_sized(slot, edit).clicked() {
                            picked = Some(RowEdit::EditZone(z));
                        }
                    }
                    None => {
                        ui.allocate_exact_size(slot, Sense::hover());
                    }
                }
                ui.add_space(8.0);
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 20.0), Sense::hover());
                    let color = words.color.map_or(DARK.line, theme::device);
                    ui.painter().rect_filled(bar, 0.0, color);
                    let place = if words.broken {
                        theme::level(Level::Red)
                    } else {
                        DARK.text
                    };
                    // The test word keeps its room: the name is cut short to what's left.
                    let test_width = ui
                        .painter()
                        .layout_no_wrap(
                            words.test.clone(),
                            crate::theme::font(crate::look::TextSize::Body),
                            DARK.muted,
                        )
                        .size()
                        .x;
                    let room =
                        (ui.available_width() - test_width - ui.spacing().item_spacing.x).max(40.0);
                    ui.allocate_ui(Vec2::new(room, 20.0), |ui| {
                        if matches!(c.test, Test::Toward(_)) {
                            let r = theme::picker(ui, RichText::new(&words.place));
                            egui::Popup::menu(&r).show(|ui| {
                                for d in HatDirection::ALL {
                                    if ui.button(condition_form::arrow(d)).clicked() {
                                        picked = Some(RowEdit::Turn(i, d));
                                    }
                                }
                            });
                        } else {
                            ui.add(
                                egui::Label::new(RichText::new(&words.place).color(place))
                                    .truncate(),
                            );
                        }
                    });
                    ui.label(RichText::new(&words.test).color(DARK.muted));
                });
            });
        });
    }
    picked
}

/// Ctrl + moving an axis (zones only): "Left brake: read which zone?", its zones to pick, and a
/// new one from where it is now: "Add a zone here?" when it has none, a quieter "+ New zone here" under its zones.
/// The zone is made at once (one Ctrl+Z with the rest of the editor's work) and its row reads it.
fn axis_zones(
    ui: &mut egui::Ui,
    w: &Words,
    (view, live): (&DeviceView, &LiveInputs),
    form: &mut ConditionForm,
    axis: InputRef,
    out: &mut Vec<Command>,
) {
    let device = (view.devices.iter())
        .find(|d| d.id == axis.device)
        .map_or("", |d| d.label.as_str());
    let name = format!("{device} · {}", describe::input_at(w, &view.games, axis));
    let zones = condition_form::zones_of(view, axis);
    let mut new = false;
    ui.add_space(6.0);
    Frame::new()
        .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 8))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if zones.is_empty() {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(w.get("conditions.axis_no_zones", &[("axis", &name)]))
                            .color(DARK.muted),
                    );
                    new = ui
                        .button(w.get("conditions.add_zone_here", &[]))
                        .hint(w.get("conditions.new_zone_hint", &[]))
                        .clicked();
                });
                return;
            }
            ui.label(
                RichText::new(w.get("conditions.axis_pick", &[("axis", &name)])).color(DARK.muted),
            );
            for z in zones {
                let zone = w.get("conditions.zone", &[("name", &view.zones[z].name)]);
                if ui.button(zone).clicked() {
                    form.add(condition_form::zone_row(z), Test::Held);
                }
            }
            let quiet = egui::Button::new(
                RichText::new(w.get("conditions.new_zone_here", &[])).color(DARK.faint),
            )
            .frame_when_inactive(false);
            new = ui
                .add(quiet)
                .hint(w.get("conditions.new_zone_hint", &[]))
                .clicked();
        });
    if new {
        let (name, low, high) = condition_form::zone_here(w, view, live, axis, &form.made);
        if form.made.is_empty() {
            out.push(Command::EditGroup(true));
        }
        out.push(Command::NewZoneHere {
            mode: view.mode,
            axis,
            name: name.clone(),
            low,
            high,
        });
        // Its row reads it once the view shows it, found by name then kept by ID.
        form.making(name);
    }
}

/// "+ Condition": a menu by device, then its mapped buttons, its mapped hats (each with its four ways) and its
/// zones; the merges' zones last. Only what has a stack: Ctrl + press reaches any input.
fn add_menu(ui: &mut egui::Ui, w: &Words, view: &DeviceView, form: &mut ConditionForm) {
    let mut add = |ui: &mut egui::Ui, input: InputRef, test: Test| {
        form.add(input, test);
        ui.close();
    };
    for d in view.in_profile() {
        let buttons: Vec<Control> = (d.stacked.iter().copied())
            .filter(|c| matches!(c, Control::Button(_)))
            .collect();
        let hats: Vec<Control> = (d.stacked.iter().copied())
            .filter(|c| matches!(c, Control::Hat(_)))
            .collect();
        let zones: Vec<usize> = (view.zones.iter().enumerate())
            .filter(|(_, z)| z.axis.is_some_and(|a| a.device == d.id))
            .map(|(i, _)| i)
            .collect();
        if buttons.is_empty() && hats.is_empty() && zones.is_empty() {
            continue;
        }
        ui.menu_button(&d.label, |ui| {
            if !buttons.is_empty() {
                // An add-on's: its states' values, by name ("gear is deployed": 3b, PR 3).
                let word = if d.addon.is_some() {
                    "conditions.game_states"
                } else {
                    "conditions.buttons"
                };
                ui.menu_button(w.get(word, &[]), |ui| {
                    // An add-on's A to Z by name; a stick's buttons in their order.
                    let order = crate::game_lines::by_name(w, &view.games, &buttons, false, |&c| {
                        Some(InputRef {
                            device: d.id,
                            control: c,
                        })
                    });
                    egui::ScrollArea::vertical()
                        .max_height(320.0)
                        .show(ui, |ui| {
                            for &control in order {
                                let input = InputRef {
                                    device: d.id,
                                    control,
                                };
                                if ui
                                    .button(describe::input_at(w, &view.games, input))
                                    .clicked()
                                {
                                    add(ui, input, Test::Held);
                                }
                            }
                        });
                });
            }
            if !hats.is_empty() {
                ui.menu_button(w.get("conditions.hats", &[]), |ui| {
                    for control in hats {
                        let Control::Hat(n) = control else { continue };
                        ui.menu_button(describe::input(w, control), |ui| {
                            for way in HatDirection::ALL {
                                let word = w.get(
                                    "conditions.hat",
                                    &[("n", &n.to_string()), ("way", &condition_form::arrow(way))],
                                );
                                if ui.button(word).clicked() {
                                    let input = InputRef {
                                        device: d.id,
                                        control,
                                    };
                                    add(ui, input, Test::Toward(way));
                                }
                            }
                        });
                    }
                });
            }
            if !zones.is_empty() {
                ui.menu_button(w.get("conditions.zones", &[]), |ui| {
                    for z in zones {
                        let word = w.get("conditions.zone", &[("name", &view.zones[z].name)]);
                        if ui.button(word).clicked() {
                            add(ui, condition_form::zone_row(z), Test::Held);
                        }
                    }
                });
            }
        });
    }
    // The zones on an axis the profile made: a merge's, one's moved by steps.
    let stepped = |a: InputRef| sidestick_core::stepped::stepped_of(a).is_some();
    let made = |moved: bool| -> Vec<usize> {
        (view.zones.iter().enumerate())
            .filter(|(_, z)| (z.axis).is_some_and(|a| a.device.is_virtual() && stepped(a) == moved))
            .map(|(i, _)| i)
            .collect()
    };
    let lists = [
        ("conditions.merges", made(false)),
        ("conditions.stepped", made(true)),
    ];
    if lists.iter().any(|(_, zones)| !zones.is_empty()) {
        ui.separator();
    }
    for (word, zones) in lists.into_iter().filter(|(_, z)| !z.is_empty()) {
        ui.menu_button(w.get(word, &[]), |ui| {
            for z in zones {
                let word = w.get("conditions.zone", &[("name", &view.zones[z].name)]);
                if ui.button(word).clicked() {
                    add(ui, condition_form::zone_row(z), Test::Held);
                }
            }
        });
    }
}

/// A live "true" / "false": green, or orange, never red.
fn truth_color(holds: bool) -> egui::Color32 {
    if holds {
        DARK.ok
    } else {
        theme::level(Level::Orange)
    }
}
