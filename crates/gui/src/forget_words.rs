//! "Remove this device…" (EDGE_CASES H26): its dialog's lines, what goes and what stays, from its view. Pure, tested
//! anywhere; the dialog itself is in `home.rs`.

use crate::i18n::Words;
use crate::model::ForgetView;

/// What goes, one line each: each profile's stacks, the parked ones, its calibration and name, its captures.
pub fn goes(w: &Words, v: &ForgetView) -> Vec<String> {
    let mut out: Vec<String> = (v.profiles.iter())
        .map(|p| match p.stacks {
            0 => w.get("home.forget_member", &[("profile", &p.profile)]),
            n => w.count("home.forget_loses", n, &[("profile", &p.profile)]),
        })
        .collect();
    if v.parked > 0 {
        out.push(w.count("home.forget_parked", v.parked, &[]));
    }
    out.push(match v.calibrated {
        true => w.get("home.forget_calibration", &[]),
        false => w.get("home.forget_name", &[]),
    });
    out.push(match v.captures {
        0 => w.get("home.forget_history", &[]),
        n => w.count("home.forget_captures", n, &[]),
    });
    out
}

/// What stays reading it: other devices' stacks, conditions on its zones, presets naming it. Empty: nothing.
pub fn stays(w: &Words, v: &ForgetView) -> Vec<String> {
    let mut out = Vec::new();
    if v.stays > 0 {
        out.push(w.count("home.forget_stays", v.stays, &[]));
    }
    if v.broken > 0 {
        out.push(w.count("home.forget_broken", v.broken, &[]));
    }
    if !v.presets.is_empty() {
        out.push(w.get("home.forget_presets", &[("names", &v.presets.join(", "))]));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ForgetLoss;
    use sidestick_core::input::DeviceId;

    fn view() -> ForgetView {
        ForgetView {
            device: DeviceId(uuid::Uuid::nil()),
            name: "Panel".into(),
            profiles: vec![
                ForgetLoss {
                    profile: "Star Citizen".into(),
                    stacks: 41,
                },
                ForgetLoss {
                    profile: "DCS".into(),
                    stacks: 0,
                },
            ],
            parked: 1,
            stays: 2,
            broken: 0,
            presets: vec!["gears".into()],
            captures: 3,
            calibrated: true,
            plugged: false,
            unread: Vec::new(),
        }
    }

    #[test]
    fn the_dialog_says_what_goes_and_what_stays() {
        let w = Words::english();
        assert_eq!(
            goes(&w, &view()),
            [
                "Star Citizen: its 41 stacks",
                "DCS: it leaves the profile's devices",
                "1 parked stack (from a \"Remove from profile\")",
                "Its calibration, its name and its color",
                "Its 3 saved captures and its checkup history",
            ]
        );
        assert_eq!(
            stays(&w, &view()),
            [
                "2 places in the profiles still read it (conditions, LEDs, merges): a missing device there",
                "The presets that name it: gears",
            ]
        );
        let mut alone = view();
        (alone.profiles, alone.parked, alone.stays, alone.presets) = (Vec::new(), 0, 0, Vec::new());
        (alone.captures, alone.calibrated) = (0, false);
        assert_eq!(
            goes(&w, &alone),
            ["Its name and its color", "Its checkup history"]
        );
        assert!(stays(&w, &alone).is_empty());
    }
}
