//! What a file on Windows keeps when it is written anew.
//!
//! The system has `ReplaceFileW` for this, but that first gives the earlier file another name and then the new one its name. In between there is no file, for
//! other programs and after a power failure. So the new file gets everything of the earlier one first and then takes its place in one step.

use std::{
    fs::{self, File, FileTimes},
    io::{self, Write as _},
    os::windows::fs::{FileTimesExt as _, OpenOptionsExt as _},
    path::Path,
};

use windows_sys::Win32::{
    Foundation::GENERIC_WRITE,
    Storage::FileSystem::{DELETE, READ_CONTROL, WRITE_DAC},
};

use crate::whole_file::access_rights::AccessRights;

/// Opens the file at `target`, which must be there, with every right that writing it anew needs. The new file gets the same access rights, so it can be put in
/// place, or deleted when something fails, exactly when this is possible.
///
/// # Errors
///
/// Returns the error of the operating system when this user does not have these rights or another program does not let the file go.
pub(super) fn open_for_replacing(target: &Path) -> io::Result<File> {
    File::options().access_mode(GENERIC_WRITE | DELETE | READ_CONTROL).open(target)
}

/// Writes `content` into the empty file at `temporary`, gives it the access rights, the attributes, the streams and the time of creation of the file at
/// `target`, which is open as `earlier`, and waits until it is on the disk.
///
/// # Errors
///
/// Returns the error of the operating system when one of these is not possible.
pub(super) fn write_like(earlier: &File, target: &Path, temporary: &Path, content: &[u8]) -> io::Result<()> {
    // The rights come first, so that nobody can read in the new file what they cannot read in the earlier one.
    copy_access_rights(earlier, temporary)?;
    // On Windows this copies the attributes and the streams too.
    fs::copy(target, temporary)?;
    let mut file = File::options().write(true).truncate(true).open(temporary)?;
    file.write_all(content)?;
    file.set_times(FileTimes::new().set_created(earlier.metadata()?.created()?))?;
    file.sync_all()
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
