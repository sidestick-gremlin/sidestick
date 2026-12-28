//! One step of home's Ctrl+Z on `bindings.toml` (a rename of a name of the user's, an LED group's delete) taken back or
//! done again **on the file as it is now**: only what the step changed, part by part, so what was written since by
//! other paths stays (a calibration, a fingerprint refresh, another name added on another profile: the whole file put
//! back would lose them).

use std::collections::BTreeMap;

use super::{Binding, Bindings};

impl Bindings {
    /// A name of the user's the step would write over, changed since by another path (a rename L:A → L:B, a new L:A
    /// made on another profile, then the rename's Ctrl+Z): its name, for a refusal before anything is written. `None`:
    /// [`Self::with_step`] loses nothing of the user's.
    pub fn step_clash(&self, from: &Bindings, to: &Bindings) -> Option<String> {
        list_clash(&self.addon_typed, &from.addon_typed, &to.addon_typed, |t| {
            &t.name
        })
        .or_else(|| {
            let (now, from, to) = (&self.addon_values, &from.addon_values, &to.addon_values);
            list_clash(now, from, to, |v| &v.name)
        })
    }

    /// These bindings (the file now) with one step's change made again from `from` to `to`: `from` its after and `to`
    /// its before for a Ctrl+Z, the other way for a Ctrl+Y. A part the step didn't change keeps its value now; a part it
    /// changed takes `to`'s: a device field by field, an add-on's map entry by entry, its names of the user's name by
    /// name.
    pub fn with_step(&self, from: &Bindings, to: &Bindings) -> Bindings {
        // Every part named: a new one is a compile error here until it is merged too.
        let Bindings {
            devices: _,
            units: _,
            addons: _,
            addon_labels: _,
            addon_needs: _,
            addon_last: _,
            addon_typed: _,
            addon_typed_kept: _,
            addon_controls: _,
            addon_values: _,
            addon_values_kept: _,
            skipped: _,
        } = self;
        let mut now = self.clone();
        devices(&mut now.devices, &from.devices, &to.devices);
        map(&mut now.units, &from.units, &to.units);
        map(&mut now.addons, &from.addons, &to.addons);
        map(&mut now.addon_labels, &from.addon_labels, &to.addon_labels);
        map(&mut now.addon_needs, &from.addon_needs, &to.addon_needs);
        map(&mut now.addon_last, &from.addon_last, &to.addon_last);
        let signatures = (from.addon_controls.keys()).chain(to.addon_controls.keys());
        for s in signatures
            .cloned()
            .collect::<std::collections::BTreeSet<_>>()
        {
            let none = crate::game::controls::Controls::default();
            let f = from.addon_controls.get(&s).unwrap_or(&none);
            let t = to.addon_controls.get(&s).unwrap_or(&none);
            let mine = now.addon_controls.entry(s.clone()).or_default();
            map(&mut mine.placed, &f.placed, &t.placed);
            map(&mut mine.categories, &f.categories, &t.categories);
            mine.removed
                .retain(|r| t.removed.contains(r) || !f.removed.contains(r));
            mine.removed
                .extend(t.removed.difference(&f.removed).cloned());
            if mine.is_empty() {
                now.addon_controls.remove(&s);
            }
        }
        let name = |t: &crate::game::typed::TypedName| t.name.clone();
        lists(
            &mut now.addon_typed,
            &from.addon_typed,
            &to.addon_typed,
            name,
        );
        let name = |v: &crate::game::own::UserValue| v.name.clone();
        lists(
            &mut now.addon_values,
            &from.addon_values,
            &to.addon_values,
            name,
        );
        for (now, from, to) in [
            (
                &mut now.addon_typed_kept,
                &from.addon_typed_kept,
                &to.addon_typed_kept,
            ),
            (
                &mut now.addon_values_kept,
                &from.addon_values_kept,
                &to.addon_values_kept,
            ),
        ] {
            lists(now, from, to, |k| k.at);
            for list in now.values_mut() {
                list.sort_by_key(|k| k.at);
            }
        }
        now
    }
}

