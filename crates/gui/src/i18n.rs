//! The GUI's words, from translation files (no user-facing text in the code). English first:
//! `i18n/en.toml`, built in; French second, `i18n/fr.toml` (DESIGN.md "Settings", Language), laid over the English
//! so a key missing in French shows its English, never the raw key.
//!
//! The language in use is one for the whole process ([`set_language`], [`current`]): the window redraws from it every
//! frame, so a change applies at once, no restart.
//!
//! A small format of our own, no dependency: a TOML table per screen part, each key a text with `{name}`
//! placeholders, or a table `{ one = "…", other = "…" }` for a text that depends on a number (`{n}`). Enough
//! for English and French; a language needing more plural forms brings Fluent (`fluent-bundle`) then.
//!
//! A missing key shows as the key itself (`home.title`): visible, never a crash.
//!
//! The app's name is one text, `app.name`: every other text names the app as `{app}`, filled at load. The same for
//! the tray icon's name, `app.tray_icon` (`{tray_icon}`).

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::{Arc, OnceLock};

const ENGLISH: &str = include_str!("../i18n/en.toml");
const FRENCH: &str = include_str!("../i18n/fr.toml");

/// A language the app speaks, each named in its own words (`language.name`, `language.short`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    English,
    French,
}

impl Language {
    /// In the pickers' order.
    pub const ALL: [Language; 2] = [Language::English, Language::French];

    /// Its code in `settings.toml` (`[gui] language`).
    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::French => "fr",
        }
    }

    /// A code as `settings.toml` holds it ("fr", "fr-FR", "EN"); `None`: not one of ours (then Windows' language).
    pub fn from_code(code: &str) -> Option<Self> {
        let main = code.trim().split(['-', '_']).next()?.to_ascii_lowercase();
        Self::ALL.into_iter().find(|l| l.code() == main)
    }

    /// Windows' UI language (a LANGID, `GetUserDefaultUILanguage`): French Windows → French, any other → English.
    /// Its primary language is the low 10 bits, 0x0C for every French (France, Canada, …).
    pub fn from_windows(langid: u16) -> Self {
        match langid & 0x3FF {
            0x0C => Language::French,
            _ => Language::English,
        }
    }

    /// Its words, built once per process.
    pub fn words(self) -> Arc<Words> {
        static ENGLISH_WORDS: OnceLock<Arc<Words>> = OnceLock::new();
        static FRENCH_WORDS: OnceLock<Arc<Words>> = OnceLock::new();
        match self {
            Language::English => ENGLISH_WORDS
                .get_or_init(|| Arc::new(Words::english()))
                .clone(),
            Language::French => FRENCH_WORDS
                .get_or_init(|| Arc::new(Words::french()))
                .clone(),
        }
    }
}

/// The language in use, for the whole process (the window, the tray, the lines the controller words).
static CURRENT: AtomicU8 = AtomicU8::new(0);

