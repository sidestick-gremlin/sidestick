use super::*;
use crate::model::{
    ActionLine, DeviceTab, Driver, Group, How, LedCanvas, LedSpot, ModeRef, Screens, StackView,
    Target,
};
use sidestick_core::input::{Axis, Control, DeviceId};
use sidestick_core::led::LoupedeckLed;
use sidestick_core::profile::ItemId;
use sidestick_core::screen::{ScreenId, Shows};

fn id(n: u128) -> DeviceId {
    DeviceId(uuid::Uuid::from_u128(n))
}

const DECK: u128 = 2;
const STICK: u128 = 1;

fn button(device: u128, n: u16) -> InputRef {
    InputRef {
        device: id(device),
        control: Control::Button(n),
    }
}

fn stack_at(mode: usize, input: InputRef) -> StackAt {
    StackAt {
        mode: ModeId(mode),
        input,
        block: 0,
    }
}

fn key() -> DeviceScreen {
    DeviceScreen {
        device: id(DECK),
        screen: ScreenId::Button(9),
    }
}

fn light() -> DeviceLed {
    key().light().unwrap()
}

fn led(part: KeyPart) -> LedTarget {
    LedTarget::Led(part_led(light(), part).unwrap())
}

fn show(targets: Vec<LedTarget>, color: &str) -> LedLine {
    LedLine::Show {
        targets,
        show: solid(color),
    }
}

fn solid(color: &str) -> LedState {
    LedState::Solid(color.parse().unwrap())
}

fn leds(lines: Vec<LedLine>, off: Vec<LedLine>) -> Action {
    Action::new(ActionKind::Led {
        setup: Default::default(),
        lines,
        off,
        preset: None,
        was_preset: None,
        on_press: true,
    })
}

fn mode_ref(mode: usize) -> ModeRef {
    ModeRef {
        id: ModeId(mode),
        key: ItemId(mode as u32),
        name: format!("m{mode}"),
        color: Default::default(),
    }
}

fn in_stack(at: StackAt, led: Option<(usize, Action)>, alone: bool) -> InputStack {
    InputStack {
        at,
        mode: mode_ref(at.mode.0),
        led,
        alone,
    }
}

/// The deck and the stick in the profile, `stacks` in charge.
fn view(stacks: Vec<InputStack>) -> DeviceView {
    let tab = |n: u128, label: &str| DeviceTab {
        id: id(n),
        label: label.into(),
        color: Default::default(),
        used: n != 3,
        buttons: 30,
        hats: 0,
        stacked: Vec::new(),
        addon: None,
        signature: None,
        short: String::new(),
    };
    let spots = LoupedeckLed::all().map(|l| LedSpot {
        led: sidestick_core::led::LedId::Loupedeck(l),
        name: None,
        at: None,
        group: None,
        copy_group: None,
        mode: None,
        base: None,
        used_by: None,
    });
    DeviceView {
        devices: vec![
            tab(STICK, "Stick"),
            tab(DECK, "Deck"),
            tab(3, "Out of the profile"),
        ],
        leds: vec![LedCanvas {
            device: id(DECK),
            label: "Deck".into(),
            color: Default::default(),
            spots: spots.collect(),
            groups: Vec::new(),
            copy: None,
            copy_only: Vec::new(),
            no_leds: false,
            setup_done: true,
            fixed: true,
            member: true,
        }],
        screens: Screens {
            stacks,
            ..Screens::default()
        },
        ..DeviceView::default()
    }
}

fn lit(input: InputRef, part: KeyPart, index: usize) -> KeyLit {
    KeyLit {
        on: key(),
        part,
        by: LitBy::Leds,
        looks: [None, Some(solid("red"))],
        group: None,
        preset: false,
        rank: 3,
        from: Driver::Input {
            device: "Stick".into(),
            color: Default::default(),
            control: input.control,
        },
        at: stack_at(0, input),
        index: Some(index),
        place: input,
        mode: ItemId(0),
    }
}

