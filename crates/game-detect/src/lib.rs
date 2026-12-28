//! Game detection: which program is in front, which games are installed, which game an exe is, and when to
//! switch to a game's profile. Used by SideStick; kept in its own crate so other apps can reuse it (IDEAS.md
//! "Keyboard ecosystem").
//!
//! Pure Rust, tested on any OS:
//! - [`exe`]: exe patterns linking something (a profile) to games, and generalizing them.
//! - [`switching`]: when to switch profiles, from what's in front (0.5 s in, 2 s out).
//! - [`known`]: what a PC learned about its programs, to find games better.
//! - [`library`]: installed games ([`Game`]) and which one an exe belongs to.
//! - [`events`]: game entered / game left ([`GameEvent`]), from what's in front.
//!
//! Inputs are behind two traits, [`ForegroundSource`] and [`GameLibrary`]; the Windows implementations are in
//! [`windows`] (the foreground watcher, the Steam / Epic / GOG readers, the process helpers they need).

pub mod events;
pub mod exe;
pub mod known;
pub mod library;
pub mod switching;
#[cfg(windows)]
pub mod windows;

pub use events::{GameEvent, GameEvents};
pub use library::{Game, GameLibrary, game_of};

/// A program with a window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Program {
    pub pid: u32,
    /// The full exe path, if we may read it (not for a game running as admin or behind anti-cheat, P11).
    pub path: Option<String>,
    /// The exe file name (`StarCitizen.exe`), always known.
    pub name: String,
    /// Its window's title.
    pub title: String,
    /// Its window covers (almost) its whole screen: a game, most likely.
    pub fullscreen: bool,
}

/// Where we learn which program is in front.
pub trait ForegroundSource {
    /// What came to the front since the last call, oldest first. `None`: nothing in front (the lock screen, a UAC
    /// prompt, nothing focused).
    fn take_changes(&mut self) -> Vec<Option<Program>>;

    /// Whether it stopped working (said once). Then the host starts a new one, or stops.
    fn crashed(&mut self) -> bool;
}
