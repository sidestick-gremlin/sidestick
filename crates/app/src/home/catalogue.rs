//! Home's side of the controls catalogue's window (IDEAS.md "The controls catalogue"; [`sidestick_gui::catalogue`]): the
//! view it shows, each click done and undone on `bindings.toml`, the profiles handed over when a control acts another way.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use sidestick_core::bindings::Bindings;
use sidestick_core::game::addon::AddonFile;
use sidestick_core::game::controls::Controls;
use sidestick_core::game::own::UserValue;
use sidestick_core::game::typed::{TypedKind, TypedName, TypedProblem};
use sidestick_core::input::DeviceId;
use sidestick_core::profile::{Profile, merge_of, zone_of};
use sidestick_gui::catalogue::{
    CatalogueView, ControlUse, Edit, InUse, MoveTo, Refusal, Said, UseAt,
};
use sidestick_gui::model::{AddonCommands, CommandEntry, EngineSide, EngineState, LiveEdit};

use super::{Home, RenameRefused, profiles};
use crate::edits::{DeviceStep, History};

/// This PC's part the views were built from: built again when it changes.
pub(super) type BuiltFrom = (
    BTreeMap<String, Vec<TypedName>>,
    BTreeMap<String, Controls>,
    BTreeMap<String, Vec<UserValue>>,
);

/// The steps made since the window opened, each by the profile file its Ctrl+Z is on: the window's own goes back to its
/// opening and no further. The selected profile may change under it while On.
#[derive(Debug, Default)]
pub(super) struct Steps {
    done: Vec<PathBuf>,
    undone: Vec<PathBuf>,
    /// What the window's language calls "Other": a name no category can take.
    other: String,
}

impl Home {
    /// The catalogues' views and the menus made from them, built again when an add-on or this PC's part changed.
    pub(super) fn look_at_catalogues(&mut self) {
        let from = (
            self.bindings_read.addon_typed.clone(),
            self.bindings_read.addon_controls.clone(),
            self.bindings_read.addon_values.clone(),
        );
        let files = |v: &Vec<Arc<CatalogueView>>, found: &crate::addons::Found| {
            (v.iter().map(|v| &*v.file)).eq(found.addons.iter().map(|a| &a.file))
        };
        if self.catalogues_of.as_ref() == Some(&from)
            && files(&self.catalogue_views, &self.addons_found)
        {
            return;
        }
        self.catalogue_views = (self.addons_found.addons.iter())
            .map(|a| {
                let list = match &a.dir {
                    Some(dir) => self.catalogue(dir),
                    // The fake add-on (a dev build, no folder of its own): its handmade one.
                    None => sidestick_core::game::catalogue::Catalogue::parse(
                        crate::fake_addon::CATALOGUE,
                    )
                    .ok()
                    .filter(|_| a.file.signature == crate::fake_addon::SIGNATURE)
                    .map(Arc::new),
                };
                let controls = self.bindings_read.controls(&a.file, list.as_deref());
                Arc::new(CatalogueView {
                    device: a.device,
                    game: a.file.short.clone().unwrap_or_else(|| a.file.game.clone()),
                    file: Arc::new(a.file.clone()),
                    categories: self.bindings_read.control_categories(&a.file, &controls),
                    controls,
                    list,
                })
            })
            .collect();
        self.addon_commands = Arc::new(
            (self.catalogue_views.iter())
                .filter_map(|v| AddonCommands::from_catalogue(v))
                .collect(),
        );
        self.catalogues_of = Some(from);
    }

