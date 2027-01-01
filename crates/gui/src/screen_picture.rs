//! A device's screen in the window: the very drawing its device shows ([`sidestick_draw`]), drawn for this size and kept as long as it's shown.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::emath::GuiRounding;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke};
use sidestick_core::screen::ScreenShow;
use sidestick_core::screen::layout::HEIGHT;
use sidestick_draw::{KeyLight, Look};

use crate::theme::{DARK, OUTLINE};

/// A picture on the graphics card.
struct Kept {
    look: Look,
    width: u16,
    high: u32,
    texture: egui::TextureHandle,
    /// The last pass that showed it.
    seen: u64,
}

/// The window's pictures, the same in several places kept once.
#[derive(Clone, Default)]
struct Pictures(Arc<Mutex<Vec<Kept>>>);

/// What's seen of a screen in `rect`, as big as it is, on its key's lights.
pub fn paint(ui: &egui::Ui, rect: Rect, show: &ScreenShow, light: KeyLight) {
    let dots = ui.ctx().pixels_per_point();
    let rect = rect.round_to_pixels(dots);
    let width = (HEIGHT * rect.width() / rect.height()).round() as u16;
    let high = (rect.height() * dots).round() as u32;
    let texture = texture(ui.ctx(), Look::of(show, light), width, high);
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    (ui.painter()).image(texture, rect, whole, Color32::WHITE);
    let edge = Stroke::new(OUTLINE * 0.5, DARK.line);
    (ui.painter()).rect_stroke(rect, CornerRadius::ZERO, edge, egui::StrokeKind::Outside);
}

fn texture(ctx: &egui::Context, look: Look, width: u16, high: u32) -> egui::TextureId {
    let pictures: Pictures =
        ctx.data_mut(|d| (d.get_temp_mut_or_default::<Pictures>(egui::Id::NULL)).clone());
    let mut kept = pictures.0.lock().unwrap_or_else(PoisonError::into_inner);
    let pass = ctx.cumulative_pass_nr();
    // A number that runs leaves one behind at each change.
    kept.retain(|k| k.seen + 1 >= pass);
    let this = |k: &&mut Kept| (&k.look, k.width, k.high) == (&look, width, high);
    if let Some(k) = kept.iter_mut().find(this) {
        k.seen = pass;
        return k.texture.id();
    }
    let p = sidestick_draw::in_sight(&look, width, high);
    let size = [p.width, p.height].map(|n| n as usize);
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &p.rgba);
    let texture = ctx.load_texture("screen", image, egui::TextureOptions::LINEAR);
    let id = texture.id();
    kept.push(Kept {
        look,
        width,
        high,
        texture,
        seen: pass,
    });
    id
}
