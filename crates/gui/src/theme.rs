//! The look (DESIGN.md "GUI"; `docs/gui/device-view.html` is the base design): color tokens, dark first, fine
//! outlines, cards only slightly rounded, the device color trail and the notifications' full colors.

use eframe::egui::{self, Color32, CornerRadius, RichText, Stroke, Visuals};

use sidestick_core::level::Level;

use crate::look::{self, TextSize};

/// The color tokens, dark mode (the only one for now).
#[derive(Debug, Clone, Copy)]
pub struct Tokens {
    pub bg: Color32,
    pub panel: Color32,
    pub card: Color32,
    pub text: Color32,
    pub muted: Color32,
    /// Grayed out: inherited, unused, nothing there (well apart from the text).
    pub faint: Color32,
    pub line: Color32,
    /// "in use", the engine running.
    pub ok: Color32,
}

pub const DARK: Tokens = Tokens {
    bg: Color32::from_rgb(0x1f, 0x1e, 0x1c),
    panel: Color32::from_rgb(0x26, 0x25, 0x23),
    card: Color32::from_rgb(0x2c, 0x2c, 0x2a),
    text: Color32::from_rgb(0xf1, 0xef, 0xe8),
    muted: Color32::from_rgb(0xb4, 0xb2, 0xa9),
    faint: Color32::from_rgb(0x88, 0x87, 0x80),
    line: Color32::from_rgb(0x44, 0x44, 0x41),
    ok: Color32::from_rgb(0x4c, 0xb0, 0x5a),
};

/// Each level's color (DESIGN.md GUI "Levels"), the one place a part gets a level's color from: full and
/// saturated. Shown with its sign ([`Signed`], [`sign`]), never alone. The blue is a deeper
/// blue than the hints' sky blue ([`HINT`]).
pub fn level(l: Level) -> Color32 {
    match l {
        Level::Red => Color32::from_rgb(0xff, 0x2d, 0x2d),
        Level::Orange => Color32::from_rgb(0xff, 0x95, 0x00),
        Level::Yellow => YELLOW,
        Level::Blue => Color32::from_rgb(0x2f, 0x8b, 0xff),
        Level::Gray => DARK.muted,
        Level::Green => Color32::from_rgb(0x22, 0xc5, 0x5e),
    }
}

/// The title text style's name: egui has no fourth style of its own.
const TITLE: &str = "title";

/// The egui text style of one of the four sizes (DESIGN.md "The style guide"): title is ours, the others egui's own,
/// set to the guide's sizes by [`apply`].
pub fn text_style(size: TextSize) -> egui::TextStyle {
    match size {
        TextSize::Title => egui::TextStyle::Name(TITLE.into()),
        TextSize::Heading => egui::TextStyle::Heading,
        TextSize::Body => egui::TextStyle::Body,
        TextSize::Small => egui::TextStyle::Small,
    }
}

/// The font of one of the four sizes, for text painted by hand.
pub fn font(size: TextSize) -> egui::FontId {
    egui::FontId::proportional(size.px())
}

/// A text in one of the four sizes: `RichText::new(…).sized(TextSize::Heading)`.
pub trait SizedText {
    fn sized(self, size: TextSize) -> Self;
}

impl SizedText for RichText {
    fn sized(self, size: TextSize) -> Self {
        self.text_style(text_style(size))
    }
}

/// How thick the sign's mark is drawn, times the style guide's ([`look::MARK_WIDTH`]): the knob for the footer's small
/// sign.
pub const MARK_BOLD: f32 = 1.0;

/// Paints a sign (a level's, or [`look::RECORD`]) `d` wide, centered on `center`, its shape in `color` and its mark in
/// the dark ink (DESIGN.md GUI "Levels", "The signs in shape").
pub fn paint_sign(
    painter: &egui::Painter,
    center: egui::Pos2,
    d: f32,
    sign: &look::Sign,
    color: Color32,
) {
    paint_sign_bold(painter, center, d, sign, color, MARK_BOLD);
}

/// [`paint_sign`] with the mark `bold` times the guide's width: a small sign's, to read at 13 px.
pub fn paint_sign_bold(
    painter: &egui::Painter,
    center: egui::Pos2,
    d: f32,
    sign: &look::Sign,
    color: Color32,
    bold: f32,
) {
    let center = egui::pos2(
        painter.round_to_pixel_center(center.x),
        painter.round_to_pixel_center(center.y),
    );
    let s = d / look::GRID;
    let at =
        |(x, y): (f32, f32)| center + egui::vec2(x - look::GRID / 2.0, y - look::GRID / 2.0) * s;
    let ink = Color32::from_rgb(look::INK.0, look::INK.1, look::INK.2);
    match sign.base {
        look::Base::Circle(c, r) => {
            painter.circle_filled(at(c), r * s, color);
        }
        look::Base::Triangle(t) => {
            painter.add(egui::Shape::convex_polygon(
                t.iter().map(|&p| at(p)).collect(),
                color,
                Stroke::new(1.5 * s, color),
            ));
        }
    }
    // egui's lines have no round ends: a dot at each end and joint makes them.
    let w = look::MARK_WIDTH * bold * s;
    for line in sign.lines {
        let points: Vec<egui::Pos2> = line.iter().map(|&p| at(p)).collect();
        for &p in &points {
            painter.circle_filled(p, w / 2.0, ink);
        }
        painter.add(egui::Shape::line(points, Stroke::new(w, ink)));
    }
    for &(c, r) in sign.dots {
        painter.circle_filled(at(c), r * s, ink);
    }
}

/// A level's sign alone, laid out in place, as beside a text of `size` (a row's status, a bar's).
pub fn sign(ui: &mut egui::Ui, l: Level, size: TextSize) -> egui::Response {
    sign_px(ui, &look::sign(l), level(l), look::sign_px(size.px()))
}

/// A sign alone, `d` wide (an icon's place: the doctor's status column).
pub fn sign_px(ui: &mut egui::Ui, sign: &look::Sign, color: Color32, d: f32) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(d, d), egui::Sense::hover());
    paint_sign(ui.painter(), rect.center(), d, sign, color);
    response
}

/// A sign inside a button, before its words (`Button::new((atom, words))`): the record button's dot. Dimmed with
/// the button when it's disabled.
pub fn sign_atom(sign: look::Sign, color: Color32, size: TextSize) -> egui::Atom<'static> {
    let d = look::sign_px(size.px());
    egui::Atom::paint(egui::vec2(d, d), move |ui, args| {
        let color = if ui.is_enabled() {
            color
        } else {
            color.gamma_multiply(0.4)
        };
        paint_sign(ui.painter(), args.rect.center(), d, &sign, color);
    })
}

/// A level's sign beside its text (DESIGN.md GUI "Levels": beside, never inside it): the sign [`look::SIGN_SCALE`]
/// times the text's size, centered on the text's first line, a wrapped text lined up after the sign. The text in the
/// level's color unless [`Signed::text_color`]. The one way a part shows a level with its words.
pub struct Signed {
    sign: look::Sign,
    color: Color32,
    text: String,
    size: TextSize,
    text_color: Option<Color32>,
    sense: egui::Sense,
    wrap: Option<egui::TextWrapMode>,
    /// The sign's own size instead of the 1.35 rule (the footer's).
    sign_px: Option<f32>,
}

impl Signed {
    pub fn new(l: Level, text: impl Into<String>) -> Self {
        Self::with_sign(look::sign(l), level(l), text)
    }

    /// Another sign than a level's ([`look::RECORD`]).
    pub fn with_sign(sign: look::Sign, color: Color32, text: impl Into<String>) -> Self {
        Self {
            sign,
            color,
            text: text.into(),
            size: TextSize::Body,
            text_color: None,
            sense: egui::Sense::hover(),
            wrap: None,
            sign_px: None,
        }
    }

    pub fn text_color(mut self, color: Color32) -> Self {
        self.text_color = Some(color);
        self
    }

