//! The stack header's questions, without egui (tested anywhere; DESIGN.md "Editing across modes" (g)): "Use {parent}'s
//! stack", and where the first stack of an input goes when "+ Add" is picked in a child mode with nothing up the tree.

use sidestick_core::input::InputRef;
use sidestick_core::profile::ModeId;

use crate::model::{Command, ModeRef};

/// "Use {parent}'s stack" clicked: asked first, the mode's own stack goes.
#[derive(Debug, Clone, PartialEq)]
pub struct UseParent {
    pub mode: ModeId,
    pub input: InputRef,
    /// The mode it inherits from, named in the question.
    pub parent: ModeRef,
}

impl UseParent {
    pub fn command(&self) -> Command {
        Command::UseParentStack {
            mode: self.mode,
            input: self.input,
        }
    }
}

/// The first pick of "+ Add" on an input with no stack up the tree, in a child mode, held while the GUI asks
/// "in {parent} or here only?".
#[derive(Debug, Clone, PartialEq)]
pub struct FirstAdd {
    /// What the pick sends, as made for the mode looked at.
    pub commands: Vec<Command>,
    pub parent: ModeRef,
}

impl FirstAdd {
    /// The commands for the answer: as made ("here only"), or moved to the parent's stack.
    pub fn answer(self, in_parent: bool) -> Vec<Command> {
        if !in_parent {
            return self.commands;
        }
        let parent = self.parent.id;
        self.commands
            .into_iter()
            .map(|c| match c {
                Command::StackEdit { mut at, edit } => {
                    at.mode = parent;
                    Command::StackEdit { at, edit }
                }
                other => other,
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::input::{Control, DeviceId};
    use sidestick_core::stack_edit::{NewAction, StackAt, StackEdit};

    #[test]
    fn the_first_add_moves_to_the_parent_or_stays() {
        let at = StackAt {
            mode: ModeId(2),
            input: InputRef {
                device: DeviceId(uuid::Uuid::from_u128(7)),
                control: Control::Button(3),
            },
            block: 0,
        };
        let ask = FirstAdd {
            commands: vec![Command::StackEdit {
                at,
                edit: StackEdit::Add(NewAction::Key),
            }],
            parent: ModeRef {
                id: ModeId(1),
                key: sidestick_core::profile::ItemId(1),
                name: "Ground".into(),
                color: Default::default(),
            },
        };
        let here = ask.clone().answer(false);
        assert_eq!(here, ask.commands);
        let Command::StackEdit { at: moved, .. } = &ask.answer(true)[0] else {
            panic!()
        };
        assert_eq!(moved.mode, ModeId(1));
        assert_eq!((moved.input, moved.block), (at.input, at.block));
    }
}