    /// The menus for this profile: with what it sends that the catalogue doesn't have, to name it and say how it acts.
    pub(super) fn commands_for(&self, profile: Option<&Profile>) -> Arc<Vec<AddonCommands>> {
        let Some(p) = profile else {
            return self.addon_commands.clone();
        };
        let sent = p.sent_marks();
        let mut list = self.addon_commands.clone();
        // The user's own values as this profile has them: its copies on a PC without them, ours where its numbers are ours.
        for g in p.games.iter().filter(|g| !g.own.is_empty()) {
            if let Some(at) = list.iter().position(|a| a.signature == g.signature) {
                let own = (g.own.iter().filter(|o| !o.theirs)).filter_map(|o| o.command.clone());
                let ours = list[at].values.iter().filter(|v| v.own.is_none()).cloned();
                let values = Arc::new(own.chain(ours).collect());
                Arc::make_mut(&mut list)[at].values = values;
            }
        }
        for (command, mark) in &sent {
            let lacks =
                |a: &AddonCommands| a.signature == command.game && a.entry(command).is_none();
            let Some(at) = list.iter().position(lacks) else {
                continue;
            };
            // A value by the game's own name, never by its key on the wire.
            let one = match p.value_of(command) {
                Some(v) => sidestick_core::game::command::GameCommand {
                    name: v.event.clone(),
                    typed: true,
                    ..command.clone()
                },
                None => p.one_control(command),
            };
            // One there for old profiles only ("Brakes"): by the name its add-on gives it, nothing to add.
            let old = (self
                .catalogue_views
                .iter()
                .filter(|v| v.file.signature == command.game))
            .flat_map(|v| &v.file.commands)
            .find(|c| c.hidden && !one.typed && c.key == one.name);
            Arc::make_mut(&mut list)[at].away.push(CommandEntry {
                label: old.map_or(&one.name, |c| &c.name).clone(),
                hidden: old.is_some(),
                command: one,
                // A value by its key, whatever the profile calls it ([`AddonCommands::is`]).
                key: (p.value_of(command).map(|v| v.key.clone()))
                    .or_else(|| (!command.typed).then(|| command.name.clone())),
                category: None,
                mark: *mark,
                held: mark.is_held(),
                by_hand: false,
            });
        }
        list
    }

    /// An answer for the window, the last few kept: two clicks can come in one frame.
    pub fn catalogue_answered(&mut self, answer: sidestick_gui::catalogue::Answer) {
        let said = &mut self.catalogue_said;
        said.push(answer);
        let over = said.len().saturating_sub(sidestick_gui::catalogue::ANSWERS);
        said.drain(..over);
    }

