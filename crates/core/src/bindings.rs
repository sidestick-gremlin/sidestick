//! Device bindings (DESIGN.md "Device identity"): which physical device each internal ID means on this PC.
//!
//! Profiles only name devices by internal ID. The bindings, kept per machine in their own file, link each ID
//! to a fingerprint, and [`match_devices`] finds the connected device each fingerprint belongs to.
//!
//! Matching rules:
//! - **Same device**: same USB IDs, name, controls and interface, and the same serial number (when both
//!   have one) or else the same USB path. Also the same serial, USB IDs, name and interface with other
//!   controls (changed in the vendor's software, D11), and the same serial, vendor ID, name and interface with
//!   a new product ID (a VPC save or a firmware update: the serial is the device's). Bound
//!   automatically, when it's the only candidate.
//! - **The same device on another port**: everything the same but the USB path, no serial, when there's no doubt: the
//!   only one of its model bound and the only one plugged in (D39). Bound automatically.
//! - **Maybe the same device**: the same serial with a new vendor ID or a new name (firmware update, renamed in
//!   the vendor's configurator, D3), the same name and controls with new USB IDs, the same USB IDs and name
//!   with new controls but no serial to confirm, or everything the same but the USB path of a device without
//!   serial (replugged elsewhere, D1) when there are several. Never bound automatically: the user confirms (D2, D9).
//! - Two different serial numbers are always two different devices.
//!
//! **Units** (EDGE_CASES H4): another unit of the same model may take an offline device's place ([`takes_place`]): the
//! mappings and the LED layout are the place's, the calibration the unit's, kept under its vendor ID and serial in
//! [`Bindings::units`] while no place points at it, given back when it's plugged in again. Nothing listed, nothing
//! forgotten, no expiry. A device without a serial keeps its calibration on its place: a swap can't be seen then (H11
//! catches it from the readings).

pub mod controls;
mod step;

use std::collections::BTreeMap;

use uuid::Uuid;

use crate::input::{Axis, DeviceId};
use crate::led::{Color, LedId};

/// What we know about a physical device to recognize it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fingerprint {
    pub vid: u16,
    pub pid: u16,
    /// The product name the device reports (vendor configurators can change it).
    pub name: String,
    pub serial: Option<String>,
    /// USB interface number, for composite devices (D7).
    pub interface: Option<u8>,
    /// The HID device path, which changes with the USB port.
    pub path: Option<String>,
    pub axes: Vec<Axis>,
    pub buttons: u16,
    pub hats: u8,
}

impl Fingerprint {
    /// Every control it has: its axes, buttons 1 to `buttons`, hats 1 to `hats`.
    pub fn controls(&self) -> std::collections::BTreeSet<crate::input::Control> {
        use crate::input::Control;
        let mut all: std::collections::BTreeSet<Control> =
            self.axes.iter().map(|a| Control::Axis(*a)).collect();
        all.extend((1..=self.buttons).map(Control::Button));
        all.extend((1..=self.hats).map(Control::Hat));
        all
    }

    fn same_controls(&self, other: &Self) -> bool {
        self.axes == other.axes && self.buttons == other.buttons && self.hats == other.hats
    }

    fn same_ids(&self, other: &Self) -> bool {
        self.vid == other.vid && self.pid == other.pid
    }

    /// Both report a serial number, and they differ: certainly two devices.
    fn different_serials(&self, other: &Self) -> bool {
        matches!((&self.serial, &other.serial), (Some(a), Some(b)) if a != b)
    }

    fn same_serial(&self, other: &Self) -> bool {
        matches!((&self.serial, &other.serial), (Some(a), Some(b)) if a == b)
    }

    /// Another unit of the same model (H4): the same USB IDs, name, interface and controls, both with a serial, and the
    /// serials different.
    pub fn other_unit(&self, other: &Self) -> bool {
        self.different_serials(other)
            && self.same_ids(other)
            && self.name == other.name
            && self.interface == other.interface
            && self.same_controls(other)
    }

    /// The same model, neither with a serial: only the USB port tells two of them apart.
    fn same_model_no_serial(&self, other: &Self) -> bool {
        self.serial.is_none()
            && other.serial.is_none()
            && self.same_ids(other)
            && self.name == other.name
            && self.interface == other.interface
            && self.same_controls(other)
    }

    /// `other` is the same model on another USB port, with no serial to say whether it's this very one (D39).
    pub fn on_another_port(&self, other: &Self) -> bool {
        self.same_model_no_serial(other) && self.path != other.path
    }

    /// Could be the same model, as an imported profile looks for it ("loose"; DESIGN.md "Files,
    /// storage and import / export"): the same vendor and controls; the name and product ID ignored (Virpil lets the
    /// user change both).
    pub fn loose_model(&self, other: &Self) -> bool {
        self.vid == other.vid && self.same_controls(other)
    }

    /// The key its unit's calibration is kept under: its vendor ID and serial. None without a serial.
    pub fn unit(&self) -> Option<Unit> {
        (self.serial.as_ref()).map(|s| Unit {
            vid: self.vid,
            serial: s.clone(),
        })
    }

