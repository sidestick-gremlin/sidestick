//! An inherited stack made a mode's own (DESIGN.md "Editing across modes, Off vs Live edit"): looking through a mode, an
//! input without a stack of its own shows the stack of the first mode up the tree that has one ([`Profile::lens`]).
//! "Copy" gives the mode a copy of it (EDGE_CASES M5, M7: no link to the parent afterwards), "New" an empty stack: the
//! mode is then in charge of that input and does nothing with it until actions are added (the engine picks the first mode
//! with a stack, empty or not).

use std::fmt;

use crate::input::InputRef;
use crate::profile::{ModeId, Profile, Stack};

/// Why an input's stack couldn't be made a mode's own, or given back to its parent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InheritError {
    /// The mode isn't in the profile.
    NoSuchMode,
    /// The mode has a stack for that input already: nothing inherited to replace.
    AlreadyHere,
    /// No mode up the tree has a stack for that input: nothing to copy.
    NothingToCopy,
    /// "Use parent's stack" in the default mode: it has no parent.
    NoParent,
    /// "Use parent's stack" where the mode has no stack of its own for that input.
    NotHere,
}

impl fmt::Display for InheritError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoSuchMode => f.write_str("that mode isn't in the profile any more"),
            Self::AlreadyHere => {
                f.write_str("that input has a stack of its own in this mode already")
            }
            Self::NothingToCopy => f.write_str("no mode up the tree has a stack for that input"),
            Self::NoParent => f.write_str("the default mode has no parent to inherit from"),
            Self::NotHere => f.write_str("that input has no stack of its own in this mode"),
        }
    }
}

impl std::error::Error for InheritError {}

impl Profile {
    /// The mode `input`'s stacks come from looking through `mode` (the mode itself if it has some), and their
    /// places in [`Profile::stacks`]. None: no mode up the tree has one.
    pub fn inherited_from(&self, input: InputRef, mode: ModeId) -> Option<(ModeId, Vec<usize>)> {
        self.lens(mode).into_iter().find_map(|m| {
            let at: Vec<usize> = self
                .stacks
                .iter()
                .enumerate()
                .filter(|(_, s)| s.input == input && s.mode == m)
                .map(|(i, _)| i)
                .collect();
            (!at.is_empty()).then_some((m, at))
        })
    }

    /// "Copy": `mode` gets a copy of the stacks `input` inherits (all of them, zones and conditions included),
    /// placed right after the originals (so the profile's order between inputs driving one output stays, C10).
    /// A merged axis: the merge's ([`Profile::shown_input`]).
    /// Returns how many stacks were copied.
    pub fn copy_inherited(&mut self, input: InputRef, mode: ModeId) -> Result<usize, InheritError> {
        let input = self.shown_input(input, mode);
        let at = self.inheritable(input, mode)?;
        let at = at.ok_or(InheritError::NothingToCopy)?;
        let copies: Vec<_> = at
            .iter()
            .map(|&i| {
                let mut s = self.stacks[i].clone();
                s.mode = mode;
                s
            })
            .collect();
        let n = copies.len();
        let after = at.last().map_or(self.stacks.len(), |&i| i + 1);
        self.stacks.splice(after..after, copies);
        Ok(n)
    }

    /// "New": `mode` gets an empty stack for `input`, right after the inherited ones (at the end if none). The
    /// input then does nothing in `mode` (and the modes inheriting from it) until actions are added.
    /// A merged axis: the merge gets it ([`Profile::shown_input`], T9).
    pub fn new_stack_here(&mut self, input: InputRef, mode: ModeId) -> Result<(), InheritError> {
        let input = self.shown_input(input, mode);
        let at = self.inheritable(input, mode)?;
        let after = at
            .and_then(|a| a.last().copied())
            .map_or(self.stacks.len(), |i| i + 1);
        self.stacks.insert(
            after,
            crate::profile::Stack {
                input,
                mode,
                actions: Vec::new(),
                when: Default::default(),
            },
        );
        Ok(())
    }

    /// "Remove" on an input its device doesn't have any more (D11: a button removed in the VPC app): every stack of
    /// `input`, in every mode, goes, with the zones only they define (and those zones' stacks), as
    /// [`Self::use_parent_stack`] does for one mode. A condition reading a zone that goes becomes broken, with the name
    /// (C13). Returns how many stacks went (0: nothing to remove, nothing changed).
    pub fn remove_input(&mut self, input: InputRef) -> usize {
        let gone = |s: &Stack| s.input == input;
        let n = self.stacks.iter().filter(|s| gone(s)).count();
        if n > 0 {
            self.drop_stacks(gone);
        }
        n
    }

