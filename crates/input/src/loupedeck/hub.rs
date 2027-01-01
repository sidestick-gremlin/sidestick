//! Who holds each Loupedeck's port (EDGE_CASES D36): a serial port opens once, while press to find, the engine and the
//! checkup each open their devices themselves. So one thread per device holds it for the whole process, turns what it
//! says into a [`Snapshot`] and draws its keys; each place opens a [`Reader`] on that.
//!
//! The device map's backdoor says which ones to hold ([`hold`]): every bound one not ignored, On or Off. A reader opened
//! with none held (a command of the CLI) holds its own for as long as it lives.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

use sidestick_core::brightness::Level;
use sidestick_core::led::{Color, LoupedeckLed};
use sidestick_draw::KeyLight;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Threading::{
    CREATE_WAITABLE_TIMER_HIGH_RESOLUTION, CreateWaitableTimerExW, INFINITE, SetWaitableTimer,
    TIMER_ALL_ACCESS, WaitForMultipleObjects, WaitForSingleObject,
};
use windows::core::PCWSTR;

use super::keys::{KeyLights, Keys, Panel};
use super::pad::{HEIGHT, KEY_SIDE, Pad, STRIP_LEFT, WIDTH, key_corner, key_number};
use super::port::{Lost, OpenError, Port, TRY_EVERY};
use super::strips::Strips;
use super::{bar, draw, wire};
use crate::directinput::WakeEvent;
use crate::{DeviceInfo, InputDevice, InputError, Snapshot};

pub use super::port::list;

/// How long the device has to answer a handshake, and how many are tried before leaving it for a while.
const ANSWER: Duration = Duration::from_millis(500);
const TRIES: u8 = 3;
/// A reader opened with none held, and [`settle`]: how long the first handshake may take.
pub const FIRST: Duration = Duration::from_secs(2);
/// Plugged in, the device answers before its boot is over, and the boot then lights the button printed 0 in green.
/// So every round button's color is sent again this often, this many times, after a connection.
const REPAINT_EVERY: Duration = Duration::from_secs(1);
const REPAINTS: u32 = 10;

/// Where a device's port is at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Link {
    /// Its first try isn't over.
    Starting,
    Connected,
    /// Another program has the port.
    Busy,
    /// Unplugged, or not answering.
    Away,
}

#[derive(Debug)]
struct State {
    link: Link,
    now: Snapshot,
    readers: Vec<Weak<WakeEvent>>,
    /// The round buttons' colors, the keys' and their parts' set ([`Lights`]), while connected. None: dark.
    lights: Looks,
    /// What its screens show ([`show`]), kept while it's away.
    panel: Arc<Panel>,
}

type Looks = [Option<Color>; LoupedeckLed::COUNT];
const UNLIT: Looks = [None; LoupedeckLed::COUNT];

#[derive(Debug)]
struct Shared {
    info: DeviceInfo,
    state: Mutex<State>,
    stop: AtomicBool,
    /// Wakes the thread to stop.
    wake: WakeEvent,
    /// The thread ended (a panic, when nobody asked).
    ended: AtomicBool,
}

/// A device held: its thread runs until the last one holding it lets go.
#[derive(Debug)]
struct Deck(Arc<Shared>);

impl Drop for Deck {
    fn drop(&mut self) {
        self.0.stop.store(true, Ordering::Relaxed);
        self.0.wake.set();
    }
}

