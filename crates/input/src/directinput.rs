//! The DirectInput 8 backend.
//!
//! Devices are opened non-exclusive and in the background: we read them while a game has focus, and the
//! game (or anything else) can still read them too. Each device gets our own data format (8 axes, 4 hats,
//! 128 buttons, the most vJoy can output) and the same axis range, so every device reads the same way.
//!
//! DirectInput objects belong to the thread that created them: create the backend on the thread that reads.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::Duration;

use sidestick_core::input::Axis;
use windows::Win32::Devices::HumanInterfaceDevice::{
    DI8DEVCLASS_GAMECTRL, DIDATAFORMAT, DIDEVCAPS, DIDEVICEINSTANCEW, DIDEVICEOBJECTINSTANCEW,
    DIDF_ABSAXIS, DIDFT_ANYINSTANCE, DIDFT_AXIS, DIDFT_BUTTON, DIDFT_POV, DIDOI_ASPECTPOSITION,
    DIEDFL_ATTACHEDONLY, DIERR_INPUTLOST, DIERR_NOTACQUIRED, DIOBJECTDATAFORMAT, DIPH_BYOFFSET,
    DIPH_DEVICE, DIPROPGUIDANDPATH, DIPROPHEADER, DIPROPRANGE, DISCL_BACKGROUND,
    DISCL_NONEXCLUSIVE, DirectInput8Create, GUID_POV, GUID_RxAxis, GUID_RyAxis, GUID_RzAxis,
    GUID_Slider, GUID_XAxis, GUID_YAxis, GUID_ZAxis, HidD_GetSerialNumberString, IDirectInput8W,
    IDirectInputDevice8W,
};
use windows::Win32::Devices::HumanInterfaceDevice::{DIPROP_GUIDANDPATH, DIPROP_RANGE};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HINSTANCE, HWND, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, DispatchMessageW, MSG, MsgWaitForMultipleObjects, PM_REMOVE,
    PeekMessageW, QS_ALLINPUT, TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE,
};
use windows::core::{BOOL, GUID, Interface, PCWSTR, w};

use crate::{
    AXIS_MAX, DeviceInfo, InputBackend, InputDevice, InputError, Snapshot, hat_value,
    interface_from_path, normalize_axis,
};

const DIRECTINPUT_VERSION: u32 = 0x0800;
const DIENUM_CONTINUE: BOOL = BOOL(1);
/// "This object may be missing": lets one data format fit every device.
const DIDFT_OPTIONAL: u32 = 0x8000_0000;

const MAX_HATS: usize = 4;
const MAX_BUTTONS: usize = 128;

/// What `GetDeviceState` fills in, laid out by [`data_format`].
#[repr(C)]
#[derive(Clone, Copy)]
struct RawState {
    axes: [i32; 8],
    hats: [u32; MAX_HATS],
    buttons: [u8; MAX_BUTTONS],
}

const AXES_OFFSET: u32 = 0;
const HATS_OFFSET: u32 = 8 * 4;
const BUTTONS_OFFSET: u32 = HATS_OFFSET + MAX_HATS as u32 * 4;

/// The DirectInput object type of each of our axes, in [`Axis::ALL`] order. The two sliders share one type:
/// DirectInput gives the first slider it finds to the first slot, and so on.
static AXIS_GUIDS: [GUID; 8] = [
    GUID_XAxis,
    GUID_YAxis,
    GUID_ZAxis,
    GUID_RxAxis,
    GUID_RyAxis,
    GUID_RzAxis,
    GUID_Slider,
    GUID_Slider,
];
static POV_GUID: GUID = GUID_POV;

fn to_error(what: &str, e: windows::core::Error) -> InputError {
    InputError::Backend(format!("{what}: {e}"))
}

pub struct DirectInput {
    di: IDirectInput8W,
    /// A hidden window: DirectInput wants one for the cooperative level, even for background reading.
    window: HWND,
}

impl std::fmt::Debug for DirectInput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("DirectInput")
    }
}

