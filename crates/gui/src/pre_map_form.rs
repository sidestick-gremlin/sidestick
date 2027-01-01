//! The pre-map dialog's words (DESIGN.md "Pre-map", sketch `docs/gui/pre-map.html`), apart from egui so they're
//! tested anywhere: each line's note, a device's size, a vJoy device's room, the footer.

use crate::i18n::Words;
use crate::model::{
    PreMapLine, PreMapView, VJoyBusy, VJoyControl, VJoyOutcome, VJoyRefused, VJoyRoom,
};

/// How a line's note shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Plain,
    /// It moves a mapped device: the game's bindings must be redone (R6). Not a swap: that's plain.
    Orange,
    /// It doesn't fit: Do it stays grayed.
    Red,
    /// Done as asked (a vJoy change).
    Green,
}

/// The note beside a line, if any.
pub fn note(w: &Words, line: &PreMapLine) -> Option<(String, Tone)> {
    match (line.to, line.from) {
        (Some(to), _) if line.short => Some((
            w.get("pre_map.doesnt_fit", &[("n", &to.to_string())]),
            Tone::Red,
        )),
        // Trading places whole: the game sees each one where the other was, nothing to rebind.
        (Some(to), Some(from)) if to != from && line.swap.is_some() => {
            let swap = line.swap.as_ref()?;
            let with = w.list(&swap.with);
            Some(if swap.pair {
                (w.get("pre_map.swaps", &[("other", &with)]), Tone::Plain)
            } else {
                let to = to.to_string();
                (
                    w.get("pre_map.takes_place", &[("other", &with), ("to", &to)]),
                    Tone::Plain,
                )
            })
        }
        (Some(to), Some(from)) if to != from => Some((
            w.get(
                "pre_map.moves",
                &[("from", &from.to_string()), ("to", &to.to_string())],
            ),
            Tone::Orange,
        )),
        // Only when ticked: a new device with no vJoy available isn't "ignored".
        (None, None) if line.ignored => Some((w.get("pre_map.stays", &[]), Tone::Plain)),
        _ => None,
    }
}

/// The line of a device not plugged in, moving with its whole vJoy device: rebind it, unless that's a swap.
pub fn offline_note(w: &Words, from: u8, to: u8, swap: bool) -> (String, Tone) {
    let (from, to) = (from.to_string(), to.to_string());
    let vjoys = [("from", from.as_str()), ("to", to.as_str())];
    if swap {
        (w.get("pre_map.offline_swaps", &vjoys), Tone::Plain)
    } else {
        (w.get("pre_map.offline_moves", &vjoys), Tone::Orange)
    }
}

/// "6 axes · 35 buttons · 1 hat".
pub fn size(w: &Words, line: &PreMapLine) -> String {
    [
        w.count("home.axes", line.axes, &[]),
        w.count("home.buttons", usize::from(line.buttons), &[]),
        w.count("home.hats", usize::from(line.hats), &[]),
    ]
    .join(" · ")
}

/// How a piece of a vJoy device's room shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ink {
    Word,
    /// Sky blue, so the eye goes to the vJoy device's count, not the devices' own.
    Count,
    /// Red: more than it has, or the vJoy device isn't there.
    Over,
}

/// "axes 9/8 · buttons 40/128 · hats 1/4" in pieces: the numbers stand out from their words, the 9 alone in red.
pub fn room(w: &Words, r: &VJoyRoom) -> Vec<(String, Ink)> {
    use crate::changelog::Span;
    if r.missing {
        return vec![(w.get("pre_map.missing", &[]), Ink::Over)];
    }
    let part = |(used, of): (usize, usize)| match used > of {
        true => format!("`{used}`**/{of}**"),
        false => format!("**{used}/{of}**"),
    };
    let text = w.get(
        "pre_map.room",
        &[
            ("axes", &part(r.axes)),
            ("buttons", &part(r.buttons)),
            ("hats", &part(r.hats)),
        ],
    );
    (crate::changelog::spans(&text).into_iter())
        .map(|span| match span {
            Span::Plain(t) => (t, Ink::Word),
            Span::Bold(t) => (t, Ink::Count),
            Span::Code(t) => (t, Ink::Over),
        })
        .collect()
}

