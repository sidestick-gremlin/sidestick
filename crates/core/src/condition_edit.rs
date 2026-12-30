//! Editing conditions from the conditions editor (task K; DESIGN.md "GUI", point 5): a stack's or an action's
//! list as the editor left it ([`StackEdit::When`](crate::stack_edit::StackEdit::When)), and "New zone from
//! here…" ([`Profile::new_zone_here`], EDGE_CASES Z12). The GUI makes both in one change when a new zone is read
//! at once (one Ctrl+Z).

use crate::condition::{Conditions, Reads};
use crate::input::InputRef;
use crate::profile::{Action, ActionKind, ModeId, Profile, Stack, Zone, ZoneName, zone_of};
use crate::stack_edit::StackEditError;
use crate::travel::Travel;

impl Profile {
    /// The conditions of the `index`-th stack (`action` None) or of one of its actions, as the editor left them.
    /// Each condition must read a button, a hat direction or a zone that exists. A zone no longer read by anything
    /// and with no stack of its own goes, as an empty stack does (an empty zone is a dead zone; Ctrl+Z brings it back).
    pub(crate) fn set_when(
        &mut self,
        index: usize,
        action: Option<usize>,
        when: Conditions,
    ) -> Result<(), StackEditError> {
        // The last condition gone takes the light (DESIGN.md "A condition's light").
        let when = when.without_light_if_empty();
        for (i, c) in when.list.iter().enumerate() {
            let missing = c
                .input
                .input()
                .and_then(zone_of)
                .is_some_and(|z| z >= self.zones.len());
            if c.problem().is_some() || missing {
                return Err(StackEditError::BadCondition(i));
            }
        }
        if let Some(a) = action {
            match self.stacks[index].actions.get(a).map(|a| &a.kind) {
                None => return Err(StackEditError::NoSuchAction),
                // One per key and mode: its mode decides, never a condition of its own.
                Some(crate::profile::ActionKind::Screen(_)) => {
                    return Err(StackEditError::DoesNotFit);
                }
                _ => {}
            }
            // A linked action edits its shared condition; a first condition on a preset may become one.
            if let Some(old) = self.set_shared_when(index, a, &when) {
                self.drop_unread(&old);
                return Ok(());
            }
        }
        let stack = &mut self.stacks[index];
        let slot = match action {
            None => &mut stack.when,
            Some(a) => {
                &mut stack
                    .actions
                    .get_mut(a)
                    .ok_or(StackEditError::NoSuchAction)?
                    .when
            }
        };
        let old = std::mem::replace(slot, when);
        self.drop_unread(&old);
        Ok(())
    }

    /// The zones `old` read that nothing reads any more, and with no stack of their own, go (a dead zone).
    pub(crate) fn drop_unread(&mut self, old: &Conditions) {
        // Highest first: dropping a zone moves the later ones down.
        let mut unread: Vec<usize> = (old.list.iter())
            .filter_map(|c| c.input.input().and_then(zone_of))
            .collect();
        unread.sort_unstable();
        unread.dedup();
        for z in unread.into_iter().rev() {
            self.drop_dead_zone(z);
        }
    }

