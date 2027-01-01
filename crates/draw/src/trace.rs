//! A graph's memory (DESIGN.md "The Screen action", point 11): a value's last 30 seconds, one number a column. Kept by whoever draws the
//! key, on its own clock: the engine says what a number is now, never what it was.

use std::collections::VecDeque;
use std::sync::Arc;
use std::time::Duration;

use sidestick_core::screen::{Face, GRAPH, ScreenShow, Source, ValueLook};

/// As many as the graph has pixels across.
pub const COLUMNS: usize = 66;

/// What a graph draws: its columns, the last one now. None in one: its value was away.
pub type Columns = Arc<[Option<i64>]>;

#[derive(Debug, Clone, Default)]
pub struct Trace {
    columns: VecDeque<Option<i64>>,
    /// The last one's place in time, in columns.
    last: u128,
    /// What it's of, and in which last digit: another starts another graph. Never its words, they can change or be another's too.
    of: Option<(Source, u8)>,
}

impl Trace {
    fn column(now: Duration) -> u128 {
        now.as_nanos() * COLUMNS as u128 / GRAPH.as_nanos()
    }

    /// What `show` says at `now`, from a clock that only goes on. Anything but a graph empties it.
    pub fn hear(&mut self, show: Option<&ScreenShow>, now: Duration) {
        let Some(Face::Value {
            source,
            number,
            decimals,
            look: ValueLook::Graph,
            ..
        }) = show.map(|s| &s.face)
        else {
            if self.of.is_some() {
                *self = Self::default();
            }
            return;
        };
        let of = Some((*source, *decimals));
        let column = Self::column(now);
        if self.of != of {
            *self = Self {
                columns: VecDeque::new(),
                last: column,
                of,
            };
        }
        // Nothing said since: it stayed where it was.
        let missed = column.saturating_sub(self.last).min(COLUMNS as u128);
        let was = self.columns.back().copied().flatten();
        for _ in 0..missed {
            self.columns.push_back(was);
        }
        match self.columns.back_mut() {
            Some(last) => *last = *number,
            None => self.columns.push_back(*number),
        }
        while self.columns.len() > COLUMNS {
            self.columns.pop_front();
        }
        self.last = self.last.max(column);
    }

    /// Its columns now. None: no graph.
    pub fn columns(&self) -> Option<Columns> {
        self.of.as_ref()?;
        Some(self.columns.iter().copied().collect())
    }

    /// When it moves on by itself, if nothing changes before. None: a flat line all across, it would look the same.
    pub fn wake(&self, now: Duration) -> Option<Duration> {
        self.of.as_ref()?;
        let first = self.columns.front();
        if self.columns.len() == COLUMNS && self.columns.iter().all(|c| Some(c) == first) {
            return None;
        }
        let next = (self.last + 1) * GRAPH.as_nanos();
        let next = next.div_ceil(COLUMNS as u128);
        Some(Duration::from_nanos(u64::try_from(next).unwrap_or(u64::MAX)).max(now))
    }
}

#[cfg(test)]
mod tests {
    use sidestick_core::input::{Axis, Control, DeviceId, InputRef};
    use sidestick_core::modifier::ModifierKind;
    use sidestick_core::profile::ModeId;
    use sidestick_core::screen::Scale;

    use super::*;

    const X: InputRef = InputRef {
        device: DeviceId::ZONES,
        control: Control::Axis(Axis::X),
    };

    fn show(name: &str, number: Option<i64>, look: ValueLook) -> ScreenShow {
        ScreenShow {
            face: Face::Value {
                source: Source::Input(X),
                name: name.into(),
                unit: "ft".into(),
                number,
                plus: false,
                decimals: 0,
                widest: (0, 100),
                look,
                scale: Scale::of((0, 100)),
                marks: Arc::default(),
            },
            background: None,
            stays: None,
        }
    }

    fn alt(number: i64) -> ScreenShow {
        show("Altitude", Some(number), ValueLook::Graph)
    }