    /// How sure we are that `other` (connected now) is the device this fingerprint was taken from.
    pub fn similarity(&self, other: &Self) -> Similarity {
        if self.different_serials(other) {
            return Similarity::Different;
        }
        let same_ids = self.same_ids(other);
        let same_name = self.name == other.name;
        let same_controls = self.same_controls(other);
        let same_interface = self.interface == other.interface;
        let same_place = if self.serial.is_some() && other.serial.is_some() {
            true // same serial: the USB port doesn't matter
        } else {
            self.path.is_some() && self.path == other.path
        };
        if same_ids && same_name && same_controls && same_interface && same_place {
            return Similarity::Same;
        }
        // D11: controls changed in the vendor's software. The serial, USB IDs and name still say it's this one.
        if self.same_serial(other) && same_ids && same_name && same_interface {
            return Similarity::Same;
        }
        // A new product ID with the same serial and vendor ID (a VPC save that changed the PID): still this device, the
        // serial is its own. Said with an orange notice by the caller (`Notice::DeviceUsbIdChanged`).
        if self.same_serial(other) && self.vid == other.vid && same_name && same_interface {
            return Similarity::Same;
        }
        let maybe = self.same_serial(other)
            || (same_name && same_controls)
            || (same_ids && same_name)
            || (same_ids && same_controls && same_interface && !same_place);
        if maybe {
            Similarity::Maybe
        } else {
            Similarity::Different
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Similarity {
    Different,
    /// Probably the same device, changed: ask the user.
    Maybe,
    Same,
}

/// One internal ID and the device it means.
#[derive(Debug, Clone, PartialEq)]
pub struct Binding {
    pub id: DeviceId,
    /// For display only, never used for matching.
    pub label: String,
    pub fingerprint: Fingerprint,
    /// The device's LED baseline (DESIGN.md "LED control"): the color of each listed LED while `run` runs,
    /// when no action drives it. An LED not listed is left as the device has it.
    pub leds: BTreeMap<LedId, Color>,
    /// Where its LEDs sit on the LED canvas and their names (DESIGN.md "The LED canvas", point 3: the device's, the
    /// same in every profile). An LED neither placed nor named isn't listed.
    pub led_layout: BTreeMap<LedId, LedPlace>,
    /// The device's LED groups (point 5), shared by every profile that has no copy of its own.
    pub led_groups: Vec<crate::profile::LedGroup>,
    /// A device group's color in the device's own colors, its baseline (DESIGN.md "The LED canvas", point 6):
    /// each of its LEDs without a color of its own takes it (an LED's own beats its group's, G7).
    pub group_colors: BTreeMap<crate::profile::ItemId, Color>,
    /// The next group ID to give: never given twice on this device.
    pub next_group: u32,
    /// "This device has no LEDs" (DESIGN.md "The LED canvas", point 14; EDGE_CASES G12): the user's answer in its
    /// LED setup (a Virpil rudder claims 54 addresses). Counts as set up; hidden wherever LEDs are edited.
    pub no_leds: bool,
    /// Its axes' calibration (DESIGN.md "The doctor" point 9, step 4): the device's, the same in every profile. An
    /// axis not listed isn't calibrated yet.
    pub calibration: crate::calibration::DeviceCalibration,
    /// "Ignore this device" (EDGE_CASES H14): a controller bound on sight the user never uses
    /// here (a gamepad, a wheel for another game). Its card dim, no setup asked, the doctor not watching it, and the
    /// engine leaves it out completely (never opened, never read) until the flag goes off.
    pub not_used: bool,
    /// "Buzz on each key" (DESIGN.md "The Screen action", point 10): a short hum under the finger as a touch key is pressed,
    /// while On. Only a device with a motor offers it.
    pub buzz: bool,
    /// Its color in the GUI, one of the modes' sixteen (DESIGN.md "Editing across modes", the mode tree editor's
    /// swatches): stored with it so a deleted device never shifts the others'. `None` only in a file from before it had
    /// colors, until [`Bindings::fill_colors`].
    pub color: Option<Color>,
    /// Picked in "Which device is this?" ([`crate::which_device`]): what "Not this device…" and "Not a new device…" need to
    /// take it back. None: bound on sight or by the command.
    pub pick: Option<crate::which_device::Pick>,
}

/// The longest name a device can be given: about what a card shows whole (30, not 40).
pub const MAX_LABEL: usize = 30;

/// Why a rename was refused.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RenameError {
    /// Another device here is already called that (its name as it's written).
    Taken(String),
    TooLong,
    /// Not bound any more.
    Gone,
}

/// The name a device gets from what was typed ([`Bindings::rename`]'s rule, the dialog checks it as it's typed):
/// `others` the other devices' names here, `windows` Windows' name for this one.
pub fn name_for<'a>(
    mut others: impl Iterator<Item = &'a str>,
    windows: &str,
    typed: &str,
) -> Result<String, RenameError> {
    let name = match typed.trim() {
        "" => windows.to_string(),
        n => n.to_string(),
    };
    // Windows' own name is exempt: it can be longer, and going back to it always works.
    if name != windows && name.chars().count() > MAX_LABEL {
        return Err(RenameError::TooLong);
    }
    let lower = name.to_lowercase();
    if name != windows
        && let Some(other) = others.find(|o| o.trim().to_lowercase() == lower)
    {
        return Err(RenameError::Taken(other.to_string()));
    }
    Ok(name)
}

impl Binding {
    /// Windows' name for it: the product name it reports.
    pub fn windows_name(&self) -> &str {
        &self.fingerprint.name
    }

    /// Given a name of its own (`Bindings::rename`): it differs from Windows'.
    pub fn renamed(&self) -> bool {
        self.label != self.fingerprint.name
    }

    /// Its name with Windows' after it when renamed ("LEFT (VPC Stick MT-50CM3)"): where the real name is needed too,
    /// HidHide's list and the reports (DESIGN.md "Device identity", Label).
    pub fn both_names(&self) -> String {
        match self.renamed() {
            true => format!("{} ({})", self.label, self.fingerprint.name),
            false => self.label.clone(),
        }
    }

