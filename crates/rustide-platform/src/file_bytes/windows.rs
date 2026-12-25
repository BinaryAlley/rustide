//! How files on Windows are held so that nobody changes them.
//!
//! A file that is open with [`FILE_SHARE_READ`] alone cannot be opened by anybody for writing, shortening, renaming or deleting. It cannot be opened like that
//! either while somebody has it open for one of these, or has a writable view of it without a handle: NTFS and `ReFS` look for such views too, as the
//! documentation of `MmDoesFileHaveUserWritableReferences` asks of file systems, and the tests check it. So one successful call is the whole promise.
//!
//! It is relied on only for a built-in drive with one of these two file systems. A server decides for itself what it lets others do, and a drive can be pulled
//! out. A driver, or an administrator who writes to the drive below its file system, can break the promise, as they can change the memory of any program.

use std::{
    fs::File,
    hash::{BuildHasher as _, RandomState},
    io,
    os::windows::{
        fs::{MetadataExt as _, OpenOptionsExt as _},
        io::AsRawHandle as _,
    },
    path::Path,
    ptr,
};

use windows_sys::Win32::{
    Foundation::{GENERIC_READ, GENERIC_WRITE},
    Storage::FileSystem::{
        DELETE, FILE_ATTRIBUTE_OFFLINE, FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS, FILE_FLAG_DELETE_ON_CLOSE, FILE_SHARE_READ, GetDriveTypeW,
        GetFinalPathNameByHandleW, GetVolumeInformationByHandleW, VOLUME_NAME_GUID,
    },
};

use crate::file_bytes::OpenedFile;

/// The kind of a drive that is built in. The bindings have it among old functions that nothing else here needs.
pub(crate) const FIXED_DRIVE: u32 = 3;

/// The file systems that keep the promise.
const KNOWN_FILE_SYSTEMS: [&str; 2] = ["NTFS", "ReFS"];

/// How many UTF-16 units the longest path has, with the zero behind it.
const LONGEST_PATH: usize = 32_768;

/// How many UTF-16 units the longest name of a file system has, with the zero behind it.
const LONGEST_FILE_SYSTEM_NAME: usize = 261;

/// Opens the file at `path` for reading so that nobody changes it meanwhile.
///
/// # Errors
///
/// Returns the error of the operating system, which is a sharing violation when somebody can still write the file.
pub(crate) fn open(path: &Path) -> io::Result<OpenedFile> {
    held(File::options().read(true).share_mode(FILE_SHARE_READ).open(path)?)
}

/// Creates a file of `length` bytes in `folder` that nobody else can ever write and that is deleted once it is closed, also when this program crashes.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible, for example because the drive has less room.
pub(crate) fn create(folder: &Path, length: u64) -> io::Result<OpenedFile> {
    let path = folder.join(format!("{:016x}.tmp", RandomState::new().hash_one(length)));
    let mut options = File::options();
    options.write(true).create_new(true).access_mode(GENERIC_READ | GENERIC_WRITE | DELETE).share_mode(FILE_SHARE_READ);
    let file = options.custom_flags(FILE_FLAG_DELETE_ON_CLOSE).open(path)?;
    file.set_len(length)?;
    held(file)
}

/// Returns `file`, which must be open with [`FILE_SHARE_READ`] alone, with whether its drive keeps the promise that comes with that.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell the attributes of the file.
fn held(file: File) -> io::Result<OpenedFile> {
    // The content of such a file comes from elsewhere when it is read, which can fail at any moment.
    let is_elsewhere = file.metadata()?.file_attributes() & (FILE_ATTRIBUTE_OFFLINE | FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS) != 0;
    let is_unchanging = !is_elsewhere && is_unchanging_place(drive_type_of(&file).unwrap_or(0), &file_system_of(&file).unwrap_or_default());
    Ok(OpenedFile { file, is_unchanging })
}

/// Returns whether a drive of the kind `drive_type` with the file system called `file_system` keeps others from writing a file as this module needs it.
pub(crate) fn is_unchanging_place(drive_type: u32, file_system: &str) -> bool {
    drive_type == FIXED_DRIVE && KNOWN_FILE_SYSTEMS.contains(&file_system)
}

/// Returns the kind of the drive that `file` is on, or `None` when it is on none of this computer.
#[expect(unsafe_code, reason = "asking for the drive of a file is a call into kernel32, which Rust can only make as unsafe code")]
fn drive_type_of(file: &File) -> Option<u32> {
    let mut path = vec![0_u16; LONGEST_PATH];
    let size = u32::try_from(path.len()).ok()?;
    // SAFETY: The file is open during the call, and `path` is writable for `size` units.
    let length = unsafe { GetFinalPathNameByHandleW(file.as_raw_handle(), path.as_mut_ptr(), size, VOLUME_NAME_GUID) };
    // The path begins with the name of the drive, `\\?\Volume{...}\`. A file on another computer has no such path.
    let brace = path.get(..usize::try_from(length).ok()?)?.iter().position(|unit| *unit == u16::from(b'}'))?;
    path.truncate(brace.checked_add(1)?);
    path.extend([u16::from(b'\\'), 0]);
    // SAFETY: `path` ends with a zero and lives during the call.
    Some(unsafe { GetDriveTypeW(path.as_ptr()) })
}

/// Returns the name of the file system that `file` is on, or `None` when Windows does not tell.
#[expect(unsafe_code, reason = "asking for the file system of a file is a call into kernel32, which Rust can only make as unsafe code")]
fn file_system_of(file: &File) -> Option<String> {
    let mut name = [0_u16; LONGEST_FILE_SYSTEM_NAME];
    let size = u32::try_from(name.len()).ok()?;
    let (handle, nothing) = (file.as_raw_handle(), ptr::null_mut());
    // SAFETY: The file is open during the call, `name` is writable for `size` units, and what is not wanted may be null.
    let is_done = unsafe { GetVolumeInformationByHandleW(handle, ptr::null_mut(), 0, nothing, nothing, nothing, name.as_mut_ptr(), size) };
    let text = name.split(|unit| *unit == 0).next().filter(|_| is_done != 0)?;
    String::from_utf16(text).ok()
}

#[cfg(test)]
#[path = "../../tests/unit/file_bytes/windows.rs"]
mod tests;
