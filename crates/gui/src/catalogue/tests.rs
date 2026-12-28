use sidestick_core::bindings::Bindings;
use sidestick_core::game::command::GameCommand;

use super::*;
use crate::model::AddonCommands;

fn file(extra: &str) -> AddonFile {
    AddonFile::parse(&format!(
        r#"
format = 9
signature = "fake"
game = "Fake game"
short = "Fake"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true
command_ways = ["one-shot", "while-held"]
value_names = {{ starts = ["AXIS"], parts = ["SET"] }}
control_category = [
  {{ key = "lights", name = "Lights", words = ["LIGHT"] }},
  {{ key = "gear", name = "Gear", words = ["GEAR"] }},
]
command = [
  {{ key = "brakes", name = "Brakes", category = "Gear", mark = "holdable" }},
  {{ key = "gear_toggle", name = "Toggle the gear", event = "GEAR_TOGGLE", category = "Gear" }},
  {{ key = "nav", name = "Nav lights", event = "NAV_LIGHTS", category = "Lights" }},
]
axis = [{{ key = "throttle", name = "Throttle", event = "AXIS_THROTTLE_SET" }}]
{extra}"#
    ))
    .unwrap()
}

/// The app's part: this PC's bindings and the view made from them.
struct Pc {
    file: AddonFile,
    list: Catalogue,
    b: Bindings,
    asks: u32,
}

impl Pc {
    fn new() -> Self {
        Self {
            file: file(""),
            list: Catalogue::parse(
                "format = 1\nsims = [\"1\"]\ndocs = \"d\"\n\n\
                 [[command_category]]\nname = \"Gear page\"\npage = \"g\"\n\
                 sends = [{ name = \"GEAR_TOGGLE\" }, { name = \"GEAR_UP\" }, { name = \"GEAR_SET\", value = true }]\n\n\
                 [[command_category]]\nname = \"Engine page\"\npage = \"e\"\n\
                 sends = [{ name = \"AXIS_THROTTLE_SET\", value = true }, { name = \"ENGINE_START\" }]\n",
            )
            .unwrap(),
            b: Bindings::default(),
            asks: 0,
        }
    }

    fn view(&self) -> CatalogueView {
        let controls = self.b.controls(&self.file, Some(&self.list));
        CatalogueView {
            device: DeviceId::game("fake"),
            game: "Fake".into(),
            file: Arc::new(self.file.clone()),
            categories: self.b.control_categories(&self.file, &controls),
            controls,
            list: Some(Arc::new(self.list.clone())),
        }
    }

    /// A click sent, done on the bindings as the app does, and its answer heard.
    fn click(&mut self, win: &mut Window, edit: Edit) -> Vec<(String, String)> {
        self.asks += 1;
        win.sent(self.asks, &edit);
        let answer = self.does(self.asks, edit);
        let view = self.view();
        let heard = win.heard(&view, std::slice::from_ref(&answer));
        assert!(win.heard(&view, &[answer]).is_empty(), "heard once");
        win.follow(&view);
        heard
    }

    /// The app's part of a click: done, and its answer.
    fn does(&mut self, ask: u32, edit: Edit) -> Answer {
        let (f, l) = (&self.file, Some(&self.list));
        let said = match edit {
            Edit::Add { name, used_for } => match self.b.add_control_for(f, l, &name, used_for) {
                Ok(()) => Said::Done,
                Err(p) => Said::Refused(Refusal::Control(p[0].clone())),
            },
            Edit::Remove { ids, sure: true } => {
                self.b.remove_controls(f, l, &ids);
                Said::Done
            }
            Edit::Remove { ids, .. } => Said::InUse(vec![InUse {
                name: ids[0].clone(),
                uses: Vec::new(),
            }]),
            Edit::Move { ids, to } => {
                let key = match to {
                    MoveTo::There(key) => key,
                    MoveTo::New(label) => self.b.new_category(f, l, &label, "Other").unwrap(),
                };
                self.b.move_controls(f, l, &ids, &key);
                Said::Done
            }
            Edit::Rename { id, to } => {
                let def = TypedName::new(&to, None, TypedKind::Command(Mark::OneShot));
                self.b.put_typed(f, def, Some(&id)).unwrap();
                Said::Done
            }
            Edit::Own(v) => {
                self.b.set_own_value(&f.signature, &v);
                Said::Done
            }
            other => panic!("{other:?}"),
        };
        Answer {
            device: DeviceId::game("fake"),
            ask,
            said,
        }
    }
}

fn add(name: &str) -> Edit {
    Edit::Add {
        name: name.into(),
        used_for: None,
    }
}

