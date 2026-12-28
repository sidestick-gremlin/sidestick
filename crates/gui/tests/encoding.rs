//! No source or words file read as Latin-1 and saved back as UTF-8 (the picker's "▾" once showed as three odd characters
//! after such a re-encoding of `theme.rs`). Such a file holds a lead character (U+00C2 to U+00F4) followed by one in
//! U+0080 to U+00BF (a no-break space aside: French puts one after "é" before a colon), the trace of a UTF-8 byte read
//! on its own.

use std::path::Path;

fn mangled(text: &str) -> Option<usize> {
    let chars: Vec<char> = text.chars().collect();
    chars.windows(2).position(|p| {
        ('\u{c2}'..='\u{f4}').contains(&p[0])
            && ('\u{80}'..='\u{bf}').contains(&p[1])
            && p[1] != '\u{a0}'
    })
}

fn check(dir: &Path, bad: &mut Vec<String>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            check(&path, bad);
        } else if path.extension().is_some_and(|e| e == "rs" || e == "toml") {
            let text = std::fs::read_to_string(&path).unwrap();
            if let Some(at) = mangled(&text) {
                let line = text.chars().take(at).filter(|&c| c == '\n').count() + 1;
                bad.push(format!("{}:{line}", path.display()));
            }
        }
    }
}

#[test]
fn no_file_is_encoded_twice() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut bad = Vec::new();
    check(&root.join("src"), &mut bad);
    check(&root.join("i18n"), &mut bad);
    check(&root.join("tests"), &mut bad);
    assert!(
        bad.is_empty(),
        "read as Latin-1 and saved as UTF-8: {bad:?}"
    );
}

#[test]
fn the_trace_is_found() {
    assert!(mangled("a \u{e2}\u{96}\u{be} b").is_some());
    assert!(mangled("a ▾ … ··· é à 📦 b").is_none());
    assert!(mangled("Ignoré\u{a0}: x").is_none());
}
