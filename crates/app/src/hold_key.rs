//! Hold inputs' key combination, registered with Windows only while On (DESIGN.md "Hold inputs"):
//! `RegisterHotKey` on a thread of its own (so no other app gets it), each press read from the keys' state (games
//! reading the keyboard raw turn hotkeys off). Not a hook: the good citizen rule holds. Each press holds the inputs or lets go, with a short sound, since the orange
//! line can't be seen from the game.

use std::sync::OnceLock;
use std::sync::mpsc;
use std::thread::{self, JoinHandle};

use sidestick_core::hold_key::{HoldKey, KeyAt};
use sidestick_core::keys::Key;
use sidestick_core::notice::Notice;
use sidestick_gui::model::EngineSide;
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, MAPVK_VK_TO_CHAR, MAPVK_VSC_TO_VK_EX, MOD_ALT,
    MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, MapVirtualKeyExW, RegisterHotKey,
    UnregisterHotKey, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, MSG, MsgWaitForMultipleObjects, PM_NOREMOVE,
    PM_REMOVE, PeekMessageW, PostThreadMessageW, QS_ALLINPUT, WM_QUIT, WM_USER,
};

/// The combination, registered while this lives.
#[derive(Debug)]
pub struct Registered {
    thread: u32,
    job: Option<JoinHandle<()>>,
}

impl Drop for Registered {
    fn drop(&mut self) {
        // SAFETY: posting to a thread id; it ends its loop on WM_QUIT.
        unsafe { PostThreadMessageW(self.thread, WM_QUIT, 0, 0) };
        if let Some(job) = self.job.take() {
            let _ = job.join();
        }
    }
}

/// Registers `text` (`[gui] hold_key`): `None` when it can't be (a wrong setting, another app has it), said with
/// an orange notice. `sound`: the notifications' sounds are on.
pub fn register(text: &str, engine: &EngineSide, sound: bool) -> Option<Registered> {
    let combo = match HoldKey::parse(text) {
        Ok(combo) => combo,
        Err(why) => {
            engine.notice(Notice::HoldKeyTaken {
                key: text.to_string(),
                why: Some(why),
            });
            return None;
        }
    };
    let (ready, is_ready) = mpsc::channel();
    let side = engine.clone();
    let job = thread::Builder::new()
        .name("hold-key".into())
        .spawn(move || listen(combo, &side, sound, &ready))
        .ok()?;
    match is_ready.recv() {
        Ok(Some(thread)) => Some(Registered {
            thread,
            job: Some(job),
        }),
        _ => {
            let _ = job.join();
            None
        }
    }
}

/// The key's virtual-key code on the layout of the program in front (ours, or the game), and how the user sees
/// the combination ("Ctrl+Shift+Q" on AZERTY).
fn on_this_layout(combo: &HoldKey) -> Option<(u32, String)> {
    // SAFETY: plain calls; a null window gives thread 0, whose layout is the system's.
    let layout = unsafe {
        GetKeyboardLayout(GetWindowThreadProcessId(
            GetForegroundWindow(),
            std::ptr::null_mut(),
        ))
    };
    let (vk, name) = match combo.key {
        KeyAt::Position(sc) => {
            // SAFETY: plain calls with a layout handle from Windows.
            let vk = unsafe { MapVirtualKeyExW(u32::from(sc), MAPVK_VSC_TO_VK_EX, layout) };
            let c = unsafe { MapVirtualKeyExW(vk, MAPVK_VK_TO_CHAR, layout) } & 0xFFFF;
            let name = char::from_u32(c)
                .filter(|c| !c.is_control())?
                .to_uppercase()
                .to_string();
            (vk, name)
        }
        KeyAt::Named(named) => {
            let vk = (0..=255u8).find(|&vk| Key::from_vk(vk) == Some(Key::Named(named)))?;
            (u32::from(vk), Key::Named(named).to_string())
        }
    };
    (vk != 0).then(|| (vk, format!("{}{name}", combo.modifiers())))
}

