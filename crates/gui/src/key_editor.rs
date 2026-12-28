//! The key editor (DESIGN.md "Keyboard and mouse", "Picking the keys"; sketch gui/key-editor.html): the same for the
//! key press action and a single step of the macro editor. Its keys picked, a 75% keyboard in the user's layout and
//! "Numpad and more". Clicks always; the real keys held light their keys and pick them once let go, only while Off.
//! The rules are [`crate::key_board`]'s, the layout [`crate::key_layout`]'s.

use std::time::Duration;

use eframe::egui::{
    self, Color32, CornerRadius, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Vec2,
};
use sidestick_core::keys::{Key, KeyCombo};

use crate::i18n::Words;
use crate::key_board::{
    BoardKey, COMPACT_UNITS, HEIGHT_UNITS, Label, MORE_UNITS, Pick, RealKeys, board, needs_more,
};
use crate::look::TextSize;
use crate::theme::{DARK, HINT, OUTLINE};

/// A key width, in points: the 75% board is 544 wide, 697 with "Numpad and more".
const UNIT: f32 = 34.0;
const GAP: f32 = 4.0;
/// The sketch's picked blue (its fill a lighter shade of it).
const PICKED: Color32 = Color32::from_rgb(0x37, 0x8a, 0xdd);
const PICKED_FILL: Color32 = Color32::from_rgba_unmultiplied_const(0x37, 0x8a, 0xdd, 90);
const KEY_FILL: Color32 = Color32::from_rgb(0x3a, 0x39, 0x36);
const KEY_HOVER: Color32 = Color32::from_rgb(0x45, 0x44, 0x3f);

/// What the key editor keeps between frames.
#[derive(Debug, Clone, Default)]
pub struct KeyEditState {
    pick: Pick,
    /// The keys as this editor last saw or set them: changed under it (an undo, another step), the pick follows.
    seen: Option<KeyCombo>,
    more: bool,
    /// The real keys, while Off (None while On, or not yet read).
    real: Option<RealKeys>,
}

impl KeyEditState {
    /// The real keys are read: everything the window would do with a key is the editor's, Esc aside.
    pub fn live(&self) -> bool {
        self.real.is_some()
    }

    /// Forgets the open keys (a macro step closed): the next one starts afresh.
    pub fn reset(&mut self) {
        *self = KeyEditState::default();
    }
}

/// The board's width, "Numpad and more" open or not: the editor around it is at least this wide.
pub fn width(st: &KeyEditState) -> f32 {
    UNIT * if st.more { MORE_UNITS } else { COMPACT_UNITS }
}

/// The key editor's body: "Keys" and its chips, the keyboard, its layout's line and "Numpad and more". `off`: the real
/// keys light the board (never while On). The keys change at once with a pick;
/// nothing picked, they stay as they were.
pub fn keys_ui(
    ui: &mut egui::Ui,
    w: &Words,
    keys: &mut KeyCombo,
    st: &mut KeyEditState,
    off: bool,
) {
    let layout = crate::key_layout::layout();
    let board = board(layout);
    if st.seen.as_ref() != Some(keys) {
        st.pick = Pick::of(keys);
        st.seen = Some(keys.clone());
        st.more |= needs_more(&board, keys.keys());
    }
    // The real keys: only while Off and our window has the focus (keys typed in another program never light it), and
    // only keys the board has (no F13 or media keys, IDEAS.md "Keys no keyboard has"). Focus back: the keys still
    // held (the Alt of Alt+Tab) count once let go.
    let read = off && ui.input(|i| i.focused);
    let down: Vec<Key> = if read {
        let all = crate::action_editor::keys_down();
        board
            .iter()
            .filter_map(|b| b.key)
            .filter(|k| all.contains(k))
            .collect()
    } else {
        Vec::new()
    };
    match (&mut st.real, read) {
        (None, true) => st.real = Some(RealKeys::new(&down, layout.altgr)),
        (Some(_), false) => st.real = None,
        _ => {}
    }
    if let Some(real) = &mut st.real {
        if let Some(pick) = real.update(&down) {
            st.pick = pick;
        }
        if needs_more(&board, real.lit()) {
            st.more = true;
        }
        // Read each frame while it's in front (Windows' key state; a hook on our own thread only tells the two Enters apart): about 30 a second.
        ui.ctx().request_repaint_after(Duration::from_millis(30));
    }
    let lit: Vec<Key> = st
        .real
        .as_ref()
        .map(|r| r.lit().to_vec())
        .unwrap_or_default();

    chips(ui, w, keys, st);
    ui.add_space(4.0);
    let hint = if off {
        "key_editor.hint"
    } else {
        "key_editor.hint_on"
    };
    ui.label(RichText::new(w.get(hint, &[])).color(DARK.muted));
    ui.add_space(12.0);
    keyboard(ui, w, &board, st, &lit);
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        ui.label(
            RichText::new(w.get("key_editor.layout", &[("layout", &layout.name)]))
                .color(DARK.faint),
        );
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let more = if st.more {
                "key_editor.more_open"
            } else {
                "key_editor.more"
            };
            let opens_alone = needs_more(&board, &st.pick.keys());
            if ui
                .add_enabled(
                    !(st.more && opens_alone),
                    egui::Button::new(RichText::new(w.get(more, &[]))).selected(st.more),
                )
                .clicked()
            {
                st.more = !st.more;
            }
        });
    });
    if let Some(combo) = st.pick.combo()
        && combo != *keys
    {
        *keys = combo;
        st.seen = Some(keys.clone());
    }
}

