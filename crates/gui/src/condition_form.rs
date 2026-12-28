//! The conditions editor's logic (task K; DESIGN.md "GUI", the stack editor, point 5), apart from egui so it's
//! tested anywhere: the list being edited, what each row reads now, its words, the result line.
//!
//! **Sent once, on Done**: the rows change only the editor's own copy, so trying zone
//! B then going back to A loses nothing; Done sends the whole list as one edit (one Ctrl+Z), Cancel sends nothing.

use sidestick_core::condition::{Condition, Conditions, Gone, HatDirection, Reads, Test};
use sidestick_core::input::{Control, HatValue, InputRef, InputValue};
use sidestick_core::profile::{ItemId, zone_input, zone_of};
use sidestick_core::stack_edit::{StackAt, StackEdit};

use crate::i18n::Words;
use crate::model::{DeviceView, LiveInputs, ZoneRef};

/// The conditions editor, open on one place: a whole stack, a zone (its zone action) or one action.
#[derive(Debug, Clone, PartialEq)]
pub struct ConditionForm {
    pub at: StackAt,
    /// None: the stack's own conditions.
    pub action: Option<usize>,
    /// What the header names after "Conditions · " (worded by the caller: `curve "landing" · Y axis → vJoy 1 Z`).
    pub title: String,
    pub draft: Conditions,
    /// As opened: Done sends only a change.
    original: Conditions,
    /// Ctrl + moving an axis: which of its zones to read (DESIGN.md point 5, zones only).
    pub axis: Option<InputRef>,
    /// "Edit zone" clicked on a zone's row: the device view opens that zone's panel, then comes back here.
    pub edit_zone: Option<usize>,
    /// The zones "Add a zone here?" made: those left unread go when the editor closes.
    pub made: Vec<Made>,
    /// The profile's zones as last seen, by ID and name: when they move under the editor (one made, one gone), its
    /// rows follow them by ID, never by a place that changed.
    seen: Option<Vec<(ItemId, String)>>,
}

/// A zone the editor made: by the name it was given until the view shows it, then by its ID (a rename kept).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Made {
    pub name: String,
    pub id: Option<ItemId>,
}

/// What a Ctrl + press in the editor did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Picked {
    /// A row added for it.
    Added,
    /// Already there: nothing added.
    Already,
    /// An axis: its zones are offered.
    Axis,
}

impl ConditionForm {
    pub fn new(at: StackAt, action: Option<usize>, title: String, when: Conditions) -> Self {
        Self {
            at,
            action,
            title,
            original: when.clone(),
            draft: when,
            axis: None,
            edit_zone: None,
            made: Vec::new(),
            seen: None,
        }
    }

    /// A row reading `input` with `test`, at the end; not twice the same (its `not` aside).
    pub fn add(&mut self, input: InputRef, test: Test) -> Picked {
        let there = (self.draft.list.iter()).any(|c| c.reads(input) && c.test == test);
        if there {
            return Picked::Already;
        }
        self.draft.list.push(Condition {
            input: Reads::Input(input),
            test,
            not: false,
        });
        self.axis = None;
        Picked::Added
    }

    /// Ctrl + press on `input` (DESIGN.md point 5: one concept, one way): a button reads as held, a hat as held
    /// the way it's pushed now (up when it can't be told), an axis offers its zones.
    pub fn picked(&mut self, input: InputRef, live: &LiveInputs) -> Picked {
        match input.control {
            Control::Button(_) => self.add(input, Test::Held),
            Control::Hat(_) => {
                let pushed = live.hats.get(&input).copied().and_then(direction);
                self.add(input, Test::Toward(pushed.unwrap_or(HatDirection::Up)))
            }
            Control::Axis(_) | Control::Value(_) | Control::Number(_) | Control::Clicks(_) => {
                self.axis = Some(input);
                Picked::Axis
            }
        }
    }

    pub fn remove(&mut self, row: usize) {
        if row < self.draft.list.len() {
            self.draft.list.remove(row);
        }
    }

    pub fn toggle_not(&mut self, row: usize) {
        if let Some(c) = self.draft.list.get_mut(row) {
            c.not = !c.not;
        }
    }

    /// A hat row's way.
    pub fn turn(&mut self, row: usize, way: HatDirection) {
        if let Some(c) = self.draft.list.get_mut(row)
            && matches!(c.test, Test::Toward(_))
        {
            c.test = Test::Toward(way);
        }
    }

