//! The GPU's use while On: the graphics card's 3D engines, the whole of it, ours and the game's, as
//! `tools/spy/gpu-spy.ps1` measures them from outside. Sampled every [`EVERY`] on a thread of its own: Windows'
//! performance counters take a few milliseconds to read, never on the engine's path. The session log's minute line gets
//! the averages and the worst.
//!
//! "The game": the last program in front that covers its screen or is the profile's game, other than us.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use windows_sys::Win32::System::Performance::{
    PDH_FMT_COUNTERVALUE_ITEM_W, PDH_FMT_DOUBLE, PDH_HCOUNTER, PDH_HQUERY, PDH_MORE_DATA,
    PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterArrayW,
    PdhOpenQueryW,
};

const EVERY: Duration = Duration::from_secs(5);
const COUNTER: &str = r"\GPU Engine(*engtype_3D)\Utilization Percentage";

#[derive(Debug, Default)]
struct Sums {
    samples: u32,
    whole: f64,
    ours: f64,
    game: f64,
    worst_whole: f64,
    worst_game: f64,
}

#[derive(Debug, Default)]
struct Inner {
    game: AtomicU32,
    sums: Mutex<Sums>,
}

/// Stops its thread when dropped (at once: the thread waits on a channel, not a sleep).
pub struct GpuWatch {
    inner: Arc<Inner>,
    stop: Option<Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl GpuWatch {
    pub fn start() -> Self {
        let inner = Arc::new(Inner::default());
        let (stop, stopped) = mpsc::channel::<()>();
        let shared = Arc::clone(&inner);
        let thread = thread::Builder::new()
            .name("gpu-watch".into())
            .spawn(move || {
                let Some(query) = Query::open() else {
                    crate::session_log::quiet("gpu watch: the GPU counters can't be read");
                    return;
                };
                let ours = std::process::id();
                while let Err(RecvTimeoutError::Timeout) = stopped.recv_timeout(EVERY) {
                    let Some(items) = query.sample() else {
                        continue;
                    };
                    let game = shared.game.load(Relaxed);
                    let (mut mine, mut theirs) = (0.0, 0.0);
                    // Per graphics chip (an integrated chip's engines aren't the card's): the busiest one, each
                    // clamped.
                    let mut chips: Vec<(String, f64)> = Vec::new();
                    for (pid, luid, value) in items {
                        match chips.iter_mut().find(|(l, _)| *l == luid) {
                            Some((_, sum)) => *sum += value,
                            None => chips.push((luid, value)),
                        }
                        if pid == Some(ours) {
                            mine += value;
                        } else if game != 0 && pid == Some(game) {
                            theirs += value;
                        }
                    }
                    let whole = chips.iter().map(|(_, v)| v.min(100.0)).fold(0.0, f64::max);
                    if let Ok(mut s) = shared.sums.lock() {
                        s.samples += 1;
                        s.whole += whole;
                        s.ours += mine;
                        s.game += theirs;
                        s.worst_whole = s.worst_whole.max(whole);
                        s.worst_game = s.worst_game.max(theirs);
                    }
                }
            })
            .ok();
        Self {
            inner,
            stop: Some(stop),
            thread,
        }
    }

    /// The program in front, when it's the game (full screen or the profile's): its GPU use is followed.
    pub fn set_game(&self, pid: u32) {
        if pid != std::process::id() {
            self.inner.game.store(pid, Relaxed);
        }
    }

    /// For the minute line: `GPU 3D 88 % (worst 95 %), ours 0.4 %, game 85 % (worst 93 %)`; None without samples.
    pub fn take_text(&self) -> Option<String> {
        let s = std::mem::take(&mut *self.inner.sums.lock().ok()?);
        if s.samples == 0 {
            return None;
        }
        let n = f64::from(s.samples);
        let game = if self.inner.game.load(Relaxed) == 0 {
            "no game seen in front".to_string()
        } else {
            format!("game {:.1} % (worst {:.1} %)", s.game / n, s.worst_game)
        };
        Some(format!(
            "GPU 3D {:.1} % (worst {:.1} %), ours {:.1} %, {game}",
            s.whole / n,
            s.worst_whole,
            s.ours / n
        ))
    }
}

impl Drop for GpuWatch {
    fn drop(&mut self) {
        drop(self.stop.take());
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

/// A PDH query on the 3D engines of every process.
struct Query {
    query: PDH_HQUERY,
    counter: PDH_HCOUNTER,
}

impl Query {
    fn open() -> Option<Self> {
        let path: Vec<u16> = COUNTER.encode_utf16().chain(Some(0)).collect();
        let (mut query, mut counter) = (std::ptr::null_mut(), std::ptr::null_mut());
        // SAFETY: out pointers to locals, a NUL-terminated path; the query closed on drop.
        unsafe {
            if PdhOpenQueryW(std::ptr::null(), 0, &mut query) != 0 {
                return None;
            }
            // Owned from here: closed on drop, also if adding the counter fails.
            let mut q = Self {
                query,
                counter: std::ptr::null_mut(),
            };
            if PdhAddEnglishCounterW(q.query, path.as_ptr(), 0, &mut counter) != 0 {
                return None;
            }
            q.counter = counter;
            // A rate: the first collection only sets the starting point.
            PdhCollectQueryData(q.query);
            Some(q)
        }
    }

    /// Each 3D engine's use since the last sample, with its process and its chip (from the instance name,
    /// `pid_1234_luid_…`).
    fn sample(&self) -> Option<Vec<(Option<u32>, String, f64)>> {
        // SAFETY: PDH's two-call pattern: the size asked first, then a buffer of that many bytes, aligned for the
        // items (u64 words) and read only within `count` items; the names point into that same buffer.
        unsafe {
            if PdhCollectQueryData(self.query) != 0 {
                return None;
            }
            let (mut size, mut count) = (0u32, 0u32);
            let status = PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                std::ptr::null_mut(),
            );
            if status != PDH_MORE_DATA {
                return None;
            }
            let mut buf = vec![0u64; (size as usize).div_ceil(8)];
            let items = buf.as_mut_ptr().cast::<PDH_FMT_COUNTERVALUE_ITEM_W>();
            if PdhGetFormattedCounterArrayW(
                self.counter,
                PDH_FMT_DOUBLE,
                &mut size,
                &mut count,
                items,
            ) != 0
            {
                return None;
            }
            let items = std::slice::from_raw_parts(items, count as usize);
            Some(
                items
                    .iter()
                    .filter(|i| i.FmtValue.CStatus == 0)
                    .map(|i| {
                        let name = wide(i.szName);
                        (
                            pid_of(&name),
                            luid_of(&name).to_string(),
                            i.FmtValue.Anonymous.doubleValue,
                        )
                    })
                    .collect(),
            )
        }
    }
}

impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: our own open query.
        unsafe { PdhCloseQuery(self.query) };
    }
}