    pub fn sense(mut self, sense: egui::Sense) -> Self {
        self.sense = sense;
        self
    }

    /// The sign `px` wide whatever the text's size (the footer's: [`look::FOOTER_SIGN`]).
    pub fn sign_px(mut self, px: f32) -> Self {
        self.sign_px = Some(px);
        self
    }

    /// Wrapped whatever the layout (as `Label::wrap`).
    pub fn wrap(mut self) -> Self {
        self.wrap = Some(egui::TextWrapMode::Wrap);
        self
    }
}

impl egui::Widget for Signed {
    fn ui(self, ui: &mut egui::Ui) -> egui::Response {
        let px = self.size.px();
        let d = self.sign_px.unwrap_or_else(|| look::sign_px(px));
        let indent = d + px * look::SIGN_GAP;
        let text = RichText::new(self.text)
            .sized(self.size)
            .color(self.text_color.unwrap_or(self.color));
        let galley = egui::WidgetText::from(text).into_galley(
            ui,
            self.wrap,
            (ui.available_width() - indent).max(0.0),
            egui::FontSelection::Default,
        );
        let first = galley.rows.first().map_or(px, |r| r.rect().height());
        let line = first.max(d);
        let size = egui::vec2(indent + galley.size().x, line + galley.size().y - first);
        let (rect, response) = ui.allocate_exact_size(size, self.sense);
        if ui.is_rect_visible(rect) {
            let top = rect.top();
            paint_sign(
                ui.painter(),
                egui::pos2(rect.left() + d / 2.0, top + line / 2.0),
                d,
                &self.sign,
                self.color,
            );
            let pos = egui::pos2(rect.left() + indent, top + (line - first) / 2.0);
            ui.painter().galley(pos, galley, self.color);
        }
        response
    }
}

/// A badge (style.html "Badge"): a state's word on a faint tint of its level's color, beside a name only, the tint
/// hugging the word (room around it in its row). `None`: the quiet gray one.
pub fn badge(ui: &mut egui::Ui, level: Option<Level>, word: &str) -> egui::Response {
    let color = level.map_or(DARK.muted, self::level);
    let fill = match level {
        Some(_) => color.gamma_multiply(look::BADGE_TINT),
        None => SELECTED,
    };
    let galley = badge_galley(ui, word, color);
    let size = galley.size() + egui::vec2(2.0 * BADGE_PAD.x, 2.0 * BADGE_PAD.y);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(RADIUS), fill);
        ui.painter().galley(rect.min + BADGE_PAD, galley, color);
    }
    response
}

/// The room around a badge's word: wide on the sides, tight above and below.
const BADGE_PAD: egui::Vec2 = egui::vec2(8.0, 1.0);

fn badge_galley(ui: &egui::Ui, word: &str, color: Color32) -> std::sync::Arc<egui::Galley> {
    let text = RichText::new(word)
        .sized(TextSize::Body)
        .strong()
        .color(color);
    egui::WidgetText::from(text).into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::FontSelection::Default,
    )
}

/// The width of a column holding any of these badges: a list's badges start on one line.
pub fn badge_column(ui: &egui::Ui, words: &[String]) -> f32 {
    (words.iter())
        .map(|w| badge_galley(ui, w, DARK.text).size().x + 2.0 * BADGE_PAD.x)
        .fold(0.0, f32::max)
}

/// Paints a status row's circle `d` wide on `center` (style.html "Status row", "Waiting"). A spinner asks for the
/// next frame: it moves only while it shows.
pub fn paint_row_sign(ui: &egui::Ui, center: egui::Pos2, d: f32, sign: look::RowSign) {
    let painter = ui.painter();
    let r = d / 2.0 - 1.0;
    let ring = Stroke::new(2.0, DARK.line);
    match sign {
        look::RowSign::Level(l) => paint_sign(painter, center, d, &look::sign(l), level(l)),
        look::RowSign::Waiting => {
            painter.circle_stroke(center, r, ring);
        }
        look::RowSign::Running => {
            painter.circle_stroke(center, r, ring);
            // A quarter of the ring, once round every 0.9 s (the sketches' spinner).
            let start = (ui.input(|i| i.time) as f32 / 0.9).fract() * std::f32::consts::TAU;
            let n = 12;
            let points: Vec<egui::Pos2> = (0..=n)
                .map(|k| {
                    let t = start + std::f32::consts::FRAC_PI_2 * k as f32 / n as f32;
                    center + egui::vec2(t.cos(), t.sin()) * r
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(2.0, DARK.text)));
            ui.ctx().request_repaint();
        }
    }
}

/// A status row (style.html "Status row"; the doctor's window, the launch's waiter): a frame with 6 px corners, its
/// circle, its name, a faint text, an optional badge and a chevron when it opens. The line answers clicks when
/// `clickable`; `body` (a group's cards) is drawn under the line, inside the same frame.
pub struct StatusRow<'a> {
    pub sign: look::RowSign,
    pub name: &'a str,
    /// The name's column, so the texts of a list line up.
    pub name_width: f32,
    pub text: &'a str,
    pub badge: Option<(Option<Level>, &'a str)>,
    /// The badges' column ([`badge_column`]): every row's badge ends on the same line.
    pub badge_width: f32,
    /// `Some(open)`: the row opens, a chevron says which way.
    pub chevron: Option<bool>,
    pub clickable: bool,
}

impl StatusRow<'_> {
    /// Draws it; the line's response (click it to open or close).
    pub fn show(self, ui: &mut egui::Ui, body: impl FnOnce(&mut egui::Ui)) -> egui::Response {
        let open = self.chevron == Some(true);
        egui::Frame::new()
            .fill(DARK.panel)
            .stroke(Stroke::new(OUTLINE, DARK.line))
            .corner_radius(CornerRadius::same(RADIUS))
            .inner_margin(egui::Margin {
                left: 6,
                right: 10,
                top: 3,
                bottom: 3,
            })
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let line = self.line(ui);
                if open {
                    // Room above the cards.
                    ui.add_space(12.0);
                    body(ui);
                    ui.add_space(6.0);
                }
                line
            })
            .inner
    }

    fn line(&self, ui: &mut egui::Ui) -> egui::Response {
        use egui::{Align, Layout};
        let d = look::sign_px(TextSize::Heading.px());
        let r = ui
            .horizontal(|ui| {
                ui.set_min_height(d + 6.0);
                let (rect, _) = ui.allocate_exact_size(egui::vec2(d, d), egui::Sense::hover());
                paint_row_sign(ui, rect.center(), d, self.sign);
                ui.add_space(4.0);
                ui.allocate_ui_with_layout(
                    egui::vec2(self.name_width, d),
                    Layout::left_to_right(Align::Center),
                    |ui| {
                        ui.set_min_width(self.name_width);
                        let name = RichText::new(self.name).sized(TextSize::Heading).strong();
                        ui.add(egui::Label::new(name).selectable(false));
                    },
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    // The chevron's place on every row of a list with badges, so the badges and texts line up;
                    // none in a list with neither (the waiter: the text against the end).
                    if self.badge_width > 0.0 || self.chevron.is_some() {
                        let (rect, _) =
                            ui.allocate_exact_size(egui::vec2(14.0, d), egui::Sense::hover());
                        if let Some(open) = self.chevron {
                            paint_chevron(ui.painter(), rect.center(), open);
                        }
                    }
                    if self.badge_width > 0.0 {
                        ui.allocate_ui_with_layout(
                            egui::vec2(self.badge_width, d),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.set_min_width(self.badge_width);
                                if let Some((level, word)) = self.badge {
                                    badge(ui, level, word);
                                }
                            },
                        );
                    }
                    // The text against the row's right end, its sign and name staying left (the waiter, the doctor's
                    // window too: else the rows jump sides after the launch).
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let text = RichText::new(self.text)
                            .sized(TextSize::Body)
                            .color(DARK.faint);
                        ui.add(egui::Label::new(text).truncate().selectable(false));
                    });
                });
            })
            .response;
        if !self.clickable {
            return r;
        }
        let r = ui.interact(r.rect, r.id.with("row"), egui::Sense::click());
        if r.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        r
    }
}

