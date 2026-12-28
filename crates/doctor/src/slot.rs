//! One probe of a kind at a time (DESIGN.md "The doctor", "A wait that keeps coming becomes a finding", watched all
//! session): a probe runs on a worker thread of its own, and whoever asks waits for its answer only until a time limit.
//! Past it the probe "didn't answer"; it keeps running, and nobody starts another of its kind on top of it (a hung
//! driver call can't be cut short): the next ask waits on the same one, and its late answer, when it comes, ends the wait.
//! Shared by every caller in the process (the launch, the watchers, the CLI): a slot is a `static`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::time::Instant;

/// A probe's answer, and when that probe started: an answer from before this ask was a hung one's, late.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer<T> {
    pub value: T,
    pub started: Instant,
}

enum State<T> {
    Idle,
    Running { started: Instant },
    Done(Answer<T>),
}

/// A kind of probe: at most one of it running in the process.
pub struct Slot<T> {
    name: &'static str,
    state: Mutex<State<T>>,
    landed: Condvar,
    /// A probe of this kind runs, or its answer waits to be taken: read without a lock (the engine's loop asks it).
    running: AtomicBool,
}

impl<T: Send + 'static> Slot<T> {
    pub const fn new(name: &'static str) -> Self {
        Self {
            name,
            state: Mutex::new(State::Idle),
            landed: Condvar::new(),
            running: AtomicBool::new(false),
        }
    }

    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Starts `work` on a worker thread, unless one runs already or an answer waits to be taken. Whether it started.
    pub fn start(&'static self, work: impl FnOnce() -> T + Send + 'static) -> bool {
        let mut state = self.lock();
        if !matches!(*state, State::Idle) {
            return false;
        }
        let started = Instant::now();
        *state = State::Running { started };
        self.running.store(true, Ordering::Relaxed);
        drop(state);
        let spawned = std::thread::Builder::new()
            .name(format!("doctor ({})", self.name))
            .spawn(move || {
                // A panic in `work` lets the slot go too: another probe may start.
                let guard = Release(self);
                let value = work();
                std::mem::forget(guard);
                // Still busy until taken: a late answer brings one more ask.
                *self.lock() = State::Done(Answer { value, started });
                self.landed.notify_all();
            });
        if spawned.is_err() {
            *self.lock() = State::Idle;
            self.running.store(false, Ordering::Relaxed);
            return false;
        }
        true
    }

    /// Its answer if one is in (taken: the next ask starts a new probe), without waiting.
    pub fn take(&self) -> Option<Answer<T>> {
        let mut state = self.lock();
        self.take_done(&mut state)
    }

    fn take_done(&self, state: &mut State<T>) -> Option<Answer<T>> {
        match std::mem::replace(state, State::Idle) {
            State::Done(answer) => {
                self.running.store(false, Ordering::Relaxed);
                Some(answer)
            }
            other => {
                *state = other;
                None
            }
        }
    }

    /// Waits for its answer until `until`. None: none in by then (still running, or nothing started).
    pub fn wait(&self, until: Instant) -> Option<Answer<T>> {
        let mut state = self.lock();
        loop {
            if let Some(answer) = self.take_done(&mut state) {
                return Some(answer);
            }
            let now = Instant::now();
            if matches!(*state, State::Idle) || now >= until {
                return None;
            }
            state = self
                .landed
                .wait_timeout(state, until - now)
                .map_or_else(|e| e.into_inner().0, |(g, _)| g);
        }
    }

    /// Starts `work` unless one of its kind runs, then waits for an answer until `until`.
    pub fn ask(
        &'static self,
        until: Instant,
        work: impl FnOnce() -> T + Send + 'static,
    ) -> Option<Answer<T>> {
        self.start(work);
        self.wait(until)
    }

    /// A probe of this kind runs, or its answer waits to be taken (one more ask is due). No lock: safe from the engine's
    /// loop.
    pub fn busy(&self) -> bool {
        self.running.load(Ordering::Relaxed)
    }

    /// Since when the running probe runs, if one does.
    pub fn running_since(&self) -> Option<Instant> {
        match *self.lock() {
            State::Running { started } => Some(started),
            _ => None,
        }
    }
}

/// A worker that panicked lets its slot go.
struct Release<T: Send + 'static>(&'static Slot<T>);

impl<T: Send + 'static> Drop for Release<T> {
    fn drop(&mut self) {
        *self.0.lock() = State::Idle;
        self.0.running.store(false, Ordering::Relaxed);
        self.0.landed.notify_all();
    }
}

impl<T> std::fmt::Debug for Slot<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Slot")
            .field("name", &self.name)
            .field("running", &self.running.load(Ordering::Relaxed))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;
    use std::time::Duration;

    use super::*;

    fn slot() -> &'static Slot<u32> {
        Box::leak(Box::new(Slot::new("test")))
    }

    fn soon(ms: u64) -> Instant {
        Instant::now() + Duration::from_millis(ms)
    }

    #[test]
    fn an_answer_in_time_comes_back_and_frees_the_slot() {
        let s = slot();
        let asked = Instant::now();
        let a = s.ask(soon(2000), || 7).unwrap();
        assert_eq!(a.value, 7);
        assert!(a.started >= asked);
        assert!(!s.busy());
        assert_eq!(s.ask(soon(2000), || 8).unwrap().value, 8, "a new one");
    }

    #[test]
    fn a_hung_probe_is_not_started_again_and_its_late_answer_ends_the_wait() {
        let s = slot();
        let (release, held) = mpsc::channel::<()>();
        let starts = std::sync::Arc::new(std::sync::atomic::AtomicU32::new(0));
        let n = std::sync::Arc::clone(&starts);
        let first = Instant::now();
        assert!(
            s.ask(soon(50), move || {
                n.fetch_add(1, Ordering::Relaxed);
                held.recv().ok();
                1
            })
            .is_none(),
            "past its limit: no answer"
        );
        assert!(s.busy(), "still running");
        // The next ask doesn't start another: it waits on the same one.
        let n = std::sync::Arc::clone(&starts);
        assert!(
            s.ask(soon(50), move || {
                n.fetch_add(1, Ordering::Relaxed);
                2
            })
            .is_none()
        );
        assert_eq!(starts.load(Ordering::Relaxed), 1, "one at a time");
        // It answers, late: the next ask gets that answer, its start before this ask.
        release.send(()).unwrap();
        let asked = Instant::now();
        let late = s.ask(soon(2000), || 3).unwrap();
        assert_eq!(late.value, 1);
        assert!(
            late.started < asked && late.started >= first,
            "a late answer"
        );
        assert_eq!(
            s.ask(soon(2000), || 4).unwrap().value,
            4,
            "then a fresh one"
        );
    }

    #[test]
    fn a_probe_that_panics_frees_its_slot() {
        let s = slot();
        assert!(s.ask(soon(2000), || panic!("probe")).is_none());
        assert!(!s.busy());
        assert_eq!(s.ask(soon(2000), || 5).unwrap().value, 5);
    }

    #[test]
    fn an_answer_waiting_is_taken_without_waiting() {
        let s = slot();
        assert!(s.start(|| 9));
        assert!(!s.start(|| 10), "one at a time");
        while s.running_since().is_some() {
            std::thread::yield_now();
        }
        assert!(s.busy(), "its answer waits: still busy");
        let a = s.wait(soon(2000)).unwrap();
        assert_eq!(a.value, 9);
        assert!(s.take().is_none(), "taken");
        assert!(s.wait(soon(10)).is_none(), "nothing started: no wait");
    }
}
