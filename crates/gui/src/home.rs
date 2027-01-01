//! Home, the profile view (DESIGN.md "GUI", use case 3; layout from `docs/gui/home.html`, sketch 9): the
//! header (profile picker, "+ New", Switch on / off; the Games line), go / no-go when it matters, and one card
//! per device, the same data on every card in the same order.

use eframe::egui::{
    self, Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, Sense, Shape,
    Stroke, Vec2,
};
use sidestick_core::eval::GRACE;
use sidestick_core::go::{BrokenCondition, Reason};
use sidestick_core::input::{Control, DeviceId, InputRef};
use sidestick_core::park::Clash;
use sidestick_core::profile::ModeId;

/// An input in a mode: where a missing preset is used.
pub type Place = (ModeId, InputRef);

/// Where a link in go / no-go leads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goto {
    /// A stack: the device view on that input, in that mode.
    Place(Place),
    /// A mode's colors naming a group gone from the device (G11): that device's LED layer, through the mode.
    ModeLeds { mode: ModeId, device: DeviceId },
}

use crate::i18n::Words;
use crate::issues::Issues;
use crate::look::TextSize;
use crate::model::{CardState, Command, DeviceCard, EngineState, HomeView, LinkState};
use crate::setup_flow::Part;
use crate::theme::SizedText;
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS};
use sidestick_core::level::Level;

const CARD_SIZE: Vec2 = Vec2::new(300.0, 170.0);
const CARD_GAP: f32 = 20.0;
/// The bottom band (a problem's fix, the picture), the same height on every card.
const BAND: f32 = 40.0;

/// What home keeps between frames: the dialogs; and this frame's tip anchors (DESIGN.md "Tutorials").
#[derive(Debug, Default)]
pub struct HomeUi {
    /// First run's hard stops ("+ New", then the pre-map; set by the window): a device not hidden waits, unsaid on its card
    /// and in toasts.
    pub hard_stops: bool,
    /// The doctor asked open on this line, its cards open (a card's "Not hidden from games"; taken by the window).
    pub doctor_on: Option<sidestick_doctor::Group>,
    /// The status bar's bug clicked ("Report a problem"): the report's dialog opens (taken by the window).
    pub report_problem: bool,
    /// The live output window (DESIGN.md "Live output display"): its on-air button is in both headers.
    pub live: crate::live::LiveUi,
    /// Press to find on home: the device just touched and how lit its card is.
    pub lit: Option<(DeviceId, f32)>,
    /// Where each tip's subject is on screen this frame, by tip name (`tutorial::TIPS`).
    pub anchors: std::collections::BTreeMap<&'static str, egui::Rect>,
    /// The cards' tip is up: the first card shows an example problem, so the user sees where one lands.
    pub example: bool,
    /// A card clicked this frame: the window opens the device view on it.
    pub open: Option<DeviceId>,
    /// A device's setup just finished (its axes all calibrated, or its LEDs set up): its card says "Setup done" in green
    /// for a few seconds, from when it first shows.
    pub setup_done: Option<(DeviceId, Part, Option<f64>)>,
    /// A card's cog › "Calibration…" or "Set up LEDs", or its yellow line, clicked this frame (DESIGN.md "The doctor"
    /// point 9, step 4: two setups, never chained): the window opens that setup.
    pub setup: Option<(DeviceId, Part)>,
    /// A place in go / no-go clicked this frame (a missing preset's input, a mode's LED layer): the window opens it.
    pub goto: Option<Goto>,
    /// Switch on clicked while only "anyway" allows it: the confirmation is up.
    pub confirm_on: bool,
    /// The pre-map dialog was closed: its view may linger a frame, not shown again.
    pub pre_map_closing: bool,
    /// The pre-map's warning before a vJoy change is up (DESIGN.md "vJoy control", 3).
    pub pre_map_warning: bool,
    /// The Games dialog was closed: its view may linger a frame, not shown again.
    pub games_closing: bool,
    /// The Games dialog shows launchers, overlays and tools too.
    pub games_show_all: bool,
    /// The doctor's "Make it optional…": this card's "Optional" tick is pointed out for a moment (from
    /// this time, egui's clock; `None` until home shows it).
    pub point_optional: Option<(DeviceId, Option<f64>)>,
    /// The doctor's walk over, a new device set up and not in the profile: its card's ⊕ is pointed out, so adding it
    /// is one click (never added by itself: DESIGN.md "The missing helpers' planning pass"). Same clock as above.
    pub point_add: Option<(DeviceId, Option<f64>)>,
    /// "+ New": the name typed so far.
    new_profile: Option<String>,
    /// The new profile dialog has been drawn (its name field takes the keyboard on the first frame only).
    new_profile_shown: bool,
    /// "Add to profile" on a device with parked stacks: the question is up, with the choice per clashing input
    /// (true: take the parked stack).
    bring_back: Option<(DeviceId, Vec<bool>)>,
    /// "Remove from profile" asked first: it breaks conditions (P16).
    remove: Option<DeviceId>,
    /// "Rename…" open on this device, its field as typed; true until its field was focused and selected (once).
    renaming: Option<(DeviceId, String, bool)>,
    /// "Delete" clicked on a profile of the list (by its place): the question is up.
    delete_profile: Option<usize>,
    /// A profile that doesn't load, picked in the list (by its file): the window that says why.
    broken: Option<String>,
    /// The problems the footer and go / no-go show: the profile's last check, what "Dismiss all" hid.
    pub issues: Issues,
    /// The device's file open over home (its stethoscope clicked, or its spikes' toast): DESIGN.md "Live health, its
    /// first case", point 5.
    pub file: Option<DeviceId>,
}

/// The header: line 1, the profile and Switch on / off; line 2, the Games line.
pub fn header(
    ui: &mut egui::Ui,
    w: &Words,
    home: &HomeView,
    (state, why): (EngineState, Option<&str>),
    active: Option<&str>,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    let off = state == EngineState::Off;
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("home.profile", &[])).strong());
        let shown = active
            .map(str::to_string)
            .or_else(|| home.selected.map(|i| home.profiles[i].name.clone()))
            .unwrap_or_else(|| w.get("home.no_profile", &[]));
        // While On the profile follows the game in front: picked only while Off.
        let some = !(home.profiles.is_empty() && home.broken.is_empty());
        ui.add_enabled_ui(off && some, |ui| {
            egui::ComboBox::from_id_salt("profile")
                .selected_text(shown)
                .width(220.0)
                .show_ui(ui, |ui| {
                    // The name on the left, "export" and "delete" on the right of each line, as the presets'
                    // list; the line's look: `theme::list_row`.
                    for (i, p) in home.profiles.iter().enumerate() {
                        let line = theme::list_row(
                            ui,
                            ("profile", i),
                            PROFILE_LIST,
                            home.selected == Some(i),
                            true,
                            |ui| {
                                // Its link: gray no game, green linked, orange never used.
                                let (color, says) = match p.link {
                                    LinkState::None => {
                                        (theme::level(Level::Gray), "games.dot_none")
                                    }
                                    LinkState::Linked => {
                                        (theme::level(Level::Green), "games.dot_linked")
                                    }
                                    LinkState::NeverUsed => {
                                        (theme::level(Level::Orange), "games.dot_never_used")
                                    }
                                };
                                crate::games_dialog::dot(ui, color).hint(w.get(says, &[]));
                                ui.add(egui::Label::new(&p.name).selectable(false));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if theme::list_icon(ui, "✕", theme::DARK.muted)
                                        .hint(w.get("home.delete_profile_hint", &[]))
                                        .clicked()
                                    {
                                        homeui.delete_profile = Some(i);
                                        ui.close();
                                    }
                                    if theme::list_icon(ui, "📦", theme::LIST_TAN)
                                        .hint(w.get("home.export_profile_hint", &[]))
                                        .clicked()
                                    {
                                        out.push(Command::ExportProfile(i));
                                        ui.close();
                                    }
                                });
                            },
                        );
                        if line.clicked() {
                            out.push(Command::SelectProfile(i));
                            ui.close();
                        }
                    }
                    // Those that don't load, last: a click says why, the profile picked stays (EDGE_CASES P24).
                    for b in &home.broken {
                        let orange = theme::level(Level::Orange);
                        let line = theme::list_row(
                            ui,
                            ("broken", &b.file),
                            PROFILE_LIST,
                            false,
                            true,
                            |ui| {
                                crate::games_dialog::dot(ui, orange);
                                let name = RichText::new(&b.name).color(orange);
                                ui.add(egui::Label::new(name).selectable(false));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    // In line with the icons above.
                                    ui.add_space(8.0);
                                    let says = RichText::new(w.get("home.broken", &[]));
                                    let says = says.color(DARK.faint);
                                    ui.add(egui::Label::new(says).selectable(false));
                                });
                            },
                        );
                        if line.hint(w.get("home.broken_hint", &[])).clicked() {
                            homeui.broken = Some(b.file.clone());
                            ui.close();
                        }
                    }
                });
        });
        // Grayed while On: a profile is made while Off.
        // "+ New" and "Import…", two buttons.
        let new = ui
            .add_enabled(off, egui::Button::new(w.get("home.new", &[])))
            .disabled_hint(w.get("home.new_while_on", &[]));
        if new.clicked() {
            homeui.new_profile = Some(String::new());
        }
        let import = ui
            .add_enabled(off, egui::Button::new(w.get("home.import", &[])))
            .hint(w.get("home.import_hint", &[]))
            .disabled_hint(w.get("home.new_while_on", &[]));
        if import.clicked() {
            out.push(Command::ImportProfile);
        }
        // No profile yet (a new user, first run just over): the "new" tip points here (DESIGN.md "The doctor",
        // point 9, step 3: first run ends at the checklist, then "+ New" and its pre-map).
        if home.profiles.is_empty() && off {
            homeui.anchors.insert("new", new.rect);
        }
        // Switched on meanwhile (the tray, the game in front): its dialog closes, nothing made.
        if !off {
            homeui.new_profile = None;
        }
        // The pre-map (DESIGN.md "Pre-map", 1): usable whenever Off with a device in the profile (moving mapped devices
        // too), lit when the profile has a new device, grayed while On or for a profile with no device.
        let (usable, pre_map_why) =
            crate::pre_map_form::button(off, home.selected.is_none(), home.no_devices);
        let pre_map = ui
            .add_enabled(usable, {
                // Lit, it catches the eye: the hints' sky blue outline.
                let button = egui::Button::new(w.get("pre_map.button", &[]));
                if home.pre_map_lit {
                    button.stroke(Stroke::new(OUTLINE, theme::HINT))
                } else {
                    button
                }
            })
            .hint(w.get("pre_map.button_hint", &[]))
            .disabled_hint(w.get(pre_map_why, &[]));
        // The onboarding's third tip points here once a device is in the profile (DESIGN.md "The doctor", first run's
        // hard stops).
        if usable {
            homeui.anchors.insert("premap", pre_map.rect);
        }
        if pre_map.clicked() {
            homeui.pre_map_closing = false;
            out.push(Command::PreMap(crate::model::PreMapCommand::Open));
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let verdict = home.verdict.as_ref();
            let (command, enabled, hint) = match state {
                // Only "anyway" allows it: the switch works and asks first. Refused by the setup: a
                // click opens the doctor, which says why and how to fix it.
                EngineState::Off => (
                    Command::SwitchOn,
                    true,
                    match verdict.is_some_and(|v| !v.allows(true)) {
                        true => "engine.click_on_refused",
                        false => "engine.click_on",
                    },
                ),
                EngineState::On | EngineState::Starting => {
                    (Command::SwitchOff, true, "engine.click_off")
                }
                EngineState::Stopping => (Command::SwitchOn, false, "engine.click_on"),
            };
            crate::live::held_line(ui, w, &homeui.live, out);
            // The on-air button right of the switch (DESIGN.md "Live output display", point 1).
            crate::live::on_air(ui, w, state, &homeui.live, &mut homeui.anchors);
            ui.add_space(4.0);
            // A status switch, not a button with a verb that reads like a state: the
            // toggle shows the state, the word beside it says it, the hover says what a click does.
            let switch = engine_switch(ui, state, enabled)
                .hint(w.get(hint, &[]))
                .disabled_hint(w.get("go.see_why", &[]));
            homeui.anchors.insert("switch", switch.rect);
            if switch.clicked() {
                if needs_confirming(home, command == Command::SwitchOn) {
                    homeui.confirm_on = true;
                } else {
                    out.push(command);
                }
            }
            state_label(ui, w, home, &homeui.issues, state, switch.rect);
            if let Some(place) = go_no_go(
                ui.ctx(),
                w,
                home,
                &mut homeui.issues,
                (state, why),
                switch.rect,
                out,
            ) {
                homeui.goto = Some(place);
            }
        });
    });
    ui.add_space(14.0);
    ui.horizontal(|ui| {
        // The Games button, then the linked games: the Games dialog, Off or On (DESIGN.md "The
        // Games dialog").
        if ui
            .add_enabled(
                home.selected.is_some(),
                egui::Button::new(w.get("home.games", &[])),
            )
            .hint(w.get("home.games_hint", &[]))
            .clicked()
        {
            homeui.games_closing = false;
            out.push(Command::Games(crate::model::GamesCommand::Open));
        }
        let games = home
            .selected
            .map(|i| w.list(&home.profiles[i].games))
            .filter(|g| !g.is_empty())
            .unwrap_or_else(|| w.get("home.no_games", &[]));
        ui.label(RichText::new(games).color(DARK.muted));
    });
}

