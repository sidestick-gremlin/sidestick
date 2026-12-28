//! The big overlay of our own title bar (DESIGN.md "Our own title bar"): the cog opens
//! it on **Settings**, "?" on **Tutorials**, one dialog with the pre-map's look, larger to use the room. Its frame and
//! the Settings page live here; the Tutorials page is the window's (it holds the tips).

use eframe::egui::{self, Align, CornerRadius, Frame, Layout, Margin, RichText, Stroke};

use crate::i18n::Words;
use crate::look::TextSize;
use crate::model::{Command, GuiChoice, Startup};
use crate::theme::{self, DARK, Hint, OUTLINE, RADIUS, SizedText};
use sidestick_core::config::Drawing;

/// The overlay's two pages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Settings,
    /// The app signals' editor, a tab of its own.
    Signals,
    Tutorials,
}

impl Page {
    const ALL: [Page; 3] = [Page::Settings, Page::Signals, Page::Tutorials];

    fn key(self) -> &'static str {
        match self {
            Page::Settings => "overlay.settings",
            Page::Signals => "overlay.signals",
            Page::Tutorials => "tip.column",
        }
    }
}

/// The overlay's state, kept by the window: the page shown, none when closed.
#[derive(Debug, Default)]
pub struct Overlay {
    pub page: Option<Page>,
    /// The page drawn last frame: a page just opened starts at its top.
    last: Option<Page>,
}

impl Overlay {
    /// The strip's icon clicked: its page, or closed when it's the page shown already.
    pub fn toggle(&mut self, page: Page) {
        self.page = if self.page == Some(page) {
            None
        } else {
            Some(page)
        };
    }
}

/// Its id as a dialog's (`dialog::show`).
const ID: &str = "overlay";

/// The overlay's layer: the strip's icons stay live over it (they switch its page).
pub fn layer() -> egui::LayerId {
    egui::LayerId::new(egui::Order::Foreground, egui::Id::unique(("dialog", ID)))
}

/// The overlay, this frame: its header (the two pages as tabs, ✕), then `body` on the page shown, in a scrolled room
/// as tall as the window allows. Closed by ✕ or Escape.
pub fn show(
    ctx: &egui::Context,
    w: &Words,
    overlay: &mut Overlay,
    body: impl FnOnce(&mut egui::Ui, Page),
) {
    let Some(page) = overlay.page else {
        overlay.last = None;
        return;
    };
    let screen = ctx.content_rect();
    let width = (screen.width() - 160.0).clamp(720.0, 1100.0);
    // The window's height used, with the sides' margins above and below: the frame, the tabs and
    // the line under them take about 100 points.
    let room = (screen.height() - 160.0 - 100.0).max(320.0);
    let fresh = overlay.last != Some(page);
    let mut picked = page;
    let mut closed = false;
    let open = crate::dialog::show(
        ctx,
        ID,
        DARK.muted,
        width,
        crate::dialog::Kind::Overlay,
        |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            ui.horizontal(|ui| {
                // The pages as the opening words' tabs: the one shown sky blue and underlined, the other gray.
                for (i, p) in Page::ALL.into_iter().enumerate() {
                    if i > 0 {
                        ui.label(RichText::new("·").color(DARK.faint));
                    }
                    let shown = p == page;
                    let color = if shown { theme::HINT } else { DARK.muted };
                    let text = RichText::new(w.get(p.key(), &[]))
                        .sized(TextSize::Heading)
                        .color(color);
                    let r = ui.add(egui::Label::new(text).sense(egui::Sense::click()));
                    if shown {
                        let under = egui::Rect::from_min_max(
                            r.rect.left_bottom() + egui::vec2(0.0, 2.0),
                            r.rect.right_bottom() + egui::vec2(0.0, 4.0),
                        );
                        ui.painter().rect_filled(under, 1.0, theme::HINT);
                    }
                    if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
                        picked = p;
                    }
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let close = egui::Button::new(RichText::new("✕").color(DARK.muted))
                        .frame_when_inactive(false);
                    if ui.add(close).clicked() {
                        closed = true;
                    }
                });
            });
            ui.add_space(10.0);
            ui.separator();
            ui.add_space(10.0);
            // One scroll per page, at its top each time a page opens (one shared would keep the other page's offset: the first
            // line of each column hides under the line above).
            let mut scroll = egui::ScrollArea::vertical()
                .id_salt(("overlay page", page.key()))
                .min_scrolled_height(room)
                .max_height(room);
            if fresh {
                scroll = scroll.vertical_scroll_offset(0.0);
            }
            scroll.auto_shrink([false, false]).show(ui, |ui| {
                ui.set_min_height(room);
                body(ui, page);
            });
            !closed
        },
    );
    overlay.page = (open && !closed).then_some(picked);
    overlay.last = overlay.page.filter(|p| *p == page);
}

