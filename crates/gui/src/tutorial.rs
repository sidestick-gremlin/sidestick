//! Tutorials (DESIGN.md "Tutorials"): one small system the whole GUI uses. A tip shows the
//! first time its feature is on screen, as an overlay: the rest of the GUI darkened, the part it's about left
//! bright, the tip beside it. "Don't show this again" keeps it in `settings.toml` (`[gui] tips_seen`); the
//! bell's menu shows them all again.
//!
//! Global rule: a message never moves a GUI element; it places itself as close as it can to what it's
//! about, its anchor, over whatever is next to it ([`place`]).

use std::collections::BTreeSet;

/// The tips, in the order they're shown: a name (kept in `settings.toml`) and where its texts are
/// (`tip.<name>.title`, `tip.<name>.body` in the translation files). The editing ones (from "curve" on) show the
/// first time their kind of thing shows in a stack you can edit, not on adding it: an automatic first assignment
/// gets them too (DESIGN.md "Tutorials", contextual tips). One at a time: the first due whose anchor is on screen,
/// the chain ([`CHAIN`]) holding the others back.
/// Not here: an inherited stack (the walk "Modes on the actions page" says it), the axis's and the button's first tips
/// (the walk "After the pre-map").
pub const TIPS: [&str; 13] = [
    "new", "add", "premap", "switch", "cards", "bell", "scale", "onair", "output", "curves",
    "driven", "shared", "faint",
];

/// The onboarding's chain (DESIGN.md "The doctor" point 9, step 4; the hard stops of "Onboarding made
/// strict"): once first run's "Continue" goes home, one tip points to "+ New" and waits for a profile;
/// the next leaves "Add all" and the cards bright, its "OK" once a device is in the profile; the third, on the Pre-map
/// button, waits for the pre-map applied. A chain tip not done holds every tip after it back; its click goes through to
/// its thing.
pub const CHAIN: [&str; 3] = ["new", "add", "premap"];

/// The guided walks (DESIGN.md "Each editor's help"; which screens, point 6): a name (kept in `settings.toml` with the
/// tips once "Got it" is clicked; its words `tip.<name>.<n>.title` / `.body`, and `title`, `summary`, `where` for the
/// tutorials column), how many steps and its version ([`seen_key`]). Not in [`TIPS`]: a walk shows while its screen is
/// up, before any tip, and has no way out. In the column's order.
pub const WALKS: [(&str, usize, u32); 8] = [
    ("walk_premap", 3, 1),
    ("walk_curve", 4, 1),
    ("walk_zone", 4, 1),
    ("walk_conditions", 4, 1),
    ("walk_mode_tree", 4, 1),
    ("walk_modes_page", 4, 1),
    ("walk_leds", 3, 1),
    ("walk_led_layer", 4, 1),
];

/// A walk, by its name.
pub fn is_walk(name: &str) -> bool {
    WALKS.iter().any(|(n, _, _)| *n == name)
}

/// The walks with their own **?** by Done: the tutorials column can't show them in context, it points at the **?**.
pub fn own_help(walk: &str) -> bool {
    matches!(
        walk,
        "walk_curve" | "walk_conditions" | "walk_mode_tree" | "walk_leds" | "walk_led_layer"
    )
}

/// A walk's step count.
pub fn steps(walk: &str) -> usize {
    (WALKS.iter())
        .find(|(n, _, _)| *n == walk)
        .map_or(1, |(_, s, _)| *s)
}

/// What a walk's "Got it" keeps in `settings.toml` (`[gui] tips_seen`): its name at version 1, `name@v` after. A walk
/// redone gets a new version and shows once more, also to whoever saw the old one. Version 1 is the bare name: the walks
/// seen so far stay seen.
pub fn seen_key(walk: &str) -> String {
    let version = (WALKS.iter())
        .find(|(n, _, _)| *n == walk)
        .map_or(1, |(_, _, v)| *v);
    key_at(walk, version)
}

fn key_at(walk: &str, version: u32) -> String {
    match version {
        0 | 1 => walk.to_string(),
        v => format!("{walk}@{v}"),
    }
}

