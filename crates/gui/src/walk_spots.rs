//! Where a walk's steps point this frame (DESIGN.md "Each editor's help"), recorded by the screen that holds the walk
//! while it draws: a spot per step, the whole screen as the fallback (so a walk always shows), and its "?" clicked.

use eframe::egui::Rect;

/// One screen's walk spots, cleared each frame by the screen before it draws.
#[derive(Debug, Default, Clone)]
pub struct WalkSpots {
    spots: [Option<Rect>; 4],
    whole: Option<Rect>,
    again: bool,
}

impl WalkSpots {
    /// A new frame: the spots drawn again (a "?" clicked stays until taken).
    pub fn clear(&mut self) {
        self.spots = [None; 4];
        self.whole = None;
    }

    /// `step`'s spot takes in `r` too (a step on several parts: their union).
    pub fn mark(&mut self, step: usize, r: Rect) {
        if let Some(s) = self.spots.get_mut(step) {
            *s = Some(s.map_or(r, |s| s.union(r)));
        }
    }

    /// The whole screen: any step with no spot of its own.
    pub fn whole(&mut self, r: Rect) {
        self.whole = Some(r);
    }

    /// `step`'s spot this frame, else the whole screen.
    pub fn at(&self, step: usize) -> Option<Rect> {
        self.spots.get(step).copied().flatten().or(self.whole)
    }

    /// Its "?" clicked: the walk again.
    pub fn ask_again(&mut self) {
        self.again = true;
    }

    /// Its "?" was clicked since last asked.
    pub fn take_again(&mut self) -> bool {
        std::mem::take(&mut self.again)
    }
}