static DECKS: Mutex<BTreeMap<String, Weak<Deck>>> = Mutex::new(BTreeMap::new());
/// The ones the device map asked for.
static HELD: Mutex<Vec<Arc<Deck>>> = Mutex::new(Vec::new());
/// Counts the connections made and lost, for the device map to tell everybody.
static CHANGES: AtomicU64 = AtomicU64::new(0);
/// The threads running: [`let_go_all`] waits for them.
static THREADS: AtomicU64 = AtomicU64::new(0);
/// The app is ending: none is started again.
static CLOSING: AtomicBool = AtomicBool::new(false);
/// The app is on its way out: the screens black, the inputs still read ([`go_dark`]).
static DARK: AtomicBool = AtomicBool::new(false);
/// The screens' brightness, 1 to 10 ([`set_brightness`]).
static BRIGHTNESS: AtomicU8 = AtomicU8::new(wire::FULL);
/// What went by since [`take_counts`]: the messages read, the pictures sent (keys and bars).
static READ: AtomicU64 = AtomicU64::new(0);
static DRAWN: AtomicU64 = AtomicU64::new(0);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The device's deck. True: its thread was just started and is trying the port at once (not after a crash: it waits
/// first, and nobody waits for it).
fn deck(info: &DeviceInfo) -> Result<(Arc<Deck>, bool), InputError> {
    if CLOSING.load(Ordering::Relaxed) {
        return Err(InputError::Disconnected);
    }
    let mut decks = lock(&DECKS);
    let mut crashed = false;
    if let Some(d) = decks.get(&info.instance).and_then(Weak::upgrade) {
        if !d.0.ended.load(Ordering::Relaxed) {
            return Ok((d, false));
        }
        crashed = true;
    }
    let shared = Arc::new(Shared {
        info: info.clone(),
        state: Mutex::new(State {
            link: Link::Starting,
            now: Pad::default().snapshot(),
            readers: Vec::new(),
            lights: UNLIT,
            panel: Arc::default(),
        }),
        stop: AtomicBool::new(false),
        wake: WakeEvent::new()?,
        ended: AtomicBool::new(false),
    });
    let theirs = Arc::clone(&shared);
    THREADS.fetch_add(1, Ordering::Relaxed);
    std::thread::Builder::new()
        .name("loupedeck".into())
        .spawn(move || {
            let end = Ended(&theirs);
            // After a crash, not again at once.
            if crashed {
                nap(&theirs, Duration::from_secs(5));
            }
            hold_port(&theirs);
            drop(end);
        })
        .map_err(|e| {
            THREADS.fetch_sub(1, Ordering::Relaxed);
            InputError::Backend(format!("the Loupedeck's thread: {e}"))
        })?;
    let d = Arc::new(Deck(shared));
    decks.retain(|_, d| d.strong_count() > 0);
    decks.insert(info.instance.clone(), Arc::downgrade(&d));
    Ok((d, !crashed))
}

/// Says the thread is over however it ended: its readers see the device gone.
struct Ended<'a>(&'a Shared);

impl Drop for Ended<'_> {
    fn drop(&mut self) {
        self.0.ended.store(true, Ordering::Relaxed);
        self.0.set_link(Link::Away);
        THREADS.fetch_sub(1, Ordering::Relaxed);
    }
}

/// Holds these devices from now on, plugged in or not, and lets go of the others.
pub fn hold<'a>(devices: impl Iterator<Item = &'a DeviceInfo>) {
    let now: Vec<Arc<Deck>> = devices.filter_map(|d| Some(deck(d).ok()?.0)).collect();
    // The ones let go stop as the old list drops, outside the lock.
    let _old = std::mem::replace(&mut *lock(&HELD), now);
}