    /// Its LED setup is done (point 14): an LED placed or named on its canvas, or "This device has no LEDs".
    /// Until then its card shows a yellow "Set up its LEDs" (G12).
    pub fn led_setup_done(&self) -> bool {
        self.no_leds || !self.led_layout.is_empty()
    }

    /// The baseline LED by LED: each LED's own color, else its group's (G7). Worked out at Switch on and when the
    /// bindings change, never on an update.
    pub fn baseline(&self) -> BTreeMap<LedId, Color> {
        let mut out = self.leds.clone();
        for g in &self.led_groups {
            if let Some(&c) = self.group_colors.get(&g.id) {
                for &led in &g.leds {
                    out.entry(led).or_insert(c);
                }
            }
        }
        out
    }
}

/// An LED on the canvas: its name ("Gear") and its place on the grid, column and row (None: in "Not placed").
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LedPlace {
    pub name: Option<String>,
    pub at: Option<(i32, i32)>,
}

/// One physical unit, by its vendor ID and serial (H4): the key its calibration is kept under.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Unit {
    pub vid: u16,
    pub serial: String,
}

/// Every binding of this PC.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Bindings {
    pub devices: Vec<Binding>,
    /// The calibrations of the units no place points at now (H4): a unit swapped out, kept for when it's plugged in
    /// again. A place's own unit keeps its calibration on the place ([`Binding::calibration`]); the file files both
    /// under the unit.
    pub units: BTreeMap<Unit, crate::calibration::DeviceCalibration>,
    /// The game telemetry add-ons' colors in the GUI, by their signature (their device ID is made from it,
    /// IDEAS.md "3b's open points"): given the first time one is seen, as a bound device's.
    pub addons: BTreeMap<String, Color>,
    /// The names the user gave add-ons (the cog's Rename…), by their signature; none: its own ("Star Citizen telemetry",
    /// worded by the GUI).
    pub addon_labels: BTreeMap<String, String>,
    /// The file each add-on needs, as the user pointed at it ("Find it…"), by their signature: an absolute path on this
    /// PC, passed as `--needs` (IDEAS.md "The MSFS add-on, its first step", point 4 (b)). Kept here: `bindings.toml` is
    /// this PC's, never in a report.
    pub addon_needs: BTreeMap<String, String>,
    /// What each add-on's last real try of its file gave, by their signature: said at the next profile load.
    pub addon_last: BTreeMap<String, crate::game::addon::LastTry>,
    /// The names of the user's each add-on reads on this PC ("Type a name": IDEAS.md, point 3), by their signature, in the
    /// order they were added: user data, not a hint.
    pub addon_typed: BTreeMap<String, Vec<crate::game::typed::TypedName>>,
    /// Each add-on's controls catalogue on this PC, by its signature ([`crate::game::controls`]): the categories, where each
    /// control sits, the add-on's own ones removed. The controls the user added are among [`Self::addon_typed`]'s.
    pub addon_controls: BTreeMap<String, crate::game::controls::Controls>,
    /// The tables of names of the user's each add-on has that couldn't be read, by their signature: written back as they
    /// were at every save, after the names read (never dropped by us).
    pub addon_typed_kept: BTreeMap<String, Vec<crate::game::typed::KeptTyped>>,
    /// The user's own values on this PC ([`crate::game::own`]), by their add-on's signature, set up or not: user data, in
    /// the order they were added.
    pub addon_values: BTreeMap<String, Vec<crate::game::own::UserValue>>,
    /// Those that couldn't be read, as [`Self::addon_typed_kept`].
    pub addon_values_kept: BTreeMap<String, Vec<crate::game::typed::KeptTyped>>,
    /// What reading the file skipped, to say once (the session log): a name of the user's it couldn't read, the rest of
    /// the file kept. The table itself stays in [`Self::addon_typed_kept`].
    pub skipped: Vec<String>,
}

impl Bindings {
    /// Binds a device to a new internal ID. A unit used here before gets its calibration back (H4).
    pub fn add(&mut self, label: String, fingerprint: Fingerprint) -> DeviceId {
        let id = DeviceId(Uuid::new_v4());
        let calibration = (fingerprint.unit())
            .and_then(|u| self.units.remove(&u))
            .unwrap_or_default();
        self.devices.push(Binding {
            id,
            label,
            fingerprint,
            leds: BTreeMap::new(),
            led_layout: BTreeMap::new(),
            led_groups: Vec::new(),
            group_colors: BTreeMap::new(),
            next_group: 1,
            no_leds: false,
            calibration,
            not_used: false,
            buzz: false,
            color: Some(self.free_color()),
            pick: None,
        });
        id
    }

    /// The first of the modes' sixteen colors no device has; all taken (seventeen devices), the least used, the
    /// first of those.
    pub fn free_color(&self) -> Color {
        let uses = |c: &Color| {
            (self.devices.iter())
                .filter(|b| b.color == Some(*c))
                .count()
                + self.addons.values().filter(|a| *a == c).count()
        };
        (crate::profile::MODE_PALETTE.iter())
            .min_by_key(|c| uses(c))
            .copied()
            .unwrap_or(crate::profile::MODE_PALETTE[0])
    }

    /// The file an add-on needs, as the user pointed at it ("Find it…"). Its `[[addon]]` table needs a color: given one if
    /// it has none yet, so the path is written. A new pick clears the last try remembered.
    pub fn set_addon_needs(&mut self, signature: &str, path: &str) {
        self.addon_color(signature);
        (self.addon_needs).insert(signature.to_string(), path.to_string());
        self.addon_last.remove(signature);
    }

