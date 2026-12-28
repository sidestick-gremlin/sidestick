//! "Used by N" lists on hover (DESIGN.md "Tutorials"): every "used by N" (a preset's, a zone's
//! conditions) shows, on hover, where: one line per use, as the location bar reads it ("RIGHT VPC Stick WarBRD ›
//! Button 5", plus "· mode Combat" when not the mode being edited, the profile first when it's another), no stack
//! detail, no jump on a click. The words here, pure (tested anywhere); the dotted label in [`crate::theme`].

use crate::i18n::Words;
use crate::model::{UseInput, UseLine};

/// More lines than this: the first 15, then the rest counted on one last line (a hover list stays readable). At
/// exactly 16, the 16th shows instead of "… and 1 more".
pub const MAX_LINES: usize = 16;

/// One use in words.
pub fn line(w: &Words, u: &UseLine) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(p) = &u.profile {
        parts.push(p.clone());
    }
    if !u.device.is_empty() {
        parts.push(u.device.clone());
    }
    match &u.input {
        UseInput::Control(c) => parts.push(crate::describe::input(w, *c)),
        UseInput::Zone { axis, name } => {
            if let Some(a) = axis {
                parts.push(crate::describe::input(w, *a));
            }
            parts.push(w.get("device.zone", &[("name", name)]));
        }
    }
    let mut text = parts.join(&w.get("device.crumb", &[]));
    if let Some(m) = &u.mode {
        text.push(' ');
        text.push_str(&w.get("used_list.mode", &[("mode", m)]));
    }
    text
}

/// The whole list: one line per place in the profile shown (two uses in one place, two actions of one stack, on one
/// line with their count), up to [`MAX_LINES`]; then the other profiles using it, by name only.
/// None when there's nothing to list.
pub fn list(w: &Words, uses: &[UseLine]) -> Option<String> {
    if uses.is_empty() {
        return None;
    }
    // One line per place, in the order found, with how many uses it has.
    let mut here: Vec<(String, usize)> = Vec::new();
    for u in uses.iter().filter(|u| u.profile.is_none()) {
        let text = line(w, u);
        match here.iter_mut().find(|(t, _)| *t == text) {
            Some((_, n)) => *n += 1,
            None => here.push((text, 1)),
        }
    }
    let shown = if here.len() > MAX_LINES {
        MAX_LINES - 1
    } else {
        here.len()
    };
    let mut lines: Vec<String> = (here.iter().take(shown))
        .map(|(text, n)| match n {
            1 => text.clone(),
            n => w.get(
                "used_list.times",
                &[("line", text), ("n", &w.number(*n as f64, 0))],
            ),
        })
        .collect();
    if here.len() > shown {
        let more = (here.len() - shown).to_string();
        lines.push(w.get("used_list.more", &[("n", &more)]));
    }
    let mut others: Vec<&str> = Vec::new();
    for p in uses.iter().filter_map(|u| u.profile.as_deref()) {
        if !others.contains(&p) {
            others.push(p);
        }
    }
    if !others.is_empty() {
        // "Also in the profiles:", then one per line.
        lines.push(w.count("used_list.other_profiles", others.len(), &[]));
        lines.extend(others.iter().map(|p| p.to_string()));
    }
    Some(lines.join("\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::Control;

    fn at(profile: Option<&str>, mode: Option<&str>) -> UseLine {
        UseLine {
            profile: profile.map(str::to_string),
            device: "WarBRD".into(),
            input: UseInput::Control(Control::Button(5)),
            mode: mode.map(str::to_string),
        }
    }

    #[test]
    fn a_use_reads_as_the_location_bar() {
        let w = Words::english();
        let here = line(&w, &at(None, None));
        assert!(here.starts_with("WarBRD › "), "{here}");
        assert!(!here.contains("mode"), "{here}");
        let there = line(&w, &at(Some("DCS"), Some("Combat")));
        assert!(there.starts_with("DCS › WarBRD › "), "{there}");
        assert!(there.ends_with("· mode Combat"), "{there}");
    }

    #[test]
    fn a_zone_names_its_axis_then_itself() {
        let w = Words::english();
        let u = UseLine {
            profile: None,
            device: "Throttle".into(),
            input: UseInput::Zone {
                axis: Some(Control::Axis(sidestick_core::input::Axis::Z)),
                name: "Afterburner".into(),
            },
            mode: None,
        };
        let text = line(&w, &u);
        assert!(text.starts_with("Throttle › "), "{text}");
        assert!(text.ends_with("Afterburner"), "{text}");
        assert_eq!(text.matches(" › ").count(), 2, "{text}");
    }

    #[test]
    fn other_profiles_are_named_once_without_their_places() {
        let w = Words::english();
        let uses = [
            at(Some("DCS"), None),
            at(None, Some("Combat")),
            at(Some("DCS"), Some("Combat")),
            at(Some("Elite"), None),
        ];
        let text = list(&w, &uses).expect("a list");
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 4, "{text}");
        assert!(lines[0].starts_with("WarBRD › "), "{text}");
        assert!(lines[1].ends_with(':'), "{text}");
        assert_eq!(&lines[2..], ["DCS", "Elite"], "{text}");
    }

    #[test]
    fn a_long_list_counts_the_rest() {
        let w = Words::english();
        assert_eq!(list(&w, &[]), None);
        let places = |n: u16| -> Vec<UseLine> {
            (1..=n)
                .map(|b| UseLine {
                    input: UseInput::Control(Control::Button(b)),
                    ..at(None, None)
                })
                .collect()
        };
        let text = list(&w, &places(19)).expect("a list");
        assert_eq!(text.lines().count(), 16, "15 and the rest: {text}");
        assert!(text.lines().last().unwrap().contains('4'), "{text}");
        // Exactly 16: the 16th shows, not "… and 1 more".
        let text = list(&w, &places(16)).expect("a list");
        assert_eq!(text.lines().count(), 16, "{text}");
        assert!(!text.contains('…'), "{text}");
    }

    #[test]
    fn two_uses_in_one_place_are_one_line_with_their_count() {
        let w = Words::english();
        let text = list(&w, &[at(None, None), at(None, None)]).expect("a list");
        assert_eq!(text.lines().count(), 1, "{text}");
        assert!(text.ends_with("(×2)"), "{text}");
    }
}