    fn s(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    fn columns(t: &Trace) -> Vec<Option<i64>> {
        t.columns().unwrap().to_vec()
    }

    /// It grows from now, holds 30 seconds, and a value that says nothing stayed where it was.
    #[test]
    fn it_remembers_thirty_seconds() {
        let mut t = Trace::default();
        t.hear(Some(&alt(10)), s(100));
        assert_eq!(columns(&t), [Some(10)]);
        // Several in one column: the last one.
        t.hear(Some(&alt(20)), s(100) + Duration::from_millis(1));
        assert_eq!(columns(&t), [Some(20)]);
        t.hear(Some(&alt(50)), s(115));
        let half = columns(&t);
        assert_eq!(half.len(), 34);
        assert!(half[..33].iter().all(|c| *c == Some(20)) && half[33] == Some(50));
        t.hear(Some(&alt(50)), s(1000));
        assert_eq!(columns(&t), [Some(50); COLUMNS]);
        // Away: a hole.
        t.hear(Some(&show("Altitude", None, ValueLook::Graph)), s(1015));
        assert_eq!(columns(&t)[COLUMNS - 1], None);
        t.hear(Some(&alt(50)), s(1020));
        assert!(columns(&t)[COLUMNS - 5].is_none());
    }

    /// It asks to be drawn again as time goes by, until it's a flat line.
    #[test]
    fn it_wakes_while_it_moves() {
        let mut t = Trace::default();
        assert_eq!(t.wake(s(0)), None, "no graph");
        t.hear(Some(&alt(10)), s(10));
        let (mut now, mut wakes) = (s(10), 0);
        while let Some(at) = t.wake(now) {
            assert!(at > now && at - now < Duration::from_millis(460), "{at:?}");
            let was = columns(&t);
            now = at;
            t.hear(Some(&alt(10)), now);
            assert_ne!(columns(&t), was, "each time for something");
            wakes += 1;
        }
        assert_eq!(wakes, COLUMNS - 1);
        // One jump: till it's gone at the other end.
        t.hear(Some(&alt(90)), now);
        assert!(t.wake(now).is_some());
        t.hear(Some(&alt(90)), now + s(31));
        assert_eq!(t.wake(now + s(31)), None);
    }

    /// Its words are no part of it: a unit that loses its "s" at exactly 1, a name typed meanwhile. Two values of one name are two graphs,
    /// each mode's trim too.
    #[test]
    fn a_graph_is_its_values_not_its_words() {
        let of = |source, name: &str, unit: &str, number| {
            let mut s = show(name, Some(number), ValueLook::Graph);
            if let Face::Value {
                source: is,
                unit: u,
                ..
            } = &mut s.face
            {
                (*is, *u) = (source, unit.into());
            }
            s
        };
        let mut t = Trace::default();
        let flaps = Source::Input(X);
        t.hear(Some(&of(flaps, "Flaps", "notches", 2)), s(10));
        t.hear(Some(&of(flaps, "Flaps", "notch", 1)), s(20));
        t.hear(Some(&of(flaps, "My flaps", "notches", 0)), s(30));
        let all = columns(&t);
        assert!(all.len() > 40 && all[0] == Some(2) && all.last() == Some(&Some(0)));
        let trim = |mode| Source::Made(ModeId(mode), X, Some(ModifierKind::Trim));
        for source in [trim(0), trim(1), Source::Made(ModeId(1), X, None), flaps] {
            t.hear(Some(&of(source, "Trim", "%", 7)), s(40));
            assert_eq!(columns(&t), [Some(7)], "{source:?}");
            t.hear(Some(&of(source, "Trim", "%", 7)), s(41));
        }
    }

    /// Another value, or another look and back: a graph of its own.
    #[test]
    fn another_value_starts_another_graph() {
        let mut t = Trace::default();
        t.hear(Some(&alt(10)), s(10));
        t.hear(Some(&alt(20)), s(20));
        let mut speed = show("Speed", Some(5), ValueLook::Graph);
        if let Face::Value { source, .. } = &mut speed.face {
            *source = Source::Made(ModeId::DEFAULT, X, None);
        }
        t.hear(Some(&speed), s(21));
        assert_eq!(columns(&t), [Some(5)]);
        for other in [None, Some(&show("Speed", Some(5), ValueLook::Bar))] {
            t.hear(other, s(22));
            assert_eq!((t.columns(), t.wake(s(22))), (None, None));
        }
    }
}
