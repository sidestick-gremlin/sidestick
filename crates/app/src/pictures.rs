//! The user's own pictures on this PC (DESIGN.md "The Screen action", point 11): a file picked is copied into the app folder's `icons`, one
//! taken off the list goes to its `deleted`. What a copy is and how it's drawn: [`sidestick_draw::pictures`].

use std::path::{Path, PathBuf};

use sidestick_core::screen::OwnPicture;
use sidestick_draw::pictures::{self, DELETED, FILE_MOST, Refused};
use sidestick_gui::model::{PictureLine, PictureTrouble};

use crate::profiles::{Loaded, app_dir};

pub fn folder() -> PathBuf {
    app_dir().join("icons")
}

/// The file at `from` taken in. One already on the list keeps the name it has there, its copy written again if it's damaged.
pub fn add(from: &Path, folder: &Path, list: &[OwnPicture]) -> Result<OwnPicture, PictureTrouble> {
    let failed = |e: std::io::Error| PictureTrouble::Failed(e.to_string());
    if std::fs::metadata(from).map_err(failed)?.len() > FILE_MOST {
        return Err(PictureTrouble::TooBig);
    }
    let bytes = std::fs::read(from).map_err(failed)?;
    let name = from.file_name().unwrap_or_default().to_string_lossy();
    let (picture, copy) = pictures::take(&name, &bytes).map_err(|e| match e {
        Refused::TooBig => PictureTrouble::TooBig,
        Refused::NotAPicture => PictureTrouble::NotAPicture,
    })?;
    let known = list.iter().find(|p| p.mark() == picture.mark());
    let picture = known.cloned().unwrap_or(picture);
    if known.is_some() && pictures::is_good(&file(folder, &picture)) {
        return Ok(picture);
    }
    std::fs::create_dir_all(folder).map_err(failed)?;
    crate::safe_write::write(&file(folder, &picture), copy).map_err(failed)?;
    Ok(picture)
}

/// Off the list. Kept in `deleted`, where a profile that shows it again (an undo, a parked stack) still finds it.
pub fn remove(picture: &OwnPicture, folder: &Path) -> std::io::Result<()> {
    let aside = folder.join(DELETED);
    std::fs::create_dir_all(&aside)?;
    std::fs::rename(file(folder, picture), file(&aside, picture))
}

fn file(folder: &Path, picture: &OwnPicture) -> PathBuf {
    folder.join(format!("{picture}.png"))
}