/// The user's list as lines: a category with its count, its controls under it.
fn lines(win: &Window, view: &CatalogueView) -> Vec<String> {
    (win.rows(view).iter())
        .map(|r| match r {
            Row::Category {
                label, count, shut, ..
            } => format!(
                "{} {} {count}",
                if *shut { ">" } else { "v" },
                label.unwrap_or("Other")
            ),
            Row::Empty(_) => "  empty".into(),
            Row::Control(c) => {
                format!(
                    "  {}{}",
                    c.name,
                    if win.is_new(&c.id) { " new" } else { "" }
                )
            }
        })
        .collect()
}

fn picks(win: &mut Window, view: &CatalogueView) -> Vec<String> {
    let mark = |s: &PickState| match s {
        PickState::Addable => "",
        PickState::Here => " here",
        PickState::Later => " later",
        PickState::Same => " same",
    };
    (win.pick_rows(view).iter())
        .map(|r| match r {
            PickRow::Page { page, open } => format!("{page}{}", if *open { " open" } else { "" }),
            PickRow::Name { name, state, .. } => format!("{name}{}", mark(state)),
            PickRow::AsTyped { name, state, .. } => format!("typed {name}{}", mark(state)),
            PickRow::Nothing => "nothing".into(),
        })
        .collect()
}

#[test]
fn it_opens_on_the_starting_few_and_stripes_what_is_added() {
    let mut pc = Pc::new();
    let mut win = Window::new(&pc.view());
    assert_eq!(
        lines(&win, &pc.view()),
        [
            "v Gear 2",
            "  Brakes",
            "  GEAR_TOGGLE",
            "v Lights 1",
            "  NAV_LIGHTS",
            "v Other 1",
            "  AXIS_THROTTLE_SET"
        ]
    );
    // Its category folded and a search on: the control added shows all the same.
    win.fold("gear");
    win.search = "nav".into();
    assert_eq!(lines(&win, &pc.view()), ["v Lights 1", "  NAV_LIGHTS"]);
    pc.click(&mut win, add("GEAR_UP"));
    assert_eq!(win.show.as_deref(), Some("GEAR_UP"));
    assert_eq!(
        lines(&win, &pc.view())[..4],
        ["v Gear 3", "  Brakes", "  GEAR_TOGGLE", "  GEAR_UP new"]
    );
    // Opened again: plain.
    assert!(!Window::new(&pc.view()).is_new("GEAR_UP"));
    win.fold("gear");
    assert_eq!(lines(&win, &pc.view())[0], "> Gear 3");
}

#[test]
fn the_add_ons_list() {
    let mut pc = Pc::new();
    let mut win = Window::new(&pc.view());
    assert_eq!(picks(&mut win, &pc.view()), ["0", "1"], "its pages");
    win.page = Some(0);
    assert_eq!(
        picks(&mut win, &pc.view()),
        [
            "0 open",
            "GEAR_TOGGLE here",
            "GEAR_UP",
            "GEAR_SET later",
            "1"
        ]
    );
    // Any order; a value grayed, one of the add-on's axes ticked.
    win.pick_search = "up gear".into();
    assert_eq!(picks(&mut win, &pc.view()), ["GEAR_UP", "typed up gear"]);
    win.pick_search = "set".into();
    assert_eq!(
        picks(&mut win, &pc.view()),
        [
            "AXIS_THROTTLE_SET here",
            "GEAR_SET later",
            "typed set later"
        ]
    );
    // A name it doesn't have, typed; one here already isn't offered twice.
    win.pick_search = "my_own".into();
    assert_eq!(picks(&mut win, &pc.view()), ["typed my_own"]);
    pc.click(&mut win, add("my_own"));
    assert_eq!(picks(&mut win, &pc.view()), ["nothing"]);
    // The add-on's own that were removed come back from here, "Brakes" too, in no list.
    let gone = ["key:brakes", "AXIS_THROTTLE_SET"]
        .map(String::from)
        .to_vec();
    pc.click(
        &mut win,
        Edit::Remove {
            ids: gone,
            sure: true,
        },
    );
    win.pick_search = "brakes".into();
    assert_eq!(picks(&mut win, &pc.view()), ["Brakes", "typed brakes"]);
    win.pick_search = "throttle".into();
    assert_eq!(
        picks(&mut win, &pc.view()),
        ["AXIS_THROTTLE_SET", "typed throttle"]
    );
}

