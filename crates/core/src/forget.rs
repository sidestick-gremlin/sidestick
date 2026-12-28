//! "Remove this device…" (EDGE_CASES H26; DESIGN.md "The card's cog"): a device forgotten for good. The pure cuts,
//! the same for the dialog's numbers and for the delete: its stacks out of a profile (every mode, its zones), its
//! parked stacks out of a profile's archive, its binding and its unit's calibration out of the bindings.
//!
//! What other devices' stacks read of it stays (a condition, a merge, an LED action): for the profile it's then a
//! missing device, its findings say so (removing a condition's clause would change its logic
//! silently).

use crate::bindings::{Binding, Bindings};
use crate::input::DeviceId;
use crate::park::{Archive, park, read_elsewhere};
use crate::profile::Profile;

/// What one profile loses, and what stays in it reading the device.
#[derive(Debug, Clone, PartialEq)]
pub struct ProfileCut {
    /// The profile without the device.
    pub profile: Profile,
    /// Its stacks that go (every mode, the zones only it defines).
    pub stacks: usize,
    /// It was one of the profile's devices.
    pub member: bool,
    /// The places other stacks still read it (conditions, merges, LED actions, mode LEDs).
    pub stays: usize,
    /// Conditions broken by its zones going (C13).
    pub broken: usize,
}

/// The profile without `device`. `None`: the profile doesn't hold it (no stack, not a member): left as it is.
pub fn cut_profile(profile: &Profile, device: DeviceId) -> Option<ProfileCut> {
    let member = profile.device_list.iter().any(|d| d.id == device);
    let (rest, parked) = park(profile, device, "");
    let stacks = parked.stacks();
    if stacks == 0 && !member {
        return None;
    }
    let broken = crate::go::newly_broken(profile, &rest).len();
    let stays = read_elsewhere(&rest, device);
    Some(ProfileCut {
        profile: rest,
        stacks,
        member,
        stays,
        broken,
    })
}

/// Takes `device`'s parked stacks out of a profile's archive: how many went (none: the archive is left as it is).
pub fn cut_archive(archive: &mut Archive, device: DeviceId) -> Option<usize> {
    archive.take(device).map(|p| p.stacks())
}

/// Takes `device` out of the bindings, its unit's calibration kept for a later plug-in with it ([`Bindings::remove`]
/// keeps it: here it goes too). Returns the binding gone. A serial shared with another place was never a key: nothing
/// else goes.
pub fn cut_bindings(bindings: &mut Bindings, device: DeviceId) -> Option<Binding> {
    let b = bindings.get(device)?.clone();
    let unit = bindings.unit_of(&b);
    bindings.devices.retain(|d| d.id != device);
    if let Some(u) = unit {
        bindings.units.remove(&u);
    }
    Some(b)
}

#[cfg(test)]
mod tests;
