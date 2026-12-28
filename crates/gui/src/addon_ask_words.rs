//! "Add or update an add-on…", worded (IDEAS.md "Adding and updating an add-on"; `docs/gui/addon-install.html`): the dialog on
//! the zip picked, and what's said once done. Pure: tested anywhere; drawn by `addon_ask.rs`.

use sidestick_core::game::install::{Have, How, Plan, Why};

use crate::i18n::Words;
use crate::model::AddonAsk;

/// Where a refusal's button goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Link {
    /// SideStick's releases page.
    App,
    /// The add-ons' page.
    Addons,
}

/// The dialog's button beside Cancel (or Close).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Main {
    /// Puts it in place. `suggested`: else Cancel is (the same version again, an older one).
    Go {
        text: String,
        suggested: bool,
    },
    Open {
        text: String,
        link: Link,
    },
    /// Close alone: there's no page to send the user to.
    Close,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dialog {
    pub title: String,
    pub body: String,
    pub main: Main,
}

/// The dialog. `app_version`: this SideStick's ([`this_app`]). `online`: this build has the add-ons' list. Without it no
/// add-on is out yet, so "Get add-ons…" isn't offered.
pub fn dialog(w: &Words, ask: &AddonAsk, app_version: &str, online: bool) -> Dialog {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("addon_ask.{key}"), args);
    let addon = with_version(&ask.name, ask.version.as_deref());
    let version = ask.version.as_deref().unwrap_or_default();
    let args = &[
        ("addon", addon.as_str()),
        ("name", ask.name.as_str()),
        ("version", version),
    ];
    let go = |key: &str, suggested| Main::Go {
        text: t(key, args),
        suggested,
    };
    let (title, body, main) = match &ask.plan {
        Plan::Add => {
            let body = (ask.game.as_ref()).map_or(String::new(), |(game, reads)| {
                t("for_game", &[("game", game), ("version", reads)])
            });
            (t("add.title", args), body, go("add.go", true))
        }
        Plan::Change { how, have } => {
            let (title, key, suggested) = match how {
                How::Update if version.is_empty() => ("same.title", "same.go", false),
                How::Update => ("update.title", "update.go", true),
                How::Same => ("same.title", "same.go", false),
                How::Back if version.is_empty() => ("back_none.title", "back_none.go", false),
                How::Back => ("back.title", "back.go", false),
            };
            (t(title, args), change(w, *how, have), go(key, suggested))
        }
        Plan::Refused(why) => return refusal(w, why, args, app_version, online),
    };
    Dialog { title, body, main }
}

/// What happens to the one in place.
fn change(w: &Words, how: How, have: &Have) -> String {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("addon_ask.{key}"), args);
    let stay = t("yours_stay", &[]);
    match (have.folders, how) {
        (0 | 1, How::Same) => t("same.body", &[]),
        (0 | 1, _) => {
            let mine = match (&have.version, how) {
                _ if !have.reads => t("have_broken", &[]),
                (None, _) => t("have_none", &[]),
                (Some(v), How::Back) => t("have_newer", &[("version", v)]),
                (Some(v), _) => t("have", &[("version", v)]),
            };
            format!("{mine} {} {stay}", t("goes", &[]))
        }
        (2, _) => format!("{} {stay}", t("twice", &[])),
        (n, _) => format!("{} {stay}", t("many", &[("n", &n.to_string())])),
    }
}

