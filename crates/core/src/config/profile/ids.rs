//! Hidden IDs in files (DESIGN.md "Identity and names"): `"z3"` for a zone, `"m2"` for a mode, `"mg4"` for a merge, and
//! `"m0"` for the default mode, `"c5"` for a preset's shared condition, `"g6"` for an LED group, `"sa7"` for a stepped axis. One counter for all (`[profile] next_id`), so a number is never given twice
//! in a profile, whatever its kind (EDGE_CASES Z11 a).

use crate::profile::ItemId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Zone,
    Mode,
    Merge,
    Shared,
    Group,
    Stepped,
}

impl Kind {
    fn prefix(self) -> &'static str {
        match self {
            Self::Zone => "z",
            Self::Mode => "m",
            Self::Merge => "mg",
            Self::Shared => "c",
            Self::Group => "g",
            Self::Stepped => "sa",
        }
    }

    /// "a zone", "an LED group".
    fn a(self) -> &'static str {
        if self == Self::Group { "an" } else { "a" }
    }

    fn what(self) -> &'static str {
        match self {
            Self::Zone => "zone",
            Self::Mode => "mode",
            Self::Merge => "merge",
            Self::Shared => "shared condition",
            Self::Group => "LED group",
            Self::Stepped => "stepped axis",
        }
    }
}

/// `z3` (quoted by the writer where a value goes, bare as a key).
pub(super) fn id_text(kind: Kind, id: ItemId) -> String {
    format!("{}{}", kind.prefix(), id.0)
}

/// `"z3"` → 3, refusing another kind's ID (`"m3"` where a zone is meant). 0 is only ever the default mode's
/// (`"m0"`): a zone or a merge numbered 0 would slip past the "one number, one thing" check (Z11 a).
pub(super) fn parse_id(kind: Kind, text: &str) -> Result<ItemId, String> {
    let id = parse_number(kind, text)?;
    if id == ItemId::DEFAULT_MODE && kind != Kind::Mode {
        return Err(format!(
            "\"{text}\": 0 is the default mode's number, {} {} starts at 1",
            kind.a(),
            kind.what()
        ));
    }
    Ok(id)
}

fn parse_number(kind: Kind, text: &str) -> Result<ItemId, String> {
    text.strip_prefix(kind.prefix())
        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
        .and_then(|n| n.parse().ok())
        .map(ItemId)
        .ok_or_else(|| {
            format!(
                "\"{text}\" isn't {} {} ID (`{}` and a number, as the app writes them)",
                kind.a(),
                kind.what(),
                kind.prefix()
            )
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_id_reads_back_and_another_kind_is_refused() {
        assert_eq!(parse_id(Kind::Zone, "z3"), Ok(ItemId(3)));
        assert_eq!(parse_id(Kind::Merge, "mg12"), Ok(ItemId(12)));
        assert_eq!(parse_id(Kind::Mode, "m0"), Ok(ItemId(0)));
        assert!(parse_id(Kind::Mode, "mg3").is_err());
        assert!(parse_id(Kind::Zone, "m3").is_err());
        assert!(parse_id(Kind::Zone, "z").is_err());
        assert!(parse_id(Kind::Zone, "z-1").is_err());
        assert!(parse_id(Kind::Zone, "Hard").is_err());
        // 0 is the default mode's only.
        assert!(parse_id(Kind::Zone, "z0").is_err());
        assert!(parse_id(Kind::Merge, "mg0").is_err());
        assert_eq!(id_text(Kind::Merge, ItemId(4)), "mg4");
    }
}