/// The engine's state as the word beside its switch says it, in its color.
pub(crate) fn state_word(w: &Words, state: EngineState) -> (String, Color32) {
    match state {
        EngineState::On => (w.get("engine.on", &[]), DARK.ok),
        EngineState::Off => (w.get("engine.off", &[]), DARK.muted),
        EngineState::Starting => (w.get("engine.starting", &[]), DARK.muted),
        EngineState::Stopping => (w.get("engine.stopping", &[]), DARK.muted),
    }
}

/// The word beside the switch. Running with problems (after "Switch on anyway", or a device lost since): never
/// green, "On · 2 problems" in the worst one's color, the switch outlined in it, until they're fixed (DESIGN.md
/// GUI "Levels"). The profile's count is its last check.
pub(crate) fn state_label(
    ui: &mut egui::Ui,
    w: &Words,
    home: &HomeView,
    issues: &Issues,
    state: EngineState,
    switch: egui::Rect,
) {
    let running = state == EngineState::On;
    let problems: Vec<Level> = home
        .setup_problems()
        .into_iter()
        .chain(issues.profile().iter().map(Reason::level))
        .filter(|l| l.to_fix())
        .collect();
    let (word, color) = state_word(w, state);
    if !running || problems.is_empty() {
        ui.label(RichText::new(word).color(color));
        return;
    }
    let worst = Level::worst(problems.iter().copied());
    let color = theme::level(worst);
    // The switch's own outline goes that color, on its edge (no ring around it).
    ui.painter().rect_stroke(
        switch,
        CornerRadius::same((switch.height() / 2.0) as u8),
        Stroke::new(OUTLINE * 1.5, color),
        egui::StrokeKind::Outside,
    );
    let text = w.count(
        "engine.running_problems",
        problems.len(),
        &[("state", &word)],
    );
    // Laid out right to left: a gap between the switch and its words.
    ui.add_space(6.0);
    ui.add(theme::Signed::new(worst, text));
}

/// The profile used last doesn't load (EDGE_CASES P24): said over home and the device view, with the way to why. The others are only in
/// the list.
pub fn broken_last(ui: &mut egui::Ui, w: &Words, home: &HomeView, homeui: &mut HomeUi) {
    let Some(b) = home.broken_last() else {
        return;
    };
    ui.horizontal_wrapped(|ui| {
        let shown = home.selected.and_then(|i| home.profiles.get(i));
        let text = match shown {
            Some(p) => w.get("home.broken_last", &[("name", &b.name), ("other", &p.name)]),
            None => w.get("home.broken_last_alone", &[("name", &b.name)]),
        };
        ui.label(RichText::new(text).color(theme::level(Level::Orange)));
        if ui.button(w.get("home.broken_why", &[])).clicked() {
            homeui.broken = Some(b.file.clone());
        }
    });
    ui.add_space(12.0);
}

/// Why a profile doesn't load (EDGE_CASES P24): each problem by its input and its place in the file, then the file itself. Fixed, it's back in
/// the list by itself and its window closes.
fn broken_dialog(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    let open = homeui.broken.as_ref();
    let Some(b) = open.and_then(|f| home.broken.iter().find(|b| b.file == *f)) else {
        homeui.broken = None;
        return;
    };
    let kind = crate::dialog::Kind::Overlay;
    let edge = theme::level(Level::Orange);
    let open = crate::dialog::show(ctx, "broken-profile", edge, 520.0, kind, |ui| {
        crate::dialog::title(ui, w.get("home.broken_title", &[("name", &b.name)]));
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .max_height((ctx.content_rect().height() - 260.0).max(120.0))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                for (i, p) in b.problems.iter().enumerate() {
                    if i > 0 {
                        ui.add_space(12.0);
                    }
                    if let Some(input) = &p.input {
                        ui.label(RichText::new(input).strong());
                    }
                    let place = match (&p.place, p.line) {
                        (Some(at), _) => Some(w.get("home.broken_place", &[("place", at)])),
                        (None, Some(n)) => {
                            Some(w.get("home.broken_line", &[("line", &n.to_string())]))
                        }
                        (None, None) => None,
                    };
                    if let Some(place) = place {
                        ui.label(RichText::new(place).color(DARK.faint));
                    }
                    crate::dialog::text(ui, p.says.clone());
                }
            });
        ui.add_space(12.0);
        ui.label(RichText::new(w.get("home.broken_fix", &[])).color(DARK.muted));
        ui.add_space(12.0);
        let (_, close) = crate::dialog::buttons(ui, w.get("home.broken_close", &[]), |ui| {
            let show = w.get("home.broken_show", &[]);
            if ui.button(show).hint(b.file.as_str()).clicked() {
                out.push(Command::ShowFile(b.file.clone()));
            }
        });
        !close
    });
    if !open {
        homeui.broken = None;
    }
}

/// The main part: go / no-go (while Off), then the cards.
pub fn body(
    ui: &mut egui::Ui,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    off: bool,
    out: &mut Vec<Command>,
) {
    broken_last(ui, w, home, homeui);
    if let Some(problem) = &home.problem {
        ui.label(RichText::new(problem).color(theme::level(Level::Orange)));
        ui.add_space(12.0);
    }
    if home.profiles.is_empty() {
        ui.label(RichText::new(w.get("home.no_profile_yet", &[])).color(DARK.muted));
        ui.add_space(12.0);
    }
    if home.cards.is_empty() {
        ui.label(RichText::new(w.get("home.no_devices", &[])).color(DARK.muted));
    }
    // "Add all": two or more devices not in the profile, added in one go.
    // A device with parked stacks keeps its own question (its stacks back or not is a question).
    let addable: Vec<DeviceId> = home
        .cards
        .iter()
        .filter(|c| c.addable() && c.addon.is_none())
        .map(|c| c.id)
        .collect();
    // The onboarding's add tip: "Add all" and the cards left bright together, so one, a few
    // or all can be added with the tip up (its ⊕ out of reach, one would click "Later").
    let mut add_area: Option<egui::Rect> = None;
    if addable.len() >= 2 && !home.profiles.is_empty() {
        let editable = off;
        let add = ui
            .add_enabled(
                editable,
                egui::Button::new(w.count("home.add_all", addable.len(), &[])),
            )
            .disabled_hint(w.get("home.edit_while_off", &[]));
        add_area = Some(add.rect);
        if add.clicked() {
            out.push(Command::AddDevices(addable.clone()));
        }
        ui.add_space(8.0);
    }
    egui::ScrollArea::vertical().show(ui, |ui| {
        ui.spacing_mut().item_spacing = Vec2::splat(CARD_GAP);
        ui.horizontal_wrapped(|ui| {
            for (i, card) in home.cards.iter().enumerate() {
                // Its setup just applied: a green "Setup done" for a few seconds (the clock starts once it shows).
                let now = ui.input(|i| i.time);
                let flash = match &mut homeui.setup_done {
                    Some((d, part, since)) if *d == card.id => {
                        let start = *since.get_or_insert(now);
                        ui.ctx()
                            .request_repaint_after(std::time::Duration::from_millis(200));
                        now - start < SETUP_DONE_FOR
                            && match part {
                                Part::Axes => card.axes_setup_done(),
                                Part::Leds => card.led_setup,
                            }
                    }
                    _ => false,
                };
                // Plugged in but hidden from us by HidHide (the doctor knows): orange, pointing at it.
                let hidden =
                    (home.doctor.as_ref()).is_some_and(|d| d.report.hidden_from_us(card.id));
                // Not hidden from games (HidHide (7)): said on the card, not only in the doctor; not
                // during first run's hard stops, where it waits for the pre-map.
                let not_hidden = (home.doctor.as_ref())
                    .filter(|_| !homeui.hard_stops)
                    .and_then(|d| d.report.not_hidden(card.id));
                let (response, line, row) = card_ui(
                    ui,
                    w,
                    card,
                    i == 0 && homeui.example,
                    flash,
                    off,
                    (hidden, not_hidden),
                );
                match line {
                    Some(CardFix::Setup(part)) => homeui.setup = Some((card.id, part)),
                    Some(CardFix::TellApart) => out.push(Command::TellApart(Some(card.id))),
                    Some(CardFix::WhichDevice) => out.push(Command::WhichDevice(Some(card.id))),
                    Some(CardFix::Hide) => {
                        out.push(Command::OpenHidHide);
                        homeui.doctor_on = Some(sidestick_doctor::Group::HidHide);
                    }
                    Some(CardFix::Addon(fix)) => out.push(match fix {
                        crate::addon_words::AddonFix::StartAgain => {
                            Command::AddonStartAgain(card.id)
                        }
                        crate::addon_words::AddonFix::OpenFolder => Command::OpenAddonsFolder,
                        crate::addon_words::AddonFix::WebPage => Command::OpenReleases,
                        crate::addon_words::AddonFix::FindFile => Command::AddonFindFile(card.id),
                    }),
                    None => {}
                }
                // Press to find: the touched device's card lights up in its color, fading out (as an input
                // does in the device view).
                if let Some((_, glow)) = homeui.lit.filter(|&(d, _)| d == card.id) {
                    let c = theme::device(card.color);
                    ui.painter().rect_filled(
                        response.rect,
                        CornerRadius::same(RADIUS),
                        c.gamma_multiply(0.25 * glow),
                    );
                    ui.painter().rect_stroke(
                        response.rect,
                        CornerRadius::same(RADIUS),
                        Stroke::new(OUTLINE * 2.0, c.gamma_multiply(glow)),
                        egui::StrokeKind::Inside,
                    );
                    ui.ctx()
                        .request_repaint_after(std::time::Duration::from_millis(30));
                }
                if i == 0 {
                    homeui.anchors.insert("cards", response.rect);
                }
                // A used card's click opens the device view on it (DESIGN.md "Views and navigation", point 2);
                // an unused one's does nothing: adding it is its ⊕'s job. The cog and the stethoscope
                // on top takes its own clicks.
                // An add-on's too (P22: a device like any other).
                if card.used
                    && line.is_none()
                    && response
                        .clone()
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .clicked()
                {
                    homeui.open = Some(card.id);
                }
                let editable = off && !home.profiles.is_empty();
                // "Optional", right, under the ⊖ (on the card, not in its menu): an edit, Ctrl+Z.
                if card.used
                    && let Some(optional) =
                        optional_tick(ui, w, card, (response.rect, row), editable, homeui)
                {
                    out.push(Command::SetNeeded {
                        device: card.id,
                        needed: !optional,
                    });
                }
                // The quick ⊕ / ⊖ at the right: add it, or (on hover) take it out.
                let quick = (!home.profiles.is_empty())
                    .then(|| quick_toggle(ui, w, card, (response.rect, row), editable))
                    .flatten();
                point_add(ui, card, row, &response, homeui);
                add_area = Some(add_area.map_or(response.rect, |a| a.union(response.rect)));
                // An add-on: no health (no stethoscope); its cog has Color… and Rename… only (3b, PR 3).
                let addon = card.addon.is_some();
                if !addon && stethoscope_ui(ui, w, card, response.rect) {
                    homeui.file = Some(card.id);
                }
                // In its place on an add-on that takes controls, the open book: its catalogue, over home.
                // None on one that only reads its game.
                if (home.catalogues.iter()).any(|c| c.device == card.id && c.manages())
                    && book_ui(ui, w, card, response.rect)
                {
                    crate::catalogue_ui::ask(
                        ui.ctx(),
                        crate::catalogue_ui::Ask {
                            device: card.id,
                            control: None,
                            rename: false,
                            used_for: None,
                        },
                    );
                }
                let menu = || card_menu(ui, w, card, response.rect, off);
                match quick.or_else(menu) {
                    Some(MenuPick::Setup(part)) => homeui.setup = Some((card.id, part)),
                    Some(MenuPick::NotUsed(not_used)) => out.push(Command::SetNotUsed {
                        device: card.id,
                        not_used,
                    }),
                    Some(MenuPick::Buzz(on)) => out.push(Command::SetBuzz {
                        device: card.id,
                        on,
                    }),
                    Some(MenuPick::Color(color)) => out.push(Command::SetDeviceColor {
                        device: card.id,
                        color,
                    }),
                    Some(MenuPick::TellApart) => out.push(Command::TellApart(Some(card.id))),
                    Some(MenuPick::TakeBack) => out.push(Command::TakeBackPick(card.id)),
                    Some(MenuPick::Forget) => out.push(Command::ForgetAsk(Some(card.id))),
                    Some(MenuPick::Add) if card.asks_back() => {
                        let preview = card.parked.as_ref().and_then(|p| p.preview.as_ref().ok());
                        let clashes = preview.map_or(0, |p| p.clashes.len());
                        homeui.bring_back = Some((card.id, vec![false; clashes]));
                    }
                    Some(MenuPick::Add) => out.push(Command::AddDevices(vec![card.id])),
                    // It breaks conditions: asked first (P16).
                    Some(MenuPick::Remove)
                        if !card.breaks.is_empty() || !card.breaks_away.is_empty() =>
                    {
                        homeui.remove = Some(card.id)
                    }
                    Some(MenuPick::Remove) => out.push(Command::RemoveDevice(card.id)),
                    Some(MenuPick::Rename) => {
                        homeui.renaming = Some((card.id, shown_name(w, card), true))
                    }
                    None => {}
                }
            }
        });
        // The add-ons folder lives in the big overlay's Settings, Add-ons.
    });
    if off
        && !home.profiles.is_empty()
        && !addable.is_empty()
        && let Some(area) = add_area
    {
        homeui.anchors.insert("add", area);
    }
    dialogs(ui.ctx(), w, home, homeui, out);
    file_card(ui.ctx(), w, home, homeui, off, out);
}