/// Picks the language in use: the window follows at its next frame, the tray at its next look.
pub fn set_language(language: Language) {
    let i = Language::ALL
        .iter()
        .position(|l| *l == language)
        .unwrap_or(0);
    CURRENT.store(i as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    Language::ALL
        .get(usize::from(CURRENT.load(Ordering::Relaxed)))
        .copied()
        .unwrap_or(Language::English)
}

/// The words of the language in use.
pub fn current() -> Arc<Words> {
    language().words()
}
/// The names every other text uses by placeholder, filled at load: the app's (`{app}`) and the tray icon's
/// (`{tray_icon}`), each changed in one place.
const NAMES: [(&str, &str); 2] = [("app", "app.name"), ("tray_icon", "app.tray_icon")];

#[derive(Debug, Clone)]
enum Text {
    Plain(String),
    Plural { one: String, other: String },
}

/// One language's texts, by dotted key (`status.switch_on`).
#[derive(Debug, Clone)]
pub struct Words {
    texts: BTreeMap<String, Text>,
    /// French plurals: "one" covers 0 too ("0 problème"; DESIGN.md "Settings", Language).
    zero_is_one: bool,
}

impl Words {
    pub fn english() -> Self {
        Self::parse(ENGLISH).expect("the built-in English texts parse (a test checks it)")
    }

    /// French over English: each file's `{app}` and `{tray_icon}` filled with its own names first, so an English text
    /// shown for a key missing in French keeps its English names.
    pub fn french() -> Self {
        let mut words = Self::english();
        let french =
            Self::parse(FRENCH).expect("the built-in French texts parse (a test checks it)");
        words.texts.extend(french.texts);
        words.zero_is_one = true;
        words
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        let table: toml::Table = toml::from_str(source).map_err(|e| e.to_string())?;
        let mut texts = BTreeMap::new();
        flatten("", &table, &mut texts)?;
        // The app's name in one place: `app.name`, written `{app}` in every text that names the app, filled here once.
        for (placeholder, key) in NAMES {
            let Some(Text::Plain(name)) = texts.get(key).cloned() else {
                continue;
            };
            let arg = [(placeholder, name.as_str())];
            for text in texts.values_mut() {
                match text {
                    Text::Plain(t) => *t = fill(t, &arg),
                    Text::Plural { one, other } => {
                        *one = fill(one, &arg);
                        *other = fill(other, &arg);
                    }
                }
            }
        }
        Ok(Self {
            texts,
            zero_is_one: false,
        })
    }

    /// The text for `key`, its placeholders filled from `args`.
    pub fn get(&self, key: &str, args: &[(&str, &str)]) -> String {
        match self.texts.get(key) {
            Some(Text::Plain(t)) => fill(t, args),
            Some(Text::Plural { other, .. }) => fill(other, args),
            None => key.to_string(),
        }
    }

    /// A list the user reads: "4", "4 and 5", "4, 5 and 6" (no comma before "and"), one helper for every list.
    pub fn list<S: AsRef<str>>(&self, items: &[S]) -> String {
        match items {
            [] => String::new(),
            [one] => one.as_ref().to_string(),
            [rest @ .., last] => {
                let rest: Vec<&str> = rest.iter().map(AsRef::as_ref).collect();
                let comma = self.get("list.comma", &[]);
                self.get(
                    "list.and",
                    &[("a", &rest.join(&comma)), ("b", last.as_ref())],
                )
            }
        }
    }

    /// A label and what it says, "X: Y" ("X : Y" in French, its no-break space): never a colon joined in code.
    pub fn labeled(&self, label: &str, said: &str) -> String {
        self.get("list.labeled", &[("a", label), ("b", said)])
    }

    /// A number as this language writes it in a sentence, with `decimals` places (numbers follow
    /// the language): "0.3" and "1,314" in English, "0,3" and "1 314" (a no-break space) in French. Every number put
    /// into a text goes through here, never `format!` by hand.
    pub fn number(&self, x: f64, decimals: usize) -> String {
        let text = format!("{:.*}", decimals, x.abs());
        let (whole, fraction) = text.split_once('.').unwrap_or((&text, ""));
        let thousands = self.get("number.thousands", &[]);
        let mut grouped = String::new();
        for (i, digit) in whole.chars().enumerate() {
            if i > 0 && (whole.len() - i) % 3 == 0 {
                grouped.push_str(&thousands);
            }
            grouped.push(digit);
        }
        if !fraction.is_empty() {
            grouped.push_str(&self.get("number.decimal", &[]));
            grouped.push_str(fraction);
        }
        // "-0.0" reads as "0.0".
        let negative = x < 0.0 && text.chars().any(|c| c.is_ascii_digit() && c != '0');
        match negative {
            true => format!("-{grouped}"),
            false => grouped,
        }
    }

    /// The text for `key` as it reads with the number `n` (`{n}` filled too).
    pub fn count(&self, key: &str, n: usize, args: &[(&str, &str)]) -> String {
        let number = self.number(n as f64, 0);
        let mut all: Vec<(&str, &str)> = vec![("n", &number)];
        all.extend_from_slice(args);
        match self.texts.get(key) {
            Some(Text::Plural { one, .. }) if n == 1 || (n == 0 && self.zero_is_one) => {
                fill(one, &all)
            }
            Some(Text::Plural { other, .. }) => fill(other, &all),
            Some(Text::Plain(t)) => fill(t, &all),
            None => key.to_string(),
        }
    }

    /// The text for `key` as it reads with a measure that can have decimals ("1 second", "1.5 seconds"), its number among
    /// `args`. French is singular below 2 ("1,5 seconde").
    pub fn measure(&self, key: &str, x: f64, args: &[(&str, &str)]) -> String {
        let singular = x == 1.0 || (self.zero_is_one && x.abs() < 2.0);
        self.count(key, if singular { 1 } else { 2 }, args)
    }

    /// Every key, for the tests.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.texts.keys().map(String::as_str)
    }
}

