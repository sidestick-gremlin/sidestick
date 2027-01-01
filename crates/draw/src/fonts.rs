//! The fonts of the screens' words: Windows' own, read from its fonts folder (nothing bundled). Segoe UI Semibold, and for a letter it
//! lacks the first of a short list that has it, looked for once per letter: resvg's own search goes through every font of Windows, 12 ms a
//! picture. Anywhere else there's none: no words drawn.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use resvg::usvg::{Font, FontData, FontKey, FontResolver};
use skrifa::instance::{LocationRef, Size};
use skrifa::{FontRef, MetadataProvider};

/// A font's file, its place in it, and the first letter it's looked at for: the big ones are never read for a symbol.
type File = (&'static str, u32, char);

/// The words' own, the first one there.
const MAIN: [File; 2] = [("seguisb.ttf", 0, '\0'), ("segoeui.ttf", 0, '\0')];
/// The symbols first, in the words' ink; the colored emoji only for what it lacks.
const OTHERS: [File; 9] = [
    ("seguisym.ttf", 0, '\0'),
    ("LeelaUIb.ttf", 0, '\u{0E00}'),
    ("Nirmala.ttc", 0, '\u{0900}'),
    ("ebrimabd.ttf", 0, '\u{07C0}'),
    ("YuGothB.ttc", 0, '\u{2E80}'),
    ("malgunbd.ttf", 0, '\u{1100}'),
    ("msyhbd.ttc", 0, '\u{2E80}'),
    ("msjhbd.ttc", 0, '\u{2E80}'),
    ("seguiemj.ttf", 0, '\u{2000}'),
];

/// The main font's place among the faces read.
const FIRST: usize = 0;

#[derive(Default)]
struct Read {
    /// The main one, then those that had a letter it lacks, as they were found.
    faces: Vec<(&'static str, FontData)>,
    /// Each letter met: who has it, and how wide it is for a size of 1.
    letters: BTreeMap<char, (Option<usize>, f32)>,
}

pub struct Fonts {
    folder: Option<PathBuf>,
    read: Mutex<Read>,
}

impl Fonts {
    pub fn of_windows() -> Self {
        let windows = std::env::var_os("WINDIR").map(PathBuf::from);
        Self::new(windows.map(|w| w.join("Fonts")))
    }

    fn new(folder: Option<PathBuf>) -> Self {
        let fonts = Self {
            folder,
            read: Mutex::default(),
        };
        let main = (MAIN.iter()).find_map(|f| Some((f.0, fonts.file(f)?)));
        fonts.lock().faces.extend(main);
        fonts
    }

    fn lock(&self) -> MutexGuard<'_, Read> {
        self.read.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, &(name, index, _): &File) -> Option<FontData> {
        let bytes = std::fs::read(self.folder.as_ref()?.join(name)).ok()?;
        let data = FontData::new(bytes, index);
        font(&data)?;
        Some(data)
    }

    /// The one that draws `c` (None: nobody has it, or there's no font at all) and how wide it is for a size of 1.
    fn of(&self, read: &mut Read, c: char) -> (Option<usize>, f32) {
        if let Some(known) = read.letters.get(&c) {
            return *known;
        }
        let found = self.find(read, c);
        // Nobody's: the main one's empty box.
        let face = read.faces.get(found.unwrap_or(FIRST));
        let wide = face.and_then(|(_, data)| {
            let font = font(data)?;
            let glyph = font.charmap().map(c).unwrap_or_default();
            let metrics = font.glyph_metrics(Size::new(1.0), LocationRef::default());
            metrics.advance_width(glyph)
        });
        let known = (found, wide.unwrap_or_default());
        read.letters.insert(c, known);
        known
    }

    fn find(&self, read: &mut Read, c: char) -> Option<usize> {
        if has(&read.faces.get(FIRST)?.1, c) {
            return Some(FIRST);
        }
        (OTHERS.iter().filter(|f| c >= f.2)).find_map(|f| {
            if let Some(i) = read.faces.iter().position(|(name, _)| *name == f.0) {
                return has(&read.faces[i].1, c).then_some(i);
            }
            // One that lacks it isn't kept: some take 20 MB.
            let data = self.file(f).filter(|d| has(d, c))?;
            read.faces.push((f.0, data));
            Some(read.faces.len() - 1)
        })
    }

    /// How wide a text is at a size.
    pub fn width(&self, text: &str, size: f32) -> f32 {
        let mut read = self.lock();
        let wide: f32 = text.chars().map(|c| self.of(&mut read, c).1).sum();
        wide * size
    }

    /// How far under a line's middle its letters stand, for a size of 1.
    pub fn baseline(&self) -> f32 {
        let read = self.lock();
        let metrics = (read.faces.get(FIRST))
            .and_then(|f| font(&f.1))
            .map(|f| f.metrics(Size::new(1.0), LocationRef::default()));
        metrics.map_or(0.0, |m| (m.ascent + m.descent) / 2.0)
    }
}

fn font(data: &FontData) -> Option<FontRef<'_>> {
    FontRef::from_index(data.as_bytes(), data.index).ok()
}

fn has(data: &FontData, c: char) -> bool {
    font(data).is_some_and(|f| f.charmap().map(c).is_some_and(|g| g.to_u32() != 0))
}

impl FontResolver for Fonts {
    fn select_font(&self, _: &Font) -> Option<FontKey> {
        (!self.lock().faces.is_empty()).then_some(FontKey(FIRST as u64))
    }

    fn select_fallback(&self, c: char, _: &Font, used: &[FontKey]) -> Option<FontKey> {
        let found = self.of(&mut self.lock(), c).0?;
        let key = FontKey(found as u64);
        (!used.contains(&key)).then_some(key)
    }

    fn load(&self, key: FontKey) -> Option<FontData> {
        let read = self.lock();
        let (_, data) = read.faces.get(usize::try_from(key.0).ok()?)?;
        Some(FontData {
            data: Arc::clone(&data.data),
            index: data.index,
        })
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    /// A letter Segoe UI lacks comes from another font, found once; the big ones aren't read for a symbol.
    #[test]
    fn a_letter_it_lacks_comes_from_another_font() {
        let fonts = Fonts::of_windows();
        let names = |f: &Fonts| f.lock().faces.iter().map(|f| f.0).collect::<Vec<_>>();
        assert_eq!(names(&fonts), ["seguisb.ttf"]);
        assert!(fonts.width("Été Ωж −12.5 °", 40.0) > 100.0);
        assert_eq!(names(&fonts), ["seguisb.ttf"], "its own");
        assert!(fonts.width("\u{2708}", 40.0) > 20.0);
        assert_eq!(names(&fonts), ["seguisb.ttf", "seguisym.ttf"]);
        // Nobody's: said once, nothing kept.
        fonts.width("\u{0378}", 40.0);
        assert_eq!(fonts.lock().letters[&'\u{0378}'].0, None);
        assert_eq!(names(&fonts).len(), 2);
    }

    /// Twice the size, twice the width: what the layout counts on.
    #[test]
    fn a_width_follows_the_size() {
        let fonts = Fonts::of_windows();
        let [small, big] = [20.0, 40.0].map(|s| fonts.width("Flaps 100", s));
        assert!(
            (big - 2.0 * small).abs() < 0.01 && small > 50.0,
            "{small} {big}"
        );
        assert!((0.3..0.5).contains(&fonts.baseline()));
    }

    #[test]
    fn no_font_no_words() {
        let fonts = Fonts::new(None);
        assert_eq!((fonts.width("Gear", 40.0), fonts.baseline()), (0.0, 0.0));
    }
}
