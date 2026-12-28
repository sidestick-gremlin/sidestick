//! Executable patterns (DESIGN.md "Profiles linked to executables"): which game a profile belongs to.
//!
//! A pattern is a glob on the full exe path, case-insensitive, `/` and `\` both accepted: `*` matches within
//! one folder, `**` any number of folders. `**/StarCitizen/*/Bin64/StarCitizen.exe` matches every Star Citizen
//! build on any drive. A path without wildcards is a pattern too, matching only itself. A bare exe name
//! (no folder) matches that name in any folder (EDGE_CASES P19). Generated patterns use
//! `/`, which needs no escaping in TOML.

/// A path or pattern as lowercase folder names.
fn segments(s: &str) -> Vec<String> {
    s.split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// A pattern as segments. A bare exe name, with no `/` or `\` (`sublime_text.exe`, written by hand), matches that
/// name in any folder, as `**/sublime_text.exe` (EDGE_CASES P19).
fn pattern_segments(pattern: &str) -> Vec<String> {
    let mut segs = segments(pattern);
    if !pattern.contains(['/', '\\']) && !segs.is_empty() {
        segs.insert(0, "**".to_string());
    }
    segs
}

/// The exe's file name, lowercase: `StarCitizen.exe` → `starcitizen.exe`.
pub fn file_name(path: &str) -> String {
    segments(path).pop().unwrap_or_default()
}

/// Whether `path` matches `pattern`.
pub fn matches(pattern: &str, path: &str) -> bool {
    matches_segments(&pattern_segments(pattern), &segments(path))
}

/// For a game whose full path can't be read (EDGE_CASES P11): whether its exe name matches the pattern's.
pub fn matches_name(pattern: &str, exe_name: &str) -> bool {
    let pattern = segments(pattern);
    match pattern.last() {
        Some(last) => glob_segment(last, &exe_name.to_lowercase()),
        None => false,
    }
}

fn matches_segments(pattern: &[String], path: &[String]) -> bool {
    match pattern.split_first() {
        None => path.is_empty(),
        Some((first, rest)) if first == "**" => {
            // Any number of folders, none included.
            (0..=path.len()).any(|skip| matches_segments(rest, &path[skip..]))
        }
        Some((first, rest)) => match path.split_first() {
            Some((p, path_rest)) => glob_segment(first, p) && matches_segments(rest, path_rest),
            None => false,
        },
    }
}

/// One folder or file name against one pattern segment, where `*` matches any run of characters.
fn glob_segment(pattern: &str, name: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let n: Vec<char> = name.chars().collect();
    // The classic two-pointer glob, with backtracking to the last `*`.
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < n.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == n[j] {
            i += 1;
            j += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

/// What linking an exe to a profile would do (EDGE_CASES P8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Link {
    /// One of the profile's patterns already matches it: nothing to add.
    AlreadyMatches(String),
    /// The same exe in another folder: `pattern` can become `with`, which matches both.
    Generalize { pattern: String, with: String },
    /// Nothing in common: add the path as a new pattern.
    New(String),
}

/// What to do with `path` for a profile that has these patterns.
pub fn link(patterns: &[String], path: &str) -> Link {
    if let Some(p) = patterns.iter().find(|p| matches(p, path)) {
        return Link::AlreadyMatches(p.clone());
    }
    for p in patterns {
        if let Some(with) = generalize(p, path) {
            return Link::Generalize {
                pattern: p.clone(),
                with,
            };
        }
    }
    Link::New(display_path(path))
}

/// One pattern matching both `pattern` (a path, or a pattern with `*` folders) and `path`, when they're the
/// same exe in different folders: the folders that differ become `*`, a different drive or a different number
/// of folders becomes `**`. None if the exe names differ, or the pattern already uses `**`.
pub fn generalize(pattern: &str, path: &str) -> Option<String> {
    let a = original_segments(pattern);
    let b = original_segments(path);
    let (a_last, b_last) = (a.last()?, b.last()?);
    if a_last.to_lowercase() != b_last.to_lowercase() || a.iter().any(|s| s == "**") {
        return None;
    }
    let same = |x: &str, y: &str| x == "*" || x.to_lowercase() == y.to_lowercase();
    let mut out: Vec<String> = Vec::new();
    if a.len() == b.len() {
        for (x, y) in a.iter().zip(&b) {
            out.push(if same(x, y) { x.clone() } else { "*".into() });
        }
        // A different drive: any drive, any depth above.
        if out[0] == "*" {
            out[0] = "**".into();
        }
    } else {
        // Common start and end, anything in between.
        let prefix = a.iter().zip(&b).take_while(|(x, y)| same(x, y)).count();
        let max_suffix = a.len().min(b.len()) - prefix;
        let suffix = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take(max_suffix)
            .take_while(|(x, y)| same(x, y))
            .count();
        out.extend(a[..prefix].iter().cloned());
        out.push("**".into());
        out.extend(a[a.len() - suffix..].iter().cloned());
    }
    Some(out.join("/"))
}

/// Path segments as written (case kept), for display and generated patterns.
fn original_segments(s: &str) -> Vec<String> {
    s.split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect()
}

/// A path as a pattern, with `/`.
fn display_path(path: &str) -> String {
    original_segments(path).join("/")
}

/// The first profile (by position) whose patterns match this exe, by path, or by name only if the path
/// couldn't be read (P11).
pub fn profile_for<'a>(
    profiles: impl IntoIterator<Item = &'a [String]>,
    path: Option<&str>,
    name: &str,
) -> Option<usize> {
    profiles.into_iter().position(|patterns| {
        patterns.iter().any(|p| match path {
            Some(path) => matches(p, path),
            None => matches_name(p, name),
        })
    })
}

/// Whether `pattern` takes this program: by path, or by exe name only when the path can't be read (P11).
pub fn takes(pattern: &str, path: Option<&str>, name: &str) -> bool {
    match path {
        Some(path) => matches(pattern, path),
        None => matches_name(pattern, name),
    }
}

/// The Games dialog's "linked to another profile" (DESIGN.md "The Games dialog", 7): the profiles other than `here`
/// with a pattern that takes this program, by position.
pub fn linked_elsewhere(
    profiles: &[Vec<String>],
    here: usize,
    path: Option<&str>,
    name: &str,
) -> Vec<usize> {
    (profiles.iter().enumerate())
        .filter(|(i, patterns)| *i != here && patterns.iter().any(|p| takes(p, path, name)))
        .map(|(i, _)| i)
        .collect()
}

/// Linking moves the game (DESIGN.md "The Games dialog", 7): the patterns that take it go from `patterns`;
/// how many went.
pub fn unlink_program(patterns: &mut Vec<String>, path: Option<&str>, name: &str) -> usize {
    let before = patterns.len();
    patterns.retain(|p| !takes(p, path, name));
    before - patterns.len()
}

/// The profile list's orange dot (DESIGN.md "The Games dialog", 8): for each profile, linked but never used:
/// every exe its patterns found on this PC (`found`: `None` while still searching, or for a pattern that can't be
/// searched) is taken by another profile first. A pattern that found nothing says nothing (that's "not found").
pub fn never_used(
    profiles: &[Vec<String>],
    found: &dyn Fn(&str) -> Option<Vec<String>>,
) -> Vec<bool> {
    (profiles.iter().enumerate())
        .map(|(i, patterns)| {
            let mut paths = Vec::new();
            for p in patterns {
                match found(p) {
                    Some(f) if !f.is_empty() => paths.extend(f),
                    _ => return false,
                }
            }
            !paths.is_empty()
                && paths.iter().all(|path| {
                    profile_for(
                        profiles.iter().map(Vec::as_slice),
                        Some(path),
                        &file_name(path),
                    )
                    .is_some_and(|first| first != i)
                })
        })
        .collect()
}

/// The pattern's exe name as written: `**/StarCitizen/*/Bin64/StarCitizen.exe` → `StarCitizen.exe`.
pub fn exe_name(pattern: &str) -> &str {
    pattern.rsplit(['/', '\\']).next().unwrap_or(pattern)
}

/// What each single `*` folder of the pattern matched in `path`, as written in `path`: the build of a game
/// (`**/StarCitizen/*/Bin64/StarCitizen.exe` on `C:/…/StarCitizen/LIVE/Bin64/StarCitizen.exe` → `["LIVE"]`).
/// None if it doesn't match, or the pattern has `**` anywhere but at its start (no single reading).
pub fn wildcard_folders(pattern: &str, path: &str) -> Option<Vec<String>> {
    if !matches(pattern, path) {
        return None;
    }
    let pattern: Vec<&str> = pattern
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    let path: Vec<&str> = path.split(['/', '\\']).filter(|p| !p.is_empty()).collect();
    let tail = match pattern.split_first() {
        Some((&"**", rest)) => rest,
        _ => &pattern[..],
    };
    if tail.contains(&"**") || tail.len() > path.len() {
        return None;
    }
    let path_tail = &path[path.len() - tail.len()..];
    Some(
        tail.iter()
            .zip(path_tail)
            .filter(|(p, _)| **p == "*")
            .map(|(_, s)| (*s).to_string())
            .collect(),
    )
}

/// How many folders deep a leading `**` looks, in [`find_on_disk`].
pub const FIND_DEPTH: usize = 4;

/// The exe files under `root` that `pattern` matches, for showing a game's builds (the Games line). A leading
/// `**` looks at most [`FIND_DEPTH`] folders deep, past `Windows` and `$…` system folders, junctions and symlinks;
/// the rest of the pattern is followed folder by folder (a junction there is followed: games get moved that way). Paths come back as written on disk.
pub fn find_on_disk(pattern: &str, root: &std::path::Path) -> Vec<std::path::PathBuf> {
    let segs = pattern_segments(pattern);
    let mut found = Vec::new();
    walk(root, &segs, FIND_DEPTH, &mut found);
    found
}

fn walk(dir: &std::path::Path, segs: &[String], depth: usize, found: &mut Vec<std::path::PathBuf>) {
    let Some((first, rest)) = segs.split_first() else {
        return;
    };
    let entries = || std::fs::read_dir(dir).into_iter().flatten().flatten();
    let name_of = |p: &std::path::Path| {
        p.file_name()
            .map(|n| n.to_string_lossy().to_lowercase())
            .unwrap_or_default()
    };
    if first == "**" {
        walk(dir, rest, depth, found);
        if depth == 0 {
            return;
        }
        // Real folders only: the entry's own type, so junctions and symlinks (`Application Data`-style loops,
        // folders on another drive) are never followed while searching. A pattern's named folders still are.
        for sub in entries()
            .filter(|e| e.file_type().is_ok_and(|t| t.is_dir()))
            .map(|e| e.path())
        {
            let name = name_of(&sub);
            if name == "windows" || name.starts_with('$') {
                continue;
            }
            walk(&sub, segs, depth - 1, found);
        }
        return;
    }
    for entry in entries().map(|e| e.path()) {
        if !glob_segment(first, &name_of(&entry)) {
            continue;
        }
        if rest.is_empty() {
            if entry.is_file() {
                found.push(entry);
            }
        } else if entry.is_dir() {
            walk(&entry, rest, 0, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_builds_on_disk() {
        let root = std::env::temp_dir().join(format!("sidestick-find-{}", std::process::id()));
        for build in ["LIVE", "PTU"] {
            let bin = root
                .join("Games")
                .join("RSI")
                .join("StarCitizen")
                .join(build)
                .join("Bin64");
            std::fs::create_dir_all(&bin).unwrap();
            std::fs::write(bin.join("StarCitizen.exe"), b"").unwrap();
        }
        let mut found = find_on_disk("**/RSI/StarCitizen/*/Bin64/StarCitizen.exe", &root);
        found.sort();
        let builds: Vec<String> = found
            .iter()
            .filter_map(|p| {
                wildcard_folders(
                    "**/RSI/StarCitizen/*/Bin64/StarCitizen.exe",
                    &p.to_string_lossy(),
                )
            })
            .flatten()
            .collect();
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(builds, ["LIVE", "PTU"]);
    }

    /// A link back up the tree (an `Application Data`-style loop) isn't searched: the game is found once.
    #[cfg(unix)]
    #[test]
    fn the_search_skips_links() {
        let root = std::env::temp_dir().join(format!("sidestick-links-{}", std::process::id()));
        let bin = root.join("Games").join("Game");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("game.exe"), b"").unwrap();
        std::os::unix::fs::symlink(&root, root.join("Games").join("loop")).unwrap();
        let found = find_on_disk("**/Game/game.exe", &root);
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(found, [bin.join("game.exe")]);
    }

    #[test]
    fn the_builds_a_pattern_matched() {
        let p = "**/RSI/StarCitizen/*/Bin64/StarCitizen.exe";
        assert_eq!(exe_name(p), "StarCitizen.exe");
        assert_eq!(
            wildcard_folders(
                p,
                r"C:\Program Files\Roberts Space Industries\RSI\StarCitizen\PTU\Bin64\StarCitizen.exe"
            ),
            Some(vec!["PTU".to_string()])
        );
        assert_eq!(wildcard_folders(p, "D:/Games/Other/game.exe"), None);
        assert_eq!(
            wildcard_folders("C:/a/**/b/*.exe", "C:/a/x/b/g.exe"),
            None,
            "no single reading"
        );
    }

    const SC: &str = "**/StarCitizen/*/Bin64/StarCitizen.exe";

    #[test]
    fn star_citizen_builds_match_and_the_launchers_dont() {
        assert!(matches(
            SC,
            r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe"
        ));
        assert!(matches(SC, r"D:\RSI\StarCitizen\PTU\Bin64\StarCitizen.exe"));
        assert!(matches(
            SC,
            r"C:\Program Files\Roberts Space Industries\StarCitizen\TECH-PREVIEW\Bin64\StarCitizen.exe"
        ));
        assert!(
            matches(SC, r"c:\rsi\starcitizen\live\bin64\STARCITIZEN.EXE"),
            "any case"
        );
        assert!(!matches(
            SC,
            r"C:\RSI\StarCitizen\LIVE\StarCitizen_Launcher.exe"
        ));
        assert!(!matches(
            SC,
            r"C:\Program Files\Roberts Space Industries\RSI Launcher\RSI Launcher.exe"
        ));
        // `*` stays within one folder.
        assert!(!matches(
            SC,
            r"C:\RSI\StarCitizen\LIVE\extra\Bin64\StarCitizen.exe"
        ));
    }

    #[test]
    fn globs_within_names_and_exact_paths() {
        assert!(matches(
            "**/Game-*-Shipping.exe",
            r"E:\Games\X\Game-Win64-Shipping.exe"
        ));
        assert!(!matches("**/Game-*-Shipping.exe", r"E:\Games\X\Game.exe"));
        let exact = r"C:\Games\Foo\foo.exe";
        assert!(matches(exact, "c:/games/foo/FOO.EXE"));
        assert!(!matches(exact, r"C:\Games\Foo2\foo.exe"));
        assert!(matches_name(SC, "StarCitizen.exe"));
        assert!(!matches_name(SC, "StarCitizen_Launcher.exe"));
    }

    #[test]
    fn a_bare_exe_name_matches_in_any_folder() {
        // EDGE_CASES P19: written by hand, `executables = ["sublime_text.exe"]`.
        let bare = "sublime_text.exe";
        assert!(matches(
            bare,
            r"C:\Program Files\Sublime Text\sublime_text.exe"
        ));
        assert!(matches(bare, "D:/sublime_text.exe"));
        assert!(matches("Sublime_*.exe", r"C:\Tools\sublime_text.exe"));
        assert!(!matches(bare, r"C:\Program Files\Sublime Text\subl.exe"));
        // A slash makes it a path again (P3): only that one.
        assert!(!matches(
            "Tools/sublime_text.exe",
            r"C:\Other\sublime_text.exe"
        ));
    }

    #[test]
    fn a_second_build_generalizes_the_pattern() {
        // A LIVE on C: and a PTU on D: (EDGE_CASES P13).
        let live = r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe".to_string();
        let ptu = r"D:\RSI\StarCitizen\PTU\Bin64\StarCitizen.exe";
        let Link::Generalize { pattern, with } = link(std::slice::from_ref(&live), ptu) else {
            panic!()
        };
        assert_eq!(pattern, live);
        assert_eq!(with, "**/RSI/StarCitizen/*/Bin64/StarCitizen.exe");
        assert!(matches(&with, &live) && matches(&with, ptu));
        // Once generalized, the next build is already in.
        let eptu = r"D:\RSI\StarCitizen\EPTU\Bin64\StarCitizen.exe";
        assert_eq!(
            link(std::slice::from_ref(&with), eptu),
            Link::AlreadyMatches(with)
        );
    }

    #[test]
    fn different_depths_and_other_exes() {
        let a = r"C:\Games\Foo\foo.exe";
        let b = r"C:\Games\Steam\steamapps\common\Foo\foo.exe";
        let g = generalize(a, b).unwrap();
        assert_eq!(g, "C:/Games/**/Foo/foo.exe");
        assert!(matches(&g, a) && matches(&g, b));
        assert_eq!(generalize(a, r"C:\Games\Bar\bar.exe"), None);
        assert_eq!(
            link(&[a.to_string()], r"C:\Games\Bar\bar.exe"),
            Link::New("C:/Games/Bar/bar.exe".into())
        );
    }

    #[test]
    fn the_first_matching_profile_wins() {
        let sc = vec![SC.to_string()];
        let other = vec!["**/foo.exe".to_string()];
        let profiles = [sc.as_slice(), other.as_slice()];
        let path = r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe";
        assert_eq!(
            profile_for(profiles, Some(path), "StarCitizen.exe"),
            Some(0)
        );
        assert_eq!(profile_for(profiles, None, "foo.exe"), Some(1));
        assert_eq!(
            profile_for(profiles, Some(r"C:\x\bar.exe"), "bar.exe"),
            None
        );
    }

    #[test]
    fn linking_moves_the_game_and_shadowed_profiles_show() {
        let live = r"C:\RSI\StarCitizen\LIVE\Bin64\StarCitizen.exe";
        let profiles = vec![
            vec![r"**\StarCitizen\*\Bin64\StarCitizen.exe".to_string()],
            vec![],
            vec![live.to_string()],
        ];
        // Linking LIVE to profile 1: profiles 0 and 2 take it now.
        assert_eq!(
            linked_elsewhere(&profiles, 1, Some(live), "StarCitizen.exe"),
            vec![0, 2]
        );
        assert_eq!(
            linked_elsewhere(&profiles, 0, Some(live), "StarCitizen.exe"),
            vec![2]
        );
        // By name only (P11).
        assert_eq!(
            linked_elsewhere(&profiles, 1, None, "StarCitizen.exe"),
            vec![0, 2]
        );
        let mut p = profiles[0].clone();
        assert_eq!(unlink_program(&mut p, Some(live), "StarCitizen.exe"), 1);
        assert!(p.is_empty());
        let mut p = vec!["sublime_text.exe".to_string()];
        assert_eq!(unlink_program(&mut p, Some(live), "StarCitizen.exe"), 0);

        // Profile 2's only exe is taken by profile 0 first: never used. Profile 0 isn't; profile 1 has no game.
        let found = |p: &str| -> Option<Vec<String>> {
            Some(if p.contains('*') {
                vec![live.to_string(), live.replace("LIVE", "PTU")]
            } else {
                vec![live.to_string()]
            })
        };
        assert_eq!(never_used(&profiles, &found), vec![false, false, true]);
        // Still searching, or nothing found: no orange.
        assert_eq!(never_used(&profiles, &|_| None), vec![false, false, false]);
        assert_eq!(
            never_used(&profiles, &|_| Some(Vec::new())),
            vec![false, false, false]
        );
    }
}