/// The row's chevron: down while closed, up once open.
fn paint_chevron(painter: &egui::Painter, c: egui::Pos2, open: bool) {
    let (w, h) = (5.0, 3.0);
    let dy = if open { -h } else { h };
    let points = vec![
        c + egui::vec2(-w, -dy / 2.0),
        c + egui::vec2(0.0, dy / 2.0),
        c + egui::vec2(w, -dy / 2.0),
    ];
    painter.add(egui::Shape::line(points, Stroke::new(1.6, DARK.faint)));
}

/// One color swatch of the modes' sixteen (a mode's color, a device's: DESIGN.md "Editing across modes", the mode
/// tree editor's swatches; docs/gui/style.html "Swatches"): the current one outlined, the hovered one framed.
pub fn swatch(ui: &mut egui::Ui, c: sidestick_core::led::Color, current: bool) -> egui::Response {
    use egui::{Sense, StrokeKind, Vec2};
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(18.0), Sense::click());
    let painter = ui.painter();
    painter.rect_filled(rect, CornerRadius::same(4), device(c));
    if current {
        painter.rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(5),
            Stroke::new(1.5, DARK.text),
            StrokeKind::Outside,
        );
    } else if r.hovered() {
        painter.rect_stroke(
            rect,
            CornerRadius::same(4),
            Stroke::new(1.0, DARK.text),
            StrokeKind::Inside,
        );
    }
    r
}

/// Each device's color, carried everywhere it shows (DESIGN.md "GUI", use case 2): its own, stored with its
/// binding, one of the modes' sixteen (DESIGN.md "Editing across modes", the mode tree editor's swatches).
pub fn device(c: sidestick_core::led::Color) -> Color32 {
    Color32::from_rgb(c.r, c.g, c.b)
}

/// What an add-on makes (game telemetry), told apart from a physical device at first glance: faint diagonal stripes over
/// its card's background (its device card and the modes it drives). `radius`: the card's corners, the stripes kept
/// inside them.
pub fn addon_stripes(painter: &egui::Painter, rect: egui::Rect, radius: f32) {
    stripes(painter, rect, radius, STRIPE);
}

/// [`addon_stripes`] in a place kept for them under what's drawn since (`at`: a painted `Shape::Noop`).
pub fn addon_stripes_at(
    painter: &egui::Painter,
    at: egui::layers::ShapeIdx,
    rect: egui::Rect,
    radius: f32,
) {
    let clip = rect.shrink(radius * 0.3 + OUTLINE + 1.0);
    let lines = stripe_lines(clip)
        .filter_map(|line| cut(line, clip))
        .map(|line| egui::Shape::line_segment(line, Stroke::new(STRIPE_WIDTH, STRIPE)));
    painter.set(at, egui::Shape::Vec(lines.collect()));
}

/// The same stripes on a row just added to a list (the controls catalogue): well marked, a row being thin and the stripes
/// its only sign.
pub fn added_stripes(painter: &egui::Painter, rect: egui::Rect) {
    stripes(painter, rect, 0.0, STRIPE_ADDED);
}

fn stripes(painter: &egui::Painter, rect: egui::Rect, radius: f32, color: Color32) {
    // Inset by the corners' cut (1 - 1/√2 of the radius): the inset rectangle lies inside the rounded one.
    let inside = rect.shrink(radius * 0.3 + OUTLINE + 1.0);
    let painter = painter.with_clip_rect(inside);
    for line in stripe_lines(inside) {
        painter.line_segment(line, Stroke::new(STRIPE_WIDTH, color));
    }
}

/// Rising to the right, one every `STRIPE_GAP` along the bottom edge, from left of the card so its corner is covered.
fn stripe_lines(inside: egui::Rect) -> impl Iterator<Item = [egui::Pos2; 2]> {
    let first = inside.left() - inside.height();
    let count = ((inside.right() - first) / STRIPE_GAP).ceil().max(0.0) as usize;
    (0..count).map(move |i| {
        let x = first + i as f32 * STRIPE_GAP;
        [
            egui::pos2(x, inside.bottom()),
            egui::pos2(x + inside.height(), inside.top()),
        ]
    })
}

/// The part of a stripe (at 45°) inside `r`.
fn cut([from, to]: [egui::Pos2; 2], r: egui::Rect) -> Option<[egui::Pos2; 2]> {
    let left = (r.left() - from.x).max(0.0);
    let right = (to.x - r.right()).max(0.0);
    (left + right < to.x - from.x).then(|| {
        [
            egui::pos2(from.x + left, from.y - left),
            egui::pos2(to.x - right, to.y + right),
        ]
    })
}

/// The add-ons' stripes: barely there, a texture rather than a pattern.
pub const STRIPE: Color32 = Color32::from_rgba_premultiplied(13, 13, 13, 13);
/// About three times as strong, for [`added_stripes`].
const STRIPE_ADDED: Color32 = Color32::from_rgba_premultiplied(40, 40, 40, 40);
const STRIPE_WIDTH: f32 = 2.0;
const STRIPE_GAP: f32 = 9.0;

/// The launch's waiter: its gauge's arc and the devices found (sketch `docs/gui/spool-up-doctor.html`).
pub const GAUGE: Color32 = Color32::from_rgb(0x24, 0xbd, 0x8d);

/// Zones and curves: the editors' blue (sketch `docs/gui/zone-editor.html`).
pub const ZONE: Color32 = Color32::from_rgb(0x22, 0xb8, 0xcf);
/// A merged axis: its tag, its inputs' summaries (sketch `docs/gui/merges-and-splits.html`).
pub const MERGED: Color32 = Color32::from_rgb(0x6c, 0xc0, 0x70);
/// The yellow level, "you can fix this": parts take it through [`level`]. Its other uses (split
/// handles, yellow confirmations) get colors of their own in the final styling pass (DESIGN.md GUI "Levels").
pub const YELLOW: Color32 = Color32::from_rgb(0xe6, 0xc8, 0x4a);
/// A curve's center point: a soft yellow, the curve's tone, a little see-through to stay light.
pub const CENTER: Color32 = Color32::from_rgba_unmultiplied_const(0xe0, 0xc3, 0x41, 170);

/// A selected option's background: a lighter gray.
pub const SELECTED: egui::Color32 = egui::Color32::from_rgb(0x50, 0x4f, 0x4b);

/// The fine outline of cards and notifications.
pub const OUTLINE: f32 = 1.0;
/// How round a card's corners are, as the home sketch's.
pub const RADIUS: u8 = 6;
/// A card floating over a card (the sketches' `--pop`): the device file's cards.
pub const POP: Color32 = Color32::from_rgb(0x3a, 0x39, 0x36);
/// Our own title bar's strip (DESIGN.md "Our own title bar"): a shade under the header's, a strip of its own.
pub const STRIP: Color32 = Color32::from_rgb(0x18, 0x17, 0x16);
/// The title bar's close button under the pointer: Windows' own red, as Windows 11 and most apps draw it.
pub const CLOSE_HOVER: Color32 = Color32::from_rgb(0xc4, 0x2b, 0x1c);

/// The room beside what scrolls for its scroll bar: 10 px at its widest (under the mouse), 4 px clear of the content.
pub const SCROLL_LANE: f32 = 14.0;

/// This list's rows leave the scroll bar's room themselves, scrolling or not: no lane on top of it.
pub fn own_scroll_room(ui: &mut egui::Ui) {
    ui.spacing_mut().scroll.floating_allocated_width = 0.0;
}