#[test]
fn select_multiple_then_move_or_remove() {
    let mut pc = Pc::new();
    let mut win = Window::new(&pc.view());
    win.picking = true;
    win.click("GEAR_TOGGLE");
    win.select_multiple(true);
    assert!(!win.picking && win.open.is_none(), "one thing at a time");
    let boxes = |win: &Window, pc: &Pc| {
        let view = pc.view();
        let rows = win.rows(&view);
        match rows[0] {
            Row::Category { picked, .. } => picked,
            _ => panic!("a category first"),
        }
    };
    assert_eq!(boxes(&win, &pc), Picked::None);
    win.click("GEAR_TOGGLE");
    assert_eq!(boxes(&win, &pc), Picked::Some);
    win.pick_category(&pc.view(), "gear");
    assert_eq!(boxes(&win, &pc), Picked::All);
    // "New category…", named, takes them in one click.
    win.name(Named::NewForPicked, "");
    win.naming.as_mut().unwrap().text = " Mine ".into();
    let edit = win.named(&pc.view()).unwrap();
    assert_eq!(
        edit,
        Edit::Move {
            ids: vec!["GEAR_TOGGLE".into(), "key:brakes".into()],
            to: MoveTo::New("Mine".into())
        }
    );
    pc.click(&mut win, edit);
    assert!(win.selected.is_empty());
    assert_eq!(
        lines(&win, &pc.view())[..5],
        [
            "v Gear 0",
            "  empty",
            "v Lights 1",
            "  NAV_LIGHTS",
            "v Mine 2"
        ]
    );
    // Remove asks when something uses one: No keeps them picked, Yes removes them.
    win.click("NAV_LIGHTS");
    let edit = Window::remove(win.selected.iter().cloned().collect());
    pc.click(&mut win, edit.clone());
    assert_eq!(win.answer(false), None);
    assert!(win.question.is_none() && win.selected.len() == 1);
    pc.click(&mut win, edit);
    let sure = win.answer(true).unwrap();
    pc.click(&mut win, sure);
    assert!(win.selected.is_empty());
    assert_eq!(lines(&win, &pc.view())[2..4], ["v Lights 0", "  empty"]);
}

#[test]
fn a_name_typed_by_hand_is_asked_of_the_game_and_renamed() {
    let mut pc = Pc::new();
    let mut win = Window::new(&pc.view());
    assert_eq!(win.trial(&pc.view()), None);
    // One of the list's is the game's own: never asked.
    win.click("GEAR_TOGGLE");
    pc.click(&mut win, add("GEAR_UP"));
    assert_eq!(win.trial(&pc.view()), None);
    pc.click(&mut win, add("MY_TPYO"));
    let asked = |win: &Window, pc: &Pc| win.trial(&pc.view()).map(|d| d.name);
    assert_eq!(asked(&win, &pc).as_deref(), Some("MY_TPYO"));
    // Asked once, not each frame; not connected, nothing, then asked again; forgotten as the window closes.
    let view = pc.view();
    assert_eq!(win.asks_game(&view, false, true), None);
    assert!(matches!(win.asks_game(&view, true, true), Some(Some(_))));
    assert_eq!(win.asks_game(&view, true, true), None);
    assert_eq!(win.asks_game(&view, false, true), None);
    assert!(matches!(win.asks_game(&view, true, true), Some(Some(_))));
    assert_eq!(win.asks_game(&view, true, false), Some(None));
    let says = |win: &mut Window, name: &str, now| {
        win.game_says(Some(&(name.to_string(), None, now)));
    };
    says(&mut win, "MY_TPYO", TrialNow::Unknown);
    assert!(win.is_unknown("MY_TPYO", None));
    // Another one's settings open: it is asked instead, the first one's answer kept.
    pc.click(&mut win, add("OTHER_ONE"));
    win.click("OTHER_ONE");
    assert_eq!(asked(&win, &pc).as_deref(), Some("OTHER_ONE"));
    says(&mut win, "OTHER_ONE", TrialNow::Asked);
    assert!(win.is_unknown("MY_TPYO", None) && !win.is_unknown("OTHER_ONE", None));
    let running = BTreeSet::from(["other_one".to_string()]);
    assert!(
        win.is_unknown("OTHER_ONE", Some(&running)),
        "the running profile's"
    );
    // The typo's way out: the old name and the new, for an editor open underneath; asked again.
    win.click("MY_TPYO");
    win.name(Named::Control("MY_TPYO".into()), "MY_TPYO");
    win.naming.as_mut().unwrap().text = "MY_TYPO".into();
    let edit = win.named(&pc.view()).unwrap();
    assert_eq!(
        pc.click(&mut win, edit),
        [("MY_TPYO".to_string(), "MY_TYPO".to_string())]
    );
    assert_eq!(win.open.as_deref(), Some("MY_TYPO"));
    assert_eq!(asked(&win, &pc).as_deref(), Some("MY_TYPO"));
    // Taken: said, nothing changed.
    pc.click(&mut win, add("gear_toggle"));
    assert_eq!(win.refused, Some(Refusal::Control(TypedProblem::Taken)));
}