/// One category: a card as the pre-map's, its name in sky blue, a faint line saying what it's for.
fn category(ui: &mut egui::Ui, w: &Words, key: &str, add: impl FnOnce(&mut egui::Ui)) {
    Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(OUTLINE * 0.5, DARK.line))
        .corner_radius(CornerRadius::same(RADIUS))
        .inner_margin(Margin::symmetric(16, 14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(
                RichText::new(w.get(&format!("overlay.{key}"), &[]))
                    .color(theme::HINT)
                    .strong(),
            );
            ui.label(RichText::new(w.get(&format!("overlay.{key}_sub"), &[])).color(DARK.faint));
            ui.add_space(8.0);
            ui.spacing_mut().item_spacing.y = 8.0;
            add(ui);
        });
}

/// The Settings page: its categories in two columns, Startup first (DESIGN.md "Settings"). `startup`: as the
/// controller last said (none before the doctor's first look: the choices wait). `on`: the engine is On (Add-ons' note); `home`: its add-ons.
pub(crate) fn settings_page(
    ui: &mut egui::Ui,
    w: &Words,
    startup: Option<Startup>,
    on: bool,
    home: &crate::model::HomeView,
    choices: &mut Choices,
    out: &mut Vec<Command>,
) {
    ui.columns(2, |cols| {
        let (left, right) = cols.split_at_mut(1);
        let (left, right) = (&mut left[0], &mut right[0]);
        category(left, w, "startup", |ui| {
            ui.add_enabled_ui(startup.is_some(), |ui| {
                let current = startup.unwrap_or_default();
                let mut s = current;
                ui.checkbox(&mut s.start_on, w.get("doctor.startup.start_on", &[]));
                ui.checkbox(
                    &mut s.start_in_tray,
                    w.get("doctor.startup.start_in_tray", &[]),
                );
                ui.checkbox(&mut s.tray, w.get("doctor.startup.tray", &[]));
                if s != current {
                    out.push(Command::Startup(s));
                }
            });
            ui.label(RichText::new(w.get("overlay.startup_later", &[])).color(DARK.muted));
        });
        left.add_space(12.0);
        category(left, w, "setup", |ui| {
            ui.horizontal(|ui| {
                if ui
                    .button(w.get("doctor.footer.backup", &[]))
                    .hint(w.get("doctor.footer.backup_hint", &[]))
                    .clicked()
                {
                    out.push(Command::BackupSetup);
                }
                if ui
                    .button(w.get("doctor.footer.restore", &[]))
                    .hint(w.get("doctor.footer.restore_hint", &[]))
                    .clicked()
                {
                    out.push(Command::RestoreSetup);
                }
            });
        });
        // Not in a build that asks nobody.
        let app = &home.app_update;
        if app.online || app.dev_build || home.addons_list.online {
            category(right, w, "updates", |ui| {
                let addons = &home.addons_list;
                crate::app_update_ui::card(ui, w, app, addons, &mut choices.update, out);
            });
            right.add_space(12.0);
        }
        category(right, w, "addons", |ui| {
            crate::addon_list_ui::show(ui, w, &home.addons_list, on, &mut choices.addons, out);
        });
        left.add_space(12.0);
        category(left, w, "times", |ui| {
            crate::default_times_ui::show(ui, w, &mut choices.times, out);
        });
        // Under Add-ons, where there's room (the left column is long with the default times).
        right.add_space(12.0);
        category(right, w, "drawing", |ui| drawing_ui(ui, w, choices, out));
    });
}

/// The Settings overlay's own choices, as saved (`settings.toml [gui]`) and as the app runs them.
#[derive(Debug)]
pub struct Choices {
    /// `drawing`, as saved, and as this launch draws (read at launch).
    pub drawing: Drawing,
    pub drawing_now: Drawing,
    /// `gpu_priority`, as saved, and as this launch runs.
    pub gpu_priority: bool,
    pub gpu_priority_now: bool,
    /// `hold_key`, as saved (QWERTY places).
    pub hold_key: String,
    /// Add-ons' list: its question and its change logs.
    pub(crate) addons: crate::addon_list_ui::AddonList,
    /// SideStick's own update: its window, open or not.
    pub(crate) update: crate::app_update_ui::AppUpdate,
    /// The default times as their boxes hold them.
    pub(crate) times: crate::default_times_ui::Draft,
    /// Recording a new combination: the next key pressed with Ctrl or Alt.
    recording: bool,
    /// The last combination refused while recording, why in the user's words.
    refused: bool,
}

impl Choices {
    /// As read at launch.
    pub fn new(drawing: Drawing, gpu_priority: bool, hold_key: String) -> Self {
        Self {
            drawing,
            drawing_now: drawing,
            gpu_priority,
            gpu_priority_now: gpu_priority,
            hold_key,
            recording: false,
            refused: false,
            addons: Default::default(),
            update: Default::default(),
            times: Default::default(),
        }
    }

    /// Recording a combination: the window's shortcuts wait (F1 would be taken).
    pub fn recording(&self) -> bool {
        self.recording
    }

    /// Recording stops (the tab left, the overlay closed).
    pub fn stop_recording(&mut self) {
        self.recording = false;
        self.refused = false;
    }
}

