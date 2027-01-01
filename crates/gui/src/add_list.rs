//! What "+ Add" lists (DESIGN.md "The stack editor", point 1): the actions that fit the input in alphabetical order, by
//! their words in the user's language, then the add-ons by name. Its drawing is [`crate::device`]'s.

/// Where a word sorts: neither its case nor a French accent counts ("Écran" is with the E's).
pub fn place(word: &str) -> String {
    word.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'à' | 'â' | 'ä' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            c => c,
        })
        .collect()
}

/// One entry: its word, what it says on hover, why it's grayed, and what a click adds.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry<T> {
    pub word: String,
    pub hint: Option<String>,
    pub off: Option<String>,
    pub adds: T,
}

impl<T> Entry<T> {
    pub fn new(word: String, adds: T) -> Self {
        Self {
            word,
            hint: None,
            off: None,
            adds,
        }
    }

    pub fn hint(self, hint: String) -> Self {
        Self {
            hint: Some(hint),
            ..self
        }
    }

    /// Grayed, `why` on hover; it keeps its place.
    pub fn off(self, why: Option<String>) -> Self {
        Self { off: why, ..self }
    }
}

pub fn sort<T>(entries: &mut [Entry<T>]) {
    entries.sort_by_cached_key(|e| place(&e.word));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Words;

    /// The words of a button's menu, as each language sorts them.
    #[test]
    fn a_buttons_actions_are_in_alphabetical_order_in_both_languages() {
        let keys = [
            "device.add_vjoy_button",
            "device.add_key",
            "device.add_mouse",
            "device.add_switch",
            "device.add_led",
            "device.add_macro",
            "device.add_cycle",
            "device.add_brightness",
            "set_axis.add",
            "screen.add",
        ];
        let sorted = |w: Words| {
            let mut list: Vec<_> = (keys.iter())
                .map(|k| Entry::new(w.get(k, &[]), ()))
                .collect();
            sort(&mut list);
            list.into_iter().map(|e| e.word).collect::<Vec<_>>()
        };
        assert_eq!(
            sorted(Words::english()),
            [
                "Brightness",
                "Cycle",
                "Key",
                "LED",
                "Macro",
                "Mode switch",
                "Mouse",
                "Screen",
                "Set an axis to…",
                "vJoy button"
            ]
        );
        assert_eq!(
            sorted(Words::french()),
            [
                "Bouton vJoy",
                "Changement de mode",
                "Clavier",
                "Cycle",
                "Écran",
                "LED",
                "Luminosité",
                "Macro",
                "Mettre un axe à…",
                "Souris"
            ]
        );
    }
}
