//! Files an edit rewrote outside a profile (a device group deleted: the PC's LED presets and app signals, G17),
//! put back by the LED canvas's Ctrl+Z and done again by its Ctrl+Y.
//!
//! The folders are read before and after the edit, and only the files that differ are kept, with both contents: a
//! preset rewritten, one moved to `deleted\` (gone from one folder, new in the other), a signal's file removed.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// The files of these folders (not their subfolders), with their bytes. A folder that isn't there has none.
pub fn snapshot(dirs: &[PathBuf]) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut files = BTreeMap::new();
    for dir in dirs {
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        for p in entries.filter_map(|e| e.ok().map(|e| e.path())) {
            if p.is_file()
                && let Ok(bytes) = std::fs::read(&p)
            {
                files.insert(p, bytes);
            }
        }
    }
    files
}

/// What changed between two snapshots: each file with its contents before and after (`None`: not there).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FilesStep(Vec<(PathBuf, Contents, Contents)>);

/// A file's bytes, or `None` when it isn't there.
type Contents = Option<Vec<u8>>;

impl FilesStep {
    pub fn between(
        before: &BTreeMap<PathBuf, Vec<u8>>,
        after: &BTreeMap<PathBuf, Vec<u8>>,
    ) -> Self {
        let mut paths: Vec<&PathBuf> = before.keys().chain(after.keys()).collect();
        paths.sort();
        paths.dedup();
        Self(
            paths
                .into_iter()
                .filter(|p| before.get(*p) != after.get(*p))
                .map(|p| (p.clone(), before.get(p).cloned(), after.get(p).cloned()))
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// A file not as the edit left it (`redo` false) or as it was before (`redo` true): changed since by something outside
    /// the history (a device parked or brought back writes its archive directly), so [`Self::apply`] would lose that.
    pub fn stale(&self, redo: bool) -> Option<&Path> {
        (self.0.iter())
            .find(|(path, before, after)| {
                let expected = if redo { before } else { after };
                std::fs::read(path).ok() != *expected
            })
            .map(|(path, _, _)| path.as_path())
    }

    /// Ctrl+Z (`redo` false): each file as it was before; Ctrl+Y: as the edit left it.
    pub fn apply(&self, redo: bool) -> Result<(), String> {
        for (path, before, after) in &self.0 {
            match if redo { after } else { before } {
                Some(bytes) => write(path, bytes)?,
                None => match std::fs::remove_file(path) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                        return Err(format!("can't remove {}: {e}", path.display()));
                    }
                    _ => {}
                },
            }
        }
        Ok(())
    }
}

fn write(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::safe_write::write(path, bytes)
        .map_err(|e| format!("can't write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rewrite_a_move_and_a_removal_go_back_and_come_again() {
        let root = std::env::temp_dir().join(format!("sidestick-file-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (leds, deleted) = (root.join("leds"), root.join("leds").join("deleted"));
        std::fs::create_dir_all(&deleted).unwrap();
        let (kept, moved, gone) = (
            leds.join("kept.toml"),
            leds.join("moved.toml"),
            leds.join("gone.toml"),
        );
        std::fs::write(&kept, "a").unwrap();
        std::fs::write(&moved, "m").unwrap();
        std::fs::write(&gone, "g").unwrap();
        std::fs::write(leds.join("untouched.toml"), "u").unwrap();
        let dirs = [leds.clone(), deleted.clone()];
        let before = snapshot(&dirs);
        // The edit: one rewritten, one archived, one removed.
        std::fs::write(&kept, "b").unwrap();
        std::fs::rename(&moved, deleted.join("moved.toml")).unwrap();
        std::fs::remove_file(&gone).unwrap();
        let after = snapshot(&dirs);
        let step = FilesStep::between(&before, &after);
        assert_eq!(step.0.len(), 4, "the untouched file isn't in the step");
        assert_eq!(step.stale(false), None, "as the edit left them");
        // Changed since, outside the history: refused, the file named.
        std::fs::write(&kept, "c").unwrap();
        assert_eq!(step.stale(false), Some(kept.as_path()));
        std::fs::write(&kept, "b").unwrap();
        step.apply(false).unwrap();
        assert_eq!(snapshot(&dirs), before);
        step.apply(true).unwrap();
        assert_eq!(snapshot(&dirs), after);
        assert_eq!(step.stale(false), None);
        assert!(step.stale(true).is_some(), "a redo expects them as before");
        let _ = std::fs::remove_dir_all(&root);
    }
}