impl DirectInput {
    pub fn new() -> Result<Self, InputError> {
        unsafe {
            let module = GetModuleHandleW(None).map_err(|e| to_error("GetModuleHandle", e))?;
            let instance = HINSTANCE(module.0);
            let mut raw = null_mut();
            DirectInput8Create(
                instance,
                DIRECTINPUT_VERSION,
                &IDirectInput8W::IID,
                &mut raw,
                None,
            )
            .map_err(|e| to_error("DirectInput8Create", e))?;
            let di = IDirectInput8W::from_raw(raw);
            let window = CreateWindowExW(
                WINDOW_EX_STYLE(0),
                w!("STATIC"),
                w!("SideStick input"),
                WINDOW_STYLE(0),
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance),
                None,
            )
            .map_err(|e| to_error("CreateWindowEx", e))?;
            Ok(Self { di, window })
        }
    }

    /// The IDs ([`DeviceInfo::instance`]) of the game controllers connected now. Opens nothing, but DirectInput's
    /// listing takes ~100 ms with a handful of devices: never call it on a thread that must stay responsive.
    pub fn instance_ids(&self) -> Result<Vec<String>, InputError> {
        Ok(self
            .instances()?
            .iter()
            .map(|i| format!("{{{:?}}}", i.guidInstance))
            .collect())
    }

    /// Whether an open device now has other axis, button or hat counts than when it was opened. A device
    /// restarted with a new setup (from the vendor's software) can come back under the same handle, which
    /// keeps the old layout (EDGE_CASES D12): reopen it then. Asks a fresh handle, so it sees the new layout.
    pub fn layout_changed(&self, device: &Device) -> bool {
        let Some(guid) = parse_instance(&device.info.instance) else {
            return false;
        };
        match self.create(&guid) {
            Ok(fresh) => counts(&fresh) != device.counts,
            Err(_) => false,
        }
    }

    fn instances(&self) -> Result<Vec<DIDEVICEINSTANCEW>, InputError> {
        unsafe extern "system" fn collect(
            device: *mut DIDEVICEINSTANCEW,
            list: *mut c_void,
        ) -> BOOL {
            unsafe { (*(list as *mut Vec<DIDEVICEINSTANCEW>)).push(*device) };
            DIENUM_CONTINUE
        }
        let mut list: Vec<DIDEVICEINSTANCEW> = Vec::new();
        unsafe {
            self.di
                .EnumDevices(
                    DI8DEVCLASS_GAMECTRL,
                    Some(collect),
                    &mut list as *mut _ as *mut c_void,
                    DIEDFL_ATTACHEDONLY,
                )
                .map_err(|e| to_error("EnumDevices", e))?;
        }
        Ok(list)
    }

    /// Creates and sets up a device; it isn't acquired yet.
    fn create(&self, instance: &GUID) -> Result<IDirectInputDevice8W, InputError> {
        unsafe {
            let mut device = None;
            self.di
                .CreateDevice(instance, &mut device, None)
                .map_err(|e| to_error("CreateDevice", e))?;
            let device = device.ok_or(InputError::Disconnected)?;
            let mut objects = data_format_objects();
            let mut format = DIDATAFORMAT {
                dwSize: size_of::<DIDATAFORMAT>() as u32,
                dwObjSize: size_of::<DIOBJECTDATAFORMAT>() as u32,
                dwFlags: DIDF_ABSAXIS,
                dwDataSize: size_of::<RawState>() as u32,
                dwNumObjs: objects.len() as u32,
                rgodf: objects.as_mut_ptr(),
            };
            device
                .SetDataFormat(&mut format)
                .map_err(|e| to_error("SetDataFormat", e))?;
            device
                .SetCooperativeLevel(self.window, DISCL_BACKGROUND | DISCL_NONEXCLUSIVE)
                .map_err(|e| to_error("SetCooperativeLevel", e))?;
            let mut range = DIPROPRANGE {
                diph: header::<DIPROPRANGE>(DIPH_DEVICE, 0),
                lMin: -AXIS_MAX,
                lMax: AXIS_MAX,
            };
            // Fails on a device without axes, which is fine.
            let _ = device.SetProperty(property(DIPROP_RANGE), &mut range.diph);
            Ok(device)
        }
    }

    fn info(&self, instance: &DIDEVICEINSTANCEW, device: &IDirectInputDevice8W) -> DeviceInfo {
        let mut caps = DIDEVCAPS {
            dwSize: size_of::<DIDEVCAPS>() as u32,
            ..Default::default()
        };
        let _ = unsafe { device.GetCapabilities(&mut caps) };
        let axes = (0u32..)
            .zip(Axis::ALL)
            .filter(|&(i, _)| has_object(device, AXES_OFFSET + i * 4))
            .map(|(_, axis)| axis)
            .collect();
        let path = hid_path(device);
        // The product GUID of a HID device is VID and PID: data1 = PID << 16 | VID.
        let ids = instance.guidProduct.data1;
        DeviceInfo {
            instance: format!("{{{:?}}}", instance.guidInstance),
            name: wide(&instance.tszInstanceName),
            product: wide(&instance.tszProductName),
            vid: ids as u16,
            pid: (ids >> 16) as u16,
            serial: path.as_deref().and_then(serial_number),
            interface: path.as_deref().and_then(interface_from_path),
            path,
            axes,
            buttons: caps.dwButtons.min(MAX_BUTTONS as u32) as u16,
            hats: caps.dwPOVs.min(MAX_HATS as u32) as u8,
        }
    }
}