fn refusal(w: &Words, why: &Why, args: &[(&str, &str)], app_version: &str, online: bool) -> Dialog {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("addon_ask.{key}"), args);
    let addons = ("get_addons", Link::Addons);
    let (title, body, (button, link)) = match why {
        Why::NewerSideStick { needs } => {
            let have = t("newer.have", &[("version", app_version)]);
            let body = match needs {
                Some(n) => format!("{} {have}", t("newer.needs", &[("needs", n)])),
                None => have,
            };
            ("newer.title", body, ("get_app", Link::App))
        }
        Why::TooOld => ("too_old.title", String::new(), addons),
        Why::NotAddon => ("not_addon.title", t("not_addon.body", &[]), addons),
        Why::SideStick => ("own_zip.title", t("own_zip.body", &[]), addons),
        Why::Damaged => ("damaged.title", t("damaged.body", &[]), addons),
    };
    Dialog {
        title: t(title, args),
        body: format!("{body} {}", t("unchanged", &[])).trim().to_string(),
        main: match link {
            Link::Addons if !online => Main::Close,
            _ => Main::Open {
                text: t(button, &[]),
                link,
            },
        },
    }
}

/// What's said once it's in place ("MSFS updated to 1.1").
pub fn done(w: &Words, name: &str, version: Option<&str>, how: Option<How>) -> String {
    let addon = with_version(name, version);
    let key = match (how, version) {
        (None, _) => "added",
        (Some(How::Update), Some(_)) => "updated",
        (Some(How::Back), Some(_)) => "back",
        _ => "replaced",
    };
    let args = &[
        ("addon", addon.as_str()),
        ("name", name),
        ("version", version.unwrap_or_default()),
    ];
    w.get(&format!("addon_ask.done.{key}"), args)
}

/// This SideStick as an add-on's `needs_sidestick` names it: its version ("0.9.0"), "tester build 13" for a tester build.
pub fn this_app(w: &Words) -> String {
    use sidestick_core::build::{TESTER, VERSION};
    match TESTER
        .and_then(|t| t.strip_prefix('t'))
        .filter(|n| !n.is_empty())
    {
        Some(n) => w.get("addon_ask.tester", &[("n", n)]),
        None => VERSION.to_string(),
    }
}

