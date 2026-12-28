//! A value of the user's own set up in the catalogue's window (IDEAS.md "The user's own values"; the sketch
//! `docs/gui/own-values.html`): "What is it for?", an axis's two ends and "At rest", then "Try it". What's typed, what it saves
//! and what it says. Pure: no egui, tested anywhere; drawn by `catalogue_ui` (Windows).

use sidestick_core::game::addon::{AddonFile, AddonState};
use sidestick_core::game::link::Quiet;
use sidestick_core::game::own::{NotReady, UsedFor, UserValue};
use sidestick_core::game::value::Amount;

use crate::i18n::Words;
use crate::number_zone::{Typed, field_text, read};

/// One of its number fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Low,
    High,
    Rest,
}

impl Field {
    pub const ALL: [Self; 3] = [Self::Low, Self::High, Self::Rest];
}

/// The settings open under a value's row, as typed.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnForm {
    /// The value as last saved, or asked to be.
    saved: UserValue,
    low: String,
    high: String,
    rest: String,
    /// "Try it"'s number.
    pub to_try: String,
    /// "A button" or "An axis" just picked: what it opened scrolls into sight in this many frames (0: nothing to do).
    pub show: u8,
    /// How tall its settings were drawn last, and whether their end was in sight.
    drawn: (f32, bool),
    /// Its add-on takes decimals for it (a variable); an event, whole numbers only.
    decimals: bool,
    /// Its add-on had no room for its name (too many tried since Switch on): "Send" sends nothing.
    no_room: bool,
}

impl OwnForm {
    pub fn of(v: &UserValue, file: &AddonFile) -> Self {
        let mut form = Self {
            saved: v.clone(),
            low: String::new(),
            high: String::new(),
            rest: String::new(),
            to_try: String::new(),
            show: 0,
            drawn: (0.0, false),
            decimals: file.is_variable(&v.name),
            no_room: false,
        };
        form.read_back();
        form
    }

    pub fn name(&self) -> &str {
        &self.saved.name
    }

    pub fn used_for(&self) -> Option<UsedFor> {
        self.saved.used_for
    }

    /// The value as the app has it now, nothing of ours waiting: an undo or a refusal puts its numbers back in the fields.
    pub fn follow(&mut self, v: &UserValue) {
        if self.saved != *v {
            self.saved = v.clone();
            self.read_back();
        }
    }

    fn read_back(&mut self) {
        let text = |a: Option<Amount>| field_text(a.map(Amount::as_f64));
        self.low = text(self.saved.low);
        self.high = text(self.saved.high);
        self.rest = text(self.saved.at_rest);
    }

    pub fn text(&mut self, field: Field) -> &mut String {
        match field {
            Field::Low => &mut self.low,
            Field::High => &mut self.high,
            Field::Rest => &mut self.rest,
        }
    }

    fn typed(&self, field: Field) -> Typed {
        let text = match field {
            Field::Low => &self.low,
            Field::High => &self.high,
            Field::Rest => &self.rest,
        };
        self.reads(text)
    }

    /// A number a game command can't carry (past a thousand million) is no number.
    fn reads(&self, text: &str) -> Typed {
        match read(text, !self.decimals) {
            Typed::Number(x) if Amount::new(x).is_none() => Typed::Bad,
            t => t,
        }
    }

    /// "A button" or "An axis" picked: what to save, the numbers typed kept.
    pub fn pick(&mut self, used_for: UsedFor) -> Option<UserValue> {
        let mut new = self.now();
        new.used_for = Some(used_for);
        self.show = 3;
        self.saves(new)
    }

    /// Its settings drawn, this tall, their end in sight or not. Grown under an end that was in sight (an orange line more):
    /// followed, as a pick is. An end the user scrolled away from is left alone.
    pub fn drawn(&mut self, height: f32, in_sight: bool) {
        let (before, was_in_sight) = self.drawn;
        if was_in_sight && !in_sight && height > before + 0.5 && self.show == 0 {
            self.show = 3;
        }
        self.drawn = (height, in_sight);
    }

    /// A field left: what to save. None: nothing new, or what's typed is no number (the field says so, its last one kept).
    pub fn left(&mut self) -> Option<UserValue> {
        let new = self.now();
        self.saves(new)
    }

