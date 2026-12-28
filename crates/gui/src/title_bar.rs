//! Our own title bar (DESIGN.md GUI "Our own title bar"): no Windows frame, a thin strip of its own on top. On the left
//! the app's name; on the right the cog and "?" (the big overlay's Settings and Tutorials,
//! `settings_ui.rs`), "Report", the version, then minimize, maximize and close. The only layout.
//! The live output window has it too: the name, maximize and close ([`Kind::Live`]).
//!
//! The plain egui way (no snap layouts, no window procedure of ours): the bare strip drags the window
//! with Windows' own move (`StartDrag`, so a screen edge still snaps), a double-click maximizes, thin zones along the
//! edges resize it (`BeginResize`). The strip and the zones are drawn above everything, a dialog's shade included, so
//! dragging and the window buttons still work while a question is open; the cog, "?" and the bug wait for it.
//!
//! Two things learned from SolidCraft's bar (MIT / Apache-2.0, README "Thanks"): Windows keeps the press it took for
//! a move or a resize, so egui never sees the button go up: the next frame's input lets it go ([`TitleBar::input`]);
//! and while the window is dragged the app draws nothing ([`still_moving`]), the picture catches up after.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use eframe::egui::{
    self, Align, Color32, CornerRadius, CursorIcon, FontId, Frame, Layout, Order, PointerButton,
    Rect, ResizeDirection, RichText, Sense, Stroke, UiBuilder, ViewportCommand, pos2, vec2,
};

use sidestick_core::brightness::Level;

use crate::brightness_rule::Sun;
use crate::i18n::Words;
use crate::slider::Slid;
use crate::theme::{self, DARK, Hint};
use crate::title_bar_rule::{self, Edge};

/// The strip's height, in points.
pub const HEIGHT: f32 = 32.0;
/// Each window button's width: smaller than Windows' own 46.
const BUTTON: f32 = 36.0;
/// The resize band along each edge, in points (the corners twice that).
const BORDER: f32 = 5.0;
/// The cog's and "?"'s size.
const ICON: f32 = 22.0;

/// The title bar's state, kept by the window.
#[derive(Debug, Default)]
pub struct TitleBar {
    /// The window is being dragged: the engine's wakes draw nothing until the button goes up ([`still_moving`]).
    moving: Arc<AtomicBool>,
    /// A press was handed to Windows (a move or a resize): its release never reaches egui. Shared with [`LetGo`] in the
    /// live output window, whose input no app hook sees.
    taken: Arc<AtomicBool>,
    /// The sun's slider ([`crate::brightness_rule`]).
    sun: Sun,
}

/// Which window the strip is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// The main window. `full`: home is shown (the cog, "?" and the bug; not over the opening words or the launch's
    /// waiter).
    Main { full: bool },
    /// The live output window: the name, maximize and close only. No minimize: it
    /// has no taskbar button to come back from.
    Live,
}

/// What a click on the strip asks of the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    /// The cog: the overlay on Settings.
    Settings,
    /// The version: the opening words, on What's new.
    About,
    /// "?": the big overlay on Tutorials.
    Help,
    /// "Report": the report dialog.
    Report,
    /// "Update to 0.9.2": the update's window.
    Update,
}

/// What the strip drew and was asked this frame.
#[derive(Debug, Default)]
pub struct Strip {
    /// "?"'s place (the scale tip points at it).
    pub help: Option<Rect>,
    pub click: Option<Click>,
    /// The sun's slider, or a scroll over it: the cockpit's brightness.
    pub brightness: Option<Level>,
}

impl TitleBar {
    /// The flag the window's wakers read ([`still_moving`]).
    pub fn moving(&self) -> Arc<AtomicBool> {
        Arc::clone(&self.moving)
    }

    /// The live output window's bar: its own press, the main window's `moving` (one frame paints both windows, so a
    /// drag of either draws nothing until it ends). Its release comes through [`LetGo`], added to `ctx` here.
    pub fn for_live(main: &TitleBar, ctx: &egui::Context, viewport: egui::ViewportId) -> Self {
        let bar = Self {
            moving: main.moving(),
            taken: Arc::default(),
            sun: Sun::default(),
        };
        ctx.add_plugin(LetGo {
            viewport,
            taken: Arc::clone(&bar.taken),
        });
        bar
    }