/// The list, each with the profiles that show it.
pub fn lines(list: Vec<OwnPicture>, profiles: &[Loaded]) -> Vec<PictureLine> {
    let shows = |l: &Loaded, picture: &OwnPicture| {
        (l.profile.screens())
            .any(|(_, _, s)| s.shows.pictures().any(|p| p.mark() == picture.mark()))
    };
    (list.into_iter())
        .map(|picture| PictureLine {
            used: (profiles.iter().filter(|l| shows(l, &picture)))
                .map(|l| l.profile.name.clone())
                .collect(),
            picture,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A PNG of one pixel.
    const DOT: &[u8] = &[
        0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0x0D, b'I', b'H', b'D', b'R', 0,
        0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 0x1F, 0x15, 0xC4, 0x89, 0, 0, 0, 0x0D, b'I', b'D',
        b'A', b'T', 0x78, 0xDA, 0x63, 0x64, 0xF8, 0xCF, 0x50, 0x0F, 0, 3, 0x86, 1, 0x80, 0x5A,
        0x34, 0x7D, 0x6B, 0, 0, 0, 0, b'I', b'E', b'N', b'D', 0xAE, 0x42, 0x60, 0x82,
    ];

    fn temp(tag: &str) -> PathBuf {
        let name = format!("sidestick-icons-{tag}-{}", std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_file_is_copied_once_and_taken_off_aside() {
        let dir = temp("copied");
        let (from, icons) = (dir.join("Master arm.png"), dir.join("icons"));
        std::fs::write(&from, DOT).unwrap();
        let arm = add(&from, &icons, &[]).unwrap();
        assert_eq!(arm.words(), "Master arm");
        let copy = icons.join(format!("{arm}.png"));
        let rel = Path::new("icons").join(copy.file_name().unwrap());
        let data = std::fs::read(&copy).unwrap();
        assert!(sidestick_core::restore_check::ours(&rel), "backed up");
        assert_eq!(
            sidestick_core::restore_check::check_entry(&rel, &data),
            Ok(())
        );
        // The same file under another name: the one that's there.
        let again = dir.join("arm 2.png");
        std::fs::write(&again, DOT).unwrap();
        assert_eq!(
            add(&again, &icons, std::slice::from_ref(&arm)),
            Ok(arm.clone())
        );
        assert_eq!(std::fs::read_dir(&icons).unwrap().count(), 1);
        remove(&arm, &icons).unwrap();
        assert!(!copy.exists() && icons.join(DELETED).join(format!("{arm}.png")).exists());
        // Added back, then off again over the old one.
        add(&from, &icons, &[]).unwrap();
        remove(&arm, &icons).unwrap();
        assert!(remove(&arm, &icons).is_err(), "gone already");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Our copy damaged (zeros after a blue screen) or gone: the same file picked again writes it again, under the name it had.
    #[test]
    fn a_damaged_copy_picked_again_is_written_again() {
        let dir = temp("damaged");
        let (from, icons) = (dir.join("Master arm.png"), dir.join("icons"));
        std::fs::write(&from, DOT).unwrap();
        let arm = add(&from, &icons, &[]).unwrap();
        let copy = icons.join(format!("{arm}.png"));
        let good = std::fs::read(&copy).unwrap();
        let again = dir.join("arm 2.png");
        std::fs::write(&again, DOT).unwrap();
        let pick = || add(&again, &icons, std::slice::from_ref(&arm));
        std::fs::write(&copy, vec![0; good.len()]).unwrap();
        assert_eq!(pick(), Ok(arm.clone()));
        assert!(std::fs::read(&copy).unwrap() == good, "damaged");
        std::fs::remove_file(&copy).unwrap();
        assert_eq!(pick(), Ok(arm.clone()));
        assert!(std::fs::read(&copy).unwrap() == good, "gone");
        assert_eq!(std::fs::read_dir(&icons).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn why_a_file_isnt_taken() {
        let dir = temp("refused");
        let (icons, from) = (dir.join("icons"), dir.join("a.png"));
        assert!(matches!(
            add(&from, &icons, &[]),
            Err(PictureTrouble::Failed(_))
        ));
        std::fs::write(&from, "words").unwrap();
        assert_eq!(add(&from, &icons, &[]), Err(PictureTrouble::NotAPicture));
        // Its size is looked at before it's read.
        let big = std::fs::File::create(&from).unwrap();
        big.set_len(FILE_MOST + 1).unwrap();
        assert_eq!(add(&from, &icons, &[]), Err(PictureTrouble::TooBig));
        assert!(!icons.exists(), "nothing made for nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_picture_says_which_profiles_show_it() {
        let loaded = |name: &str, shown: &str| {
            let text = format!(
                "format = 1\n[profile]\nname = \"{name}\"\n[[stack]]\nfrom = {{ device = \"0b1c2d3e-0000-4000-8000-000000000001\", button = 1 }}\n\
                 [[stack.action]]\nscreen = {{ {shown} }}\n"
            );
            Loaded {
                file: PathBuf::new(),
                profile: sidestick_core::config::parse_profile(&text).unwrap(),
            }
        };
        let profiles = [
            loaded(
                "SC",
                "picture = \"up-00000001\", text = \"\", again = { picture = \"down-00000002\", text = \"\" }",
            ),
            loaded("MSFS", "picture = \"gear-00000002\", text = \"\""),
        ];
        let list = ["up-00000001", "down-00000002", "off-00000003"].map(|n| n.parse().unwrap());
        let used: Vec<_> = (lines(list.to_vec(), &profiles).into_iter().map(|l| l.used)).collect();
        assert_eq!(used, [vec!["SC"], vec!["SC", "MSFS"], vec![]]);
    }
}