    /// ALL / ANY: hidden until there are two conditions.
    pub fn shows_all_any(&self) -> bool {
        self.draft.list.len() >= 2
    }

    /// Done: the edit to send, if anything changed.
    pub fn done(&self) -> Option<StackEdit> {
        // The last condition gone takes the light (DESIGN.md "A condition's light").
        let mut when = self.draft.clone().without_light_if_empty();
        if when.list.len() < 2 {
            // ANY of one is ALL of one: not kept where the user can't see it.
            when.any = false;
        }
        (when != self.original).then_some(StackEdit::When {
            action: self.action,
            when,
        })
    }

    /// "Add a zone here?" sent a zone named `name`: its row comes once the view shows it ([`Self::follow`]).
    pub fn making(&mut self, name: String) {
        self.made.push(Made { name, id: None });
        self.axis = None;
    }

    /// Every frame, before the rows: the rows follow the zones by ID when their places change (a zone reading one
    /// that went reads it as gone, C13), and a zone this editor made gets its row once the view shows it.
    pub fn follow(&mut self, zones: &[ZoneRef]) {
        let now: Vec<(ItemId, String)> = zones.iter().map(|z| (z.id, z.name.clone())).collect();
        if let Some(seen) = &self.seen
            && *seen != now
        {
            for c in (self.draft.list.iter_mut()).chain(self.original.list.iter_mut()) {
                follow_row(c, seen, &now);
            }
        }
        self.seen = Some(now);
        let mut shown = Vec::new();
        for m in self.made.iter_mut().filter(|m| m.id.is_none()) {
            if let Some(z) =
                (zones.iter()).position(|z| sidestick_core::same_name(z.name.trim(), m.name.trim()))
            {
                m.id = Some(zones[z].id);
                shown.push(z);
            }
        }
        for z in shown {
            self.add(zone_row(z), Test::Held);
        }
    }

    /// The zones it made, by their names now, for the drop as it closes (one renamed meanwhile: its new name; one
    /// already gone, an undo say: none).
    pub fn made_names(&self, zones: &[ZoneRef]) -> Vec<String> {
        (self.made.iter())
            .filter_map(|m| match m.id {
                Some(id) => zones.iter().find(|z| z.id == id).map(|z| z.name.clone()),
                None => Some(m.name.clone()),
            })
            .collect()
    }
}

/// A row reading a zone, its place turned from `seen` to `now` by the zone's ID.
fn follow_row(c: &mut Condition, seen: &[(ItemId, String)], now: &[(ItemId, String)]) {
    let Reads::Input(input) = c.input else {
        return;
    };
    let Some((id, name)) = zone_of(input).and_then(|z| seen.get(z)) else {
        return;
    };
    c.input = match now.iter().position(|(n, _)| n == id) {
        Some(z) => Reads::Input(zone_input(z)),
        None => Reads::Gone(Gone {
            id: *id,
            name: name.clone(),
        }),
    };
}

/// The way a hat is pushed: the nearest of its four (a diagonal: the first clockwise from up).
pub fn direction(value: HatValue) -> Option<HatDirection> {
    HatDirection::ALL.into_iter().find(|d| d.holds(value))
}

/// What `input` reads now for a condition, as the engine would: a button held, a hat's way, a zone's button.
/// None: it can't be read now (a zone whose axis isn't read: offline, a merge while Off).
pub fn value(input: InputRef, live: &LiveInputs, view: &DeviceView) -> Option<InputValue> {
    if let Some(z) = zone_of(input) {
        if let Some(on) = &live.zones_on {
            return Some(InputValue::Button(on.contains(&z)));
        }
        // Off: the engine's own test on its axis (DESIGN.md point 6: "the GUI's own reading, as the zone dots").
        let zone = view.zones.get(z)?;
        let v = axis_value(zone.axis?, live, view)?;
        let inside = zone.enabled && sidestick_core::eval::in_zone(v, zone.range, false);
        return Some(InputValue::Button(inside));
    }
    match input.control {
        Control::Button(_) => Some(InputValue::Button(live.buttons.contains(&input))),
        Control::Hat(_) => Some(InputValue::Hat(
            live.hats.get(&input).copied().unwrap_or_default(),
        )),
        Control::Axis(_) | Control::Value(_) | Control::Number(_) | Control::Clicks(_) => None,
    }
}

