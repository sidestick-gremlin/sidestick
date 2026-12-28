//! "Tell them apart", its words without egui (tested anywhere; the window is `tell_apart.rs`): the title and the prompt
//! under it, from the picks so far (`sidestick_core::tell_apart::Naming`) and the card that moved last. Sketch
//! `docs/gui/tell-them-apart.html`.

use sidestick_core::tell_apart::Naming;

/// The title's key: which is which (the dropdown), or name each one (the name fields: D20).
pub fn title(n: &Naming) -> &'static str {
    match n.dropdown {
        true => "tell_apart.title",
        false => "tell_apart.title_names",
    }
}

/// The line under the title: what to do now. `moving`: the card that moved last, if any.
pub fn prompt(n: &Naming, moving: Option<usize>) -> &'static str {
    let cards = n.cards().len();
    let named = (0..cards).filter(|&k| n.named(k)).count();
    if n.ready() {
        return match cards {
            2 => "tell_apart.both_named",
            _ => "tell_apart.all_named",
        };
    }
    match moving {
        Some(k) if !n.named(k) => match n.dropdown {
            true => "tell_apart.moved_pick",
            false => "tell_apart.moved_name",
        },
        _ if named > 0 => match cards {
            2 => "tell_apart.now_the_other",
            _ => "tell_apart.now_another",
        },
        _ => "tell_apart.move_one",
    }
}

/// The foot's line: where it's remembered (the dropdown); with name fields, that the mappings stay with each device as it
/// is (a user who mapped both "VPC WarBRD" checks them after).
pub fn foot(n: &Naming) -> &'static str {
    match n.dropdown {
        true => "tell_apart.remembered",
        false => "tell_apart.mappings_stay",
    }
}

/// Every key this module can give, for the translation test.
pub const KEYS: [&str; 11] = [
    "tell_apart.title",
    "tell_apart.title_names",
    "tell_apart.both_named",
    "tell_apart.all_named",
    "tell_apart.moved_pick",
    "tell_apart.moved_name",
    "tell_apart.now_the_other",
    "tell_apart.now_another",
    "tell_apart.move_one",
    "tell_apart.remembered",
    "tell_apart.mappings_stay",
];

#[cfg(test)]
mod tests {
    use super::*;
    use sidestick_core::bindings::{Bindings, Fingerprint};
    use sidestick_core::tell_apart::{cards, twins_of};

    fn naming(labels: &[&str]) -> Naming {
        let mut b = Bindings::default();
        for (i, l) in labels.iter().enumerate() {
            b.add(
                (*l).into(),
                Fingerprint {
                    vid: 1,
                    pid: 2,
                    name: "VPC WarBRD".into(),
                    serial: None,
                    interface: None,
                    path: Some(format!("port{i}")),
                    axes: Vec::new(),
                    buttons: 4,
                    hats: 0,
                },
            );
        }
        let ids = twins_of(&b, b.devices[0].id);
        let listed: Vec<_> = (ids.iter())
            .map(|id| (Some(*id), b.get(*id).unwrap().fingerprint.clone()))
            .collect();
        Naming::new(&b, &ids, cards(&ids, &listed))
    }

    #[test]
    fn the_prompt_follows_the_picks() {
        let mut n = naming(&["Left", "Right"]);
        let right = n.labels().nth(1).unwrap().0;
        assert_eq!(title(&n), "tell_apart.title");
        assert_eq!(prompt(&n, None), "tell_apart.move_one");
        assert_eq!(prompt(&n, Some(0)), "tell_apart.moved_pick");
        n.pick(0, right);
        assert_eq!(prompt(&n, Some(0)), "tell_apart.both_named");
        assert_eq!(foot(&n), "tell_apart.remembered");
    }

    #[test]
    fn name_fields_say_the_mappings_stay() {
        let mut n = naming(&["VPC WarBRD", "VPC WarBRD", "VPC WarBRD"]);
        assert_eq!(title(&n), "tell_apart.title_names");
        assert_eq!(prompt(&n, Some(1)), "tell_apart.moved_name");
        n.name(1, "Left");
        assert_eq!(prompt(&n, Some(1)), "tell_apart.now_another");
        assert_eq!(foot(&n), "tell_apart.mappings_stay");
    }
}
