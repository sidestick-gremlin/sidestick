//! A preset's own undo (one copy for the curve, LED and macro editors). A preset is a file of its
//! own, outside the profiles' Ctrl+Z, so while an editor edits it for every input using it, its changes are undone in
//! that editor until it closes (DESIGN.md "The stack editor", point 4). Pure, tested anywhere:
//! each editor only builds its command from the value.

/// The value as last sent, as it was when its editing began, and the steps back and forward.
#[derive(Debug, Clone, PartialEq)]
pub struct Undo<T> {
    sent: T,
    first: T,
    undo: Vec<T>,
    redo: Vec<T>,
}

impl<T: Clone + PartialEq> Undo<T> {
    pub fn start(value: T) -> Self {
        Self {
            sent: value.clone(),
            first: value,
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// The value as it is now, once the mouse is up: a change is to send (Some). Its step back is what the preset's
    /// file holds (`file`, from the view), not what was last sent: a write that failed leaves no step the file never
    /// had. No file in the view yet: the last value sent.
    pub fn changed(&mut self, now: &T, file: Option<&T>) -> Option<T> {
        if *now == self.sent {
            return None;
        }
        let back = file.cloned().unwrap_or_else(|| self.sent.clone());
        if self.undo.last() != Some(&back) && back != *now {
            self.undo.push(back);
        }
        self.sent = now.clone();
        self.redo.clear();
        Some(self.sent.clone())
    }

    /// Ctrl+Z: the step back, put in `now`, to send.
    pub fn undo(&mut self, now: &mut T) -> Option<T> {
        let back = self.undo.pop()?;
        self.redo.push(std::mem::replace(&mut self.sent, back));
        *now = self.sent.clone();
        Some(self.sent.clone())
    }

    /// Ctrl+Y: one step forward again.
    pub fn redo(&mut self, now: &mut T) -> Option<T> {
        let ahead = self.redo.pop()?;
        self.undo.push(std::mem::replace(&mut self.sent, ahead));
        *now = self.sent.clone();
        Some(self.sent.clone())
    }

    /// Cancel: back to how it was at the start, to send if anything changed.
    pub fn back_to_start(&mut self) -> Option<T> {
        if self.sent == self.first {
            return None;
        }
        self.sent = self.first.clone();
        self.undo.clear();
        self.redo.clear();
        Some(self.sent.clone())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_step_back_is_what_the_file_holds() {
        let mut u = Undo::start(1);
        assert_eq!(u.changed(&1, Some(&1)), None);
        assert_eq!(u.changed(&2, Some(&1)), Some(2));
        // The write of 2 failed: the file still holds 1, so 3's step back is 1, never 2.
        assert_eq!(u.changed(&3, Some(&1)), Some(3));
        let mut now = 3;
        assert_eq!(u.undo(&mut now), Some(1));
        assert_eq!(now, 1);
        assert_eq!(u.undo(&mut now), None);
        assert_eq!(u.redo(&mut now), Some(3));
    }

    #[test]
    fn without_a_file_the_step_back_is_the_last_sent() {
        let mut u = Undo::start(1);
        u.changed(&2, None);
        u.changed(&3, None);
        let mut now = 3;
        assert_eq!(u.undo(&mut now), Some(2));
        assert_eq!(u.undo(&mut now), Some(1));
        assert_eq!(u.back_to_start(), None);
        u.changed(&5, None);
        assert_eq!(u.back_to_start(), Some(1));
    }
}