/// The screens that can hold a walk this frame, read by the window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Showing {
    /// The actions page shows a device the pre-map put on vJoy (an axis or a button of its own in Default), the profile
    /// pre-mapped, nothing open over it: "After the pre-map", before the zone's and the modes' walks.
    pub premap: bool,
    /// The topmost open editor's walk, if it has one (the conditions editor over the curve editor; the LED canvas):
    /// an editor opens on a click, so its walk is due at once, Off or On.
    pub editor: Option<&'static str>,
    /// An editable zone is on the device view, nothing open over it.
    pub zone: bool,
    /// The actions page shows a profile with two modes or more, its tree, nothing open over it: "Modes on the actions
    /// page" (a mode made in the tree editor waits for it to close).
    pub modes: bool,
    /// The engine is On: no walk of the device view starts.
    pub on: bool,
    /// The user clicked into the device view since it opened, or since the last walk ended there: a walk of the view
    /// never starts on its own at launch, and two never run back to back.
    pub touched: bool,
}

/// The walk due now, if any. An open editor's walk first, and only its: an editor hides the view's walks. Then the
/// device view's: the first time its thing shows, Off, once the user clicked into the view. A walk asked again
/// (`replay`: an editor's "?" or the column's "Show me in context") shows though seen, its screen up.
pub fn due(s: Showing, seen: impl Fn(&str) -> bool, replay: Option<&str>) -> Option<&'static str> {
    if let Some(walk) = s.editor {
        return (!seen(walk) || replay == Some(walk)).then_some(walk);
    }
    let view = [
        ("walk_premap", s.premap),
        ("walk_zone", s.zone),
        ("walk_modes_page", s.modes),
    ];
    // Asked again: that one, its screen up.
    if let Some(&(walk, _)) = view.iter().find(|(w, up)| *up && replay == Some(*w)) {
        return Some(walk);
    }
    // "After the pre-map" first, then the zone's, then the modes' (each at a click of its own: the caller forgets the click as one ends).
    let starts = !s.on && s.touched;
    (view.into_iter())
        .find(|(w, up)| *up && starts && !seen(w))
        .map(|(w, _)| w)
}

/// Where the user is in a walk: which, its step, kept while its screen stays up.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Walk {
    name: Option<&'static str>,
    step: usize,
    /// Asked again (an editor's "?", the column): shown though seen, until "Got it" or its screen goes.
    replay: Option<&'static str>,
}

impl Walk {
    /// The walk and step to show this frame, if any. `due`: the walk [`due`] now; `free`: no menu or dialog over it.
    /// Another walk due (or none): back to the first step, nothing marked seen, a replay over.
    pub fn frame(
        &mut self,
        due: Option<&'static str>,
        free: bool,
    ) -> Option<(&'static str, usize)> {
        if due != self.name {
            let replay = self.replay.filter(|r| due == Some(*r));
            *self = Self {
                name: due,
                step: 0,
                replay,
            };
        }
        let name = self.name?;
        free.then_some((name, self.step))
    }

    /// Asked again: the walk from its first step (its screen up: the caller checks).
    pub fn again(&mut self, walk: &'static str) {
        *self = Self {
            name: Some(walk),
            step: 0,
            replay: Some(walk),
        };
    }

    /// The walk and step under way, shown or hidden this frame.
    pub fn at(&self) -> Option<(&'static str, usize)> {
        self.name.map(|n| (n, self.step))
    }

    /// The walk asked again, until "Got it" or its screen goes: [`due`] reads it.
    pub fn replaying(&self) -> Option<&'static str> {
        self.replay
    }

    /// "Next": the walk's name when it was the last step ("Got it": seen for good, the caller saves it).
    pub fn forward(&mut self) -> Option<&'static str> {
        let name = self.name?;
        if self.step + 1 >= steps(name) {
            *self = Self::default();
            return Some(name);
        }
        self.step += 1;
        None
    }

    /// "Back" (none on the first step).
    pub fn back(&mut self) {
        self.step = self.step.saturating_sub(1);
    }

    /// A walk whose steps can be skipped ("After the pre-map" on a device with no axis or no button: its tip goes):
    /// `present`, the steps shown, in order. On a step not shown: the next one shown (the last if none).
    pub fn settle(&mut self, present: &[usize]) {
        if self.name.is_none() || present.contains(&self.step) {
            return;
        }
        if let Some(&s) = (present.iter().find(|&&s| s > self.step)).or(present.last()) {
            self.step = s;
        }
    }

    /// "Next" over the steps shown: the walk's name on the last one ("Got it", as [`Walk::forward`]).
    pub fn forward_in(&mut self, present: &[usize]) -> Option<&'static str> {
        let name = self.name?;
        match present.iter().find(|&&s| s > self.step) {
            Some(&s) => {
                self.step = s;
                None
            }
            None => {
                *self = Self::default();
                Some(name)
            }
        }
    }

    /// "Back" over the steps shown.
    pub fn back_in(&mut self, present: &[usize]) {
        if let Some(&s) = present.iter().rev().find(|&&s| s < self.step) {
            self.step = s;
        }
    }
}