    fn saves(&mut self, new: UserValue) -> Option<UserValue> {
        (new != self.saved).then(|| {
            self.saved = new.clone();
            new
        })
    }

    /// The value with what the fields say.
    fn now(&self) -> UserValue {
        let number = |field, was| match self.typed(field) {
            Typed::Number(x) => Amount::new(x),
            Typed::Empty => None,
            Typed::Bad | Typed::NotWhole => was,
        };
        UserValue {
            low: number(Field::Low, self.saved.low),
            high: number(Field::High, self.saved.high),
            at_rest: number(Field::Rest, self.saved.at_rest),
            ..self.saved.clone()
        }
    }

    /// What "At rest" says while empty: what it will be, as the numbers typed now make it.
    pub fn rest_hint(&self) -> String {
        let rest = UserValue {
            at_rest: None,
            ..self.now()
        };
        rest.rest().to_string()
    }

    /// Whether a field is drawn orange: not a number, missing, or the one that doesn't fit.
    pub fn is_wrong(&self, field: Field) -> bool {
        match self.typed(field) {
            Typed::Bad | Typed::NotWhole => return true,
            Typed::Empty if field != Field::Rest => return true,
            _ => {}
        }
        match self.now().not_ready(true) {
            Some(NotReady::EndsSwapped) => field != Field::Rest,
            Some(NotReady::RestOutside) => field == Field::Rest,
            _ => false,
        }
    }

    /// The orange line under an axis's fields. An end missing says nothing more: its field is orange, its row says it.
    pub fn problem_words(&self, w: &Words) -> Option<String> {
        let any = |t| Field::ALL.iter().any(|f| self.typed(*f) == t);
        let key = if any(Typed::NotWhole) {
            "own.whole_only"
        } else if any(Typed::Bad) {
            "own.not_a_number"
        } else {
            match self.now().not_ready(self.decimals)? {
                NotReady::EndsSwapped => "own.swapped",
                NotReady::RestOutside => "own.rest_outside",
                NotReady::WholeOnly => "own.whole_only",
                NotReady::ToSetUp | NotReady::EndMissing => return None,
            }
        };
        Some(w.get(key, &[]))
    }

    /// The number "Send" sends. None: grayed.
    pub fn sends(&self) -> Option<Amount> {
        match self.reads(&self.to_try) {
            Typed::Number(x) => Amount::new(x),
            _ => None,
        }
    }

    /// The names its add-on had no room for since Switch on.
    pub fn told_room(&mut self, no_room: &[String]) {
        self.no_room = (no_room.iter()).any(|n| n.eq_ignore_ascii_case(self.name()));
    }

    /// Under "Try it": no room for one more name.
    pub fn no_room_words(&self, w: &Words) -> Option<String> {
        self.no_room.then(|| w.get("own.no_room", &[]))
    }

    /// Under "Try it": a number it can't take.
    pub fn try_problem(&self, w: &Words) -> Option<String> {
        match self.reads(&self.to_try) {
            Typed::NotWhole => Some(w.get("own.whole_only", &[])),
            Typed::Bad => Some(w.get("own.not_a_number", &[])),
            _ => None,
        }
    }
}

/// At the right of a value's row: "button" or "axis" once it's ready, else what's left, in orange.
pub fn row_note(w: &Words, v: &UserValue, file: &AddonFile) -> (String, bool) {
    let key = match v.not_ready(file.is_variable(&v.name)) {
        None if v.used_for == Some(UsedFor::Axis) => return (w.get("own.note_axis", &[]), false),
        None => return (w.get("own.note_button", &[]), false),
        Some(NotReady::ToSetUp) => "own.to_set_up",
        Some(NotReady::EndMissing) => "own.end_missing",
        Some(NotReady::EndsSwapped) => "own.note_ends",
        Some(NotReady::RestOutside) => "own.note_rest",
        Some(NotReady::WholeOnly) => "own.note_whole",
    };
    (w.get(key, &[]), true)
}

/// Whether "Try it" can send now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Trying {
    Ready,
    /// Off, or its game not there to see it (closed, loading, in its menus).
    #[default]
    NoGame,
    /// Its game is paused, or on its pause menu: nothing moves, nothing to watch.
    Paused,
    /// On, without its add-on in the profile.
    NotInProfile,
}

