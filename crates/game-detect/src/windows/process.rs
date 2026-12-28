//! Processes and windows, read with the least rights there are (good citizen rule): the process list, a
//! process's exe path and elevation, a window's title.

use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::{size_of, zeroed};
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{
    GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;

/// A process in the list: its exe name and its parent.
#[derive(Debug, Clone, PartialEq)]
pub struct Proc {
    pub name: String,
    pub parent: u32,
}

/// Every process running now, by pid.
pub fn snapshot() -> HashMap<u32, Proc> {
    let mut procs = HashMap::new();
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if snap == INVALID_HANDLE_VALUE {
            return procs;
        }
        let mut entry: PROCESSENTRY32W = zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut ok = Process32FirstW(snap, &mut entry);
        while ok != 0 {
            let name = from_wide(&entry.szExeFile);
            procs.insert(
                entry.th32ProcessID,
                Proc {
                    name,
                    parent: entry.th32ParentProcessID,
                },
            );
            ok = Process32NextW(snap, &mut entry);
        }
        CloseHandle(snap);
    }
    procs
}

/// What we may learn about a process: unknown when it refuses (a game running as admin or behind anti-cheat, P11).
#[derive(Debug)]
pub struct ProcessInfo {
    pub path: Option<String>,
    pub elevated: Option<bool>,
}

/// Whether our own process runs elevated (as admin), read once. Unknown reads as not elevated.
pub fn we_run_as_admin() -> bool {
    static ELEVATED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ELEVATED.get_or_init(|| process_info(std::process::id()).elevated == Some(true))
}

pub fn process_info(pid: u32) -> ProcessInfo {
    let mut info = ProcessInfo {
        path: None,
        elevated: None,
    };
    unsafe {
        let h: HANDLE = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return info;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0 {
            info.path = Some(String::from_utf16_lossy(&buf[..len as usize]));
        }
        let mut token: HANDLE = null_mut();
        if OpenProcessToken(h, TOKEN_QUERY, &mut token) != 0 {
            let mut elevation: TOKEN_ELEVATION = zeroed();
            let mut ret = 0u32;
            let size = size_of::<TOKEN_ELEVATION>() as u32;
            let ptr = &mut elevation as *mut TOKEN_ELEVATION as *mut c_void;
            if GetTokenInformation(token, TokenElevation, ptr, size, &mut ret) != 0 {
                info.elevated = Some(elevation.TokenIsElevated != 0);
            }
            CloseHandle(token);
        }
        CloseHandle(h);
    }
    info
}

/// A window's title (empty for a window that's gone: Windows checks the handle, nothing is dereferenced here).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn window_title(hwnd: HWND) -> String {
    let mut buf = [0u16; 512];
    let len = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len.max(0) as usize])
}

fn from_wide(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_wide_stops_at_nul() {
        let buf: Vec<u16> = "abc\0def".encode_utf16().collect();
        assert_eq!(from_wide(&buf), "abc");
    }
}