    /// "New zone from here…" (DESIGN.md "GUI", point 5): a zone named `name` over `low` … `high` of `axis`'s travel
    /// (device space, Z2), for a condition to read. Built **in the stack that drives the axis in `mode` now**,
    /// wherever it lives (EDGE_CASES Z12): a new stack in `mode` would take the axis over there. An axis merged in
    /// `mode`: on its merge's stack, as the view shows it. An axis with no stack anywhere: a new one in `mode`, holding
    /// the zone only. A broken condition reading a zone of that name reads it at once (C14). Returns the new zone's
    /// place. No stack of its own: the zone does nothing until read.
    pub fn new_zone_here(
        &mut self,
        mode: ModeId,
        axis: InputRef,
        name: &str,
        low: Travel,
        high: Travel,
    ) -> Result<usize, StackEditError> {
        if !self.mode_known(mode) {
            return Err(StackEditError::NoSuchMode);
        }
        // A game number's zone is typed in its unit: its editor is the GUI step after the number kind.
        if !axis.control.reads_as_axis()
            || matches!(axis.control, crate::input::Control::Number(_))
            || zone_of(axis).is_some()
        {
            return Err(StackEditError::DoesNotFit);
        }
        let name = name.trim();
        if name.is_empty() || self.zone_named(name).is_some() {
            return Err(StackEditError::BadName);
        }
        if !(low.is_valid() && high.is_valid() && low.0 < high.0) {
            return Err(StackEditError::BadRange);
        }
        let input = self.shown_input(axis, mode);
        let own = (self.stacks.iter()).position(|s| s.input == input && s.mode == mode);
        let index = match own.or_else(|| self.inherited_from(input, mode).map(|(_, at)| at[0])) {
            Some(i) => i,
            None => {
                self.stacks.push(Stack {
                    input,
                    mode,
                    actions: Vec::new(),
                    when: Default::default(),
                });
                self.stacks.len() - 1
            }
        };
        let one_sided = self.axis_one_sided(input);
        let zone = self.zones.len();
        let id = self.new_id();
        self.zones.push(ZoneName {
            id,
            name: name.to_string(),
            unit: None,
        });
        let actions = &mut self.stacks[index].actions;
        // Before the mode switch, which stays at the bottom (point 7).
        let at_end = (actions.iter())
            .position(|a| matches!(a.kind, ActionKind::Switch(_)))
            .unwrap_or(actions.len());
        actions.insert(
            at_end,
            Action::new(ActionKind::Zone(Zone {
                zone,
                low,
                high,
                one_sided,
                number: None,
            })),
        );
        self.relink();
        Ok(zone)
    }

    /// The zones the conditions editor made ("Add a zone here?"), named, as it closes (a zone made
    /// there and left unread, by Cancel or a row removed, goes as any dead zone). Each one with no stack and no
    /// condition reading it goes ([`Profile::drop_dead_zone`]); true when one went.
    pub fn drop_dead_zones(&mut self, names: &[String]) -> bool {
        let before = self.zones.len();
        for name in names {
            if let Some(z) = self.zone_named(name) {
                self.drop_dead_zone(z);
            }
        }
        self.zones.len() != before
    }

    /// The conditions reading zone `zone`: "used by n conditions" on its axis (DESIGN.md "GUI", point 5).
    pub fn conditions_reading_zone(&self, zone: usize) -> usize {
        let input = Reads::Input(crate::profile::zone_input(zone));
        self.conditions().filter(|(_, c)| c.input == input).count()
    }
}

#[cfg(test)]
mod tests {
    use crate::condition::{Condition, Conditions, Gone, Reads, Test};
    use crate::config::{parse_profile, write_profile};
    use crate::input::{Axis, Control, DeviceId, InputRef};
    use crate::profile::{ActionKind, ItemId, ModeId, Profile, zone_input};
    use crate::stack_edit::{StackAt, StackEdit, StackEditError};
    use crate::travel::Travel;

    const DEV: &str = "00000000-0000-0000-0000-000000000001";
    const COMBAT: ModeId = ModeId(1);

    fn dev() -> DeviceId {
        DeviceId(uuid::Uuid::from_u128(1))
    }
    fn x() -> InputRef {
        InputRef {
            device: dev(),
            control: Control::Axis(Axis::X),
        }
    }
    fn button(n: u16) -> InputRef {
        InputRef {
            device: dev(),
            control: Control::Button(n),
        }
    }

    /// Default → Combat. X drives vJoy 1 X in Default only (Combat inherits it); button 1 → vJoy button 1 in
    /// Default; Y has no stack.
    fn profile() -> Profile {
        parse_profile(&format!(
            "format = 1\n[profile]\nname = \"t\"\n\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n[[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n[[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n"
        ))
        .unwrap()
    }

    fn held(input: InputRef) -> Condition {
        Condition {
            input: Reads::Input(input),
            test: Test::Held,
            not: false,
        }
    }

    fn stack_at(input: InputRef) -> StackAt {
        StackAt {
            mode: ModeId::DEFAULT,
            input,
            block: 0,
        }
    }