pub fn apply(ctx: &egui::Context, t: &Tokens) {
    let mut v = Visuals::dark();
    v.panel_fill = t.bg;
    v.window_fill = t.card;
    v.extreme_bg_color = t.panel;
    v.faint_bg_color = t.panel;
    v.override_text_color = Some(t.text);
    v.window_stroke = Stroke::new(OUTLINE, t.line);
    v.window_corner_radius = CornerRadius::same(RADIUS);
    v.menu_corner_radius = CornerRadius::same(RADIUS);
    for w in [
        &mut v.widgets.noninteractive,
        &mut v.widgets.inactive,
        &mut v.widgets.hovered,
        &mut v.widgets.active,
        &mut v.widgets.open,
    ] {
        w.corner_radius = CornerRadius::same(RADIUS);
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(OUTLINE, t.line);
    v.widgets.noninteractive.fg_stroke = Stroke::new(OUTLINE, t.text);
    v.widgets.inactive.bg_fill = t.card;
    v.widgets.inactive.weak_bg_fill = t.card;
    v.widgets.inactive.bg_stroke = Stroke::new(OUTLINE, t.line);
    v.widgets.hovered.bg_stroke = Stroke::new(OUTLINE, t.muted);
    // A selected option (a choice in a row, the picked profile, selected text): a lighter gray, not egui's blue, the same
    // in every list of options.
    v.selection.bg_fill = SELECTED;
    v.selection.stroke = Stroke::new(OUTLINE, t.text);
    // Always dark, whatever Windows says (in light mode egui would take its own light colors for
    // buttons, choices and boxes): our look in both of egui's themes, and the dark one chosen.
    ctx.set_visuals_of(egui::Theme::Light, v.clone());
    ctx.set_visuals_of(egui::Theme::Dark, v);
    ctx.set_theme(egui::ThemePreference::Dark);
    // Hints come quickly (egui's half second feels slow).
    // No label's text is selectable, anywhere: a clickable text is a button, not something to copy; text fields still
    // are.
    // The four text sizes (DESIGN.md "The style guide"): every part takes one; buttons and
    // monospace at the body's.
    ctx.all_styles_mut(|s| {
        s.interaction.tooltip_delay = 0.15;
        s.interaction.selectable_labels = false;
        // A button 1 point taller than egui's (2.5 above and below its text, not 2), its text drawn half a point up
        // (the fonts' tweak, window.rs): the same room above the text as egui's, 1 more under it.
        s.spacing.button_padding.y = 2.5;
        // A scroll bar never sits on what scrolls: a lane of its own, only while there's one.
        s.spacing.scroll.floating_allocated_width = SCROLL_LANE;
        for size in TextSize::ALL {
            s.text_styles.insert(text_style(size), font(size));
        }
        s.text_styles
            .insert(egui::TextStyle::Button, font(TextSize::Body));
        s.text_styles.insert(
            egui::TextStyle::Monospace,
            egui::FontId::monospace(TextSize::Body.px()),
        );
    });
}

/// The choice we suggest, among several in a question: drawn as if hovered, so it stands out
/// (DESIGN.md "GUI", "The suggested choice").
pub fn suggested(ui: &mut egui::Ui, text: impl Into<egui::WidgetText>) -> egui::Response {
    let look = ui.visuals().widgets.hovered;
    ui.add(
        egui::Button::new(text)
            .fill(look.weak_bg_fill)
            .stroke(look.bg_stroke),
    )
}

/// The discreet "…" of a card or a zone, drawn as three dots: no frame at rest, a snug light one on hover so it
/// reads as a button (the text "…" leaves a tall empty top in its frame).
pub fn dots(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let (rect, response) =
        ui.allocate_exact_size(egui::vec2(size * 1.5, size * 0.75), egui::Sense::click());
    let hot = response.hovered() || response.has_focus();
    if hot {
        ui.painter().rect(
            rect,
            CornerRadius::same(3),
            DARK.line,
            Stroke::new(OUTLINE * 0.5, DARK.muted),
            egui::StrokeKind::Inside,
        );
    }
    let color = if hot { DARK.text } else { DARK.muted };
    let r = (size * 0.08).max(1.2);
    for i in [-1.0, 0.0, 1.0] {
        let c = rect.center() + egui::vec2(i * size * 0.35, 0.0);
        ui.painter().circle_filled(c, r, color);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A small square icon button: hover lights it as [`dots`] does; `draw` paints the icon in the color given.
fn icon_button(
    ui: &mut egui::Ui,
    size: f32,
    sense: egui::Sense,
    draw: impl FnOnce(&egui::Painter, egui::Rect, Color32),
    color: Option<Color32>,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(size, size), sense);
    let hot = response.hovered() || response.has_focus();
    if hot && sense.senses_click() {
        ui.painter().rect(
            rect,
            CornerRadius::same(3),
            DARK.line,
            Stroke::new(OUTLINE * 0.5, DARK.muted),
            egui::StrokeKind::Inside,
        );
    }
    let fallback = if hot { DARK.text } else { DARK.muted };
    draw(
        ui.painter(),
        rect.shrink(size * 0.15),
        color.unwrap_or(fallback),
    );
    if sense.senses_click() {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// The card's cog (DESIGN.md "Live health, its first case", point 6: the device's setup).
pub fn cog(ui: &mut egui::Ui, size: f32) -> egui::Response {
    icon_button(
        ui,
        size,
        egui::Sense::click(),
        |p, r, color| {
            let c = r.center();
            let rad = r.width() / 2.0;
            let stroke = Stroke::new((size * 0.09).max(1.3), color);
            p.circle_stroke(c, rad * 0.5, stroke);
            p.circle_stroke(c, rad * 0.18, Stroke::new(stroke.width * 0.8, color));
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = egui::vec2(a.cos(), a.sin());
                p.line_segment(
                    [c + d * rad * 0.55, c + d * rad * 0.95],
                    Stroke::new(stroke.width * 1.5, color),
                );
            }
        },
        None,
    )
}

/// The title bar's sun (DESIGN.md "Brightness", 9): the cockpit's brightness.
pub fn sun(ui: &mut egui::Ui, size: f32) -> egui::Response {
    icon_button(
        ui,
        size,
        egui::Sense::click(),
        |p, r, color| {
            let c = r.center();
            let rad = r.width() / 2.0;
            let stroke = Stroke::new((size * 0.07).max(1.3), color);
            p.circle_stroke(c, rad * 0.42, stroke);
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = egui::vec2(a.cos(), a.sin());
                p.line_segment([c + d * rad * 0.72, c + d * rad], stroke);
            }
        },
        None,
    )
}

/// The open book on an add-on's card: its controls catalogue. Gray as the cog, sky blue under the mouse.
pub fn book(ui: &mut egui::Ui, size: f32) -> egui::Response {
    let id = ui.next_auto_id();
    let hot = ui.ctx().read_response(id).is_some_and(|r| r.hovered());
    let color = if hot { HINT } else { DARK.muted };
    let draw = |p: &egui::Painter, r: egui::Rect, color: Color32| {
        let at = |x: f32, y: f32| r.lerp_inside(egui::vec2(x, y));
        let stroke = Stroke::new((size * 0.07).max(1.2), color);
        // Two pages from the spine, each edge a curve.
        for side in [-1.0, 1.0] {
            let x = |d: f32| 0.5 + side * d;
            for y in [0.24, 0.86] {
                let curve = [
                    at(0.5, y),
                    at(x(0.14), y - 0.12),
                    at(x(0.34), y - 0.12),
                    at(x(0.5), y - 0.04),
                ];
                p.add(egui::epaint::CubicBezierShape::from_points_stroke(
                    curve,
                    false,
                    Color32::TRANSPARENT,
                    stroke,
                ));
            }
            p.line_segment([at(x(0.5), 0.20), at(x(0.5), 0.82)], stroke);
        }
        p.line_segment([at(0.5, 0.24), at(0.5, 0.86)], stroke);
    };
    icon_button(ui, size, egui::Sense::click(), draw, Some(color))
}

/// Our own title bar's "?" (DESIGN.md "Our own title bar"): a ring with a question mark, lit on hover as [`cog`].
pub fn help(ui: &mut egui::Ui, size: f32) -> egui::Response {
    icon_button(
        ui,
        size,
        egui::Sense::click(),
        |p, r, color| {
            let stroke = Stroke::new((size * 0.08).max(1.2), color);
            p.circle_stroke(r.center(), r.width() / 2.0 - stroke.width / 2.0, stroke);
            p.text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                "?",
                egui::FontId::proportional(r.width() * 0.75),
                color,
            );
        },
        None,
    )
}

/// The device's stethoscope (point 5): its health's color; `crossed`: its health ignored (a mark, not a color).
pub fn stethoscope(ui: &mut egui::Ui, size: f32, color: Color32, crossed: bool) -> egui::Response {
    icon_button(
        ui,
        size,
        egui::Sense::click(),
        |p, r, color| paint_stethoscope(p, r, color, crossed),
        Some(color),
    )
}

/// The stethoscope drawn only (the file's head).
pub fn stethoscope_icon(ui: &mut egui::Ui, size: f32, color: Color32, crossed: bool) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
    paint_stethoscope(ui.painter(), rect, color, crossed);
}