/// An item of the user's a step would write over or take away, changed since by another path: its name.
fn list_clash<T: PartialEq>(
    now: &BTreeMap<String, Vec<T>>,
    from: &BTreeMap<String, Vec<T>>,
    to: &BTreeMap<String, Vec<T>>,
    name: impl Fn(&T) -> &str,
) -> Option<String> {
    fn of<'a, T>(m: &'a BTreeMap<String, Vec<T>>, s: &str) -> &'a [T] {
        m.get(s).map_or(&[], |v| v)
    }
    for (s, list) in to {
        let (was, now) = (of(from, s), of(now, s));
        for t in list.iter().filter(|t| !was.contains(t)) {
            let mine = now.iter().find(|n| name(n) == name(t));
            if mine.is_some_and(|m| m != t) && mine != was.iter().find(|f| name(f) == name(t)) {
                return Some(name(t).to_string());
            }
        }
    }
    // The mirror: a name the step removes (the rename's Ctrl+Z takes L:B away), changed since
    // (another unit or kind): refused, never dropped.
    for (s, list) in from {
        let (goes_to, now) = (of(to, s), of(now, s));
        for f in (list.iter()).filter(|f| !goes_to.iter().any(|t| name(t) == name(f))) {
            if now.iter().any(|n| name(n) == name(f) && n != f) {
                return Some(name(f).to_string());
            }
        }
    }
    None
}

/// Each add-on's list, item by item ([`by_key`]); one left empty goes.
fn lists<T: PartialEq + Clone, K: PartialEq>(
    now: &mut BTreeMap<String, Vec<T>>,
    from: &BTreeMap<String, Vec<T>>,
    to: &BTreeMap<String, Vec<T>>,
    key: impl Fn(&T) -> K,
) {
    let signatures: std::collections::BTreeSet<&String> = from.keys().chain(to.keys()).collect();
    for s in signatures {
        let (f, t) = (from.get(s), to.get(s));
        if f == t {
            continue;
        }
        let list = now.entry(s.clone()).or_default();
        by_key(list, f.map_or(&[], |v| v), t.map_or(&[], |v| v), &key);
        if list.is_empty() {
            now.remove(s);
        }
    }
}

/// A map's entries the step changed take `to`'s (gone if `to` hasn't them); the others stay.
fn map<K: Ord + Clone, V: PartialEq + Clone>(
    now: &mut BTreeMap<K, V>,
    from: &BTreeMap<K, V>,
    to: &BTreeMap<K, V>,
) {
    for k in from.keys().chain(to.keys()).cloned().collect::<Vec<_>>() {
        match (from.get(&k), to.get(&k)) {
            (f, t) if f == t => {}
            (_, Some(v)) => {
                now.insert(k, v.clone());
            }
            (_, None) => {
                now.remove(&k);
            }
        }
    }
}

/// A list of items with a key (a name of the user's by its name): an item the step removed goes, one it added comes
/// (at its place in `to`, or last), one it changed takes `to`'s; the rest stays as it is now.
fn by_key<T: PartialEq + Clone, K: PartialEq>(
    now: &mut Vec<T>,
    from: &[T],
    to: &[T],
    key: impl Fn(&T) -> K,
) {
    for f in from {
        if !to.iter().any(|t| key(t) == key(f)) {
            now.retain(|n| key(n) != key(f));
        }
    }
    for (i, t) in to.iter().enumerate() {
        if from.iter().any(|f| f == t) {
            continue;
        }
        match now.iter_mut().find(|n| key(n) == key(t)) {
            Some(n) => *n = t.clone(),
            None => now.insert(i.min(now.len()), t.clone()),
        }
    }
}

/// The devices by their ID: one the step bound or unbound comes or goes, one it changed takes `to`'s fields that the
/// step changed, field by field (its calibration since kept when the step changed its LED groups).
fn devices(now: &mut Vec<Binding>, from: &[Binding], to: &[Binding]) {
    for f in from {
        if !to.iter().any(|t| t.id == f.id) {
            now.retain(|n| n.id != f.id);
        }
    }
    for t in to {
        let Some(f) = from.iter().find(|f| f.id == t.id) else {
            if !now.iter().any(|n| n.id == t.id) {
                now.push(t.clone());
            }
            continue;
        };
        if f == t {
            continue;
        }
        // Unbound since: left unbound (another step's, not this one's to bring back).
        let Some(n) = now.iter_mut().find(|n| n.id == t.id) else {
            continue;
        };
        // Every field named: a new one is a compile error here until it is listed below.
        let Binding {
            id: _,
            label: _,
            fingerprint: _,
            leds: _,
            led_layout: _,
            led_groups: _,
            group_colors: _,
            next_group: _,
            no_leds: _,
            calibration: _,
            not_used: _,
            buzz: _,
            color: _,
            pick: _,
        } = t;
        macro_rules! field {
            ($($name:ident),*) => {$(
                if f.$name != t.$name {
                    n.$name = t.$name.clone();
                }
            )*};
        }
        field!(
            label,
            fingerprint,
            leds,
            led_layout,
            led_groups,
            group_colors,
            next_group,
            no_leds,
            calibration,
            not_used,
            buzz,
            color,
            pick
        );
    }
}

#[cfg(test)]
mod tests;