/// "Keys", then the keys picked as chips, Clear at the right; nothing picked: what stays.
fn chips(ui: &mut egui::Ui, w: &Words, keys: &KeyCombo, st: &mut KeyEditState) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(w.get("device.editor.keys", &[])).color(DARK.faint));
        let picked = st.pick.keys();
        if picked.is_empty() {
            ui.label(
                RichText::new(w.get("key_editor.nothing", &[("keys", &keys.to_string())]))
                    .color(DARK.faint),
            );
        }
        for (i, k) in picked.iter().enumerate() {
            if i > 0 {
                ui.label(RichText::new("+").color(DARK.faint));
            }
            egui::Frame::new()
                .fill(PICKED_FILL)
                .stroke(Stroke::new(OUTLINE, PICKED))
                .corner_radius(CornerRadius::same(4))
                .inner_margin(egui::Margin::symmetric(6, 1))
                .show(ui, |ui| ui.label(RichText::new(k.to_string()).strong()));
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add_enabled(
                    !picked.is_empty(),
                    egui::Button::new(RichText::new(w.get("key_editor.clear", &[]))),
                )
                .clicked()
            {
                st.pick.clear();
            }
        });
    });
}

fn keyboard(ui: &mut egui::Ui, w: &Words, board: &[BoardKey], st: &mut KeyEditState, lit: &[Key]) {
    let (area, _) =
        ui.allocate_exact_size(Vec2::new(width(st), HEIGHT_UNITS * UNIT), Sense::hover());
    for (i, b) in board.iter().enumerate() {
        if b.spot.extra && !st.more {
            continue;
        }
        let min = area.min + Vec2::new(b.spot.x, b.spot.y) * UNIT;
        let rect =
            Rect::from_min_size(min, Vec2::new(b.spot.w, b.spot.h) * UNIT - Vec2::splat(GAP));
        let r = ui.interact(
            rect,
            egui::Id::unique(("key-editor-key", i)),
            if b.key.is_some() {
                Sense::click()
            } else {
                Sense::hover()
            },
        );
        let picked = b.key.is_some_and(|k| st.pick.has(k));
        let is_lit = b.key.is_some_and(|k| lit.contains(&k));
        let (fill, stroke) = if picked {
            (PICKED_FILL, Stroke::new(OUTLINE, PICKED))
        } else if r.hovered() && b.key.is_some() {
            (KEY_HOVER, Stroke::new(OUTLINE * 0.5, DARK.faint))
        } else {
            (KEY_FILL, Stroke::new(OUTLINE * 0.5, DARK.line))
        };
        let p = ui.painter();
        p.rect(
            rect,
            CornerRadius::same(4),
            fill,
            stroke,
            StrokeKind::Inside,
        );
        if is_lit {
            p.rect_stroke(
                rect.shrink(1.0),
                CornerRadius::same(3),
                Stroke::new(2.0, HINT),
                StrokeKind::Inside,
            );
        }
        let color = match (b.key, picked || is_lit || r.hovered()) {
            (None, _) => DARK.line,
            (Some(k), false) if !k.is_modifier() => DARK.muted,
            _ => DARK.text,
        };
        cap(ui, w, rect, &b.label, color);
        if r.clicked()
            && let Some(k) = b.key
        {
            st.pick.click(k);
        }
        if let Some(k) = b.key {
            r.on_hover_text(k.to_string());
        }
    }
}

/// A key's label: its word, or its signs (the Shift one at the top left, the plain one at the bottom left, as on a
/// keycap; one sign centered).
fn cap(ui: &egui::Ui, w: &Words, rect: Rect, label: &Label, color: Color32) {
    let p = ui.painter();
    let font = crate::theme::font(TextSize::Body);
    let centered = |text: String| {
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            text,
            font.clone(),
            color,
        );
    };
    match label {
        Label::Word(key) => centered(w.get(key, &[])),
        Label::F(n) => centered(w.get("key_editor.cap_f", &[("n", &n.to_string())])),
        Label::Signs { top: None, bottom } => centered(bottom.to_string()),
        Label::Signs {
            top: Some(top),
            bottom,
        } => {
            let at = |dy: f32| Pos2::new(rect.left() + 7.0, rect.center().y + dy);
            p.text(
                at(-8.0),
                egui::Align2::LEFT_CENTER,
                top.to_string(),
                font.clone(),
                color,
            );
            p.text(
                at(8.0),
                egui::Align2::LEFT_CENTER,
                bottom.to_string(),
                font.clone(),
                color,
            );
        }
        Label::Blank => {}
    }
}