/// Points on an arc (`a0` to `a1`, radians, y down), on the icons' 24-unit grid.
fn arc(c: (f32, f32), r: f32, a0: f32, a1: f32) -> Vec<(f32, f32)> {
    (0..=12)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / 12.0;
            (c.0 + r * a.cos(), c.1 + r * a.sin())
        })
        .collect()
}

/// The sketch's stethoscope (docs/gui/device-file.html), on a 24-unit grid: the ear tubes' U, the tube down and up to
/// the chest piece.
fn paint_stethoscope(p: &egui::Painter, r: egui::Rect, color: Color32, crossed: bool) {
    let s = r.width() / 24.0;
    let at = |(x, y): (f32, f32)| r.left_top() + egui::vec2(x * s, y * s);
    let stroke = Stroke::new((2.0 * s).max(1.3), color);
    let line = |pts: Vec<(f32, f32)>| egui::Shape::line(pts.into_iter().map(at).collect(), stroke);
    let pi = std::f32::consts::PI;
    p.line_segment([at((6.0, 3.0)), at((6.0, 5.0))], stroke);
    p.line_segment([at((11.0, 3.0)), at((11.0, 5.0))], stroke);
    let mut cup = vec![(6.0, 4.0), (5.0, 4.0)];
    cup.extend(arc((5.0, 6.0), 2.0, -pi / 2.0, -pi));
    cup.extend(arc((8.5, 9.5), 5.5, pi, 0.0));
    cup.extend(arc((12.0, 6.0), 2.0, 0.0, -pi / 2.0));
    cup.push((11.0, 4.0));
    p.add(line(cup));
    let mut tube = arc((14.0, 15.0), 6.0, pi, 0.0);
    tube.push((20.0, 12.0));
    p.add(line(tube));
    p.circle_stroke(at((20.0, 10.0)), 2.0 * s, stroke);
    if crossed {
        p.line_segment([at((3.0, 21.0)), at((21.0, 3.0))], stroke);
    }
}

/// The sketch's pill (an issue's treatment), on the 24-unit grid: a capsule across, its middle line.
fn paint_pill(p: &egui::Painter, r: egui::Rect, color: Color32) {
    let s = r.width() / 24.0;
    let at = |(x, y): (f32, f32)| r.left_top() + egui::vec2(x * s, y * s);
    let stroke = Stroke::new((2.0 * s).max(1.3), color);
    let pi = std::f32::consts::PI;
    // Two half circles (around (16, 8) and (8, 16), radius 4.95) joined: the capsule.
    let mut pts = arc((16.0, 8.0), 4.95, -pi * 0.75 + pi, -pi * 0.75);
    pts.extend(arc((8.0, 16.0), 4.95, pi * 1.25, pi * 0.25));
    pts.push(pts[0]);
    p.add(egui::Shape::line(pts.into_iter().map(at).collect(), stroke));
    p.line_segment([at((8.5, 8.5)), at((15.5, 15.5))], stroke);
}

/// A segmented choice (the "+ Add…" form's "Reads as"; style.html "Segmented choice"): one outlined
/// row of options, the picked one filled, each a click away. Returns the option clicked when it's another one.
pub fn segmented(ui: &mut egui::Ui, options: &[String], at: usize) -> Option<usize> {
    let font = font(crate::look::TextSize::Body);
    let pad = egui::vec2(12.0, 4.0);
    let galleys: Vec<_> = (options.iter())
        .map(|o| {
            ui.painter()
                .layout_no_wrap(o.clone(), font.clone(), DARK.text)
        })
        .collect();
    let h = galleys.iter().map(|g| g.size().y).fold(14.0, f32::max) + 2.0 * pad.y;
    let widths: Vec<f32> = galleys.iter().map(|g| g.size().x + 2.0 * pad.x).collect();
    let (whole, _) =
        ui.allocate_exact_size(egui::vec2(widths.iter().sum(), h), egui::Sense::hover());
    let mut picked = None;
    let mut x = whole.left();
    for (i, (galley, w)) in galleys.into_iter().zip(widths).enumerate() {
        let rect = egui::Rect::from_min_size(egui::pos2(x, whole.top()), egui::vec2(w, h));
        x += w;
        let r = ui.interact(
            rect,
            ui.make_persistent_id(("segmented", i)),
            egui::Sense::click(),
        );
        let on = i == at;
        let p = ui.painter();
        if on {
            p.rect_filled(rect.shrink(2.0), CornerRadius::same(3), DARK.line);
        } else if r.hovered() {
            p.rect_filled(rect.shrink(2.0), CornerRadius::same(3), DARK.panel);
        }
        let color = if on { DARK.text } else { DARK.muted };
        p.galley_with_override_text_color(rect.center() - galley.size() / 2.0, galley, color);
        if i > 0 {
            p.line_segment(
                [
                    egui::pos2(rect.left(), rect.top() + 5.0),
                    egui::pos2(rect.left(), rect.bottom() - 5.0),
                ],
                Stroke::new(OUTLINE * 0.5, DARK.line),
            );
        }
        if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
            picked = Some(i);
        }
    }
    ui.painter().rect_stroke(
        whole,
        CornerRadius::same(RADIUS),
        Stroke::new(OUTLINE * 0.5, DARK.muted),
        egui::StrokeKind::Inside,
    );
    picked
}

/// Where an issue's three-way switch stands (point 5): -1 ignored, 0 nothing (the middle), 1 treated.
/// `can_treat`: it has a treatment (else only Ignore). `enabled`: Off (grayed otherwise). Returns the place clicked.
pub fn three_way(
    ui: &mut egui::Ui,
    at: i8,
    can_treat: bool,
    enabled: bool,
    hints: [String; 4],
) -> Option<i8> {
    let h = 18.0;
    let [ignore, ignored, treat, treated] = hints;
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let mut picked = None;
    ui.spacing_mut().item_spacing.x = 3.0;
    let tint = |on: bool| match (enabled, on) {
        (false, _) => DARK.faint,
        (true, true) => DARK.text,
        (true, false) => DARK.muted,
    };
    // The eye-off: Ignore.
    let eye = icon_button(
        ui,
        h,
        sense,
        |p, r, color| {
            let c = r.center();
            let stroke = Stroke::new(1.3, color);
            let w = r.width() * 0.5;
            let lid = |sign: f32| {
                (0..=8)
                    .map(|i| {
                        let t = i as f32 / 8.0 * 2.0 - 1.0;
                        c + egui::vec2(t * w, sign * (1.0 - t * t) * w * 0.55)
                    })
                    .collect::<Vec<_>>()
            };
            p.add(egui::Shape::line(lid(1.0), stroke));
            p.add(egui::Shape::line(lid(-1.0), stroke));
            p.circle_stroke(c, w * 0.25, stroke);
            p.line_segment([r.left_top(), r.right_bottom()], stroke);
        },
        Some(tint(at == -1)),
    );
    let eye = eye.on_hover_text(if at == -1 { ignored.clone() } else { ignore });
    if eye.clicked() {
        picked = Some(-1);
    }
    // The track and its knob: a click brings it back to the middle.
    let (track, knob) = ui.allocate_exact_size(egui::vec2(30.0, h), sense);
    let p = ui.painter();
    let line = Stroke::new(1.0, tint(false));
    p.rect_stroke(
        track.shrink2(egui::vec2(1.0, 5.0)),
        CornerRadius::same(4),
        line,
        egui::StrokeKind::Inside,
    );
    let x = match at {
        -1 => track.left() + 6.0,
        1 => track.right() - 6.0,
        _ => track.center().x,
    };
    let color = match at {
        1 => level(Level::Green),
        -1 => DARK.muted,
        _ => DARK.text,
    };
    p.circle_filled(egui::pos2(x, track.center().y), 5.0, color);
    let knob = match at {
        -1 => knob.on_hover_text(ignored),
        1 => knob.on_hover_text(treated.clone()),
        _ => knob,
    };
    if knob.clicked() && at != 0 {
        picked = Some(0);
    }
    // The pill: its treatment.
    if can_treat {
        let pill = icon_button(
            ui,
            h,
            sense,
            paint_pill,
            Some(if at == 1 {
                level(Level::Green)
            } else {
                tint(false)
            }),
        );
        let pill = pill.on_hover_text(if at == 1 { treated } else { treat });
        if pill.clicked() {
            picked = Some(1);
        }
    }
    picked.filter(|&p| p != at)
}