/// The Screen, on the key's own stack.
fn this() -> StackAt {
    stack_at(0, button(DECK, 9))
}

fn screen() -> Screen {
    Screen {
        shows: Shows::Text("Gear".into()),
        ..Screen::new(button(DECK, 9), Some(key()))
    }
}

fn pick(state: &mut LightsState, v: &DeviceView, input: InputRef) -> (Picked, Vec<Command>) {
    let mut out = Vec::new();
    let picked = state.pick(v, this(), (light(), KeyPart::Ring), input, &mut out);
    (picked, out)
}

fn edit_of(c: &Command) -> (StackAt, &StackEdit) {
    match c {
        Command::StackEdit { at, edit } => (*at, edit),
        other => panic!("{other:?}"),
    }
}

/// An LED action above the Screen in its own stack goes whole: the next edits go to the Screen's new place at once, though the view
/// still shows it at the old one; brought back by Ctrl+Z, the Screen is followed there. Its Cancel never writes over the next action.
#[test]
fn the_screen_is_followed_when_an_action_above_it_goes() {
    // LED, Screen, a vJoy button.
    let mut place = Place::default();
    let mut now = (this(), 1);
    let before = [(this(), 1)];
    assert_eq!(place.follow(&mut now, &before), (this(), 1));
    let gone = Gone {
        at: this(),
        index: 0,
        alone: false,
    };
    place.removed(&mut now, gone);
    assert_eq!(now, (this(), 0), "edits go there at once");
    // The view is behind: read at the old place, written at the new one.
    assert_eq!(place.follow(&mut now, &before), (this(), 1));
    assert!(place.moving());
    assert_eq!(now, (this(), 0));
    let after = [(this(), 0)];
    assert_eq!(place.follow(&mut now, &after), (this(), 0));
    assert!(!place.moving());
    // Ctrl+Z: the LED action is back above it.
    assert_eq!(place.follow(&mut now, &before), (this(), 1));
    assert_eq!(now, (this(), 1));
    // Under it, in another stack or another mode: it stays.
    for (at, index) in [
        (this(), 2),
        (stack_at(0, button(STICK, 1)), 0),
        (stack_at(1, button(DECK, 9)), 0),
    ] {
        let alone = false;
        place.removed(&mut now, Gone { at, index, alone });
        assert_eq!(now, (this(), 1));
        assert!(!place.moving());
    }
}

/// A stack of the same input before the Screen's, with only that LED action, goes with it: the Screen's stack is one before.
#[test]
fn the_screens_stack_moves_when_one_before_it_goes() {
    let second = StackAt { block: 1, ..this() };
    let mut place = Place::default();
    let mut now = (second, 0);
    place.follow(&mut now, &[(second, 0)]);
    let gone = |alone| Gone {
        at: this(),
        index: 0,
        alone,
    };
    place.removed(&mut now, gone(false));
    assert_eq!(now, (second, 0), "it still has another action");
    place.removed(&mut now, gone(true));
    assert_eq!(now, (this(), 0));
}

/// Two Screens in one stack: the second is told by its rank, whatever comes and goes above them.
#[test]
fn a_screen_is_known_among_its_stacks_screens() {
    let line = |index, action: Action| ActionLine {
        index,
        full: action,
        how: How::Screen {
            device: None,
            own: true,
            of: crate::model::ScreenValue::Axis,
        },
        enabled: true,
        warning: None,
        driven_by: None,
        shared: None,
    };
    let screen = || Action::new(ActionKind::Screen(screen()));
    let group = Group {
        target: Target::Screen,
        actions: vec![line(3, screen()), line(1, screen())],
        modifiers: Vec::new(),
        also: Vec::new(),
        always_wins: false,
    };
    let mut v = view(Vec::new());
    v.stack = Some(StackView {
        control: Control::Button(9),
        input: button(DECK, 9),
        merge: None,
        stepped: None,
        gone: false,
        from: mode_ref(0),
        blocks: vec![StackBlock {
            at: Some(this()),
            groups: vec![group],
            leds: vec![line(0, leds(Vec::new(), Vec::new()))],
            ..StackBlock::default()
        }],
    });
    assert_eq!(screens_of(&v, this()), [(this(), 1), (this(), 3)]);
    // A saturation or a trim is told among those, whether it shows on a key or not.
    let to = sidestick_core::output::VJoyAxis {
        device: sidestick_core::output::VJoyId(1),
        axis: Axis::X,
    };
    let trim = sidestick_core::trim::Trim::new(to.into());
    let group = &mut v.stack.as_mut().unwrap().blocks[0].groups[0];
    (group.modifiers).push(line(2, Action::new(ActionKind::Trim(trim))));
    assert_eq!(modifiers_of(&v, this()), [(this(), 2)]);
    assert_eq!(screens_of(&v, this()).len(), 2);
    assert!(screens_of(&v, stack_at(1, button(DECK, 9))).is_empty());
}