/// How long a card's green "Setup done" shows, in seconds.
const SETUP_DONE_FOR: f64 = 4.0;

/// How tall a used card's "Optional" tick is.
const TICK_ROW: f32 = 22.0;

/// A used card's "Optional" tick, on the counts line (`row`, its middle), under the ⊖, out of the setup's lines' way
/// (DESIGN.md "GUI" use case 1, go / no-go (d)): ticked, the device missing never blocks. `Some`: clicked, the new
/// state. Pointed out for 2 s after the doctor's "Not needed for this profile?".
fn optional_tick(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    (rect, row): (egui::Rect, f32),
    editable: bool,
    homeui: &mut HomeUi,
) -> Option<bool> {
    let at = egui::Rect::from_min_size(
        Pos2::new(rect.right() - 16.0 - 120.0, row - TICK_ROW / 2.0),
        Vec2::new(120.0, TICK_ROW),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(at)
            .layout(Layout::right_to_left(Align::Center))
            .id_salt(("card-optional", card.id)),
    );
    let mut optional = card.optional;
    let tick = egui::Checkbox::new(&mut optional, w.get("home.optional_tick", &[]));
    let tick = child.add_enabled(editable, tick);
    let tick = match editable {
        true => tick.on_hover_text(w.get("home.optional_hint", &[])),
        false => tick.disabled_hint(w.get("home.edit_while_off", &[])),
    };
    if let Some((device, since)) = &mut homeui.point_optional
        && *device == card.id
    {
        let now = ui.input(|i| i.time);
        let start = *since.get_or_insert(now);
        if now - start < 2.0 {
            let ring = tick.rect.expand(4.0);
            ui.painter().rect_stroke(
                ring,
                CornerRadius::same(4),
                Stroke::new(OUTLINE, theme::level(Level::Orange)),
                egui::StrokeKind::Outside,
            );
            ui.ctx().request_repaint();
        } else {
            homeui.point_optional = None;
        }
    }
    tick.changed().then_some(optional)
}

/// Where a card's ⊕ / ⊖ sits: at its right, just above "Optional", which is on the counts line (`row`, its middle), not
/// in the corner, where a long title would run into it.
fn quick_rect(card: egui::Rect, row: f32) -> egui::Rect {
    let size = Vec2::splat(24.0);
    egui::Rect::from_center_size(
        Pos2::new(card.right() - 8.0 - size.x / 2.0, row - 25.0),
        size,
    )
}

/// A card's quick add / remove: a green ⊕ on a card not in the profile, always there; a red
/// ⊖ on one in it, only while the pointer is over the card. Profile edits only while Off (grayed otherwise).
fn quick_toggle(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    (rect, row): (egui::Rect, f32),
    editable: bool,
) -> Option<MenuPick> {
    let hovered = ui.rect_contains_pointer(rect);
    // Ignored (H14): never added.
    if card.not_used || (card.used && !hovered) {
        return None;
    }
    let at = quick_rect(rect, row);
    let sense = if editable {
        Sense::click()
    } else {
        Sense::hover()
    };
    let r = ui.interact(at, egui::Id::unique(("card-quick", card.id)), sense);
    let color = match (card.used, editable) {
        (_, false) => DARK.faint,
        (false, true) => theme::level(Level::Green),
        (true, true) => theme::level(Level::Red),
    };
    let p = ui.painter();
    let c = at.center();
    let radius = at.width() / 2.0 - 1.0;
    if r.hovered() && editable {
        p.circle_filled(c, radius, color.gamma_multiply(0.2));
    }
    let stroke = Stroke::new(1.6, color);
    p.circle_stroke(c, radius, stroke);
    let arm = radius * 0.5;
    p.line_segment([c - Vec2::new(arm, 0.0), c + Vec2::new(arm, 0.0)], stroke);
    if !card.used {
        p.line_segment([c - Vec2::new(0.0, arm), c + Vec2::new(0.0, arm)], stroke);
    }
    let hint = match card.used {
        true => w.get("home.remove_from_profile", &[]),
        false => w.get("home.add_to_profile", &[]),
    };
    let r = match editable {
        true => r
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(hint),
        false => r.on_hover_text(w.get("home.edit_while_off", &[])),
    };
    (editable && r.clicked()).then_some(match card.used {
        true => MenuPick::Remove,
        false => MenuPick::Add,
    })
}

/// How long a card's ⊕ is pointed out after the doctor's walk, in seconds.
const POINT_ADD_FOR: f64 = 4.0;

/// The doctor's walk over: this card's ⊕ ringed in green for a few seconds, the card scrolled into view once. Gone
/// once it's in the profile (added, or not addable: no ⊕).
fn point_add(
    ui: &mut egui::Ui,
    card: &DeviceCard,
    row: f32,
    response: &egui::Response,
    homeui: &mut HomeUi,
) {
    let Some((device, since)) = &mut homeui.point_add else {
        return;
    };
    if *device != card.id {
        return;
    }
    if card.used || card.not_used {
        homeui.point_add = None;
        return;
    }
    let now = ui.input(|i| i.time);
    if since.is_none() {
        response.scroll_to_me(Some(Align::Center));
    }
    let start = *since.get_or_insert(now);
    if now - start >= POINT_ADD_FOR {
        homeui.point_add = None;
        return;
    }
    let at = quick_rect(response.rect, row);
    ui.painter().circle_stroke(
        at.center(),
        at.width() / 2.0 + 4.0,
        Stroke::new(OUTLINE * 1.5, theme::level(Level::Green)),
    );
    ui.ctx().request_repaint();
}

enum MenuPick {
    Setup(Part),
    /// "Ignore this device" ticked (true) or taken back (H14).
    NotUsed(bool),
    /// "Buzz on each key" ticked or not.
    Buzz(bool),
    /// A color picked from the swatches.
    Color(sidestick_core::led::Color),
    /// "Tell them apart…" (a twin's: DESIGN.md "Identical devices", point 1).
    TellApart,
    /// "Not this device…" or "Not a new device…": the pick in "Which device is this?" taken back.
    TakeBack,
    /// "Rename…" (DESIGN.md "Device identity", Label).
    Rename,
    /// "Remove this device…" (H26).
    Forget,
    Add,
    Remove,
}

/// The card's corner (DESIGN.md "Live health, its first case", point 6; docs/gui/style.html): bottom right, the stethoscope then
/// the cog in the corner (an add-on has no stethoscope, its cog stays in the corner), each this big.
const CORNER: f32 = 22.0;
/// The room the corner takes at the card's right (its band's text stops before it).
const CORNER_WIDTH: f32 = 2.0 * CORNER + 4.0 + 8.0;

/// One of the corner's squares: 0 the cog (rightmost), 1 the stethoscope.
fn corner_rect(card: egui::Rect, slot: f32) -> egui::Rect {
    let size = Vec2::splat(CORNER);
    let right = card.right_bottom() - size - Vec2::new(8.0 + slot * (CORNER + 4.0), 6.0);
    egui::Rect::from_min_size(right, size)
}

/// The card's cog (point 6): the device's setup. Calibration…
/// and Set up LEDs, Ignore this device (H14). Removing it from the profile is the card's ⊖.
fn card_menu(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    rect: egui::Rect,
    off: bool,
) -> Option<MenuPick> {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(corner_rect(rect, 0.0))
            .id_salt(("card-menu", card.id)),
    );
    let mut pick = None;
    let cog = theme::cog(&mut child, CORNER);
    egui::Popup::menu(&cog).show(|ui| {
        // The order: color, calibration, LEDs, rename (and a twin's "Tell them apart…"),
        // "Remove this device…" (H26), the ignore tick last (the menu's only checkbox).
        // Its color: the modes' sixteen, four by four, the current one outlined; a click sets it and closes. On or Off:
        // only the GUI reads it.
        ui.menu_button(w.get("home.color", &[]), |ui| {
            egui::Grid::new(("card-colors", card.id))
                .spacing(Vec2::splat(8.0))
                .show(ui, |ui| {
                    for (i, c) in sidestick_core::profile::MODE_PALETTE
                        .into_iter()
                        .enumerate()
                    {
                        if theme::swatch(ui, c, c == card.color).clicked() {
                            if c != card.color {
                                pick = Some(MenuPick::Color(c));
                            }
                            ui.close();
                        }
                        if i % 4 == 3 {
                            ui.end_row();
                        }
                    }
                });
        });
        // The device's two setups (point 9, step 4: never chained), each only when it has that part; Off only (H13);
        // none for an ignored device.
        let parts = [
            (
                !card.axis_list.is_empty(),
                Part::Axes,
                "home.calibrate_axes",
            ),
            (card.leds, Part::Leds, "home.set_up_leds"),
        ];
        for (_, part, key) in parts.into_iter().filter(|p| p.0 && !card.not_used) {
            let item = ui.add_enabled(off, egui::Button::new(w.get(key, &[])));
            let item = item.disabled_hint(w.get("home.setup_off_only", &[]));
            if item.clicked() {
                pick = Some(MenuPick::Setup(part));
                ui.close();
            }
        }
        // "Rename…" (two devices with the same name), On or Off: everything points at the ID.
        if ui.button(w.get("home.rename", &[])).clicked() {
            pick = Some(MenuPick::Rename);
            ui.close();
        }
        // "Tell them apart…": a twin's, to run it again after swapping cables (D21); Off only (D19:
        // grayed while On, as the calibration).
        if card.twins && !card.not_used {
            let item = ui.add_enabled(off, egui::Button::new(w.get("home.tell_apart", &[])));
            if item
                .disabled_hint(w.get("home.setup_off_only", &[]))
                .clicked()
            {
                pick = Some(MenuPick::TellApart);
                ui.close();
            }
        }
        // Picked in "Which device is this?" (DESIGN.md, its point 4): the way back; Off only, as the window.
        if let Some(back) = card.take_back {
            let key = match back {
                crate::model::TakeBack::Known => "home.not_this_device",
                crate::model::TakeBack::New => "home.not_new_device",
            };
            let item = ui.add_enabled(off, egui::Button::new(w.get(key, &[])));
            if item
                .disabled_hint(w.get("home.setup_off_only", &[]))
                .clicked()
            {
                pick = Some(MenuPick::TakeBack);
                ui.close();
            }
        }
        // An add-on's cog stops here: Color… and Rename… (3b, PR 3); the add-ons folder holds it, not the bindings.
        if card.addon.is_some() {
            return;
        }
        // "Buzz on each key" (DESIGN.md "The Screen action", point 10): a device with a motor, On or Off.
        if let Some(mut buzz) = card.buzz {
            let item = ui.checkbox(&mut buzz, w.get("screen.buzz", &[]));
            if item.hint(w.get("screen.buzz_hint", &[])).changed() {
                pick = Some(MenuPick::Buzz(buzz));
                ui.close();
            }
        }
        // "Remove this device…" (H26): Off only, as the setups.
        let item = ui.add_enabled(off, egui::Button::new(w.get("home.forget", &[])));
        if item
            .disabled_hint(w.get("home.setup_off_only", &[]))
            .clicked()
        {
            pick = Some(MenuPick::Forget);
            ui.close();
        }
        // "Ignore this device" (H14): Off only (the engine leaves it out from the next Switch on); not for a device in
        // this profile (take it out first: a profile driving a device left out would make no sense); unticked always,
        // another profile may need it.
        let mut ticked = card.not_used;
        let can = off && (!card.used || card.not_used);
        let hint = match off {
            true => "home.not_used_in_profile",
            false => "home.setup_off_only",
        };
        let item = ui.add_enabled(
            can,
            egui::Checkbox::new(&mut ticked, w.get("home.not_used", &[])),
        );
        let item = item.disabled_hint(w.get(hint, &[]));
        if item.changed() {
            pick = Some(MenuPick::NotUsed(ticked));
            ui.close();
        }
    });
    pick
}