/// The footer's line: what Do it does, or nothing to do; empty while something doesn't fit (the red says it).
pub fn footer(w: &Words, view: &PreMapView) -> String {
    if !view.fits() {
        return String::new();
    }
    let (todo, left) = (view.todo(), view.left());
    if todo + left == 0 {
        return w.get("pre_map.nothing_to_do", &[]);
    }
    let mut parts = Vec::new();
    if todo > 0 {
        parts.push(w.count("pre_map.to_map", todo, &[]));
    }
    if left > 0 {
        parts.push(w.count("pre_map.left_unmapped", left, &[]));
    }
    format!("{}. {}", parts.join(", "), w.get("pre_map.undo", &[]))
}

/// "vJoy 4", "vJoy 4 and vJoy 5", "vJoy 4, vJoy 5 and vJoy 6": [`Words::list`].
fn list(w: &Words, items: &[String]) -> String {
    w.list(items)
}

fn vjoy_list(w: &Words, ids: &[u8]) -> String {
    let names: Vec<String> = (ids.iter())
        .map(|n| w.get("pre_map.vjoy", &[("n", &n.to_string())]))
        .collect();
    list(w, &names)
}

/// "vJoy 4 with 128 buttons and vJoy 5 with 127 buttons".
fn with_buttons(w: &Words, items: &[(u8, u16)]) -> String {
    let each: Vec<String> = (items.iter())
        .map(|(n, buttons)| {
            w.get(
                "pre_map.new_vjoy",
                &[("n", &n.to_string()), ("buttons", &buttons.to_string())],
            )
        })
        .collect();
    list(w, &each)
}

/// What's missing (DESIGN.md "vJoy control", 2): "Needs vJoy 1 with 128 buttons made bigger, never smaller." and
/// "Needs one more vJoy device: vJoy 4 with 127 buttons.", each when there's one.
pub fn needs(w: &Words, c: &VJoyControl) -> Vec<String> {
    let mut lines = Vec::new();
    if !c.grow.is_empty() {
        lines.push(w.get("pre_map.needs_grow", &[("list", &with_buttons(w, &c.grow))]));
    }
    if !c.add.is_empty() {
        lines.push(w.count(
            "pre_map.needs",
            c.add.len(),
            &[("list", &with_buttons(w, &c.add))],
        ));
    }
    lines
}

/// A line per device too big for any vJoy device.
pub fn too_big(w: &Words, c: &VJoyControl) -> Vec<String> {
    (c.too_big.iter())
        .map(|name| w.get("pre_map.too_big", &[("name", name)]))
        .collect()
}

/// Why "Let SideStick do it" is grayed.
pub fn refused(w: &Words, c: &VJoyControl) -> Option<String> {
    Some(match c.refused.as_ref()? {
        VJoyRefused::Game(game) => w.get("pre_map.refused_game", &[("game", game)]),
    })
}

/// The warning before every change (point 3), every time: its title, its points, its go button. Growing a vJoy
/// device set up here adds what games bound to it may lose (R6).
pub fn warning(w: &Words, c: &VJoyControl) -> (String, Vec<String>, String) {
    let mut ids: Vec<u8> = c.grow.iter().chain(&c.add).map(|(n, _)| *n).collect();
    ids.sort_unstable();
    let names = vjoy_list(w, &ids);
    let mut points: Vec<String> = ["pre_map.warn_admin", "pre_map.warn_restart"]
        .iter()
        .map(|k| w.get(k, &[]))
        .collect();
    if !c.grow.is_empty() {
        let grown: Vec<String> = c.grow.iter().map(|(n, _)| n.to_string()).collect();
        points.push(w.count(
            "pre_map.warn_rebind",
            grown.len(),
            &[("list", &list(w, &grown))],
        ));
    }
    if !c.keep.is_empty() {
        let kept: Vec<String> = c.keep.iter().map(u8::to_string).collect();
        points.push(w.count(
            "pre_map.warn_keep",
            kept.len(),
            &[("list", &list(w, &kept))],
        ));
    }
    points.extend(
        ["pre_map.warn_games", "pre_map.warn_backup"]
            .iter()
            .map(|k| w.get(k, &[])),
    );
    (
        w.get("pre_map.warn_title", &[("list", &names)]),
        points,
        w.get("pre_map.warn_go", &[("list", &names)]),
    )
}

