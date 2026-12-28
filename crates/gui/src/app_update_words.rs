//! SideStick's own update, worded (DESIGN.md "Settings", Updates; `docs/gui/app-update.html`): the line under the change log, the
//! lines beside "Check for updates", why an update didn't happen. Pure: tested anywhere; `app_update_ui.rs` draws them.

use sidestick_core::app_update::Trouble;
use sidestick_core::game::addon_rows::State;

use crate::i18n::Words;
use crate::model::{AddonTrouble, AddonsSaid, AddonsView, UpdateTrouble, UpdateView};

/// How a line looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Muted,
    Good,
    Plain,
    Orange,
}

/// What a line has beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Beside {
    /// "What's new in it": the update's window.
    WhatsNew,
    /// "Get SideStick…".
    GetApp,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
    pub beside: Option<Beside>,
}

fn line(text: String, tone: Tone) -> Line {
    Line {
        text,
        tone,
        beside: None,
    }
}

/// Beside and under "Check for updates": what the last check said, SideStick's first.
pub fn check(w: &Words, app: &UpdateView, addons: &AddonsView) -> Vec<Line> {
    let t = |key: &str| w.get(&format!("updates.{key}"), &[]);
    if app.checking || addons.checking {
        return vec![line(t("checking"), Tone::Muted)];
    }
    let mut lines = Vec::new();
    if let Some(new) = &app.out {
        lines.push(Line {
            text: w.get("updates.is_out", &[("version", &new.version)]),
            tone: Tone::Plain,
            beside: Some(Beside::WhatsNew),
        });
    }
    if addons.no_network {
        lines.push(line(t("no_network"), Tone::Muted));
        return lines;
    }
    if let Some(why) = &app.check_trouble {
        lines.push(line(trouble(w, why), Tone::Orange));
    }
    if let Some(why) = addons.trouble {
        let said = crate::addon_list_words::trouble(w, why);
        // One failure, said once: no answer for one is no answer for the other.
        if lines.iter().all(|l| l.text != said.text) {
            lines.push(Line {
                text: said.text,
                tone: Tone::Orange,
                beside: said.get_app.then_some(Beside::GetApp),
            });
        }
    }
    if !lines.is_empty() {
        return lines;
    }
    let news = (addons.rows.iter())
        .any(|r| r.newer.is_some() || matches!(r.state, State::Update | State::Broken(_)));
    let said = match (app.up_to_date, addons.said) {
        (true, _) if addons.online && news => t("app_is_addons_not"),
        (true, _) if addons.online => t("all_up_to_date"),
        (true, _) => t("app_up_to_date"),
        (false, Some(AddonsSaid::UpToDate)) => t("all_up_to_date"),
        (false, Some(AddonsSaid::Nothing)) => {
            return vec![line(t("nothing"), Tone::Muted)];
        }
        (false, None) => return Vec::new(),
    };
    vec![line(said, Tone::Good)]
}

/// The line under the change log, and whether "Update" can be clicked.
pub fn note(w: &Words, view: &UpdateView, on: bool) -> (Line, bool) {
    let t = |key: &str| w.get(&format!("updates.{key}"), &[]);
    let writable = view.out.as_ref().is_some_and(|n| n.writable);
    if let Some(busy) = &view.busy {
        let text = match busy.bar().unwrap_or(0.0) {
            // All of it is here: checked, unpacked, tried and the setup backed up.
            1.0.. => t("preparing"),
            part => {
                let percent = ((part * 100.0) as u32).to_string();
                w.get("updates.downloading", &[("percent", &percent)])
            }
        };
        return (line(text, Tone::Muted), false);
    }
    match &view.trouble {
        _ if on => (line(t("off_first"), Tone::Muted), false),
        _ if !writable => (line(t("cant_write_here"), Tone::Orange), false),
        Some(why) => (line(trouble(w, why), Tone::Orange), true),
        None => (line(t("how"), Tone::Muted), true),
    }
}

/// Why a check or an update did nothing.
pub fn trouble(w: &Words, trouble: &UpdateTrouble) -> String {
    match trouble {
        UpdateTrouble::NotOurs => crate::addon_list_words::trouble(w, AddonTrouble::NotOurs).text,
        UpdateTrouble::CantReach => {
            crate::addon_list_words::trouble(w, AddonTrouble::CantReach).text
        }
        UpdateTrouble::NewerShape => w.get("updates.newer_shape", &[]),
        UpdateTrouble::Swap(why) => why_not(w, why),
    }
}

/// Windows' own words, without the number a user can do nothing with.
fn windows(error: &str) -> &str {
    error.split(" (os error").next().unwrap_or(error).trim()
}

