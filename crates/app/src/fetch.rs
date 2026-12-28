//! One file read from the web into memory, by Windows' own WinHTTP (IDEAS.md "The review of the add-ons list",
//! point 5): the PC's proxy settings and Windows' certificates. All the `unsafe` of the downloads is here.
//!
//! No cookie or login kept, nothing sent but the request itself, from "SideStick" (no version). The waits are short and `cancel`
//! is looked at between two reads; whoever asked never waits for this thread.
//!
//! One redirect is followed, GitHub's own: a release's file is asked at `github.com`, which answers with its address on
//! GitHub's download servers ([`hop`]). Any other is a refusal.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Networking::WinHttp::*;

/// Finding the address, connecting, sending: milliseconds each; then each read.
const CONNECT_MS: i32 = 5_000;
const READ_MS: i32 = 10_000;
/// Read at a time: `cancel` and the bar follow.
const CHUNK: usize = 16 * 1024;

/// Where a release's file is asked, and the servers it may send to. Every name of theirs, not today's one alone: GitHub
/// changing it would leave a SideStick unable to update for good. What comes is checked against a signed fingerprint anyway.
const GITHUB: &str = "github.com";
const ITS_SERVERS: &str = ".githubusercontent.com";
/// The longest address a redirect may give (about 900 today).
const MAX_HOP: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Failed {
    Cancelled,
    /// More than the most asked for.
    TooBig,
    /// The server answered something else than the file: its HTTP status.
    Status(u32),
    /// No connection, no answer, a certificate Windows refuses: the step and Windows' code, for the log.
    Network(&'static str, u32),
    /// Not an address this build may read.
    Address,
}

/// What a download shares with whoever shows it.
#[derive(Debug, Default)]
pub struct Watch {
    pub cancel: AtomicBool,
}

/// A WinHTTP handle, closed when dropped.
struct Handle(*mut c_void);

impl Handle {
    fn new(h: *mut c_void, step: &'static str) -> Result<Self, Failed> {
        match h.is_null() {
            true => Err(last(step)),
            false => Ok(Self(h)),
        }
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: a handle WinHTTP gave us, closed once.
        unsafe { WinHttpCloseHandle(self.0) };
    }
}

fn last(step: &'static str) -> Failed {
    Failed::Network(
        step,
        std::io::Error::last_os_error()
            .raw_os_error()
            .unwrap_or_default() as u32,
    )
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// An address in parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct At<'a> {
    /// https.
    secure: bool,
    host: &'a str,
    port: u16,
    /// From its first `/`.
    path: &'a str,
}

/// The parts of an address of ours: plain names only.
fn parts(url: &str) -> Option<At<'_>> {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(rest) => (true, rest),
        // The practice server on this PC, in a test build alone.
        None if cfg!(feature = "practice") => (false, url.strip_prefix("http://")?),
        None => return None,
    };
    let (host, path) = rest.split_at(rest.find('/')?);
    let (name, port) = match host.split_once(':') {
        Some((name, port)) => (name, port.parse().ok()?),
        None => (host, if secure { 443 } else { 80 }),
    };
    let plain = |t: &str, more: &str| {
        !t.is_empty()
            && (t.chars())
                .all(|c| c.is_ascii_alphanumeric() || "-._".contains(c) || more.contains(c))
    };
    (plain(name, "") && plain(path, "/") && (secure || name == HERE)).then_some(At {
        secure,
        host: name,
        port,
        path,
    })
}

/// The practice server's machine: this one.
const HERE: &str = "127.0.0.1";

/// Where a redirect from `from` leads, when it's one to follow: `github.com` to its own download servers, by https. Its address
/// is long and signed by GitHub (`?`, `&`, `%`), so only its host is ours to judge. In a test build, the practice server to itself.
fn hop<'a>(from: &At, to: &'a str) -> Option<At<'a>> {
    if to.len() > MAX_HOP || !to.bytes().all(|b| b.is_ascii_graphic()) || to.contains(['#', '\\']) {
        return None;
    }
    if cfg!(feature = "practice") && from.host == HERE {
        return parts(to);
    }
    let rest = to.strip_prefix("https://")?;
    let (host, path) = rest.split_at(rest.find('/')?);
    let name = host.strip_suffix(ITS_SERVERS)?;
    let plain = |label: &str| {
        !label.is_empty()
            && (label.bytes()).all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
    };
    (from.secure && from.host == GITHUB && name.split('.').all(plain)).then_some(At {
        secure: true,
        host,
        port: 443,
        path,
    })
}