pub fn busy(w: &Words, b: VJoyBusy) -> String {
    match b {
        VJoyBusy::Adding => w.get("pre_map.busy_adding", &[]),
        VJoyBusy::StillRunning => w.get("pre_map.busy_still_running", &[]),
        VJoyBusy::Settings => w.get("pre_map.busy_settings", &[]),
    }
}

/// How the last vJoy change went: its lines (the backup's own line apart) and its tone.
pub fn outcome(w: &Words, o: &VJoyOutcome) -> (Vec<String>, Tone) {
    let saved = |file: &str| w.get("pre_map.backup", &[("file", file)]);
    match o {
        VJoyOutcome::Added { ids, backup } => (
            vec![
                w.get("pre_map.added", &[("list", &vjoy_list(w, ids))]),
                saved(backup),
            ],
            Tone::Green,
        ),
        VJoyOutcome::Declined => (vec![w.get("pre_map.declined", &[])], Tone::Plain),
        VJoyOutcome::Failed { why, backup } => {
            let mut lines = vec![w.get("pre_map.failed", &[("why", why)])];
            lines.extend(backup.as_deref().map(saved));
            (lines, Tone::Red)
        }
        VJoyOutcome::SettingsClosed => (vec![w.get("pre_map.settings_closed", &[])], Tone::Plain),
    }
}

