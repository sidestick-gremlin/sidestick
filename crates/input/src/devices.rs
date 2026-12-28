//! Every input device the app reads, whichever way: DirectInput's sticks and the Loupedecks, listed and opened alike.

use windows::Win32::Foundation::HANDLE;

use crate::directinput::{self, DirectInput, Signals};
use crate::loupedeck::hub::{self, Reader};
use crate::{DeviceInfo, InputBackend, InputDevice, InputError, Snapshot};

/// The backends together. DirectInput's rule holds: made on the thread that reads.
#[derive(Debug)]
pub struct Devices {
    direct: DirectInput,
}

impl Devices {
    pub fn new() -> Result<Self, InputError> {
        Ok(Self {
            direct: DirectInput::new()?,
        })
    }

    /// The IDs of the devices plugged in ([`DirectInput::instance_ids`]).
    pub fn instance_ids(&self) -> Result<Vec<String>, InputError> {
        let mut ids = self.direct.instance_ids()?;
        ids.extend(hub::list().into_iter().map(|d| d.instance));
        Ok(ids)
    }

    /// [`DirectInput::layout_changed`]; a Loupedeck's never does.
    pub fn layout_changed(&self, device: &Device) -> bool {
        match device {
            Device::Direct(d) => self.direct.layout_changed(d),
            Device::Loupedeck(_) => false,
        }
    }
}

impl InputBackend for Devices {
    type Device = Device;

    fn devices(&mut self) -> Result<Vec<DeviceInfo>, InputError> {
        let mut all = self.direct.devices()?;
        all.extend(hub::list());
        Ok(all)
    }

    fn open(&mut self, info: &DeviceInfo) -> Result<Device, InputError> {
        match sidestick_core::brand::is_panel(info.vid) {
            true => Reader::open(info).map(Device::Loupedeck),
            false => self.direct.open(info).map(Device::Direct),
        }
    }
}

/// An open device.
#[derive(Debug)]
pub enum Device {
    Direct(directinput::Device),
    Loupedeck(Reader),
}

impl InputDevice for Device {
    fn info(&self) -> &DeviceInfo {
        match self {
            Device::Direct(d) => d.info(),
            Device::Loupedeck(d) => d.info(),
        }
    }

    fn poll(&mut self) -> Result<Snapshot, InputError> {
        match self {
            Device::Direct(d) => d.poll(),
            Device::Loupedeck(d) => d.poll(),
        }
    }
}

impl Signals for Device {
    fn event(&self) -> HANDLE {
        match self {
            Device::Direct(d) => d.event(),
            Device::Loupedeck(d) => d.event(),
        }
    }
}