/// A name field. `select`: it takes the focus with its whole text selected, so typing replaces it; pass it on the first
/// frame only. Escape puts back the text it had before it was typed in, and its window stays: [`escaped`] tells the
/// caller, so it sends nothing.
pub fn name_field(
    ui: &mut egui::Ui,
    text: &mut String,
    width: f32,
    select: bool,
) -> egui::Response {
    name_field_in(ui, text, width, select, egui::Margin::symmetric(4, 2))
}

/// [`name_field`] with its own room around the text.
pub fn name_field_in(
    ui: &mut egui::Ui,
    text: &mut String,
    width: f32,
    select: bool,
    margin: egui::Margin,
) -> egui::Response {
    let mut out = egui::TextEdit::singleline(text)
        .desired_width(width)
        .margin(margin)
        .show(ui);
    put_back_on_escape(ui, &out.response.response, text);
    if select {
        use egui::text::{CCursor, CCursorRange};
        out.response.request_focus();
        let end = CCursor::new(text.chars().count());
        out.state
            .cursor
            .set_char_range(Some(CCursorRange::two(CCursor::new(0), end)));
        out.state.store(ui.ctx(), out.response.id);
    }
    out.response.response
}

/// A text field's Escape, as [`name_field`]'s: the text it had before it was typed in comes back. For a field built
/// its own way (a hint in it), called right after it's shown.
pub fn put_back_on_escape(ui: &egui::Ui, field: &egui::Response, text: &mut String) {
    let before = field.id.with("before");
    if escaped(ui, field) {
        if let Some(old) = ui.data(|d| d.get_temp::<String>(before)) {
            *text = old;
        }
    } else if !field.has_focus() {
        ui.data_mut(|d| d.insert_temp(before, text.clone()));
    }
}

/// The hints' outline: light sky blue (DESIGN.md "Tutorials").
pub const HINT: Color32 = Color32::from_rgb(0x85, 0xb7, 0xeb);

/// The export icon's warm tan on a [`list_row`] (📦).
pub const LIST_TAN: Color32 = Color32::from_rgb(0xc9, 0xa1, 0x6a);

/// A hover hint, framed in [`HINT`]: use these instead of egui's `on_hover_text` and `on_disabled_hover_text`.
/// Not for tutorial tips (their own look) nor buttons.
pub trait Hint {
    fn hint(self, text: impl Into<egui::WidgetText>) -> Self;
    fn disabled_hint(self, text: impl Into<egui::WidgetText>) -> Self;
    /// A hint with a title: the title in gray, the text under it in white.
    fn titled_hint(self, title: &str, text: &str) -> Self;
}

impl Hint for egui::Response {
    fn hint(self, text: impl Into<egui::WidgetText>) -> Self {
        let text = text.into();
        hint_in(egui::Tooltip::for_enabled(&self), text);
        self
    }

    fn disabled_hint(self, text: impl Into<egui::WidgetText>) -> Self {
        hint_in(egui::Tooltip::for_disabled(&self), text.into());
        self
    }

    fn titled_hint(self, title: &str, text: &str) -> Self {
        let font = egui::TextStyle::Body.resolve(&self.ctx.global_style());
        let format = |color| egui::TextFormat::simple(font.clone(), color);
        let mut job = egui::text::LayoutJob::default();
        job.append(title, 0.0, format(DARK.muted));
        job.append(&format!("\n{text}"), 0.0, format(DARK.text));
        hint_in(egui::Tooltip::for_enabled(&self), job.into());
        self
    }
}

fn hint_in(mut tooltip: egui::Tooltip<'_>, text: egui::WidgetText) {
    let frame =
        egui::Frame::popup(&tooltip.popup.ctx().global_style()).stroke(Stroke::new(OUTLINE, HINT));
    tooltip.popup = tooltip.popup.frame(frame);
    tooltip.show(|ui| {
        // As egui's own: keeps the area from shrinking a tooltip with changing text (egui #5167).
        ui.set_max_width(ui.spacing().tooltip_width);
        ui.add(egui::Label::new(text));
    });
}

/// A "used by N" (DESIGN.md "Tutorials", "Used by N" lists on hover): with a list (`list`, from
/// [`crate::used_list::list`]), a faint dotted underline says it can be hovered, and the hover shows where. No jump on
/// a click.
pub fn used_label(ui: &mut egui::Ui, text: RichText, list: Option<String>) -> egui::Response {
    let Some(list) = list else {
        return ui.label(text);
    };
    let r = ui.add(egui::Label::new(text).sense(egui::Sense::hover()));
    let y = r.rect.bottom() - 0.5;
    let mut x = r.rect.left();
    while x < r.rect.right() {
        ui.painter()
            .circle_filled(egui::pos2(x + 0.5, y), 0.6, DARK.faint);
        x += 3.0;
    }
    r.hint(list)
}

/// A "used by N" inside another widget (a Load preset line): the hover shows where, when there's a list.
pub fn used_hint(r: egui::Response, list: Option<String>) -> egui::Response {
    match list {
        Some(list) => r.hint(list),
        None => r,
    }
}