/// The file at `url`, `most` bytes at the most.
pub fn get(url: &str, most: u64, watch: &Watch) -> Result<Vec<u8>, Failed> {
    get_showing(url, most, watch, |_| ())
}

/// The same, telling `read` how many bytes are in.
pub fn get_showing(
    url: &str,
    most: u64,
    watch: &Watch,
    read: impl Fn(u64),
) -> Result<Vec<u8>, Failed> {
    let at = parts(url).ok_or(Failed::Address)?;
    let (status, to) = match ask(&at, most, watch, &read)? {
        Answer::File(file) => return Ok(file),
        Answer::Moved(status, to) => (status, to),
    };
    let next = hop(&at, &to).ok_or(Failed::Status(status))?;
    match ask(&next, most, watch, &read)? {
        Answer::File(file) => Ok(file),
        // One, never a chain.
        Answer::Moved(status, _) => Err(Failed::Status(status)),
    }
}

/// What a server answers.
enum Answer {
    File(Vec<u8>),
    /// Elsewhere: its status, the address it gives.
    Moved(u32, String),
}

/// One request.
fn ask(at: &At, most: u64, watch: &Watch, read: &impl Fn(u64)) -> Result<Answer, Failed> {
    let (secure, port) = (at.secure, at.port);
    let (agent, host) = (wide("SideStick"), wide(at.host));
    let (path, verb) = (wide(at.path), wide("GET"));
    let stopped = || match watch.cancel.load(Ordering::Relaxed) {
        true => Err(Failed::Cancelled),
        false => Ok(()),
    };
    let ok = |done: i32, step| match done {
        0 => Err(last(step)),
        _ => Ok(()),
    };
    stopped()?;
    // SAFETY: every text is nul-terminated and outlives its call; a null name means "none" throughout.
    let session = Handle::new(
        unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                std::ptr::null(),
                std::ptr::null(),
                0,
            )
        },
        "open",
    )?;
    // SAFETY: a live session handle.
    let timed =
        unsafe { WinHttpSetTimeouts(session.0, CONNECT_MS, CONNECT_MS, CONNECT_MS, READ_MS) };
    ok(timed, "timeouts")?;
    // SAFETY: a live session handle, `host` nul-terminated.
    let server = Handle::new(
        unsafe { WinHttpConnect(session.0, host.as_ptr(), port, 0) },
        "connect",
    )?;
    // Past any copy kept on the way: the list is asked for afresh.
    let flags = WINHTTP_FLAG_REFRESH | if secure { WINHTTP_FLAG_SECURE } else { 0 };
    // SAFETY: a live connection handle, the texts nul-terminated.
    let request = Handle::new(
        unsafe {
            WinHttpOpenRequest(
                server.0,
                verb.as_ptr(),
                path.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                flags,
            )
        },
        "request",
    )?;
    let off: u32 =
        WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION;
    // SAFETY: the option is a u32, read during the call.
    let set = unsafe {
        WinHttpSetOption(
            request.0,
            WINHTTP_OPTION_DISABLE_FEATURE,
            (&raw const off).cast(),
            size_of::<u32>() as u32,
        )
    };
    ok(set, "options")?;
    // SAFETY: a live request handle; no headers, no body.
    let sent =
        unsafe { WinHttpSendRequest(request.0, std::ptr::null(), 0, std::ptr::null(), 0, 0, 0) };
    ok(sent, "send")?;
    stopped()?;
    // SAFETY: a request that was sent.
    ok(
        unsafe { WinHttpReceiveResponse(request.0, std::ptr::null_mut()) },
        "answer",
    )?;
    let (mut status, mut size) = (0u32, size_of::<u32>() as u32);
    // SAFETY: `status` is the u32 the flag asks for, `size` its size.
    let asked = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&raw mut status).cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    ok(asked, "status")?;
    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        return Ok(Answer::Moved(status, location(&request)));
    }
    if status != 200 {
        return Err(Failed::Status(status));
    }
    let mut out = Vec::new();
    let mut chunk = vec![0u8; CHUNK];
    loop {
        stopped()?;
        let mut n = 0u32;
        // SAFETY: `chunk` holds the CHUNK bytes said, `n` is written before the call returns (no async here).
        let done =
            unsafe { WinHttpReadData(request.0, chunk.as_mut_ptr().cast(), CHUNK as u32, &mut n) };
        ok(done, "read")?;
        if n == 0 {
            return Ok(Answer::File(out));
        }
        out.extend_from_slice(&chunk[..n as usize]);
        if out.len() as u64 > most {
            return Err(Failed::TooBig);
        }
        read(out.len() as u64);
    }
}