    /// A name of the user's added to an add-on on this PC ("+ Add…", "Add it"), or one edited (`replacing`: its name
    /// before), its table given a color if it has none (so it's written). Refused with what's wrong: its own problems,
    /// a name already there or one of the add-on's own keys (`own`), past [`crate::game::typed::MAX_TYPED`] (the readings
    /// alone) or [`crate::game::typed::MAX_CONTROLS`] (the commands). A command is there case aside, as one of the add-on's
    /// own too (by its event); renamed, it keeps its category.
    pub fn put_typed(
        &mut self,
        own: &crate::game::addon::AddonFile,
        typed: crate::game::typed::TypedName,
        replacing: Option<&str>,
    ) -> Result<(), Vec<crate::game::typed::TypedProblem>> {
        use crate::game::typed::{MAX_CONTROLS, MAX_TYPED, TypedProblem};
        let list = self.addon_typed.get(&own.signature);
        let command = typed.kind.is_command();
        // A name to replace that isn't there (gone meanwhile): a new one, counted as such.
        let replacing = replacing.filter(|r| (list.into_iter().flatten()).any(|t| t.name == *r));
        let others = || (list.into_iter().flatten()).filter(|t| Some(t.name.as_str()) != replacing);
        let same = |t: &crate::game::typed::TypedName| {
            t.name == typed.name
                || (command && t.kind.is_command() && t.name.eq_ignore_ascii_case(&typed.name))
        };
        // Its line edited in place isn't another one of that name.
        let itself = replacing.is_some_and(|r| r.eq_ignore_ascii_case(&typed.name));
        let theirs = command && !itself && own.demo(&typed.name).is_some();
        let mut problems = typed.problems();
        // A command of the user's, only to an add-on that takes them (format 7, `typed_commands`).
        if !own.typed_names || (command && !own.typed_commands) {
            problems.push(TypedProblem::NotTaken);
        }
        let value = command && self.own_value(&own.signature, &typed.name).is_some();
        if others().any(same) || own.has_key(&typed.name) || theirs || value {
            problems.push(TypedProblem::Taken);
        }
        let alike = others().filter(|t| t.kind.is_command() == command).count();
        if replacing.is_none() && alike >= if command { MAX_CONTROLS } else { MAX_TYPED } {
            problems.push(TypedProblem::TooMany);
        }
        if !problems.is_empty() {
            return Err(problems);
        }
        if let Some(old) = replacing.filter(|_| command && !itself)
            && let Some(mine) = self.addon_controls.get_mut(&own.signature)
            && let Some(category) = mine.place_of(old).map(str::to_string)
        {
            mine.unplace(old);
            mine.place(&typed.name, &category);
        }
        self.addon_color(&own.signature);
        let list = self.addon_typed.entry(own.signature.clone()).or_default();
        match replacing.and_then(|r| list.iter().position(|t| t.name == r)) {
            Some(i) => list[i] = typed,
            None => list.push(typed),
        }
        Ok(())
    }

    /// A value of the user's own on this PC, by its name, case aside.
    pub fn own_value(&self, signature: &str, name: &str) -> Option<&crate::game::own::UserValue> {
        (self.addon_values.get(signature).into_iter().flatten())
            .find(|v| v.name.eq_ignore_ascii_case(name))
    }

    /// A value of the user's own set up in the catalogue window: `value` in place of the one of its name, whatever is still
    /// missing (its row says it). Whether it changed: only then is the file written.
    pub fn set_own_value(&mut self, signature: &str, value: &crate::game::own::UserValue) -> bool {
        let list = self.addon_values.get_mut(signature).into_iter().flatten();
        let same = |v: &&mut crate::game::own::UserValue| v.name.eq_ignore_ascii_case(&value.name);
        match list.into_iter().find(same) {
            Some(v) if v != value => {
                v.clone_from(value);
                true
            }
            _ => false,
        }
    }

    /// Takes a name of the user's away from an add-on on this PC. Whether it was there: only then is the file written.
    pub fn remove_typed(&mut self, signature: &str, name: &str) -> bool {
        let Some(list) = self.addon_typed.get_mut(signature) else {
            return false;
        };
        let before = list.len();
        list.retain(|t| t.name != name);
        let removed = list.len() != before;
        if list.is_empty() {
            self.addon_typed.remove(signature);
        }
        removed
    }

    /// Forgets an add-on's pick ("Find it…"): it connected without it, the file gone. Whether there was one: only then is
    /// the file written.
    pub fn forget_addon_needs(&mut self, signature: &str) -> bool {
        self.addon_needs.remove(signature).is_some()
    }

    /// What an add-on's last real try of its file gave, its table given a color if it has none (so it's written).
    /// Whether it changed: only then is the file written.
    pub fn set_addon_last(&mut self, signature: &str, last: crate::game::addon::LastTry) -> bool {
        if self.addon_last.get(signature) == Some(&last) {
            return false;
        }
        self.addon_color(signature);
        self.addon_last.insert(signature.to_string(), last);
        true
    }

    /// An add-on's color, given a free one the first time it's seen. Whether it was new: then the caller writes the file.
    pub fn addon_color(&mut self, signature: &str) -> (Color, bool) {
        if let Some(c) = self.addons.get(signature) {
            return (*c, false);
        }
        let c = self.free_color();
        self.addons.insert(signature.to_string(), c);
        (c, true)
    }

    /// An add-on's name in SideStick (the cog's Rename…), by its signature: `typed` trimmed, empty for its own name
    /// back (the GUI words it, in the user's language). Not another device's or add-on's.
    pub fn rename_addon(&mut self, signature: &str, typed: &str) -> Result<(), RenameError> {
        let others = (self.devices.iter().map(|b| b.label.as_str())).chain(
            (self.addon_labels.iter())
                .filter(|(s, _)| s.as_str() != signature)
                .map(|(_, l)| l.as_str()),
        );
        let name = name_for(others, "", typed)?;
        if name.is_empty() {
            self.addon_labels.remove(signature);
        } else {
            self.addon_labels.insert(signature.to_string(), name);
        }
        Ok(())
    }