/// The home's Pre-map button: usable whenever Off and the profile has a device; else grayed, with
/// why as its hint (On first: switching off is the first step).
pub fn button(off: bool, no_profile: bool, no_devices: bool) -> (bool, &'static str) {
    match (off, no_profile, no_devices) {
        (false, _, _) => (false, "home.edit_while_off"),
        (true, true, _) => (false, "pre_map.no_profile"),
        (true, false, true) => (false, "pre_map.no_device"),
        (true, false, false) => (true, "pre_map.button_hint"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::DeviceId;

    /// A profile with no device grays the button, its hint says why.
    #[test]
    fn the_button_is_grayed_while_on_or_for_a_profile_with_no_device() {
        let w = Words::english();
        assert_eq!(button(true, false, false), (true, "pre_map.button_hint"));
        assert_eq!(button(false, false, false), (false, "home.edit_while_off"));
        assert_eq!(button(false, true, true), (false, "home.edit_while_off"));
        let (enabled, hint) = button(true, false, true);
        assert!(!enabled);
        assert_eq!(
            w.get(hint, &[]),
            "This profile has no device: add the ones you need, then use Pre-map."
        );
        let (enabled, hint) = button(true, true, true);
        assert!(!enabled);
        assert_eq!(w.get(hint, &[]), "No profile yet: click + New to make one.");
    }

    fn line(from: Option<u8>, to: Option<u8>, new: bool, short: bool) -> PreMapLine {
        PreMapLine {
            device: DeviceId(uuid::Uuid::from_u128(1)),
            label: "Rudder".into(),
            axes: 3,
            buttons: 1,
            hats: 0,
            from,
            to,
            new,
            short,
            ignored: to.is_none() && from.is_none(),
            offline: false,
            swap: None,
        }
    }

    #[test]
    fn each_line_says_what_do_it_does_to_it() {
        let w = Words::english();
        let note = |l: PreMapLine| note(&w, &l);
        assert_eq!(
            note(line(None, Some(2), true, true)),
            Some(("Doesn't fit on vJoy 2: pick another one.".into(), Tone::Red))
        );
        assert_eq!(
            note(line(Some(1), Some(3), false, false)).map(|n| n.1),
            Some(Tone::Orange)
        );
        assert_eq!(
            note(line(None, None, true, false)).map(|n| n.0),
            Some("Stays in the profile, nothing mapped.".into())
        );
        let mut unplaced = line(None, None, true, false);
        unplaced.ignored = false;
        assert_eq!(note(unplaced), None);
        assert_eq!(note(line(Some(1), Some(1), false, false)), None);
        assert_eq!(note(line(None, Some(1), true, false)), None);
        assert_eq!(
            size(&w, &line(None, None, true, false)),
            "3 axes · 1 button · 0 hats"
        );
    }

    #[test]
    fn a_swap_says_no_rebinding_and_a_move_still_does() {
        let w = Words::english();
        let swapped = |with: &[&str], pair: bool| PreMapLine {
            swap: Some(crate::model::PreMapSwap {
                with: with.iter().map(|s| s.to_string()).collect(),
                pair,
            }),
            ..line(Some(1), Some(2), false, false)
        };
        assert_eq!(
            note(&w, &swapped(&["Throttle"], true)),
            Some(("Swaps with Throttle.".into(), Tone::Plain))
        );
        assert_eq!(
            note(&w, &swapped(&["Throttle", "Pedals"], false)),
            Some((
                "Takes the place of Throttle and Pedals on vJoy 2.".into(),
                Tone::Plain
            ))
        );
        // Red first: what doesn't fit says so, swap or not.
        let short = PreMapLine {
            short: true,
            ..swapped(&["Throttle"], true)
        };
        assert_eq!(note(&w, &short).map(|n| n.1), Some(Tone::Red));
        // Not plugged in: rebind on a move, not in a swap.
        assert_eq!(offline_note(&w, 1, 2, false).1, Tone::Orange);
        assert_eq!(
            offline_note(&w, 1, 2, true),
            (
                "Not plugged in, goes too: from vJoy 1 to vJoy 2 with the others there.".into(),
                Tone::Plain
            )
        );
    }

    #[test]
    fn the_footer_counts_what_changes_and_do_it_waits_for_a_fit() {
        let w = Words::english();
        let mut view = PreMapView {
            lines: vec![
                line(None, Some(1), true, false),
                line(Some(1), Some(2), false, false),
                line(None, None, true, false),
            ],
            ..PreMapView::default()
        };
        assert_eq!(
            footer(&w, &view),
            "2 devices to map or move, 1 ignored. Once done, Ctrl+Z on the home screen undoes it all."
        );
        assert!(view.can_do());
        // Only "Ignore": still something to keep.
        view.lines.drain(..2);
        assert!(view.can_do());
        view.lines[0].new = false;
        assert_eq!(footer(&w, &view), "Nothing to do.");
        assert!(!view.can_do());
        view.lines.push(line(None, Some(1), true, true));
        assert_eq!(footer(&w, &view), "");
        assert!(!view.can_do());
        let r = VJoyRoom {
            id: 1,
            who: Vec::new(),
            axes: (9, 8),
            buttons: (40, 128),
            hats: (1, 4),
            left_alone: false,
            missing: false,
        };
        let inks = |r: &VJoyRoom, ink: Ink| -> Vec<String> {
            let pieces = room(&w, r).into_iter();
            pieces.filter(|p| p.1 == ink).map(|p| p.0).collect()
        };
        let line: String = room(&w, &r).into_iter().map(|p| p.0).collect();
        assert_eq!(line, "axes 9/8 · buttons 40/128 · hats 1/4");
        // Only the number that's over is red.
        assert_eq!(inks(&r, Ink::Over), ["9"]);
        assert_eq!(inks(&r, Ink::Count), ["/8", "40/128", "1/4"]);
        // Full isn't over.
        let full = VJoyRoom {
            axes: (8, 8),
            ..r.clone()
        };
        assert!(inks(&full, Ink::Over).is_empty());
        assert_eq!(inks(&full, Ink::Count), ["8/8", "40/128", "1/4"]);
        // A vJoy device gone under what's mapped on it: its card red, no pick, Do it gray.
        let gone = VJoyRoom {
            id: 2,
            missing: true,
            ..r
        };
        assert_eq!(
            room(&w, &gone),
            [("not set up on this PC".to_string(), Ink::Over)]
        );
        let mut view = PreMapView {
            vjoy: vec![gone],
            gone: vec![2],
            ..PreMapView::default()
        };
        assert!(view.set_up().next().is_none());
        assert!(!view.fits());
        view.gone.clear();
        assert!(view.fits());
    }
    #[test]
    fn the_vjoy_side_says_what_is_missing_and_warns_every_time() {
        let w = Words::english();
        let three = ["a", "b", "c"].map(String::from);
        assert_eq!(list(&w, &three[..1]), "a");
        assert_eq!(list(&w, &three[..2]), "a and b");
        assert_eq!(list(&w, &three), "a, b and c");
        let mut c = VJoyControl {
            add: vec![(2, 128)],
            ..VJoyControl::default()
        };
        assert_eq!(
            needs(&w, &c),
            ["Needs one more vJoy device: vJoy 2 with 128 buttons."]
        );
        c.add.push((3, 124));
        assert_eq!(
            needs(&w, &c),
            ["Needs 2 more vJoy devices: vJoy 2 with 128 buttons and vJoy 3 with 124 buttons."]
        );
        let (title, points, go) = warning(&w, &c);
        assert_eq!(title, "Before SideStick sets up vJoy 2 and vJoy 3");
        assert_eq!(go, "Set up vJoy 2 and vJoy 3");
        assert_eq!(points.len(), 4);
        assert!(points[1].contains("every vJoy device disappears"));
        assert_eq!(refused(&w, &c), None);
        c.refused = Some(VJoyRefused::Game("StarCitizen.exe".into()));
        assert!(refused(&w, &c).is_some_and(|r| r.starts_with("StarCitizen.exe is running")));
        // A vJoy device set up here made bigger: said first, and what games may lose.
        let c = VJoyControl {
            grow: vec![(1, 128)],
            add: vec![(2, 127)],
            too_big: vec!["Panel".into()],
            ..VJoyControl::default()
        };
        assert_eq!(
            needs(&w, &c)[0],
            "Needs vJoy 1 with 128 buttons made bigger, never smaller."
        );
        let (title, points, _) = warning(&w, &c);
        assert_eq!(title, "Before SideStick sets up vJoy 1 and vJoy 2");
        assert_eq!(points.len(), 5);
        assert!(points[2].starts_with("Games bound to vJoy 1 may lose"));
        // A vJoy device in the old format: said, written again as it is.
        let c = VJoyControl {
            add: vec![(2, 128)],
            keep: vec![1],
            too_big: vec!["Panel".into()],
            ..VJoyControl::default()
        };
        let (_, points, _) = warning(&w, &c);
        assert!(points[2].starts_with("vJoy 1 is stored in an older vJoy's format"));
        assert!(too_big(&w, &c)[0].starts_with("Panel is too big"));
    }

    #[test]
    fn a_vjoy_change_says_how_it_went() {
        let w = Words::english();
        let (lines, tone) = outcome(
            &w,
            &VJoyOutcome::Added {
                ids: vec![2],
                backup: "x.txt".into(),
            },
        );
        assert_eq!(
            lines,
            ["vJoy 2 set up.", "vJoy's setup before the change: x.txt"]
        );
        assert_eq!(tone, Tone::Green);
        let failed = VJoyOutcome::Failed {
            why: "vJoy 2 isn't set up as asked".into(),
            backup: None,
        };
        assert_eq!(outcome(&w, &failed).0.len(), 1);
        assert_eq!(outcome(&w, &VJoyOutcome::Declined).1, Tone::Plain);
        assert!(busy(&w, VJoyBusy::Adding).contains("admin prompt"));
    }
}