/// "×" takes the part off, the action staying for what else it lights; gone whole, and above the Screen, the Screen's place is told.
#[test]
fn a_part_is_taken_off_its_led_action() {
    let ring = led(KeyPart::Ring);
    let own = LedTarget::ThisKey(KeyPart::Ring);
    let input = button(STICK, 5);
    let both = leds(
        vec![
            show(vec![ring, led(KeyPart::Data)], "red"),
            LedLine::Wait(None),
            show(vec![ring], "blue"),
        ],
        vec![show(vec![ring], "green")],
    );
    let v = view(vec![in_stack(stack_at(0, input), Some((2, both)), false)]);
    let l = lit(input, KeyPart::Ring, 2);
    assert!(can_take_off(&v, &l));
    let mut state = LightsState::default();
    let mut out = Vec::new();
    state.take_off(&v, &l, &mut out);
    let (at, StackEdit::Replace(2, left)) = edit_of(&out[0]) else {
        panic!("{out:?}")
    };
    assert_eq!(at, stack_at(0, input));
    let (lines, off) = left.kind.led_lists();
    assert_eq!(
        lines,
        [show(vec![led(KeyPart::Data)], "red"), LedLine::Wait(None)]
    );
    assert!(off.is_empty() && state.removed.is_empty());
    // The key's own action, "This key": all it lights.
    let only = leds(vec![show(vec![own], "red")], Vec::new());
    let v = view(vec![in_stack(this(), Some((0, only.clone())), false)]);
    let l = lit(button(DECK, 9), KeyPart::Ring, 0);
    out.clear();
    state.take_off(&v, &l, &mut out);
    assert!(matches!(
        edit_of(&out[0]),
        (at, StackEdit::Remove(0)) if at == this()
    ));
    assert_eq!(state.removed.len(), 1);
    // Never from a group or a preset, nor when a condition's light would go with it.
    let from = |change: fn(&mut KeyLit)| {
        let mut l = l.clone();
        change(&mut l);
        can_take_off(&v, &l)
    };
    assert!(from(|_| {}));
    assert!(!from(|l| l.group = Some("Weapons".into())));
    assert!(!from(|l| l.preset = true));
    assert!(!from(|l| l.by = LitBy::Condition));
    assert!(!from(|l| l.index = Some(4)), "another one written by hand");
    let mut lit_too = only;
    lit_too.when.light = vec![show(vec![led(KeyPart::Data)], "red")];
    let v = view(vec![in_stack(this(), Some((0, lit_too)), false)]);
    assert!(!can_take_off(&v, &l));
}

