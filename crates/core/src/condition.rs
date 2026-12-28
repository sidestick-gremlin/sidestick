//! Conditions (DESIGN.md "Conditions (core)"): when a stack or an action runs.
//!
//! A condition checks one input: a button (or a zone) is held, or a hat points one way. **Never an axis range**
//! (a range is always a zone, seen on its axis; an axis or a merge is read through its zones).
//! A list of them is combined with ALL or ANY, each with an optional NOT. An empty list always holds. The
//! evaluator ([`crate::eval`]) reads an input that isn't there as off (C5, C13).

use crate::input::{Control, HatValue, InputRef, InputValue};
use crate::profile::{ItemId, Profile, zone_input};

/// What a condition checks on its input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Test {
    /// The button (or the zone) is held.
    Held,
    /// The hat points this way, a diagonal counting for both its sides ("Hat 1 ↑ held": a hat direction reads as
    /// a button).
    Toward(HatDirection),
    /// The mode is active, anywhere in the layers (EDGE_CASES C7). In the model only, not in files yet: its
    /// input is ignored.
    ModeActive(crate::profile::ModeId),
}

/// One of a hat's four ways.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HatDirection {
    Up,
    Right,
    Down,
    Left,
}

impl HatDirection {
    pub const ALL: [Self; 4] = [Self::Up, Self::Right, Self::Down, Self::Left];

    /// Hundredths of a degree, clockwise from up, as [`HatValue::Direction`].
    fn angle(self) -> i32 {
        match self {
            Self::Up => 0,
            Self::Right => 9000,
            Self::Down => 18000,
            Self::Left => 27000,
        }
    }

    /// Whether the hat points this way: within 67.5° of it, so a diagonal (45° off) counts for both its sides and
    /// the next way (90° off) doesn't. An 8-way hat's diagonals then read as two buttons, as games see them.
    pub fn holds(self, value: HatValue) -> bool {
        let HatValue::Direction(at) = value else {
            return false;
        };
        let off = (i32::from(at) - self.angle()).rem_euclid(36000);
        off.min(36000 - off) < 6750
    }

    /// Its name in a file: "up", "right", "down", "left".
    pub fn name(self) -> &'static str {
        match self {
            Self::Up => "up",
            Self::Right => "right",
            Self::Down => "down",
            Self::Left => "left",
        }
    }
}

/// What a condition reads: an input, or a zone that's gone (C13). A broken condition keeps the
/// name and reads as off, then its own `not` applies. Not an index: once its zone is removed, an index would mean
/// nothing, or another zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reads {
    Input(InputRef),
    Gone(Gone),
}

/// The zone a broken condition read: its hidden ID (never given again, Z11 a) and the name it last had (C14). One
/// of that name again (created, renamed, a device brought back, the file fixed) and it reads that one, by its own
/// ID from then on. (A merge is an axis, read through its zones: a condition never reads one.)
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Gone {
    pub id: ItemId,
    pub name: String,
}