    /// One click in the window. `settled`: not switching on or off (what rewrites a profile waits for it).
    pub fn catalogue_edit(
        &mut self,
        device: DeviceId,
        edit: Edit,
        settled: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Said {
        self.look_at_catalogues();
        match edit {
            Edit::Open { other } => {
                self.catalogue_open = Some(Steps {
                    other,
                    ..Steps::default()
                });
                return Said::Done;
            }
            Edit::Close => {
                self.catalogue_open = None;
                return Said::Done;
            }
            Edit::Undo | Edit::Redo => {
                return self.catalogue_undo(edit == Edit::Redo, settled, history, engine);
            }
            _ => {}
        }
        match self.catalogue_change(device, edit, settled, history, engine) {
            Ok(Change::Step(file)) => {
                if let (Some(steps), Some(file)) = (&mut self.catalogue_open, file) {
                    steps.done.push(file);
                    steps.undone.clear();
                }
                Said::Done
            }
            Ok(Change::Asks(uses)) => Said::InUse(uses),
            Err(why) => Said::Refused(why),
        }
    }

    fn catalogue_undo(
        &mut self,
        redo: bool,
        settled: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Said {
        if !settled {
            return Said::Refused(Refusal::Switching);
        }
        let steps = self.catalogue_open.get_or_insert_default();
        let Some(file) = (if redo {
            &mut steps.undone
        } else {
            &mut steps.done
        })
        .pop() else {
            return Said::Done;
        };
        let went = self.undo_on(&file, redo, history, engine);
        let steps = self.catalogue_open.get_or_insert_default();
        match (went.is_ok(), redo) {
            (true, false) | (false, true) => steps.undone.push(file),
            (true, true) | (false, false) => steps.done.push(file),
        }
        match went {
            Ok(()) => Said::Done,
            Err(why) => Said::Refused(Refusal::Failed(why)),
        }
    }

    fn catalogue_change(
        &mut self,
        device: DeviceId,
        edit: Edit,
        settled: bool,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<Change, Refusal> {
        self.bindings_editable().map_err(Refusal::Failed)?;
        let view = (self.catalogue_views.iter())
            .find(|v| v.device == device)
            .cloned()
            .ok_or(Refusal::AddonGone)?;
        let (own, list) = (&*view.file, view.list.as_deref());
        let other = (self.catalogue_open.as_ref())
            .map_or("", |s| &s.other)
            .to_string();
        let other = other.as_str();
        let before = crate::bindings::load(&self.bindings).map_err(Refusal::Failed)?;
        let mut after = before.clone();
        let refused = |p: Vec<TypedProblem>| {
            Refusal::Control(p.into_iter().next().unwrap_or(TypedProblem::NoName))
        };
        let mut what = "this change of the catalogue";
        let mut stale = Vec::new();
        match edit {
            Edit::Open { .. } | Edit::Close | Edit::Undo | Edit::Redo => {}
            Edit::Add { name, used_for } => {
                what = "adding this control";
                (after.add_control_for(own, list, &name, used_for)).map_err(refused)?;
            }
            Edit::Own(value) => {
                what = "this value's settings";
                after.set_own_value(&own.signature, &value);
            }
            Edit::AddCopy { command, mark } => {
                what = "adding this control";
                // By the control it is: "Brakes" by its key, the game's own `BRAKES` being another one.
                let Some(name) = own.id_of(&command) else {
                    return Err(Refusal::Failed("the add-on doesn't have it".into()));
                };
                // A value of the user's own: with the settings the profile carries.
                let copy = (self.profiles.iter())
                    .flat_map(|l| &l.profile.games)
                    .filter(|g| g.signature == own.signature && command.typed)
                    .find_map(|g| g.own(&command.name));
                match copy {
                    Some(o) => after.add_own_value(own, list, o.def.clone()),
                    None => after.add_control(own, list, &name),
                }
                .map_err(refused)?;
                let id = (after.controls(own, list).into_iter())
                    .find(|c| c.id.eq_ignore_ascii_case(&name))
                    .map(|c| c.id);
                if let Some(id) = id {
                    after.set_control_mark(own, list, &id, mark);
                }
            }
            Edit::Remove { ids, sure } => {
                what = "removing these controls";
                if !sure {
                    let uses = self.controls_in_use(&view, &ids);
                    if !uses.is_empty() {
                        return Ok(Change::Asks(uses));
                    }
                }
                after.remove_controls(own, list, &ids);
                stale = self.stale_copies(own, &after);
                if !stale.is_empty() && !settled {
                    return Err(Refusal::Switching);
                }
            }
            Edit::Move { ids, to } => {
                what = "this move";
                let key = match to {
                    MoveTo::There(key) => key,
                    MoveTo::New(label) => {
                        (after.new_category(own, list, &label, other)).map_err(Refusal::Category)?
                    }
                };
                after.move_controls(own, list, &ids, &key);
            }
            Edit::Mark { id, mark } => {
                what = "how this control acts";
                after.set_control_mark(own, list, &id, mark);
            }
            Edit::Rename { id, to } => {
                if !settled {
                    return Err(Refusal::Switching);
                }
                if own.takes_value(&to, list) {
                    return Err(Refusal::Control(TypedProblem::TakesValue));
                }
                // How it acts, kept.
                let kind = (before.addon_typed.get(&own.signature).into_iter().flatten())
                    .find(|t| t.name == id && t.kind.is_command())
                    .map(|t| t.kind.clone())
                    .unwrap_or(TypedKind::Command(Default::default()));
                let new = TypedName::new(&to, None, kind);
                return self
                    .rename_typed(&own.signature, &id, new, &[], history, engine)
                    .map(Change::Step)
                    .map_err(|e| match e {
                        RenameRefused::Problems(p) => refused(p),
                        RenameRefused::Clash { profile, clash } => {
                            Refusal::Clash { profile, clash }
                        }
                        RenameRefused::AddonGone => Refusal::AddonGone,
                        RenameRefused::Failed(why) => Refusal::Failed(why),
                    });
            }
            Edit::NewCategory(label) => {
                what = "this new category";
                (after.new_category(own, list, &label, other)).map_err(Refusal::Category)?;
            }
            Edit::RenameCategory { key, label } => {
                what = "this category's rename";
                (after.rename_category(own, list, &key, &label, other))
                    .map_err(Refusal::Category)?;
            }
            Edit::BinCategory(key) => {
                what = "removing this category";
                after.bin_category(own, list, &key);
            }
        }
        if after == before {
            return Ok(Change::Step(None));
        }
        if stale.is_empty() {
            return self
                .bindings_step(what, before, after, history, engine)
                .map(Change::Step)
                .map_err(Refusal::Failed);
        }
        self.remove_with_copies(what, before, after, stale, history, engine)
            .map(Change::Step)
            .map_err(Refusal::Failed)
    }

    /// The profiles that would send a control another way with `after` than now: a way picked here since their last save
    /// isn't in their copy yet (the window's "They keep working there" wouldn't hold).
    fn stale_copies(&self, own: &AddonFile, after: &Bindings) -> Vec<PathBuf> {
        let seeds: Vec<_> = (self.addons_found.addons.iter())
            .map(|a| crate::addons::seed(&a.file, after))
            .collect();
        (self.profiles.iter())
            .filter(|l| {
                l.profile
                    .sent_marks()
                    .keys()
                    .any(|c| c.game == own.signature)
                    || !l.profile.own_settings().is_empty()
            })
            .filter(|l| {
                profiles::load_seeded(&l.file, &seeds)
                    .is_ok_and(|n| !acts_the_same(&n.profile, &l.profile))
            })
            .map(|l| l.file.clone())
            .collect()
    }

    /// The controls removed, the profiles' copies made current first, all of it one step.
    fn remove_with_copies(
        &mut self,
        what: &str,
        before: Bindings,
        after: Bindings,
        files: Vec<PathBuf>,
        history: &mut History,
        engine: &EngineSide,
    ) -> Result<Option<PathBuf>, String> {
        for file in &files {
            let Some(p) =
                (self.profiles.iter().find(|l| l.file == *file)).map(|l| l.profile.clone())
            else {
                continue;
            };
            self.save(file, &p, engine)?;
            history.edited(file, p);
        }
        self.set_bindings(after.clone(), engine)?;
        let first = files.first().cloned();
        history.device_step(DeviceStep {
            what: what.into(),
            before,
            after,
            files,
            written: Default::default(),
        });
        Ok(first)
    }

    /// Each profile sending a control that acts another way now (a value of the user's with other ends too), read again with this PC's catalogue and, while On, handed
    /// to the engine (what a command does is worked out as a profile comes: K14).
    pub(super) fn hand_over_marks(&mut self, engine: &EngineSide) {
        let (seeds, mounts) = (self.seeds(), self.bindings_read.clone());
        for l in &mut self.profiles {
            if l.profile.sent_marks().is_empty() && l.profile.own_settings().is_empty() {
                continue;
            }
            let Ok(mut now) = profiles::load_seeded(&l.file, &seeds) else {
                continue;
            };
            if acts_the_same(&now.profile, &l.profile) {
                continue;
            }
            sidestick_core::axis_rest::mount(&mut now.profile, &mounts);
            l.profile = now.profile;
            if engine.state() == EngineState::On {
                engine.hand_over(LiveEdit {
                    file: l.file.clone(),
                    profile: l.profile.clone(),
                });
            }
        }
    }

    /// Those of `ids` a profile on this PC uses, its parked stacks too, each with its inputs.
    fn controls_in_use(&self, view: &CatalogueView, ids: &[String]) -> Vec<InUse> {
        let signature = &view.file.signature;
        let device = |id: DeviceId| {
            (self.bindings_read.devices.iter().find(|b| b.id == id))
                .map(|b| b.label.clone())
                .or_else(|| {
                    (self.catalogue_views.iter().find(|v| v.device == id)).map(|v| v.game.clone())
                })
                .unwrap_or_default()
        };
        (ids.iter())
            .filter_map(|id| {
                let control = view.control(id)?;
                let answers_to = view.file.control_id(id);
                let mut uses = Vec::new();
                for l in &self.profiles {
                    let name = || l.profile.name.clone();
                    for input in l.profile.control_uses(signature, &answers_to) {
                        let zone = zone_of(input).and_then(|z| l.profile.zones.get(z));
                        let merge = merge_of(input).and_then(|m| l.profile.merges.get(m));
                        let stepped = sidestick_core::stepped::stepped_of(input)
                            .and_then(|i| l.profile.stepped.get(i));
                        if let Some(a) = stepped {
                            uses.push(ControlUse {
                                profile: name(),
                                device: device(a.up.device),
                                at: UseAt::Stepped(a.name.clone()),
                            });
                            continue;
                        }
                        uses.push(ControlUse {
                            profile: name(),
                            device: match (zone, merge) {
                                (Some(_), _) => (l.profile.zone_on(input))
                                    .map_or_else(String::new, |a| device(a.device)),
                                (_, Some(_)) => String::new(),
                                _ => device(input.device),
                            },
                            at: match (zone, merge) {
                                (Some(z), _) => UseAt::Zone(z.name.clone()),
                                (_, Some(m)) => UseAt::Merge(m.name.clone()),
                                _ => UseAt::Input(input.control),
                            },
                        });
                    }
                    let parked = (self.archives.get(&l.file))
                        .map(|a| a.control_uses(signature, &answers_to))
                        .unwrap_or_default();
                    uses.extend(parked.into_iter().map(|d| ControlUse {
                        profile: name(),
                        device: device(d),
                        at: UseAt::Parked,
                    }));
                }
                (!uses.is_empty()).then(|| InUse {
                    name: control.name.clone(),
                    uses,
                })
            })
            .collect()
    }
}

/// What a click came to.
enum Change {
    /// Done, one step of Ctrl+Z on this profile file (None: nothing changed, or no profile to undo on).
    Step(Option<PathBuf>),
    /// A removal of these waits for its question.
    Asks(Vec<InUse>),
}

/// Whether what two readings of a profile send acts the same: how each command does, and the settings of the user's own values.
fn acts_the_same(
    a: &sidestick_core::profile::Profile,
    b: &sidestick_core::profile::Profile,
) -> bool {
    a.sent_marks() == b.sent_marks() && a.own_settings() == b.own_settings()
}

#[cfg(test)]
mod tests {
    use sidestick_core::game::addon::Mark;
    use sidestick_core::game::command::GameCommand;

    use super::*;

    const STICK: &str = "00000000-0000-0000-0000-000000000001";

    struct Test {
        home: Home,
        engine: EngineSide,
        history: History,
        dir: PathBuf,
        device: DeviceId,
    }

    impl Test {
        /// Home on a folder of its own: the fake add-on and a profile whose buttons 1 to 4 send `to`.
        fn new(name: &str, to: &[&str]) -> Self {
            let dir = std::env::temp_dir()
                .join(format!("SideStick-catalogue-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("bindings.toml");
            std::fs::write(&file, "format = 1\n").unwrap();
            let mut home = Home::new(&file);
            let fake = crate::addons::Addon::for_test(crate::fake_addon::list_file());
            let device = fake.device;
            home.addons_found.addons.push(fake);
            let mut text =
                "format = 1\n\n[profile]\nname = \"A320\"\n\n[[game]]\nname = \"fake\"\n"
                    .to_string();
            for (i, to) in (1..).zip(to) {
                text += &format!(
                    "\n[[stack]]\nfrom = {{ device = \"{STICK}\", button = {i} }}\n[[stack.action]]\nto = {{ game = \"fake\", {to} }}\n"
                );
            }
            let file = dir.join("a320.toml");
            std::fs::write(&file, text).unwrap();
            let l = profiles::load_seeded(&file, &home.seeds()).unwrap();
            home.profiles.push(l);
            Self {
                home,
                engine: sidestick_gui::model::link().0,
                history: History::default(),
                dir,
                device,
            }
        }

        fn does(&mut self, edit: Edit) -> Said {
            self.home
                .catalogue_edit(self.device, edit, true, &mut self.history, &self.engine)
        }

        fn opens(&mut self) {
            let other = "Autres".into();
            self.does(Edit::Open { other });
        }

        fn ids(&mut self) -> Vec<String> {
            self.home.look_at_catalogues();
            let view = &self.home.catalogue_views[0];
            view.controls.iter().map(|c| c.id.clone()).collect()
        }

        fn has(&mut self, id: &str) -> bool {
            self.ids().iter().any(|i| i == id)
        }

        fn mark(&self, command: &GameCommand) -> Mark {
            self.home.profiles[0].profile.mark_of(command)
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    fn add(name: &str) -> Edit {
        Edit::Add {
            name: name.into(),
            used_for: None,
        }
    }

    fn remove(ids: &[&str], sure: bool) -> Edit {
        let ids = ids.iter().map(ToString::to_string).collect();
        Edit::Remove { ids, sure }
    }

    /// "Brakes", there for old profiles only: named as its add-on does, held, nothing to add. A value by its event: the
    /// one control, by its event.
    #[test]
    fn a_hidden_command_is_named_never_offered() {
        let mut t = Test::new(
            "hidden",
            &[
                "command = \"brakes\"",
                "name = \"AXIS_FLAPS_SET\", set = 33",
            ],
        );
        let msfs = include_str!("../../../../crates/core/fixtures/msfs/addon.toml")
            .replace("signature = \"msfs\"", "signature = \"fake\"");
        t.home.addons_found.addons[0].file =
            sidestick_core::game::addon::AddonFile::parse(&msfs).unwrap();
        t.home.look_at_catalogues();
        let read = profiles::load_seeded(&t.home.profiles[0].file, &t.home.seeds()).unwrap();
        let menus = t.home.commands_for(Some(&read.profile));
        let brakes = GameCommand::new("fake", "brakes").unwrap();
        let entry = menus[0].entry(&brakes).unwrap();
        assert!(entry.hidden && entry.held && !menus[0].has(&brakes));
        assert_eq!(menus[0].label(&brakes), "Brakes");
        let flaps = GameCommand::typed("fake", "AXIS_FLAPS_SET").unwrap();
        let entry = menus[0].entry(&flaps).unwrap();
        assert!(!entry.hidden && entry.label == "AXIS_FLAPS_SET" && !menus[0].has(&flaps));
    }

    /// Each click is one step; Ctrl+Z in the window goes back to its opening and no further, home's
    /// goes on from there once it's closed.
    #[test]
    fn its_ctrl_z_stops_at_its_opening() {
        let mut t = Test::new("undo", &[]);
        t.opens();
        assert_eq!(t.does(add("FAKE_STARTER")), Said::Done);
        t.does(Edit::Close);
        t.opens();
        assert_eq!(t.does(add("MY_OWN")), Said::Done);
        let to = MoveTo::New("Mine".into());
        let ids = vec!["MY_OWN".into(), "FAKE_STARTER".into()];
        assert_eq!(t.does(Edit::Move { ids, to }), Said::Done);
        assert_eq!(t.does(Edit::Undo), Said::Done);
        t.home.look_at_catalogues();
        assert!(!(t.home.catalogue_views[0].categories.iter()).any(|c| c.key.starts_with("user-")));
        t.does(Edit::Undo);
        assert!(!t.has("MY_OWN"));
        // Past its opening: nothing.
        assert_eq!(t.does(Edit::Undo), Said::Done);
        assert!(t.has("FAKE_STARTER"));
        t.does(Edit::Redo);
        assert!(t.has("MY_OWN"));
        // A new click ends the redo.
        t.does(add("FAKE_CABIN_LIGHTS"));
        t.does(Edit::Redo);
        t.home.look_at_catalogues();
        assert!(!(t.home.catalogue_views[0].categories.iter()).any(|c| c.key.starts_with("user-")));
        t.does(Edit::Close);
        for _ in 0..3 {
            t.home.undo(false, &mut t.history, &t.engine).unwrap();
        }
        assert!(!t.has("FAKE_STARTER"));
    }

    /// Remove names what uses each control; answered, it leaves the catalogue and its buttons go on, acting as they did:
    /// a way picked since the profile's last save goes into its copy, in the same step.
    #[test]
    fn a_control_in_use_asks_then_keeps_working() {
        let mut t = Test::new(
            "remove",
            &[
                "command = \"lights_toggle\"",
                "name = \"fake_lights_toggle\"",
                "command = \"boost\"",
            ],
        );
        let id = "FAKE_LIGHTS_TOGGLE";
        let mark = Mark::WhileHeld;
        assert_eq!(
            t.does(Edit::Mark {
                id: id.into(),
                mark
            }),
            Said::Done
        );
        let Said::InUse(uses) = t.does(remove(&[id, "FAKE_TRIM_UP"], false)) else {
            panic!("asked first");
        };
        assert_eq!(uses.len(), 1, "the trim isn't used");
        assert_eq!(uses[0].uses.len(), 2, "{uses:?}");
        assert_eq!(uses[0].uses[0].profile, "A320");
        assert!(t.has(id));
        t.engine.set_state(EngineState::On, None);
        assert_eq!(t.does(remove(&[id, "FAKE_TRIM_UP"], true)), Said::Done);
        assert!(!t.has(id) && !t.has("FAKE_TRIM_UP"));
        let read = profiles::load_seeded(&t.home.profiles[0].file, &t.home.seeds()).unwrap();
        let (key, name) = (
            GameCommand::new("fake", "lights_toggle").unwrap(),
            GameCommand::typed("fake", id).unwrap(),
        );
        for c in [&key, &name] {
            assert_eq!(read.profile.mark_of(c), mark);
        }
        // The menus still name it, and offer "Add to my catalogue".
        let menus = t.home.commands_for(Some(&read.profile));
        assert!(!menus[0].has(&key) && menus[0].is_held(&key));
        assert_eq!(menus[0].label(&key), id);
        // One Ctrl+Z.
        t.opens();
        t.home.undo(false, &mut t.history, &t.engine).unwrap();
        assert!(t.has(id) && t.has("FAKE_TRIM_UP"));
        // Not in use: removed at once.
        assert_eq!(t.does(remove(&["FAKE_TRIM_UP"], false)), Said::Done);
    }

    /// While On, a control that acts another way reaches the running profile at once (nothing else would tell it before
    /// its next load); one it doesn't send changes nothing.
    #[test]
    fn a_way_picked_while_on_reaches_the_engine() {
        let mut t = Test::new("mark", &["command = \"trim_up\""]);
        t.engine.set_state(EngineState::On, None);
        t.engine.take_edits();
        let once = |id: &str| Edit::Mark {
            id: id.into(),
            mark: Mark::OneShot,
        };
        t.does(Edit::Mark {
            id: "FAKE_LIGHTS_TOGGLE".into(),
            mark: Mark::WhileHeld,
        });
        assert!(t.engine.take_edits().is_empty());
        t.does(once("FAKE_TRIM_UP"));
        let key = GameCommand::new("fake", "trim_up").unwrap();
        let edits = t.engine.take_edits();
        assert_eq!(edits.len(), 1);
        assert_eq!(edits[0].profile.mark_of(&key), Mark::OneShot);
        assert_eq!(t.mark(&key), Mark::OneShot);
        t.home.undo(false, &mut t.history, &t.engine).unwrap();
        assert!((t.engine.take_edits().iter()).any(|e| e.profile.mark_of(&key) == Mark::WhileHeld));
    }

    /// "Add to my catalogue" on one of the add-on's own without a name in its game: that one, never the game's event of the same
    /// name ("Brakes" gone, the SDK's `BRAKES` added). In French, "Autres" is the name taken.
    #[test]
    fn its_own_control_comes_back_and_other_is_the_windows_word() {
        let mut t = Test::new("boost", &["command = \"boost\""]);
        assert_eq!(t.does(remove(&["key:boost"], true)), Said::Done);
        assert!(!t.has("key:boost"));
        let command = GameCommand::new("fake", "boost").unwrap();
        let menus = t.home.commands_for(Some(&t.home.profiles[0].profile));
        let entry = menus[0].entry(&command).unwrap();
        let (command, mark) = (entry.command.clone(), entry.mark);
        assert_eq!(t.does(Edit::AddCopy { command, mark }), Said::Done);
        assert!(t.has("key:boost") && !t.has("boost") && !t.has("BOOST"));
        // One the add-on doesn't have: nothing added.
        let command = GameCommand::new("fake", "nope").unwrap();
        let before = t.ids();
        assert!(matches!(
            t.does(Edit::AddCopy { command, mark }),
            Said::Refused(_)
        ));
        assert_eq!(t.ids(), before);
        t.opens();
        let taken = Said::Refused(Refusal::Category(
            sidestick_core::bindings::controls::CategoryProblem::Taken,
        ));
        assert_eq!(t.does(Edit::NewCategory("autres".into())), taken);
        assert_eq!(t.does(Edit::NewCategory("Mine".into())), Said::Done);
    }

    /// "Add to my catalogue" keeps how it acts there; a rename follows in the profile; what would rewrite a profile waits
    /// for On or Off.
    #[test]
    fn a_profiles_own_control_added_then_renamed() {
        let mut t = Test::new("copy", &["name = \"THEIRS\""]);
        let mark = Mark::WhileHeld;
        let theirs = GameCommand::typed("fake", "THEIRS").unwrap();
        let command = theirs.clone();
        assert_eq!(t.does(Edit::AddCopy { command, mark }), Said::Done);
        assert_eq!(t.mark(&theirs), mark);
        let rename = |to: &str| Edit::Rename {
            id: "THEIRS".into(),
            to: to.into(),
        };
        let early =
            (t.home).catalogue_edit(t.device, rename("OURS"), false, &mut t.history, &t.engine);
        assert_eq!(early, Said::Refused(Refusal::Switching));
        assert_eq!(
            t.does(rename("AXIS_OURS")),
            Said::Refused(Refusal::Control(TypedProblem::TakesValue))
        );
        t.opens();
        assert_eq!(t.does(rename("OURS")), Said::Done);
        let ours = GameCommand::typed("fake", "OURS").unwrap();
        assert_eq!(t.mark(&ours), mark);
        let text = std::fs::read_to_string(&t.home.profiles[0].file).unwrap();
        assert!(text.contains("OURS") && !text.contains("THEIRS"), "{text}");
        t.does(Edit::Undo);
        assert!(t.has("THEIRS") && !t.has("OURS"));
    }

    /// The user's own values: set up in the window step by step, each a Ctrl+Z; ends changed under an axis reach the loaded
    /// profile; removed, the profile keeps them as they were; a shared profile's added with its settings.
    #[test]
    fn a_value_of_the_users_own_step_by_step() {
        use sidestick_core::game::own::UsedFor;
        use sidestick_core::game::value::Amount;
        let mut t = Test::new("own", &["name = \"FAKE_COWL_SET\", hold = 1"]);
        t.opens();
        let to = Edit::Add {
            name: "FAKE_COWL_SET".into(),
            used_for: Some(UsedFor::Axis),
        };
        assert_eq!(t.does(to), Said::Done);
        let cowl = GameCommand::typed("fake", "FAKE_COWL_SET").unwrap();
        let ends = |high: f64| UserValue {
            used_for: Some(UsedFor::Axis),
            low: Amount::new(0.0),
            high: Amount::new(high),
            at_rest: Amount::new(5.0),
            ..UserValue::new("FAKE_COWL_SET")
        };
        let high = |t: &Test| {
            let p = &t.home.profiles[0].profile;
            p.value_of(&cowl).map(|v| v.span.high.as_f64())
        };
        assert_eq!(high(&t), None, "to set up");
        for h in [100.0, 200.0] {
            assert_eq!(t.does(Edit::Own(ends(h))), Said::Done);
            assert_eq!(high(&t), Some(h));
        }
        t.does(Edit::Undo);
        assert_eq!(high(&t), Some(100.0));
        t.does(Edit::Redo);
        // Removed: its profile saved with its copy first, the raw numbers kept.
        assert_eq!(t.does(remove(&["FAKE_COWL_SET"], true)), Said::Done);
        assert!(!t.has("FAKE_COWL_SET"));
        assert_eq!(high(&t), Some(200.0));
        let saved = std::fs::read_to_string(&t.home.profiles[0].file).unwrap();
        assert!(saved.contains("range = [0, 200]\nrest = 5"), "{saved}");
        // Named and offered to add, as a control of a shared profile.
        let menus = t.home.commands_for(Some(&t.home.profiles[0].profile));
        assert!(!menus[0].has(&cowl) && menus[0].entry(&cowl).is_some());
        assert!(menus[0].value_of(&cowl).is_some_and(|v| v.own.is_some()));
        let mark = Mark::OneShot;
        let copy = Edit::AddCopy {
            command: cowl.clone(),
            mark,
        };
        assert_eq!(t.does(copy), Said::Done);
        let mine = t.home.bindings_read.own_value("fake", "FAKE_COWL_SET");
        assert_eq!(mine, Some(&ends(200.0)));
    }
}