    #[test]
    fn a_new_zone_goes_in_the_stack_driving_the_axis_even_a_parent_modes() {
        // Z12: editing Combat, X inherits Default's stack: the zone goes there, no stack for X in Combat (which
        // would take X over, its vJoy axis stopping).
        let mut p = profile();
        let z = p
            .new_zone_here(COMBAT, x(), " Hard ", Travel(80.0), Travel(100.0))
            .unwrap();
        assert_eq!(p.zones[z].name, "Hard");
        assert!(p.stacks.iter().all(|s| s.mode == ModeId::DEFAULT));
        let ActionKind::Zone(zone) = &p.stacks[0].actions[1].kind else {
            panic!("{:?}", p.stacks[0].actions)
        };
        assert_eq!(
            (zone.zone, zone.low, zone.high),
            (z, Travel(80.0), Travel(100.0))
        );
        // No stack of its own, read by nothing yet: fine (a warning at most), and it saves.
        assert!(p.validate().is_empty());
        assert_eq!(parse_profile(&write_profile(&p)).unwrap(), p);
    }

    #[test]
    fn a_new_zone_on_an_axis_with_no_stack_gets_one_in_the_mode() {
        let mut p = profile();
        let y = InputRef {
            device: dev(),
            control: Control::Axis(Axis::Y),
        };
        p.new_zone_here(COMBAT, y, "Low", Travel(0.0), Travel(10.0))
            .unwrap();
        let s = p.stacks.last().unwrap();
        assert_eq!((s.input, s.mode, s.actions.len()), (y, COMBAT, 1));
    }

    #[test]
    fn a_new_zone_is_refused_when_it_cant_be_one() {
        let mut p = profile();
        let before = p.clone();
        let r = |p: &mut Profile, input, name, low, high| {
            p.new_zone_here(ModeId::DEFAULT, input, name, Travel(low), Travel(high))
        };
        assert_eq!(
            r(&mut p, button(1), "A", 0.0, 10.0),
            Err(StackEditError::DoesNotFit)
        );
        assert_eq!(
            r(&mut p, x(), "  ", 0.0, 10.0),
            Err(StackEditError::BadName)
        );
        assert_eq!(
            r(&mut p, x(), "A", 50.0, 10.0),
            Err(StackEditError::BadRange)
        );
        assert_eq!(
            r(&mut p, x(), "A", 0.0, 120.0),
            Err(StackEditError::BadRange)
        );
        assert_eq!(p, before);
        r(&mut p, x(), "Hard", 80.0, 100.0).unwrap();
        assert_eq!(
            r(&mut p, x(), "hard", 0.0, 10.0),
            Err(StackEditError::BadName)
        );
    }

    #[test]
    fn a_broken_condition_reads_a_new_zone_of_its_name() {
        // C14: "Hard" was deleted, a condition still reads it by name; "New zone from here…" named Hard fixes it.
        let mut p = profile();
        p.stacks[1].when.list.push(Condition {
            input: Reads::Gone(Gone {
                id: ItemId(40),
                name: "Hard".into(),
            }),
            test: Test::Held,
            not: false,
        });
        let z = p
            .new_zone_here(ModeId::DEFAULT, x(), "Hard", Travel(80.0), Travel(100.0))
            .unwrap();
        assert_eq!(p.stacks[1].when.list[0].input, Reads::Input(zone_input(z)));
        assert_eq!(p.conditions_reading_zone(z), 1);
    }