/// "+": a new LED action where there's none, its Cancel taking it away; a line more where there's one, its Cancel putting it back.
#[test]
fn plus_lights_the_part_from_an_input() {
    let input = button(STICK, 5);
    let mut state = LightsState {
        adding: Some(KeyPart::Ring),
        ..LightsState::default()
    };
    assert_eq!(pick(&mut state, &view(vec![]), this().input).0, Picked::Own);
    let (_, out) = pick(&mut state, &view(vec![]), input);
    let (at, edit) = edit_of(&out[0]);
    assert_eq!(at, stack_at(0, input));
    assert_eq!(edit, &StackEdit::Add(NewAction::Led(led(KeyPart::Ring))));
    assert!(state.adding.is_none() && state.busy() && state.other.is_none());
    // Shown: its editor opens. Cancel: it goes.
    let new = leds(vec![show(vec![led(KeyPart::Ring)], "green")], Vec::new());
    let v = view(vec![in_stack(at, Some((1, new.clone())), false)]);
    state.follow(&v, false, false);
    assert_eq!(state.other.as_ref().unwrap().action, new);
    let out = state.cancel_other(&v, false);
    assert!(matches!(edit_of(&out[0]).1, StackEdit::Remove(1)));

    let there = leds(vec![show(vec![led(KeyPart::Data)], "red")], Vec::new());
    let v = view(vec![in_stack(at, Some((1, there.clone())), false)]);
    let (_, out) = pick(&mut state, &v, input);
    assert!(out.is_empty());
    let o = state.other.as_mut().unwrap();
    let sent = o.change(false).unwrap();
    let StackEdit::Replace(1, more) = edit_of(&sent).1 else {
        panic!("{sent:?}")
    };
    assert_eq!(more.kind.led_lists().0.len(), 2);
    let out = state.cancel_other(&v, false);
    let StackEdit::Restore(1, was) = edit_of(&out[0]).1 else {
        panic!("{out:?}")
    };
    assert_eq!(**was, there);
    // Its own light is "This key", so a copy or a preset follows.
    let round = button(DECK, 9);
    let mut out = Vec::new();
    let elsewhere = stack_at(0, input);
    state.pick(
        &view(vec![]),
        elsewhere,
        (light(), KeyPart::Data),
        round,
        &mut out,
    );
    assert_eq!(
        edit_of(&out[0]).1,
        &StackEdit::Add(NewAction::Led(LedTarget::ThisKey(KeyPart::Data)))
    );
}

/// What "+" refuses, and what it only opens: a preset's action, one turned off, one that lights the part already.
#[test]
fn plus_adds_nothing_where_it_would_surprise() {
    let input = button(STICK, 5);
    let at = stack_at(0, input);
    let mut state = LightsState::default();
    let mut v = view(vec![]);
    v.screens.steps = vec![input];
    assert!(pick(&mut state, &v, input).1.is_empty());
    assert_eq!(state.refused, Some(Refused::Steps));
    assert!(pick(&mut state, &v, button(3, 1)).1.is_empty());
    assert_eq!(state.refused, Some(Refused::Away));
    let axis = InputRef {
        device: id(STICK),
        control: Control::Axis(Axis::X),
    };
    assert!(pick(&mut state, &v, axis).1.is_empty());
    assert!(state.refused.is_none() && !state.busy());

    let data = || leds(vec![show(vec![led(KeyPart::Data)], "red")], Vec::new());
    let mut linked = data();
    if let ActionKind::Led { preset, .. } = &mut linked.kind {
        *preset = Some(sidestick_core::preset_store::PresetLink::by_name("Gear"));
    }
    let mut off = data();
    off.enabled = false;
    let has = leds(vec![show(vec![led(KeyPart::Ring)], "red")], Vec::new());
    for (action, note) in [
        (linked, Some(Note::Preset)),
        (off, Some(Note::Off)),
        (has, None),
    ] {
        // Another mode's: no question either, nothing is added.
        let theirs = stack_at(1, input);
        let v = view(vec![in_stack(theirs, Some((0, action.clone())), true)]);
        assert!(pick(&mut state, &v, input).1.is_empty());
        let o = state.other.as_mut().unwrap();
        assert_eq!((&o.action, o.note, o.at), (&action, note, theirs));
        assert!(o.change(false).is_none());
        assert!(state.cancel_other(&v, false).is_empty());
    }
    let _ = at;
}