    /// Before each frame's input reaches egui: a press Windows took for a move or a resize is let go, at the pointer's
    /// last place (else egui keeps the button down and the next click only ends the old press).
    pub fn input(&mut self, ctx: &egui::Context, raw: &mut egui::RawInput) {
        let_go(&self.taken, ctx, ctx.viewport_id(), raw);
    }

    /// Hands the press to Windows: its own move or resize, until the button goes up.
    fn hand_over(&mut self, ctx: &egui::Context, command: ViewportCommand) {
        self.taken.store(true, Ordering::Relaxed);
        if matches!(command, ViewportCommand::StartDrag) {
            self.moving.store(true, Ordering::Relaxed);
        }
        ctx.send_viewport_cmd(command);
    }
}

/// Lets go of a press Windows took (`taken`), in `viewport`'s input.
fn let_go(
    taken: &AtomicBool,
    ctx: &egui::Context,
    viewport: egui::ViewportId,
    raw: &mut egui::RawInput,
) {
    if !taken.swap(false, Ordering::Relaxed) {
        return;
    }
    let (pos, modifiers) = ctx.input_for(viewport, |i| (i.pointer.latest_pos(), i.modifiers));
    let Some(pos) = pos else {
        return;
    };
    raw.events.insert(
        0,
        egui::Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers,
        },
    );
}

/// The live output window's input hook: an immediate viewport's input reaches no app hook (eframe calls
/// `raw_input_hook` for the main window only), but every viewport's goes through egui's plugins.
struct LetGo {
    viewport: egui::ViewportId,
    taken: Arc<AtomicBool>,
}

impl egui::Plugin for LetGo {
    fn debug_name(&self) -> &'static str {
        "title bar: let go"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if input.viewport_id == self.viewport {
            let_go(&self.taken, ctx, self.viewport, input);
        }
    }
}

/// For the window's wakers: true while the window is dragged by the strip (nothing to draw: DESIGN.md "Our own title
/// bar"). The first wake after the button went up clears it and draws.
pub fn still_moving(moving: &AtomicBool) -> bool {
    if !moving.load(Ordering::Relaxed) {
        return false;
    }
    if primary_down() {
        return true;
    }
    moving.store(false, Ordering::Relaxed);
    false
}

/// The primary mouse button is down right now (the left one, or the right one when Windows swaps them).
fn primary_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SWAPBUTTON};
    // SAFETY: plain reads of the system's state, no pointer passed.
    let swapped = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let key = if swapped { VK_RBUTTON } else { VK_LBUTTON };
    // SAFETY: as above.
    (unsafe { GetAsyncKeyState(i32::from(key)) } as u16 & 0x8000) != 0
}

