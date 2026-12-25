//! The function [`free_space`].

use std::{io, path::Path};

/// Returns how many bytes this user can still write to the drive of the folder `folder`, which must be there.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell.
#[cfg(windows)]
#[expect(unsafe_code, reason = "asking for the room on a drive is a call into kernel32, which Rust can only make as unsafe code")]
pub fn free_space(folder: &Path) -> io::Result<u64> {
    use std::{os::windows::ffi::OsStrExt as _, ptr};

    use windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;

    let name: Vec<u16> = folder.as_os_str().encode_wide().chain([0]).collect();
    let mut bytes = 0;
    // SAFETY: `name` ends with a zero, `bytes` is writable, both live during the call, and what is not wanted may be null.
    let is_done = unsafe { GetDiskFreeSpaceExW(name.as_ptr(), &raw mut bytes, ptr::null_mut(), ptr::null_mut()) };
    if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(bytes) }
}

/// Returns how many bytes this user can still write to the drive of the folder `folder`, which must be there.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell.
#[cfg(unix)]
pub fn free_space(folder: &Path) -> io::Result<u64> {
    use rustix::fs::statvfs;

    let drive = statvfs(folder)?;
    Ok(drive.f_bavail.saturating_mul(drive.f_frsize))
}