/// On an input its mode only inherits, "+" asks whose stack takes the light (EDGE_CASES G31); a copy made for it goes with Cancel.
#[test]
fn plus_on_an_inherited_input_asks() {
    let input = button(STICK, 5);
    let theirs = stack_at(1, input);
    let there = leds(vec![show(vec![led(KeyPart::Data)], "red")], Vec::new());
    let v = view(vec![in_stack(theirs, Some((1, there)), false)]);
    let bare = view(vec![in_stack(theirs, None, false)]);
    let ask = |v: &DeviceView, answer| {
        let mut state = LightsState::default();
        assert!(pick(&mut state, v, input).1.is_empty());
        assert!(state.ask.is_some());
        let mut out = Vec::new();
        state.answer(answer, &mut out);
        (state, out)
    };
    let (state, out) = ask(&v, None);
    assert!(out.is_empty() && !state.busy());
    let (state, out) = ask(&v, Some(Answer::There));
    assert!(out.is_empty());
    assert_eq!(state.other.unwrap().at, theirs);
    let (_, out) = ask(&bare, Some(Answer::There));
    assert_eq!(edit_of(&out[0]).0, theirs);
    // Copied: the line goes in the copy, though the view still shows the other mode's.
    let (mut state, out) = ask(&v, Some(Answer::Copy));
    assert!(matches!(&out[..], [Command::CopyStack { mode, input: i }]
        if (*mode, *i) == (this().mode, input)));
    state.follow(&v, false, false);
    let o = state.other.as_mut().unwrap();
    assert_eq!(edit_of(&o.change(false).unwrap()).0, stack_at(0, input));
    let out = state.cancel_other(&v, false);
    assert!(matches!(&out[..], [Command::UseParentStack { mode, .. }] if *mode == this().mode));
    let (_, out) = ask(&v, Some(Answer::New));
    assert!(matches!(out[0], Command::NewStack { .. }));
    assert_eq!(edit_of(&out[1]).0, stack_at(0, input));
}

/// A new Screen cancelled takes away what "+" made for it on other inputs, whatever was changed since; a light only looked at stays.
#[test]
fn a_new_screen_cancelled_takes_its_lights_with_it() {
    let input = button(DECK, 15);
    let at = stack_at(0, input);
    let red = leds(vec![show(vec![led(KeyPart::Ring)], "red")], Vec::new());
    let other = leds(vec![show(vec![led(KeyPart::Data)], "red")], Vec::new());
    let shown = |a: &Action| view(vec![in_stack(at, Some((1, a.clone())), false)]);
    // None there: a new action, kept with Done, its color changed later. It goes.
    let mut state = LightsState::default();
    pick(&mut state, &view(vec![]), input);
    state.follow(&shown(&red), false, false);
    state.close_other();
    let l = lit(input, KeyPart::Ring, 1);
    state.other = Some(Other::open(&l, &(1, red.clone())));
    state.close_other();
    let out = state.undo_added(&shown(&red));
    assert_eq!(out.len(), 1);
    assert!(matches!(edit_of(&out[0]), (a, StackEdit::Remove(1)) if a == at));
    assert!(state.undo_added(&shown(&red)).is_empty(), "once");
    // One there: back as it was.
    pick(&mut state, &shown(&other), input);
    state.close_other();
    let out = state.undo_added(&shown(&red));
    let StackEdit::Restore(1, was) = edit_of(&out[0]).1 else {
        panic!("{out:?}")
    };
    assert_eq!(**was, other);
    // A copy made in this mode: the parent's again.
    let theirs = in_stack(stack_at(1, input), Some((1, other)), false);
    pick(&mut state, &view(vec![theirs]), input);
    state.answer(Some(Answer::Copy), &mut Vec::new());
    state.close_other();
    let out = state.undo_added(&shown(&red));
    assert!(matches!(&out[..], [Command::UseParentStack { .. }]));
    // Cancelled in its own editor, only looked at, or gone since: nothing.
    pick(&mut state, &shown(&leds(Vec::new(), Vec::new())), input);
    state.cancel_other(&shown(&red), false);
    state.other = Some(Other::open(&l, &(1, red.clone())));
    state.close_other();
    assert!(state.undo_added(&shown(&red)).is_empty());
    pick(&mut state, &view(vec![]), input);
    state.follow(&shown(&red), false, false);
    state.close_other();
    assert!(state.undo_added(&view(vec![])).is_empty());
}

