//! A device's screen in the window: the very drawing its device shows ([`sidestick_draw`]), drawn for this size and kept as long as it's shown.

use std::sync::{Arc, Mutex, PoisonError};

use eframe::egui::emath::GuiRounding;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke};
use sidestick_core::led::Color;
use sidestick_core::screen::OwnPicture;
use sidestick_core::screen::layout::HEIGHT;
use sidestick_draw::pictures::Own;
use sidestick_draw::{Look, Picture};

use crate::theme::{DARK, OUTLINE};

/// What a picture is of.
#[derive(Clone, PartialEq)]
enum Of {
    /// A screen this wide.
    Screen(Box<Look>, u16),
    /// A ready-made icon, in one color on another.
    Icon(&'static str, Color32, Color32),
    /// A picture of the user's own, read, on what's behind it.
    Own(OwnPicture, Option<Own>, Color32),
}

/// A picture on the graphics card.
struct Kept {
    of: Of,
    high: u32,
    texture: egui::TextureHandle,
    /// The last pass that showed it.
    seen: u64,
}

/// The window's pictures, the same in several places kept once.
#[derive(Clone, Default)]
struct Pictures(Arc<Mutex<Vec<Kept>>>);

/// What's seen of a screen in `rect`, as big as it is.
pub fn paint(ui: &egui::Ui, rect: Rect, look: Look) {
    let rect = rect.round_to_pixels(ui.ctx().pixels_per_point());
    let width = (HEIGHT * rect.width() / rect.height()).round() as u16;
    put(ui, rect, Of::Screen(Box::new(look), width));
    let edge = Stroke::new(OUTLINE * 0.5, DARK.line);
    (ui.painter()).rect_stroke(rect, CornerRadius::ZERO, edge, egui::StrokeKind::Outside);
}

/// A ready-made icon on what's behind it, `rect` a square.
pub fn icon(ui: &egui::Ui, rect: Rect, name: &'static str, color: Color32, back: Color32) {
    let rect = rect.round_to_pixels(ui.ctx().pixels_per_point());
    put(ui, rect, Of::Icon(name, color, back));
}

/// A picture of the user's own, `rect` a square.
pub fn own(ui: &egui::Ui, rect: Rect, picture: &OwnPicture, back: Color32) {
    let rect = rect.round_to_pixels(ui.ctx().pixels_per_point());
    let read = sidestick_draw::pictures::get(picture);
    put(ui, rect, Of::Own(picture.clone(), read, back));
}

fn put(ui: &egui::Ui, rect: Rect, of: Of) {
    let high = (rect.height() * ui.ctx().pixels_per_point()).round() as u32;
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    if let Some(texture) = texture(ui.ctx(), of, high) {
        ui.painter().image(texture, rect, whole, Color32::WHITE);
    }
}

fn drawn(of: &Of, high: u32) -> Option<Picture> {
    let plain = |c: Color32| Color::rgb(c.r(), c.g(), c.b());
    match of {
        Of::Screen(look, width) => Some(sidestick_draw::in_sight(look, *width, high)),
        Of::Icon(name, color, back) => {
            sidestick_draw::icon(name, high, plain(*color), plain(*back))
        }
        Of::Own(picture, _, back) => sidestick_draw::own(picture, high, plain(*back)),
    }
}

fn texture(ctx: &egui::Context, of: Of, high: u32) -> Option<egui::TextureId> {
    let pictures: Pictures =
        ctx.data_mut(|d| (d.get_temp_mut_or_default::<Pictures>(egui::Id::NULL)).clone());
    let mut kept = pictures.0.lock().unwrap_or_else(PoisonError::into_inner);
    let pass = ctx.cumulative_pass_nr();
    // A number that runs leaves one behind at each change.
    kept.retain(|k| k.seen + 1 >= pass);
    if let Some(k) = kept.iter_mut().find(|k| (&k.of, k.high) == (&of, high)) {
        k.seen = pass;
        return Some(k.texture.id());
    }
    let p = drawn(&of, high)?;
    let size = [p.width, p.height].map(|n| n as usize);
    let image = egui::ColorImage::from_rgba_unmultiplied(size, &p.rgba);
    let texture = ctx.load_texture("screen", image, egui::TextureOptions::LINEAR);
    let id = texture.id();
    kept.push(Kept {
        of,
        high,
        texture,
        seen: pass,
    });
    Some(id)
}
