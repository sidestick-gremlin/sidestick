//! The problems the GUI shows, split as the footer says them (DESIGN.md GUI "Levels"):
//! **setup** (vJoy, the devices: the doctor's, only counted here) and **profile** (a preset missing, a broken
//! condition: listed in the go / no-go frame). Pure: tested anywhere.
//!
//! - The profile is checked Off and On alike: On is live editing, so an edit while On (a linked
//!   curve left alone, A7) shows at once.
//! - "Dismiss all" hides the dismissable ones (orange, yellow, blue) until one gets worse or a new one appears; red
//!   ones stay.

use sidestick_core::go::Reason;
use sidestick_core::level::Level;

use crate::model::HomeView;

/// A reason about the profile itself, not the setup.
pub fn is_profile(r: &Reason) -> bool {
    matches!(
        r,
        Reason::PresetMissing(_)
            | Reason::BrokenCondition(_)
            | Reason::GoneInputs(_)
            | Reason::GoneReadByConditions(_)
            | Reason::AddonsAway(_)
            | Reason::ScreensAway(_)
            | Reason::ScreensShared(_)
            | Reason::LedGroupsGone(_)
            | Reason::LedPresetMissing(_)
            | Reason::MacroPresetMissing(_)
            | Reason::SaturationPresetMissing(_)
            | Reason::AloneLinked(_)
            | Reason::PicturesGone(_)
            | Reason::Unmapped(_)
            | Reason::NoDevices
            | Reason::NotUsedRequired(_)
            | Reason::NotUsedOptional(_)
    )
}

#[derive(Debug, Default)]
pub struct Issues {
    /// The profile's problems at its last check.
    profile: Vec<Reason>,
    /// Hidden by "Dismiss all": dropped once gone, so one coming back is new.
    dismissed: Vec<Reason>,
    /// The frame opened from the footer (while On, the only way it opens: never mid-game by itself).
    pub open: bool,
    /// Go / no-go's setup line clicked: the doctor's window opens (the window picks it up).
    pub doctor: bool,
    /// A tutorial tip is up (last frame): the frame doesn't open by itself over it (it would show
    /// over the add tip's shade).
    pub hold: bool,
}

impl Issues {
    /// A new frame's home view: its check of the profile, Off and On.
    pub fn update(&mut self, home: &HomeView) {
        self.profile = (home.profile_check.iter())
            .filter(|r| is_profile(r))
            .cloned()
            .collect();
        self.dismissed.retain(|d| self.profile.contains(d));
    }

    /// Every profile problem, dismissed or not (the footer counts them all).
    pub fn profile(&self) -> &[Reason] {
        &self.profile
    }

    /// The profile problems the frame lists: all but the dismissed ones.
    pub fn shown(&self) -> impl Iterator<Item = &Reason> {
        self.profile.iter().filter(|r| !self.dismissed.contains(r))
    }

    /// "Dismiss all" has something to hide.
    pub fn can_dismiss(&self) -> bool {
        self.shown().any(|r| r.level().dismissable())
    }

    pub fn dismiss_all(&mut self) {
        let hide: Vec<Reason> = self
            .shown()
            .filter(|r| r.level().dismissable())
            .cloned()
            .collect();
        self.dismissed.extend(hide);
    }

    /// The footer asked for them: every problem shows again, the dismissed ones too.
    pub fn show_dismissed(&mut self) {
        self.dismissed.clear();
    }

    /// The profile's worst problem; green when there's none.
    pub fn profile_level(&self) -> Level {
        Level::worst(self.profile.iter().map(Reason::level))
    }
}

#[cfg(test)]
mod tests {
    use sidestick_core::go::{BrokenCondition, Verdict};

    use super::*;

    fn broken(name: &str) -> Reason {
        Reason::BrokenCondition(BrokenCondition {
            name: name.into(),
            places: Vec::new(),
            instead: None,
        })
    }

    fn home(reasons: Vec<Reason>) -> HomeView {
        HomeView {
            verdict: Some(Verdict::Blocked {
                reasons: reasons.clone(),
                anyway: true,
            }),
            profile_check: reasons,
            ..HomeView::default()
        }
    }

    #[test]
    fn the_profile_follows_its_check_off_and_on() {
        let device = Reason::Setup(sidestick_core::go::SetupFinding {
            level: Level::Red,
            problem: sidestick_core::setup::Problem::VjoyMissing,
        });
        let mut issues = Issues::default();
        issues.update(&home(vec![device, broken("High")]));
        assert_eq!(
            issues.profile(),
            [broken("High")],
            "the setup isn't the profile's"
        );
        assert_eq!(issues.profile_level(), Level::Red);
        // On (no verdict): the profile still checked, an edit made while On shows at once (A7).
        let on = |reasons| HomeView {
            profile_check: reasons,
            ..HomeView::default()
        };
        issues.update(&on(vec![broken("High"), broken("Low")]));
        assert_eq!(issues.profile(), [broken("High"), broken("Low")]);
        // Fixed.
        issues.update(&home(Vec::new()));
        assert!(issues.profile().is_empty());
        assert_eq!(issues.profile_level(), Level::Green);
    }

    #[test]
    fn red_is_never_dismissed() {
        let mut issues = Issues::default();
        issues.update(&home(vec![broken("High")]));
        assert!(!issues.can_dismiss());
        issues.dismiss_all();
        assert_eq!(issues.shown().count(), 1);
    }

    #[test]
    fn the_footer_shows_the_dismissed_ones_again() {
        let missing = Reason::MacroPresetMissing(sidestick_core::go::MissingPreset {
            name: "gna".into(),
            places: Vec::new(),
        });
        let mut issues = Issues::default();
        issues.update(&home(vec![missing.clone()]));
        issues.dismiss_all();
        assert_eq!(issues.shown().count(), 0);
        assert_eq!(issues.profile().len(), 1, "the footer still counts it");
        issues.show_dismissed();
        assert_eq!(issues.shown().collect::<Vec<_>>(), [&missing]);
    }
}
