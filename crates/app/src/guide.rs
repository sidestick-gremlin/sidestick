//! The guide in the browser (DESIGN.md "The missing helpers' planning pass", "How it's made"): the release zip's
//! `guide\` folder beside the exe, opened at a check's section (the doctor's "Open the guide") or at its home (About).
//!
//! Windows' default handler drops the `#anchor` of a `file://` link (tried on a real PC, 2026-11-30: the page opened at its
//! top), so a small redirect page is written to the temp folder, carrying the whole link, and that page is opened.

use std::path::{Path, PathBuf};

use sidestick_doctor::Check;

/// The guide's folder (its `index.html` there): `guide\` beside the exe (the zip), or in a dev build under `target\`,
/// `target\guide\site` (what `tools/guide/build.py` makes) beside `target\debug` or `target\release`.
pub fn folder() -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let beside = exe.parent()?.join("guide");
    let built = exe.parent()?.parent()?.join("guide").join("site");
    [beside, built]
        .into_iter()
        .find(|d| d.join("index.html").is_file())
}

/// Whether there is a guide to open: the doctor's "Open the guide" and About's line show only then.
pub fn found() -> bool {
    // Looked up once: the folder doesn't come or go while the app runs (the views ask at every light check).
    static FOUND: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *FOUND.get_or_init(|| folder().is_some())
}

/// Opens the guide at `check`'s section, or at its home. `Err`: why not, for the session log.
pub fn open(check: Option<Check>) -> Result<(), String> {
    let dir = folder().ok_or("no guide beside the exe")?;
    let (page, anchor) = check.map_or(("index", None), |c| {
        let (page, anchor) = c.guide();
        (page, Some(anchor))
    });
    let file = dir.join(format!("{page}.html"));
    if !file.is_file() {
        return Err(format!("no {}", file.display()));
    }
    let url = link(&file, anchor);
    let redirect = std::env::temp_dir().join("SideStick-guide.html");
    std::fs::write(&redirect, page_to(&url)).map_err(|e| format!("{}: {e}", redirect.display()))?;
    shell_open(&redirect)
}

/// `file:///D:/Games/SideStick/guide/vjoy.html#vjoy-fits`: the path's separators turned, every byte but letters,
/// digits, `-._~/:` percent-encoded (a space, an accented user name).
fn link(file: &Path, anchor: Option<&str>) -> String {
    let path = file.display().to_string().replace('\\', "/");
    let path = path.strip_prefix("//?/").unwrap_or(&path);
    let mut url = String::from("file:///");
    for b in path.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
                url.push(b as char)
            }
            _ => url.push_str(&format!("%{b:02X}")),
        }
    }
    if let Some(a) = anchor {
        url.push('#');
        url.push_str(a);
    }
    url
}

/// The redirect page: straight on to `url`, the anchor kept; a link if the browser stops there.
fn page_to(url: &str) -> String {
    format!(
        "<!doctype html>\n<meta charset=\"utf-8\">\n<meta http-equiv=\"refresh\" content=\"0; url={url}\">\n\
         <script>location.replace(\"{url}\")</script>\n<title>SideStick</title>\n<a href=\"{url}\">{url}</a>\n"
    )
}

fn shell_open(file: &Path) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, path) = (wide("open"), wide(&file.display().to_string()));
    let done = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            path.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    match done as isize > 32 {
        true => Ok(()),
        false => Err(format!("ShellExecute said {}", done as isize)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_keeps_its_anchor_and_encodes_what_a_url_cant_hold() {
        assert_eq!(
            link(
                Path::new(r"D:\Games\Side Stick\guide\vjoy.html"),
                Some("vjoy-fits")
            ),
            "file:///D:/Games/Side%20Stick/guide/vjoy.html#vjoy-fits"
        );
        assert_eq!(
            link(Path::new(r"C:\Users\Zoé\guide\index.html"), None),
            "file:///C:/Users/Zo%C3%A9/guide/index.html"
        );
        assert!(page_to("file:///x.html#a").contains("location.replace(\"file:///x.html#a\")"));
    }
}