/// The strip: its place taken at the top of `ui` (a panel), then drawn above everything.
/// `brightness`: the cockpit's level; None: no device can follow, no sun.
pub fn show(
    ui: &mut egui::Ui,
    w: &Words,
    bar: &mut TitleBar,
    kind: Kind,
    brightness: Option<Level>,
    update: Option<&str>,
) -> Strip {
    let live = kind == Kind::Live;
    let full = matches!(kind, Kind::Main { full: true });
    let rect = egui::Panel::top("title strip")
        .exact_size(HEIGHT)
        .resizable(false)
        .frame(Frame::new().fill(theme::STRIP))
        .show_separator_line(false)
        .show(ui, |ui| ui.max_rect())
        .inner;
    let ctx = ui.ctx().clone();
    // Under a dialog the icons wait; not under the overlay's own (they switch its page).
    let blocked = ctx
        .memory(|m| m.top_modal_layer())
        .is_some_and(|top| top != crate::settings_ui::layer());
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    let mut strip = Strip::default();
    egui::Area::new(egui::Id::unique("title strip area"))
        .order(Order::Tooltip)
        .fixed_pos(rect.min)
        .show(&ctx, |ui| {
            ui.set_min_size(rect.size());
            // The bare strip first: the controls added after it win the pointer.
            let drag = ui.interact(
                rect,
                egui::Id::unique("title strip drag"),
                Sense::click_and_drag(),
            );
            if drag.double_clicked() {
                ctx.send_viewport_cmd(ViewportCommand::Maximized(!maximized));
            } else if drag.drag_started_by(PointerButton::Primary) {
                bar.hand_over(&ctx, ViewportCommand::StartDrag);
            }
            let buttons = window_buttons(ui, w, rect, maximized, live);
            if let Some(command) = buttons {
                ctx.send_viewport_cmd(command);
            }
            // The app's name, on the left.
            let name = ui.painter().layout_no_wrap(
                w.get("app.name", &[]),
                FontId::proportional(13.0),
                DARK.muted,
            );
            let name_width = name.size().x;
            ui.painter().galley(
                pos2(rect.left() + 14.0, rect.center().y - name.size().y / 2.0),
                name,
                DARK.muted,
            );
            if live {
                return;
            }
            // The rest, right to left from the window buttons.
            let right = Rect::from_min_max(
                pos2(rect.left() + 14.0 + name_width + 16.0, rect.top()),
                pos2(rect.right() - BUTTON * 3.0 - 8.0, rect.bottom()),
            );
            let version = crate::opening::version();
            let report = w.get("title_bar.report", &[]);
            let width = |text: &str| {
                ui.painter()
                    .layout_no_wrap(text.to_owned(), FontId::proportional(13.0), DARK.muted)
                    .size()
                    .x
            };
            // A newer version is out: its pill, last before the window buttons.
            let update =
                (update.filter(|_| full)).map(|v| w.get("title_bar.update", &[("version", v)]));
            let pill = update.as_deref().map_or(0.0, |t| width(t) + 24.0 + 6.0);
            // What always shows: the sun, the cog, "?", the bug's icon in its pill, the gaps.
            let sun = if brightness.is_some() {
                ICON + 6.0
            } else {
                0.0
            };
            let fixed = pill + sun + ICON * 2.0 + 32.0 + 6.0 * 4.0;
            let shown = title_bar_rule::shown(
                (right.width() - fixed).max(0.0),
                width(&version) + 12.0,
                width(&report) + 8.0,
            );
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(right)
                    .layout(Layout::right_to_left(Align::Center)),
                |ui| {
                    ui.spacing_mut().item_spacing.x = 6.0;
                    if let Some(text) = &update {
                        let clicked = ui
                            .add_enabled_ui(!blocked, |ui| update_pill(ui, w, text).clicked())
                            .inner;
                        if clicked {
                            strip.click = Some(Click::Update);
                        }
                        ui.add_space(4.0);
                    }
                    // The version opens About: the opening words, what's new first.
                    if shown.version {
                        let live = full && !blocked;
                        let label = egui::Label::new(
                            RichText::new(format!("v{version}"))
                                .size(13.0)
                                .color(DARK.muted),
                        )
                        .sense(if live {
                            Sense::click()
                        } else {
                            Sense::hover()
                        });
                        let r = ui.add(label);
                        if live {
                            let r = r
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .hint(w.get("opening.about_hint", &[]));
                            if r.clicked() {
                                strip.click = Some(Click::About);
                            }
                        }
                        ui.add_space(6.0);
                    }
                    if !full {
                        return;
                    }
                    ui.add_enabled_ui(!blocked, |ui| {
                        if report_pill(ui, w, &report, shown.report_word).clicked() {
                            strip.click = Some(Click::Report);
                        }
                        let help = theme::help(ui, ICON).hint(w.get("tip.browse", &[]));
                        strip.help = Some(help.rect);
                        if help.clicked() {
                            strip.click = Some(Click::Help);
                        }
                        let cog = theme::cog(ui, ICON).hint(w.get("title_bar.settings", &[]));
                        if cog.clicked() {
                            strip.click = Some(Click::Settings);
                        }
                        if let Some(level) = brightness {
                            strip.brightness = sun_slider(ui, w, &mut bar.sun, level);
                        }
                    });
                },
            );
        });
    if !maximized {
        resize_zones(&ctx, bar);
    }
    strip
}