/// Why SideStick is still the version it was.
pub fn why_not(w: &Words, why: &Trouble) -> String {
    let t = |key: &str, args: &[(&str, &str)]| w.get(&format!("updates.why.{key}"), args);
    match why {
        Trouble::DevBuild => t("dev_build", &[]),
        Trouble::NotSideStick => crate::addon_list_words::trouble(w, AddonTrouble::NotOurs).text,
        Trouble::StillRunning => t("still_running", &[]),
        Trouble::CantWrite { file, error } => {
            t("cant_write", &[("file", file), ("error", windows(error))])
        }
        Trouble::NoBackup { error } => t("no_backup", &[("error", windows(error))]),
        Trouble::WontRun { error } => t("wont_run", &[("error", windows(error))]),
        Trouble::CantReplace { file, error } => {
            t("cant_replace", &[("file", file), ("error", windows(error))])
        }
        Trouble::NotPutBack { folder, error } => t(
            "not_put_back",
            &[("folder", folder), ("error", windows(error))],
        ),
        Trouble::Cut => t("cut", &[]),
        Trouble::Unknown => t("unknown", &[]),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::model::{Download, NewApp};

    fn new_app(writable: bool) -> Option<Arc<NewApp>> {
        Some(Arc::new(NewApp {
            version: "0.9.2".into(),
            have: "0.9.1".into(),
            news: "".into(),
            older: false,
            writable,
        }))
    }

    fn texts(lines: &[Line]) -> Vec<&str> {
        lines.iter().map(|l| l.text.as_str()).collect()
    }

    #[test]
    fn a_check_says_one_thing_for_both() {
        let w = Words::english();
        let mut app = UpdateView {
            online: true,
            ..Default::default()
        };
        let mut addons = AddonsView {
            online: true,
            ..Default::default()
        };
        assert!(check(&w, &app, &addons).is_empty(), "nothing asked yet");
        app.up_to_date = true;
        addons.said = Some(AddonsSaid::Nothing);
        assert_eq!(texts(&check(&w, &app, &addons)), ["✓ All up to date"]);
        // Both failed the same way: once.
        (app.up_to_date, addons.said) = (false, None);
        app.check_trouble = Some(UpdateTrouble::CantReach);
        addons.trouble = Some(AddonTrouble::CantReach);
        assert_eq!(check(&w, &app, &addons).len(), 1);
        // A newer SideStick is said first, whatever the add-ons' check did.
        (app.check_trouble, app.out) = (None, new_app(true));
        let lines = check(&w, &app, &addons);
        assert_eq!(lines[0].text, "SideStick 0.9.2 is out.");
        assert_eq!(lines[0].beside, Some(Beside::WhatsNew));
        assert_eq!(lines.len(), 2);
        app.checking = true;
        assert_eq!(texts(&check(&w, &app, &addons)), ["Checking…"]);
    }

    #[test]
    fn update_waits_for_off_and_a_folder_it_can_write_in() {
        let w = Words::english();
        let mut view = UpdateView {
            out: new_app(true),
            ..Default::default()
        };
        assert!(note(&w, &view, false).1);
        let (said, can) = note(&w, &view, true);
        assert!(!can);
        assert_eq!(said.text, "Switch off to update.");
        // A failure is said, and can be tried again.
        view.trouble = Some(UpdateTrouble::Swap(Trouble::StillRunning));
        let (said, can) = note(&w, &view, false);
        assert!(can && said.tone == Tone::Orange);
        view.out = new_app(false);
        assert!(!note(&w, &view, false).1);
        view.busy = Some(Arc::new(Download::default()));
        assert_eq!(note(&w, &view, false).0.text, "Downloading… 0 %");
    }

    #[test]
    fn every_reason_has_its_words_in_both_languages() {
        let error = || "Access is denied. (os error 5)".to_string();
        let file = || r"D:\SideStick\LICENSE".to_string();
        for w in [Words::english(), Words::french()] {
            for why in [
                Trouble::DevBuild,
                Trouble::NotSideStick,
                Trouble::StillRunning,
                Trouble::CantWrite {
                    file: file(),
                    error: error(),
                },
                Trouble::NoBackup { error: error() },
                Trouble::WontRun { error: error() },
                Trouble::CantReplace {
                    file: file(),
                    error: error(),
                },
                Trouble::NotPutBack {
                    folder: file(),
                    error: error(),
                },
                Trouble::Cut,
                Trouble::Unknown,
            ] {
                let said = why_not(&w, &why);
                assert!(
                    !["updates.", "{", "os error"]
                        .iter()
                        .any(|x| said.contains(x)),
                    "{why:?}: {said}"
                );
            }
        }
    }
}