fn flatten(
    prefix: &str,
    table: &toml::Table,
    texts: &mut BTreeMap<String, Text>,
) -> Result<(), String> {
    for (name, value) in table {
        let key = if prefix.is_empty() {
            name.clone()
        } else {
            format!("{prefix}.{name}")
        };
        match value {
            toml::Value::String(s) => {
                texts.insert(key, Text::Plain(s.clone()));
            }
            toml::Value::Table(t) if t.contains_key("one") || t.contains_key("other") => {
                let get = |form: &str| match t.get(form) {
                    Some(toml::Value::String(s)) => Ok(s.clone()),
                    _ => Err(format!("{key}: `{form}` missing or not a text")),
                };
                texts.insert(
                    key.clone(),
                    Text::Plural {
                        one: get("one")?,
                        other: get("other")?,
                    },
                );
            }
            toml::Value::Table(t) => flatten(&key, t, texts)?,
            _ => return Err(format!("{key}: not a text")),
        }
    }
    Ok(())
}

fn fill(text: &str, args: &[(&str, &str)]) -> String {
    let mut out = text.to_string();
    for (name, value) in args {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn english_parses_and_fills() {
        let w = Words::english();
        assert!(w.keys().count() > 5);
        let w = Words::parse(
            r#"
            [status]
            profile = "Profile {name}"
            problems = { one = "{n} problem", other = "{n} problems" }
            "#,
        )
        .unwrap();
        assert_eq!(w.get("status.profile", &[("name", "SC")]), "Profile SC");
        assert_eq!(w.count("status.problems", 1, &[]), "1 problem");
        assert_eq!(w.count("status.problems", 3, &[]), "3 problems");
        assert_eq!(w.get("status.nope", &[]), "status.nope");
    }

    /// A file's texts as written, before `{app}` and `{tray_icon}` are filled.
    fn raw_texts(source: &str) -> BTreeMap<String, Text> {
        let table: toml::Table = toml::from_str(source).unwrap();
        let mut texts = BTreeMap::new();
        flatten("", &table, &mut texts).unwrap();
        texts
    }

    fn placeholders(text: &str) -> std::collections::BTreeSet<String> {
        let mut out = std::collections::BTreeSet::new();
        let mut rest = text;
        while let Some(open) = rest.find('{') {
            rest = &rest[open + 1..];
            if let Some(close) = rest.find('}') {
                out.insert(rest[..close].to_string());
                rest = &rest[close + 1..];
            }
        }
        out
    }

    /// French has exactly English's keys, each with the same `{placeholders}` and the same plural tables (a French
    /// "one" may add `{n}`, or leave it out): a placeholder missing shows as `{name}` on screen, an extra one is
    /// never filled.
    #[test]
    fn french_has_englishs_keys_and_placeholders() {
        let (en, fr) = (raw_texts(ENGLISH), raw_texts(FRENCH));
        let only_en: Vec<_> = en.keys().filter(|k| !fr.contains_key(*k)).collect();
        let only_fr: Vec<_> = fr.keys().filter(|k| !en.contains_key(*k)).collect();
        assert!(only_en.is_empty(), "not in fr.toml: {only_en:?}");
        assert!(only_fr.is_empty(), "not in en.toml: {only_fr:?}");
        let without_n = |t: &str| {
            let mut p = placeholders(t);
            p.remove("n");
            p
        };
        let mut wrong = Vec::new();
        for (key, e) in &en {
            match (e, &fr[key]) {
                (Text::Plain(e), Text::Plain(f)) if placeholders(e) != placeholders(f) => wrong
                    .push(format!(
                        "{key}: {:?} / {:?}",
                        placeholders(e),
                        placeholders(f)
                    )),
                (Text::Plural { one: e1, other: e2 }, Text::Plural { one: f1, other: f2 })
                    if without_n(e1) != without_n(f1) || placeholders(e2) != placeholders(f2) =>
                {
                    wrong.push(format!("{key}: the plural's placeholders differ"))
                }
                (Text::Plain(_), Text::Plural { .. }) | (Text::Plural { .. }, Text::Plain(_)) => {
                    wrong.push(format!("{key}: a plural in one file only"))
                }
                _ => {}
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    #[test]
    fn numbers_follow_the_language() {
        let (en, fr) = (Words::english(), Words::french());
        assert_eq!(en.number(0.3, 1), "0.3");
        assert_eq!(fr.number(0.3, 1), "0,3");
        assert_eq!(en.number(1314.0, 0), "1,314");
        assert_eq!(fr.number(1314.0, 0), "1\u{a0}314");
        assert_eq!(en.number(1_234_567.891, 2), "1,234,567.89");
        assert_eq!(en.number(999.0, 0), "999");
        assert_eq!(en.number(-12.5, 1), "-12.5");
        assert_eq!(en.number(-0.01, 1), "0.0");
        assert_eq!(fr.number(-1500.25, 1), "-1\u{a0}500,2");
    }

    #[test]
    fn a_measure_reads_singular_as_its_language_does() {
        let text = |w: &Words, x: f64| w.measure("stepped.swept", x, &[("seconds", "")]);
        let (en, fr) = (Words::english(), Words::french());
        assert!(text(&en, 1.0).contains("second "));
        assert!(text(&en, 1.5).contains("seconds "));
        assert!(text(&fr, 1.5).contains("seconde "));
        assert!(text(&fr, 2.0).contains("secondes "));
    }

    #[test]
    fn french_falls_back_to_english_and_counts_zero_as_one() {
        let fr = Words::french();
        assert_eq!(fr.get("language.name", &[]), "Français");
        assert_ne!(
            fr.get("quit.title", &[]),
            Words::english().get("quit.title", &[])
        );
        // A key only English has (a new text not translated yet): its English, with English's own names.
        let mut partial = Words::english();
        let french = Words::parse(
            "[app]\nname = \"SideStick\"\ntray_icon = \"icône\"\n[quit]\ntitle = \"Quitter ?\"",
        )
        .unwrap();
        partial.texts.extend(french.texts);
        assert_eq!(partial.get("quit.title", &[]), "Quitter ?");
        assert!(partial.get("tip.switch.tray", &[]).contains("tray icon"));
        let w = Words {
            zero_is_one: true,
            ..Words::parse("[a]\nb = { one = \"{n} problème\", other = \"{n} problèmes\" }")
                .unwrap()
        };
        assert_eq!(w.count("a.b", 0, &[]), "0 problème");
        assert_eq!(w.count("a.b", 1, &[]), "1 problème");
        assert_eq!(w.count("a.b", 2, &[]), "2 problèmes");
        let en =
            Words::parse("[a]\nb = { one = \"{n} problem\", other = \"{n} problems\" }").unwrap();
        assert_eq!(
            en.count("a.b", 0, &[]),
            "0 problems",
            "English: 0 is plural"
        );
    }

    #[test]
    fn a_language_from_settings_or_windows() {
        assert_eq!(Language::from_code("fr"), Some(Language::French));
        assert_eq!(Language::from_code(" FR-fr "), Some(Language::French));
        assert_eq!(Language::from_code("en-US"), Some(Language::English));
        assert_eq!(
            Language::from_code("de"),
            None,
            "not ours: Windows' language then"
        );
        assert_eq!(Language::from_code(""), None);
        assert_eq!(Language::from_windows(0x040C), Language::French, "France");
        assert_eq!(Language::from_windows(0x0C0C), Language::French, "Canada");
        assert_eq!(Language::from_windows(0x0409), Language::English);
        assert_eq!(
            Language::from_windows(0x0407),
            Language::English,
            "German: English"
        );
        for l in Language::ALL {
            assert_eq!(Language::from_code(l.code()), Some(l));
            assert_ne!(l.words().get("language.short", &[]), "language.short");
        }
    }

    #[test]
    fn a_broken_file_says_where() {
        let err = Words::parse("[a]\nb = 3").unwrap_err();
        assert!(err.contains("a.b"), "{err}");
        let err = Words::parse("[a]\nb = { one = \"x\" }").unwrap_err();
        assert!(err.contains("other"), "{err}");
    }

    /// Every `"section.key"` written in the GUI's code is in the English file: a key typed wrong or forgotten
    /// shows as itself on screen, which no other test would catch.
    /// Every source file of the GUI, not a list to keep up to date (a key would slip through it), and the app's files
    /// that word things for the GUI too (the device view's lines).
    fn word_sources() -> Vec<(std::path::PathBuf, String)> {
        let mut sources = Vec::new();
        let mut folders = vec![std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).expect("the GUI's sources") {
                let path = entry.expect("a source file").path();
                if path.is_dir() {
                    folders.push(path);
                } else if path.extension().is_some_and(|e| e == "rs") {
                    let mut text = std::fs::read_to_string(&path).expect("a source file");
                    // This file's own tests use made-up keys: only its code counts.
                    if path.file_name().is_some_and(|f| f == "i18n.rs")
                        && let Some(tests) = text.find("#[cfg(test)]")
                    {
                        text.truncate(tests);
                    }
                    sources.push((path, text));
                }
            }
        }
        assert!(sources.len() > 30, "found only {} files", sources.len());
        let app = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../app/src");
        for entry in std::fs::read_dir(&app).expect("the app's sources") {
            let path = entry.expect("a source file").path();
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            if text.contains("w.get(") || text.contains("w.count(") {
                sources.push((path, text));
            }
        }
        sources
    }

    #[test]
    fn every_key_in_the_code_is_in_english() {
        let w = Words::english();
        let sections: Vec<String> = w
            .keys()
            .filter_map(|k| k.split_once('.').map(|(s, _)| format!("{s}.")))
            .collect();
        let sources = word_sources();
        let mut missing = Vec::new();
        for (path, source) in &sources {
            for literal in string_literals(source) {
                let literal = literal.as_str();
                let looks_like_a_key = sections.iter().any(|s| literal.starts_with(s.as_str()))
                    && literal
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '_')
                    && !literal.ends_with('.')
                    && !literal.ends_with(".rs");
                if looks_like_a_key && !w.keys().any(|k| k == literal) {
                    let file = path.file_name().map(|f| f.to_string_lossy().to_string());
                    missing.push(format!("{literal} ({})", file.unwrap_or_default()));
                }
            }
            // A key looked up whose whole section is missing ("dialog.cancel", the raw key on a Cancel button): every
            // `.get("…")` shaped like a key, whatever its section.
            for (_, rest) in source
                .match_indices(".get(\"")
                .map(|(i, _)| source.split_at(i + 6))
            {
                let Some(literal) = rest.split('"').next() else {
                    continue;
                };
                let key_shaped = literal.contains('.')
                    && !literal.ends_with('.')
                    && literal.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_'
                    });
                if key_shaped && !w.keys().any(|k| k == literal) {
                    let file = path.file_name().map(|f| f.to_string_lossy().to_string());
                    missing.push(format!("{literal} ({})", file.unwrap_or_default()));
                }
            }
        }
        assert!(missing.is_empty(), "not in en.toml: {missing:?}");
    }

    /// Every text in en.toml is looked up somewhere: a dead text misleads a translator, and a
    /// stale one gets picked up by mistake. A key counts as used when the code writes it out, or builds it from a
    /// prefix (`"notice."`) or a pattern (`"tip.{}.summary"`, `"leds.color.{name}"`).
    #[test]
    fn every_english_text_is_used() {
        let w = Words::english();
        let literals: Vec<String> = word_sources()
            .iter()
            .flat_map(|(_, source)| string_literals(source))
            .filter(|l| l.contains('.') && !l.contains(' '))
            .collect();
        // A pattern needs a section of its own up front: `"{key}.title"` alone would match anything.
        let pattern =
            |l: &str| l.contains('{') && l.find('.').is_some_and(|dot| l.find('{') > Some(dot));
        let used = |key: &str| {
            literals
                .iter()
                .any(|l| l == key || (pattern(l) && matches_pattern(l, key)))
        };
        let unused: Vec<&str> = w.keys().filter(|k| !used(k)).collect();
        assert!(unused.is_empty(), "never looked up: {unused:?}");
    }

    /// `"tip.{}.summary"` matches `tip.switch.summary`: each `{…}` stands for one or more characters.
    fn matches_pattern(pattern: &str, key: &str) -> bool {
        let mut parts = Vec::new();
        let mut rest = pattern;
        while let Some(open) = rest.find('{') {
            parts.push(&rest[..open]);
            rest = rest[open..]
                .find('}')
                .map_or("", |close| &rest[open + close + 1..]);
        }
        parts.push(rest);
        let (first, last) = (parts[0], parts[parts.len() - 1]);
        if !key.starts_with(first) || !key.ends_with(last) || key.len() < first.len() + last.len() {
            return false;
        }
        let mut at = first.len();
        let end = key.len() - last.len();
        for part in &parts[1..parts.len() - 1] {
            match key[at..end].find(part) {
                Some(i) if i > 0 => at += i + part.len(),
                _ => return false,
            }
        }
        end > at
    }

    #[test]
    fn a_pattern_stands_for_a_built_key() {
        assert!(matches_pattern("tip.{}.summary", "tip.switch.summary"));
        assert!(matches_pattern("leds.color.{name}", "leds.color.red"));
        assert!(!matches_pattern("tip.{}.summary", "tip.summary"));
        assert!(!matches_pattern("tip.{}.summary", "tip.switch.body"));
    }

    /// No comma before "and" or "or": a comma or a conjunction, never both.
    #[test]
    fn no_comma_before_and_or_or() {
        let both: Vec<&str> = ENGLISH
            .lines()
            .filter(|l| !l.trim_start().starts_with('#'))
            .filter(|l| l.contains(", and ") || l.contains(", or "))
            .collect();
        assert!(
            both.is_empty(),
            "a comma or a conjunction, never both: {both:?}"
        );
    }

    /// The text of every plain string literal in a Rust source: comments skipped, `\"` and `'"'` read as they are (a
    /// quote in a comment or a char would throw the count off).
    fn string_literals(source: &str) -> Vec<String> {
        let mut out = Vec::new();
        let mut chars = source.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '/' if chars.peek() == Some(&'/') => {
                    for c in chars.by_ref() {
                        if c == '\n' {
                            break;
                        }
                    }
                }
                '\'' => {
                    // A char literal (`'"'`, `'\''`) is skipped; a lifetime (`'a`) needs nothing.
                    let mut ahead = chars.clone();
                    let (first, second, third) = (ahead.next(), ahead.next(), ahead.next());
                    if second == Some('\'') {
                        chars.next();
                        chars.next();
                    } else if first == Some('\\') && third == Some('\'') {
                        chars.next();
                        chars.next();
                        chars.next();
                    }
                }
                '"' => {
                    let mut text = String::new();
                    while let Some(c) = chars.next() {
                        match c {
                            '\\' => {
                                chars.next();
                            }
                            '"' => break,
                            c => text.push(c),
                        }
                    }
                    out.push(text);
                }
                _ => {}
            }
        }
        out
    }

    #[test]
    fn string_literals_skip_comments_chars_and_escapes() {
        let src = r#"let a = "x.y"; // "not" here
let q = '"'; let e = "say \"hi\""; let b = "z"; let l: &'static str = "w";"#;
        assert_eq!(string_literals(src), ["x.y", "say hi", "z", "w"]);
    }

    /// The app's name is written once, `app.name`: every other text says `{app}`. Only a CLI
    /// command (the exe's name) and the backups folder's name (on disk, made by the app) keep it written out.
    #[test]
    fn the_apps_name_is_in_one_place() {
        let w = Words::english();
        assert_eq!(w.get("app.name", &[]), "SideStick");
        assert_eq!(w.get("quit.title", &[]), "Quit SideStick?");
        let mut written_out = Vec::new();
        for line in ENGLISH.lines() {
            let rest = line
                .replace("`sidestick ", "")
                .replace("SideStick backups", "")
                .replace(r"%APPDATA%\\SideStick", "");
            if rest.contains("SideStick") && !line.starts_with("name = ") {
                written_out.push(line.to_string());
            }
        }
        assert!(written_out.is_empty(), "say {{app}}: {written_out:?}");
        let custom = Words::parse("[app]\nname = \"Gremlin\"\n[a]\nb = \"{app}: {state}\"\nc = { one = \"{app} 1\", other = \"{app} {n}\" }").unwrap();
        assert_eq!(custom.get("a.b", &[("state", "On")]), "Gremlin: On");
        assert_eq!(custom.count("a.c", 2, &[]), "Gremlin 2");
    }

    /// The tray icon's name is written once, `app.tray_icon`: every other text says
    /// `{tray_icon}`, so a new name changes one line.
    #[test]
    fn the_tray_icons_name_is_in_one_place() {
        let w = Words::english();
        assert_eq!(w.get("app.tray_icon", &[]), "tray icon");
        let written_out: Vec<&str> = ENGLISH
            .lines()
            .filter(|l| {
                l.contains("tray icon") && !l.starts_with('#') && !l.starts_with("tray_icon = ")
            })
            .collect();
        assert!(written_out.is_empty(), "say {{tray_icon}}: {written_out:?}");
        let custom = Words::parse(
            "[app]\nname = \"G\"\ntray_icon = \"dot\"\n[a]\nb = \"Click the {tray_icon} of {app}\"",
        )
        .unwrap();
        assert_eq!(custom.get("a.b", &[]), "Click the dot of G");
    }
}
