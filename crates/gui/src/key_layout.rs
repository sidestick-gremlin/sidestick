//! The keyboard layout the key editor labels its keys with (DESIGN.md "Picking the keys", EDGE_CASES K2, K7, K8):
//! read once at the app's start, on the layout the engine uses too (`sidestick_output::keyboard::start_layout`, handed
//! over by the app). What each printed key types alone and with Shift, its shape and its name.

use std::sync::OnceLock;

use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyboardLayout, GetKeyboardLayoutNameW, HKL, MAPVK_VK_TO_CHAR, MAPVK_VK_TO_VSC,
    MAPVK_VSC_TO_VK_EX, MapVirtualKeyExW, ToUnicodeEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{CallNextHookEx, SetWindowsHookExW, WH_KEYBOARD};

use crate::key_board::{Cap, Layout, Printed, Shape, spots};

static LAYOUT: OnceLock<Layout> = OnceLock::new();
/// The `HKL` the labels were read on (a raw handle: `HKL` itself isn't `Sync`).
static START: OnceLock<isize> = OnceLock::new();

/// Reads the layout, once: `hkl` is the engine's (a raw `HKL`). Later calls keep the first.
pub fn read_at_start(hkl: isize) {
    let hkl = *START.get_or_init(|| hkl);
    LAYOUT.get_or_init(|| read(hkl as HKL));
}

/// The layout read at the start; if the app didn't (a test window), this thread's now.
pub fn layout() -> &'static Layout {
    LAYOUT.get_or_init(|| read(start()))
}

fn start() -> HKL {
    // SAFETY: a plain call, this thread's layout.
    *START.get_or_init(|| unsafe { GetKeyboardLayout(0) } as isize) as HKL
}

/// A real key held, as the start's layout names it: after Win+Space the same physical key gives another key code,
/// and the labels are the start's. Only the keys a layout moves (letters, digits, the
/// punctuation keys) go through the scan code: the numpad's key codes would come back as the arrows.
pub fn on_start_layout(vk: u8) -> u8 {
    let moved = matches!(vk, 0x30..=0x39 | 0x41..=0x5A | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2);
    if !moved {
        return vk;
    }
    let start = start();
    // SAFETY: plain calls on a key code, a scan code and two layouts.
    let now = unsafe { GetKeyboardLayout(0) };
    if now == start {
        return vk;
    }
    let sc = unsafe { MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_VSC, now) };
    let back = if sc == 0 {
        0
    } else {
        unsafe { MapVirtualKeyExW(sc, MAPVK_VSC_TO_VK_EX, start) }
    };
    u8::try_from(back).ok().filter(|&v| v != 0).unwrap_or(vk)
}

/// The character a key code types alone on the start's layout (é, ², -…), for the keys with no name of their own.
pub fn char_on_start_layout(vk: u8) -> Option<char> {
    // SAFETY: a plain call on a key code and the start's layout.
    let c = unsafe { MapVirtualKeyExW(u32::from(vk), MAPVK_VK_TO_CHAR, start()) } & 0xFFFF;
    char::from_u32(c).filter(|c| !c.is_control() && !c.is_whitespace())
}

/// Whether the Enter held is the numpad's: both are `VK_RETURN` to `GetAsyncKeyState`, only the key's message
/// tells them apart (its "extended" bit). A hook on the GUI thread's own keyboard messages (`WH_KEYBOARD`, this
/// thread only: no global hook, nothing injected) notes it, installed the first time the key editor reads the
/// keys.
pub fn enter_is_numpad() -> bool {
    use std::sync::atomic::Ordering;
    thread_local! {
        static HOOK: () = {
            // SAFETY: a hook on this thread's own messages, its procedure below; left in place for the window's
            // life (it only reads).
            unsafe {
                SetWindowsHookExW(WH_KEYBOARD, Some(note_enter), std::ptr::null_mut(), GetCurrentThreadId());
            }
        };
    }
    HOOK.with(|_| ());
    NUM_ENTER.load(Ordering::Relaxed)
}

static NUM_ENTER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

