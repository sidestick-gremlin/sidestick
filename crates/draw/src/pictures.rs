//! A user's own pictures (DESIGN.md "The Screen action", point 11): a PNG or a JPG taken in as a small copy of ours, the folder the copies
//! are in and how one is drawn, its light in place of its black. Read once, then kept: a key that blinks asks for nothing of the disk.

use std::collections::BTreeMap;
use std::fmt;
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant, SystemTime};

use image::imageops::{self, FilterType};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Rgba, RgbaImage};
use sidestick_core::led::Color;
use sidestick_core::screen::OwnPicture;

/// The biggest file taken, and the most pixels one may have (a small file can hold a huge picture).
pub const FILE_MOST: u64 = 20 << 20;
const PIXELS_MOST: u64 = 8000 * 8000;
/// Our copy's longest side: more than a key has on any device, or in the window.
const SIDE: u32 = 256;
/// Where the copies taken off the list are: a profile put back by an undo still finds its own.
pub const DELETED: &str = "deleted";

/// How bright a pixel is, 0 to 1, when the light is wholly behind it, and when it hides it wholly. Between them they blend, so an edge
/// stays smooth; under the first, a JPG's black is never quite black.
const BLACK: f32 = 0.03;
const COVERS: f32 = 0.3;
/// A picture with more of it see-through than this has its own shape, and keeps its black. Less: a finished one with round corners.
const SHAPED: f32 = 0.25;

/// Why a file isn't taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Over [`FILE_MOST`], or too many pixels.
    TooBig,
    /// Not a PNG nor a JPG, or a damaged one.
    NotAPicture,
}

/// A file's picture, `file` its name: what it's called in a profile and our copy of it, a PNG, upright and with nothing else the file said
/// (where a photo was taken).
pub fn take(file: &str, bytes: &[u8]) -> Result<(OwnPicture, Vec<u8>), Refused> {
    if bytes.len() as u64 > FILE_MOST {
        return Err(Refused::TooBig);
    }
    let why = |e: ImageError| match e {
        ImageError::Limits(_) => Refused::TooBig,
        _ => Refused::NotAPicture,
    };
    let format = image::guess_format(bytes).map_err(why)?;
    if !matches!(format, ImageFormat::Png | ImageFormat::Jpeg) {
        return Err(Refused::NotAPicture);
    }
    let reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut decoder = reader.into_decoder().map_err(why)?;
    let (width, height) = decoder.dimensions();
    if u64::from(width) * u64::from(height) > PIXELS_MOST {
        return Err(Refused::TooBig);
    }
    let turned = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let whole = DynamicImage::from_decoder(decoder).map_err(why)?;
    let mut small = DynamicImage::from(smaller(whole.into_rgba8()));
    small.apply_orientation(turned);
    let mut png = Vec::new();
    (small.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)).map_err(why)?;
    Ok((OwnPicture::of(file, bytes), png))
}

/// At most [`SIDE`] on its longest side, its shape kept.
fn smaller(mut all: RgbaImage) -> RgbaImage {
    let (width, height) = all.dimensions();
    let longest = width.max(height);
    if longest <= SIDE {
        return all;
    }
    // What's see-through has no say in the colors beside it.
    for p in all.pixels_mut() {
        let a = u32::from(p[3]);
        for c in 0..3 {
            p[c] = ((u32::from(p[c]) * a + 127) / 255) as u8;
        }
    }
    let side = |n: u32| (n * SIDE).div_ceil(longest).clamp(1, SIDE);
    let mut small = imageops::resize(&all, side(width), side(height), FilterType::Triangle);
    for p in small.pixels_mut() {
        let a = u32::from(p[3]).max(1);
        for c in 0..3 {
            p[c] = (u32::from(p[c]) * 255 / a).min(255) as u8;
        }
    }
    small
}

/// A picture ready to draw.
pub(crate) struct Ready {
    /// Each pixel's color as seen on black, and how much of the light it hides.
    image: RgbaImage,
    /// The last sizes asked for: a key's, the window's few.
    sizes: Mutex<Vec<(u32, Arc<RgbaImage>)>>,
}

impl Ready {
    /// None: not a picture any more.
    fn read(png: &[u8]) -> Option<Self> {
        let image = image::load_from_memory_with_format(png, ImageFormat::Png).ok()?;
        Some(Self::of(smaller(image.into_rgba8())))
    }

    pub(crate) fn of(mut image: RgbaImage) -> Self {
        let all = image.pixels().len().max(1) as f32;
        let clear = image.pixels().filter(|p| p[3] < 128).count() as f32;
        let shaped = clear / all > SHAPED;
        for p in image.pixels_mut() {
            let a = f32::from(p[3]) / 255.0;
            let bright = f32::from(p[0].max(p[1]).max(p[2])) / 255.0;
            let hides = match shaped {
                true => 1.0,
                false => ((bright - BLACK) / (COVERS - BLACK)).clamp(0.0, 1.0),
            };
            let [r, g, b] = [p[0], p[1], p[2]].map(|c| (f32::from(c) * a).round() as u8);
            *p = Rgba([r, g, b, (255.0 * a * hides).round() as u8]);
        }
        Self {
            image,
            sizes: Mutex::default(),
        }
    }

