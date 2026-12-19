//! The [`AccessRights`] type.

use std::{fs::File, io, os::windows::io::AsRawHandle as _, ptr};

use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED},
    Security::{DACL_SECURITY_INFORMATION, GetKernelObjectSecurity, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED, SetKernelObjectSecurity},
};

/// How many bits of the first part of a security descriptor come before its control bits.
const BITS_BEFORE_CONTROL: u32 = 16;

/// Who may do what with a file on Windows: its list of access rights, as a security descriptor in one piece.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct AccessRights {
    /// The descriptor, in parts of the size that it has to be aligned to.
    descriptor: Vec<u32>,
}

impl AccessRights {
    /// Returns the access rights of `file`, which must be open with the right to read them, or `None` on a disk that has none.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when they cannot be read.
    pub(super) fn of(file: &File) -> io::Result<Option<Self>> {
        let mut descriptor = Vec::new();
        loop {
            match read_descriptor(file, &mut descriptor) {
                Ok(()) => return Ok(Some(Self { descriptor })),
                Err(MissingRights::NeedsBytes(count)) => descriptor = vec![0; (count as usize).div_ceil(size_of::<u32>())],
                Err(MissingRights::NotOnThisDisk) => return Ok(None),
                Err(MissingRights::Unreadable(error)) => return Err(error),
            }
        }
    }

    /// Gives `file`, which must be open with the right to change its access rights, these ones in place of its own.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    #[expect(unsafe_code, reason = "giving a file its access rights is a call into advapi32, which Rust can only make as unsafe code")]
    pub(super) fn give_to(&self, file: &File) -> io::Result<()> {
        let mut descriptor = self.descriptor.clone();
        // Windows forgets that rights come from the folder unless it is asked to keep that in mind.
        if let Some(first) = descriptor.first_mut()
            && *first & (u32::from(SE_DACL_AUTO_INHERITED) << BITS_BEFORE_CONTROL) != 0
        {
            *first |= u32::from(SE_DACL_AUTO_INHERIT_REQ) << BITS_BEFORE_CONTROL;
        }
        // SAFETY: the handle is open during the call, and the descriptor is one that Windows itself has written, whole and aligned, and only reads here.
        let is_done = unsafe { SetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, descriptor.as_mut_ptr().cast()) };
        if is_done == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
    }
}

/// Why the access rights of a file were not read.
#[derive(Debug)]
enum MissingRights {
    /// They need this many bytes.
    NeedsBytes(u32),
    /// The disk does not know access rights.
    NotOnThisDisk,
    /// The operating system does not give them.
    Unreadable(io::Error),
}

/// Fills `descriptor` with the access rights of `file`.
#[expect(unsafe_code, reason = "reading the access rights of a file is a call into advapi32, which Rust can only make as unsafe code")]
fn read_descriptor(file: &File, descriptor: &mut [u32]) -> Result<(), MissingRights> {
    let size = u32::try_from(size_of_val(descriptor)).unwrap_or(u32::MAX);
    let buffer = if descriptor.is_empty() { ptr::null_mut() } else { descriptor.as_mut_ptr().cast() };
    let mut needed = 0;
    // SAFETY: the handle is open during the call, and Windows writes at most `size` bytes into the buffer, which is that long.
    let is_done = unsafe { GetKernelObjectSecurity(file.as_raw_handle(), DACL_SECURITY_INFORMATION, buffer, size, &raw mut needed) };
    if is_done != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    Err(match error.raw_os_error().map(i32::cast_unsigned) {
        Some(ERROR_INSUFFICIENT_BUFFER) if needed > size => MissingRights::NeedsBytes(needed),
        Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED) => MissingRights::NotOnThisDisk,
        _ => MissingRights::Unreadable(error),
    })
}

#[cfg(test)]
#[path = "../../tests/unit/whole_file/access_rights.rs"]
mod tests;