/// Waits for the first try of each one held (at most [`FIRST`]). Off the engine's thread.
pub fn settle() {
    let start = Instant::now();
    let starting = || (lock(&HELD).iter()).any(|d| lock(&d.0.state).link == Link::Starting);
    while starting() && start.elapsed() < FIRST {
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// How many times a device connected or went: a new number, something to tell.
pub fn changes() -> u64 {
    CHANGES.load(Ordering::Relaxed)
}

/// Where each one held is at, for the session log.
pub fn links() -> Vec<(String, &'static str)> {
    (lock(&HELD).iter())
        .map(|d| {
            let link = match lock(&d.0.state).link {
                Link::Starting => "connecting",
                Link::Connected => "connected",
                Link::Busy => "held by another program",
                Link::Away => "not there",
            };
            (d.0.info.name.clone(), link)
        })
        .collect()
}

/// The ones held and connected, by their instance.
pub fn connected() -> Vec<String> {
    (lock(&HELD).iter())
        .filter(|d| lock(&d.0.state).link == Link::Connected)
        .map(|d| d.0.info.instance.clone())
        .collect()
}

/// Whether another program holds this device's port.
pub fn busy(instance: &str) -> bool {
    (lock(&DECKS).get(instance).and_then(Weak::upgrade))
        .is_some_and(|d| lock(&d.0.state).link == Link::Busy)
}

/// The messages read and the pictures sent since the last call; none with no Loupedeck held.
pub fn take_counts() -> Option<(u64, u64)> {
    let counts = (
        READ.swap(0, Ordering::Relaxed),
        DRAWN.swap(0, Ordering::Relaxed),
    );
    (THREADS.load(Ordering::Relaxed) > 0).then_some(counts)
}

/// The window closed: every screen goes black at once, while the engine takes its time to stop (up to a second).
pub fn go_dark() {
    DARK.store(true, Ordering::Relaxed);
    for d in lock(&DECKS).values().filter_map(Weak::upgrade) {
        d.0.wake.set();
    }
}

/// Every screen at this brightness from now on, one plugged in later too (DESIGN.md "Brightness"). Never waits. The round
/// buttons don't follow it by themselves (seen on the device): their colors come scaled.
pub fn set_brightness(level: Level) {
    if BRIGHTNESS.swap(level.get(), Ordering::Relaxed) != level.get() {
        for d in lock(&DECKS).values().filter_map(Weak::upgrade) {
            d.0.wake.set();
        }
    }
}

/// Every device looks again at what its screens should show: a user's own picture is there, or gone.
pub fn look_again() {
    for d in lock(&DECKS).values().filter_map(Weak::upgrade) {
        d.0.wake.set();
    }
}

/// What this device's screens show from now on, plugged in or not (a cable pulled and back: they come back with it). Never waits:
/// its thread draws. False: no such device held.
pub fn show(instance: &str, panel: Panel) -> bool {
    let Some(deck) = lock(&DECKS).get(instance).and_then(Weak::upgrade) else {
        return false;
    };
    lock(&deck.0.state).panel = Arc::new(panel);
    deck.0.wake.set();
    true
}

/// The app ends: every device let go, its screen cleared (at most 2 s).
pub fn let_go_all() {
    CLOSING.store(true, Ordering::Relaxed);
    if THREADS.load(Ordering::Relaxed) == 0 {
        return;
    }
    let decks: Vec<_> = (lock(&DECKS).values().filter_map(Weak::upgrade)).collect();
    for d in &decks {
        d.0.stop.store(true, Ordering::Relaxed);
        d.0.wake.set();
    }
    let start = Instant::now();
    while THREADS.load(Ordering::Relaxed) > 0 && start.elapsed() < Duration::from_secs(2) {
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// A connected device's lights: its round buttons and its touch keys. Setting them never waits: its thread sends them. They're forgotten
/// when the device goes.
#[derive(Debug)]
pub struct Lights(Weak<Deck>);

impl Lights {
    /// None: not held, or not connected.
    pub fn of(instance: &str) -> Option<Lights> {
        let deck = lock(&DECKS).get(instance)?.clone();
        let connected = lock(&deck.upgrade()?.0.state).link == Link::Connected;
        connected.then_some(Lights(deck))
    }

    /// These lights set, the others as they are (a None: dark). False: the device is gone.
    pub fn set(&self, changes: impl IntoIterator<Item = (LoupedeckLed, Option<Color>)>) -> bool {
        let Some(deck) = self.0.upgrade() else {
            return false;
        };
        let mut state = lock(&deck.0.state);
        if state.link != Link::Connected {
            return false;
        }
        for (led, color) in changes {
            if let Some(i) = led.index() {
                state.lights[i] = color;
            }
        }
        drop(state);
        deck.0.wake.set();
        true
    }
}

/// After a crash (the port free again): the screen cleared and the buttons back to their own blue. Nothing when
/// something holds the port: its session's start clears them.
pub fn hand_back(instance: &str) -> bool {
    let Ok(mut port) = Port::open(instance) else {
        return false;
    };
    // It keeps its brightness when a program lets go: full, or it stays dim with nothing to raise it.
    let _ = port.send(&wire::brightness(1, wire::FULL));
    let sent = port.send(wire::CLOSE).is_ok();
    std::thread::sleep(Duration::from_millis(50));
    sent
}

/// An open device, as the engine or press to find reads it: they each have their own.
#[derive(Debug)]
pub struct Reader {
    deck: Arc<Deck>,
    event: Arc<WakeEvent>,
}

impl Reader {
    pub fn open(info: &DeviceInfo) -> Result<Reader, InputError> {
        let (deck, new) = deck(info)?;
        let event = Arc::new(WakeEvent::new()?);
        lock(&deck.0.state).readers.push(Arc::downgrade(&event));
        let start = Instant::now();
        loop {
            match lock(&deck.0.state).link {
                Link::Connected => break,
                // Held already: whoever holds it waits, never the engine.
                Link::Starting if new && start.elapsed() < FIRST => {}
                Link::Busy => {
                    return Err(InputError::Backend(format!(
                        "another program is using the {}",
                        info.name
                    )));
                }
                Link::Starting | Link::Away => return Err(InputError::Disconnected),
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        Ok(Reader { deck, event })
    }

    pub(crate) fn event(&self) -> HANDLE {
        self.event.handle()
    }
}

impl InputDevice for Reader {
    fn info(&self) -> &DeviceInfo {
        &self.deck.0.info
    }

    fn poll(&mut self) -> Result<Snapshot, InputError> {
        let state = lock(&self.deck.0.state);
        match state.link {
            Link::Connected => Ok(state.now.clone()),
            _ => Err(InputError::Disconnected),
        }
    }
}

impl Shared {
    fn stopping(&self) -> bool {
        self.stop.load(Ordering::Relaxed)
    }

    /// What its lights and its screens are to show.
    fn wanted(&self) -> (Looks, Arc<Panel>) {
        let state = lock(&self.state);
        (state.lights, Arc::clone(&state.panel))
    }

    fn set_link(&self, link: Link) {
        let mut state = lock(&self.state);
        if state.link != link {
            state.link = link;
            CHANGES.fetch_add(1, Ordering::Relaxed);
            wake_readers(&mut state);
        }
    }

    fn publish(&self, now: Snapshot) {
        let mut state = lock(&self.state);
        if state.now != now {
            state.now = now;
            wake_readers(&mut state);
        }
    }
}

fn wake_readers(state: &mut State) {
    state.readers.retain(|r| match r.upgrade() {
        Some(event) => {
            event.set();
            true
        }
        None => false,
    });
}

/// Waits, or less when told to stop.
fn nap(shared: &Shared, time: Duration) {
    // SAFETY: our own event, alive as long as `shared`.
    unsafe { WaitForSingleObject(shared.wake.handle(), time.as_millis() as u32) };
}

/// The thread: the port opened, or tried again, until told to stop.
fn hold_port(shared: &Shared) {
    let clock = Instant::now();
    let mut pad = Pad::default();
    // Let go and held again at once (ignored, then not): the last thread may still be closing the port.
    let mut patience = 5;
    while !shared.stopping() {
        let link = match Port::open(&shared.info.instance) {
            Ok(mut port) => {
                let _ = session(shared, &mut port, &mut pad, clock);
                pad.let_go();
                // Whoever lit them sends them again: gone while Off, they'd come back with it.
                lock(&shared.state).lights = UNLIT;
                Link::Away
            }
            Err(OpenError::Busy) if patience > 0 => {
                patience -= 1;
                nap(shared, Duration::from_millis(100));
                continue;
            }
            Err(OpenError::Busy) => Link::Busy,
            Err(OpenError::Away) => Link::Away,
        };
        shared.set_link(link);
        shared.publish(pad.snapshot());
        if !shared.stopping() {
            nap(shared, TRY_EVERY);
        }
    }
}

/// One connection, from the handshake to the unplugging or the stop.
fn session(shared: &Shared, port: &mut Port, pad: &mut Pad, clock: Instant) -> Result<(), Lost> {
    let timer = Timer::new()?;
    let mut reader = wire::Reader::default();
    let mut tries = 0;
    while !reader.is_open() {
        if tries == TRIES || shared.stopping() {
            return Err(Lost);
        }
        // The last session may have ended without a close (a crash): deaf until it gets one.
        if tries > 0 {
            port.send(wire::CLOSE)?;
        }
        tries += 1;
        port.send(wire::HANDSHAKE)?;
        let until = clock.elapsed() + ANSWER;
        while !reader.is_open() && clock.elapsed() < until && !shared.stopping() {
            for m in read(shared, port, &timer, &mut reader, Some(until), clock)? {
                pad.take(m, clock.elapsed());
            }
        }
    }
    shared.publish(pad.snapshot());
    shared.set_link(Link::Connected);
    // Its keys: one drawn between two readings, so a touch never waits for the twelve.
    let mut keys = Keys::default();
    let mut screen = Screen::default();
    // The round buttons' colors sent so far; None: not sent any.
    let mut lit = UNLIT;
    // The screen's brightness sent; None: not sent. Before its first picture: nothing shows brighter than asked.
    let mut bright = None;
    let mut repaints = repaints(clock.elapsed()).peekable();
    let mut strips = Strips::default();
    let mut dark = false;
    while !shared.stopping() {
        let now = clock.elapsed();
        let repaint = repaints.peek().copied().filter(|_| !dark);
        let (lights, panel) = shared.wanted();
        let redraw = (keys.wake(&panel, &key_lights(&lights), now)).filter(|_| !dark);
        let levels = pad.strips().map(bar::level);
        let bars = (strips.wake(&panel, levels, pad.strips_down(), now)).filter(|_| !dark);
        let next = (pad.next(now).into_iter())
            .chain(bars)
            .chain(repaint)
            .chain(redraw)
            .min();
        for m in read(shared, port, &timer, &mut reader, next, clock)? {
            READ.fetch_add(1, Ordering::Relaxed);
            pad.take(m, clock.elapsed());
        }
        pad.advance(clock.elapsed());
        shared.publish(pad.snapshot());
        if DARK.load(Ordering::Relaxed) {
            if !dark {
                dark = true;
                screen.blank(port)?;
            }
            continue;
        }
        if repaints.next_if(|&at| clock.elapsed() >= at).is_some() {
            lit = UNLIT;
            bright = None;
        }
        let level = BRIGHTNESS.load(Ordering::Relaxed);
        if bright.replace(level) != Some(level) {
            port.send(&wire::brightness(screen.next(), level))?;
        }
        let (wanted, panel) = shared.wanted();
        // Before the pictures: the finger waits for it.
        if keys.landed(pad.keys_down()) && panel.buzz {
            port.send(&wire::buzz(screen.next()))?;
        }
        for (button, c) in to_light(&wanted, &mut lit) {
            let t = screen.next();
            port.send(&wire::button_color(t, button, c.r, c.g, c.b))?;
        }
        let now = clock.elapsed();
        // One strip at a time, the other next: a picture takes 2 ms, a touch never waits for two.
        let levels = pad.strips().map(bar::level);
        if let Some((n, look)) = strips.next(&panel, levels, pad.strips_down(), now) {
            screen.draw(port, STRIP_LEFT[n], 0, bar::WIDTH, &draw::strip(&look))?;
        }
        if let Some((key, look)) = keys.next(&panel, &key_lights(&wanted), now) {
            let (x, y) = key_corner(key);
            let pixels = draw::picture(&look, KEY_SIDE);
            screen.draw(port, x, y, KEY_SIDE, &pixels)?;
        }
        screen.show(port)?;
    }
    // Full first: the device keeps its brightness when we let go.
    port.send(&wire::brightness(screen.next(), wire::FULL))?;
    // A clean end: the device clears its screen, given the time to read it before the port closes.
    port.send(wire::CLOSE)?;
    std::thread::sleep(Duration::from_millis(50));
    Ok(())
}

/// When every round button's color is sent again, after a connection at `connected`.
fn repaints(connected: Duration) -> impl Iterator<Item = Duration> {
    (1..=REPAINTS).map(move |n| connected + REPAINT_EVERY * n)
}

/// The keys' lights and their parts': each drawn with what the key says.
fn key_lights(lights: &Looks) -> KeyLights {
    let lit = |led: LoupedeckLed| led.index().and_then(|i| lights[i]);
    std::array::from_fn(|k| {
        let n = key_number(k) as u8;
        KeyLight {
            background: lit(LoupedeckLed::Key(n)),
            data: lit(LoupedeckLed::Data(n)),
            ring: lit(LoupedeckLed::Ring(n)),
        }
    })
}

/// The round buttons whose color changed since the last time, with it. One nobody sets is dark, from the start and once
/// let go (an equal of the device's blue looks like a light left on).
fn to_light(wanted: &Looks, lit: &mut Looks) -> Vec<(u8, Color)> {
    let mut out = Vec::new();
    for (n, (want, lit)) in (0..).zip(wanted.iter().zip(lit).take(LoupedeckLed::ROUNDS)) {
        let color = want.unwrap_or(Color::OFF);
        if *lit != Some(color) {
            *lit = Some(color);
            out.push((n, color));
        }
    }
    out
}

/// What's sent to the screen, with the transactions' count.
#[derive(Default)]
struct Screen {
    transaction: u8,
    /// Pictures sent and not shown yet.
    waiting: bool,
}

impl Screen {
    /// 1 to 255, never 0.
    fn next(&mut self) -> u8 {
        self.transaction = self.transaction % 255 + 1;
        self.transaction
    }

    fn draw(
        &mut self,
        port: &mut Port,
        x: u16,
        y: u16,
        width: u16,
        pixels: &[u16],
    ) -> Result<(), Lost> {
        port.send(&wire::picture(self.next(), x, y, width, pixels))?;
        self.waiting = true;
        DRAWN.fetch_add(1, Ordering::Relaxed);
        Ok(())
    }

    /// The pictures sent since the last time appear, all at once.
    fn show(&mut self, port: &mut Port) -> Result<(), Lost> {
        if std::mem::take(&mut self.waiting) {
            port.send(&wire::show(self.next()))?;
        }
        Ok(())
    }

    fn blank(&mut self, port: &mut Port) -> Result<(), Lost> {
        let black = vec![0; usize::from(WIDTH) * usize::from(HEIGHT)];
        self.draw(port, 0, 0, WIDTH, &black)?;
        self.show(port)
    }
}

/// Waits for the device, `until` or a stop: the messages that came.
fn read(
    shared: &Shared,
    port: &mut Port,
    timer: &Timer,
    reader: &mut wire::Reader,
    until: Option<Duration>,
    clock: Instant,
) -> Result<Vec<wire::Message>, Lost> {
    port.ask()?;
    if let Some(at) = until {
        timer.set(at.saturating_sub(clock.elapsed()))?;
    }
    let handles = [port.ready(), shared.wake.handle(), timer.0];
    // The timer only when there's a time: it may still be signaled from before.
    let n = if until.is_some() { 3 } else { 2 };
    // SAFETY: three valid handles of ours, alive for the call.
    let r = unsafe { WaitForMultipleObjects(&handles[..n], false, INFINITE) };
    match r.0.wrapping_sub(WAIT_OBJECT_0.0) {
        0 => Ok(reader.feed(port.take()?)),
        1 | 2 => Ok(Vec::new()),
        _ => Err(Lost),
    }
}

/// A timer good to the millisecond (a wait's own timeout goes by Windows' 15.6 ms ticks): the knobs' presses last what
/// they should.
struct Timer(HANDLE);

impl Timer {
    fn new() -> Result<Self, Lost> {
        // SAFETY: no name, no attributes.
        unsafe {
            CreateWaitableTimerExW(
                None,
                PCWSTR::null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS.0,
            )
        }
        .map(Self)
        .map_err(|_| Lost)
    }

    fn set(&self, wait: Duration) -> Result<(), Lost> {
        // Negative: from now, in 100 ns.
        let due = -i64::try_from(wait.as_nanos() / 100).unwrap_or(i64::MAX);
        // SAFETY: our own timer, no callback.
        unsafe { SetWaitableTimer(self.0, &due, 0, None, None, false) }.map_err(|_| Lost)
    }
}

impl Drop for Timer {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lights_nobody_sets_are_dark() {
        let (mut wanted, mut lit) = (UNLIT, UNLIT);
        let red = Color::rgb(255, 0, 0);
        let dark: Vec<_> = (0..8).map(|n| (n, Color::OFF)).collect();
        assert_eq!(to_light(&wanted, &mut lit), dark, "at the start");
        wanted[4] = Some(red);
        assert_eq!(to_light(&wanted, &mut lit), [(4, red)]);
        assert!(to_light(&wanted, &mut lit).is_empty(), "sent once");
        // Let go: dark, once.
        wanted[4] = None;
        assert_eq!(to_light(&wanted, &mut lit), [(4, Color::OFF)]);
        assert!(to_light(&wanted, &mut lit).is_empty());
        // Set to off: dark already, nothing to send. A key's: drawn, never sent as a button's.
        wanted[7] = Some(Color::OFF);
        wanted[8] = Some(red);
        let key = |background, data, ring| KeyLight {
            background,
            data,
            ring,
        };
        assert_eq!(key_lights(&wanted)[0], key(Some(red), None, None));
        for led in [LoupedeckLed::Data(10), LoupedeckLed::Ring(20)] {
            wanted[led.index().unwrap()] = Some(red);
        }
        assert_eq!(key_lights(&wanted)[1], key(None, Some(red), None));
        assert_eq!(key_lights(&wanted)[11], key(None, None, Some(red)));
        assert!(to_light(&wanted, &mut lit).is_empty());
        // Sent again (the device's boot painted over them): all of them, the dark ones too.
        wanted[4] = Some(red);
        lit = UNLIT;
        let mut all = dark;
        all[4].1 = red;
        assert_eq!(to_light(&wanted, &mut lit), all);
    }

    #[test]
    fn lights_are_sent_again_for_ten_seconds() {
        let s = Duration::from_secs;
        let times: Vec<_> = repaints(s(5)).collect();
        assert_eq!((times[0], times[9], times.len()), (s(6), s(15), 10));
    }
}
