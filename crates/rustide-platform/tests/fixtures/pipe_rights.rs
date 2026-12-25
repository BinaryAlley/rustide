//! The [`pipe_rights`] function.

use std::{
    fs::OpenOptions,
    io,
    os::windows::{fs::OpenOptionsExt as _, io::AsRawHandle as _},
    path::Path,
    ptr, slice,
};

use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::{
        Authorization::{ConvertSecurityDescriptorToStringSecurityDescriptorW, GetSecurityInfo, SDDL_REVISION_1, SE_KERNEL_OBJECT},
        DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
    },
    Storage::FileSystem::READ_CONTROL,
};

/// Returns who has which rights to the named pipe at `path`, in the operating system's own notation for them (SDDL). This connects to the pipe for a moment.
///
/// # Errors
///
/// Returns the operating system's error when the pipe is not there or does not tell its rights.
#[expect(unsafe_code, reason = "reading the rights of a pipe is a call into advapi32, which Rust can only make as unsafe code")]
pub fn pipe_rights(path: &Path) -> io::Result<String> {
    let pipe = OpenOptions::new().access_mode(READ_CONTROL).open(path)?;
    let mut descriptor: PSECURITY_DESCRIPTOR = ptr::null_mut();
    let (handle, wanted, no_part) = (pipe.as_raw_handle(), DACL_SECURITY_INFORMATION, ptr::null_mut());
    // SAFETY: `pipe` is open during the call, the parts that are not wanted may be null, and `descriptor` can take a pointer.
    let status = unsafe { GetSecurityInfo(handle, SE_KERNEL_OBJECT, wanted, ptr::null_mut(), ptr::null_mut(), no_part, ptr::null_mut(), &raw mut descriptor) };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status.cast_signed()));
    }
    let mut text = ptr::null_mut();
    let mut length = 0;
    // SAFETY: `descriptor` was just returned as a valid one, and `text` and `length` can take what the call returns.
    let is_converted =
        unsafe { ConvertSecurityDescriptorToStringSecurityDescriptorW(descriptor, SDDL_REVISION_1, wanted, &raw mut text, &raw mut length) } != 0;
    let error = io::Error::last_os_error();
    // SAFETY: The descriptor was allocated for this caller, who frees it once and does not use it any more.
    unsafe {
        LocalFree(descriptor);
    }
    if !is_converted {
        return Err(error);
    }
    let unit_count = usize::try_from(length).map_err(io::Error::other)?;
    // SAFETY: The call returned a text of `length` units at `text`, which nobody else has and which is freed only below.
    let rights = String::from_utf16_lossy(unsafe { slice::from_raw_parts(text, unit_count) }).trim_end_matches('\0').to_owned();
    // SAFETY: The text was allocated for this caller, who frees it once and does not use it any more.
    unsafe {
        LocalFree(text.cast());
    }
    Ok(rights)
}
