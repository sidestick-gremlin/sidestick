//! The slider (style.html): a thin rail filled to a round thumb, moved with the mouse, or the arrows once focused. What it
//! moves is its caller's.

use eframe::egui::{self, CursorIcon, Rect, Sense, Stroke, pos2, vec2};

use crate::theme::{self, DARK};

/// What the hand did to it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Slid {
    /// The mouse, at this place: 0 the left end, 1 the right one.
    To(f32),
    /// The arrows, this many steps to the right (left when negative).
    Steps(i32),
}

/// The rail, `width` wide, its thumb `at` 0 … 1.
pub fn rail(ui: &mut egui::Ui, width: f32, at: f32) -> Option<Slid> {
    const THUMB: f32 = 6.0;
    let (rect, response) = ui.allocate_exact_size(vec2(width, 16.0), Sense::click_and_drag());
    let (left, right) = (rect.left() + THUMB, rect.right() - THUMB);
    let mut slid = None;
    let mut at = at.clamp(0.0, 1.0);
    if (response.is_pointer_button_down_on() || response.clicked())
        && let Some(p) = response.interact_pointer_pos()
    {
        at = ((p.x - left) / (right - left)).clamp(0.0, 1.0);
        slid = Some(Slid::To(at));
    }
    if response.has_focus() {
        let pressed = |k| i32::from(ui.input(|i| i.key_pressed(k)));
        let steps = pressed(egui::Key::ArrowRight) + pressed(egui::Key::ArrowUp)
            - pressed(egui::Key::ArrowLeft)
            - pressed(egui::Key::ArrowDown);
        if steps != 0 {
            slid = Some(Slid::Steps(steps));
        }
        // The arrows are its own while it has the focus: they'd go to the next control.
        ui.memory_mut(|m| {
            let arrows = egui::EventFilter {
                horizontal_arrows: true,
                vertical_arrows: true,
                ..Default::default()
            };
            m.set_focus_lock_filter(response.id, arrows);
        });
    }
    let x = left + (right - left) * at;
    let bar = |from: f32, to: f32| {
        Rect::from_min_max(
            pos2(from, rect.center().y - 2.0),
            pos2(to, rect.center().y + 2.0),
        )
    };
    let p = ui.painter();
    p.rect_filled(bar(rect.left(), rect.right()), 2.0, DARK.line);
    p.rect_filled(bar(rect.left(), x), 2.0, DARK.muted);
    p.circle_filled(pos2(x, rect.center().y), THUMB, DARK.text);
    if response.has_focus() {
        p.circle_stroke(
            pos2(x, rect.center().y),
            THUMB + 2.0,
            Stroke::new(1.0, theme::HINT),
        );
    }
    response.on_hover_cursor(CursorIcon::PointingHand);
    slid
}