/// A NUL-terminated UTF-16 string.
unsafe fn wide(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut len = 0;
    // SAFETY: the caller's string is NUL-terminated.
    unsafe {
        while *p.add(len) != 0 {
            len += 1;
        }
        String::from_utf16_lossy(std::slice::from_raw_parts(p, len))
    }
}

/// `pid_1234_luid_0x…_engtype_3D` → 1234.
fn pid_of(instance: &str) -> Option<u32> {
    let rest = instance.strip_prefix("pid_")?;
    rest.split('_').next()?.parse().ok()
}

/// `pid_1234_luid_0x00000000_0x0000D1E2_phys_0_…` → `0x00000000_0x0000D1E2`, the graphics chip; empty without one.
fn luid_of(instance: &str) -> &str {
    let Some((_, rest)) = instance.split_once("_luid_") else {
        return "";
    };
    rest.find("_phys_").map_or(rest, |end| &rest[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_process_comes_from_the_instance_name() {
        assert_eq!(
            pid_of("pid_10432_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D"),
            Some(10432)
        );
        assert_eq!(pid_of("_Total"), None);
        assert_eq!(
            luid_of("pid_10432_luid_0x00000000_0x0000D1E2_phys_0_eng_0_engtype_3D"),
            "0x00000000_0x0000D1E2"
        );
        assert_eq!(luid_of("_Total"), "");
    }

    #[test]
    fn reads_the_gpu_counters_on_this_pc() {
        let Some(query) = Query::open() else { return };
        std::thread::sleep(Duration::from_millis(200));
        let items = query.sample().expect("the counters read");
        assert!(!items.is_empty(), "every PC with a display has a 3D engine");
        assert!(items.iter().all(|(_, _, v)| *v >= 0.0));
    }
}