#[test]
fn a_name_left_empty_or_as_it_was_asks_nothing() {
    let pc = Pc::new();
    let mut win = Window::new(&pc.view());
    for (what, was, typed) in [
        (Named::NewCategory, "", "  "),
        (Named::Category("gear".into()), "Gear", "Gear"),
        (Named::Category("gear".into()), "Gear", ""),
        (Named::Control("X".into()), "X", "X"),
    ] {
        win.name(what, was);
        win.naming.as_mut().unwrap().text = typed.into();
        assert_eq!(win.named(&pc.view()), None, "{typed}");
    }
}

/// A name typed then a click elsewhere, in one frame: the name goes first and nothing is lost. The
/// window closes once the rename is answered, so the editor under it follows.
#[test]
fn a_name_typed_then_a_click_loses_neither() {
    let typing = |win: &mut Window, what, text: &str| {
        win.name(what, "");
        win.naming.as_mut().unwrap().text = text.into();
    };
    let mut pc = Pc::new();
    pc.b.add_control(&pc.file, Some(&pc.list), "MY_TPYO")
        .unwrap();
    let mut win = Window::at(&pc.view(), "MY_TPYO");
    typing(&mut win, Named::Control("MY_TPYO".into()), "MY_TYPO");
    // "Close" instead of Enter.
    let name = win.leaves(&pc.view(), true).unwrap();
    win.sent(1, &name);
    win.close();
    assert!(!win.closes(), "its answer first");
    let answer = pc.does(1, name.clone());
    let heard = win.heard(&pc.view(), &[answer]);
    assert_eq!(heard, [("MY_TPYO".to_string(), "MY_TYPO".to_string())]);
    assert!(win.closes());
    // A way picked in the settings of the one being renamed: on its new name.
    let mark = |id: &str| Edit::Mark {
        id: id.into(),
        mark: Mark::WhileHeld,
    };
    assert_eq!(Window::after(Some(&name), mark("MY_TPYO")), mark("MY_TYPO"));
    assert_eq!(Window::after(Some(&name), mark("GEAR_UP")), mark("GEAR_UP"));
    // Refused as it closes: it stays, to say so, then closes.
    let mut win = Window::new(&pc.view());
    win.sent(2, &name);
    win.close();
    let refused = Answer {
        device: DeviceId::game("fake"),
        ask: 2,
        said: Said::Refused(Refusal::Switching),
    };
    assert!(win.heard(&pc.view(), &[refused]).is_empty());
    assert!(!win.closes() && win.refused.is_some());
    win.close();
    assert!(win.closes());
    // The pen of another category, or a control: the name, then the click.
    typing(&mut win, Named::NewCategory, "Mine");
    let made = win.leaves(&pc.view(), true);
    assert_eq!(made, Some(Edit::NewCategory("Mine".into())));
    win.name(Named::Category("gear".into()), "Gear");
    assert!(win.naming.is_some());
    // Escape gives it up.
    assert_eq!(win.leaves(&pc.view(), false), None);
    assert!(win.naming.is_none());
    // A rename and an add asked in one frame: both answers heard, in one hand-over.
    let mut pc = Pc::new();
    pc.b.add_control(&pc.file, Some(&pc.list), "MY_TPYO")
        .unwrap();
    let mut win = Window::new(&pc.view());
    let add = add("GEAR_UP");
    win.sent(1, &name);
    win.sent(2, &add);
    let answers = [pc.does(1, name), pc.does(2, add)];
    assert_eq!(win.heard(&pc.view(), &answers).len(), 1);
    assert_eq!(win.show.as_deref(), Some("GEAR_UP"));
}