    /// Gives each device without a color (a file from before colors were stored) the first free one, in the
    /// bindings' order. Whether any changed: then the caller writes the file, once.
    pub fn fill_colors(&mut self) -> bool {
        let mut changed = false;
        for i in 0..self.devices.len() {
            if self.devices[i].color.is_none() {
                self.devices[i].color = Some(self.free_color());
                changed = true;
            }
        }
        changed
    }

    /// The unit a place's calibration is filed under: its vendor ID and serial, unless another place has the same
    /// (a serial shared by every unit of a model: no use as a key, the calibration stays on the place; H4).
    pub fn unit_of(&self, b: &Binding) -> Option<Unit> {
        let u = b.fingerprint.unit()?;
        let shared = (self.devices.iter())
            .filter(|o| o.fingerprint.unit().as_ref() == Some(&u))
            .count()
            > 1;
        (!shared).then_some(u)
    }

    pub fn get(&self, id: DeviceId) -> Option<&Binding> {
        self.devices.iter().find(|b| b.id == id)
    }

    /// "Rename…" on a device's card (DESIGN.md "Device identity", Label): its name in SideStick only,
    /// trimmed, [`MAX_LABEL`] letters at most; empty gives Windows' name back. **Unique per PC**, whatever the case,
    /// except Windows' own name: going back to it always works (two twins share it until they're told apart).
    pub fn rename(&mut self, id: DeviceId, name: &str) -> Result<(), RenameError> {
        let b = self.get(id).ok_or(RenameError::Gone)?;
        let others = (self.devices.iter())
            .filter(|o| o.id != id)
            .map(|o| o.label.as_str());
        let name = name_for(others, &b.fingerprint.name, name)?;
        if let Some(b) = self.devices.iter_mut().find(|b| b.id == id) {
            b.label = name;
        }
        Ok(())
    }

    /// Points an internal ID at another device (or the same device, changed). Mappings keep working. Another unit
    /// (H4): the one leaving keeps its calibration under its serial, the one arriving gets its own back (or none).
    /// Returns false if there's no such ID.
    pub fn rebind(&mut self, id: DeviceId, fingerprint: Fingerprint) -> bool {
        let Some(i) = self.devices.iter().position(|b| b.id == id) else {
            return false;
        };
        // Parked under the unit it's filed under, taken before it leaves: a serial another place shares parks nothing,
        // or a save and read would hand it to that place (H4). Moved only when both have a
        // serial: a place with none keeps its calibration (a firmware starting to report one).
        let parked_as = self.unit_of(&self.devices[i]);
        let b = &mut self.devices[i];
        let (leaving, arriving) = (b.fingerprint.unit(), fingerprint.unit());
        if leaving.is_some() && arriving.is_some() && leaving != arriving {
            let old = std::mem::take(&mut b.calibration);
            if let Some(u) = parked_as
                && !old.is_empty()
            {
                self.units.insert(u, old);
            }
            b.calibration = (arriving.as_ref())
                .and_then(|u| self.units.remove(u))
                .unwrap_or_default();
            // Another piece of hardware: what the place was before a pick says nothing of this one.
            b.pick = None;
        }
        b.fingerprint = fingerprint;
        true
    }

    /// Unbinds an ID. Its unit's calibration stays, under its serial (H4: nothing forgotten).
    pub fn remove(&mut self, id: DeviceId) -> bool {
        let Some(i) = self.devices.iter().position(|b| b.id == id) else {
            return false;
        };
        // Under the unit it's filed under, taken before it leaves: a shared serial parks nothing (H4).
        let parked_as = self.unit_of(&self.devices[i]);
        let b = self.devices.remove(i);
        if let Some(u) = parked_as
            && !b.calibration.is_empty()
        {
            self.units.insert(u, b.calibration);
        }
        true
    }
}

/// The place another unit of the same model takes (H4): the one offline device of that model, its
/// own unit somewhere else. None when there's no such place, or several (no guessing: a card of its own, as before).
/// `offline`: the places not plugged in now. A place marked "Ignore this device" is never taken.
pub fn takes_place(
    bindings: &Bindings,
    offline: &[DeviceId],
    connected: &Fingerprint,
) -> Option<DeviceId> {
    let mut places = (bindings.devices.iter())
        .filter(|b| offline.contains(&b.id) && !b.not_used)
        .filter(|b| b.fingerprint.other_unit(connected));
    match (places.next(), places.next()) {
        (Some(b), None) => Some(b.id),
        _ => None,
    }
}

/// What became of one binding, among the devices connected now (by their index in the list given).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Match {
    /// Found, for sure.
    Bound(usize),
    /// Possible devices, none certain: the user picks (or none of them).
    Ask(Vec<usize>),
    /// Not connected (D4).
    Offline,
}

