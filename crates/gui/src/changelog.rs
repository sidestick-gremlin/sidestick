//! The change log in the "What's new" tab (DESIGN.md "The doctor" point 9, step 4, the onboarding: `CHANGELOG.md`
//! built into the exe). Pure: the file read into blocks, the little Markdown it uses
//! (headings, paragraphs, bullets two deep, **bold**, `code`); `opening_ui.rs` draws them.

/// `CHANGELOG.md` at the repo's root, as built.
pub const TEXT: &str = include_str!("../../../CHANGELOG.md");

/// A piece of the text: plain, bold or code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Span {
    Plain(String),
    Bold(String),
    Code(String),
}

/// A block of the change log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Block {
    /// `##` (2) or `###` (3); the file's `#` title is left out (the tab says it).
    Heading(u8, Vec<Span>),
    Paragraph(Vec<Span>),
    /// A bullet and its depth (0, or 1 under another).
    Bullet(u8, Vec<Span>),
}

/// The file in blocks; a line continuing a paragraph or a bullet (indented, no marker) joins it.
pub fn blocks(text: &str) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut open = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            open = false;
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("### ") {
            out.push(Block::Heading(3, spans(rest)));
            open = false;
        } else if let Some(rest) = trimmed.strip_prefix("## ") {
            out.push(Block::Heading(2, spans(rest)));
            open = false;
        } else if trimmed.starts_with("# ") {
            open = false;
        } else if let Some(rest) = trimmed.strip_prefix("- ") {
            let depth = u8::from(line.len() - line.trim_start().len() >= 2);
            out.push(Block::Bullet(depth, Vec::new()));
            join(&mut out, rest);
            open = true;
        } else if open {
            join(&mut out, trimmed);
        } else {
            out.push(Block::Paragraph(Vec::new()));
            join(&mut out, trimmed);
            open = true;
        }
    }
    out
}

/// Adds a line to the last block, a space between (bold or code may span the two lines: read again whole).
fn join(out: &mut [Block], line: &str) {
    let Some(Block::Paragraph(s) | Block::Bullet(_, s)) = out.last_mut() else {
        return;
    };
    let mut text = flat(s);
    if !text.is_empty() {
        text.push(' ');
    }
    text.push_str(line);
    *s = spans(&text);
}

/// The text back with its marks, to read it again whole.
fn flat(spans: &[Span]) -> String {
    (spans.iter())
        .map(|s| match s {
            Span::Plain(t) => t.clone(),
            Span::Bold(t) => format!("**{t}**"),
            Span::Code(t) => format!("`{t}`"),
        })
        .collect()
}

/// `**bold**` and `` `code` ``; an unclosed mark stays as it is.
pub fn spans(text: &str) -> Vec<Span> {
    let mut out = Vec::new();
    let mut plain = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        // The mark, what follows it and where it closes there.
        let mark = ["**", "`"].into_iter().find_map(|m| {
            let after = rest.strip_prefix(m)?;
            Some((m, after, after.find(m)?))
        });
        match mark {
            Some((m, after, end)) => {
                if !plain.is_empty() {
                    out.push(Span::Plain(std::mem::take(&mut plain)));
                }
                let inner = after[..end].to_string();
                out.push(match m {
                    "**" => Span::Bold(inner),
                    _ => Span::Code(inner),
                });
                rest = &after[end + m.len()..];
            }
            _ => {
                let c = rest.chars().next().unwrap_or_default();
                plain.push(c);
                rest = &rest[c.len_utf8()..];
            }
        }
    }
    if !plain.is_empty() {
        out.push(Span::Plain(plain));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(s: &str) -> Span {
        Span::Plain(s.into())
    }

    #[test]
    fn the_change_log_reads_into_headings_paragraphs_and_bullets() {
        let text = "# What's new\n\nIntro on\ntwo lines.\n\n## Tester build 1\n\n### Known bugs\n\n\
                    - **A setting** only in\n  the file.\n  - A click's `length`.\n- Another.\n";
        assert_eq!(
            blocks(text),
            [
                Block::Paragraph(vec![p("Intro on two lines.")]),
                Block::Heading(2, vec![p("Tester build 1")]),
                Block::Heading(3, vec![p("Known bugs")]),
                Block::Bullet(
                    0,
                    vec![Span::Bold("A setting".into()), p(" only in the file.")]
                ),
                Block::Bullet(
                    1,
                    vec![p("A click's "), Span::Code("length".into()), p(".")]
                ),
                Block::Bullet(0, vec![p("Another.")]),
            ]
        );
    }

    #[test]
    fn bold_across_two_lines_and_an_unclosed_mark() {
        assert_eq!(
            blocks("- **A Virpil mini-stick\n  jumping** now.\n"),
            [Block::Bullet(
                0,
                vec![Span::Bold("A Virpil mini-stick jumping".into()), p(" now.")]
            )]
        );
        assert_eq!(spans("a ** b"), [p("a ** b")]);
    }

    #[test]
    fn the_real_change_log_reads() {
        let b = blocks(TEXT);
        assert!(b.iter().any(|b| matches!(b, Block::Heading(2, _))));
        assert!(b.iter().any(|b| matches!(b, Block::Bullet(1, _))));
    }
}