/// The menus from the catalogue: by category, each pick the game's own name ("Brakes" and the axes by key); an old key
/// known as the same control; what the profile sends that the catalogue lacks named, never offered.
#[test]
fn the_menus() {
    let mut pc = Pc::new();
    pc.file = file("");
    pc.b.set_control_mark(&pc.file, Some(&pc.list), "NAV_LIGHTS", Mark::WhileHeld);
    pc.b.add_control(&pc.file, Some(&pc.list), "ENGINE_START")
        .unwrap();
    pc.b.add_control(&pc.file, Some(&pc.list), "MY_OWN")
        .unwrap();
    let mut a = AddonCommands::from_catalogue(&pc.view()).unwrap();
    assert!(a.manages && a.name == "Fake");
    let groups: Vec<(Option<&str>, Vec<&str>)> = (a.groups().into_iter())
        .map(|(g, l)| (g, l.iter().map(|c| c.command.name.as_str()).collect()))
        .collect();
    assert_eq!(
        groups,
        [
            (Some("Gear"), vec!["brakes", "GEAR_TOGGLE"]),
            (Some("Lights"), vec!["NAV_LIGHTS"]),
            (None, vec!["ENGINE_START", "MY_OWN"]),
        ]
    );
    assert_eq!(a.axis_groups()[0].1[0].key, "throttle");
    assert_eq!(a.axis_label("throttle"), "AXIS_THROTTLE_SET");
    let key = |k: &str| GameCommand::new("fake", k).unwrap();
    let name = |n: &str| GameCommand::typed("fake", n).unwrap();
    assert_eq!(a.label(&key("gear_toggle")), "GEAR_TOGGLE");
    assert_eq!(a.label(&key("brakes")), "Brakes");
    assert!(
        a.is_held(&key("nav")) && a.is_held(&name("nav_lights")),
        "as this PC has it"
    );
    assert!(a.entry(&name("MY_OWN")).unwrap().by_hand);
    assert!(!a.entry(&name("ENGINE_START")).unwrap().by_hand);
    let theirs = name("THEIRS");
    assert_eq!((a.label(&theirs), a.has(&theirs)), ("THEIRS", false));
    a.away.push(crate::model::CommandEntry {
        command: theirs.clone(),
        key: None,
        label: "THEIRS".into(),
        category: None,
        mark: Mark::WhileHeld,
        held: true,
        by_hand: false,
        hidden: false,
    });
    assert!(a.is_held(&theirs) && !a.has(&theirs));
    // One that takes nothing has no menu; one before the catalogue keeps its list, nothing to manage.
    let bare = |more: &str| {
        let text = format!(
            "format = 5\nsignature = \"fake\"\ngame = \"Fake game\"\nreads = \"1\"\nexe = \"f.exe\"\n{more}"
        );
        let mut pc = Pc::new();
        pc.file = AddonFile::parse(&text).unwrap();
        AddonCommands::from_catalogue(&pc.view())
    };
    assert!(bare("").is_none());
    let old = bare("\n[[command]]\nkey = \"gear\"\nname = \"The gear\"\n").unwrap();
    assert!(!old.manages);
    assert_eq!(
        (old.label(&key("gear")), &old.commands[0].command),
        ("The gear", &key("gear"))
    );
}

/// A rename follows in an editor open under the window: a button's command, a macro's step, a cycle's row.
#[test]
fn an_open_editor_follows_a_rename() {
    let text = "format = 1\n\n[profile]\nname = \"P\"\n\n[[macro]]\nname = \"M\"\n\
                steps = [{ game = \"fake\", name = \"OLD\" }, { game = \"other\", name = \"OLD\" }]\n\n\
                [[stack]]\nfrom = { device = \"00000000-0000-0000-0000-000000000001\", button = 1 }\n\
                [[stack.action]]\nto = { game = \"fake\", name = \"old\" }\n\
                [[stack.action]]\nto = { macro = \"M\" }\n\
                [[stack.action]]\nto = { vjoy = 1, button = 2 }\n";
    let mut p = sidestick_core::config::parse_profile(text).unwrap();
    let followed: Vec<bool> = (p.stacks[0].actions.iter_mut())
        .map(|a| follow_rename(a, "fake", "OLD", "NEW"))
        .collect();
    assert_eq!(followed, [true, true, false]);
    let sent: Vec<String> = (p.sent_marks().keys())
        .map(|c| format!("{} {}", c.game, c.name))
        .collect();
    assert_eq!(sent, ["fake NEW", "other OLD"]);
}

#[test]
fn every_refusal_and_use_has_its_words() {
    use sidestick_core::input::Control as Input;
    for w in [Words::english(), Words::french()] {
        let whys = [
            Refusal::Control(TypedProblem::Taken),
            Refusal::Control(TypedProblem::TakesValue),
            Refusal::Category(CategoryProblem::NoName),
            Refusal::Category(CategoryProblem::TooLong),
            Refusal::Category(CategoryProblem::Taken),
            Refusal::Clash {
                profile: "A320".into(),
                clash: TypedClash::Name,
            },
            Refusal::Switching,
            Refusal::AddonGone,
            Refusal::Failed("why".into()),
        ];
        for why in whys {
            assert!(
                !refusal_words(&w, "Fake", &why).starts_with("catalogue."),
                "{why:?}"
            );
        }
        for at in [
            UseAt::Input(Input::Button(12)),
            UseAt::Zone("Idle".into()),
            UseAt::Merge("Both".into()),
            UseAt::Parked,
        ] {
            let u = ControlUse {
                profile: "A320".into(),
                device: "Throttle".into(),
                at,
            };
            let said = use_words(&w, &u);
            assert!(
                said.starts_with("A320 · Throttle, ") && !said.contains(", catalogue."),
                "{said}"
            );
        }
        for m in Mark::ALL {
            assert!(!mark_words(&w, m).starts_with("catalogue."));
        }
    }
}

