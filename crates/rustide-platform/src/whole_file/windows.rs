//! What a file on Windows keeps when it is written anew, and how others see that a save is running.
//!
//! The system has `ReplaceFileW` for this, but that first gives the earlier file another name and then the new one its name, so nearly every time there is no
//! file in between. So the new file gets everything of the earlier one first and is then renamed to it. That leaves the same gap, but only about once in 20,000
//! times, and no way to rename a file is known to be without it (FILECMD-038). What a power failure leaves then is finished later (FILECMD-042).

use std::{
    fs::{self, File, FileTimes},
    io::{self, Write as _},
    os::windows::fs::{FileTimesExt as _, MetadataExt as _, OpenOptionsExt as _},
    path::Path,
};

use windows_sys::Win32::{
    Foundation::{ERROR_SHARING_VIOLATION, GENERIC_READ, GENERIC_WRITE},
    Storage::FileSystem::{
        DELETE, FILE_ATTRIBUTE_COMPRESSED, FILE_ATTRIBUTE_ENCRYPTED, FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
        READ_CONTROL, WRITE_DAC,
    },
};

use crate::whole_file::access_rights::AccessRights;

/// Opens the file at `target`, which must be there, with every right that writing it anew needs. The new file gets the same access rights, so it can be put in
/// place, or deleted when something fails, exactly when this is possible.
///
/// # Errors
///
/// Returns the error of the operating system when this user does not have these rights or another program does not let the file go.
pub(crate) fn open_for_replacing(target: &Path) -> io::Result<File> {
    File::options().access_mode(GENERIC_WRITE | DELETE | READ_CONTROL).open(target)
}

/// Opens the file at `target` for reading so that nobody can open it for writing while the result lives, but everybody can read it, and another file can take
/// its place. When somebody has it open for writing already, it is opened without that.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened.
pub(crate) fn open_without_writers(target: &Path) -> io::Result<File> {
    match File::options().read(true).share_mode(FILE_SHARE_READ | FILE_SHARE_DELETE).open(target) {
        Err(error) if error.raw_os_error().map(i32::cast_unsigned) == Some(ERROR_SHARING_VIOLATION) => File::open(target),
        opened => opened,
    }
}

/// Writes `content` into the empty file at `temporary`, gives it the access rights, the attributes, the streams and the time of creation of the file at
/// `target`, which is open as `earlier`, and waits until it is on the disk.
///
/// # Errors
///
/// Returns the error of the operating system when one of these is not possible.
pub(crate) fn write_like(earlier: &File, target: &Path, temporary: &Path, content: &[u8]) -> io::Result<()> {
    // The rights come first, so that nobody can read in the new file what they cannot read in the earlier one.
    copy_access_rights(earlier, temporary)?;
    // On Windows this copies the attributes and the streams too.
    fs::copy(target, temporary)?;
    let mut file = File::options().write(true).truncate(true).open(temporary)?;
    file.write_all(content)?;
    file.set_times(FileTimes::new().set_created(earlier.metadata()?.created()?))?;
    file.sync_all()
}

/// Creates an empty file at `path`, where there is none yet. As long as the result lives, [`open_if_unused`] tells everybody that the file is in use. It is
/// only open for reading and keeps nobody from anything, so that the file can be written and renamed meanwhile, and be read under its new name.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be created.
pub(crate) fn create_held(path: &Path) -> io::Result<File> {
    File::options().write(true).create_new(true).access_mode(GENERIC_READ).open(path)
}

/// Opens the file at `path` for reading, or returns `None` when somebody else has it open. The file can be renamed and deleted while the result lives, and
/// nobody else can open it.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened for another reason.
pub(crate) fn open_if_unused(path: &Path) -> io::Result<Option<File>> {
    match File::options().read(true).share_mode(FILE_SHARE_DELETE).open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.raw_os_error().map(i32::cast_unsigned) == Some(ERROR_SHARING_VIOLATION) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Opens the file at `path`, which is created when it is missing, to lock it. Nobody can delete or rename it, or the folder that it is in, while the result
/// lives. Returns `None` when somebody has it open in a way that does not allow that, such as to delete it.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be opened for another reason.
pub(crate) fn open_lock_file(path: &Path) -> io::Result<Option<File>> {
    match File::options().read(true).write(true).create(true).truncate(false).share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE).open(path) {
        Ok(file) => Ok(Some(file)),
        Err(error) if error.raw_os_error().map(i32::cast_unsigned) == Some(ERROR_SHARING_VIOLATION) => Ok(None),
        Err(error) => Err(error),
    }
}

/// Returns whether `_file`, which [`open_lock_file`] has opened, is the one at `path`. It is as long as there is one, because nobody can delete it.
///
/// # Errors
///
/// Returns the error of the operating system when nobody can tell.
pub(crate) fn is_at(_file: &File, path: &Path) -> io::Result<bool> {
    path.try_exists()
}

/// Returns whether Windows treats files made in `folder` and in `other_folder` the same: it compresses or encrypts both or neither. Their access rights may
/// differ, because [`give_rights_of_folder`] can give them later.
pub(crate) fn makes_same_files(folder: &Path, other_folder: &Path) -> bool {
    let treatment = |path: &Path| fs::metadata(path).ok().map(|metadata| metadata.file_attributes() & (FILE_ATTRIBUTE_COMPRESSED | FILE_ATTRIBUTE_ENCRYPTED));
    treatment(folder).is_some_and(|known| treatment(other_folder) == Some(known))
}

/// Gives the new file at `temporary`, which is in another folder, the access rights that a new file in `folder` gets.
///
/// # Errors
///
/// Returns the error of the operating system when the rights cannot be read or given.
pub(crate) fn give_rights_of_folder(temporary: &Path, folder: &Path) -> io::Result<()> {
    let folder = File::options().access_mode(READ_CONTROL).custom_flags(FILE_FLAG_BACKUP_SEMANTICS).open(folder)?;
    let Some(wanted) = AccessRights::of_new_file_in(&folder)? else { return Ok(()) };
    wanted.give_to(&File::options().access_mode(WRITE_DAC).open(temporary)?)
}

/// Gives the file at `temporary` the access rights of `earlier` when it has not got the same from their folder already.
///
/// # Errors
///
/// Returns the error of the operating system when the rights cannot be read or given.
fn copy_access_rights(earlier: &File, temporary: &Path) -> io::Result<()> {
    let Some(wanted) = AccessRights::of(earlier)? else { return Ok(()) };
    let file = File::options().access_mode(READ_CONTROL | WRITE_DAC).open(temporary)?;
    if AccessRights::of(&file)?.as_ref() == Some(&wanted) {
        return Ok(());
    }
    wanted.give_to(&file)
}

#[cfg(test)]
#[path = "../../tests/unit/whole_file/windows.rs"]
mod tests;