impl Reads {
    /// The input it reads; None when broken.
    pub fn input(&self) -> Option<InputRef> {
        match self {
            Self::Input(i) => Some(*i),
            Self::Gone(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Condition {
    pub input: Reads,
    pub test: Test,
    /// Holds when the test doesn't.
    pub not: bool,
}

/// The conditions of a stack or an action. Empty: always.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Conditions {
    /// ANY of them instead of ALL.
    pub any: bool,
    pub list: Vec<Condition>,
    /// Its light (DESIGN.md "A condition's light"): an LED action's "Press" list, shown while the conditions hold and
    /// what carries them runs (C17). Empty: none, the default. Never on an empty list: the last condition gone takes
    /// it ([`Conditions::without_light_if_empty`]). A linked action's copy carries its shared condition's light.
    pub light: Vec<crate::profile::LedLine>,
    /// The LED preset its light is linked to (DESIGN.md "A condition's light", presets linked as a button's): `light`
    /// is then a copy of the preset's "Press" list, mounted at load ([`crate::preset_store::mount`]), and the file
    /// holds only the link. A linked action's copy carries its shared condition's link too.
    pub light_preset: Option<crate::preset_store::PresetLink>,
    /// The LED preset its light used before that preset was deleted: `light` kept its lines as its own copy (never with
    /// `light_preset`).
    pub light_was_preset: Option<String>,
}

impl Conditions {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Whether it has a light: its own lines, or a link (a preset missing on this PC lights nothing, yet is kept).
    pub fn has_light(&self) -> bool {
        !self.light.is_empty() || self.light_preset.is_some()
    }

    /// No light any more: its lines and its link.
    pub fn clear_light(&mut self) {
        self.light.clear();
        self.light_preset = None;
        self.light_was_preset = None;
    }

    /// The list as kept: no light once no condition is left.
    pub fn without_light_if_empty(mut self) -> Self {
        if self.list.is_empty() {
            self.clear_light();
        }
        self
    }
}

/// Something wrong with one condition, for [`crate::profile::ProfileError`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConditionProblem {
    /// `Held` on something other than a button (or a zone), a hat direction on something other than a hat: an
    /// axis or a merge among them (read through its zones).
    WrongInput,
    /// Button or hat number 0.
    NumberZero,
}

impl Condition {
    /// Whether it reads this input (a broken one reads nothing).
    pub fn reads(&self, input: InputRef) -> bool {
        self.input == Reads::Input(input)
    }

    /// Whether its test holds on `value` (its `not` aside); None when the value isn't one the test reads (an
    /// input missing, a mode test): the evaluator and the GUI's own reading (the conditions editor, Off) both use it.
    pub fn test_on(test: Test, value: &InputValue) -> Option<bool> {
        match (test, value) {
            (Test::Held, InputValue::Button(pressed)) => Some(*pressed),
            (Test::Toward(d), InputValue::Hat(h)) => Some(d.holds(*h)),
            _ => None,
        }
    }

    pub fn problem(&self) -> Option<ConditionProblem> {
        let Reads::Input(input) = &self.input else {
            // Broken: go / no-go lists it, it isn't a profile error (C13).
            return None;
        };
        match (self.test, input.control) {
            (Test::ModeActive(_), _) => None,
            (_, Control::Button(0) | Control::Hat(0)) => Some(ConditionProblem::NumberZero),
            (Test::Held, Control::Button(_)) | (Test::Toward(_), Control::Hat(_)) => None,
            _ => Some(ConditionProblem::WrongInput),
        }
    }
}

/// Where a condition is: its stack, its action (None for the stack's own conditions), its place in the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConditionAt {
    pub stack: usize,
    pub action: Option<usize>,
    pub condition: usize,
}

impl Profile {
    /// Every condition, with where it is: each stack's own, then its actions', in the profile's order.
    pub fn conditions(&self) -> impl Iterator<Item = (ConditionAt, &Condition)> {
        self.stacks.iter().enumerate().flat_map(|(stack, s)| {
            std::iter::once((None, &s.when))
                .chain(
                    s.actions
                        .iter()
                        .enumerate()
                        .map(|(a, x)| (Some(a), &x.when)),
                )
                .flat_map(move |(action, when)| {
                    when.list.iter().enumerate().map(move |(condition, c)| {
                        let at = ConditionAt {
                            stack,
                            action,
                            condition,
                        };
                        (at, c)
                    })
                })
        })
    }

    /// Every condition list, the shared conditions' too: their linked actions' copies change the same way.
    pub(crate) fn conditions_mut(&mut self) -> impl Iterator<Item = &mut Condition> {
        self.stacks
            .iter_mut()
            .flat_map(|s| {
                std::iter::once(&mut s.when).chain(s.actions.iter_mut().map(|a| &mut a.when))
            })
            .chain(self.shared.iter_mut().map(|s| &mut s.when))
            .flat_map(|w| &mut w.list)
    }

    /// Whether a condition reads `input`: the one place that asks.
    pub fn read_by_condition(&self, input: InputRef) -> bool {
        self.conditions().any(|(_, c)| c.reads(input))
    }

    /// Calls `f` on the input of every condition that reads one: for renumbering zones and merges.
    pub(crate) fn condition_inputs_mut(&mut self, mut f: impl FnMut(&mut InputRef)) {
        for c in self.conditions_mut() {
            if let Reads::Input(input) = &mut c.input {
                f(input);
            }
        }
    }

    /// The conditions reading `input`, a zone about to go, become broken with its name (C13).
    pub(crate) fn break_conditions(&mut self, input: InputRef, id: ItemId, name: &str) {
        for c in self.conditions_mut().filter(|c| c.reads(input)) {
            c.input = Reads::Gone(Gone {
                id,
                name: name.to_string(),
            });
        }
    }

    /// The broken conditions whose zone exists again, by name (case aside, as in files), read it again.
    pub(crate) fn relink(&mut self) {
        let zones: Vec<String> = self.zones.iter().map(|z| z.name.clone()).collect();
        for c in self.conditions_mut() {
            let Reads::Gone(gone) = &c.input else {
                continue;
            };
            if let Some(z) =
                (zones.iter()).position(|n| crate::same_name(n.trim(), gone.name.trim()))
            {
                c.input = Reads::Input(zone_input(z));
            }
        }
    }

    /// C16: the zone a broken condition could read instead, when its gone zone was a merge's
    /// copy ("Hard (Rudder)", "Hard (Rudder) 2") and a zone of the name without the suffix exists ("Hard"). Its
    /// name as the profile spells it. Only ever suggested: [`Profile::read_instead`] does it, on a click.
    pub fn suggested_zone(&self, gone: &Gone) -> Option<&str> {
        let base = without_merge_suffix(&gone.name)?;
        self.zone_named(base).map(|z| self.zones[z].name.as_str())
    }