/// The editor over the window follows Ctrl+Z, and closes once its action is gone from the profile.
#[test]
fn the_editor_over_the_window_follows_the_profile() {
    let input = button(STICK, 5);
    let at = stack_at(0, input);
    let red = leds(vec![show(vec![led(KeyPart::Ring)], "red")], Vec::new());
    let blue = leds(vec![show(vec![led(KeyPart::Ring)], "blue")], Vec::new());
    let shown = |a: &Action| view(vec![in_stack(at, Some((1, a.clone())), false)]);
    let mut state = LightsState {
        other: Some(Other::open(
            &lit(input, KeyPart::Ring, 1),
            &(1, red.clone()),
        )),
        ..LightsState::default()
    };
    state.follow(&shown(&red), false, false);
    state.other.as_mut().unwrap().action = blue.clone();
    assert!(state.other.as_mut().unwrap().change(true).is_none(), "held");
    assert!(state.other.as_mut().unwrap().change(false).is_some());
    // Still on its way: kept.
    state.follow(&shown(&red), false, false);
    assert_eq!(state.other.as_ref().unwrap().action, blue);
    state.follow(&shown(&blue), false, false);
    state.follow(&shown(&red), false, false);
    assert_eq!(state.other.as_ref().unwrap().action, red, "undone");
    state.follow(&view(vec![in_stack(at, None, false)]), false, false);
    assert!(state.other.is_none());
}

/// The winner first: the game's, a press, what's there while its input is off; among equals the Screen's own, then the last one.
#[test]
fn a_list_has_the_winner_first() {
    let (a, b, game) = (button(STICK, 1), button(STICK, 2), button(STICK, 3));
    let mut lights: Vec<_> = [a, b, game].map(|i| lit(i, KeyPart::Ring, 0)).into();
    lights[2].rank = 7;
    lights.push(lit(a, KeyPart::Data, 0));
    let mut v = view(Vec::new());
    v.screens.lit = lights;
    let mut s = screen();
    let names = |s: &Screen, v: &DeviceView| {
        (rows(v, s, (this(), 0), KeyPart::Ring).iter())
            .map(|r| r.lit.map(|l| l.at.input))
            .collect::<Vec<_>>()
    };
    assert_eq!(names(&s, &v), [Some(game), Some(b), Some(a)]);
    // Its own, on its one text: under any press.
    s.light.off = vec![show(vec![LedTarget::ThisKey(KeyPart::Ring)], "blue")];
    assert_eq!(names(&s, &v), [Some(game), Some(b), Some(a), None]);
    s.again = Some("Up".into());
    s.light.lines = vec![show(vec![LedTarget::ThisKey(KeyPart::Ring)], "white")];
    assert_eq!(names(&s, &v), [Some(game), None, Some(b), Some(a)]);
    let own = rows(&v, &s, (this(), 0), KeyPart::Ring).swap_remove(1);
    assert_eq!(own.looks, [Some(solid("blue")), Some(solid("white"))]);
    // One of them pointed at is over the Screen's own on the picture.
    let on = |pointed| stacked(&v, &s, (this(), 0), true, pointed, KeyPart::Ring);
    assert_eq!(on(None), [solid("white")]);
    let pointed = Some((stack_at(0, a), Some(0), LitBy::Leds));
    assert_eq!(on(pointed), [solid("red"), solid("white")]);
}

