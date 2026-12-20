//! The [`AccessRights`] type.

use std::{fs::File, io, os::windows::io::AsRawHandle as _, ptr};

use windows_sys::Win32::{
    Foundation::{ERROR_INSUFFICIENT_BUFFER, ERROR_INVALID_FUNCTION, ERROR_NOT_SUPPORTED, HANDLE},
    Security::{
        CreatePrivateObjectSecurityEx, DACL_SECURITY_INFORMATION, DestroyPrivateObjectSecurity, GENERIC_MAPPING, GetKernelObjectSecurity,
        GetSecurityDescriptorLength, PSECURITY_DESCRIPTOR, SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED, SEF_DACL_AUTO_INHERIT, SetKernelObjectSecurity,
    },
    Storage::FileSystem::{FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, FILE_GENERIC_WRITE},
};

/// The handle that stands for the access token of this process in every process. It is never closed.
const OWN_TOKEN: isize = -4;

/// What the general rights in an access list mean for a file.
static RIGHTS_OF_FILES: GENERIC_MAPPING =
    GENERIC_MAPPING { GenericRead: FILE_GENERIC_READ, GenericWrite: FILE_GENERIC_WRITE, GenericExecute: FILE_GENERIC_EXECUTE, GenericAll: FILE_ALL_ACCESS };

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

    /// Returns the access rights that a new file of this user gets in `folder`, which must be open with the right to read its own, or `None` on a disk that has
    /// none.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when they cannot be read or worked out.
    pub(super) fn of_new_file_in(folder: &File) -> io::Result<Option<Self>> {
        Self::of(folder)?.map(Self::passed_on_to_file).transpose()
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

    /// Returns what a new file of this user gets in a folder with these rights.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that cannot be worked out.
    #[expect(unsafe_code, reason = "working out which access rights a folder passes on is a call into advapi32, which Rust can only make as unsafe code")]
    fn passed_on_to_file(mut self) -> io::Result<Self> {
        let mut made: PSECURITY_DESCRIPTOR = ptr::null_mut();
        let token: HANDLE = ptr::without_provenance_mut(OWN_TOKEN.cast_unsigned());
        let folder = self.descriptor.as_mut_ptr().cast();
        // SAFETY: the descriptor of the folder is one that Windows itself has written, whole and aligned, and only reads here. The creator's descriptor and the
        // type may be missing, the token is valid in every process, and Windows writes one pointer into `made`.
        let is_done = unsafe {
            CreatePrivateObjectSecurityEx(folder, ptr::null_mut(), &raw mut made, ptr::null(), 0, SEF_DACL_AUTO_INHERIT, token, &raw const RIGHTS_OF_FILES)
        };
        if is_done == 0 {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: the call above has succeeded, so there is a descriptor.
        let length = unsafe { GetSecurityDescriptorLength(made) } as usize;
        let mut descriptor = vec![0_u32; length.div_ceil(size_of::<u32>())];
        // SAFETY: the descriptor is in one piece of `length` bytes, the vector has at least as many, and the two do not overlap.
        unsafe {
            ptr::copy_nonoverlapping(made.cast::<u8>(), descriptor.as_mut_ptr().cast::<u8>(), length);
        }
        // SAFETY: the call above has made the descriptor for this one to free, and nobody uses it afterwards.
        if unsafe { DestroyPrivateObjectSecurity(&raw const made) } == 0 {
            tracing::debug!(error = %io::Error::last_os_error(), "the memory of a security descriptor was not freed");
        }
        Ok(Self { descriptor })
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