impl Drop for DirectInput {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.window) };
    }
}

impl InputBackend for DirectInput {
    type Device = Device;

    fn devices(&mut self) -> Result<Vec<DeviceInfo>, InputError> {
        let mut out = Vec::new();
        for instance in self.instances()? {
            // A device that vanished between the listing and now is simply left out.
            if let Ok(device) = self.create(&instance.guidInstance) {
                out.push(self.info(&instance, &device));
            }
        }
        Ok(out)
    }

    fn open(&mut self, info: &DeviceInfo) -> Result<Device, InputError> {
        // Straight from the instance ID: listing the devices again would cost ~100 ms.
        let guid = parse_instance(&info.instance).ok_or(InputError::Disconnected)?;
        let device = self.create(&guid).map_err(|_| InputError::Disconnected)?;
        let mut instance = DIDEVICEINSTANCEW {
            dwSize: size_of::<DIDEVICEINSTANCEW>() as u32,
            ..Default::default()
        };
        unsafe { device.GetDeviceInfo(&mut instance) }.map_err(|_| InputError::Disconnected)?;
        let info = self.info(&instance, &device);
        let counts = counts(&device);
        // Signaled whenever the device sends data, so the caller can wait instead of polling
        // ([`wait_any`]). It must be set before the device is acquired.
        let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map_err(|e| to_error("CreateEvent", e))?;
        let _ = unsafe { device.SetEventNotification(event) };
        // Acquired at once: DirectInput reports all zeros until the device's first report (EDGE_CASES D10),
        // so the sooner the better.
        let acquired = unsafe { device.Acquire() }.is_ok();
        Ok(Device {
            device,
            info,
            counts,
            event,
            acquired,
        })
    }
}

pub struct Device {
    device: IDirectInputDevice8W,
    info: DeviceInfo,
    /// Axis, button and hat counts when opened, to notice a new layout.
    counts: (u32, u32, u32),
    /// Signaled when the device sends data.
    event: HANDLE,
    acquired: bool,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device").field("info", &self.info).finish()
    }
}

impl Device {
    fn read(&self) -> windows::core::Result<RawState> {
        let mut raw = RawState {
            axes: [0; 8],
            hats: [u32::MAX; MAX_HATS],
            buttons: [0; MAX_BUTTONS],
        };
        unsafe {
            // Only needed by some devices; harmless for the others.
            let _ = self.device.Poll();
            self.device.GetDeviceState(
                size_of::<RawState>() as u32,
                &mut raw as *mut RawState as *mut c_void,
            )?;
        }
        Ok(raw)
    }
}

impl InputDevice for Device {
    fn info(&self) -> &DeviceInfo {
        &self.info
    }

    fn poll(&mut self) -> Result<Snapshot, InputError> {
        if !self.acquired {
            unsafe { self.device.Acquire() }.map_err(|_| InputError::Disconnected)?;
            self.acquired = true;
        }
        let raw = match self.read() {
            Ok(raw) => raw,
            Err(e) if e.code() == DIERR_INPUTLOST || e.code() == DIERR_NOTACQUIRED => {
                self.acquired = false;
                return Err(InputError::Disconnected);
            }
            Err(e) => return Err(to_error("GetDeviceState", e)),
        };
        Ok(Snapshot {
            axes: self
                .info
                .axes
                .iter()
                .map(|&axis| {
                    let i = Axis::ALL.iter().position(|&a| a == axis).unwrap_or(0);
                    (axis, normalize_axis(raw.axes[i]))
                })
                .collect(),
            buttons: raw.buttons[..usize::from(self.info.buttons)]
                .iter()
                .map(|&b| b & 0x80 != 0)
                .collect(),
            hats: raw.hats[..usize::from(self.info.hats)]
                .iter()
                .map(|&h| hat_value(h))
                .collect(),
            clicks: Vec::new(),
            landed: None,
        })
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = self.device.Unacquire();
            let _ = self.device.SetEventNotification(HANDLE::default());
            let _ = CloseHandle(self.event);
        }
    }
}