/// An axis's value now, in device space: a real one's from the live views, a merge's worked out from its sources
/// with the engine's own math (so a merge's zone has its live dot), a stepped axis's from the engine
/// while On and in the middle, where it will start, while Off. None: not read now.
pub fn axis_value(input: InputRef, live: &LiveInputs, view: &DeviceView) -> Option<f64> {
    if let Some(v) = live.axes.get(&input) {
        return Some(*v);
    }
    if sidestick_core::stepped::stepped_of(input).is_some() {
        return live.zones_on.is_none().then_some(0.0);
    }
    let i = (0..view.merges.len()).find(|&i| sidestick_core::profile::merge_input(i) == input)?;
    let m = &view.merges[i];
    sidestick_core::eval::merge_value(
        m.how,
        m.rest,
        m.from,
        m.readings,
        m.from.map(|f| axis_value(f, live, view)),
    )
}

/// Whether one condition holds now: what can't be read reads as off, then its `not` applies (C5, C13).
pub fn row_holds(c: &Condition, live: &LiveInputs, view: &DeviceView) -> bool {
    let test = (c.input.input())
        .and_then(|i| value(i, live, view))
        .and_then(|v| Condition::test_on(c.test, &v));
    test.unwrap_or(false) != c.not
}

/// Whether conditions hold now (the conditions icon's color, the result line). An empty list holds.
pub fn holds(when: &Conditions, live: &LiveInputs, view: &DeviceView) -> bool {
    let mut rows = when.list.iter().map(|c| row_holds(c, live, view));
    if when.any && !when.list.is_empty() {
        rows.any(|r| r)
    } else {
        rows.all(|r| r)
    }
}

/// A row's words: where it reads ("Stick · Button 5", "Pedals · zone Hard"), the device's color (None: a
/// merge's zone, a gone one), and its test ("held", "not held"; a zone "on", "off").
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowWords {
    pub place: String,
    pub color: Option<sidestick_core::led::Color>,
    pub test: String,
    /// It reads a zone that's gone (C13): its line in red.
    pub broken: bool,
}

pub fn row_words(w: &Words, c: &Condition, view: &DeviceView) -> RowWords {
    let device = |input: InputRef| {
        let tab = view.devices.iter().find(|d| d.id == input.device);
        match (tab, input.device.is_virtual()) {
            (Some(d), _) => (d.label.clone(), Some(d.color)),
            (None, true) => (view.made_name(input).unwrap_or_default().to_string(), None),
            (None, false) => (w.get("conditions.unknown_device", &[]), None),
        }
    };
    let zone = match &c.input {
        Reads::Input(i) => zone_of(*i).is_some(),
        Reads::Gone(_) => true,
    };
    let test = match (zone, c.not) {
        (true, false) => "conditions.on",
        (true, true) => "conditions.off",
        (false, false) => "conditions.held",
        (false, true) => "conditions.not_held",
    };
    let test = w.get(test, &[]);
    match &c.input {
        Reads::Gone(gone) => RowWords {
            place: w.get("conditions.gone_zone", &[("name", &gone.name)]),
            color: None,
            test,
            broken: true,
        },
        Reads::Input(input) => {
            if let Some(z) = zone_of(*input) {
                let name = view.zones.get(z).map_or("", |z| z.name.as_str());
                let zone = w.get("conditions.zone", &[("name", name)]);
                let (on, color) =
                    (view.zones.get(z).and_then(|z| z.axis)).map_or((String::new(), None), device);
                return RowWords {
                    place: joined(on, zone),
                    color,
                    test,
                    broken: false,
                };
            }
            let (on, color) = device(*input);
            let what = match (input.control, c.test) {
                (Control::Hat(n), Test::Toward(d)) => w.get(
                    "conditions.hat",
                    &[("n", &n.to_string()), ("way", &arrow(d))],
                ),
                (_, _) => crate::describe::input_at(w, &view.games, *input),
            };
            // A game name its add-on's list doesn't have: read as off, C13's broken look (3b, PR 3).
            let missing = crate::game_lines::find(&view.games, *input)
                .is_some_and(|g| g.check == crate::model::NameCheck::Missing);
            RowWords {
                place: joined(on, what),
                color,
                test,
                broken: missing,
            }
        }
    }
}

