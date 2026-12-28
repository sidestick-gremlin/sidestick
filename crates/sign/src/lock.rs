//! A secret locked by Windows to this user account (DPAPI), never asking anything.

#[cfg(windows)]
pub fn lock(clear: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::*;
    call(clear, "lock", |from, to| {
        // SAFETY: `from` points at `clear`, `to` is written by Windows; every other argument is "none".
        unsafe {
            CryptProtectData(
                from,
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                to,
            )
        }
    })
}

#[cfg(windows)]
pub fn open(locked: &[u8]) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::*;
    call(locked, "open", |from, to| {
        // SAFETY: as in `lock`.
        unsafe {
            CryptUnprotectData(
                from,
                std::ptr::null_mut(),
                std::ptr::null(),
                std::ptr::null(),
                std::ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                to,
            )
        }
    })
}

#[cfg(windows)]
fn call(
    data: &[u8],
    what: &str,
    ask: impl FnOnce(
        *const windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
        *mut windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB,
    ) -> i32,
) -> Result<Vec<u8>, String> {
    use windows_sys::Win32::Security::Cryptography::CRYPT_INTEGER_BLOB;
    let from = CRYPT_INTEGER_BLOB {
        cbData: data.len() as u32,
        pbData: data.as_ptr().cast_mut(),
    };
    let mut to = CRYPT_INTEGER_BLOB::default();
    if ask(&from, &mut to) == 0 {
        let e = std::io::Error::last_os_error();
        return Err(format!("Windows can't {what} the key: {e}"));
    }
    // SAFETY: Windows gave this many bytes, freed once below.
    unsafe {
        let out = std::slice::from_raw_parts(to.pbData, to.cbData as usize).to_vec();
        windows_sys::Win32::Foundation::LocalFree(to.pbData.cast());
        Ok(out)
    }
}

#[cfg(not(windows))]
pub fn lock(_: &[u8]) -> Result<Vec<u8>, String> {
    Err("keys are locked by Windows: run this on the PC".to_string())
}

#[cfg(not(windows))]
pub fn open(_: &[u8]) -> Result<Vec<u8>, String> {
    lock(&[])
}