/// A blink's dark half shows the light under it; with a step open, what comes after the next wait isn't there yet.
#[test]
fn what_a_picture_shows() {
    let blink: LedState =
        crate::led_steps::with_look("red".parse().unwrap(), crate::led_steps::Blink::Slow);
    let stack = [blink, solid("blue")];
    let (first, next) = color(&stack, Duration::ZERO);
    let (then, _) = color(&stack, next.unwrap());
    assert_eq!(
        (first, then),
        (Some("red".parse().unwrap()), Some("blue".parse().unwrap()))
    );
    assert_eq!(color(&[], Duration::ZERO), (None, None));
    let v = view(Vec::new());
    let ring = part_led(light(), KeyPart::Ring).unwrap();
    let on = || vec![LedTarget::Led(ring)];
    let list = [show(on(), "red"), LedLine::Wait(None), show(on(), "blue")];
    let at = |step| at_step(&v, &list, step, None, ring);
    assert_eq!(at(Some(0)), Some(solid("red")));
    assert_eq!(at(Some(2)), Some(solid("blue")));
    assert_eq!(at(None), Some(solid("blue")));
}

/// The parts a click on the picture finds, and those a key has.
#[test]
fn the_parts_of_a_picture() {
    let text = screen();
    let value = Screen::new(
        InputRef {
            device: id(STICK),
            control: Control::Axis(Axis::X),
        },
        Some(key()),
    );
    assert_eq!(parts(&text), [KeyPart::Background, KeyPart::Ring]);
    assert_eq!(parts(&value), KeyPart::ALL);
    assert_eq!(part_at(&value, 0.5, 0.5), KeyPart::Data);
    assert_eq!(part_at(&text, 0.5, 0.5), KeyPart::Background);
    assert_eq!(part_at(&value, 0.5, 0.15), KeyPart::Background);
    for (x, y) in [(0.02, 0.5), (0.98, 0.5), (0.5, 0.02), (0.5, 0.98)] {
        assert_eq!(part_at(&value, x, y), KeyPart::Ring);
    }
    // A look's own ring is where it's drawn, an icon is data.
    let mut ring = value.clone();
    if let Shows::Value { look, .. } = &mut ring.shows {
        *look = ValueLook::Ring;
    }
    assert_eq!(part_at(&ring, 0.02, 0.02), KeyPart::Background);
    assert_eq!(part_at(&ring, 0.94, 0.5), KeyPart::Ring);
    let mut icon = text.clone();
    icon.shows = Shows::Icon {
        icon: "bomb".parse().unwrap(),
        name: "".into(),
    };
    assert_eq!(parts(&icon), KeyPart::ALL);
    assert_eq!(part_at(&icon, 0.5, 0.5), KeyPart::Data);
}

/// "+" lists its own input first, then the zones, found by name whatever the case; one that lights the part already isn't there.
#[test]
fn what_plus_offers() {
    let w = Words::english();
    let zone = |n| sidestick_core::profile::zone_input(n);
    let mut v = view(Vec::new());
    let on = InputRef {
        device: id(STICK),
        control: Control::Axis(Axis::Rz),
    };
    v.zones = ["Low", "Full"]
        .map(|name| crate::model::ZoneRef {
            id: ItemId(1),
            name: name.into(),
            axis: Some(on),
            range: (0.0, 1.0),
            enabled: true,
        })
        .into();
    let driver = Driver::Input {
        device: "Stick".into(),
        color: Default::default(),
        control: on.control,
    };
    v.screens.zones = vec![(zone(0), driver.clone()), (zone(1), driver)];
    let mut s = screen();
    let names = |v: &DeviceView, s: &Screen, find: &str| {
        (choices(&w, v, s, (this(), 0), "Button 9", KeyPart::Ring, find).into_iter())
            .map(|(_, name)| name)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(&v, &s, ""),
        [
            "Button 9, always",
            "Zone Full, on Stick Rz axis",
            "Zone Low, on Stick Rz axis"
        ]
    );
    assert_eq!(names(&v, &s, "LOW "), ["Zone Low, on Stick Rz axis"]);
    s.again = Some(String::new());
    assert_eq!(names(&v, &s, "button"), ["Button 9"]);
    v.screens.lit = vec![lit(zone(0), KeyPart::Ring, 0)];
    s.light.off = vec![show(vec![LedTarget::ThisKey(KeyPart::Ring)], "red")];
    assert_eq!(names(&v, &s, ""), ["Zone Full, on Stick Rz axis"]);
}