fn listen(combo: HoldKey, engine: &EngineSide, sound: bool, ready: &mpsc::Sender<Option<u32>>) {
    let Some((vk, shown)) = on_this_layout(&combo) else {
        engine.notice(Notice::HoldKeyTaken {
            key: combo.modifiers() + "?",
            why: Some("that key isn't on this keyboard layout".into()),
        });
        let _ = ready.send(None);
        return;
    };
    let mut mods = MOD_NOREPEAT;
    for (on, m) in [
        (combo.ctrl, MOD_CONTROL),
        (combo.shift, MOD_SHIFT),
        (combo.alt, MOD_ALT),
        (combo.win, MOD_WIN),
    ] {
        if on {
            mods |= m;
        }
    }
    // SAFETY: the message queue exists before the thread id is handed out (PostThreadMessage needs it).
    let mut msg: MSG = unsafe { std::mem::zeroed() };
    unsafe {
        PeekMessageW(
            &mut msg,
            std::ptr::null_mut(),
            WM_USER,
            WM_USER,
            PM_NOREMOVE,
        )
    };
    // SAFETY: a thread hotkey (no window): its presses come to this thread's queue.
    if unsafe { RegisterHotKey(std::ptr::null_mut(), 1, mods, vk) } == 0 {
        engine.notice(Notice::HoldKeyTaken {
            key: shown,
            why: None,
        });
        let _ = ready.send(None);
        return;
    }
    engine.set_hold_key(shown.clone());
    crate::session_log::quiet(&format!("hold inputs: {shown} registered"));
    // Said at each switch-on.
    engine.notice(Notice::HoldKeyReady { key: shown });
    // SAFETY: plain call.
    let _ = ready.send(Some(unsafe { GetCurrentThreadId() }));
    // The press is read from the keys' state, not from WM_HOTKEY: a game reading the keyboard raw turns Windows'
    // hotkeys off while it has the focus (Star Citizen), the keys' state never. The registration stays, so other apps
    // don't get the combination. Read-only, every 15 ms, only while On.
    let pressed = || {
        // SAFETY: plain reads of the keys' state.
        let down = |vk: u16| unsafe { GetAsyncKeyState(i32::from(vk)) } as u16 & 0x8000 != 0;
        down(vk as u16)
            && down(VK_CONTROL) == combo.ctrl
            && down(VK_SHIFT) == combo.shift
            && down(VK_MENU) == combo.alt
            && (down(VK_LWIN) || down(VK_RWIN)) == combo.win
    };
    let mut was = pressed();
    'run: loop {
        // SAFETY: waits up to 15 ms for a message to this thread, then empties its queue.
        unsafe { MsgWaitForMultipleObjects(0, std::ptr::null(), 0, 15, QS_ALLINPUT) };
        while unsafe { PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0 {
            if msg.message == WM_QUIT {
                break 'run;
            }
        }
        let now = pressed();
        if now && !was {
            let held = engine.toggle_hold();
            crate::session_log::quiet(if held {
                "hold inputs: held"
            } else {
                "hold inputs: let go"
            });
            if sound {
                chirp(held);
            }
        }
        was = now;
    }
    // SAFETY: the hotkey this thread registered.
    unsafe { UnregisterHotKey(std::ptr::null_mut(), 1) };
}

/// A short two-note chirp, rising when held, falling when let go: our own sound, the same on every PC, played without
/// waiting.
fn chirp(up: bool) {
    static UP: OnceLock<Vec<u8>> = OnceLock::new();
    static DOWN: OnceLock<Vec<u8>> = OnceLock::new();
    let wav = if up {
        UP.get_or_init(|| two_notes(660.0, 990.0))
    } else {
        DOWN.get_or_init(|| two_notes(990.0, 660.0))
    };
    // SAFETY: the sound lives in a static for the whole run, as SND_ASYNC with SND_MEMORY needs.
    unsafe {
        PlaySoundW(
            wav.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
        )
    };
}

/// A WAV in memory: two 70 ms sine notes, mono, 16 bits, 22 050 Hz, softened at each end (no click).
fn two_notes(first: f32, second: f32) -> Vec<u8> {
    const RATE: u32 = 22_050;
    let note = (RATE as f32 * 0.07) as usize;
    let fade = note / 6;
    let mut samples: Vec<i16> = Vec::with_capacity(note * 2);
    for freq in [first, second] {
        for i in 0..note {
            let edge = i.min(note - 1 - i);
            let gain = if edge < fade {
                edge as f32 / fade as f32
            } else {
                1.0
            };
            let s = (2.0 * std::f32::consts::PI * freq * i as f32 / RATE as f32).sin();
            samples.push((s * gain * 0.35 * f32::from(i16::MAX)) as i16);
        }
    }
    let data = (samples.len() * 2) as u32;
    let mut wav = Vec::with_capacity(44 + data as usize);
    wav.extend(b"RIFF");
    wav.extend((36 + data).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    wav.extend(16u32.to_le_bytes());
    wav.extend(1u16.to_le_bytes()); // PCM
    wav.extend(1u16.to_le_bytes()); // mono
    wav.extend(RATE.to_le_bytes());
    wav.extend((RATE * 2).to_le_bytes());
    wav.extend(2u16.to_le_bytes());
    wav.extend(16u16.to_le_bytes());
    wav.extend(b"data");
    wav.extend(data.to_le_bytes());
    for s in samples {
        wav.extend(s.to_le_bytes());
    }
    wav
}