/// Where the user is in the chain, read from the app each frame (Off).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Progress {
    /// A profile exists.
    pub profile: bool,
    /// A device is in it.
    pub devices: bool,
    /// Every device plugged in is in it: nothing left for the add tip ("Add all" gone).
    pub all_added: bool,
    /// Its devices are pre-mapped: the profile has devices and nothing new to pre-map.
    pub mapped: bool,
}

impl Progress {
    /// The thing `tip` waits for has happened.
    pub fn done(self, tip: &str) -> bool {
        match tip {
            "new" => self.profile,
            "add" => self.mapped || (self.devices && self.all_added),
            "premap" => self.mapped,
            _ => false,
        }
    }
}

/// A tip of the chain: its thing stays clickable through the shade.
pub fn waits(tip: &str) -> bool {
    CHAIN.contains(&tip)
}

/// A tip about editing ends with whether it works while On (DESIGN.md "Tutorials").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Live {
    /// Green "Works while On", with a short "how" when it matters (`tip.<name>.live`).
    Works { how: bool },
    /// Red "Off only".
    OffOnly,
}

/// The live line of `tip`: `None` for the tips that aren't about editing (switch, cards, bell, scale, onair, output).
pub fn live(tip: &str) -> Option<Live> {
    match tip {
        "curves" | "driven" | "shared" | "faint" => Some(Live::Works { how: false }),
        _ => None,
    }
}

/// A rectangle, `x` / `y` its top left corner (screen points). Pure, so placement is tested anywhere.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Area {
    fn right(&self) -> f32 {
        self.x + self.w
    }

    fn bottom(&self) -> f32 {
        self.y + self.h
    }

    fn inside(&self, outer: &Area) -> bool {
        self.x >= outer.x
            && self.y >= outer.y
            && self.right() <= outer.right()
            && self.bottom() <= outer.bottom()
    }
}

/// Where a tip of size `w` × `h` goes: beside its anchor, `gap` away, never over it. Right of it first, then
/// left, below, above; the first that fits the screen. Aligned with the anchor's top (or left), moved back in
/// if it would leave the screen.
pub fn place(screen: Area, anchor: Area, w: f32, h: f32, gap: f32) -> (f32, f32) {
    let clamp_y = |y: f32| y.min(screen.bottom() - h).max(screen.y);
    let clamp_x = |x: f32| x.min(screen.right() - w).max(screen.x);
    let candidates = [
        (anchor.right() + gap, clamp_y(anchor.y)),
        (anchor.x - gap - w, clamp_y(anchor.y)),
        (clamp_x(anchor.x), anchor.bottom() + gap),
        (clamp_x(anchor.x), anchor.y - gap - h),
    ];
    candidates
        .into_iter()
        .find(|&(x, y)| Area { x, y, w, h }.inside(&screen))
        // Nowhere fits (a tiny window): the screen's top left, over everything.
        .unwrap_or((screen.x, screen.y))
}

/// Which tips were seen, and which one shows now.
/// The tutorials column's groups, by place (DESIGN.md "Tutorials", browsing; sketch `docs/gui/tips-browser.html`):
/// a name (`tip.group.<name>`) and its tips, in [`TIPS`]'s order.
/// The actions page's group held only the stack tip: gone with it (its walks are in the column's "Walks").
pub const GROUPS: [(&str, &[&str]); 3] = [
    (
        "home",
        &["new", "add", "premap", "switch", "cards", "bell", "scale"],
    ),
    // The live output window's (DESIGN.md "Live output display", point 7): "output" shows inside that window.
    ("live", &["onair", "output"]),
    ("editing", &["curves", "driven", "shared", "faint"]),
];

#[derive(Debug, Default)]
pub struct Tips {
    seen: BTreeSet<String>,
    /// Closed this session without "don't show again": not shown again until the next start.
    closed: BTreeSet<&'static str>,
    /// Asked again from the tutorials column ("Show me in context"), seen or not.
    replay: Option<&'static str>,
}