/// The add-on's values (format 10) in its list: one to add, its twin "the same", one it doesn't have for later, on its page
/// as in a search; a hidden command (for old profiles) in neither.
#[test]
fn the_add_ons_values_in_its_list() {
    let mut pc = Pc::new();
    pc.file = AddonFile::parse(
        r#"
format = 10
signature = "fake"
game = "Fake game"
reads = "1"
exe = "f.exe"
typed_names = true
typed_commands = true
value_names = { starts = ["AXIS"], parts = ["SET"] }
command = [{ key = "brakes", name = "Brakes", mark = "holdable", hidden = true }]
value_command = [
  { key = "flaps", event = "FLAPS_SET", unit = "%", range = [0, 100], does = [{ set = 0 }], same = ["AXIS_FLAPS_SET"] },
]
"#,
    )
    .unwrap();
    pc.list = Catalogue::parse(
        "format = 1\nsims = [\"1\"]\ndocs = \"d\"\n\n[[command_category]]\nname = \"Page\"\npage = \"p\"\n\
         sends = [{ name = \"FLAPS_SET\", value = true }, { name = \"AXIS_FLAPS_SET\", value = true }, { name = \"MIXTURE_SET\", value = true }]\n",
    )
    .unwrap();
    let mut win = Window::new(&pc.view());
    win.page = Some(0);
    let rows = ["FLAPS_SET", "AXIS_FLAPS_SET same", "MIXTURE_SET later"];
    assert_eq!(picks(&mut win, &pc.view())[1..], rows);
    win.pick_search = "set".into();
    let mut found = picks(&mut win, &pc.view());
    found.retain(|r| !r.starts_with("typed"));
    found.sort();
    let mut sorted = rows.map(String::from);
    sorted.sort();
    assert_eq!(found, sorted);
    win.pick_search = "brakes".into();
    assert_eq!(picks(&mut win, &pc.view()), ["typed brakes"], "hidden");
    pc.click(&mut win, add("FLAPS_SET"));
    win.pick_search.clear();
    assert_eq!(picks(&mut win, &pc.view())[1], "FLAPS_SET here");
}

/// MSFS's own file: a value in a button's menu and an axis's, a light in the button's only, the ailerons in the axis's only;
/// each known by its event, a twin's or its old key; what a macro's step can't do isn't offered there.
#[test]
fn a_value_in_the_menus() {
    use sidestick_core::game::value::{Act, Amount, StepAct};
    let mut pc = Pc::new();
    pc.file = AddonFile::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/addon.toml"
    ))
    .unwrap();
    pc.list = Catalogue::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/catalogue.toml"
    ))
    .unwrap();
    for name in ["FLAPS_SET", "HEADING_BUG_SET", "LANDING_LIGHTS_SET"] {
        pc.b.add_control(&pc.file, Some(&pc.list), name).unwrap();
    }
    let view = pc.view();
    let a = AddonCommands::from_catalogue(&view).unwrap();
    let on_button = |n: &str| a.commands.iter().any(|c| c.label == n);
    let on_axis = |n: &str| a.axes.iter().any(|x| x.label == n);
    for (name, button, axis) in [
        ("FLAPS_SET", true, true),
        ("AXIS_LEFT_BRAKE_SET", true, true),
        ("THROTTLE_AXIS_SET_EX1", true, true),
        ("LANDING_LIGHTS_SET", true, false),
        ("AXIS_AILERONS_SET", false, true),
        ("GEAR_TOGGLE", true, false),
        ("SPOILERS_SET", false, false),
    ] {
        assert_eq!((on_button(name), on_axis(name)), (button, axis), "{name}");
        let shown = view.controls.iter().find(|c| c.name == name);
        let fits = shown.map(|c| Fits::of(&view.file, c));
        assert_eq!(
            fits.is_some_and(|f| (f.button, f.axis) == (button, axis)),
            shown.is_some(),
            "its icons: {name}"
        );
    }
    let name = |n: &str| GameCommand::typed("msfs", n).unwrap();
    let key = |n: &str| GameCommand::new("msfs", n).unwrap();
    let n = |x| Amount::new(x).unwrap();
    // The same one by its event or its key; never without its number.
    for c in [name("FLAPS_SET"), name("flaps_set"), key("flaps_set")] {
        assert!(a.has(&c), "{c:?}");
        assert_eq!(a.label(&c), "FLAPS_SET");
        let first = Act::Set {
            to: n(50.0),
            on_release: false,
        };
        assert_eq!(a.first_act(&c), first);
    }
    assert_eq!(a.first_act(&name("GEAR_TOGGLE")), Act::default());
    let brake = name("AXIS_LEFT_BRAKE_SET");
    assert_eq!(a.first_act(&brake), Act::Hold(n(100.0).into()));
    assert_eq!(a.first_step(&brake), StepAct::Set(n(100.0)));
    // A cycle's next row: as the last one on the same control, else its first number.
    let set = StepAct::Set(n(33.0));
    let flaps = sidestick_core::macros::Target::Game(key("flaps_set"), set);
    let rows = [sidestick_core::cycle::CycleRow::tap(flaps)];
    let next = |n: &str| crate::cycle_rows::next_act(&rows, &a, &name(n));
    assert_eq!(next("FLAPS_SET"), set);
    assert_eq!(next("AXIS_LEFT_BRAKE_SET"), StepAct::Set(n(100.0)));
    assert_eq!(next("GEAR_TOGGLE"), StepAct::Send);
    // An axis is written by its event, an old key read as the same.
    let entry = a.axes.iter().find(|x| x.key == "throttle").unwrap();
    assert_eq!(a.axis_target(entry).unwrap().name, "THROTTLE_AXIS_SET_EX1");
    for old in ["throttle", "THROTTLE_AXIS_SET_EX1"] {
        assert_eq!(a.axis_label(old), "THROTTLE_AXIS_SET_EX1");
    }
}

