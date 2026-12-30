//! A key's picture, and a strip's with its parts: their words in one color on another, drawn by Windows (GDI: no font of ours, no crate).

use sidestick_core::led::Color;
use sidestick_core::screen::Face;
use sidestick_core::screen::layout::{HEIGHT, layout};
use windows::Win32::Foundation::{COLORREF, SIZE};
use windows::Win32::Graphics::Gdi::{
    ANTIALIASED_QUALITY, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CLIP_DEFAULT_PRECIS,
    CreateCompatibleDC, CreateDIBSection, CreateFontW, DEFAULT_CHARSET, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, FW_SEMIBOLD, GdiFlush, GetTextExtentPoint32W, HBITMAP, HDC, HFONT, HGDIOBJ,
    OUT_DEFAULT_PRECIS, SelectObject, SetBkMode, SetTextColor, TRANSPARENT, TextOutW,
};
use windows::core::w;

use super::bar;
use super::panel::shown;
use super::strips::StripLook;

/// `face` on a screen `width` wide, RGB565, a row after the other, its colors as this screen shows them right ([`shown`]). Plain
/// background when Windows won't draw.
pub fn picture(face: &Face, width: u16, color: Color, background: Color) -> Vec<u16> {
    let (color, background) = (shown(color), shown(background));
    let Some(mut canvas) = Canvas::new(usize::from(width), HEIGHT as usize, background) else {
        let n = usize::from(width) * HEIGHT as usize;
        return vec![rgb565(packed(background)); n];
    };
    let words = layout(face, f32::from(width), |text, size| {
        canvas.extent(text, size).0 as f32
    });
    for w in words {
        canvas.write(&w.text, w.size, w.x, w.y, color);
    }
    canvas.pixels()
}

/// A whole strip, its parts over its bar: never a part alone ([`bar`]).
pub fn strip(look: &StripLook) -> Vec<u16> {
    let mut all = bar::picture(look.level);
    let size = usize::from(bar::WIDTH) * HEIGHT as usize;
    for (rows, part) in all.chunks_mut(size).zip(&look.parts) {
        if let Some(p) = part {
            rows.copy_from_slice(&picture(&p.face, bar::WIDTH, p.color, p.background));
        }
    }
    all
}

/// A bitmap Windows writes on, let go with everything it holds.
struct Canvas {
    dc: HDC,
    bitmap: HBITMAP,
    bits: *mut u32,
    count: usize,
    old_bitmap: HGDIOBJ,
    /// The font in use, at this size.
    font: Option<(i32, HFONT, HGDIOBJ)>,
}

impl Canvas {
    fn new(width: usize, height: usize, background: Color) -> Option<Self> {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                biHeight: -(height as i32), // the top row first
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let count = width * height;
        // SAFETY: a memory DC and a bitmap of ours, both let go in `drop`; `count` pixels of 32 bits, no padding at that depth.
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0);
            let (Ok(bitmap), false) = (bitmap, bits.is_null()) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let bits = bits.cast::<u32>();
            std::slice::from_raw_parts_mut(bits, count).fill(packed(background));
            let old_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
            SetBkMode(dc, TRANSPARENT);
            Some(Self {
                dc,
                bitmap,
                bits,
                count,
                old_bitmap,
                font: None,
            })
        }
    }

    fn font(&mut self, size: f32) {
        let size = size.round() as i32;
        if self.font.is_some_and(|(s, ..)| s == size) {
            return;
        }
        self.drop_font();
        // SAFETY: the font is ours, let go in `drop_font` once the old one is back.
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                FW_SEMIBOLD.0 as i32,
                0,
                0,
                0,
                DEFAULT_CHARSET,
                OUT_DEFAULT_PRECIS,
                CLIP_DEFAULT_PRECIS,
                ANTIALIASED_QUALITY,
                0,
                w!("Segoe UI"),
            );
            let old = SelectObject(self.dc, HGDIOBJ(font.0));
            self.font = Some((size, font, old));
        }
    }

    fn drop_font(&mut self) {
        if let Some((_, font, old)) = self.font.take() {
            // SAFETY: our own font, no longer selected.
            unsafe {
                SelectObject(self.dc, old);
                let _ = DeleteObject(HGDIOBJ(font.0));
            }
        }
    }

    /// How wide and how high a text is, in pixels.
    fn extent(&mut self, text: &str, size: f32) -> (i32, i32) {
        self.font(size);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let mut out = SIZE::default();
        // SAFETY: our DC, a buffer alive for the call.
        let _ = unsafe { GetTextExtentPoint32W(self.dc, &wide, &mut out) };
        (out.cx, out.cy)
    }

    /// A text, its middle there.
    fn write(&mut self, text: &str, size: f32, x: f32, y: f32, color: Color) {
        let (w, h) = self.extent(text, size);
        let wide: Vec<u16> = text.encode_utf16().collect();
        let (left, top) = (x - w as f32 / 2.0, y - h as f32 / 2.0);
        let [r, g, b] = [color.r, color.g, color.b].map(u32::from);
        // SAFETY: as `extent`.
        unsafe {
            SetTextColor(self.dc, COLORREF(b << 16 | g << 8 | r));
            let _ = TextOutW(self.dc, left.round() as i32, top.round() as i32, &wide);
        }
    }

    fn pixels(&self) -> Vec<u16> {
        // SAFETY: the bitmap is alive and Windows is done with it once flushed; `count` is its size.
        unsafe {
            let _ = GdiFlush();
            (std::slice::from_raw_parts(self.bits, self.count).iter())
                .map(|&p| rgb565(p))
                .collect()
        }
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        self.drop_font();
        // SAFETY: our own objects, let go once.
        unsafe {
            SelectObject(self.dc, self.old_bitmap);
            let _ = DeleteObject(HGDIOBJ(self.bitmap.0));
            let _ = DeleteDC(self.dc);
        }
    }
}