/// The sun beside the cog and, on a click, its slider (DESIGN.md "Brightness", 9; docs/gui/brightness.html): 1 to 10. A scroll
/// over either moves the level too, the slider closed. The level picked, if it changed.
fn sun_slider(ui: &mut egui::Ui, w: &Words, sun: &mut Sun, level: Level) -> Option<Level> {
    let now = Instant::now();
    let level = sun.shown(level, now);
    let mut n = level.get();
    let icon = theme::sun(ui, ICON).hint(w.get("title_bar.brightness", &[]));
    let frame = Frame::new()
        .fill(DARK.card)
        .stroke(Stroke::new(1.0, DARK.faint))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(12, 8));
    let popup = egui::Popup::from_toggle_button_response(&icon)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .align(egui::RectAlign::BOTTOM)
        .gap(8.0)
        .frame(frame)
        .show(|ui| {
            ui.horizontal(|ui| {
                n = rail(ui, n);
                // The number in a place of its own width: the slider never moves under the hand.
                ui.allocate_ui_with_layout(
                    vec2(16.0, ui.available_height()),
                    Layout::right_to_left(Align::Center),
                    |ui| ui.label(RichText::new(n.to_string()).color(DARK.muted)),
                );
            });
        });
    let over = icon.contains_pointer() || popup.is_some_and(|p| p.response.contains_pointer());
    if over {
        let steps: i32 = ui.input(|i| {
            (i.events.iter())
                .map(|e| match e {
                    egui::Event::MouseWheel { unit, delta, .. } => {
                        sun.scrolled(delta.y, *unit != egui::MouseWheelUnit::Point)
                    }
                    _ => 0,
                })
                .sum()
        });
        n = Level::from(n).moved(steps).get();
    }
    let new = Level::from(n);
    (new != level).then(|| {
        sun.picked(new, now);
        new
    })
}

/// The level's slider: 1 to 10 in steps.
fn rail(ui: &mut egui::Ui, n: u8) -> u8 {
    let (low, high) = (Level::LOWEST.get(), Level::FULL.get());
    let span = f32::from(high - low);
    let at = f32::from(n - low) / span;
    match crate::slider::rail(ui, 140.0, at) {
        Some(Slid::To(at)) => low + (at * span).round() as u8,
        Some(Slid::Steps(steps)) => Level::from(n).moved(steps).get(),
        None => n,
    }
}

/// Minimize, maximize (restore when maximized) and close, flush with the strip's right end (a maximized window's
/// corner hits close); the live output window without minimize. The one clicked, as the command to send; the main
/// window's close goes through the quit question as Windows' ✕ did.
fn window_buttons(
    ui: &mut egui::Ui,
    w: &Words,
    strip: Rect,
    maximized: bool,
    live: bool,
) -> Option<ViewportCommand> {
    let mut clicked = None;
    let all = [
        ("minimize", "title_bar.minimize"),
        (
            "maximize",
            if maximized {
                "title_bar.restore"
            } else {
                "title_bar.maximize"
            },
        ),
        ("close", "title_bar.close"),
    ];
    let kinds = &all[usize::from(live)..];
    let count = kinds.len();
    for (i, &(kind, hint)) in kinds.iter().enumerate() {
        let r = Rect::from_min_size(
            pos2(strip.right() - BUTTON * (count - i) as f32, strip.top()),
            vec2(BUTTON, strip.height()),
        );
        let response = ui
            .interact(
                r,
                egui::Id::unique(("title strip button", kind)),
                Sense::click(),
            )
            .hint(w.get(hint, &[]));
        let hot = response.hovered() || response.has_focus();
        let fill = match (kind, hot) {
            ("close", true) => theme::CLOSE_HOVER,
            (_, true) => DARK.line,
            _ => Color32::TRANSPARENT,
        };
        ui.painter().rect_filled(r, 0.0, fill);
        let color = if hot && kind == "close" {
            Color32::WHITE
        } else {
            DARK.text
        };
        glyph(
            ui.painter(),
            kind,
            maximized,
            r.center(),
            Stroke::new(1.0, color),
        );
        if response.clicked() {
            clicked = Some(match kind {
                "minimize" => ViewportCommand::Minimized(true),
                "maximize" => ViewportCommand::Maximized(!maximized),
                _ => ViewportCommand::Close,
            });
        }
    }
    clicked
}

/// A window button's sign, 10 points wide, Windows' way: a line, a square (two when maximized), a cross.
fn glyph(p: &egui::Painter, kind: &str, maximized: bool, c: egui::Pos2, stroke: Stroke) {
    let h = 4.0;
    match kind {
        "minimize" => {
            p.line_segment([c + vec2(-h, 0.0), c + vec2(h, 0.0)], stroke);
        }
        "maximize" if maximized => {
            let front = Rect::from_center_size(c + vec2(-1.0, 1.0), vec2(8.0, 8.0));
            p.rect_stroke(front, 1.0, stroke, egui::StrokeKind::Middle);
            p.line_segment([c + vec2(-3.0, -h), c + vec2(h, -h)], stroke);
            p.line_segment([c + vec2(h, -h), c + vec2(h, 3.0)], stroke);
        }
        "maximize" => {
            let r = Rect::from_center_size(c, vec2(h * 2.0, h * 2.0));
            p.rect_stroke(r, 1.0, stroke, egui::StrokeKind::Middle);
        }
        _ => {
            p.line_segment([c + vec2(-h, -h), c + vec2(h, h)], stroke);
            p.line_segment([c + vec2(-h, h), c + vec2(h, -h)], stroke);
        }
    }
}