/// The stethoscope (point 5): always there, its color the device's health, its hover line; clicked, its file opens.
fn stethoscope_ui(ui: &mut egui::Ui, w: &Words, card: &DeviceCard, rect: egui::Rect) -> bool {
    let scope = crate::device_file::scope(w, &card.health);
    let crossed = scope.kind == sidestick_doctor::health::Stethoscope::Ignored;
    let color = match scope.level {
        Level::Gray => DARK.faint,
        l => theme::level(l),
    };
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(corner_rect(rect, 1.0))
            .id_salt(("card-scope", card.id)),
    );
    theme::stethoscope(&mut child, CORNER, color, crossed)
        .on_hover_text(scope.hover)
        .clicked()
}

/// The open book of an add-on's card: true when clicked.
fn book_ui(ui: &mut egui::Ui, w: &Words, card: &DeviceCard, rect: egui::Rect) -> bool {
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(corner_rect(rect, 1.0))
            .id_salt(("card-book", card.id)),
    );
    theme::book(&mut child, CORNER)
        .on_hover_text(w.get("catalogue.book", &[]))
        .clicked()
}

/// The device's file (point 5; sketch docs/gui/device-file-first-build.html): floating over home as a stack of cards:
/// its head, each issue, "Now", the history, "Ignore its health". The scroll bar sits right of the cards, never over
/// them. The switches move while Off only.
fn file_card(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    off: bool,
    out: &mut Vec<Command>,
) {
    let Some(id) = homeui.file else { return };
    let Some(card) = home.cards.iter().find(|c| c.id == id) else {
        homeui.file = None;
        return;
    };
    if theme::escape_closes(ctx) {
        homeui.file = None;
        return;
    }
    let file = crate::device_file::file(w, &card.health, card.brand);
    let screen = ctx.content_rect();
    let shade = egui::Area::new(egui::Id::unique("file-shade"))
        .order(egui::Order::Middle)
        .fixed_pos(screen.min)
        .show(ctx, |ui| {
            let (rect, response) = ui.allocate_exact_size(screen.size(), Sense::click());
            ui.painter()
                .rect_filled(rect, 0.0, Color32::from_black_alpha(150));
            response.clicked()
        })
        .inner;
    if shade {
        homeui.file = None;
        return;
    }
    // The cards' width, and the scroll bar's lane right of them.
    const LANE: f32 = theme::SCROLL_LANE;
    // Most of the window's height, a margin above and below for readability; the head's
    // card and its gap.
    const MARGIN: f32 = 20.0;
    const HEAD: f32 = 46.0;
    let width = 620.0_f32.min(screen.width() * 0.92 - LANE).max(360.0);
    let mut close = false;
    // Centered between the margins: its height measured the frame before, per device; a
    // file taller than the room fills it and scrolls.
    let room = screen.height() - 2.0 * MARGIN;
    let measured = egui::Id::unique(("device-file-height", id));
    let last: f32 = ctx.data(|d| d.get_temp(measured)).unwrap_or(room);
    let top = screen.top() + MARGIN + ((room - last) / 2.0).max(0.0);
    let shown = egui::Area::new(egui::Id::unique("device-file"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::CENTER_TOP)
        .fixed_pos(Pos2::new(screen.center().x + LANE / 2.0, top))
        .constrain(false)
        // An area keeps the size of its last frame as its room: its full height given here (else the file stays at its
        // first frame's size).
        .default_size(Vec2::new(width + LANE, screen.height() - 2.0 * MARGIN))
        .show(ctx, |ui| {
            ui.set_width(width + LANE);
            ui.set_max_height(screen.height() - 2.0 * MARGIN);
            ui.spacing_mut().item_spacing.y = 8.0;
            ui.allocate_ui(Vec2::new(width, 0.0), |ui| {
                ui.set_width(width);
                if file_head(ui, w, card, &file) {
                    close = true;
                }
            });
            let body = (screen.height() - 2.0 * MARGIN - HEAD).max(200.0);
            ui.allocate_ui_with_layout(
                Vec2::new(width + LANE, body),
                Layout::top_down(Align::Min),
                |ui| {
                    egui::ScrollArea::vertical()
                        .max_height(body)
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 8.0;
                            if file_body(ui, w, card, &file, off, out) {
                                homeui.setup = Some((card.id, Part::Axes));
                                close = true;
                            }
                        });
                },
            );
        });
    let height = shown.response.rect.height();
    if (height - last).abs() > 0.5 {
        ctx.data_mut(|d| d.insert_temp(measured, height));
        ctx.request_repaint();
    }
    if close {
        homeui.file = None;
    }
}

/// One of the file's cards: the sketch's `.item`, its outline the issue's color (the line's otherwise).
fn file_item<R>(ui: &mut egui::Ui, outline: Color32, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    Frame::new()
        .fill(theme::POP)
        .stroke(Stroke::new(OUTLINE, outline))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// The head: the stethoscope, the device's name beside its color bar, "device file · 1 to look at", the ✕. `true`:
/// closed.
fn file_head(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    file: &crate::device_file::File,
) -> bool {
    let mut close = false;
    Frame::new()
        .fill(theme::POP)
        .stroke(Stroke::new(OUTLINE * 0.5, DARK.muted))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(12, 7))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                let crossed = file.scope.kind == sidestick_doctor::health::Stethoscope::Ignored;
                let color = match file.scope.level {
                    Level::Gray => DARK.faint,
                    l => theme::level(l),
                };
                theme::stethoscope_icon(ui, 20.0, color, crossed);
                ui.add_space(4.0);
                let (bar, _) = ui.allocate_exact_size(Vec2::new(3.0, 18.0), Sense::hover());
                ui.painter()
                    .rect_filled(bar, 0.0, theme::device(card.color));
                ui.label(RichText::new(&card.label).strong());
                let summary = format!("{} · {}", w.get("file.device_file", &[]), file.summary);
                ui.label(RichText::new(summary).color(DARK.muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let x = ui.add(
                        egui::Label::new(RichText::new("✕").color(DARK.muted))
                            .sense(Sense::click()),
                    );
                    if x.on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(w.get("file.close", &[]))
                        .clicked()
                    {
                        close = true;
                    }
                });
            });
        });
    close
}

/// A label and its text, the text wrapping in the room left (the sketch's two-column grid, labels left-aligned).
fn file_row(ui: &mut egui::Ui, label: &str, text: RichText, label_width: f32) {
    ui.horizontal_top(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::new(label_width, 18.0), Sense::hover());
        ui.painter().text(
            rect.left_top() + Vec2::new(0.0, 1.0),
            egui::Align2::LEFT_TOP,
            label,
            egui::TextStyle::Body.resolve(ui.style()),
            DARK.faint,
        );
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            ui.add(egui::Label::new(text).wrap());
        });
    });
}

/// The file's cards below its head. `true`: "Calibration…" or "Calibrate again" clicked (the window opens the setup).
fn file_body(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    file: &crate::device_file::File,
    off: bool,
    out: &mut Vec<Command>,
) -> bool {
    use sidestick_doctor::health::{IssueState, Switch};
    let mut calibrate = false;
    let can_calibrate = !card.axis_list.is_empty() && !card.not_used;
    const LABELS: f32 = 112.0;
    if file.no_baseline {
        file_item(ui, DARK.line, |ui| {
            ui.label(RichText::new(w.get("file.no_baseline", &[])).strong());
            ui.label(RichText::new(w.get("file.no_baseline_line", &[])).color(DARK.muted));
            if can_calibrate {
                let b = ui.add_enabled(off, egui::Button::new(w.get("file.calibrate", &[])));
                if b.disabled_hint(w.get("home.setup_off_only", &[])).clicked() {
                    calibrate = true;
                }
            }
        });
    }
    for issue in &file.issues {
        let (outline, dim) = match issue.state {
            IssueState::Open | IssueState::ReadsThrough => (theme::level(Level::Yellow), false),
            IssueState::Treated => (theme::level(Level::Green), false),
            IssueState::Ignored => (DARK.line, true),
        };
        let text = |t: &str| match dim {
            true => RichText::new(t).color(DARK.faint),
            false => RichText::new(t).color(DARK.muted),
        };
        file_item(ui, outline, |ui| {
            ui.horizontal(|ui| {
                let title = RichText::new(&issue.title).strong();
                ui.label(if dim { title.color(DARK.faint) } else { title });
                if !issue.tag.is_empty() {
                    ui.label(RichText::new(&issue.tag).color(DARK.faint));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(80.0, 18.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let at = match issue.switch {
                                Some(Switch::Ignore) => -1,
                                None => 0,
                                Some(Switch::Treat) => 1,
                            };
                            let hints = if off {
                                [
                                    w.get("file.switch_ignore", &[]),
                                    w.get("file.switch_ignored", &[]),
                                    w.get("file.switch_treat", &[]),
                                    w.get("file.switch_treated", &[]),
                                ]
                            } else {
                                std::array::from_fn(|_| w.get("file.switch_off_only", &[]))
                            };
                            if let Some(to) = theme::three_way(ui, at, true, off, hints) {
                                out.push(Command::SetHealthSwitch {
                                    device: card.id,
                                    axis: issue.axis,
                                    switch: match to {
                                        -1 => Some(Switch::Ignore),
                                        1 => Some(Switch::Treat),
                                        _ => None,
                                    },
                                });
                            }
                        },
                    );
                });
            });
            ui.add_space(2.0);
            file_row(
                ui,
                &w.get("file.part_issue", &[]),
                text(&issue.issue),
                LABELS,
            );
            file_row(
                ui,
                &w.get("file.part_treatment", &[]),
                text(&issue.treatment),
                LABELS,
            );
            // A guess, its words say so ("(a guess)"); no italics.
            file_row(
                ui,
                &w.get("file.part_cause", &[]),
                text(&issue.cause),
                LABELS,
            );
            file_row(ui, &w.get("file.part_fix", &[]), text(&issue.fix), LABELS);
        });
    }
    file_item(ui, DARK.line, |ui| {
        ui.label(RichText::new(w.get("file.now", &[])).strong());
        for (label, said) in &file.now {
            file_row(ui, label, RichText::new(said).color(DARK.muted), LABELS);
        }
        if can_calibrate && !file.no_baseline {
            ui.add_space(4.0);
            let b = ui.add_enabled(
                off,
                egui::Button::new(
                    RichText::new(w.get("file.calibrate_again", &[])).color(DARK.muted),
                ),
            );
            if b.disabled_hint(w.get("home.setup_off_only", &[])).clicked() {
                calibrate = true;
            }
        }
    });
    if !file.history.is_empty() {
        file_item(ui, DARK.line, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(w.get("file.history", &[])).strong());
                ui.label(RichText::new(w.get("file.history_line", &[])).color(DARK.faint));
            });
            for line in &file.history {
                let said = match line.quiet {
                    true => RichText::new(&line.text).color(DARK.faint).italics(),
                    false => RichText::new(&line.text).color(DARK.muted),
                };
                file_row(ui, &line.date, said, 92.0);
            }
        });
    }
    file_item(ui, DARK.line, |ui| {
        ui.horizontal(|ui| {
            let mut ticked = file.ignored;
            let b = ui.add_enabled(
                off,
                egui::Checkbox::new(&mut ticked, w.get("file.ignore_health", &[])),
            );
            let b = b.disabled_hint(w.get("file.switch_off_only", &[]));
            if b.changed() {
                out.push(Command::SetHealthIgnored {
                    device: card.id,
                    ignored: ticked,
                });
            }
            let hint = match file.ignored {
                true => "file.ignore_health_on",
                false => "file.ignore_health_off",
            };
            ui.label(RichText::new(w.get(hint, &[])).color(DARK.faint).small());
        });
    });
    calibrate
}

