//! How files on Linux are held so that nobody changes them.
//!
//! Linux cannot keep others from writing a file that has a name: locks bind only those who ask for them, and every program of the user can take back a missing
//! permission. A file that is made without a name (`O_TMPFILE`) and can never get one (`O_EXCL`) can only be opened by those who are given it, and this program
//! gives it to nobody. What is left is the way through `/proc/<number>/fd`, which the kernel opens only for those who may look into the memory of this program
//! as a debugger does, and only until the file is mapped and closed.
//!
//! That is relied on only for file systems in the kernel that keep their files on this computer. A server or a program behind a file system could do as it
//! likes.

use std::{fs::File, io, path::Path};

use rustix::{
    fs::{FallocateFlags, FsWord, Mode, OFlags, fallocate, fstatfs, open as open_file},
    io::Errno,
};

use crate::file_bytes::{OpenedFile, unlinked};

/// The numbers of the file systems that keep the promise: ext4, `XFS`, `Btrfs`, F2FS and tmpfs.
const KNOWN_FILE_SYSTEMS: [FsWord; 5] = [0xEF53, 0x5846_5342, 0x9123_683E, 0xF2F5_2010, 0x0102_1994];

/// Opens the file at `path` for reading. Others can change it.
///
/// # Errors
///
/// Returns the error of the operating system.
pub(crate) fn open(path: &Path) -> io::Result<OpenedFile> {
    Ok(OpenedFile { file: File::open(path)?, is_unchanging: false })
}

/// Creates a file for `length` bytes on the drive of `folder` that has no name, so that it is gone once it is closed, also when this program crashes.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible, for example because the drive has less room.
pub(crate) fn create(folder: &Path, length: u64) -> io::Result<OpenedFile> {
    let flags = OFlags::TMPFILE | OFlags::EXCL | OFlags::RDWR | OFlags::CLOEXEC;
    let opened = match open_file(folder, flags, Mode::RUSR | Mode::WUSR) {
        Ok(descriptor) => {
            let file = File::from(descriptor);
            let is_unchanging = is_unchanging_file_system(fstatfs(&file)?.f_type);
            OpenedFile { file, is_unchanging }
        }
        // These are the answers of file systems and kernels that know no files without a name.
        Err(Errno::OPNOTSUPP | Errno::ISDIR | Errno::INVAL) => OpenedFile { file: unlinked::create(folder)?, is_unchanging: false },
        Err(error) => return Err(error.into()),
    };
    if length > 0 {
        match fallocate(&opened.file, FallocateFlags::empty(), 0, length) {
            // Without this the drive can turn out to be full later, while the bytes are written.
            Ok(()) | Err(Errno::OPNOTSUPP) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(opened)
}

/// Returns whether files without a name stay as they are on the file system with the number `number`.
pub(crate) fn is_unchanging_file_system(number: FsWord) -> bool {
    KNOWN_FILE_SYSTEMS.contains(&number)
}

#[cfg(test)]
#[path = "../../tests/unit/file_bytes/linux.rs"]
mod tests;