unsafe extern "system" fn note_enter(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    const VK_RETURN: usize = 0x0D;
    // lParam: bit 24 the extended key, bit 31 up. A key down of Enter says which one it is.
    if code >= 0 && wparam == VK_RETURN && lparam & (1 << 31) == 0 {
        NUM_ENTER.store(
            lparam & (1 << 24) != 0,
            std::sync::atomic::Ordering::Relaxed,
        );
    }
    // SAFETY: passing the message on, as every hook must.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

/// `ToUnicodeEx`'s "keep the keyboard state" flag (Windows 10 1607 and later): reading a dead key never changes what
/// the next key typed gives (K8).
const KEEP_STATE: u32 = 0x4;
const VK_SHIFT: usize = 0x10;
const VK_CONTROL: usize = 0x11;
const VK_MENU: usize = 0x12;
const VK_LCONTROL: usize = 0xA2;
const VK_RMENU: usize = 0xA5;
const VK_DECIMAL: u32 = 0x6E;

fn read(hkl: HKL) -> Layout {
    let klid = klid();
    let shape = Shape::of_layout(&klid);
    let mut printed = std::collections::BTreeMap::new();
    let mut altgr = false;
    let shift = held(&[VK_SHIFT]);
    let alt_gr = held(&[VK_CONTROL, VK_MENU, VK_LCONTROL, VK_RMENU]);
    // Both shapes' printed keys (0x56 too: an ANSI board just doesn't draw it).
    for spot in spots(Shape::Iso) {
        let Cap::Printed(sc) = spot.cap else { continue };
        // SAFETY: plain calls on a scan code and the given layout.
        let vk = unsafe { MapVirtualKeyExW(u32::from(sc), MAPVK_VSC_TO_VK_EX, hkl) };
        if vk == 0 {
            continue;
        }
        let p = Printed {
            plain: typed(vk, sc.into(), &held(&[]), hkl),
            shifted: typed(vk, sc.into(), &shift, hkl),
        };
        altgr |= typed(vk, sc.into(), &alt_gr, hkl).is_some();
        printed.insert(sc, p);
    }
    Layout {
        name: name(&klid).unwrap_or(klid),
        shape,
        printed,
        altgr,
        decimal: typed(VK_DECIMAL, 0x53, &held(&[]), hkl),
    }
}

fn held(vks: &[usize]) -> [u8; 256] {
    let mut state = [0u8; 256];
    for &vk in vks {
        state[vk] = 0x80;
    }
    state
}

/// The character a key types in this state; a dead key's own (K8). None: nothing, or a control character.
fn typed(vk: u32, sc: u32, state: &[u8; 256], hkl: HKL) -> Option<char> {
    let mut buf = [0u16; 8];
    // SAFETY: the state is 256 bytes, the buffer's length is given; KEEP_STATE leaves the thread's typing alone.
    let n = unsafe {
        ToUnicodeEx(
            vk,
            sc,
            state.as_ptr(),
            buf.as_mut_ptr(),
            buf.len() as i32,
            KEEP_STATE,
            hkl,
        )
    };
    // -1: a dead key, its character in the buffer; 1 or more: what it types (the first one).
    let len = if n < 0 { 1 } else { n as usize };
    char::decode_utf16(buf[..len.min(buf.len())].iter().copied())
        .next()?
        .ok()
        .filter(|c| !c.is_control())
}

/// Windows' name of this thread's layout, 8 hex digits ("0000040C").
fn klid() -> String {
    let mut buf = [0u16; 9];
    // SAFETY: KL_NAMELENGTH (9) characters, as the call wants.
    if unsafe { GetKeyboardLayoutNameW(buf.as_mut_ptr()) } == 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..8])
}

/// The layout's name as Windows shows it ("French"), from the registry.
fn name(klid: &str) -> Option<String> {
    let key: Vec<u16> = format!("SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{klid}")
        .encode_utf16()
        .chain([0])
        .collect();
    let value: Vec<u16> = "Layout Text".encode_utf16().chain([0]).collect();
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: zero-terminated names, the buffer's size in bytes given.
    let r = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_SZ,
            std::ptr::null_mut(),
            buf.as_mut_ptr().cast(),
            &mut size,
        )
    };
    if r != 0 {
        return None;
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..len])).filter(|s| !s.is_empty())
}
