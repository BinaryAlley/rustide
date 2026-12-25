//! The user that a process runs for, on Windows.

use std::{
    fmt::Write as _,
    io,
    os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    ptr, slice,
};

use windows_sys::Win32::{
    Security::{GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    System::Threading::OpenProcessToken,
};

/// How many parts of 8 bytes hold the user of a process: 16 bytes for a pointer and flags, and at most 68 for the number of the user it points to.
const USER_PARTS: usize = 11;

/// Returns the number (`SID`) of the user that `process` runs for, as Windows writes it. Two of them are the same user when their bytes are the same.
///
/// # Errors
///
/// Returns the operating system's error when it does not tell.
#[expect(unsafe_code, reason = "asking for the user of a process is a call into advapi32, which Rust can only make as unsafe code")]
pub(crate) fn user_of(process: &OwnedHandle) -> io::Result<Vec<u8>> {
    let mut token = ptr::null_mut();
    // SAFETY: The process is open during the call, and `token` is writable.
    let is_open = unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &raw mut token) };
    if is_open == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just opened, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut buffer = [0_u64; USER_PARTS];
    let size = u32::try_from(size_of_val(&buffer)).map_err(io::Error::other)?;
    let mut needed = 0;
    // SAFETY: The token is open during the call, and `buffer` is writable for `size` bytes.
    let is_done = unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, (&raw mut buffer).cast(), size, &raw mut needed) };
    if is_done == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The call has written a `TOKEN_USER` to the beginning of `buffer`, which is longer than that and aligned to 8 bytes, as the pointer in it needs.
    let user = unsafe { (&raw const buffer).cast::<TOKEN_USER>().read() }.User.Sid;
    // SAFETY: The call has succeeded, so the pointer leads to a valid number of a user, which is in `buffer` too.
    let length = unsafe { GetLengthSid(user) };
    // SAFETY: The number has `length` bytes, all of them written by the call, and `buffer` lives and does not change until they are copied.
    let bytes = unsafe { slice::from_raw_parts(user.cast::<u8>(), usize::try_from(length).map_err(io::Error::other)?) };
    Ok(bytes.to_vec())
}

/// Returns the number of a user, which [`user_of`] has told as `bytes`, as text, such as `S-1-5-18`.
///
/// # Errors
///
/// Returns an error of the kind [`InvalidData`](io::ErrorKind::InvalidData) when it is no number of a user.
pub(crate) fn user_text(bytes: &[u8]) -> io::Result<String> {
    let text = || {
        let (&[revision, _count, high, authority @ ..], parts) = bytes.split_first_chunk::<8>()?;
        // The authority has six bytes, the highest first. No authority of Windows needs the first of them.
        let authority = authority.into_iter().fold(u64::from(high), |number, byte| (number << 8) | u64::from(byte));
        let mut text = format!("S-{revision}-{authority}");
        let (parts, rest) = parts.as_chunks::<4>();
        for part in parts {
            write!(text, "-{}", u32::from_le_bytes(*part)).ok()?;
        }
        rest.is_empty().then_some(text)
    };
    text().ok_or_else(|| io::ErrorKind::InvalidData.into())
}

#[cfg(test)]
#[path = "../tests/unit/process_user.rs"]
mod tests;