/// An input as the bring-back question names it: "Y axis", "button 3", "zone Forward", with its mode.
fn input_words(w: &Words, clash: &Clash) -> String {
    let input = match (&clash.zone, clash.input.control) {
        (Some(name), _) => w.get("home.input_zone", &[("name", name)]),
        (None, Control::Axis(a)) => w.get("home.input_axis", &[("axis", &format!("{a:?}"))]),
        (None, Control::Button(n) | Control::Clicks(n)) => {
            w.get("home.input_button", &[("n", &n.to_string())])
        }
        (None, Control::Hat(n)) => w.get("home.input_hat", &[("n", &n.to_string())]),
        (None, Control::Value(n)) => w.get("home.input_value", &[("n", &n.to_string())]),
        (None, Control::Number(n)) => w.get("home.input_number", &[("n", &n.to_string())]),
    };
    match &clash.mode {
        Some(mode) => w.get("home.in_mode", &[("input", &input), ("mode", mode)]),
        None => input,
    }
}

/// One reason, as lines. A missing preset lists where it's used, one line each: links when `links`, the place
/// clicked returned (the list shrinks as the user fixes them: it's rebuilt from the profile).
fn reason_ui(
    ui: &mut egui::Ui,
    w: &Words,
    home: &HomeView,
    r: &Reason,
    links: bool,
    out: &mut Vec<Command>,
) -> Option<Goto> {
    let label = |id: DeviceId| device_label(w, home, id);
    let text = match r {
        // The setup's are the doctor's: one line points to it (go_no_go), never listed here.
        Reason::Setup(f) => crate::wording::setup(w, &f.problem, &label).0,
        // Inputs gone from their device (D11): like a missing preset, each one a link.
        Reason::GoneInputs(places) => {
            let title = w.count("go.gone_inputs", places.len(), &[]);
            return places_ui(ui, w, &label, &title, places, links, Level::Orange).map(Goto::Place);
        }
        // Add-ons used without being in the profile (P22): per add-on, each place a link, then each game state config
        // its states pick (no input to link to: named).
        Reason::AddonsAway(away) => {
            let mut clicked = None;
            for a in away {
                let title = w.get("go.addon_away", &[("addon", &label(a.addon))]);
                let place = places_ui(ui, w, &label, &title, &a.places, links, Level::Orange);
                clicked = clicked.or(place.map(Goto::Place));
                for (_, name) in &a.configs {
                    ui.horizontal(|ui| {
                        ui.add_space(12.0);
                        ui.label(w.get("go.addon_away_config", &[("config", name)]));
                    });
                }
            }
            return clicked;
        }
        // Screens on a device out of the profile, then those two inputs share: each place a link.
        Reason::ScreensAway(away) => {
            let mut clicked = None;
            for a in away {
                let title = w.get("go.screens_away", &[("device", &label(a.device))]);
                let place = places_ui(ui, w, &label, &title, &a.places, links, Level::Orange);
                clicked = clicked.or(place.map(Goto::Place));
            }
            return clicked;
        }
        Reason::ScreensShared(shared) => {
            let mut clicked = None;
            for s in shared {
                let screen = crate::screen_form::place(w, &label(s.screen.device), s.screen.screen);
                let title = w.get("go.screen_shared", &[("screen", &screen)]);
                let place = places_ui(ui, w, &label, &title, &s.places, links, Level::Orange);
                clicked = clicked.or(place.map(Goto::Place));
            }
            return clicked;
        }
        // Conditions reading such an input: each place the stack holding one.
        Reason::GoneReadByConditions(places) => {
            let title = w.count("go.gone_read_by_conditions", places.len(), &[]);
            return places_ui(ui, w, &label, &title, places, links, Level::Orange).map(Goto::Place);
        }
        // LED groups gone from their device (G11): each stack a link, then each mode painting one.
        Reason::LedGroupsGone(gone) => {
            let title = w.count(
                "go.led_groups_gone",
                gone.stacks.len() + gone.modes.len(),
                &[],
            );
            let mut clicked = places_ui(ui, w, &label, &title, &gone.stacks, links, Level::Orange)
                .map(Goto::Place);
            // Each mode a link too, to its LED layer on that device.
            for &(mode, device, ref name) in &gone.modes {
                let text = w.get("go.led_groups_gone_mode", &[("mode", name)]);
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    if links {
                        if ui.link(text).clicked() {
                            clicked = Some(Goto::ModeLeds { mode, device });
                        }
                    } else {
                        ui.label(text);
                    }
                });
            }
            return clicked;
        }
        // Linked axes left alone in their stack (A7): yellow, each "Stick · Y: centered unless …", a link to its stack.
        Reason::AloneLinked(alone) => {
            return alone_ui(ui, w, &label, alone, links).map(Goto::Place);
        }
        // The user's own pictures this PC doesn't have: yellow, each place a link.
        Reason::PicturesGone(gone) => {
            let mut clicked = None;
            for g in gone {
                let title = w.get("go.picture_gone", &[("name", g.picture.words())]);
                let place = places_ui(ui, w, &label, &title, &g.places, links, Level::Yellow);
                clicked = clicked.or(place.map(Goto::Place));
            }
            return clicked;
        }
        // An LED preset missing (point 16): orange, each place a link.
        Reason::LedPresetMissing(missing) => {
            let title = w.get("go.led_preset_missing", &[("name", &missing.name)]);
            return places_ui(ui, w, &label, &title, &missing.places, links, Level::Orange)
                .map(Goto::Place);
        }
        // A macro preset missing (point 9): orange, each place a link.
        Reason::MacroPresetMissing(missing) => {
            let title = w.get("go.macro_preset_missing", &[("name", &missing.name)]);
            return places_ui(ui, w, &label, &title, &missing.places, links, Level::Orange)
                .map(Goto::Place);
        }
        // A saturation preset missing: orange, each place a link.
        Reason::SaturationPresetMissing(missing) => {
            let title = w.get("go.saturation_preset_missing", &[("name", &missing.name)]);
            return places_ui(ui, w, &label, &title, &missing.places, links, Level::Orange)
                .map(Goto::Place);
        }
        Reason::PresetMissing(missing) => {
            let title = w.get("go.preset_missing", &[("name", &missing.name)]);
            return places_ui(ui, w, &label, &title, &missing.places, links, Level::Red)
                .map(Goto::Place);
        }
        // Profile devices marked "Not used": red when required, orange when optional.
        Reason::NotUsedRequired(devices) | Reason::NotUsedOptional(devices) => {
            let names: Vec<String> = devices.iter().map(|d| label(*d)).collect();
            w.count(
                "go.not_used",
                devices.len(),
                &[("devices", &w.list(&names))],
            )
        }
        // No device in the profile.
        Reason::NoDevices => w.get("go.no_devices", &[]),
        // Devices with nothing on vJoy yet: what to do, Pre-map.
        Reason::Unmapped(devices) => {
            let names: Vec<String> = devices.iter().map(|d| label(*d)).collect();
            w.count(
                "go.unmapped",
                devices.len(),
                &[("devices", &w.list(&names))],
            )
        }
        // A broken condition (C13): like a missing preset, each place reading it a link.
        Reason::BrokenCondition(broken) => {
            return broken_ui(ui, w, &label, std::slice::from_ref(broken), links, out)
                .map(Goto::Place);
        }
    };
    // Each reason in its own level's color and shape (DESIGN.md GUI "Levels"): an optional device stays orange.
    let level = r.level();
    ui.add(theme::Signed::new(level, text));
    None
}

/// A device's name, from its card; a device the profile names that nothing on this PC is bound to:
/// "Unknown device" with its ID's first characters, never the bare ID.
pub(crate) fn device_label(w: &Words, home: &HomeView, id: DeviceId) -> String {
    match home.cards.iter().find(|c| c.id == id) {
        Some(c) => c.label.clone(),
        None => {
            let short: String = id.to_string().chars().take(8).collect();
            w.get("home.unknown_device", &[("id", &short)])
        }
    }
}

/// Switch on clicked with an orange or red problem, the setup's or the profile's: the dialog says
/// them first, outlined in the worst one's color. Yellow and lower switch on at once.
pub(crate) fn needs_confirming(home: &HomeView, switching_on: bool) -> bool {
    switching_on
        && home
            .verdict
            .as_ref()
            .is_some_and(|v| v.level() >= Level::Orange)
}

/// "Switch on anyway?" (for every orange or red problem): what's wrong, each in its
/// color, then Switch on anyway (when it can go at all), Open the doctor (when the setup is among them) and Cancel. A
/// red that can never go (vJoy missing, no device) says "can't work yet". Over either view; true when it switched on.
pub fn confirm_switch_on(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) -> bool {
    if !homeui.confirm_on {
        return false;
    }
    let Some(verdict) = home.verdict.as_ref().filter(|v| v.level() >= Level::Orange) else {
        // Fixed meanwhile: nothing to confirm any more.
        homeui.confirm_on = false;
        return false;
    };
    let reasons = verdict.reasons();
    let can_go = verdict.allows(true);
    let setup = reasons.iter().any(|r| matches!(r, Reason::Setup(_)));
    let (mut on, mut close, mut doctor) = (false, false, false);
    let edge = theme::level(verdict.level());
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "confirm-switch-on", edge, 452.0, kind, |ui| {
        // A big title, the problems below, then the buttons (Cancel last on the right).
        let title = match can_go {
            true => "go.confirm_title",
            false => "go.blocked",
        };
        ui.label(
            RichText::new(w.get(title, &[]))
                .sized(TextSize::Title)
                .strong(),
        );
        ui.add_space(10.0);
        for r in reasons {
            reason_ui(ui, w, home, r, false, out);
            ui.add_space(4.0);
        }
        ui.add_space(12.0);
        let ((anyway, to_doctor), cancel) =
            crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                let anyway = can_go && ui.button(w.get("go.anyway", &[])).clicked();
                let to_doctor = setup && ui.button(w.get("go.open_doctor", &[])).clicked();
                (anyway, to_doctor)
            });
        if anyway {
            // Warnings only: a plain Switch on; a block the user may override: "anyway".
            out.push(match verdict.allows(false) {
                true => Command::SwitchOn,
                false => Command::SwitchOnAnyway,
            });
            on = true;
        }
        doctor = to_doctor;
        close = cancel || to_doctor;
        !on && !close
    });
    if doctor {
        homeui.issues.doctor = true;
    }
    if !open {
        homeui.confirm_on = false;
    }
    on
}

/// A line of a card's bottom band clicked: its setup, or "Tell them apart".
enum CardFix {
    Setup(Part),
    TellApart,
    WhichDevice,
    /// Not hidden from games: HidHide and the doctor open.
    Hide,
    /// An add-on's band: its fix.
    Addon(crate::addon_words::AddonFix),
}

