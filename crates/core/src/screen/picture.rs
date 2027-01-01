//! A picture of the user's own on a key (DESIGN.md "The Screen action", point 11), by its name: what a profile holds of it. Pure; the copies
//! themselves, in the app's `icons` folder, are read and drawn by `sidestick-draw`.

use std::fmt;
use std::str::FromStr;
use std::sync::Arc;

use sha2::{Digest, Sha256};

/// The longest its words are, in characters.
const WORDS_MOST: usize = 40;
/// How long its mark is, in hex digits.
const MARK: usize = 8;

/// "Master arm-1f3a9c2e": its file's words, then a mark made from what was in that file. The same file is the same picture on any PC, two
/// files of one name are two. It names our copy too, so nothing in it can point anywhere else.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct OwnPicture(Arc<str>);

impl OwnPicture {
    /// The one in `file` (its name, no folder), with these bytes.
    pub fn of(file: &str, bytes: &[u8]) -> Self {
        let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
        let plain: String = (stem.chars())
            .map(|c| if allowed(c) { c } else { ' ' })
            .collect();
        let words: Vec<&str> = plain.split_whitespace().collect();
        let words: String = words.join(" ").chars().take(WORDS_MOST).collect();
        let words = match words.trim_end() {
            "" => "picture",
            words => words,
        };
        let hash = Sha256::digest(bytes);
        let mark: String = (hash.iter().take(MARK / 2))
            .map(|b| format!("{b:02x}"))
            .collect();
        Self(format!("{words}-{mark}").into())
    }

    /// As in a profile; our copy's file is this and ".png".
    pub fn name(&self) -> &str {
        &self.0
    }

    /// What the user reads: its file's words.
    pub fn words(&self) -> &str {
        &self.0[..self.0.len() - MARK - 1]
    }

    /// What tells it from any other, whatever its file was called.
    pub fn mark(&self) -> &str {
        &self.0[self.0.len() - MARK..]
    }
}

fn allowed(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ' ' | '-' | '_')
}

impl FromStr for OwnPicture {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, String> {
        let hex = |c: char| c.is_ascii_digit() || ('a'..='f').contains(&c);
        let good = s.rsplit_once('-').is_some_and(|(words, mark)| {
            (1..=WORDS_MOST).contains(&words.chars().count())
                && words.trim() == words
                && words.chars().all(allowed)
                && mark.len() == MARK
                && mark.chars().all(hex)
        });
        match good {
            true => Ok(Self(s.into())),
            false => Err(format!(
                "{s:?} isn't a picture's name (\"Master arm-1f3a9c2e\")"
            )),
        }
    }
}

impl fmt::Display for OwnPicture {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// Whether a file's first bytes are a PNG's, the only kind our copies are.
pub fn is_png(data: &[u8]) -> bool {
    data.starts_with(b"\x89PNG\r\n\x1a\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_says_the_file_and_what_was_in_it() {
        let of = |file, bytes: &[u8]| OwnPicture::of(file, bytes);
        let arm = of("Master arm.png", b"arm");
        assert_eq!(arm.words(), "Master arm");
        assert_eq!(arm.name(), format!("Master arm-{}", arm.mark()));
        // Another file of that name, the same one under another.
        assert_ne!(of("Master arm.png", b"other"), arm);
        assert_eq!(of("arm (1).jpg", b"arm").mark(), arm.mark());
        for (file, words) in [
            ("Gear_up-2.final.PNG", "Gear_up-2 final"),
            (
                "train d'atterrissage sorti.jpg",
                "train d atterrissage sorti",
            ),
            ("été.png", "été"),
            ("着陸.png", "着陸"),
            ("..\\..\\x.png", "x"),
            ("CON.png", "CON"),
            ("???.png", "picture"),
            (".png", "picture"),
            ("", "picture"),
        ] {
            assert_eq!(of(file, b"").words(), words, "{file}");
        }
        let long = of(&format!("{} b.png", "a".repeat(39)), b"");
        assert_eq!(long.words(), "a".repeat(39), "no space left at its end");
    }

    /// What it makes it reads back, and nothing that could be a place on the disk.
    #[test]
    fn a_name_is_checked() {
        for file in ["Master arm.png", "été-.png", "-.png", &"é".repeat(60)] {
            let own = OwnPicture::of(file, file.as_bytes());
            assert_eq!(own.name().parse(), Ok(own.clone()), "{file}");
        }
        for wrong in [
            "",
            "arm",
            "-1f3a9c2e",
            "arm-1F3A9C2E",
            "arm-1f3a9c2",
            "../arm-1f3a9c2e",
            "a\\b-1f3a9c2e",
            "c:arm-1f3a9c2e",
            " arm-1f3a9c2e",
            "arm.png-1f3a9c2e",
            &format!("{}-1f3a9c2e", "a".repeat(41)),
        ] {
            assert!(wrong.parse::<OwnPicture>().is_err(), "{wrong}");
        }
    }
}