/// "Device · what", or "what" alone when the device has no name to show.
fn joined(on: String, what: String) -> String {
    if on.is_empty() {
        what
    } else {
        format!("{on} · {what}")
    }
}

/// A hat's way as an arrow: "↑", "→", "↓", "←".
pub fn arrow(d: HatDirection) -> String {
    match d {
        HatDirection::Up => "↑",
        HatDirection::Right => "→",
        HatDirection::Down => "↓",
        HatDirection::Left => "←",
    }
    .to_string()
}

/// "true" or "false", a row's live state and the result's.
pub fn truth(w: &Words, holds: bool) -> String {
    w.get(
        if holds {
            "conditions.true"
        } else {
            "conditions.false"
        },
        &[],
    )
}

/// The result line, "Now: false (all must be true)", in three parts so its "true" / "false" takes its own color: the
/// words before it, the word, the words after it; and whether it holds.
pub fn result(
    w: &Words,
    when: &Conditions,
    live: &LiveInputs,
    view: &DeviceView,
) -> (String, String, String, bool) {
    let holds = holds(when, live, view);
    let how = match when.list.len() {
        0 => "conditions.always",
        1 => "conditions.single",
        _ if when.any => "conditions.any_true",
        _ => "conditions.all_true",
    };
    let (before, after) = split_at_now(&w.get(
        "conditions.now",
        &[("now", NOW_MARK), ("how", &w.get(how, &[]))],
    ));
    (before, truth(w, holds), after, holds)
}

/// Where the result's "true" / "false" goes in its sentence (a translation may put it anywhere).
const NOW_MARK: &str = "\u{1}";

fn split_at_now(text: &str) -> (String, String) {
    match text.split_once(NOW_MARK) {
        Some((before, after)) => (before.to_string(), after.to_string()),
        None => (text.to_string(), String::new()),
    }
}

/// The zones an axis can be read through: those defined on its stacks (a merged axis's on its merge's, a stepped
/// axis's under the merge that reads it), by their
/// place in the profile's zones, in that order.
pub fn zones_of(view: &DeviceView, axis: InputRef) -> Vec<usize> {
    let merged: Vec<InputRef> = (view.merges.iter().enumerate())
        .filter(|(_, m)| m.from.contains(&axis))
        .map(|(i, _)| sidestick_core::profile::merge_input(i))
        .collect();
    (view.zones.iter().enumerate())
        .filter(|(_, z)| z.axis.is_some_and(|a| a == axis || merged.contains(&a)))
        .map(|(i, _)| i)
        .collect()
}

/// The input a row reading zone `z` reads.
pub fn zone_row(z: usize) -> InputRef {
    zone_input(z)
}

#[cfg(test)]
mod tests;

/// "Add a zone here?": a zone from where the axis is now to its nearest end (pushed to 60
/// %: 60 … 100 %), at least 5 % wide, named after the axis and its range ("Y axis 60-100 %", a number added when
/// taken). In device space; 80 … 100 % when the axis can't be read now.
pub fn zone_here(
    w: &Words,
    view: &DeviceView,
    live: &LiveInputs,
    axis: InputRef,
    made: &[Made],
) -> (
    String,
    sidestick_core::travel::Travel,
    sidestick_core::travel::Travel,
) {
    use sidestick_core::travel::Travel;
    const MIN: f64 = 5.0;
    let at = axis_value(axis, live, view).map_or(80.0, |v| Travel::from_raw(v).0.round());
    let (low, high) = if at >= 50.0 {
        (at.min(100.0 - MIN), 100.0)
    } else {
        (0.0, at.max(MIN))
    };
    let base = w.get(
        "conditions.new_zone_name",
        &[
            ("axis", &crate::describe::input_at(w, &view.games, axis)),
            ("low", &w.number(low, 0)),
            ("high", &w.number(high, 0)),
        ],
    );
    // Nor one this editor just made that the view doesn't show yet (a double-click).
    let taken = |n: &str| {
        (view.zones.iter().map(|z| &z.name))
            .chain(made.iter().map(|m| &m.name))
            .any(|z| sidestick_core::same_name(z.trim(), n.trim()))
    };
    let name = (1..)
        .map(|i| {
            if i == 1 {
                base.clone()
            } else {
                format!("{base} {i}")
            }
        })
        .find(|n| !taken(n))
        .unwrap_or(base);
    (name, Travel(low), Travel(high))
}