/// One card: name and the vJoy devices it drives; brand · optional;
/// online / offline · used / unused; its controls; the bottom band (a problem's fix left, the picture right).
/// An unused device is grayed, with a dashed outline.
/// `done_flash`: its setup was just applied, all axes calibrated: a green "Setup done" for a moment instead of the
/// yellow lines.
fn card_ui(
    ui: &mut egui::Ui,
    w: &Words,
    card: &DeviceCard,
    example: bool,
    done_flash: bool,
    off: bool,
    // Hidden from us by HidHide; not hidden from games (its finding's level).
    (hidden, not_hidden): (bool, Option<Level>),
) -> (egui::Response, Option<CardFix>, f32) {
    // Hidden from us only says something about a missing device the profile uses.
    let hidden = hidden && card.used && card.state == CardState::Missing;
    let mut line_clicked = None;
    let color = theme::device(card.color);
    let (rect, response) = ui.allocate_exact_size(CARD_SIZE, Sense::click());
    let painter = ui.painter_at(rect.expand(2.0));
    painter.rect_filled(rect, CornerRadius::same(RADIUS), DARK.card);
    if card.addon.is_some() {
        theme::addon_stripes(&painter, rect, f32::from(RADIUS));
    }
    // A card follows its device's state: a missing or gone device the profile uses looks like an unused one (dashed
    // gray, grayed text), with its warning in red inside; that red is what tells it from an unused card. A short
    // dropout keeps the card as it is, "offline" in orange: it may come back by itself.
    // An add-on not connected isn't missing: its game closed is the usual case (it keeps its color, like any
    // other); its band says what's wrong.
    let absent = matches!(
        card.state,
        CardState::Gone | CardState::Missing | CardState::Held(_)
    ) && card.addon.is_none();
    if card.used && !absent {
        painter.rect_stroke(
            rect,
            CornerRadius::same(RADIUS),
            Stroke::new(OUTLINE, color),
            egui::StrokeKind::Inside,
        );
    } else {
        let r = rect.shrink(0.5);
        let corners = [
            r.left_top(),
            r.right_top(),
            r.right_bottom(),
            r.left_bottom(),
            r.left_top(),
        ];
        painter.extend(Shape::dashed_line(
            &corners,
            Stroke::new(OUTLINE, DARK.line),
            5.0,
            4.0,
        ));
    }
    let muted = DARK.muted;
    // Not used, even in a profile that has it: dimmed all the same, its band saying the profile needs it.
    let lively = card.used && !absent && !card.not_used;
    let (name_color, text_color) = if lively {
        (color, DARK.text)
    } else if card.not_used {
        // Ignored (H14): dimmer than an unused card.
        (DARK.faint, DARK.faint)
    } else {
        (muted, muted)
    };
    let orange = theme::level(Level::Orange);
    // An optional device missing never blocks: its warning is orange, not red.
    let alarm_level = match card.state {
        CardState::Missing => CardState::Missing.level(card.optional),
        _ => CardState::Gone.level(card.optional),
    };
    let alarm = theme::level(alarm_level);
    let inner = rect.shrink2(Vec2::new(16.0, 14.0));
    let mut content = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    let ui = &mut content;
    ui.spacing_mut().item_spacing = Vec2::new(6.0, 2.0);
    // The name a point over a heading, the line under it a point under the body.
    // An add-on's own lines (`docs/gui/addon-card.html`): "{game} telemetry", "SideStick add-on for 4.5", its counts.
    let addon_lines = card.addon.as_ref().map(|a| crate::addon_words::lines(w, a));
    let name = (addon_lines.as_ref()).map_or(card.label.as_str(), |(n, _, _)| n.as_str());
    ui.add(
        egui::Label::new(
            RichText::new(name)
                .color(name_color)
                .strong()
                .size(TextSize::Heading.px() + 1.0),
        )
        .truncate(),
    );
    let mut sub: Vec<String> = Vec::new();
    // Windows' name under ours, when it has one of its own (the doctor and HidHide still say Windows').
    if let Some(n) = &card.windows_name {
        sub.push(n.clone());
    }
    if let Some(b) = card.brand {
        sub.push(b.to_string());
    }
    if let Some((_, s, _)) = &addon_lines {
        sub.push(s.clone());
    }
    // Its room kept with nothing to say (a maker we don't know): the lines, the ⊕ / ⊖ and "Optional" at the same height on every
    // card.
    let sub = match sub.is_empty() {
        true => " ".to_string(),
        false => sub.join(" · "),
    };
    ui.add(
        egui::Label::new(
            RichText::new(sub)
                .color(muted)
                .size(TextSize::Body.px() - 1.0),
        )
        .truncate(),
    );
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let addon_status = (card.addon.as_ref()).map(|a| {
            let (word, level) = crate::addon_words::status(w, a, card.used);
            (word, level.map_or(muted, theme::level))
        });
        let (status, c) = match card.state {
            _ if addon_status.is_some() => addon_status.clone().unwrap_or_default(),
            CardState::Online => (
                w.get("home.online", &[]),
                if card.used { DARK.ok } else { muted },
            ),
            CardState::Dropout => (
                w.get("home.offline", &[]),
                if card.used { orange } else { muted },
            ),
            CardState::Gone => (
                w.get("home.gone", &[]),
                if card.used { alarm } else { muted },
            ),
            CardState::Missing if hidden => (w.get("home.hidden", &[]), orange),
            // Orange in a profile or not: it's plugged in and does nothing. Not when it's ignored.
            CardState::Held(by) => (
                w.get(crate::wording::held_word(by), &[]),
                if card.not_used { muted } else { orange },
            ),
            CardState::Missing => (
                w.get("home.offline", &[]),
                if card.used { alarm } else { muted },
            ),
        };
        ui.label(RichText::new(status).color(c));
        let use_word = if card.used {
            w.get("home.used", &[])
        } else {
            w.get("home.unused", &[])
        };
        ui.label(RichText::new(format!(" · {use_word}")).color(text_color));
        // Its vJoy devices, in the status line (top right, the ⊕ / ⊖ would sit on them).
        // Discreet: the text color at 50 %.
        if !card.vjoy.is_empty() {
            let list: Vec<String> = card.vjoy.iter().map(u8::to_string).collect();
            let vjoy = w.get("status.vjoy", &[("list", &w.list(&list))]);
            ui.label(RichText::new(format!(" · {vjoy}")).color(DARK.text.gamma_multiply(0.5)));
        }
    });
    let counts = (addon_lines.as_ref()).map_or_else(|| controls(w, card), |(_, _, c)| c.clone());
    let row = ui.label(RichText::new(counts).color(muted)).rect.center().y;
    // The bottom band: a problem and its fix (the picture's place stays empty for now), left of the cog and the
    // stethoscope (point 6).
    let band = egui::Rect::from_min_max(
        Pos2::new(inner.left(), inner.bottom() - BAND),
        inner.right_bottom() - Vec2::new(CORNER_WIDTH - 12.0, 0.0),
    );
    let warning =
        |key: &str, args: &[(&str, &str)]| theme::Signed::new(alarm_level, w.get(key, args));
    if let Some(addon) = &card.addon {
        // An add-on: its band says why it's quiet, what it waits for or a failure with its fix (a link, On or Off).
        // An unused one doesn't run: nothing to say.
        // One found while On says it starts at the next Switch on, used or not.
        if let Some((level, text, fix)) = (card.used || addon.next_on)
            .then(|| crate::addon_words::band(w, addon, !card.optional))
            .flatten()
        {
            // As the other cards' fixes: from the band's bottom, left, the underline under the words only (centered on the
            // whole band, it would run the card's width).
            let up = egui::Rect::from_min_max(
                Pos2::new(band.left(), band.bottom() - BAND),
                band.right_bottom(),
            );
            let mut child = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(up)
                    .layout(Layout::bottom_up(Align::Min)),
            );
            let line = child.add(theme::Signed::new(level, text).sense(Sense::click()));
            if let Some(fix) = fix {
                let line = line.on_hover_cursor(egui::CursorIcon::PointingHand);
                if line.hovered() {
                    child.painter().line_segment(
                        [line.rect.left_bottom(), line.rect.right_bottom()],
                        Stroke::new(1.0, theme::level(level)),
                    );
                }
                if line.clicked() {
                    line_clicked = Some(CardFix::Addon(fix));
                }
            }
        }
    } else if example {
        let text = w.get("home.example_problem", &[]);
        ui.put(band, theme::Signed::new(Level::Orange, text));
    } else if card.used && card.not_used {
        // In this profile and marked Not used: red when required, orange when optional, as on
        // go / no-go.
        let key = match card.optional {
            true => "home.not_used_optional_here",
            false => "home.not_used_needed_here",
        };
        ui.put(band, warning(key, &[]));
    } else if let Some(doubt) = card.doubt.filter(|_| absent && !card.not_used) {
        // One like it is plugged in (DESIGN.md "Which device is this?"): "plugged in?" isn't the question. Red when the
        // profile needs it, orange when optional or unused.
        let level = match card.used {
            true => alarm_level,
            false => Level::Orange,
        };
        let line = match doubt {
            crate::model::Doubt::WhichDevice => {
                (CardFix::WhichDevice, level, w.get("home.doubt_fix", &[]))
            }
            crate::model::Doubt::Twins => (CardFix::TellApart, level, w.get("home.twin_fix", &[])),
        };
        line_clicked = fix_lines(ui, w, band, vec![line], off);
    } else if let CardState::Held(by) = card.state
        && !card.not_used
    {
        let text = w.get(crate::wording::held_fix(by), &[]);
        ui.put(band, theme::Signed::new(Level::Orange, text));
    } else if card.used && card.state == CardState::Gone {
        ui.put(
            band,
            warning("home.gone_fix", &[("grace", &GRACE.as_secs().to_string())]),
        );
    } else if hidden {
        let text = w.get("home.hidden_fix", &[]);
        ui.put(band, theme::Signed::new(Level::Orange, text));
    } else if card.used && card.state == CardState::Missing && !card.optional {
        ui.put(band, warning("home.not_found", &[]));
    } else if card.not_used {
        // Ignored (H14): no warnings, only what it is. Left-aligned (`put` would spread it across
        // the card).
        let mut child = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(band)
                .layout(Layout::top_down(Align::Min)),
        );
        child.add(
            egui::Label::new(RichText::new(w.get("home.not_used_line", &[])).color(DARK.faint))
                .wrap(),
        );
    } else if done_flash {
        let text = w.get("home.setup_done", &[]);
        ui.put(band, theme::Signed::new(Level::Green, text));
    } else if not_hidden.is_some()
        || card.twin_warning.is_some()
        || (!card.axes_setup_done())
        || (card.leds && !card.led_setup)
    {
        // The device's setup unfinished (point 9, step 4; G12): yellow, one line per setup, above the tick and the
        // cog; not a profile finding. Each line is a link to its setup (the warning and
        // its fix in one place), Off only.
        // Twins not told apart first, at the doctor's level (a warning on each one's card).
        let mut lines = Vec::new();
        if let Some(level) = not_hidden {
            lines.push((CardFix::Hide, level, w.get("home.not_hidden_fix", &[])));
        }
        if let Some(level) = card.twin_warning {
            lines.push((CardFix::TellApart, level, w.get("home.twin_fix", &[])));
        }
        if !card.axes_setup_done() {
            let text = w.get("home.axes_setup", &[]);
            lines.push((CardFix::Setup(Part::Axes), Level::Yellow, text));
        }
        if card.leds && !card.led_setup {
            let text = w.get("home.led_setup", &[]);
            lines.push((CardFix::Setup(Part::Leds), Level::Yellow, text));
        }
        line_clicked = fix_lines(ui, w, band, lines, off);
    } else if !card.used {
        // A removed device: its parked stacks, and what still reads it (off while it's out).
        let mut notes = Vec::new();
        if let Some(p) = &card.parked {
            let n = p.preview.as_ref().map_or(0, |p| p.stacks);
            notes.push(w.count("home.parked", n, &[("date", &p.date)]));
        }
        if card.read_elsewhere > 0 {
            notes.push(w.count("home.read_elsewhere", card.read_elsewhere, &[]));
        }
        if !notes.is_empty() {
            ui.put(
                band,
                egui::Label::new(RichText::new(notes.join("\n")).color(muted)).wrap(),
            );
        }
    }
    (response, line_clicked, row)
}

/// The band's fix lines, each a link, Off only.
fn fix_lines(
    ui: &mut egui::Ui,
    w: &Words,
    band: egui::Rect,
    lines: Vec<(CardFix, Level, String)>,
    off: bool,
) -> Option<CardFix> {
    let mut clicked = None;
    // From the band's bottom up, so two lines sit above a used card's tick, never over it.
    let up = egui::Rect::from_min_max(
        Pos2::new(band.left(), band.bottom() - BAND),
        band.right_bottom(),
    );
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(up)
            .layout(Layout::bottom_up(Align::Min)),
    );
    child.spacing_mut().item_spacing.y = 0.0;
    for (fix, level, text) in lines.into_iter().rev() {
        let line = child.add(theme::Signed::new(level, text).sense(Sense::click()));
        let line = match off {
            true => line.on_hover_cursor(egui::CursorIcon::PointingHand),
            false => line.on_hover_text(w.get("home.setup_off_only", &[])),
        };
        // Why it matters, in a line.
        let line = match fix {
            CardFix::Hide => line.hint(w.get("home.not_hidden_hint", &[])),
            _ => line,
        };
        if off && line.hovered() {
            child.painter().line_segment(
                [line.rect.left_bottom(), line.rect.right_bottom()],
                Stroke::new(1.0, theme::level(level)),
            );
        }
        if off && line.clicked() {
            clicked = Some(fix);
        }
    }
    clicked
}

fn controls(w: &Words, card: &DeviceCard) -> String {
    let mut parts = Vec::new();
    if card.axes > 0 {
        parts.push(w.count("home.axes", card.axes, &[]));
    }
    if card.buttons > 0 {
        parts.push(w.count("home.buttons", usize::from(card.buttons), &[]));
    }
    if card.hats > 0 {
        parts.push(w.count("home.hats", usize::from(card.hats), &[]));
    }
    parts.join(" · ")
}

