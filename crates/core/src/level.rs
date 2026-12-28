//! The levels (DESIGN.md GUI "Levels"): one ladder from bad to good for every finding and every event in the app. Each
//! level's behavior is here, in one place; a finding or an event only carries its level. Its color, shape and word are
//! the GUI theme's.

/// How a finding or an event reads, from good to bad. Ordered: the worst is the greatest, so "the worst wins"
/// is `max()`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Level {
    /// Works, is back, got fixed, or running now.
    Green,
    /// Information, nothing to do.
    Gray,
    /// No problem, but look at that: a profile switched, a game in front.
    Blue,
    /// Works as set, but probably not what was meant: "you can fix this".
    Yellow,
    /// Works, but something changed or is off: a device, the system, a file.
    Orange,
    /// What's set up won't happen.
    Red,
}

impl Level {
    /// Every level, good to bad.
    pub const ALL: [Self; 6] = [
        Self::Green,
        Self::Gray,
        Self::Blue,
        Self::Yellow,
        Self::Orange,
        Self::Red,
    ];

    /// Refuses Switch on ("Switch on anyway" when the rest works: go / no-go decides that).
    pub fn blocks_on(self) -> bool {
        self == Self::Red
    }

    /// A thing to fix: counted in "Things to fix".
    pub fn to_fix(self) -> bool {
        self >= Self::Yellow
    }

    /// In the list of issues at all. Green isn't, for now.
    pub fn listed(self) -> bool {
        self != Self::Green
    }

    /// Shown with the notes, under "N notes", rather than on its own line.
    pub fn is_note(self) -> bool {
        self == Self::Gray
    }

    /// Can be hidden with "Dismiss all" until it gets worse or a new one appears. Red never is.
    pub fn dismissable(self) -> bool {
        matches!(self, Self::Orange | Self::Yellow | Self::Blue)
    }

    /// A notification at this level stays until it's clicked.
    pub fn sticky(self) -> bool {
        self == Self::Red
    }

    /// A notification at this level pops up as a toast; the others only go to the column.
    pub fn toasts(self) -> bool {
        !matches!(self, Self::Blue | Self::Gray)
    }

    /// A notification at this level reaches the GUI at all: blue goes to the session log only (95 of one flight's 97
    /// notifications were blue). Its kind's sound still plays.
    pub fn notifies(self) -> bool {
        self != Self::Blue
    }

    /// The worst of several, or green when there's none.
    pub fn worst(levels: impl IntoIterator<Item = Self>) -> Self {
        levels.into_iter().max().unwrap_or(Self::Green)
    }
}

#[cfg(test)]
mod tests {
    use super::Level::{self, *};

    #[test]
    fn the_worst_wins() {
        assert_eq!(Level::worst([Blue, Red, Gray]), Red);
        assert_eq!(Level::worst([Gray, Blue]), Blue);
        assert_eq!(Level::worst([]), Green);
        let mut all = Level::ALL;
        all.sort();
        assert_eq!(all, Level::ALL, "ALL is in order, good to bad");
    }

    #[test]
    fn each_level_behaves_as_the_ladder_says() {
        // (level, blocks on, to fix, listed, a note, dismissable, sticky, toasts)
        let table = [
            (Red, true, true, true, false, false, true, true),
            (Orange, false, true, true, false, true, false, true),
            (Yellow, false, true, true, false, true, false, true),
            (Blue, false, false, true, false, true, false, false),
            (Gray, false, false, true, true, false, false, false),
            (Green, false, false, false, false, false, false, true),
        ];
        for (l, blocks, fix, listed, note, dismiss, sticky, toasts) in table {
            assert_eq!(
                (
                    l.blocks_on(),
                    l.to_fix(),
                    l.listed(),
                    l.is_note(),
                    l.dismissable(),
                    l.sticky(),
                    l.toasts()
                ),
                (blocks, fix, listed, note, dismiss, sticky, toasts),
                "{l:?}"
            );
        }
    }
}
