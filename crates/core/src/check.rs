//! The checks, their groups, their fixed order and what each one waits for (DESIGN.md "The doctor (Valentino)",
//! points 2 and 6).

/// One check, in the doctor's fixed order (the declaration order is the order: `Check::ALL`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Check {
    /// `bindings.toml` loads: what says which device is which. The devices' checks wait for it when it never loaded.
    BindingsRead,
    /// Our vJoy control isn't changing vJoy now: its driver restarts meanwhile, so vJoy's other checks wait.
    VjoyChanging,
    /// (1) vJoy installed, its driver enabled, its DLL and driver the same version.
    VjoyInstalled,
    /// (2) the maintained fork rather than the old abandoned vJoy.
    VjoyFork,
    /// (3) no other program holds a vJoy device the profile uses.
    VjoyFree,
    /// (4) the vJoy devices have every axis, button and hat the profile writes to.
    VjoyFits,
    /// vJoy didn't keep failing to answer this session (until "Got it"; DESIGN.md "The doctor", "A wait that keeps
    /// coming becomes a finding").
    VjoySteady,
    /// (5) HidHide installed.
    HidHideInstalled,
    /// HidHide didn't keep failing to answer this session (until "Got it").
    HidHideSteady,
    /// (6) our exe on HidHide's whitelist.
    Whitelisted,
    /// (7) the devices the profile uses hidden from games.
    DevicesHidden,
    /// (8) the devices the profile uses online.
    DevicesOnline,
    /// No device the profile uses dropped out 3 times or more this session (until "Got it"). Windows and the devices
    /// answered, not again and again (until "Got it").
    DevicesSteady,
    /// (9) no two identical devices we can't tell apart.
    DevicesDistinct,
    /// (10) every device plugged in has its axes calibrated (yellow: "Need setup"). Once vJoy and HidHide are sorted
    /// (DESIGN.md "The doctor" point 9, step 4, the onboarding: the apps, then the setup, then play).
    DevicesSetUp,
    /// (10) every device plugged in with LEDs has them set up (yellow), on the LEDs line (not the
    /// devices' line). Waits like the axes.
    LedsSetUp,
    /// (11) the LED interfaces: known, standard or unknown.
    LedInterfaces,
    /// (12) no vendor tool running that may fight us over the LEDs.
    LedVendorTools,
    /// The game telemetry's add-ons the profile uses (IDEAS.md "Step 1, PR 3", point 6): one row each, and the folders
    /// the add-ons folder holds that SideStick won't run.
    Addons,
    /// SideStick doesn't run as administrator.
    AppElevated,
    /// The game in front doesn't run as administrator (our keys and mouse can't reach it then).
    GameElevated,
    /// (13) no crash file from the last session.
    LastSession,
    /// The checkup (the deep probes and each unit's baselines, DESIGN.md "The missing helpers' planning pass"), run or not.
    Checkup,
}

impl Check {
    pub const ALL: [Check; 23] = [
        Check::BindingsRead,
        Check::VjoyChanging,
        Check::VjoyInstalled,
        Check::VjoyFork,
        Check::VjoyFree,
        Check::VjoyFits,
        Check::VjoySteady,
        Check::HidHideInstalled,
        Check::HidHideSteady,
        Check::Whitelisted,
        Check::DevicesHidden,
        Check::DevicesOnline,
        Check::DevicesSteady,
        Check::DevicesDistinct,
        Check::DevicesSetUp,
        Check::LedsSetUp,
        Check::LedInterfaces,
        Check::LedVendorTools,
        Check::Addons,
        Check::AppElevated,
        Check::GameElevated,
        Check::LastSession,
        Check::Checkup,
    ];