fn dialogs(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    match &home.pre_map {
        Some(view) => crate::pre_map_dialog::show(
            ctx,
            w,
            view,
            &mut homeui.pre_map_closing,
            &mut homeui.pre_map_warning,
            out,
        ),
        None => {
            homeui.pre_map_closing = false;
            homeui.pre_map_warning = false;
        }
    }
    match &home.games {
        Some(view) => crate::games_dialog::show(
            ctx,
            w,
            view,
            &mut homeui.games_closing,
            &mut homeui.games_show_all,
            out,
        ),
        None => homeui.games_closing = false,
    }
    bring_back(ctx, w, home, homeui, out);
    remove(ctx, w, home, homeui, out);
    rename(ctx, w, home, homeui, out);
    delete_profile(ctx, w, home, homeui, out);
    broken_dialog(ctx, w, home, homeui, out);
    if let Some(name) = &mut homeui.new_profile {
        // A name already taken says so here, the field outlined in orange, and Create waits (else it isn't clear
        // whether a profile was made).
        let taken = home.name_taken(name);
        let fresh = !std::mem::replace(&mut homeui.new_profile_shown, true);
        let kind = crate::dialog::Kind::Form;
        let open = crate::dialog::show(ctx, "new-profile", DARK.muted, 352.0, kind, |ui| {
            crate::dialog::title(ui, w.get("home.new_title", &[]));
            ui.add_space(8.0);
            let orange = taken.then(|| theme::level(Level::Orange));
            let edit = theme::outlined(ui, orange, |ui| {
                theme::name_field(ui, name, ui.available_width(), fresh)
            });
            if taken {
                ui.label(
                    RichText::new(w.get("home.name_taken", &[])).color(theme::level(Level::Orange)),
                );
            }
            ui.add_space(8.0);
            let can = !taken && !name.trim().is_empty();
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let (create, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                ui.add_enabled(can, egui::Button::new(w.get("home.create", &[])))
                    .clicked()
            });
            if (create || enter) && can {
                out.push(Command::NewProfile(name.trim().to_string()));
                return false;
            }
            // Enter on a name taken: the field keeps the keyboard, to change it.
            if enter {
                edit.request_focus();
            }
            !cancel
        });
        if !open {
            homeui.new_profile = None;
        }
    }
    if homeui.new_profile.is_none() {
        homeui.new_profile_shown = false;
    }
}

/// The engine's switch: a toggle, green with its knob right when on; half way while
/// switching. Grayed when go / no-go doesn't allow it.
pub(crate) fn engine_switch(
    ui: &mut egui::Ui,
    state: EngineState,
    enabled: bool,
) -> egui::Response {
    let size = Vec2::new(46.0, 24.0);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(size, sense);
    let target = match state {
        EngineState::Off => 0.0,
        EngineState::On => 1.0,
        EngineState::Starting | EngineState::Stopping => 0.5,
    };
    let t = ui.ctx().animate_value_with_time(response.id, target, 0.15);
    let on_color = DARK.ok;
    let track = if t > 0.0 {
        lerp_color(DARK.line, on_color, t)
    } else {
        DARK.line
    };
    let fade = |c: Color32| if enabled { c } else { c.gamma_multiply(0.4) };
    let radius = size.y / 2.0;
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(radius as u8), fade(track));
    if response.hovered() && enabled {
        p.rect_stroke(
            rect,
            CornerRadius::same(radius as u8),
            Stroke::new(OUTLINE, DARK.text),
            egui::StrokeKind::Outside,
        );
    }
    let x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), t);
    p.circle_filled(Pos2::new(x, rect.center().y), radius - 3.0, fade(DARK.text));
    response
}

fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let mix = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
}

/// Go / no-go while Off, as a popover under the switch, over the cards: a message never moves a GUI element
/// (DESIGN.md "Tutorials", global rule). The problems are on their device's cards too. On home and in the
/// device view; a missing preset's places are links, the one clicked returned. It starts under
/// the switch and floats: dragged by its frame, out of the way while fixing what it lists, it stays where it was
/// put, on both views.
///
/// It lists the **profile's** problems only (DESIGN.md GUI "Levels"): the setup's are the doctor's, never here. While Off
/// it opens by itself when Switch on can't (fully) work; while On only from the footer (`issues.open`), with the
/// profile's last check, never by itself mid-game.
pub(crate) fn go_no_go(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    issues: &mut Issues,
    (state, why): (EngineState, Option<&str>),
    switch: egui::Rect,
    out: &mut Vec<Command>,
) -> Option<Goto> {
    let off = state == EngineState::Off;
    // The profile's findings only: the setup's are the doctor's (they relate to the setup, not the
    // profile); a Switch on the setup refuses opens the doctor.
    let profile = issues.profile();
    let title = match () {
        _ if off && profile.iter().any(|r| r.level().blocks_on()) => Some("go.blocked"),
        _ if off && !profile.is_empty() => Some("go.partly"),
        _ if issues.open => Some("go.profile_title"),
        _ => None,
    };
    let shown: Vec<Reason> = issues.shown().cloned().collect();
    // Off, with everything left dismissed: it stays closed until a change.
    let all_dismissed = off && !issues.open && shown.is_empty();
    // Not by itself while a tip is up: it comes once the tip is closed.
    if issues.hold && !issues.open && why.is_none() {
        return None;
    }
    // Stopped by itself: said here too, until it's switched on again.
    if (title.is_none() || all_dismissed) && why.is_none() {
        return None;
    }
    let level = if why.is_some() {
        Level::Red
    } else {
        Level::worst(shown.iter().map(Reason::level))
    };
    let mut clicked = None;
    egui::Area::new(egui::Id::unique("go-no-go"))
        .order(egui::Order::Foreground)
        .pivot(egui::Align2::RIGHT_TOP)
        .default_pos(Pos2::new(switch.right(), switch.bottom() + 10.0))
        .movable(true)
        .constrain(true)
        .show(ctx, |ui| {
            Frame::new()
                .stroke(Stroke::new(OUTLINE, theme::level(level)))
                .corner_radius(CornerRadius::same(RADIUS))
                .inner_margin(Margin::symmetric(14, 10))
                .fill(DARK.card)
                .show(ui, |ui| {
                    ui.set_max_width(340.0);
                    if let Some(why) = why {
                        ui.label(
                            RichText::new(w.get("engine.stopped_by_itself", &[]))
                                .color(theme::level(Level::Red))
                                .strong(),
                        );
                        ui.label(why);
                    }
                    if let Some(title) = title {
                        ui.label(
                            RichText::new(w.get(title, &[]))
                                .color(theme::level(level))
                                .strong(),
                        );
                    }
                    for r in &shown {
                        if let Some(place) = reason_ui(ui, w, home, r, true, out) {
                            clicked = Some(place);
                        }
                    }
                    if issues.open && issues.profile().is_empty() {
                        ui.add(theme::Signed::new(
                            Level::Green,
                            w.get("go.profile_ok", &[]),
                        ));
                    }
                    if issues.can_dismiss() || issues.open {
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            if issues.can_dismiss()
                                && ui.button(w.get("go.dismiss_all", &[])).clicked()
                            {
                                issues.dismiss_all();
                            }
                            if issues.open && ui.button(w.get("go.close", &[])).clicked() {
                                issues.open = false;
                            }
                        });
                    }
                });
        });
    clicked
}

/// "Add to profile" on a device with parked stacks (DESIGN.md "GUI", use case 3) or with axes of its own there: bring them back? An
/// input that got a new stack meanwhile is asked: keep the new one, or take the parked one. What comes back with them (a
/// mode, a macro deleted meanwhile, P17) is named, and what "Add without them" takes with it (P25).
fn bring_back(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    let Some((device, choices)) = &mut homeui.bring_back else {
        return;
    };
    let Some(card) = (home.cards.iter()).find(|c| c.id == *device && c.asks_back()) else {
        homeui.bring_back = None;
        return;
    };
    // What goes without them.
    let without = |ui: &mut egui::Ui| {
        let Some(own) = &card.own_axes else { return };
        ui.add_space(6.0);
        for line in crate::own_axes_words::lines(w, own, card.parked.is_some()) {
            crate::dialog::text(ui, line);
            ui.add_space(4.0);
        }
        if !own.breaks.is_empty() {
            let label = |id: DeviceId| device_label(w, home, id);
            broken_ui(ui, w, &label, &own.breaks, false, &mut Vec::new());
        }
    };
    let device = *device;
    let mut close = false;
    // Yellow, as every question that may not be what was meant.
    let kind = crate::dialog::Kind::Form;
    let open = crate::dialog::show(ctx, "bring-back", theme::YELLOW, 452.0, kind, |ui| {
        match card.parked.as_ref().map(|p| (p, &p.preview)) {
            // Nothing parked: only axes made from its buttons.
            None => {
                let own = card.own_axes.as_ref().map_or(&[][..], |o| &o.names);
                let names = w.list(own);
                let args = [("device", card.label.as_str()), ("names", &names)];
                crate::dialog::title(ui, w.count("home.bring_axes_title", own.len(), &args));
                without(ui);
                ui.add_space(6.0);
                let (_, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                    if theme::suggested(ui, w.get("home.bring_back", &[])).clicked() {
                        out.push(Command::AddDevices(vec![device]));
                        close = true;
                    }
                    if ui.button(w.get("home.add_without", &[])).clicked() {
                        out.push(Command::AddAfresh(device));
                        close = true;
                    }
                });
                close |= cancel;
            }
            Some((parked, Ok(preview))) => {
                crate::dialog::title(
                    ui,
                    w.count(
                        "home.bring_back_title",
                        preview.stacks,
                        &[("device", &card.label)],
                    ),
                );
                ui.label(
                    RichText::new(w.get("home.parked_on", &[("date", &parked.date)]))
                        .color(DARK.muted),
                );
                let also: Vec<String> = preview
                    .modes
                    .iter()
                    .map(|n| w.get("home.also_mode", &[("name", n)]))
                    .chain(
                        preview
                            .macros
                            .iter()
                            .map(|n| w.get("home.also_macro", &[("name", n)])),
                    )
                    .chain(
                        preview
                            .sequences
                            .iter()
                            .map(|n| w.get("home.also_sequence", &[("name", n)])),
                    )
                    .collect();
                if !also.is_empty() {
                    ui.add_space(6.0);
                    ui.label(w.get("home.also_back", &[("list", &w.list(&also))]));
                }
                for (clash, take) in preview.clashes.iter().zip(choices.iter_mut()) {
                    ui.add_space(8.0);
                    ui.label(w.get("home.clash", &[("input", &input_words(w, clash))]));
                    ui.horizontal(|ui| {
                        ui.radio_value(take, false, w.get("home.keep_new", &[]));
                        ui.radio_value(take, true, w.get("home.take_parked", &[]));
                    });
                }
                without(ui);
                ui.add_space(10.0);
                let (_, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                    // Suggested: it brings back what its zones' conditions lost.
                    if theme::suggested(ui, w.get("home.bring_back", &[])).clicked() {
                        out.push(Command::BringBack {
                            device,
                            take_parked: choices.clone(),
                        });
                        close = true;
                    }
                    if ui.button(w.get("home.add_without", &[])).clicked() {
                        out.push(Command::AddAfresh(device));
                        close = true;
                    }
                });
                close |= cancel;
            }
            Some((_, Err(why))) => {
                crate::dialog::title(
                    ui,
                    w.get("home.cant_bring_back", &[("device", &card.label)]),
                );
                ui.label(RichText::new(why).color(DARK.muted));
                without(ui);
                ui.add_space(10.0);
                let (_, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
                    if ui.button(w.get("home.add_without", &[])).clicked() {
                        out.push(Command::AddAfresh(device));
                        close = true;
                    }
                });
                close |= cancel;
            }
        }
        !close
    });
    if !open {
        homeui.bring_back = None;
    }
}

/// A title in gray, so the places below stand out, after its red shape (a missing preset, a
/// broken condition: both red, DESIGN.md GUI "Levels"), then one line per place: links when `links`, the one
/// clicked returned.
fn places_ui(
    ui: &mut egui::Ui,
    w: &Words,
    label: &dyn Fn(DeviceId) -> String,
    title: &str,
    places: &[Place],
    links: bool,
    level: Level,
) -> Option<Place> {
    ui.add(theme::Signed::new(level, title).text_color(DARK.muted));
    let mut clicked = None;
    for &(mode, input) in places {
        let text = w.get(
            "go.place",
            &[
                ("device", &label(input.device)),
                ("input", &crate::describe::input(w, input.control)),
            ],
        );
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            if links {
                if ui.link(text).clicked() {
                    clicked = Some((mode, input));
                }
            } else {
                ui.label(text);
            }
        });
    }
    clicked
}