    /// Whole in a square this big, in its middle.
    fn at(&self, side: u32) -> Arc<RgbaImage> {
        let mut sizes = self.sizes.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, known)) = sizes.iter().find(|(s, _)| *s == side) {
            return known.clone();
        }
        let (width, height) = self.image.dimensions();
        let longest = width.max(height).max(1);
        let [w, h] = [width, height].map(|n| ((n * side + longest / 2) / longest).clamp(1, side));
        let scaled = imageops::resize(&self.image, w, h, FilterType::CatmullRom);
        let mut square = RgbaImage::new(side, side);
        let [x, y] = [w, h].map(|n| i64::from((side - n) / 2));
        imageops::replace(&mut square, &scaled, x, y);
        let square = Arc::new(square);
        if sizes.len() >= 6 {
            sizes.remove(0);
        }
        sizes.push((side, square.clone()));
        square
    }

    /// Drawn on a picture's `pixels` already the color of its light, `width` across: its square `side` big, its corner at `x`, `y`
    /// (outside, it's cut). Every color as `shown` says.
    pub(crate) fn draw(
        &self,
        pixels: &mut [u8],
        width: u32,
        (x, y): (i32, i32),
        side: u32,
        light: Color,
        shown: fn(Color) -> Color,
    ) {
        let square = self.at(side);
        let height = pixels.len() as u32 / 4 / width.max(1);
        let back = [light.r, light.g, light.b].map(u32::from);
        // Most of them are the same as the one before.
        let mut last = (Rgba([0, 0, 0, 0]), shown(light));
        for (i, j, p) in square.enumerate_pixels() {
            let at = [(x, i, width), (y, j, height)]
                .map(|(from, n, most)| u32::try_from(from + n as i32).ok().filter(|n| *n < most));
            let [Some(i), Some(j)] = at else {
                continue;
            };
            if last.0 != *p {
                let under = 255 - u32::from(p[3]);
                let mix =
                    |c: usize| (u32::from(p[c]) + (back[c] * under + 127) / 255).min(255) as u8;
                last = (*p, shown(Color::rgb(mix(0), mix(1), mix(2))));
            }
            let Color { r, g, b } = last.1;
            let to = ((j * width + i) * 4) as usize;
            pixels[to..to + 4].copy_from_slice(&[r, g, b, 255]);
        }
    }
}

/// One of our copies, read. The same only as itself: a file changed or put back is drawn again.
#[derive(Clone)]
pub struct Own(pub(crate) Arc<Ready>);

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for Own {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Own({} x {})",
            self.0.image.width(),
            self.0.image.height()
        )
    }
}

/// A copy on the disk.
#[derive(Debug, Clone, PartialEq)]
struct Copy {
    picture: OwnPicture,
    file: PathBuf,
    written: Option<SystemTime>,
    /// On the list; else taken off it.
    listed: bool,
}

/// A file Windows refused (an antivirus on one just written) is tried again this long after, and said to be missing once refused for
/// [`REFUSED_FOR`].
const TRY_AGAIN: Duration = Duration::from_secs(1);
const REFUSED_FOR: Duration = Duration::from_secs(5);

/// What reading a copy gave.
enum Read {
    Good(Own),
    /// Not a picture any more (zeros after a blue screen): read again only once its file changes.
    Damaged,
    Refused {
        since: Instant,
        tried: Instant,
    },
}

impl Read {
    fn of(file: &Path, now: Instant) -> Self {
        match std::fs::read(file) {
            Ok(png) => Ready::read(&png).map_or(Self::Damaged, |r| Self::Good(Own(Arc::new(r)))),
            Err(_) => Self::Refused {
                since: now,
                tried: now,
            },
        }
    }
}

/// The folder of our copies, and those read.
#[derive(Default)]
struct Store {
    folder: PathBuf,
    /// When it and its `deleted` last changed.
    changed: [Option<SystemTime>; 2],
    /// By their marks: the same picture, whatever its file was called.
    copies: BTreeMap<String, Copy>,
    read: BTreeMap<String, Read>,
    /// How many times they changed, one refused at first and read since with them.
    changes: u64,
}

static STORE: LazyLock<Mutex<Store>> = LazyLock::new(Mutex::default);

