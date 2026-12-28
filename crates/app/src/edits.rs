//! The undo history of the GUI's profile edits: in memory, per profile file, for this session.
//! Ctrl+Z / Ctrl+Y. A new edit clears what could be redone.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use sidestick_core::profile::Profile;

/// How many edits back each profile can go.
const DEPTH: usize = 200;

#[derive(Debug, Default)]
pub struct History {
    undo: HashMap<PathBuf, Vec<Entry>>,
    redo: HashMap<PathBuf, Vec<Entry>>,
    /// A group open on a file ([`History::begin`]): how many undo steps it had then.
    group: Option<(PathBuf, usize)>,
    /// The device edits some profile edits were made with (a device group deleted, G19), by their tag.
    devices: Vec<DeviceStep>,
}

/// A profile as it was, and the device edit it was made with, if any (an index in `devices`).
type Entry = (Profile, Option<usize>);

/// A device's LED group deleted (G8, G17, G19), or a name of the user's renamed in every profile ("Type a name" point 8):
/// the bindings before and after, the profiles it edited (each tagged in
/// its history), the files it rewrote outside the profiles (the LED presets' and app signals', a rename's parked archives). Ctrl+Z on home that reaches one of its profile
/// edits undoes all of it, as the canvas's own Ctrl+Z does.
#[derive(Debug, Clone)]
pub struct DeviceStep {
    /// What it was, for the refusal of a Ctrl+Z past a profile edited since ("this LED group's delete").
    pub what: String,
    pub before: sidestick_core::bindings::Bindings,
    pub after: sidestick_core::bindings::Bindings,
    pub files: Vec<PathBuf>,
    pub written: crate::file_undo::FilesStep,
}

impl History {
    /// A device edit made with the last edit of each of its `files`: they're tagged with it.
    pub fn device_step(&mut self, step: DeviceStep) {
        let tag = self.devices.len();
        for f in &step.files {
            if let Some(last) = self.undo.get_mut(f).and_then(|l| l.last_mut()) {
                last.1 = Some(tag);
            }
        }
        self.devices.push(step);
    }

    /// The device edit the next Ctrl+Z (`redo` false) or Ctrl+Y on `file` would reach, if any.
    pub fn device_on_top(&self, file: &Path, redo: bool) -> Option<(usize, &DeviceStep)> {
        let list = if redo { &self.redo } else { &self.undo };
        let tag = list.get(file)?.last()?.1?;
        self.devices.get(tag).map(|s| (tag, s))
    }

    /// An edit was made: `before` is the profile as it was.
    pub fn edited(&mut self, file: &Path, before: Profile) {
        let list = self.undo.entry(file.to_path_buf()).or_default();
        list.push((before, None));
        if list.len() > DEPTH {
            list.remove(0);
            if let Some((f, mark)) = &mut self.group
                && f == file
            {
                *mark = mark.saturating_sub(1);
            }
        }
        self.redo.remove(file);
    }

    /// The profile to go back to, `current` kept for a redo. It keeps the higher ID counter of the two: an ID given
    /// after the undone point is never given again (Z11 a), since a parked archive or the GUI may still hold it.
    pub fn undo(&mut self, file: &Path, current: Profile) -> Option<Profile> {
        let (mut back, step) = self.undo.get_mut(file)?.pop()?;
        back.next_id = back.next_id.max(current.next_id);
        self.redo
            .entry(file.to_path_buf())
            .or_default()
            .push((current, step));
        Some(back)
    }

    /// The profile undone last, `current` kept for an undo; the higher ID counter kept too.
    pub fn redo(&mut self, file: &Path, current: Profile) -> Option<Profile> {
        let (mut again, step) = self.redo.get_mut(file)?.pop()?;
        again.next_id = again.next_id.max(current.next_id);
        self.undo
            .entry(file.to_path_buf())
            .or_default()
            .push((current, step));
        Some(again)
    }

    /// A group opens on `file` (the conditions editor making its first zone): the edits until [`History::end`] become
    /// one Ctrl+Z. A group already open is closed first.
    pub fn begin(&mut self, file: &Path) {
        self.end();
        let len = self.undo.get(file).map_or(0, Vec::len);
        self.group = Some((file.to_path_buf(), len));
    }

    /// The group closes: its edits are one step back, to where the first started. An undo inside it that went past
    /// its start leaves nothing to join.
    pub fn end(&mut self) {
        let Some((file, mark)) = self.group.take() else {
            return;
        };
        if let Some(list) = self.undo.get_mut(&file) {
            list.truncate(list.len().min(mark + 1));
        }
    }

    /// Every step forgotten: "Remove this device…" (H26) rewrote profiles and the bindings for good, and a Ctrl+Z
    /// reaching an older profile or bindings would bring the device back.
    pub fn clear(&mut self) {
        *self = History::default();
    }

    pub fn can_undo(&self, file: &Path) -> bool {
        self.undo.get(file).is_some_and(|l| !l.is_empty())
    }