/// `0x00RRGGBB`, the bitmap's pixels.
fn packed(c: Color) -> u32 {
    u32::from(c.r) << 16 | u32::from(c.g) << 8 | u32::from(c.b)
}

/// `0x00RRGGBB` as the device wants it.
fn rgb565(p: u32) -> u16 {
    let (r, g, b) = (p >> 16 & 0xFF, p >> 8 & 0xFF, p & 0xFF);
    ((r >> 3) << 11 | (g >> 2) << 5 | b >> 3) as u16
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHITE: Color = Color::rgb(255, 255, 255);
    const BLUE: Color = Color::rgb(0, 0, 170);

    #[test]
    fn colors() {
        assert_eq!(rgb565(packed(WHITE)), 0xFFFF);
        assert_eq!(rgb565(packed(Color::rgb(255, 0, 0))), 0xF800);
        assert_eq!(rgb565(packed(Color::rgb(0, 255, 0))), 0x07E0);
        assert_eq!(rgb565(packed(Color::rgb(0, 0, 255))), 0x001F);
    }

    /// The pixels that aren't the background: their box, left, top, right, bottom.
    fn drawn(p: &[u16], width: usize) -> (usize, usize, usize, usize) {
        let lit = (0..p.len()).filter(|&i| p[i] != p[0]);
        lit.fold((usize::MAX, usize::MAX, 0, 0), |(l, t, r, b), i| {
            let (x, y) = (i % width, i / width);
            (l.min(x), t.min(y), r.max(x), b.max(y))
        })
    }

    #[test]
    fn a_number_is_drawn_in_the_middle() {
        let p = picture(&Face::Text("12".into()), 90, WHITE, Color::OFF);
        assert_eq!((p.len(), p[0]), (8100, 0));
        let (l, t, r, b) = drawn(&p, 90);
        let (x, y) = ((l + r) / 2, (t + b) / 2);
        assert!((40..=50).contains(&x) && (38..=52).contains(&y), "{x}, {y}");
    }

    /// Its own third covered to its edges, the bar everywhere else.
    #[test]
    fn a_part_covers_its_third_of_the_bar() {
        let part = super::super::keys::Look {
            face: Face::Text("Zoom".into()),
            color: WHITE,
            background: BLUE,
        };
        let bar = bar::picture(200);
        let look = |parts| StripLook { level: 200, parts };
        assert_eq!(strip(&look([None, None, None])), bar);
        let p = strip(&look([None, Some(part), None]));
        let (first, last) = (90 * 60, 180 * 60);
        assert_eq!(p.len(), bar.len());
        assert!(p[..first] == bar[..first] && p[last..] == bar[last..]);
        assert_eq!(
            (p[first], p[last - 1]),
            (rgb565(packed(BLUE)), rgb565(packed(BLUE)))
        );
        assert!(p[first..last].contains(&bar::FILLED), "its words");
        assert_eq!(bar::FILLED, rgb565(packed(shown(WHITE))), "one white");
    }

    /// Nothing goes under the cover's edges on a key, nor out of a strip's part, whatever it says; the widest number of its range as well.
    #[test]
    fn everything_stays_on_the_key() {
        let value = |number, widest, width| {
            let face = Face::Value {
                name: "Elevator trim".into(),
                unit: "feet per minute".into(),
                number: Some(number),
                decimals: 1,
                widest,
            };
            (picture(&face, width, WHITE, BLUE), usize::from(width))
        };
        let text = |t: &str| (picture(&Face::Text(t.into()), 90, WHITE, BLUE), 90);
        for (p, width) in [
            text("Landing\nlights"),
            text("WWWWWWWWWWWWWWWWWWWWWWWW"),
            text("Ég\nÇj\nQy"),
            value(-1000, (-1000, 1000), 90),
            value(-123_456, (-123_456, 0), 90),
            value(1000, (0, 1000), 60),
        ] {
            assert_eq!(p[0], rgb565(packed(BLUE)));
            let (l, t, r, b) = drawn(&p, width);
            let edge = if width == 90 { 3 } else { 1 };
            assert!(
                l >= edge && r < width - edge && t >= edge && b < 90 - edge,
                "{l} {t} {r} {b}"
            );
        }
    }
}