    /// "Use {parent}'s stack" (the stack header's "···"): `mode`'s own stacks for `input` go, with
    /// the zones only they define (and those zones' stacks), so the input inherits again from up the tree. `input`
    /// as the stack shows it (a merge's for a merged axis). Refused in the default mode, where there's none. Never
    /// refused for a condition reading a zone that goes: it becomes broken, with the name (C13). Returns how many
    /// stacks went.
    pub fn use_parent_stack(
        &mut self,
        input: InputRef,
        mode: ModeId,
    ) -> Result<usize, InheritError> {
        if !self.mode_known(mode) {
            return Err(InheritError::NoSuchMode);
        }
        if mode == ModeId::DEFAULT {
            return Err(InheritError::NoParent);
        }
        let gone = |s: &Stack| s.input == input && s.mode == mode;
        let n = self.stacks.iter().filter(|s| gone(s)).count();
        if n == 0 {
            return Err(InheritError::NotHere);
        }
        self.drop_stacks(gone);
        Ok(n)
    }

    /// The places of the stacks `input` inherits in `mode` (None: nothing up the tree), refused if `mode` has
    /// its own already.
    fn inheritable(
        &self,
        input: InputRef,
        mode: ModeId,
    ) -> Result<Option<Vec<usize>>, InheritError> {
        if !self.mode_known(mode) {
            return Err(InheritError::NoSuchMode);
        }
        match self.inherited_from(input, mode) {
            Some((m, _)) if m == mode => Err(InheritError::AlreadyHere),
            Some((_, at)) => Ok(Some(at)),
            None => Ok(None),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::condition::{Gone, Reads};
    use crate::config::{parse_profile, write_profile};
    use crate::eval::{InputState, evaluate};
    use crate::input::{Control, DeviceId, InputValue};
    use crate::profile::{ActionKind, zone_input};

    const DEV: &str = "6f0c2b1e-3c55-4d7e-9a43-1a2b3c4d5e6f";

    /// Default → Combat → Missile. Button 1: vJoy button 1 in Default; X axis: a zone in Default.
    fn profile() -> Profile {
        let text = format!(
            "format = 1\n[profile]\nname = \"t\"\n\n[[mode]]\nid = \"m1\"\nname = \"Combat\"\n\n[[mode]]\nid = \"m2\"\nname = \"Missile\"\n\
             parent = \"m1\"\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", button = 1 }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, button = 1 }}\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", button = 2 }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, button = 2 }}\n\n\
             [[stack]]\nfrom = {{ device = \"{DEV}\", axis = \"x\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, axis = \"x\" }}\n\n\
             [[stack.action]]\nzone = {{ id = \"z3\", name = \"High\", in = [90, 100] }}\n\n\
             [[stack]]\nfrom = {{ zone = \"z3\" }}\n\n\
             [[stack.action]]\nto = {{ vjoy = 1, button = 9 }}\n"
        );
        parse_profile(&text).unwrap()
    }

    fn input(p: &Profile, control: Control) -> InputRef {
        InputRef {
            device: p.stacks[0].input.device,
            control,
        }
    }

    const MISSILE: ModeId = ModeId(2);
    const COMBAT: ModeId = ModeId(1);

    #[test]
    fn copy_gives_the_mode_its_own_copy_next_to_the_original() {
        let mut p = profile();
        let button = input(&p, Control::Button(1));
        assert_eq!(
            p.inherited_from(button, MISSILE),
            Some((ModeId::DEFAULT, vec![0]))
        );
        assert_eq!(p.copy_inherited(button, MISSILE), Ok(1));
        // Right after the original, before button 2's stack.
        assert_eq!(p.stacks[1].mode, MISSILE);
        assert_eq!(p.stacks[1].actions, p.stacks[0].actions);
        assert_eq!(p.stacks[2].input, input(&p, Control::Button(2)));
        assert_eq!(p.inherited_from(button, MISSILE), Some((MISSILE, vec![1])));
        // Combat still inherits from Default.
        assert_eq!(
            p.inherited_from(button, COMBAT),
            Some((ModeId::DEFAULT, vec![0]))
        );
        // Once is enough.
        assert_eq!(
            p.copy_inherited(button, MISSILE),
            Err(InheritError::AlreadyHere)
        );
        // Written and read back, and the engine takes it.
        let written = write_profile(&p);
        assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
        assert!(p.validate().is_empty());
    }

    #[test]
    fn a_copied_axis_keeps_its_zone() {
        let mut p = profile();
        let x = input(&p, Control::Axis(crate::input::Axis::X));
        assert_eq!(p.copy_inherited(x, COMBAT), Ok(1));
        // The same zone, now defined in Combat too (EDGE_CASES Q4).
        assert!(p.validate().is_empty(), "{:?}", p.validate());
        let written = write_profile(&p);
        assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
    }

    #[test]
    fn new_silences_the_input_in_that_mode_and_below() {
        let mut p = profile();
        let button = input(&p, Control::Button(1));
        p.new_stack_here(button, COMBAT).unwrap();
        assert_eq!(p.stacks[1].mode, COMBAT);
        assert!(p.stacks[1].actions.is_empty());
        // Missile inherits Combat's empty stack now.
        assert_eq!(p.inherited_from(button, MISSILE), Some((COMBAT, vec![1])));
        let written = write_profile(&p);
        assert_eq!(parse_profile(&written).unwrap(), p, "{written}");
        assert_eq!(
            p.new_stack_here(button, COMBAT),
            Err(InheritError::AlreadyHere)
        );
        // The engine, started in Combat: button 1 drives nothing; in Default it does.
        for (start, pressed) in [(COMBAT, false), (MISSILE, false), (ModeId::DEFAULT, true)] {
            p.start_mode = start;
            let inputs: InputState = [(button, InputValue::Button(true))].into_iter().collect();
            let out = evaluate(&p, &inputs);
            let vjoy_1 = out.buttons.values().any(|&on| on);
            assert_eq!(vjoy_1, pressed, "started in {start:?}");
        }
    }

    /// "Remove" on an input gone from its device: its stacks go in every mode, the others stay; the X axis's zone
    /// goes with it (its stack too).
    #[test]
    fn remove_input_takes_its_stacks_in_every_mode() {
        let mut p = profile();
        let button = input(&p, Control::Button(1));
        p.copy_inherited(button, COMBAT).unwrap();
        assert_eq!(p.remove_input(button), 2);
        assert!(p.stacks.iter().all(|s| s.input != button));
        assert!(
            (p.stacks.iter()).any(|s| s.input == input(&p, Control::Button(2))),
            "button 2 stays"
        );
        assert_eq!(p.remove_input(button), 0, "nothing left");
        let x = input(&p, Control::Axis(crate::input::Axis::X));
        p.remove_input(x);
        assert!(p.zones.is_empty(), "its zone went");
        assert!(p.stacks.iter().all(|s| s.input != zone_input(0)));
    }

    /// "Use parent's stack": the mode's own stack goes and the input inherits again; a zone defined there only
    /// goes with it (its stack too); one defined up the tree too stays.
    #[test]
    fn use_parent_stack_gives_the_input_back_to_its_parent() {
        let mut p = profile();
        let before = p.clone();
        let button = input(&p, Control::Button(1));
        p.copy_inherited(button, COMBAT).unwrap();
        assert_eq!(p.use_parent_stack(button, COMBAT), Ok(1));
        assert_eq!(p, before);
        assert_eq!(
            p.use_parent_stack(button, COMBAT),
            Err(InheritError::NotHere)
        );
        assert_eq!(
            p.use_parent_stack(button, ModeId::DEFAULT),
            Err(InheritError::NoParent)
        );
        assert_eq!(
            p.use_parent_stack(button, ModeId(9)),
            Err(InheritError::NoSuchMode)
        );
        // The copied axis shares Default's zone: it stays.
        let x = input(&p, Control::Axis(crate::input::Axis::X));
        p.copy_inherited(x, COMBAT).unwrap();
        p.use_parent_stack(x, COMBAT).unwrap();
        assert_eq!(p, before);
        // A zone of Combat's own, with its stack: both go.
        let mut own = before.clone();
        own.new_stack_here(x, COMBAT).unwrap();
        let at = own.stacks.iter().position(|s| s.mode == COMBAT).unwrap();
        let mut zone = own.stacks[0..at]
            .iter()
            .flat_map(|s| &s.actions)
            .find(|a| matches!(a.kind, ActionKind::Zone(_)))
            .unwrap()
            .clone();
        let ActionKind::Zone(z) = &mut zone.kind else {
            panic!()
        };
        z.zone = 1;
        let id = own.new_id();
        own.zones.push(crate::profile::ZoneName {
            id,
            name: "Low".into(),
            unit: None,
        });
        own.stacks[at].actions.push(zone);
        own.stacks.push(Stack {
            input: zone_input(1),
            mode: ModeId::DEFAULT,
            actions: Vec::new(),
            when: Default::default(),
        });
        assert!(own.validate().is_empty(), "{:?}", own.validate());
        let mut read = own.clone();
        own.use_parent_stack(x, COMBAT).unwrap();
        // All back, but the counter: an ID is never given again (Z11 a).
        let before = Profile {
            next_id: own.next_id,
            ..before
        };
        assert_eq!(own, before);
        // Read by a condition: it goes all the same, the condition broken with the zone's name (C13).
        read.stacks[0].when.list.push(crate::condition::Condition {
            input: Reads::Input(zone_input(1)),
            test: crate::condition::Test::Held,
            not: false,
        });
        read.use_parent_stack(x, COMBAT).unwrap();
        let gone = Reads::Gone(Gone {
            id,
            name: "Low".into(),
        });
        assert_eq!(read.stacks[0].when.list[0].input, gone);
        read.stacks[0].when.list.clear();
        assert_eq!(read, before);
    }

    #[test]
    fn nothing_to_copy_and_unknown_modes() {
        let mut p = profile();
        let unused = input(&p, Control::Button(7));
        assert_eq!(
            p.copy_inherited(unused, COMBAT),
            Err(InheritError::NothingToCopy)
        );
        // "New" works with nothing above (the input starts in this mode).
        p.new_stack_here(unused, COMBAT).unwrap();
        assert_eq!(p.stacks.last().unwrap().input, unused);
        let elsewhere = InputRef {
            device: DeviceId::ZONES,
            control: Control::Button(1),
        };
        assert_eq!(
            p.copy_inherited(elsewhere, ModeId(9)),
            Err(InheritError::NoSuchMode)
        );
    }
}