/// How the window draws (to hunt down a lag): the graphics card, the card through DX12, the processor; the GPU priority
/// following the focus. From the next launch.
fn drawing_ui(ui: &mut egui::Ui, w: &Words, c: &mut Choices, out: &mut Vec<Command>) {
    let before = c.drawing;
    ui.horizontal(|ui| {
        for (d, key) in [
            (Drawing::Gpu, "overlay.drawing_gpu"),
            (Drawing::Dx12, "overlay.drawing_dx12"),
            (Drawing::Cpu, "overlay.drawing_cpu"),
        ] {
            ui.radio_value(&mut c.drawing, d, w.get(key, &[]));
        }
    });
    if c.drawing != before {
        out.push(Command::GuiChoice(GuiChoice::Drawing(c.drawing)));
    }
    if ui
        .checkbox(&mut c.gpu_priority, w.get("overlay.gpu_priority", &[]))
        .hint(w.get("overlay.gpu_priority_hint", &[]))
        .changed()
    {
        out.push(Command::GuiChoice(GuiChoice::GpuPriority(c.gpu_priority)));
    }
    if c.drawing != c.drawing_now || c.gpu_priority != c.gpu_priority_now {
        ui.label(RichText::new(w.get("overlay.next_launch", &[])).color(theme::YELLOW));
    }
}

/// Hold inputs' key combination (DESIGN.md "Hold inputs"), in a
/// row of the App signals tab beside its signal: shown in the user's own letters, "Change…" records the next one
/// pressed (Escape cancels). A letter or a digit is saved by its place, as `settings.toml` names it, so the same
/// fingers press it on every layout. Drawn inline: the caller's row is horizontal.
pub fn hold_key_inline(ui: &mut egui::Ui, w: &Words, c: &mut Choices, out: &mut Vec<Command>) {
    if c.recording {
        let pressed = ui.ctx().input_mut(|i| {
            let mut got = None;
            i.events.retain(|e| match e {
                egui::Event::Key {
                    key,
                    physical_key,
                    pressed: true,
                    modifiers,
                    ..
                } => {
                    got = got.or(Some((*physical_key, *key, *modifiers)));
                    false
                }
                egui::Event::Key { .. } => false,
                _ => true,
            });
            got
        });
        if let Some((physical, logical, modifiers)) = pressed {
            if logical == egui::Key::Escape && modifiers.is_none() {
                c.recording = false;
                c.refused = false;
            } else {
                match crate::hold_record::combination(
                    physical.unwrap_or(logical).name(),
                    modifiers.ctrl,
                    modifiers.shift,
                    modifiers.alt,
                ) {
                    Some(text) => {
                        c.recording = false;
                        c.refused = false;
                        if text != c.hold_key {
                            c.hold_key = text.clone();
                            out.push(Command::GuiChoice(GuiChoice::HoldKey(text)));
                        }
                    }
                    None => c.refused = true,
                }
            }
        }
    }
    let shown = if c.recording {
        w.get("overlay.hold_press", &[])
    } else {
        shown_combination(&c.hold_key)
    };
    let color = if c.recording { theme::HINT } else { DARK.text };
    // Read left to right whatever the row's direction (a right-aligned row adds from the right).
    let mut parts = [0, 1, 2];
    if ui.layout().prefer_right_to_left() {
        parts.reverse();
    }
    for part in parts {
        match part {
            0 if c.refused => {
                ui.label(RichText::new(w.get("overlay.hold_refused", &[])).color(theme::YELLOW));
            }
            1 => {
                ui.label(RichText::new(shown.clone()).color(color).strong());
            }
            2 => {
                let key = if c.recording {
                    "home.cancel"
                } else {
                    "overlay.hold_change"
                };
                if ui.button(w.get(key, &[])).clicked() {
                    c.recording = !c.recording;
                    c.refused = false;
                }
            }
            _ => {}
        }
    }
}

/// The saved combination as the user sees it: a letter or a digit in their own layout's letter ("Ctrl+Shift+Q" on
/// AZERTY for the saved "Ctrl+Shift+A"), as the app says it when it registers it.
pub fn shown_combination(saved: &str) -> String {
    use sidestick_core::hold_key::{HoldKey, KeyAt};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetKeyboardLayout, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW,
    };
    let Ok(combo) = HoldKey::parse(saved) else {
        return saved.to_owned();
    };
    let KeyAt::Position(sc) = combo.key else {
        return saved.to_owned();
    };
    // SAFETY: plain calls; layout 0 is this thread's own.
    let layout = unsafe { GetKeyboardLayout(0) };
    let vk = unsafe { MapVirtualKeyExW(u32::from(sc), MAPVK_VSC_TO_VK_EX, layout) };
    let c = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, layout) } & 0xFFFF;
    match char::from_u32(c).filter(|c| !c.is_control()) {
        Some(c) => format!("{}{}", combo.modifiers(), c.to_uppercase()),
        None => saved.to_owned(),
    }
}