/// A device with an event set each time it has news: what [`wait_any`] waits on.
pub trait Signals {
    fn event(&self) -> HANDLE;

    /// Whether this device signaled data since the last wait (and clears it). A device whose values change
    /// without it never signals: the caller should poll instead (EDGE_CASES D14).
    fn signaled(&self) -> bool {
        // SAFETY: the device's own event, alive as long as it.
        (unsafe { WaitForSingleObject(self.event(), 0) }) == WAIT_OBJECT_0
    }
}

impl Signals for Device {
    fn event(&self) -> HANDLE {
        self.event
    }
}

/// What ended a [`wait_any`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Woke {
    /// A device sent data.
    Device,
    /// The other event (a telemetry add-on's news): says nothing about the devices (D14).
    Other,
    /// The time ran out (or the wait failed).
    Timeout,
}

/// An event another thread sets to wake [`wait_any`] (a telemetry add-on's reader): auto-reset, so one wake per set.
#[derive(Debug)]
pub struct WakeEvent(HANDLE);

// SAFETY: an event handle may be set and waited on from any thread.
unsafe impl Send for WakeEvent {}
unsafe impl Sync for WakeEvent {}

impl WakeEvent {
    pub fn new() -> Result<Self, InputError> {
        // SAFETY: no name, no security attributes: a plain auto-reset event, not set.
        let event = unsafe { CreateEventW(None, false, false, PCWSTR::null()) }
            .map_err(|e| to_error("CreateEvent", e))?;
        Ok(Self(event))
    }

    pub(crate) fn handle(&self) -> HANDLE {
        self.0
    }