    /// "Read Hard instead" (C16): every broken condition reading the gone zone `gone` reads the zone `zone` now.
    /// False when nothing changed (no such zone, or nothing reading `gone`).
    pub fn read_instead(&mut self, gone: &str, zone: &str) -> bool {
        let Some(index) = self.zone_named(zone) else {
            return false;
        };
        let mut changed = false;
        for c in self.conditions_mut() {
            if matches!(&c.input, Reads::Gone(g) if crate::same_name(&g.name, gone)) {
                c.input = Reads::Input(zone_input(index));
                changed = true;
            }
        }
        changed
    }

    /// The broken conditions, in the profile's order (go / no-go lists them, C13).
    pub fn broken_conditions(&self) -> Vec<(ConditionAt, &Gone)> {
        self.conditions()
            .filter_map(|(at, c)| match &c.input {
                Reads::Gone(g) => Some((at, g)),
                Reads::Input(_) => None,
            })
            .collect()
    }
}

/// "Hard (Rudder)" or "Hard (Rudder) 2" → "Hard": a merge's copy of a zone without its suffix
/// (`free_zone_name` in `merge_edit`). None for a name without one.
fn without_merge_suffix(name: &str) -> Option<&str> {
    let mut name = name;
    if let Some((head, n)) = name.rsplit_once(' ')
        && !n.is_empty()
        && n.bytes().all(|b| b.is_ascii_digit())
        && head.ends_with(')')
    {
        name = head;
    }
    let (base, merge) = name.strip_suffix(')')?.rsplit_once(" (")?;
    (!base.trim().is_empty() && !merge.is_empty()).then_some(base)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_merge_suffix_comes_off() {
        assert_eq!(without_merge_suffix("Hard (Rudder)"), Some("Hard"));
        assert_eq!(without_merge_suffix("Hard (Rudder) 2"), Some("Hard"));
        assert_eq!(
            without_merge_suffix("Full right (Toe brakes)"),
            Some("Full right")
        );
        assert_eq!(without_merge_suffix("Hard"), None);
        assert_eq!(without_merge_suffix("Hard 2"), None);
        assert_eq!(without_merge_suffix("(Rudder)"), None);
        assert_eq!(without_merge_suffix("Hard ()"), None);
    }

    #[test]
    fn a_hat_diagonal_holds_both_its_sides() {
        use HatDirection::*;
        let at = |d| HatValue::Direction(d);
        assert!(Up.holds(at(0)) && !Right.holds(at(0)) && !Left.holds(at(0)));
        // Up-right: both; up-left (315°): up and left.
        assert!(Up.holds(at(4500)) && Right.holds(at(4500)) && !Down.holds(at(4500)));
        assert!(Up.holds(at(31500)) && Left.holds(at(31500)) && !Right.holds(at(31500)));
        assert!(Down.holds(at(18000)) && !Up.holds(at(18000)));
        assert!(
            HatDirection::ALL
                .iter()
                .all(|d| !d.holds(HatValue::Centered))
        );
    }

    fn profile() -> Profile {
        let id = "00000000-0000-0000-0000-000000000001";
        let text = format!(
            "format = 1
[profile]
name = \"t\"

[[stack]]
from = {{ device = \"{id}\", button = 1 }}
when = [{{ zone = \"z7\", was = \"Hard (Rudder)\" }}]
[[stack.action]]
to = {{ vjoy = 1, button = 1 }}

[[stack]]
from = {{ device = \"{id}\", button = 2 }}
when = [{{ zone = \"z7\", was = \"hard (rudder)\", not = true }}, {{ zone = \"z8\", was = \"Soft (Rudder)\" }}]
[[stack.action]]
to = {{ vjoy = 1, button = 2 }}

[[stack]]
from = {{ device = \"{id}\", axis = \"z\" }}
[[stack.action]]
zone = {{ id = \"z1\", name = \"Hard\", in = [50, 100] }}
"
        );
        crate::config::parse_profile(&text).unwrap()
    }

    #[test]
    fn a_gone_merge_copy_suggests_the_axis_own_zone_and_a_click_reads_it() {
        // C16: "Hard (Rudder)" gone, "Hard" there; "Soft (Rudder)" gone with no "Soft": nothing to suggest.
        let mut p = profile();
        let broken = p.broken_conditions();
        assert_eq!(broken.len(), 3);
        assert_eq!(p.suggested_zone(broken[0].1), Some("Hard"));
        assert_eq!(p.suggested_zone(broken[2].1), None);

        assert!(p.read_instead("Hard (Rudder)", "hard"));
        // Both conditions on it, case aside, now read the zone; its `not` kept; "Soft (Rudder)" still broken.
        let left = p.broken_conditions();
        assert_eq!(left.len(), 1);
        assert_eq!(left[0].1.name, "Soft (Rudder)");
        let zone = Reads::Input(zone_input(0));
        assert_eq!(p.stacks[0].when.list[0].input, zone);
        assert_eq!(p.stacks[1].when.list[0].input, zone);
        assert!(p.stacks[1].when.list[0].not);
        // Nothing left to do: false.
        assert!(!p.read_instead("Hard (Rudder)", "Hard"));
        assert!(!p.read_instead("Soft (Rudder)", "Soft"));
    }
}