/// The address a redirect gives; empty when it gives none that reads, which leads nowhere.
fn location(request: &Handle) -> String {
    let mut text = vec![0u16; MAX_HOP + 1];
    let mut size = (text.len() * size_of::<u16>()) as u32;
    // SAFETY: `text` holds the `size` bytes said; a longer address fails and leaves it alone.
    let got = unsafe {
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_LOCATION,
            std::ptr::null(),
            text.as_mut_ptr().cast(),
            &mut size,
            std::ptr::null_mut(),
        )
    };
    match got {
        0 => String::new(),
        _ => String::from_utf16(&text[..size as usize / size_of::<u16>()]).unwrap_or_default(),
    }
}

/// No network is connected at all (the cable out, the Wi-Fi off): Windows asked, nothing sent. Its "no internet" alone isn't
/// one: it can be wrong. A Windows too old to say: false, the click tries.
pub fn no_network() -> bool {
    use windows_sys::Win32::Networking::WinSock::{
        NL_NETWORK_CONNECTIVITY_HINT, NetworkConnectivityLevelHintNone,
    };
    use windows_sys::Win32::System::LibraryLoader::{
        GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW,
    };
    type Ask = unsafe extern "system" fn(*mut NL_NETWORK_CONNECTIVITY_HINT) -> u32;
    // Looked up, not linked: SideStick wouldn't start at all on a Windows 10 from before 2004.
    static ASK: std::sync::OnceLock<Option<Ask>> = std::sync::OnceLock::new();
    let ask = ASK.get_or_init(|| {
        let dll = wide("iphlpapi.dll");
        // SAFETY: Windows' own DLL by its name, from System32 only; the function has this signature since it exists.
        unsafe {
            let dll = LoadLibraryExW(
                dll.as_ptr(),
                std::ptr::null_mut(),
                LOAD_LIBRARY_SEARCH_SYSTEM32,
            );
            if dll.is_null() {
                return None;
            }
            GetProcAddress(dll, c"GetNetworkConnectivityHint".as_ptr().cast())
                .map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Ask>(f))
        }
    });
    let Some(ask) = ask else {
        return false;
    };
    let mut hint = NL_NETWORK_CONNECTIVITY_HINT::default();
    // SAFETY: `hint` is the struct the function fills.
    unsafe { ask(&mut hint) == 0 && hint.ConnectivityLevel == NetworkConnectivityLevelHintNone }
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::net::TcpListener;

    use super::*;

    #[test]
    fn only_plain_https_addresses() {
        assert_eq!(
            parts("https://example.org/a/b-1.zip"),
            Some(At {
                secure: true,
                host: "example.org",
                port: 443,
                path: "/a/b-1.zip"
            })
        );
        for bad in [
            "ftp://example.org/a",
            "https://example.org",
            "https:///a",
            "https://me@example.org/a",
            "https://example.org/a?b",
            "https://example.org:x/a",
            "http://example.org/a",
            "http://127.0.0.1.evil.com/a",
        ] {
            assert_eq!(parts(bad), None, "{bad}");
        }
        let here = parts("http://127.0.0.1:8099/a");
        assert_eq!(here.is_some(), cfg!(feature = "practice"));
        assert_eq!(
            get("http://example.org/a", 9, &Watch::default()),
            Err(Failed::Address)
        );
    }

    #[test]
    fn only_githubs_own_redirect_is_followed() {
        let github = parts("https://github.com/a/b/releases/download/v1/a.zip").unwrap();
        let file = "https://release-assets.githubusercontent.com/x/1?sp=r&se=2026-12-28T14%3A13%3A44Z&sig=a%2Bb%3D";
        let to = hop(&github, file).unwrap();
        assert_eq!(
            (to.secure, to.host, to.port),
            (true, "release-assets.githubusercontent.com", 443)
        );
        assert!(to.path.starts_with("/x/1?sp=r&") && to.path.ends_with("sig=a%2Bb%3D"));
        assert!(hop(&github, "https://objects.githubusercontent.com/a").is_some());
        for bad in [
            "",
            "/a.zip",
            "http://release-assets.githubusercontent.com/a",
            "https://release-assets.githubusercontent.com",
            "https://githubusercontent.com/a",
            "https://.githubusercontent.com/a",
            "https://evil.com/a",
            "https://evil.com/release-assets.githubusercontent.com/a",
            "https://evilgithubusercontent.com/a",
            "https://a.githubusercontent.com.evil.com/a",
            "https://me@a.githubusercontent.com/a",
            "https://evil.com?.githubusercontent.com/a",
            "https://evil.com\\.githubusercontent.com/a",
            "https://a.githubusercontent.com:8443/a",
            "https://a.githubusercontent.com/a b",
            "https://a.githubusercontent.com/a\r\nHost: evil.com",
            "https://a.githubusercontent.com/é",
            "https://github.com/a",
        ] {
            assert_eq!(hop(&github, bad), None, "{bad:?}");
        }
        let long = format!("https://a.githubusercontent.com/{}", "a".repeat(MAX_HOP));
        assert_eq!(hop(&github, &long), None);
        // Anybody else's leads nowhere, GitHub's servers included.
        for from in ["https://example.org/a", "https://www.github.com/a"] {
            assert_eq!(hop(&parts(from).unwrap(), file), None, "{from}");
        }
    }

    /// The real thing, by hand: a published release's zip, asked as SideStick will.
    #[test]
    #[ignore = "goes online"]
    fn a_github_release_downloads() {
        let url = "https://github.com/sidestick-gremlin/sidestick/releases/download/v0.9.0/SideStick-0.9.0.zip";
        let seen = std::cell::Cell::new(0);
        let zip = get_showing(url, 13_936_959, &Watch::default(), |n| seen.set(n)).unwrap();
        assert_eq!((zip.len(), seen.get()), (13_936_959, 13_936_959));
        assert!(zip.starts_with(b"PK"));
        let out = std::env::temp_dir().join("sidestick-release-test.zip");
        std::fs::write(&out, &zip).unwrap();
        println!("{}", out.display());
        assert_eq!(get(url, 99, &Watch::default()), Err(Failed::TooBig));
        assert_eq!(
            get(
                &url.replace("0.9.0.zip", "0.0.0.zip"),
                99,
                &Watch::default()
            ),
            Err(Failed::Status(404))
        );
    }

    /// The real download, from a server of the test's own on this PC (a test build reads plain http there).
    #[test]
    #[cfg_attr(not(feature = "practice"), ignore = "needs --features practice")]
    fn a_file_a_refusal_a_redirect_one_too_big_and_a_cancel() {
        let server = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = format!("http://{}/", server.local_addr().unwrap());
        let root = at.clone();
        std::thread::spawn(move || {
            for mut s in server.incoming().flatten() {
                let mut asked = [0u8; 2048];
                let n = s.read(&mut asked).unwrap_or(0);
                let asked = String::from_utf8_lossy(&asked[..n]).into_owned();
                let answer: &[u8] = match asked.split(' ').nth(1).unwrap_or_default() {
                    "/file" => {
                        b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
                    }
                    "/who" => {
                        let said = asked.contains("User-Agent: SideStick\r\n");
                        let body = if said { "yes" } else { "no!" };
                        let _ = write!(s, "HTTP/1.1 200 OK\r\nContent-Length: 3\r\n\r\n{body}");
                        continue;
                    }
                    path @ ("/moved" | "/twice" | "/away" | "/nowhere") => {
                        let to = match path {
                            "/moved" => format!("Location: {root}file\r\n"),
                            "/twice" => format!("Location: {root}moved\r\n"),
                            "/away" => "Location: http://example.org/file\r\n".to_string(),
                            _ => String::new(),
                        };
                        let _ = write!(s, "HTTP/1.1 302 Found\r\n{to}Content-Length: 0\r\n\r\n");
                        continue;
                    }
                    "/cut" => {
                        b"HTTP/1.1 200 OK\r\nContent-Length: 50\r\nConnection: close\r\n\r\nhello"
                    }
                    _ => b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n",
                };
                let _ = s.write_all(answer);
            }
        });
        let ask = |path: &str, most| get(&format!("{at}{path}"), most, &Watch::default());
        assert_eq!(ask("file", 5), Ok(b"hello".to_vec()));
        assert_eq!(ask("who", 5), Ok(b"yes".to_vec()));
        assert_eq!(ask("file", 4), Err(Failed::TooBig));
        assert_eq!(ask("gone", 5), Err(Failed::Status(404)));
        assert_eq!(ask("moved", 5), Ok(b"hello".to_vec()));
        for path in ["twice", "away", "nowhere"] {
            assert_eq!(ask(path, 5), Err(Failed::Status(302)), "{path}");
        }
        // Cut on the way: WinHTTP may say so or give what came; whoever knows the size sees it's short.
        assert!(ask("cut", 50).is_ok_and(|b| b.len() < 50) || ask("cut", 50).is_err());
        let watch = Watch::default();
        watch.cancel.store(true, Ordering::Relaxed);
        assert_eq!(get(&format!("{at}file"), 5, &watch), Err(Failed::Cancelled));
    }
}
