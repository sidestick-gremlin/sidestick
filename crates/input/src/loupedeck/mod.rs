//! The Loupedeck Live as an input device (IDEAS.md "The Loupedeck as an input device"): 12 touch keys, 6 knobs, 8 round
//! buttons and 2 touch strips, read over its USB serial port. Games never see it, so HidHide has nothing to hide.
//!
//! [`wire`] says what goes over the port, [`pad`] what it makes of the inputs, [`bar`] a strip's bar, [`keys`] and [`strips`] what
//! the screens show and when, [`draw`] their pictures (all pure, tested anywhere); on Windows [`hub`] holds the port, one thread per device, and
//! [`port`] talks to Windows.

pub mod bar;
// For the hub, its tests anywhere.
#[cfg(any(windows, test))]
mod draw;
#[cfg(windows)]
pub mod hub;
pub mod keys;
pub mod pad;
pub mod panel;
#[cfg(windows)]
mod port;
pub mod strips;
pub mod wire;

#[cfg(windows)]
pub(crate) use port::SERIAL_PORTS;