/// Matches every binding against the connected devices. A connected device goes to one binding at most.
pub fn match_devices(bindings: &Bindings, connected: &[Fingerprint]) -> BTreeMap<DeviceId, Match> {
    let similarity = |b: &Binding, i: usize| b.fingerprint.similarity(&connected[i]);
    let same = |b: &Binding| -> Vec<usize> {
        (0..connected.len())
            .filter(|&i| similarity(b, i) == Similarity::Same)
            .collect()
    };

    // Certain matches first: exactly one candidate, wanted by no other binding.
    let mut taken = vec![false; connected.len()];
    let mut result = BTreeMap::new();
    let wanted_by = |i: usize| {
        bindings
            .devices
            .iter()
            .filter(|b| similarity(b, i) == Similarity::Same)
            .count()
    };
    for b in &bindings.devices {
        if let [i] = same(b)[..]
            && wanted_by(i) == 1
        {
            taken[i] = true;
            result.insert(b.id, Match::Bound(i));
        }
    }

    // One without a serial that changed port (D39): it, when it's the only one of its model bound and plugged in.
    for b in &bindings.devices {
        let alike = |f: &Fingerprint| b.fingerprint.same_model_no_serial(f);
        let plugged: Vec<usize> = (0..connected.len())
            .filter(|&i| alike(&connected[i]))
            .collect();
        let bound = (bindings.devices.iter()).filter(|o| alike(&o.fingerprint));
        if let [i] = plugged[..]
            && !taken[i]
            && !result.contains_key(&b.id)
            && bound.count() == 1
        {
            taken[i] = true;
            result.insert(b.id, Match::Bound(i));
        }
    }

    // Then everything else that could be it, among the devices left.
    for b in &bindings.devices {
        if result.contains_key(&b.id) {
            continue;
        }
        let candidates: Vec<usize> = (0..connected.len())
            .filter(|&i| !taken[i] && similarity(b, i) >= Similarity::Maybe)
            .collect();
        let m = if candidates.is_empty() {
            Match::Offline
        } else {
            Match::Ask(candidates)
        };
        result.insert(b.id, m);
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stick(serial: Option<&str>, path: &str) -> Fingerprint {
        Fingerprint {
            vid: 0x3344,
            pid: 0x40D7,
            name: "RIGHT VPC Stick WarBRD".into(),
            serial: serial.map(Into::into),
            interface: Some(0),
            path: Some(path.into()),
            axes: vec![Axis::X, Axis::Y, Axis::Rx, Axis::Ry, Axis::Slider0],
            buttons: 30,
            hats: 0,
        }
    }

    fn bindings(fingerprints: &[Fingerprint]) -> Bindings {
        let mut b = Bindings::default();
        for f in fingerprints {
            b.add(f.name.clone(), f.clone());
        }
        b
    }

    /// A new device takes the first color no other has, so a deleted one never shifts the others';
    /// seventeen devices: the least used, the first of those.
    #[test]
    fn a_new_device_takes_the_first_free_color() {
        use crate::profile::MODE_PALETTE;
        let mut b = bindings(&[stick(None, "1"), stick(None, "2"), stick(None, "3")]);
        let colors: Vec<_> = b.devices.iter().map(|d| d.color.unwrap()).collect();
        assert_eq!(colors, MODE_PALETTE[..3]);
        b.devices.remove(1);
        b.add("new".into(), stick(None, "4"));
        assert_eq!(
            b.devices[0].color,
            Some(MODE_PALETTE[0]),
            "the others kept theirs"
        );
        assert_eq!(b.devices[2].color, Some(MODE_PALETTE[1]), "the gap taken");
        let mut many = bindings(&vec![stick(None, "x"); 17]);
        assert_eq!(
            many.devices[16].color,
            Some(MODE_PALETTE[0]),
            "all used once"
        );
        many.devices[0].color = Some(MODE_PALETTE[5]);
        assert_eq!(many.free_color(), MODE_PALETTE[0]);
    }

    fn only(bindings: &Bindings, connected: &[Fingerprint]) -> Match {
        match_devices(bindings, connected)
            .into_values()
            .next()
            .unwrap()
    }

    #[test]
    fn same_serial_on_another_port_is_the_same_device() {
        let b = bindings(&[stick(Some("A1"), "port1")]);
        assert_eq!(only(&b, &[stick(Some("A1"), "port2")]), Match::Bound(0));
    }

    #[test]
    fn a_different_serial_is_another_device() {
        let b = bindings(&[stick(Some("A1"), "port1")]);
        assert_eq!(only(&b, &[stick(Some("B2"), "port1")]), Match::Offline);
    }

    #[test]
    fn a_new_pid_with_the_same_serial_is_the_same_device() {
        // A VPC save or a firmware update that changes the PID, its controls too.
        let b = bindings(&[stick(Some("A1"), "port1")]);
        let mut updated = stick(Some("A1"), "port2");
        updated.pid = 0x40D8;
        updated.buttons = 32;
        assert_eq!(only(&b, &[updated.clone()]), Match::Bound(0));
        // A new vendor ID or a new name with it: maybe, the user confirms (D3).
        let mut vendor = updated.clone();
        vendor.vid = 0x1111;
        assert_eq!(only(&b, &[vendor]), Match::Ask(vec![0]));
        let mut renamed = updated;
        renamed.name = "My stick".into();
        assert_eq!(only(&b, &[renamed]), Match::Ask(vec![0]));
        // Without a serial to vouch for it, a new PID only asks.
        let b = bindings(&[stick(None, "port1")]);
        let mut no_serial = stick(None, "port1");
        no_serial.pid = 0x40D8;
        assert_eq!(only(&b, &[no_serial]), Match::Ask(vec![0]));
    }

    #[test]
    fn controls_changed_in_the_vendor_software_stay_bound() {
        // D11: a button added on an axis in the VPC app.
        let b = bindings(&[stick(Some("A1"), "port1")]);
        let mut changed = stick(Some("A1"), "port2");
        changed.buttons = 31;
        changed.axes.pop();
        assert_eq!(only(&b, &[changed]), Match::Bound(0));
    }

    #[test]
    fn reconfigured_device_asks() {
        // D3: the vendor's configurator changed the name and the button count.
        let b = bindings(&[stick(Some("A1"), "port1")]);
        let mut changed = stick(Some("A1"), "port1");
        changed.name = "My stick".into();
        changed.buttons = 40;
        assert_eq!(only(&b, &[changed]), Match::Ask(vec![0]));
        // Without a serial, the same USB IDs and name still point at it.
        let b = bindings(&[stick(None, "port1")]);
        let mut changed = stick(None, "port1");
        changed.buttons = 40;
        assert_eq!(only(&b, &[changed]), Match::Ask(vec![0]));
    }

    #[test]
    fn no_serial_matches_by_usb_path() {
        let b = bindings(&[stick(None, "port1")]);
        assert_eq!(only(&b, &[stick(None, "port1")]), Match::Bound(0));
        // D39: replugged elsewhere, the only one of its model: it.
        assert_eq!(only(&b, &[stick(None, "port2")]), Match::Bound(0));
        // Two bound, one plugged in on a new port: either could be it, ask (D1).
        let b = bindings(&[stick(None, "port1"), stick(None, "port2")]);
        let m = match_devices(&b, &[stick(None, "port3")]);
        assert!(m.values().all(|m| *m == Match::Ask(vec![0])));
        // The other one on its own port: still two bound, still asked.
        let m = match_devices(&b, &[stick(None, "port1"), stick(None, "port3")]);
        let ids: Vec<DeviceId> = b.devices.iter().map(|d| d.id).collect();
        assert_eq!(m[&ids[0]], Match::Bound(0));
        assert_eq!(m[&ids[1]], Match::Ask(vec![1]));
        // Changed too, or a serial on one side only: asked.
        let b = bindings(&[stick(None, "port1")]);
        let mut changed = stick(None, "port2");
        changed.buttons = 31;
        assert_eq!(only(&b, &[changed]), Match::Ask(vec![0]));
        assert_eq!(only(&b, &[stick(Some("A1"), "port2")]), Match::Ask(vec![0]));
    }

    #[test]
    fn identical_devices_without_serial_keep_their_ports() {
        let b = bindings(&[stick(None, "port1"), stick(None, "port2")]);
        let m = match_devices(&b, &[stick(None, "port2"), stick(None, "port1")]);
        let ids: Vec<DeviceId> = b.devices.iter().map(|d| d.id).collect();
        assert_eq!(m[&ids[0]], Match::Bound(1));
        assert_eq!(m[&ids[1]], Match::Bound(0));
    }

    #[test]
    fn two_candidates_never_auto_pick() {
        // D2: bound without a serial, and two identical devices appear on new ports.
        let b = bindings(&[stick(None, "port1")]);
        let m = only(&b, &[stick(None, "port2"), stick(None, "port3")]);
        assert_eq!(m, Match::Ask(vec![0, 1]));
    }

    #[test]
    fn a_device_goes_to_one_binding_only() {
        // Bound twice by mistake: neither is certain.
        let b = bindings(&[stick(Some("A1"), "port1"), stick(Some("A1"), "port1")]);
        let m = match_devices(&b, &[stick(Some("A1"), "port1")]);
        assert!(m.values().all(|m| *m == Match::Ask(vec![0])));
    }

    #[test]
    fn a_certain_match_is_not_offered_again() {
        let mut other = stick(None, "port9");
        other.pid = 0x40D8; // same name and controls as the stick: a "maybe" for its binding
        let b = bindings(&[stick(Some("A1"), "port1"), other.clone()]);
        let m = match_devices(&b, &[stick(Some("A1"), "port1")]);
        let ids: Vec<DeviceId> = b.devices.iter().map(|d| d.id).collect();
        assert_eq!(m[&ids[0]], Match::Bound(0));
        assert_eq!(m[&ids[1]], Match::Offline);
    }

    #[test]
    fn unrelated_device_is_different() {
        let mut rudder = stick(None, "port1");
        rudder.pid = 0x01F9;
        rudder.name = "VPC ACE-Torq Rudder".into();
        rudder.axes = vec![Axis::Z];
        rudder.buttons = 0;
        rudder.path = Some("port7".into());
        assert_eq!(
            stick(None, "port1").similarity(&rudder),
            Similarity::Different
        );
    }

    #[test]
    fn rebind_keeps_the_id() {
        let mut b = bindings(&[stick(Some("A1"), "port1")]);
        let id = b.devices[0].id;
        assert!(b.rebind(id, stick(Some("B2"), "port2")));
        assert_eq!(b.get(id).unwrap().fingerprint.serial.as_deref(), Some("B2"));
        assert!(b.remove(id));
        assert!(b.get(id).is_none());
    }

    fn skipped(axis: Axis) -> crate::calibration::DeviceCalibration {
        [(axis, crate::calibration::AxisSetupState::Skipped)].into()
    }

    #[test]
    fn another_unit_takes_the_one_offline_place_of_its_model() {
        // H4: a spare, a stick back from repair.
        let b = bindings(&[stick(Some("A1"), "port1")]);
        let place = b.devices[0].id;
        let other = stick(Some("B2"), "port2");
        assert_eq!(takes_place(&b, &[place], &other), Some(place));
        // Plugged in, the place is its own unit's: the other one is a second device.
        assert_eq!(takes_place(&b, &[], &other), None);
        // No serial to tell: the same unit for us, the matcher's.
        assert_eq!(takes_place(&b, &[place], &stick(None, "port2")), None);
        // Another model: a card of its own.
        let mut throttle = other.clone();
        throttle.pid = 0x0196;
        assert_eq!(takes_place(&b, &[place], &throttle), None);
        // "Ignore this device": never taken.
        let mut unused = b.clone();
        unused.devices[0].not_used = true;
        assert_eq!(takes_place(&unused, &[place], &other), None);
    }

    #[test]
    fn two_offline_places_of_the_model_are_no_guess() {
        let b = bindings(&[stick(Some("A1"), "port1"), stick(Some("A2"), "port2")]);
        let offline: Vec<DeviceId> = b.devices.iter().map(|d| d.id).collect();
        assert_eq!(takes_place(&b, &offline, &stick(Some("B3"), "port3")), None);
        // One of them plugged in: the other is the only place.
        assert_eq!(
            takes_place(&b, &offline[1..], &stick(Some("B3"), "port3")),
            Some(offline[1])
        );
    }

    #[test]
    fn a_unit_keeps_its_calibration_when_it_leaves_and_gets_it_back() {
        let mut b = bindings(&[stick(Some("A1"), "port1")]);
        let place = b.devices[0].id;
        b.devices[0].calibration = skipped(Axis::X);
        // B2 takes the place: nothing calibrated, A1's kept.
        assert!(b.rebind(place, stick(Some("B2"), "port2")));
        assert!(b.get(place).unwrap().calibration.is_empty());
        b.devices[0].calibration = skipped(Axis::Y);
        // A1 back in its place: its own again, B2's kept.
        assert!(b.rebind(place, stick(Some("A1"), "port1")));
        assert_eq!(b.get(place).unwrap().calibration, skipped(Axis::X));
        // B2 back with a card of its own: its calibration too.
        let id = b.add("B2".into(), stick(Some("B2"), "port2"));
        assert_eq!(b.get(id).unwrap().calibration, skipped(Axis::Y));
        assert!(b.units.is_empty());
        // Unbound: kept under its serial.
        assert!(b.remove(id));
        assert_eq!(b.units.len(), 1);
        // The same unit changed (a new port): nothing moves.
        assert!(b.rebind(place, stick(Some("A1"), "port9")));
        assert_eq!(b.get(place).unwrap().calibration, skipped(Axis::X));
    }

    /// H4: a place with no serial pointed at a device with one (a firmware starting to report one)
    /// kept nothing.
    #[test]
    fn a_place_without_a_serial_keeps_its_calibration_when_one_appears() {
        let mut b = bindings(&[stick(None, "port1")]);
        let place = b.devices[0].id;
        b.devices[0].calibration = skipped(Axis::X);
        assert!(b.rebind(place, stick(Some("A1"), "port1")));
        assert_eq!(b.get(place).unwrap().calibration, skipped(Axis::X));
        assert!(b.units.is_empty());
    }
    #[test]
    fn a_device_is_renamed_unique_and_cleared_back_to_windows_name() {
        let left = stick(Some("L"), "a");
        let mut b = bindings(&[left.clone(), stick(Some("R"), "b")]);
        let (one, two) = (b.devices[0].id, b.devices[1].id);
        // Two of the same model: one name, which is the problem.
        assert_eq!(b.devices[0].label, b.devices[1].label);
        b.rename(one, "  LEFT ").unwrap();
        assert_eq!(b.get(one).unwrap().label, "LEFT");
        assert!(b.get(one).unwrap().renamed());
        assert_eq!(
            b.get(one).unwrap().both_names(),
            "LEFT (RIGHT VPC Stick WarBRD)"
        );
        // Taken, whatever the case.
        assert_eq!(
            b.rename(two, "left"),
            Err(RenameError::Taken("LEFT".into()))
        );
        // Its own name again, the same: fine.
        b.rename(one, "Left").unwrap();
        // Too long.
        assert_eq!(
            b.rename(two, &"x".repeat(MAX_LABEL + 1)),
            Err(RenameError::TooLong)
        );
        b.rename(two, &"x".repeat(MAX_LABEL)).unwrap();
        // Cleared: Windows' name back, even though another device has it.
        b.rename(two, "RIGHT VPC Stick WarBRD").unwrap();
        b.rename(one, "").unwrap();
        assert_eq!(b.get(one).unwrap().label, left.name);
        assert!(!b.get(one).unwrap().renamed());
        assert_eq!(b.get(one).unwrap().both_names(), left.name);
        assert_eq!(
            b.rename(DeviceId(uuid::Uuid::nil()), "x"),
            Err(RenameError::Gone)
        );
    }

    #[test]
    fn a_long_windows_name_comes_back_when_cleared() {
        // "Turtle Beach VelocityOne Flight" is 31 letters: over the cap, still Windows' own.
        let long = "x".repeat(MAX_LABEL + 5);
        let mut s = stick(Some("L"), "a");
        s.name = long.clone();
        let mut b = bindings(&[s]);
        let id = b.devices[0].id;
        b.rename(id, "LEFT").unwrap();
        b.rename(id, "").unwrap();
        assert_eq!(b.get(id).unwrap().label, long);
        assert!(!b.get(id).unwrap().renamed());
        // Typed whole, it's Windows' name too: fine. One letter more is a name of our own: too long.
        b.rename(id, &long).unwrap();
        assert_eq!(b.rename(id, &format!("{long}y")), Err(RenameError::TooLong));
    }

    #[test]
    fn a_new_fingerprint_keeps_the_name_given() {
        let mut b = bindings(&[stick(Some("L"), "a")]);
        let id = b.devices[0].id;
        b.rename(id, "LEFT").unwrap();
        // The engine's refresh after a reconnect (another USB path).
        assert!(b.rebind(id, stick(Some("L"), "c")));
        assert_eq!(b.get(id).unwrap().label, "LEFT");
    }
}