/// "Report": a soft pill, the beetle and its word in the doctor's sky blue (`word`: the icon alone in a narrow window).
fn report_pill(ui: &mut egui::Ui, w: &Words, text: &str, word: bool) -> egui::Response {
    let font = FontId::proportional(13.0);
    let galley = word.then(|| {
        ui.painter()
            .layout_no_wrap(text.to_owned(), font.clone(), theme::HINT)
    });
    let icon = 15.0;
    let pad = 10.0;
    let text_width = galley.as_ref().map_or(0.0, |g| g.size().x + 6.0);
    let size = vec2(pad * 2.0 + icon + text_width, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .hint(w.get("report.button_hint", &[]));
    let hot = response.hovered() || response.has_focus();
    let fill = if hot { DARK.line } else { DARK.card };
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(12), fill);
    let icon_rect = Rect::from_center_size(
        pos2(rect.left() + pad + icon / 2.0, rect.center().y),
        vec2(icon, icon),
    );
    crate::led_share::beetle(painter, icon_rect, theme::HINT, fill);
    if let Some(g) = galley {
        let at = pos2(icon_rect.right() + 6.0, rect.center().y - g.size().y / 2.0);
        painter.galley(at, g, theme::HINT);
    }
    response
}

/// "Update to 0.9.2": the report pill's shape, filled in sky blue, dark words on it.
fn update_pill(ui: &mut egui::Ui, w: &Words, text: &str) -> egui::Response {
    let galley =
        ui.painter()
            .layout_no_wrap(text.to_owned(), FontId::proportional(13.0), theme::STRIP);
    let size = vec2(galley.size().x + 24.0, 24.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let response = response
        .on_hover_cursor(CursorIcon::PointingHand)
        .hint(w.get("title_bar.update_hint", &[]));
    let hot = response.hovered() || response.has_focus();
    let fill = match hot {
        true => theme::HINT.lerp_to_gamma(Color32::WHITE, 0.25),
        false => theme::HINT,
    };
    ui.painter().rect_filled(rect, CornerRadius::same(12), fill);
    let at = rect.center() - galley.size() / 2.0;
    ui.painter().galley(at, galley, theme::STRIP);
    response
}

/// The resize zones along the window's edges, above everything: Windows' own resize from a press there.
fn resize_zones(ctx: &egui::Context, bar: &mut TitleBar) {
    let screen = ctx.content_rect();
    for (edge, [x, y, zw, zh]) in title_bar_rule::zones(screen.width(), screen.height(), BORDER) {
        let (direction, cursor) = match edge {
            Edge::North => (ResizeDirection::North, CursorIcon::ResizeNorth),
            Edge::South => (ResizeDirection::South, CursorIcon::ResizeSouth),
            Edge::East => (ResizeDirection::East, CursorIcon::ResizeEast),
            Edge::West => (ResizeDirection::West, CursorIcon::ResizeWest),
            Edge::NorthEast => (ResizeDirection::NorthEast, CursorIcon::ResizeNorthEast),
            Edge::NorthWest => (ResizeDirection::NorthWest, CursorIcon::ResizeNorthWest),
            Edge::SouthEast => (ResizeDirection::SouthEast, CursorIcon::ResizeSouthEast),
            Edge::SouthWest => (ResizeDirection::SouthWest, CursorIcon::ResizeSouthWest),
        };
        egui::Area::new(egui::Id::unique(("resize zone", format!("{edge:?}"))))
            .order(Order::Tooltip)
            .fixed_pos(screen.min + vec2(x, y))
            .show(ctx, |ui| {
                let (_, response) = ui.allocate_exact_size(vec2(zw, zh), Sense::drag());
                let response = response.on_hover_cursor(cursor);
                let pressed = ui.input(|i| i.pointer.primary_pressed());
                if pressed && response.hovered() {
                    bar.hand_over(ctx, ViewportCommand::BeginResize(direction));
                }
            });
    }
}
