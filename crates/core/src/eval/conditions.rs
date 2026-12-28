//! Conditions: whether they hold now (a zone has its own hysteresis, C3). An input that isn't there reads as
//! off, then the condition's own `not` applies (C5, C13): a device gone, a zone gone (a broken
//! condition). During a device's brief dropout (D15) its conditions keep their last value instead.

use super::prepare::Inputs;
use super::{Evaluator, Place};
use crate::condition::{Condition, Conditions, Reads, Test};

impl Evaluator {
    /// Whether these conditions hold now. An empty list holds.
    pub(super) fn holds(&mut self, when: &Conditions, place: Place, inputs: Inputs) -> bool {
        let (mut any, mut all) = (false, true);
        for (i, condition) in when.list.iter().enumerate() {
            let key = (place, i);
            let input = match &condition.input {
                Reads::Input(input) => Some(*input),
                Reads::Gone(_) => None,
            };
            let value = input.and_then(|input| inputs.get(&input));
            let test = match (condition.test, value) {
                (Test::ModeActive(m), _) => {
                    Some(self.modes.as_ref().is_some_and(|s| s.is_active(m)))
                }
                (test, Some(v)) => Condition::test_on(test, v),
                (_, None) => None,
            };
            let result = match test {
                Some(t) => {
                    let result = t != condition.not;
                    if result {
                        self.cond_held.insert(key);
                    } else {
                        self.cond_held.remove(&key);
                    }
                    result
                }
                // Briefly away (D15): its last value, as everything the device drives is frozen (C5).
                None if input.is_some_and(|i| self.frozen(i)) => self.cond_held.contains(&key),
                // Gone, or never there: off, then `not` (C5, C13).
                None => {
                    self.cond_held.remove(&key);
                    condition.not
                }
            };
            any |= result;
            all &= result;
        }
        if when.any && !when.list.is_empty() {
            any
        } else {
            all
        }
    }
}
