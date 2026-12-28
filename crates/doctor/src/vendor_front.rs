//! D25 (EDGE_CASES, DESIGN.md "The doctor" point 9, step 2): a device dropping while its maker's
//! program that restarts it (the brand entry's `RestartsDevice`: VPC_JOY_SETUP.exe saving or flashing) is in front, or
//! was up to [`MARGIN`] before, is the user's doing: it still shows gone and back, but isn't counted as a dropout.
//!
//! This is the record of when such a program was in front, kept as spans (not one "last seen"): while Off a dropout is
//! counted at the device's return, up to the grace after it left, and a program brought to the front meanwhile must
//! not excuse it. **It fails towards counting**: a span still open is closed when nothing is in front (the lock
//! screen, a UAC prompt) and when the watcher feeding it stops; no record at all counts the dropout.

use std::collections::VecDeque;
use std::time::{Duration, Instant};

use sidestick_core::brand::Brand;

/// How long after the program left the front a dropout is still its.
pub const MARGIN: Duration = Duration::from_secs(3);

/// The spans kept: the last few are all a dropout ever looks at (the grace, 9 s, at most).
const KEPT: usize = 16;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    brand: Brand,
    from: Instant,
    /// None: still in front.
    to: Option<Instant>,
}

/// Why a dropout was or wasn't counted, for the session log.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Excuse {
    /// The program was in front when the device left: not counted.
    InFront,
    /// It had left the front this long before, within [`MARGIN`]: not counted.
    LeftBefore(Duration),
    /// Counted: it wasn't in front then. `last_left`: how long before it had last left the front, if it had (the gap,
    /// logged to tune the margin).
    Counted { last_left: Option<Duration> },
}

impl Excuse {
    pub fn counts(self) -> bool {
        matches!(self, Excuse::Counted { .. })
    }
}

/// When each brand's restarting program was in front.
#[derive(Debug, Default)]
pub struct FrontHistory {
    spans: VecDeque<Span>,
}

impl FrontHistory {
    /// The front changed at `at`: now that brand's restarting program, or anything else (`None`). True: that program
    /// just came to the front (another of its own windows coming up isn't new).
    pub fn front(&mut self, brand: Option<Brand>, at: Instant) -> bool {
        if let Some(open) = self.spans.back_mut().filter(|s| s.to.is_none()) {
            if Some(open.brand) == brand {
                return false;
            }
            open.to = Some(at);
        }
        if let Some(brand) = brand {
            self.spans.push_back(Span {
                brand,
                from: at,
                to: None,
            });
            while self.spans.len() > KEPT {
                self.spans.pop_front();
            }
            return true;
        }
        false
    }

    /// The watcher stopped (a crash, a restart): what was in front is no longer known, so nothing is.
    pub fn lost(&mut self, at: Instant) {
        let _ = self.front(None, at);
    }

    /// A device of that brand left at `left`: was its maker's program in front then, or just before?
    pub fn excuse(&self, brand: Brand, left: Instant) -> Excuse {
        let latest = (self.spans.iter().rev()).find(|s| s.brand == brand && s.from <= left);
        match latest {
            None => Excuse::Counted { last_left: None },
            Some(s) => match s.to {
                None => Excuse::InFront,
                Some(to) if to >= left => Excuse::InFront,
                Some(to) => {
                    let gap = left - to;
                    if gap <= MARGIN {
                        Excuse::LeftBefore(gap)
                    } else {
                        Excuse::Counted {
                            last_left: Some(gap),
                        }
                    }
                }
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(s: f64) -> Duration {
        Duration::from_secs_f64(s)
    }

    /// VPC_JOY_SETUP in front from t+1 s to t+10 s, then another window.
    fn saved() -> (FrontHistory, Instant) {
        let t = Instant::now();
        let mut h = FrontHistory::default();
        h.front(Some(Brand::Virpil), t + secs(1.0));
        h.front(None, t + secs(10.0));
        (h, t)
    }

    #[test]
    fn a_drop_while_in_front_is_not_counted() {
        let (h, t) = saved();
        assert_eq!(h.excuse(Brand::Virpil, t + secs(5.0)), Excuse::InFront);
    }

    #[test]
    fn the_margin_is_three_seconds_after_it_left() {
        let (h, t) = saved();
        let within = h.excuse(Brand::Virpil, t + secs(12.9));
        assert!(
            matches!(within, Excuse::LeftBefore(g) if g < MARGIN),
            "{within:?}"
        );
        let past = h.excuse(Brand::Virpil, t + secs(13.1));
        assert!(past.counts(), "{past:?}");
        assert!(matches!(past, Excuse::Counted { last_left: Some(g) } if g > MARGIN));
    }

    #[test]
    fn brought_to_the_front_after_the_drop_counts() {
        // Off: a cable pulled at t+0.5 s, VPC opened at t+1 s, the device back (and counted) later.
        let (h, t) = saved();
        assert_eq!(
            h.excuse(Brand::Virpil, t + secs(0.5)),
            Excuse::Counted { last_left: None }
        );
    }

    #[test]
    fn another_makers_device_counts() {
        let (h, t) = saved();
        assert!(h.excuse(Brand::Vkb, t + secs(5.0)).counts());
    }

    #[test]
    fn nothing_recorded_counts() {
        let h = FrontHistory::default();
        assert!(h.excuse(Brand::Virpil, Instant::now()).counts());
    }

    #[test]
    fn a_lost_watcher_closes_the_span() {
        let t = Instant::now();
        let mut h = FrontHistory::default();
        h.front(Some(Brand::Virpil), t);
        h.lost(t + secs(1.0));
        assert!(
            h.excuse(Brand::Virpil, t + secs(60.0)).counts(),
            "not open for good"
        );
    }

    #[test]
    fn the_same_program_again_keeps_its_span() {
        let t = Instant::now();
        let mut h = FrontHistory::default();
        assert!(h.front(Some(Brand::Virpil), t), "came to the front");
        assert!(
            !h.front(Some(Brand::Virpil), t + secs(2.0)),
            "another of its windows"
        );
        h.front(None, t + secs(4.0));
        assert_eq!(h.spans.len(), 1);
        assert_eq!(h.excuse(Brand::Virpil, t + secs(3.0)), Excuse::InFront);
    }

    #[test]
    fn only_the_last_few_spans_are_kept() {
        let t = Instant::now();
        let mut h = FrontHistory::default();
        for i in 0..40 {
            h.front(Some(Brand::Virpil), t + secs(f64::from(i)));
            h.front(None, t + secs(f64::from(i) + 0.5));
        }
        assert_eq!(h.spans.len(), KEPT);
    }
}