fn store() -> MutexGuard<'static, Store> {
    STORE.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Store {
    fn look(&mut self, again: bool) {
        let folders = [self.folder.clone(), self.folder.join(DELETED)];
        let changed =
            (folders.each_ref()).map(|f| std::fs::metadata(f).ok().and_then(|m| m.modified().ok()));
        if changed == self.changed && !again {
            return;
        }
        self.changed = changed;
        let mut copies = BTreeMap::new();
        // The list's last: it wins over one taken off.
        for (folder, listed) in folders.iter().zip([true, false]).rev() {
            for (picture, file, written) in pngs(folder) {
                let copy = Copy {
                    picture,
                    file,
                    written,
                    listed,
                };
                copies.insert(copy.picture.mark().to_string(), copy);
            }
        }
        let was = std::mem::replace(&mut self.copies, copies);
        let same = |mark: &String| {
            let [a, b] = [&was, &self.copies].map(|c| c.get(mark).map(|c| c.written));
            a == b
        };
        self.read.retain(|mark, _| same(mark));
        self.changes += u64::from(was != self.copies);
    }

    /// The copy to read now: one not read yet, or refused a while ago.
    fn to_read(&self, mark: &str, now: Instant) -> Option<&Copy> {
        let due = match self.read.get(mark) {
            None => true,
            Some(Read::Refused { tried, .. }) => now.duration_since(*tried) >= TRY_AGAIN,
            Some(Read::Good(_) | Read::Damaged) => false,
        };
        self.copies.get(mark).filter(|_| due)
    }

    /// What reading `copy` gave, unless it changed or another thread read it meanwhile.
    fn keep(&mut self, copy: &Copy, mut read: Read) {
        let mark = copy.picture.mark();
        if self.copies.get(mark) != Some(copy) {
            return;
        }
        match (self.read.get(mark), &mut read) {
            (Some(Read::Good(_) | Read::Damaged), _) => return,
            (Some(Read::Refused { since: first, .. }), Read::Refused { since, .. }) => {
                *since = *first;
            }
            // Its keys show their words: they look again.
            (Some(Read::Refused { .. }), _) => self.changes += 1,
            (None, _) => {}
        }
        self.read.insert(mark.to_string(), read);
    }

    fn get(&mut self, picture: &OwnPicture, now: Instant) -> Option<Own> {
        let mark = picture.mark();
        if let Some(copy) = self.to_read(mark, now).cloned() {
            self.keep(&copy, Read::of(&copy.file, now));
        }
        match self.read.get(mark) {
            Some(Read::Good(own)) => Some(own.clone()),
            _ => None,
        }
    }

    fn have(&self, picture: &OwnPicture, now: Instant) -> bool {
        let mark = picture.mark();
        self.copies.contains_key(mark)
            && match self.read.get(mark) {
                None | Some(Read::Good(_)) => true,
                Some(Read::Damaged) => false,
                Some(Read::Refused { since, .. }) => now.duration_since(*since) < REFUSED_FOR,
            }
    }
}

fn pngs(folder: &Path) -> Vec<(OwnPicture, PathBuf, Option<SystemTime>)> {
    let Ok(all) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    (all.flatten())
        .filter_map(|e| {
            let name = e.file_name();
            let picture = name.to_str()?.strip_suffix(".png")?.parse().ok()?;
            let written = e.metadata().ok().and_then(|m| m.modified().ok());
            Some((picture, e.path(), written))
        })
        .collect()
}

/// Where the copies are, told once at the start.
pub fn open(folder: PathBuf) {
    let mut s = store();
    *s = Store {
        folder,
        ..Store::default()
    };
    s.look(true);
}

/// One was just added or taken off: the folder is read again.
pub fn changed() {
    store().look(true);
}

/// Those on the list, by their words. Looks at the folder's date: one put there or deleted by hand counts at once.
pub fn list() -> Vec<OwnPicture> {
    let mut s = store();
    s.look(false);
    let listed = s.copies.values().filter(|c| c.listed);
    let mut all: Vec<OwnPicture> = listed.map(|c| c.picture.clone()).collect();
    all.sort_by_cached_key(|p| (p.words().to_lowercase(), p.mark().to_string()));
    all
}

/// How many times the copies changed: a key that shows one is to look again.
pub fn changes() -> u64 {
    store().changes
}

/// Whether this PC has it, one taken off the list too, as far as it was read: else its keys show their words.
pub fn have(picture: &OwnPicture) -> bool {
    store().have(picture, Instant::now())
}

/// The same, read now if it wasn't: a damaged copy is known before a key shows it, and the keys find it ready. The others aren't kept
/// waiting for the disk.
pub fn check(picture: &OwnPicture) -> bool {
    let now = Instant::now();
    let copy = store().to_read(picture.mark(), now).cloned();
    if let Some(copy) = copy {
        let read = Read::of(&copy.file, now);
        store().keep(&copy, read);
    }
    have(picture)
}

/// The copy of `picture`, read the first time.
pub fn get(picture: &OwnPicture) -> Option<Own> {
    store().get(picture, Instant::now())
}

/// Whether the file at `copy` is there and can be drawn.
pub fn is_good(copy: &Path) -> bool {
    matches!(Read::of(copy, Instant::now()), Read::Good(_))
}

#[cfg(test)]
mod tests;