    pub fn can_redo(&self, file: &Path) -> bool {
        self.redo.get(file).is_some_and(|l| !l.is_empty())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Profile {
        Profile {
            name: name.into(),
            ..Profile::default()
        }
    }

    #[test]
    fn undo_and_redo_walk_the_edits() {
        let file = Path::new("a.toml");
        let mut h = History::default();
        assert!(!h.can_undo(file));
        h.edited(file, named("1"));
        h.edited(file, named("2"));
        // Now at 3.
        assert_eq!(h.undo(file, named("3")).unwrap().name, "2");
        assert_eq!(h.undo(file, named("2")).unwrap().name, "1");
        assert!(h.undo(file, named("1")).is_none());
        assert_eq!(h.redo(file, named("1")).unwrap().name, "2");
        assert!(h.can_redo(file));
        // A new edit: nothing to redo any more.
        h.edited(file, named("2"));
        assert!(!h.can_redo(file));
        // Another file has its own history.
        assert!(!h.can_undo(Path::new("b.toml")));
    }

    #[test]
    fn undo_and_redo_never_lower_the_id_counter() {
        let file = Path::new("a.toml");
        let mut h = History::default();
        let mut before = named("1");
        before.next_id = 5;
        h.edited(file, before);
        // An edit gave z5 (the counter at 6); undone, then a new edit gives z6, not z5 again.
        let mut current = named("2");
        current.next_id = 6;
        let back = h.undo(file, current).unwrap();
        assert_eq!(back.next_id, 6);
        let mut later = back.clone();
        later.next_id = 9;
        assert_eq!(h.redo(file, later).unwrap().next_id, 9);
    }

    #[test]
    fn a_group_is_one_undo() {
        let file = Path::new("a.toml");
        let mut h = History::default();
        h.edited(file, named("0"));
        // The conditions editor: a zone made, its conditions, a drop; then a later edit of its own.
        h.begin(file);
        h.edited(file, named("1"));
        h.edited(file, named("2"));
        h.edited(file, named("3"));
        h.end();
        h.edited(file, named("4"));
        assert_eq!(h.undo(file, named("5")).unwrap().name, "4");
        assert_eq!(
            h.undo(file, named("4")).unwrap().name,
            "1",
            "the group at once"
        );
        assert_eq!(h.undo(file, named("1")).unwrap().name, "0");
        // An empty group, or one whose start an undo went past: nothing joined.
        let mut h = History::default();
        h.edited(file, named("0"));
        h.begin(file);
        h.end();
        h.begin(file);
        h.undo(file, named("1"));
        h.end();
        assert!(!h.can_undo(file));
        assert!(h.can_redo(file));
    }

    #[test]
    fn a_group_deletes_tag_follows_its_edits_through_undo_and_redo() {
        // G19: a device group deleted edited a.toml and b.toml; a.toml was edited again later.
        let (a, b) = (Path::new("a.toml"), Path::new("b.toml"));
        let mut h = History::default();
        h.edited(a, named("a0"));
        h.edited(b, named("b0"));
        h.device_step(DeviceStep {
            what: "this LED group's delete".into(),
            before: Default::default(),
            after: Default::default(),
            files: vec![a.into(), b.into()],
            written: Default::default(),
        });
        h.edited(a, named("a1"));
        assert!(h.device_on_top(a, false).is_none(), "a later edit on top");
        assert_eq!(h.device_on_top(b, false).map(|(t, _)| t), Some(0));
        h.undo(a, named("a2"));
        assert_eq!(h.device_on_top(a, false).map(|(t, _)| t), Some(0));
        // Undone: the tag goes to the redo side with it, and comes back on a redo.
        h.undo(a, named("a1"));
        h.undo(b, named("b1"));
        assert!(h.device_on_top(a, false).is_none());
        assert_eq!(h.device_on_top(a, true).map(|(t, _)| t), Some(0));
        assert_eq!(h.device_on_top(b, true).map(|(t, _)| t), Some(0));
        h.redo(a, named("a0"));
        assert_eq!(h.device_on_top(a, false).map(|(t, _)| t), Some(0));
    }

    #[test]
    fn the_history_is_bounded() {
        let file = Path::new("a.toml");
        let mut h = History::default();
        for i in 0..DEPTH + 5 {
            h.edited(file, named(&i.to_string()));
        }
        let mut n = 0;
        while h.undo(file, named("x")).is_some() {
            n += 1;
        }
        assert_eq!(n, DEPTH);
    }

    #[test]
    fn a_failed_undo_steps_back_to_where_it_was() {
        // As `Home::undo` does when the save fails: the opposite move puts the history back.
        let file = Path::new("a.toml");
        let mut h = History::default();
        h.edited(file, named("1"));
        h.edited(file, named("2"));
        let back = h.undo(file, named("3")).unwrap();
        assert!(h.redo(file, back).is_some());
        assert!(!h.can_redo(file));
        assert_eq!(h.undo(file, named("3")).unwrap().name, "2");
    }
}