impl Trying {
    /// `state`: its add-on's.
    pub fn now(on: bool, state: Option<AddonState>) -> Self {
        match state {
            Some(AddonState::Connected { quiet: None }) if on => Self::Ready,
            Some(AddonState::Connected {
                quiet: Some(Quiet::Paused),
            }) if on => Self::Paused,
            Some(AddonState::Idle) | None if on => Self::NotInProfile,
            _ => Self::NoGame,
        }
    }

    /// Beside "Send": what to watch, or why it's grayed. The add-on's own words when it has some: SideStick knows no game.
    pub fn words(self, w: &Words, game: &str, file: &AddonFile) -> String {
        let theirs = file.typed_values.as_ref();
        let own = match self {
            Self::Ready => theirs.and_then(|t| t.watch.clone()),
            Self::NoGame => theirs.and_then(|t| t.try_when.clone()),
            Self::Paused | Self::NotInProfile => None,
        };
        let key = match self {
            Self::Ready => "own.watch",
            Self::NoGame => "own.try_when",
            Self::Paused => "own.paused",
            Self::NotInProfile => "own.not_in_profile",
        };
        own.unwrap_or_else(|| w.get(key, &[("game", game)]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file() -> AddonFile {
        AddonFile::parse(
            "format = 11\nsignature = \"fake\"\ngame = \"Fake\"\nreads = \"1\"\nexe = \"f.exe\"\n\n\
             [typed_values]\nvariables = [\"L:\"]\nwatch = \"watch the plane\"\n",
        )
        .unwrap()
    }

    fn a(v: f64) -> Option<Amount> {
        Amount::new(v)
    }

    fn types(form: &mut OwnForm, field: Field, text: &str) -> Option<UserValue> {
        *form.text(field) = text.into();
        form.left()
    }

    /// Set up field by field: each saved as it's left, a change of type loses no number.
    #[test]
    fn each_field_saves_as_it_is_left() {
        let w = Words::english();
        let mut f = OwnForm::of(&UserValue::new("COWL_SET"), &file());
        assert_eq!(f.left(), None, "nothing typed");
        assert_eq!(f.pick(UsedFor::Axis).unwrap().used_for, Some(UsedFor::Axis));
        assert_eq!(f.pick(UsedFor::Axis), None);
        assert!(f.is_wrong(Field::Low) && f.is_wrong(Field::High) && !f.is_wrong(Field::Rest));
        assert_eq!(f.problem_words(&w), None, "an end missing: its field");
        assert_eq!(types(&mut f, Field::Low, "100").unwrap().low, a(100.0));
        assert_eq!(f.left(), None, "once");
        let both = types(&mut f, Field::High, "200").unwrap();
        assert_eq!((both.low, both.high), (a(100.0), a(200.0)));
        assert_eq!(f.rest_hint(), "100");
        assert_eq!(f.pick(UsedFor::Button).unwrap().high, a(200.0));
        let back = f.pick(UsedFor::Axis).unwrap();
        assert_eq!(back, both);
        assert_eq!(types(&mut f, Field::High, "").unwrap().high, None);
    }

    /// What doesn't fit is said and never saved in place of a number: decimals on an event, no number.
    #[test]
    fn a_bad_number_is_said_not_saved() {
        let w = Words::english();
        let mut f = OwnForm::of(&UserValue::new("COWL_SET"), &file());
        f.pick(UsedFor::Axis);
        types(&mut f, Field::Low, "0");
        types(&mut f, Field::High, "10");
        for (bad, says) in [("0.5", "own.whole_only"), ("x", "own.not_a_number")] {
            assert_eq!(types(&mut f, Field::High, bad), None);
            assert!(f.is_wrong(Field::High));
            assert_eq!(f.problem_words(&w), Some(w.get(says, &[])));
        }
        assert!(types(&mut f, Field::High, "-5").is_some());
        assert!(f.is_wrong(Field::Low) && f.is_wrong(Field::High));
        assert_eq!(f.problem_words(&w), Some(w.get("own.swapped", &[])));
        types(&mut f, Field::High, "10");
        types(&mut f, Field::Rest, "11");
        assert!(f.is_wrong(Field::Rest) && !f.is_wrong(Field::High));
        assert_eq!(f.problem_words(&w), Some(w.get("own.rest_outside", &[])));
        // A variable's.
        let mut f = OwnForm::of(&UserValue::new("L:DIAL"), &file());
        f.pick(UsedFor::Axis);
        types(&mut f, Field::Low, "-0.5");
        assert_eq!(types(&mut f, Field::High, "0.5").unwrap().high, a(0.5));
        assert_eq!(f.problem_words(&w), None);
    }

    #[test]
    fn an_undo_puts_the_numbers_back() {
        let first = UserValue {
            used_for: Some(UsedFor::Axis),
            low: a(0.0),
            ..UserValue::new("COWL_SET")
        };
        let mut f = OwnForm::of(&first, &file());
        types(&mut f, Field::Low, "7");
        f.follow(&first);
        assert_eq!(f.text(Field::Low), "0");
        // The same again: what's being typed stays.
        *f.text(Field::High) = "12".into();
        f.follow(&first);
        assert_eq!(f.text(Field::High), "12");
    }

    /// A line more under settings whose end was in sight scrolls to it; one the user scrolled away from never does.
    #[test]
    fn settings_that_grow_stay_in_sight() {
        let mut f = OwnForm::of(&UserValue::new("COWL_SET"), &file());
        f.drawn(200.0, true);
        f.drawn(200.0, false);
        assert_eq!(f.show, 0, "scrolled away");
        f.drawn(225.0, false);
        assert_eq!(f.show, 0, "grown out of sight");
        f.drawn(225.0, true);
        f.drawn(250.0, false);
        assert!(f.show > 0, "grown under an end in sight");
    }

    #[test]
    fn try_it_sends_what_fits() {
        let w = Words::english();
        let mut f = OwnForm::of(&UserValue::new("COWL_SET"), &file());
        for (text, sends, says) in [
            ("", None, false),
            ("99999", a(99999.0), false),
            ("0.5", None, true),
            ("x", None, true),
            ("99999999999", None, true),
        ] {
            f.to_try = text.into();
            assert_eq!(f.sends(), sends, "{text}");
            assert_eq!(f.try_problem(&w).is_some(), says, "{text}");
        }
        f.to_try = "1".into();
        f.told_room(&["OTHER".into()]);
        assert_eq!(f.no_room_words(&w), None);
        f.told_room(&["cowl_set".into()]);
        assert!(f.no_room_words(&w).unwrap().contains("Switch off"));
        assert_eq!(f.try_problem(&w), None, "the number is fine");
        let on = |quiet| Trying::now(true, Some(AddonState::Connected { quiet }));
        assert_eq!(on(None), Trying::Ready);
        assert_eq!(on(Some(Quiet::Paused)), Trying::Paused);
        assert_eq!(on(Some(Quiet::Menu)), Trying::NoGame);
        assert_eq!(Trying::now(true, Some(AddonState::Waiting)), Trying::NoGame);
        assert_eq!(
            Trying::now(true, Some(AddonState::Idle)),
            Trying::NotInProfile
        );
        assert_eq!(Trying::now(false, Some(AddonState::Idle)), Trying::NoGame);
        let says = |t: Trying| t.words(&w, "MSFS", &file());
        assert_eq!(says(Trying::Ready), "watch the plane");
        assert_eq!(
            says(Trying::NotInProfile),
            "Switch on a profile with MSFS in it to try it"
        );
        assert_eq!(says(Trying::Paused), "MSFS is paused: resume it to try it");
        assert!(says(Trying::NoGame).contains("MSFS"), "no words of its own");
    }

    #[test]
    fn a_row_says_whats_left() {
        let w = Words::english();
        let of = |v: &UserValue| row_note(&w, v, &file());
        let mut v = UserValue::new("COWL_SET");
        assert_eq!(of(&v), ("to set up".into(), true));
        v.used_for = Some(UsedFor::Axis);
        assert_eq!(of(&v), ("an end missing".into(), true));
        (v.low, v.high) = (a(10.0), a(0.0));
        assert_eq!(of(&v), ("ends to fix".into(), true));
        (v.low, v.high) = (a(0.0), a(10.0));
        assert_eq!(of(&v), ("axis".into(), false));
        v.used_for = Some(UsedFor::Button);
        assert_eq!(of(&v), ("button".into(), false));
    }
}