/// A value with a picker (what can be clicked shows it): its text and a "▾", a light frame and
/// the hand on hover, no frame at rest.
pub fn picker(ui: &mut egui::Ui, text: egui::RichText) -> egui::Response {
    let text =
        egui::RichText::new(format!("{} ▾", text.text())).color(DARK.text.gamma_multiply(0.9));
    ui.add(egui::Button::new(text).frame_when_inactive(false))
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A card's "···" at the right end of `row`: shown while the pointer is over the card (`card`,
/// last frame's rectangle) or its menu is open; a click opens the card's menu, as its right click does.
pub fn card_dots(
    ui: &mut egui::Ui,
    id: egui::Id,
    row: egui::Rect,
    card: Option<egui::Rect>,
) -> egui::Response {
    row_dots(ui, id, row, card, true)
}

/// An input line's "···": as a card's, its color alone changing on hover, no frame.
pub fn line_dots(ui: &mut egui::Ui, id: egui::Id, row: egui::Rect) -> egui::Response {
    row_dots(ui, id, row, None, false)
}

fn row_dots(
    ui: &mut egui::Ui,
    id: egui::Id,
    row: egui::Rect,
    card: Option<egui::Rect>,
    framed: bool,
) -> egui::Response {
    let size = egui::vec2(21.0, row.height().max(14.0));
    // A card's at the column's right end; a line's inside its row.
    let right = if framed {
        ui.max_rect().right()
    } else {
        row.right()
    };
    let rect = egui::Rect::from_min_size(egui::pos2(right - size.x, row.top()), size);
    let response = ui.interact(rect, id, egui::Sense::click());
    let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&response));
    let over = ui.rect_contains_pointer(row) || card.is_some_and(|c| ui.rect_contains_pointer(c));
    if over || open || response.hovered() {
        let hot = response.hovered() || open;
        if hot && framed {
            ui.painter().rect(
                rect,
                CornerRadius::same(3),
                DARK.line,
                Stroke::new(OUTLINE * 0.5, DARK.muted),
                egui::StrokeKind::Inside,
            );
        }
        let color = if hot { DARK.text } else { DARK.faint };
        for i in [-1.0, 0.0, 1.0] {
            ui.painter()
                .circle_filled(rect.center() + egui::vec2(i * 5.0, 0.0), 1.3, color);
        }
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// The conditions icon (DESIGN.md "GUI", point 6): a funnel at the right end of `row`, just left
/// of its "···", lined up like the menu buttons; green while its conditions hold, gray while they don't. A click opens
/// the conditions editor (`click`: the stack is edited here).
pub fn funnel(
    ui: &mut egui::Ui,
    id: egui::Id,
    row: egui::Rect,
    holds: bool,
    click: bool,
) -> egui::Response {
    let size = egui::vec2(18.0, row.height().max(14.0));
    let right = ui.max_rect().right() - 21.0;
    let rect = egui::Rect::from_min_size(egui::pos2(right - size.x, row.top()), size);
    funnel_in(ui, id, rect, holds, click)
}

/// [`funnel`] at its own place: the stack header's, left of its "···".
pub fn funnel_in(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    holds: bool,
    click: bool,
) -> egui::Response {
    let sense = if click {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let response = ui.interact(rect, id, sense);
    let base = if holds { DARK.ok } else { DARK.faint };
    let color = if click && response.hovered() {
        DARK.text
    } else {
        base
    };
    let c = rect.center();
    let p = |x: f32, y: f32| c + egui::vec2(x, y);
    // The cone, then its stem (egui fills convex shapes only).
    ui.painter().add(egui::Shape::convex_polygon(
        vec![p(-5.5, -4.5), p(5.5, -4.5), p(1.3, 0.5), p(-1.3, 0.5)],
        color,
        Stroke::NONE,
    ));
    ui.painter().rect_filled(
        egui::Rect::from_min_max(p(-1.3, 0.0), p(1.3, 4.5)),
        0.0,
        color,
    );
    if click {
        response.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        response
    }
}

/// The small drawn icons: the bin (a menu with only Delete in it), an action card's two, the mode tree's gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Bin,
    Pencil,
    Gear,
    /// The record mark: red, whatever the pointer does.
    Record,
    /// Two fields change places: an arrow up, an arrow down.
    Swap,
}

/// An icon button laid out in place: faint at rest (the gear muted), the text color and a light frame on hover.
pub fn icon(ui: &mut egui::Ui, icon: Icon) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(20.0, 20.0), egui::Sense::click());
    draw_icon(ui, icon, rect, &response, false);
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// An icon button at `rect` (a card's row: the "···" beside it), drawn only while `shown` or hovered.
pub fn icon_at(
    ui: &mut egui::Ui,
    id: egui::Id,
    rect: egui::Rect,
    icon: Icon,
    shown: bool,
) -> egui::Response {
    let response = ui.interact(rect, id, egui::Sense::click());
    if shown || response.hovered() {
        draw_icon(ui, icon, rect, &response, true);
    }
    response.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub fn bin(ui: &mut egui::Ui) -> egui::Response {
    icon(ui, Icon::Bin)
}

pub fn gear(ui: &mut egui::Ui) -> egui::Response {
    icon(ui, Icon::Gear)
}

fn draw_icon(ui: &egui::Ui, icon: Icon, rect: egui::Rect, response: &egui::Response, snug: bool) {
    let hot = response.hovered() || response.has_focus();
    let painter = ui.painter();
    if hot {
        // A card's: snug, as its "···".
        let frame = if snug { rect.shrink(1.0) } else { rect };
        painter.rect(
            frame,
            CornerRadius::same(3),
            DARK.line,
            Stroke::new(OUTLINE * 0.5, DARK.muted),
            egui::StrokeKind::Inside,
        );
    }
    let rest = if icon == Icon::Gear {
        DARK.muted
    } else {
        DARK.faint
    };
    let color = if hot { DARK.text } else { rest };
    let stroke = Stroke::new(1.2, color);
    let c = rect.center();
    let p = |x: f32, y: f32| c + egui::vec2(x, y);
    match icon {
        Icon::Swap => {
            for (x, tip) in [(-3.0, -5.0), (3.0, 5.0)] {
                painter.line_segment([p(x, -5.0), p(x, 5.0)], stroke);
                let back = tip - 2.8 * f32::signum(tip);
                painter.line_segment([p(x - 2.6, back), p(x, tip)], stroke);
                painter.line_segment([p(x + 2.6, back), p(x, tip)], stroke);
            }
        }
        Icon::Bin => {
            // The lid and its handle.
            painter.line_segment([p(-5.0, -3.5), p(5.0, -3.5)], stroke);
            painter.line_segment([p(-1.8, -5.5), p(1.8, -5.5)], stroke);
            painter.line_segment([p(-1.8, -5.5), p(-1.8, -3.5)], stroke);
            painter.line_segment([p(1.8, -5.5), p(1.8, -3.5)], stroke);
            // The body, slightly narrower at the bottom, with two ribs.
            painter.add(egui::Shape::closed_line(
                vec![p(-4.0, -2.0), p(4.0, -2.0), p(3.2, 5.5), p(-3.2, 5.5)],
                stroke,
            ));
            painter.line_segment([p(-1.2, -0.5), p(-1.0, 4.0)], stroke);
            painter.line_segment([p(1.2, -0.5), p(1.0, 4.0)], stroke);
        }
        Icon::Pencil => {
            // The body, slanted, its tip at the bottom left, a line where the eraser starts.
            painter.add(egui::Shape::closed_line(
                vec![p(2.8, -5.8), p(5.6, -3.0), p(-2.6, 5.2), p(-5.4, 2.4)],
                stroke,
            ));
            painter.line_segment([p(1.2, -4.2), p(4.0, -1.4)], stroke);
            painter.add(egui::Shape::convex_polygon(
                vec![p(-5.4, 2.4), p(-2.6, 5.2), p(-6.2, 6.0)],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Gear => {
            // Eight teeth around a ring (a stroke: its hole shows whatever is under it).
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::TAU / 8.0;
                let d = egui::vec2(a.cos(), a.sin());
                painter.line_segment([c + d * 4.5, c + d * 7.0], Stroke::new(2.2, color));
            }
            painter.circle_stroke(c, 3.6, Stroke::new(2.2, color));
        }
        Icon::Record => paint_sign(painter, c, 16.0, &look::RECORD, level(Level::Red)),
    }
}

/// Escape for an editor or a dialog: pressed, and no menu or dropdown open in it. An open one takes the first Escape
/// (egui closes it on the same key without taking it), so the window behind never closes with it and loses its work
/// (one rule for every hand-made editor and dialog). Call it before the editor draws its menus
/// and dropdowns: it reads whether one was open last frame, which drawing them this frame would change.
/// A field typing takes it too (it puts its old value back), and a dialog over the editor.
pub fn escape_closes(ctx: &egui::Context) -> bool {
    escape_closes_layer(ctx, None)
}

/// [`escape_closes`] for an editor that blocks what's under it ([`block_under`]): `own`, its layer, isn't one over it.
pub fn escape_closes_layer(ctx: &egui::Context, own: Option<egui::LayerId>) -> bool {
    ctx.input(|i| i.key_pressed(egui::Key::Escape))
        && !egui::Popup::is_any_open(ctx)
        && !was_typing(ctx)
        && ctx
            .memory(|m| m.top_modal_layer())
            .is_none_or(|top| Some(top) == own)
}

/// An editor over another one (App signals over the LED canvas): the one under it takes no click nor Escape,
/// as under a dialog. Call it every frame with the editor's layer.
pub fn block_under(ctx: &egui::Context, own: egui::LayerId) {
    ctx.memory_mut(|m| m.set_modal_layer(own));
}

fn typing_id() -> egui::Id {
    egui::Id::unique("sidestick-typing")
}

/// Notes at the end of each frame whether a text field has the keyboard: egui drops a field's focus on Escape before
/// the next frame is drawn, so that frame can't tell any more that the Escape was the field's ([`was_typing`]).
pub fn note_typing(ctx: &egui::Context) {
    let typing = ctx.text_edit_focused();
    ctx.data_mut(|d| d.insert_temp(typing_id(), typing));
}

/// A text field had the keyboard at the end of the last frame: an Escape now is the field's, not its window's.
pub fn was_typing(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp(typing_id())).unwrap_or(false)
}

fn keys_taken_id() -> egui::Id {
    egui::Id::unique("sidestick-keys-taken")
}

/// A key capture runs this frame (the key editor reading the real keys, a macro's Record): the window's own
/// shortcuts (F1 to F3) leave the keys to it (F-keys are common sim binds).
pub fn note_keys_taken(ctx: &egui::Context) {
    let frame = ctx.cumulative_frame_nr();
    ctx.data_mut(|d| d.insert_temp(keys_taken_id(), frame));
}

/// A key capture ran this frame or the last (the shortcuts are read before the editors draw).
pub fn keys_taken(ctx: &egui::Context) -> bool {
    let at: Option<u64> = ctx.data(|d| d.get_temp(keys_taken_id()));
    at.is_some_and(|at| at + 1 >= ctx.cumulative_frame_nr())
}

/// Escape left this field (its old value is back: [`name_field`] does it).
pub fn escaped(ui: &egui::Ui, field: &egui::Response) -> bool {
    field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Escape))
}