/// Every name MSFS has for a thing can be added, none is "the same as" another: what each moves depends on the aircraft.
#[test]
fn every_name_of_a_thing_can_be_added() {
    let mut pc = Pc::new();
    pc.file = AddonFile::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/addon.toml"
    ))
    .unwrap();
    pc.list = Catalogue::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/catalogue.toml"
    ))
    .unwrap();
    for name in [
        "AXIS_THROTTLE_SET",
        "THROTTLE_SET",
        "AXIS_THROTTLE1_SET",
        "THROTTLE1_SET",
        "AXIS_FLAPS_SET",
        "AXIS_MIXTURE_SET",
        "AILERON_TRIM_SET",
    ] {
        let twin = pc.file.value_named(name).is_some_and(|v| v.is_twin(name));
        assert!(!twin, "{name}");
        pc.b.add_control(&pc.file, Some(&pc.list), name).unwrap();
        assert!(
            pc.view().named(name).is_some_and(|c| c.name == name),
            "{name}"
        );
    }
}

/// A card's orange line: a value with no number, a number on a plain command, a choice not offered; in a macro and a cycle
/// too. An add-on not in the profile says so itself.
#[test]
fn what_sends_nothing_says_so() {
    use crate::model::LineWarning;
    use sidestick_core::game::value::ValueProblem;
    let mut pc = Pc::new();
    pc.file = AddonFile::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/addon.toml"
    ))
    .unwrap();
    let addons = [AddonCommands::from_catalogue(&pc.view()).unwrap()];
    let to = |what: &str| {
        let what = match what.starts_with("rows") {
            true => what.to_string(),
            false => format!("to = {{ {what} }}"),
        };
        let text = format!(
            "format = 1\n\n[profile]\nname = \"P\"\n\n[[macro]]\nname = \"M\"\n\
             steps = [{{ game = \"msfs\", name = \"FLAPS_SET\" }}]\n\n\
             [[stack]]\nfrom = {{ device = \"00000000-0000-0000-0000-000000000001\", button = 1 }}\n\
             [[stack.action]]\n{what}\n"
        );
        let p = sidestick_core::config::parse_profile(&text).unwrap();
        crate::value_form::warning(&addons, &p.stacks[0].actions[0].kind)
    };
    let value = |why| Some(LineWarning::Value(why));
    for (what, said) in [
        ("game = \"msfs\", name = \"FLAPS_SET\", set = 33", None),
        (
            "game = \"msfs\", name = \"FLAPS_SET\"",
            value(ValueProblem::NoNumber),
        ),
        (
            "game = \"msfs\", name = \"FLAPS_SET\", step = 5",
            value(ValueProblem::NotOffered),
        ),
        (
            "game = \"msfs\", name = \"GEAR_TOGGLE\", set = 1",
            value(ValueProblem::TakesNone),
        ),
        ("game = \"other\", name = \"FLAPS_SET\"", None),
        ("macro = \"M\"", Some(LineWarning::ValueInSteps)),
        (
            "rows = [{ steps = [{ game = \"msfs\", name = \"FLAPS_SET\", set = 0 }] }, { steps = [{ game = \"msfs\", name = \"FLAPS_SET\" }] }]",
            Some(LineWarning::ValueInRows),
        ),
    ] {
        assert_eq!(to(what), said, "{what}");
    }
}