impl Tips {
    pub fn new(seen: &[String]) -> Self {
        Self {
            seen: seen.iter().cloned().collect(),
            ..Self::default()
        }
    }

    /// The tip to show now: the one asked again if its anchor is on screen (`on_screen`), else the first not seen
    /// whose anchor is. A chain tip not done yet holds every tip after it back, on screen or not ([`CHAIN`]).
    pub fn current(&self, on_screen: impl Fn(&str) -> bool) -> Option<&'static str> {
        if let Some(t) = self.replay.filter(|t| on_screen(t)) {
            return Some(t);
        }
        for t in TIPS {
            if self.seen.contains(t) || self.closed.contains(t) {
                continue;
            }
            if on_screen(t) {
                return Some(t);
            }
            // "Later" on a chain tip still waiting lets the rest of it go too; one done since (a profile made after "Later"
            // on "+ New"'s tip) no longer does (else the switch's tip comes before "Add all").
            if waits(t)
                && !CHAIN
                    .iter()
                    .any(|c| self.closed.contains(c) && !self.seen.contains(*c))
            {
                return None;
            }
        }
        None
    }

    /// The chain's tips whose thing has happened (`progress`, Off and On): seen for good, returned for the caller to
    /// save. An existing user's chain settles at once (a profile with its devices pre-mapped).
    pub fn settle(&mut self, progress: Progress) -> Vec<&'static str> {
        let done: Vec<&'static str> = (CHAIN.into_iter())
            .filter(|t| !self.seen.contains(*t) && progress.done(t))
            .collect();
        for t in &done {
            self.close(t, true);
        }
        done
    }

    /// Seen for good ("don't show this again"): the tutorials column shows no dot.
    pub fn seen(&self, tip: &str) -> bool {
        self.seen.contains(tip)
    }

    /// A walk seen at its current version ([`seen_key`]).
    pub fn walk_seen(&self, walk: &str) -> bool {
        self.seen.contains(&seen_key(walk))
    }

    /// A walk's "Got it": seen for good at its version; returns the key for the caller to save.
    pub fn see_walk(&mut self, walk: &str) -> String {
        let key = seen_key(walk);
        self.seen.insert(key.clone());
        key
    }

    /// "Show me in context": the tip again, now (the caller checks its anchor is on screen).
    pub fn replay(&mut self, tip: &'static str) {
        self.replay = Some(tip);
    }

    /// The tip asked again, until it's closed.
    pub fn replaying(&self) -> Option<&'static str> {
        self.replay
    }

    /// Closed; `for_good`: "don't show this again" (the caller saves it).
    pub fn close(&mut self, tip: &'static str, for_good: bool) {
        if self.replay == Some(tip) {
            self.replay = None;
        }
        if for_good {
            self.seen.insert(tip.to_string());
        } else {
            // "Later" on a chain tip lets the others go.
            self.closed.insert(tip);
        }
    }

    /// Every tip again ("Reset all tutorials").
    pub fn reset(&mut self) {
        self.seen.clear();
        self.closed.clear();
        self.replay = None;
    }
}