    /// Wakes the wait (or the next one, if none is under way).
    pub fn set(&self) {
        // SAFETY: our own valid event handle.
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for WakeEvent {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Waits until one of these devices sends data, `other` is set, or `timeout` passes, and says which. With no
/// devices, just waits. Up to 62 devices (a Windows limit, one slot kept for `other` and one for the messages),
/// more are polled anyway at the next wake.
///
/// The thread's messages are answered meanwhile: DirectInput's hidden window ([`DirectInput::new`])
/// lives on this thread, and a program broadcasting to every window (DDE, some installers) waits for each one's
/// answer. A message wakes the wait, is answered, and the wait goes on for the time left: the caller sees no
/// difference.
pub fn wait_any<'a, D: Signals + 'a>(
    devices: impl Iterator<Item = &'a D>,
    other: Option<&WakeEvent>,
    timeout: Duration,
) -> Woke {
    let mut events: Vec<HANDLE> = devices.map(Signals::event).take(62).collect();
    let n = events.len() as u32;
    events.extend(other.map(|o| o.0));
    let all = events.len() as u32;
    let until = std::time::Instant::now() + timeout;
    loop {
        pump_messages();
        let left = until.saturating_duration_since(std::time::Instant::now());
        let ms = u32::try_from(left.as_millis()).unwrap_or(u32::MAX);
        let handles = (!events.is_empty()).then_some(events.as_slice());
        // SAFETY: valid event handles, owned by the devices and `other` for the call's length.
        let r = unsafe { MsgWaitForMultipleObjects(handles, false, ms, QS_ALLINPUT) };
        if r.0 < WAIT_OBJECT_0.0 + n {
            return Woke::Device;
        }
        if r.0 < WAIT_OBJECT_0.0 + all {
            return Woke::Other;
        }
        // WAIT_OBJECT_0 + all: a message came; anything else: the time is up (or the wait failed).
        if r.0 != WAIT_OBJECT_0.0 + all || left.is_zero() {
            return Woke::Timeout;
        }
    }
}

/// Answers this thread's messages, then sleeps `timeout`: for the threads that own a [`DirectInput`] and don't
/// wait on devices (a message waits at most one sleep). A plain sleep, not a message wait: Rust's sleep keeps its
/// high-resolution timer, which a polling engine needs (a message wait has the system's 15.6 ms ticks).
pub fn sleep_pumping(timeout: Duration) {
    pump_messages();
    std::thread::sleep(timeout);
}

/// Answers the messages waiting for this thread's windows (DirectInput's hidden one), never waiting. A sent
/// message (a broadcast's) is answered inside the PeekMessage call itself.
pub fn pump_messages() {
    let mut msg = MSG::default();
    // SAFETY: `msg` a valid out pointer; any of this thread's windows.
    while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
        // SAFETY: a message just taken from the queue.
        unsafe {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Our data format: where each object of any joystick lands in [`RawState`].
fn data_format_objects() -> Vec<DIOBJECTDATAFORMAT> {
    let axes = AXIS_GUIDS
        .iter()
        .zip(0u32..)
        .map(|(guid, i)| DIOBJECTDATAFORMAT {
            pguid: guid,
            dwOfs: AXES_OFFSET + i * 4,
            dwType: DIDFT_AXIS | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
            dwFlags: DIDOI_ASPECTPOSITION,
        });
    let hats = (0..MAX_HATS as u32).map(|i| DIOBJECTDATAFORMAT {
        pguid: &POV_GUID,
        dwOfs: HATS_OFFSET + i * 4,
        dwType: DIDFT_POV | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
        dwFlags: 0,
    });
    let buttons = (0..MAX_BUTTONS as u32).map(|i| DIOBJECTDATAFORMAT {
        pguid: null(),
        dwOfs: BUTTONS_OFFSET + i,
        dwType: DIDFT_BUTTON | DIDFT_ANYINSTANCE | DIDFT_OPTIONAL,
        dwFlags: 0,
    });
    axes.chain(hats).chain(buttons).collect()
}

/// DirectInput property IDs (`MAKEDIPROP(n)` in C) are the number itself passed as the GUID pointer, not a
/// pointer to a GUID. The `windows` crate stores the number in a GUID value: turn it back into the pointer.
fn property(id: GUID) -> *const GUID {
    id.to_u128() as usize as *const GUID
}

fn header<T>(how: u32, obj: u32) -> DIPROPHEADER {
    DIPROPHEADER {
        dwSize: size_of::<T>() as u32,
        dwHeaderSize: size_of::<DIPROPHEADER>() as u32,
        dwObj: obj,
        dwHow: how,
    }
}

/// Whether the device has an object at this offset of our data format.
fn has_object(device: &IDirectInputDevice8W, offset: u32) -> bool {
    let mut object = DIDEVICEOBJECTINSTANCEW {
        dwSize: size_of::<DIDEVICEOBJECTINSTANCEW>() as u32,
        ..Default::default()
    };
    unsafe { device.GetObjectInfo(&mut object, offset, DIPH_BYOFFSET) }.is_ok()
}

fn hid_path(device: &IDirectInputDevice8W) -> Option<String> {
    let mut prop = DIPROPGUIDANDPATH {
        diph: header::<DIPROPGUIDANDPATH>(DIPH_DEVICE, 0),
        ..Default::default()
    };
    unsafe { device.GetProperty(property(DIPROP_GUIDANDPATH), &mut prop.diph) }.ok()?;
    Some(wide(&prop.wszPath)).filter(|p| !p.is_empty())
}

/// The serial number the device reports, if any. Opens the HID device with no access rights: enough to
/// ask for its strings, and it never conflicts with anyone reading it.
fn serial_number(path: &str) -> Option<String> {
    let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
    unsafe {
        let handle = CreateFileW(
            PCWSTR(path.as_ptr()),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            None,
        )
        .ok()?;
        let mut buffer = [0u16; 127];
        let ok = HidD_GetSerialNumberString(
            handle,
            buffer.as_mut_ptr() as *mut c_void,
            size_of_val(&buffer) as u32,
        );
        let _ = CloseHandle(handle);
        Some(wide(&buffer)).filter(|s| ok && !s.trim().is_empty())
    }
}

/// A NUL-terminated UTF-16 buffer.
fn wide(buffer: &[u16]) -> String {
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(&buffer[..len])
}

/// Axis, button and hat counts, as the device reports them now.
fn counts(device: &IDirectInputDevice8W) -> (u32, u32, u32) {
    let mut caps = DIDEVCAPS {
        dwSize: size_of::<DIDEVCAPS>() as u32,
        ..Default::default()
    };
    let _ = unsafe { device.GetCapabilities(&mut caps) };
    (caps.dwAxes, caps.dwButtons, caps.dwPOVs)
}

/// `{A36D02E0-C9F3-11CF-BFC7-444553540000}` (as in [`DeviceInfo::instance`]) back to a GUID.
fn parse_instance(s: &str) -> Option<GUID> {
    let hex: String = s.chars().filter(char::is_ascii_hexdigit).collect();
    (hex.len() == 32)
        .then(|| u128::from_str_radix(&hex, 16).ok())
        .flatten()
        .map(GUID::from_u128)
}