    #[test]
    fn conditions_are_set_on_a_stack_or_an_action_and_checked() {
        let mut p = profile();
        let at = stack_at(button(1));
        let when = Conditions {
            any: true,
            list: vec![held(button(2)), held(button(3))],
            ..Default::default()
        };
        p.edit_stack(
            at,
            StackEdit::When {
                action: None,
                when: when.clone(),
            },
        )
        .unwrap();
        assert_eq!(p.stacks[1].when, when);
        p.edit_stack(
            at,
            StackEdit::When {
                action: Some(0),
                when: when.clone(),
            },
        )
        .unwrap();
        assert_eq!(p.stacks[1].actions[0].when, when);
        let before = p.clone();
        // An axis is read through its zones (zones only), a zone that isn't there, an action that isn't.
        for (action, bad) in [
            (None, held(x())),
            (None, held(zone_input(5))),
            (Some(3), held(button(2))),
        ] {
            let when = Conditions {
                any: false,
                list: vec![held(button(2)), bad],
                ..Default::default()
            };
            assert!(p.edit_stack(at, StackEdit::When { action, when }).is_err());
            assert_eq!(p, before);
        }
        assert_eq!(
            p.edit_stack(
                at,
                StackEdit::When {
                    action: None,
                    when: Conditions {
                        any: false,
                        list: vec![held(x())],
                        ..Default::default()
                    }
                }
            ),
            Err(StackEditError::BadCondition(0))
        );
        // Combat inherits button 1's stack: make it Combat's own first.
        let combat = StackAt { mode: COMBAT, ..at };
        assert_eq!(
            p.edit_stack(combat, StackEdit::When { action: None, when }),
            Err(StackEditError::Inherited)
        );
    }

    #[test]
    fn a_zone_made_for_a_condition_goes_with_its_last_reader() {
        // "An empty zone is a dead zone": made from the editor (no stack), read by one condition; that condition
        // removed, the zone goes. A zone with a stack of its own stays.
        let mut p = profile();
        let at = stack_at(button(1));
        let z = p
            .new_zone_here(ModeId::DEFAULT, x(), "Hard", Travel(80.0), Travel(100.0))
            .unwrap();
        let reading = |z| Conditions {
            any: false,
            list: vec![held(zone_input(z))],
            ..Default::default()
        };
        p.edit_stack(
            at,
            StackEdit::When {
                action: None,
                when: reading(z),
            },
        )
        .unwrap();
        let read = p.clone();
        p.edit_stack(
            at,
            StackEdit::When {
                action: None,
                when: Conditions::default(),
            },
        )
        .unwrap();
        assert!(p.zones.is_empty());
        assert_eq!(p.stacks[0].actions.len(), 1, "its zone action gone from X");
        // Its own stack: it stays.
        let mut p = read;
        p.edit_stack(
            stack_at(x()),
            StackEdit::Add(crate::stack_edit::NewAction::Zone(
                crate::stack_edit::NewZoneAction::VJoyButton,
            )),
        )
        .unwrap();
        let other = p.zones.len() - 1;
        p.edit_stack(
            at,
            StackEdit::When {
                action: None,
                when: reading(other),
            },
        )
        .unwrap();
        assert_eq!(p.zones.len(), 1, "Hard went, the zone with a stack stays");
        p.edit_stack(
            at,
            StackEdit::When {
                action: None,
                when: Conditions::default(),
            },
        )
        .unwrap();
        assert_eq!(p.zones.len(), 1);
    }

    #[test]
    fn a_zone_made_in_the_editor_and_left_unread_goes_when_it_closes() {
        // "Add a zone here?", then Cancel: the zone goes as any dead zone. Read by a condition, it
        // stays. Y had no stack: the one made for the zone dies with it.
        let mut p = profile();
        let y = InputRef {
            device: dev(),
            control: Control::Axis(Axis::Y),
        };
        p.new_zone_here(ModeId::DEFAULT, y, "Y high", Travel(60.0), Travel(100.0))
            .unwrap();
        let read = p
            .new_zone_here(ModeId::DEFAULT, x(), "X high", Travel(80.0), Travel(100.0))
            .unwrap();
        let when = Conditions {
            any: false,
            list: vec![held(zone_input(read))],
            ..Default::default()
        };
        p.edit_stack(stack_at(button(1)), StackEdit::When { action: None, when })
            .unwrap();
        let stacks = p.stacks.len();
        assert!(p.drop_dead_zones(&["Y high".into(), "X high".into(), "gone".into()]));
        assert_eq!(p.zones.len(), 1);
        assert_eq!(p.zones[0].name, "X high");
        assert_eq!(
            p.stacks.len(),
            stacks - 1,
            "Y's stack, made for the zone, went too"
        );
        assert!(!p.drop_dead_zones(&["X high".into()]), "read: it stays");
    }
}