/// The user's own values, on MSFS's own file and list: one we haven't measured is offered now, lands with its settings open,
/// is in no menu until it's ready, then in a button's and, with its ends, an axis's. From an axis's menu, it's one's at once.
#[test]
fn a_value_of_the_users_own_is_set_up_here() {
    use sidestick_core::game::command::GameAxis;
    use sidestick_core::game::value::{Act, Amount, HoldAt};
    let mut pc = Pc::new();
    pc.file = AddonFile::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/addon.toml"
    ))
    .unwrap();
    pc.list = Catalogue::parse(include_str!(
        "../../../../crates/core/fixtures/msfs/catalogue.toml"
    ))
    .unwrap();
    let mut win = Window::new(&pc.view());
    win.pick_search = "COWLFLAP1_SET".into();
    assert_eq!(picks(&mut win, &pc.view()), ["COWLFLAP1_SET"]);
    pc.click(&mut win, add("COWLFLAP1_SET"));
    assert_eq!(win.open.as_deref(), Some("COWLFLAP1_SET"));
    let menus = |pc: &Pc| {
        let a = AddonCommands::from_catalogue(&pc.view()).unwrap();
        (
            a.commands.iter().any(|c| c.label == "COWLFLAP1_SET"),
            a.axes.iter().any(|x| x.label == "COWLFLAP1_SET"),
        )
    };
    assert_eq!(menus(&pc), (false, false), "to set up");
    let mut set =
        |pc: &mut Pc, change: &dyn Fn(&mut crate::own_form::OwnForm) -> Option<UserValue>| {
            let edit = win.own.as_mut().and_then(change).map(Edit::Own);
            pc.click(&mut win, edit.unwrap());
        };
    use crate::own_form::Field;
    set(&mut pc, &|f| f.pick(UsedFor::Button));
    assert_eq!(menus(&pc), (true, false));
    set(&mut pc, &|f| f.pick(UsedFor::Axis));
    set(&mut pc, &|f| {
        *f.text(Field::Low) = "0".into();
        f.left()
    });
    assert_eq!(menus(&pc), (false, false), "an end missing");
    set(&mut pc, &|f| {
        *f.text(Field::High) = "16383".into();
        f.left()
    });
    assert_eq!(menus(&pc), (true, true));
    // On a button, its first number, then where it lets go; a decimal typed on an event is no number.
    let a = AddonCommands::from_catalogue(&pc.view()).unwrap();
    let cowl = GameCommand::typed("msfs", "cowlflap1_set").unwrap();
    assert!(a.has(&cowl));
    let n = |x| Amount::new(x).unwrap();
    let first = a.first_act(&cowl);
    assert_eq!(crate::value_form::amount(first), Some(n(1.0)));
    let v = a.value_of(&cowl).unwrap();
    use crate::value_form::{lets_go, letting_go, typed_for, with_amount};
    let hold = with_amount(v, Act::Hold(n(1.0).into()), n(99999.0));
    assert_eq!(lets_go(v, hold), Some(n(0.0)));
    let seven = letting_go(v, hold, n(7.0));
    let then = HoldAt {
        at: n(99999.0),
        then: Some(n(7.0)),
    };
    assert_eq!(seven, Act::Hold(then), "past its ends too");
    assert_eq!(letting_go(v, seven, n(0.0)), hold, "where it rests");
    assert_eq!((typed_for(v, "0.5"), typed_for(v, "5")), (None, Some(5.0)));
    assert_eq!(lets_go(v, first), None);
    // Its type changed under an axis: the axis's card says so.
    let axis = GameAxis::named("msfs", "COWLFLAP1_SET").unwrap();
    assert!(!a.axis_refused(&axis));
    set(&mut pc, &|f| f.pick(UsedFor::Button));
    let a = AddonCommands::from_catalogue(&pc.view()).unwrap();
    assert!(a.axis_refused(&axis));
    // From an axis's menu: for an axis at once, a name of any kind.
    win.used_for = Some(UsedFor::Axis);
    for name in ["L:MY_DIAL", "MY_LEVER"] {
        let used_for = win.used_for;
        let name = name.to_string();
        pc.click(&mut win, Edit::Add { name, used_for });
        assert_eq!(win.own.as_ref().unwrap().used_for(), Some(UsedFor::Axis));
    }
    let view = pc.view();
    let dial = view.control("L:MY_DIAL").unwrap();
    assert!(!can_rename(dial));
    assert_eq!(
        win.trial(&view).unwrap().name,
        "MY_LEVER",
        "an event is asked"
    );
    win.click("L:MY_DIAL");
    win.trying = None;
    assert_eq!(win.trial(&view), None, "a variable can't be");
}