/// The Tutorials overlay's columns (the room used, no scroll): the groups of `sizes` rows each,
/// in their order, spread over `columns` as evenly as their order allows. Each column's first group and its end.
pub fn spread(sizes: &[usize], columns: usize) -> Vec<std::ops::Range<usize>> {
    let total: usize = sizes.iter().sum();
    let target = total.div_ceil(columns.max(1));
    let mut out = Vec::new();
    let (mut start, mut rows) = (0, 0);
    for (i, &size) in sizes.iter().enumerate() {
        // A new column when this group would overflow a column that has one already, columns left.
        if rows > 0 && rows + size > target && out.len() + 1 < columns {
            out.push(start..i);
            (start, rows) = (i, 0);
        }
        rows += size;
    }
    out.push(start..sizes.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_groups_spread_evenly_in_order() {
        // Home (7 tips and its title), live (2), editing (4), the walks (8).
        assert_eq!(spread(&[8, 3, 5, 9], 3), vec![0..1, 1..3, 3..4]);
        assert_eq!(spread(&[2, 2, 2], 3), vec![0..1, 1..2, 2..3]);
        // Never more columns than asked: the last takes the rest.
        assert_eq!(spread(&[1, 1, 1, 1, 9], 2), vec![0..4, 4..5]);
        assert_eq!(spread(&[5], 3), vec![0..1]);
    }

    #[test]
    fn the_walks_with_their_own_help_are_walks_and_the_view_ones_arent() {
        let own: Vec<&str> = WALKS.iter().map(|w| w.0).filter(|w| own_help(w)).collect();
        assert_eq!(
            own,
            [
                "walk_curve",
                "walk_conditions",
                "walk_mode_tree",
                "walk_leds",
                "walk_led_layer"
            ]
        );
    }

    const SCREEN: Area = Area {
        x: 0.0,
        y: 0.0,
        w: 1200.0,
        h: 800.0,
    };

    fn at(x: f32, y: f32, w: f32, h: f32) -> Area {
        Area { x, y, w, h }
    }

    #[test]
    fn a_tip_sits_beside_its_anchor_never_on_it() {
        // Room on the right: there, aligned with the anchor's top.
        assert_eq!(
            place(SCREEN, at(100.0, 100.0, 80.0, 30.0), 300.0, 120.0, 12.0),
            (192.0, 100.0)
        );
        // The Switch on button, top right: on its left.
        assert_eq!(
            place(SCREEN, at(1100.0, 20.0, 80.0, 30.0), 300.0, 120.0, 12.0),
            (788.0, 20.0)
        );
        // The bell, bottom right: on its left, moved up to stay on screen.
        assert_eq!(
            place(SCREEN, at(1140.0, 770.0, 50.0, 24.0), 300.0, 120.0, 12.0),
            (828.0, 680.0)
        );
        // A wide anchor: below it.
        assert_eq!(
            place(SCREEN, at(0.0, 100.0, 1200.0, 200.0), 300.0, 120.0, 12.0),
            (0.0, 312.0)
        );
    }

    #[test]
    fn tips_come_in_order_once() {
        let mut tips = Tips::new(&["new", "add", "premap", "switch"].map(String::from));
        assert_eq!(tips.current(|_| true), Some("cards"));
        // Its anchor isn't on screen (no device yet): the next one.
        assert_eq!(tips.current(|t| t != "cards"), Some("bell"));
        tips.close("cards", true);
        tips.close("bell", false);
        assert_eq!(tips.current(|_| true), Some("scale"));
        tips.close("scale", true);
        for t in ["onair", "output"] {
            assert_eq!(tips.current(|_| true), Some(t));
            tips.close(t, true);
        }
        assert_eq!(tips.current(|_| true), Some("curves"));
        tips.close("curves", true);
        assert_eq!(tips.current(|_| true), Some("driven"));
        tips.close("driven", true);
        assert_eq!(tips.current(|_| true), Some("shared"));
        tips.close("shared", true);
        assert_eq!(tips.current(|_| true), Some("faint"));
        tips.close("faint", true);
        assert_eq!(tips.current(|_| true), None);
        tips.reset();
        assert_eq!(tips.current(|_| true), Some("new"));
    }

    #[test]
    fn one_editing_tip_at_a_time() {
        // An existing profile opened: two curves on one axis and a yellow line all on screen at once. One shows;
        // the others wait until their thing shows again.
        let mut tips = Tips::new(
            &["new", "add", "premap", "switch", "cards", "bell", "scale"].map(String::from),
        );
        let shown = |t: &str| ["curves", "driven"].contains(&t);
        assert_eq!(tips.current(shown), Some("curves"));
        tips.close("curves", false);
        assert_eq!(tips.current(shown), Some("driven"));
        // Only a shared button on screen now: its tip.
        assert_eq!(tips.current(|t| t == "shared"), Some("shared"));
    }

    /// The keys built from a tip's name (`tip.<name>.…`), which the code-wide key test can't see.
    #[test]
    fn every_tip_has_its_texts() {
        let w = crate::i18n::Words::english();
        let has = |k: String| assert_ne!(w.get(&k, &[]), k, "{k} missing");
        for t in TIPS {
            for part in ["title", "body", "summary", "where"] {
                has(format!("tip.{t}.{part}"));
            }
            if live(t) == Some(Live::Works { how: true }) {
                has(format!("tip.{t}.live"));
            }
        }
        for (g, _) in GROUPS {
            has(format!("tip.group.{g}"));
        }
        // Each walk: its steps, and its title, summary and where for the tutorials column.
        for (walk, n, _) in WALKS {
            for part in ["title", "summary", "where"] {
                has(format!("tip.{walk}.{part}"));
            }
            for step in 1..=n {
                has(format!("tip.{walk}.{step}.title"));
                has(format!("tip.{walk}.{step}.body"));
            }
            assert!(n <= 4, "{walk}: four tips at most");
        }
        has("tip.walks".to_string());
        // "Modes, the tree"'s last tip: the devices whose LEDs we don't know, and the report's link.
        has("tip.walk_mode_tree.4.unknown".to_string());
        has("tip.walk_mode_tree.4.report".to_string());
    }

    #[test]
    fn every_tip_is_in_one_group_in_order() {
        let grouped: Vec<&str> = GROUPS
            .iter()
            .flat_map(|(_, tips)| tips.iter().copied())
            .collect();
        assert_eq!(grouped, TIPS);
    }

    #[test]
    fn show_me_in_context_replays_a_seen_tip_first() {
        let mut tips = Tips::new(&["shared".to_string()]);
        tips.close("new", false);
        tips.close("add", false);
        tips.close("premap", false);
        tips.close("switch", false);
        tips.replay("shared");
        // Its thing not on screen yet: the usual order meanwhile.
        assert_eq!(tips.current(|t| t != "shared"), Some("cards"));
        // On screen: it comes first, seen or not.
        assert_eq!(tips.current(|_| true), Some("shared"));
        assert!(tips.seen("shared"));
        tips.close("shared", true);
        assert_eq!(tips.current(|_| true), Some("cards"));
        assert!(!tips.seen("cards"));
    }

    #[test]
    fn only_editing_tips_say_if_they_work_while_on() {
        let not_editing = [
            "new", "add", "premap", "switch", "cards", "bell", "scale", "onair", "output",
        ];
        for t in TIPS {
            let expected = match t {
                _ if not_editing.contains(&t) => None,
                _ => Some(Live::Works { how: false }),
            };
            assert_eq!(live(t), expected, "{t}");
        }
    }
}

#[cfg(test)]
mod chain_tests {
    use super::*;

    /// On screen: the chain's tips named, every other one.
    fn showing(chain: &'static [&'static str]) -> impl Fn(&str) -> bool {
        move |t: &str| !CHAIN.contains(&t) || chain.contains(&t)
    }

    const MADE: Progress = Progress {
        profile: true,
        devices: false,
        all_added: false,
        mapped: false,
    };

    #[test]
    fn the_onboarding_tips_wait_for_a_profile_then_its_pre_map() {
        let mut tips = Tips::new(&[]);
        assert!(tips.settle(Progress::default()).is_empty());
        // Home after first run: no profile, "+ New" on screen: its tip first.
        assert_eq!(tips.current(showing(&["new"])), Some("new"));
        // Its dialog open or cancelled: no profile yet, nothing else meanwhile.
        assert_eq!(
            tips.current(showing(&[])),
            None,
            "the chain holds the others back"
        );
        // The profile made: "Add all" and the cards, the add tip.
        assert_eq!(tips.settle(MADE), ["new"]);
        assert_eq!(tips.current(showing(&["add"])), Some("add"));
        // Its "OK" (a device in): the Pre-map button's tip, the others still held back (the hard
        // stops).
        let added = Progress {
            devices: true,
            ..MADE
        };
        assert!(tips.settle(added).is_empty());
        tips.close("add", true);
        assert_eq!(tips.current(showing(&["premap"])), Some("premap"));
        assert_eq!(tips.current(showing(&[])), None, "the pre-map tip holds");
        let mapped = Progress {
            mapped: true,
            ..added
        };
        assert_eq!(tips.settle(mapped), ["premap"]);
        assert_eq!(tips.current(|_| true), Some("switch"));
    }

    #[test]
    fn every_device_added_settles_the_add_tip() {
        // One stick, added: "Add all" is gone, so its tip couldn't show; done by itself.
        let mut tips = Tips::new(&["new".to_string()]);
        let all = Progress {
            devices: true,
            all_added: true,
            ..MADE
        };
        assert_eq!(tips.settle(all), ["add"]);
        assert_eq!(tips.current(showing(&["premap"])), Some("premap"));
    }

    #[test]
    fn later_on_new_lets_the_others_go_until_a_profile_is_made() {
        let mut tips = Tips::new(&[]);
        tips.close("new", false);
        assert_eq!(tips.current(showing(&[])), Some("switch"));
        // A profile made anyway: the add tip holds the others back again.
        tips.settle(MADE);
        assert_eq!(tips.current(showing(&[])), None);
        assert_eq!(tips.current(showing(&["add"])), Some("add"));
    }

    #[test]
    fn an_existing_users_chain_settles_at_once() {
        let mut tips = Tips::new(&[]);
        let all = Progress {
            profile: true,
            devices: true,
            all_added: true,
            mapped: true,
        };
        assert_eq!(tips.settle(all), CHAIN);
        assert_eq!(tips.current(|_| true), Some("switch"));
    }
    #[test]
    fn a_walk_goes_step_by_step_back_too_and_starts_over_when_its_editor_closes() {
        let mut walk = Walk::default();
        let curve = Some("walk_curve");
        // Not open: nothing; open and due: the first step.
        assert_eq!(walk.frame(None, true), None);
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 0)));
        // No "Back" before the first.
        walk.back();
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 0)));
        assert_eq!(walk.forward(), None);
        assert_eq!(walk.forward(), None);
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 2)));
        walk.back();
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 1)));
        // A menu over it: hidden, kept where it was.
        assert_eq!(walk.frame(curve, false), None);
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 1)));
        // The editor closed mid-walk (Escape, the device gone): from the start next time.
        assert_eq!(walk.frame(None, true), None);
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 0)));
        // The conditions editor opened over it: its own walk, from its start.
        assert_eq!(
            walk.frame(Some("walk_conditions"), true),
            Some(("walk_conditions", 0))
        );
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 0)));
        // The last "Next" is "Got it".
        for _ in 0..3 {
            assert_eq!(walk.forward(), None);
        }
        assert_eq!(walk.forward(), Some("walk_curve"));
        // Its "?": again from the start though seen; the editor closed mid-replay, the replay is over.
        walk.again("walk_curve");
        assert_eq!(walk.replaying(), curve);
        assert_eq!(walk.frame(curve, true), Some(("walk_curve", 0)));
        assert_eq!(walk.forward(), None);
        assert_eq!(walk.frame(None, true), None);
        assert_eq!(walk.replaying(), None);
    }

    const SEEN_NONE: fn(&str) -> bool = |_| false;

    #[test]
    fn a_profile_with_zones_starts_no_walk_until_a_click_into_the_view() {
        // Zones on screen at launch, nothing touched yet: no walk.
        let launch = Showing {
            zone: true,
            ..Showing::default()
        };
        assert_eq!(due(launch, SEEN_NONE, None), None);
        // A click into the view: the zone walk.
        let touched = Showing {
            touched: true,
            ..launch
        };
        assert_eq!(due(touched, SEEN_NONE, None), Some("walk_zone"));
        // Never while On.
        let on = Showing {
            on: true,
            ..touched
        };
        assert_eq!(due(on, SEEN_NONE, None), None);
        // Seen: never again by itself.
        assert_eq!(due(touched, |w| w == "walk_zone", None), None);
        // No zone on screen: nothing.
        let none = Showing {
            zone: false,
            ..touched
        };
        assert_eq!(due(none, SEEN_NONE, None), None);
    }

    #[test]
    fn an_open_editor_s_walk_wins_and_hides_the_view_s() {
        let s = Showing {
            editor: Some("walk_conditions"),
            premap: true,
            zone: true,
            modes: true,
            touched: true,
            on: true,
        };
        // An editor's walk shows On too: it opened on a click.
        assert_eq!(due(s, SEEN_NONE, None), Some("walk_conditions"));
        // Its walk seen: no walk, the zone's waits for the editor to close.
        assert_eq!(due(s, |w| w == "walk_conditions", None), None);
    }

    #[test]
    fn the_zone_walk_then_the_mode_walk_each_at_its_own_click() {
        // A profile with zones and modes, both unseen, a click into the view.
        let s = Showing {
            zone: true,
            modes: true,
            touched: true,
            ..Showing::default()
        };
        assert_eq!(due(s, SEEN_NONE, None), Some("walk_zone"));
        // The zone walk done: the caller forgets the click, nothing until the next one.
        let zone_seen = |w: &str| w == "walk_zone";
        let untouched = Showing {
            touched: false,
            ..s
        };
        assert_eq!(due(untouched, zone_seen, None), None);
        assert_eq!(due(s, zone_seen, None), Some("walk_modes_page"));
        // One mode only: no mode walk.
        let one = Showing { modes: false, ..s };
        assert_eq!(due(one, zone_seen, None), None);
        // The mode walk asked again from the column wins over the zone's, due or not.
        assert_eq!(
            due(s, SEEN_NONE, Some("walk_modes_page")),
            Some("walk_modes_page")
        );
    }

    #[test]
    fn a_seen_walk_shows_again_when_asked_its_screen_up() {
        let all = |_: &str| true;
        let view = Showing {
            zone: true,
            on: true,
            ..Showing::default()
        };
        // "Show me in context": On, untouched, seen: it shows.
        assert_eq!(due(view, all, Some("walk_zone")), Some("walk_zone"));
        let mut walk = Walk::default();
        walk.again("walk_zone");
        assert_eq!(
            walk.frame(due(view, all, walk.replaying()), true),
            Some(("walk_zone", 0))
        );
        // No zone any more (the device view left): the replay is over.
        let gone = Showing {
            zone: false,
            ..view
        };
        assert_eq!(walk.frame(due(gone, all, walk.replaying()), true), None);
        assert_eq!(due(view, all, walk.replaying()), None);
    }

    #[test]
    fn a_walk_is_seen_by_its_version() {
        // Version 1 is the bare name: the walks seen before versions came stay seen.
        for (walk, _, v) in WALKS {
            if v == 1 {
                assert_eq!(seen_key(walk), walk);
            }
        }
        let mut tips = Tips::new(&["walk_zone".to_string(), "walk_modes".to_string()]);
        assert!(tips.walk_seen("walk_zone"));
        // The old mode walk seen says nothing of the two new ones (a redone walk shows again).
        assert!(!tips.walk_seen("walk_mode_tree"));
        assert!(!tips.walk_seen("walk_modes_page"));
        assert_eq!(tips.see_walk("walk_mode_tree"), "walk_mode_tree");
        assert!(tips.walk_seen("walk_mode_tree"));
        // A walk not in the list: its name. One redone to version 2: a new key, so seen at 1 it shows again.
        assert_eq!(seen_key("walk_nothing"), "walk_nothing");
        assert_eq!(key_at("walk_zone", 2), "walk_zone@2");
        assert!(!tips.seen(&key_at("walk_zone", 2)));
    }

    #[test]
    fn after_the_pre_map_comes_before_the_zone_and_the_modes() {
        let s = Showing {
            premap: true,
            zone: true,
            modes: true,
            touched: true,
            ..Showing::default()
        };
        assert_eq!(due(s, SEEN_NONE, None), Some("walk_premap"));
        assert_eq!(due(s, |w| w == "walk_premap", None), Some("walk_zone"));
        // Never while On, nor before a click into the view.
        assert_eq!(due(Showing { on: true, ..s }, SEEN_NONE, None), None);
        let launch = Showing {
            touched: false,
            ..s
        };
        assert_eq!(due(launch, SEEN_NONE, None), None);
    }

    #[test]
    fn a_skipped_step_is_never_shown_going_forward_or_back() {
        let premap = Some("walk_premap");
        let mut walk = Walk::default();
        assert_eq!(walk.frame(premap, true), Some(("walk_premap", 0)));
        // A button box: no axis, its tip skipped.
        let present = [1, 2];
        walk.settle(&present);
        assert_eq!(walk.at(), Some(("walk_premap", 1)));
        assert_eq!(walk.forward_in(&present), None);
        assert_eq!(walk.at(), Some(("walk_premap", 2)));
        walk.back_in(&present);
        assert_eq!(walk.at(), Some(("walk_premap", 1)));
        // No "Back" before the first shown.
        walk.back_in(&present);
        assert_eq!(walk.at(), Some(("walk_premap", 1)));
        walk.forward_in(&present);
        assert_eq!(walk.forward_in(&present), Some("walk_premap"));
        assert_eq!(walk.at(), None);
        // A stick with no button: the axis, then the page.
        let mut walk = Walk::default();
        walk.frame(premap, true);
        let present = [0, 2];
        walk.settle(&present);
        assert_eq!(walk.at(), Some(("walk_premap", 0)));
        walk.forward_in(&present);
        assert_eq!(walk.at(), Some(("walk_premap", 2)));
    }

    #[test]
    fn a_walk_is_never_one_of_the_tips_in_a_row() {
        let (walk, _, _) = WALKS[0];
        let tips = Tips::new(&[walk.to_string()]);
        assert!(tips.seen(walk));
        // Never one of the tips in a row.
        assert!(!TIPS.contains(&walk));
    }
}