fn with_version(name: &str, version: Option<&str>) -> String {
    match version {
        Some(v) => format!("{name} {v}"),
        None => name.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(version: Option<&str>, plan: Plan) -> AddonAsk {
        AddonAsk {
            file: "sidestick-msfs.zip".into(),
            name: "MSFS".into(),
            version: version.map(str::to_string),
            game: Some(("MSFS".into(), "2020".into())),
            plan,
        }
    }

    fn change(how: How, version: Option<&str>, folders: usize, reads: bool) -> Plan {
        Plan::Change {
            how,
            have: Have {
                version: version.map(str::to_string),
                folders,
                reads,
            },
        }
    }

    /// The sketch's cases, word for word (docs/gui/addon-install.html).
    #[test]
    fn the_sketchs_words() {
        let w = Words::english();
        let newer = Plan::Refused(Why::NewerSideStick {
            needs: Some("0.6".into()),
        });
        for (version, plan, title, body, button, suggested) in [
            (
                "1.0",
                Plan::Add,
                "Add MSFS 1.0?",
                "Add-on for MSFS 2020.",
                "Add",
                true,
            ),
            (
                "1.1",
                change(How::Update, Some("1.0"), 1, true),
                "Update MSFS to 1.1?",
                "You have 1.0. It goes to the Recycle Bin. Your own controls and names stay.",
                "Update",
                true,
            ),
            (
                "1.0",
                change(How::Update, None, 1, true),
                "Update MSFS to 1.0?",
                "Yours is from before add-ons had a version. It goes to the Recycle Bin. Your own controls and names stay.",
                "Update",
                true,
            ),
            (
                "1.1",
                change(How::Same, Some("1.1"), 1, true),
                "You already have MSFS 1.1",
                "Replace it if it doesn't start.",
                "Replace it",
                false,
            ),
            (
                "1.0",
                change(How::Back, Some("1.1"), 1, true),
                "Go back to MSFS 1.0?",
                "You have 1.1, which is newer. It goes to the Recycle Bin. Your own controls and names stay.",
                "Go back to 1.0",
                false,
            ),
            (
                "2.0",
                newer,
                "MSFS 2.0 needs a newer SideStick",
                "It needs SideStick 0.6. You have 0.4. Nothing was changed.",
                "Get SideStick…",
                false,
            ),
            (
                "0.9",
                Plan::Refused(Why::TooOld),
                "MSFS 0.9 is too old for this SideStick",
                "Nothing was changed.",
                "Get add-ons…",
                false,
            ),
            (
                "1.0",
                Plan::Refused(Why::NotAddon),
                "This isn't a SideStick add-on",
                "SideStick only takes its own add-ons. Nothing was changed.",
                "Get add-ons…",
                false,
            ),
            (
                "1.0",
                Plan::Refused(Why::SideStick),
                "This is SideStick itself, not an add-on",
                "Each add-on has a zip of its own. Nothing was changed.",
                "Get add-ons…",
                false,
            ),
            // Two folders of it.
            (
                "1.1",
                change(How::Same, Some("1.1"), 2, true),
                "You already have MSFS 1.1",
                "You have it twice: both go to the Recycle Bin. Your own controls and names stay.",
                "Replace it",
                false,
            ),
        ] {
            let d = dialog(&w, &ask(Some(version), plan), "0.4", true);
            assert_eq!((d.title.as_str(), d.body.as_str()), (title, body));
            match d.main {
                Main::Go { text, suggested: s } => {
                    assert_eq!((text.as_str(), s), (button, suggested));
                }
                Main::Open { text, .. } => assert_eq!(text, button),
                Main::Close => panic!("{title}: no button"),
            }
        }
    }

    /// No add-on out yet: nothing sends the user to look for one. A newer SideStick is still offered.
    #[test]
    fn no_addons_page_before_the_list() {
        let w = Words::english();
        let refused = |why| dialog(&w, &ask(Some("1.0"), Plan::Refused(why)), "0.4", false);
        for why in [Why::TooOld, Why::NotAddon, Why::SideStick, Why::Damaged] {
            let d = refused(why);
            assert_eq!(d.main, Main::Close, "{}", d.title);
        }
        let newer = refused(Why::NewerSideStick { needs: None });
        assert!(matches!(
            newer.main,
            Main::Open {
                link: Link::App,
                ..
            }
        ));
    }

    /// No case leaves a hole in its words: no version said, a folder that doesn't read, many folders, in both languages.
    #[test]
    fn no_words_with_a_hole() {
        for w in [Words::english(), Words::french()] {
            let mut plans = vec![Plan::Add, Plan::Refused(Why::Damaged)];
            plans.push(Plan::Refused(Why::NewerSideStick { needs: None }));
            for how in [How::Update, How::Same, How::Back] {
                for (version, folders, reads) in [
                    (Some("1.0"), 1, true),
                    (None, 1, false),
                    (None, 1, true),
                    (Some("1.0"), 3, true),
                ] {
                    plans.push(change(how, version, folders, reads));
                }
            }
            for plan in plans {
                for version in [Some("1.1"), None] {
                    let d = dialog(&w, &ask(version, plan.clone()), "0.4", true);
                    let (Main::Go { text, .. } | Main::Open { text, .. }) = &d.main else {
                        panic!("{plan:?}: no button");
                    };
                    for s in [&d.title, &d.body, text] {
                        let hole = s.is_empty()
                            || s.contains("  ")
                            || s.contains(['{', '}'])
                            || s.contains("addon_ask")
                            || s.ends_with(' ');
                        assert!(!hole, "{plan:?} {version:?}: {s:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn done_says_what_it_did() {
        let w = Words::english();
        let v = Some("1.1");
        assert_eq!(done(&w, "MSFS", v, None), "MSFS 1.1 added");
        let how = |h| done(&w, "MSFS", v, Some(h));
        assert_eq!(how(How::Update), "MSFS updated to 1.1");
        assert_eq!(how(How::Same), "MSFS 1.1 replaced");
        assert_eq!(how(How::Back), "MSFS is back to 1.1");
        assert_eq!(done(&w, "MSFS", None, Some(How::Back)), "MSFS replaced");
    }
}