    /// Its section in the guide (`docs/guide`, DESIGN.md "The missing helpers' planning pass", "How it's made"): the
    /// page and the anchor, the check's name in kebab case. A test checks each one is there.
    pub fn guide(self) -> (&'static str, &'static str) {
        match self {
            Check::BindingsRead => ("devices", "bindings-read"),
            Check::VjoyChanging => ("vjoy", "vjoy-changing"),
            Check::VjoyInstalled => ("vjoy", "vjoy-installed"),
            Check::VjoyFork => ("vjoy", "vjoy-fork"),
            Check::VjoyFree => ("vjoy", "vjoy-free"),
            Check::VjoyFits => ("vjoy", "vjoy-fits"),
            Check::VjoySteady => ("vjoy", "vjoy-steady"),
            Check::HidHideInstalled => ("hidhide", "hidhide-installed"),
            Check::HidHideSteady => ("hidhide", "hidhide-steady"),
            Check::Whitelisted => ("hidhide", "whitelisted"),
            Check::DevicesHidden => ("hidhide", "devices-hidden"),
            Check::DevicesOnline => ("devices", "devices-online"),
            Check::DevicesSteady => ("devices", "devices-steady"),
            Check::DevicesDistinct => ("devices", "devices-distinct"),
            Check::DevicesSetUp => ("devices", "devices-set-up"),
            Check::LedsSetUp => ("leds", "leds-set-up"),
            Check::LedInterfaces => ("leds", "led-interfaces"),
            Check::LedVendorTools => ("leds", "led-vendor-tools"),
            Check::Addons => ("addons", "addons"),
            Check::AppElevated => ("administrator", "app-elevated"),
            Check::GameElevated => ("administrator", "game-elevated"),
            Check::LastSession => ("last-session", "last-session"),
            Check::Checkup => ("checkup", "checkup"),
        }
    }

    pub fn group(self) -> Group {
        match self {
            Check::BindingsRead => Group::Bindings,
            Check::VjoyInstalled
            | Check::VjoyChanging
            | Check::VjoyFork
            | Check::VjoyFree
            | Check::VjoyFits
            | Check::VjoySteady => Group::Vjoy,
            Check::HidHideInstalled
            | Check::HidHideSteady
            | Check::Whitelisted
            | Check::DevicesHidden => Group::HidHide,
            Check::DevicesOnline
            | Check::DevicesSteady
            | Check::DevicesDistinct
            | Check::DevicesSetUp => Group::Devices,
            Check::LedsSetUp | Check::LedInterfaces | Check::LedVendorTools => Group::Leds,
            Check::Addons => Group::Addons,
            Check::AppElevated | Check::GameElevated => Group::Administrator,
            Check::LastSession => Group::LastSession,
            Check::Checkup => Group::Checkup,
        }
    }

    /// The checks this one can't run without: while one of them fails, this one waits for the first that does
    /// ("waits for vJoy"). Only real dependencies (point 6): the rest checks on its own. A check comes after
    /// what it depends on, in [`Check::ALL`].
    pub fn depends_on(self) -> &'static [Check] {
        match self {
            Check::VjoyInstalled => &[Check::VjoyChanging],
            Check::VjoyFork | Check::VjoyFree | Check::VjoyFits | Check::Checkup => {
                &[Check::VjoyInstalled]
            }
            Check::Whitelisted => &[Check::HidHideInstalled],
            Check::DevicesHidden => &[Check::BindingsRead, Check::HidHideInstalled],
            Check::DevicesOnline | Check::DevicesSteady | Check::DevicesDistinct => {
                &[Check::BindingsRead]
            }
            // The devices' setup once both apps are sorted: HidHide hides devices and their LEDs from us until our
            // exe is on its whitelist; vJoy first anyway, for the user's order.
            Check::DevicesSetUp | Check::LedsSetUp => &[
                Check::BindingsRead,
                Check::VjoyInstalled,
                Check::Whitelisted,
            ],
            _ => &[],
        }
    }
}

/// A line of the doctor's window, in its fixed order (point 6: nothing is lifted to the top).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Group {
    /// `bindings.toml`: a card at the top of the window while it doesn't load, never a line.
    Bindings,
    Vjoy,
    HidHide,
    Devices,
    Leds,
    /// The game telemetry's add-ons (IDEAS.md "Step 1, PR 3", point 6).
    Addons,
    /// After LEDs and the add-ons.
    Administrator,
    LastSession,
    Checkup,
}

impl Group {
    pub const ALL: [Group; 9] = [
        Group::Bindings,
        Group::Vjoy,
        Group::HidHide,
        Group::Devices,
        Group::Leds,
        Group::Addons,
        Group::Administrator,
        Group::LastSession,
        Group::Checkup,
    ];

    /// Its checks, in order.
    pub fn checks(self) -> impl Iterator<Item = Check> {
        Check::ALL.into_iter().filter(move |c| c.group() == self)
    }
}