/// The linked axes left alone in their stack (A7): a yellow title, then "Stick · Y: centered
/// unless Button 2 or Button 3 is held" per stack, links when `links` (the one clicked returned).
fn alone_ui(
    ui: &mut egui::Ui,
    w: &Words,
    label: &dyn Fn(DeviceId) -> String,
    alone: &[sidestick_core::go::AloneLinked],
    links: bool,
) -> Option<Place> {
    let title = w.count("go.alone_linked", alone.len(), &[]);
    ui.add(theme::Signed::new(Level::Yellow, title).text_color(DARK.muted));
    let mut clicked = None;
    for a in alone {
        let (mode, input) = a.place;
        let device = |id: DeviceId| Some(label(id));
        let zone = |z: usize| a.zones.get(z).map(|n| (n.clone(), None));
        let names = crate::shared_words::Names {
            device: &device,
            zone: &zone,
        };
        let place = w.get(
            "go.place",
            &[
                ("device", &label(input.device)),
                ("input", &crate::describe::input(w, input.control)),
            ],
        );
        let why = crate::shared_words::alone(w, &a.when, &names);
        let text = w.get("go.alone_place", &[("place", &place), ("why", &why)]);
        ui.horizontal(|ui| {
            ui.add_space(12.0);
            if links {
                if ui.link(text).clicked() {
                    clicked = Some((mode, input));
                }
            } else {
                ui.label(text);
            }
        });
    }
    clicked
}

/// Broken conditions (C13), or the ones an edit would break: per zone or merge, "Zone "Hard" is gone: these
/// conditions read it as off:", then their places (links when `links`, the one clicked returned).
pub(crate) fn broken_ui(
    ui: &mut egui::Ui,
    w: &Words,
    label: &dyn Fn(DeviceId) -> String,
    broken: &[BrokenCondition],
    links: bool,
    out: &mut Vec<Command>,
) -> Option<Place> {
    let mut clicked = None;
    for b in broken {
        let title = w.get("go.zone_broken", &[("name", &b.name)]);
        clicked = places_ui(ui, w, label, &title, &b.places, links, Level::Red).or(clicked);
        // C16: a merge's copy gone, the axis's own zone there: offered, done only on the click (an edit, Ctrl+Z).
        if let Some(zone) = b.instead.as_ref().filter(|_| links) {
            ui.horizontal(|ui| {
                ui.add_space(12.0);
                let read = ui
                    .link(w.get("go.read_instead", &[("zone", zone)]))
                    .on_hover_text(w.get("go.read_instead_hint", &[("zone", zone)]));
                if read.clicked() {
                    out.push(Command::ReadInstead {
                        gone: b.name.clone(),
                        zone: zone.clone(),
                    });
                }
            });
        }
    }
    clicked
}

/// "Remove from profile" on a device whose zones conditions read (P16, as Delete merge): told
/// what it breaks, then the user chooses. Red: it warrants a no-go (DESIGN.md "Levels").
/// The profile list's width: room for long names and the two buttons.
const PROFILE_LIST: f32 = 300.0;

/// "Delete profile?": what goes and what stays, then "Archive a copy, then delete" (the
/// suggested choice), "Delete" (red) or Cancel.
fn delete_profile(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    let Some((index, line)) = homeui
        .delete_profile
        .and_then(|i| home.profiles.get(i).map(|p| (i, p)))
    else {
        homeui.delete_profile = None;
        return;
    };
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "delete-profile", red, 460.0, kind, |ui| {
        crate::dialog::title(
            ui,
            w.get("home.delete_profile_title", &[("name", &line.name)]),
        );
        ui.add_space(6.0);
        crate::dialog::text(ui, w.get("home.delete_profile_effect", &[]));
        let mut open = true;
        ui.add_space(10.0);
        let (_, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
            if theme::suggested(ui, w.get("home.delete_profile_export", &[])).clicked() {
                out.push(Command::DeleteProfile {
                    index,
                    export: true,
                });
                open = false;
            }
            let delete =
                egui::Button::new(RichText::new(w.get("home.delete_profile", &[])).color(red))
                    .stroke(Stroke::new(OUTLINE, red));
            if ui.add(delete).clicked() {
                out.push(Command::DeleteProfile {
                    index,
                    export: false,
                });
                open = false;
            }
        });
        open && !cancel
    });
    if !open {
        homeui.delete_profile = None;
    }
}

/// "Remove this device…" (EDGE_CASES H26; DESIGN.md "The card's cog"): what goes and what stays, listed exactly, Delete
/// in red; no name to type. Not readable files: said in red, Delete grayed.
pub(crate) fn forget(
    ctx: &egui::Context,
    w: &Words,
    view: Option<&crate::model::ForgetView>,
    out: &mut Vec<Command>,
) {
    let Some(v) = view else {
        return;
    };
    let red = theme::level(Level::Red);
    let kind = crate::dialog::Kind::Question;
    let bullets = |ui: &mut egui::Ui, lines: Vec<String>| {
        for line in lines {
            crate::dialog::text(ui, format!("•  {line}"));
        }
    };
    let open = crate::dialog::show(ctx, "forget-device", red, 480.0, kind, |ui| {
        crate::dialog::title(ui, w.get("home.forget_title", &[("device", &v.name)]));
        ui.add_space(8.0);
        crate::dialog::text(ui, w.get("home.forget_goes", &[]));
        bullets(ui, crate::forget_words::goes(w, v));
        let stays = crate::forget_words::stays(w, v);
        if !stays.is_empty() {
            ui.add_space(8.0);
            crate::dialog::text(ui, w.get("home.forget_stays_head", &[]));
            bullets(ui, stays);
        }
        ui.add_space(8.0);
        if v.plugged {
            // Sky blue: look here, the Delete waits for it.
            let plugged = RichText::new(w.get("home.forget_plugged", &[])).color(theme::HINT);
            ui.add(egui::Label::new(plugged).wrap());
            ui.add_space(6.0);
        }
        crate::dialog::text(ui, w.get("home.forget_copy", &[]));
        if !v.unread.is_empty() {
            ui.add_space(6.0);
            let files = v.unread.join(", ");
            ui.label(RichText::new(w.get("home.forget_unread", &[("files", &files)])).color(red));
        }
        let mut open = true;
        ui.add_space(10.0);
        let (yes, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
            let delete =
                egui::Button::new(RichText::new(w.get("home.forget_delete", &[])).color(red))
                    .stroke(Stroke::new(OUTLINE, red));
            ui.add_enabled(v.unread.is_empty() && !v.plugged, delete)
                .clicked()
        });
        if yes {
            out.push(Command::Forget(std::sync::Arc::new(v.clone())));
            open = false;
        }
        open && !cancel
    });
    if !open && !out.iter().any(|c| matches!(c, Command::Forget(_))) {
        out.push(Command::ForgetAsk(None));
    }
}

fn remove(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    let Some(card) = homeui
        .remove
        .and_then(|id| home.cards.iter().find(|c| c.id == id))
    else {
        homeui.remove = None;
        return;
    };
    let red = theme::level(Level::Red);
    let label = |id: DeviceId| device_label(w, home, id);
    let kind = crate::dialog::Kind::Question;
    let open = crate::dialog::show(ctx, "remove-device", red, 460.0, kind, |ui| {
        crate::dialog::title(ui, w.get("home.remove_title", &[("device", &card.label)]));
        ui.add_space(6.0);
        if !card.breaks.is_empty() {
            crate::dialog::text(ui, w.get("home.remove_breaks", &[]));
            ui.add_space(6.0);
            broken_ui(ui, w, &label, &card.breaks, false, &mut Vec::new());
        }
        // An add-on (P22): what other devices use from it, in red, as the conditions above.
        for a in &card.breaks_away {
            crate::dialog::text(ui, w.get("home.remove_away", &[]));
            ui.add_space(6.0);
            let title = w.count(
                "home.remove_away_places",
                a.places.len() + a.configs.len(),
                &[],
            );
            places_ui(ui, w, &label, &title, &a.places, false, Level::Red);
            for (_, name) in &a.configs {
                ui.horizontal(|ui| {
                    ui.add_space(12.0);
                    ui.label(w.get("go.addon_away_config", &[("config", name)]));
                });
            }
        }
        let mut open = true;
        ui.add_space(10.0);
        let (yes, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
            let yes = egui::Button::new(RichText::new(w.get("home.remove_anyway", &[])).color(red))
                .stroke(Stroke::new(OUTLINE, red));
            ui.add(yes).clicked()
        });
        if yes {
            out.push(Command::RemoveDevice(card.id));
            open = false;
        }
        open && !cancel
    });
    if !open {
        homeui.remove = None;
    }
}

/// The name a card shows: an add-on's own or the user's, else its label.
fn shown_name(w: &Words, card: &DeviceCard) -> String {
    match &card.addon {
        Some(a) => crate::addon_words::lines(w, a).0,
        None => card.label.clone(),
    }
}

/// "Rename…" (DESIGN.md "Device identity", Label): a form, the field selected, Enter confirms; a name
/// taken said under the field as it's typed (the core's rule); empty gives Windows' name back.
fn rename(
    ctx: &egui::Context,
    w: &Words,
    home: &HomeView,
    homeui: &mut HomeUi,
    out: &mut Vec<Command>,
) {
    use sidestick_core::bindings::{RenameError, name_for};
    let Some((id, typed, first)) = homeui.renaming.as_mut() else {
        return;
    };
    let Some(card) = home.cards.iter().find(|c| c.id == *id) else {
        homeui.renaming = None;
        return;
    };
    // An add-on's own name stands for Windows' (3b): empty or typed back, its own name is kept, nothing stored.
    let own = card
        .addon
        .as_ref()
        .map(|a| crate::addon_words::own_name(w, a));
    let windows = (own.as_deref())
        .or(card.windows_name.as_deref())
        .unwrap_or(&card.label);
    let shown: Vec<String> = (home.cards.iter())
        .filter(|c| c.id != card.id)
        .map(|c| shown_name(w, c))
        .collect();
    let current = shown_name(w, card);
    let checked = name_for(shown.iter().map(String::as_str), windows, typed);
    let kind = crate::dialog::Kind::Form;
    let open = crate::dialog::show(ctx, "rename-device", DARK.muted, 440.0, kind, |ui| {
        crate::dialog::title(ui, w.get("home.rename_title", &[("device", &current)]));
        ui.add_space(8.0);
        let field = ui.add(
            egui::TextEdit::singleline(typed)
                .desired_width(f32::INFINITY)
                .char_limit(sidestick_core::bindings::MAX_LABEL)
                .hint_text(windows),
        );
        // The field selected as the dialog opens, once: typing replaces the name (Escape still closes the dialog).
        if *first {
            *first = false;
            field.request_focus();
            if let Some(mut state) = egui::TextEdit::load_state(ui.ctx(), field.id) {
                let all = egui::text::CCursorRange::two(
                    egui::text::CCursor::new(0),
                    egui::text::CCursor::new(typed.chars().count()),
                );
                state.cursor.set_char_range(Some(all));
                state.store(ui.ctx(), field.id);
            }
        }
        ui.add_space(4.0);
        let (note, color) = match &checked {
            Err(RenameError::Taken(other)) => (
                w.get("home.rename_taken", &[("other", other)]),
                theme::level(Level::Orange),
            ),
            _ if own.is_some() => (
                w.get("home.rename_addon_own", &[("own", windows)]),
                DARK.muted,
            ),
            _ => (
                w.get("home.rename_windows", &[("windows", windows)]),
                DARK.muted,
            ),
        };
        ui.label(RichText::new(note).color(color).small());
        ui.add_space(10.0);
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        let (ok, cancel) = crate::dialog::buttons(ui, w.get("home.cancel", &[]), |ui| {
            ui.add_enabled(
                checked.is_ok(),
                egui::Button::new(w.get("home.rename_ok", &[])),
            )
            .clicked()
        });
        let ok = ok || (enter && checked.is_ok());
        if ok && let Ok(name) = &checked {
            if *name != current {
                // An add-on back to its own name: none stored (it follows the language).
                let name = match own.as_deref() == Some(name.as_str()) {
                    true => String::new(),
                    false => name.clone(),
                };
                out.push(Command::RenameDevice {
                    device: card.id,
                    name,
                });
            }
            return false;
        }
        !cancel
    });
    if !open {
        homeui.renaming = None;
    }
}