/// Escape for a preset's name field, which holds the editor's Escape while it's open: the field had the keyboard, or
/// nothing has it (a click beside it took it away). egui drops the focus on Escape at the frame's start, so "had the
/// keyboard" is `lost_focus` too.
pub fn escape_closes_name(ui: &egui::Ui, field: &egui::Response) -> bool {
    ui.input(|i| i.key_pressed(egui::Key::Escape))
        && (field.has_focus() || field.lost_focus() || ui.memory(|m| m.focused().is_none()))
}

/// Outlines what `add` draws (a field) in `color`, if any: a field whose value is refused ("Another profile has this
/// name"), in orange.
pub fn outlined<R>(
    ui: &mut egui::Ui,
    color: Option<Color32>,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    ui.scope(|ui| {
        if let Some(c) = color {
            let v = ui.visuals_mut();
            for w in [
                &mut v.widgets.inactive,
                &mut v.widgets.hovered,
                &mut v.widgets.active,
            ] {
                w.bg_stroke = Stroke::new(OUTLINE * 0.5, c);
            }
            v.selection.stroke = Stroke::new(OUTLINE * 0.5, c);
        }
        add(ui)
    })
    .inner
}

/// A line of a list in a dropdown (the profiles, the presets): **the whole line picks it**, no outline on its name, a
/// light fill under the mouse, the selected one's fill across the line; its icons on the right ([`list_icon`]), drawn
/// after the line so they keep their own clicks. `picks` false: the line can't be picked (the name
/// shown faint by the caller), its icons still work. Returns the line's response (its hints and its click).
pub fn list_row(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + std::fmt::Debug,
    width: f32,
    selected: bool,
    picks: bool,
    contents: impl FnOnce(&mut egui::Ui),
) -> egui::Response {
    let row = egui::vec2(width, ui.spacing().interact_size.y);
    let rect = egui::Rect::from_min_size(ui.cursor().min, row);
    let sense = match picks {
        true => egui::Sense::click(),
        false => egui::Sense::hover(),
    };
    let line = ui.interact(rect, ui.scope_id().with(("list-row", salt)), sense);
    let fill = match (selected, picks && ui.rect_contains_pointer(rect)) {
        (true, _) => Some(ui.visuals().selection.bg_fill),
        (false, true) => Some(ui.visuals().widgets.hovered.weak_bg_fill),
        (false, false) => None,
    };
    if let Some(fill) = fill {
        let radius = ui.visuals().widgets.inactive.corner_radius;
        ui.painter().rect_filled(rect, radius, fill);
    }
    ui.allocate_ui_with_layout(
        row,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_width(width);
            // One with no icon too: measured shorter, the list would be too short for its lines.
            ui.set_min_height(row.y);
            contents(ui);
        },
    );
    line
}

/// An icon on a [`list_row`]: no outline, in its own color at rest (`rest`: 📦 [`LIST_TAN`], ✕ `DARK.muted`), sky blue
/// ([`HINT`]) under the mouse. egui's emoji font has one color
/// per sign, so the color is a tint.
pub fn list_icon(ui: &mut egui::Ui, text: &str, rest: Color32) -> egui::Response {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let size = (ui.painter())
        .layout_no_wrap(text.to_string(), font.clone(), rest)
        .size();
    let pad = ui.spacing().button_padding;
    let (rect, response) = ui.allocate_exact_size(size + 2.0 * pad, egui::Sense::click());
    let color = match response.hovered() {
        true => HINT,
        false => rest,
    };
    (ui.painter()).text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        text,
        font,
        color,
    );
    response
}

/// A tip's or a hint's text with its marked words (`**+ New**`) in sky blue, the rest white: the opening words' color
/// code.
pub fn marked(text: &str, font: egui::FontId) -> egui::text::LayoutJob {
    marked_on(text, font, DARK.text)
}

/// [`marked`], the rest in `rest`.
pub fn marked_on(text: &str, font: egui::FontId, rest: Color32) -> egui::text::LayoutJob {
    use crate::changelog::Span;
    let mut job = egui::text::LayoutJob::default();
    for span in crate::changelog::spans(text) {
        let (t, color) = match span {
            Span::Bold(t) => (t, HINT),
            Span::Plain(t) | Span::Code(t) => (t, rest),
        };
        job.append(&t, 0.0, egui::TextFormat::simple(font.clone(), color));
    }
    job
}

/// A tip's title: white, a short sky blue line under it, as the opening words' title.
pub fn tip_title(ui: &mut egui::Ui, title: impl Into<String>) {
    ui.label(egui::RichText::new(title.into()).strong());
    ui.add_space(3.0);
    let (line, _) = ui.allocate_exact_size(egui::vec2(40.0, 2.0), egui::Sense::hover());
    ui.painter().rect_filled(line, 1.0, HINT);
}

/// A tip's body, its marked words in sky blue ([`marked`]), wrapped to the tip's width.
pub fn tip_body(ui: &mut egui::Ui, body: &str) {
    let font = egui::TextStyle::Body.resolve(ui.style());
    let mut job = marked(body, font);
    job.wrap.max_width = ui.available_width();
    ui.label(job);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Windows in light mode : our colors still, never egui's light ones.
    #[test]
    fn our_look_whatever_windows_says() {
        let ctx = egui::Context::default();
        apply(&ctx, &DARK);
        assert_eq!(
            ctx.global_style().visuals.widgets.inactive.bg_fill,
            DARK.card
        );
        ctx.set_theme(egui::ThemePreference::Light);
        assert_eq!(
            ctx.global_style().visuals.widgets.inactive.bg_fill,
            DARK.card,
            "egui's light theme carries our look too"
        );
        ctx.set_theme(egui::ThemePreference::System);
        assert_eq!(
            ctx.global_style().visuals.widgets.inactive.bg_fill,
            DARK.card
        );
    }
}
