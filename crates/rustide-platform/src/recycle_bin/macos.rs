//! The Trash of macOS, which Foundation knows for each volume.

use std::{
    io,
    path::{Path, PathBuf},
};

use objc2_foundation::{NSError, NSFeatureUnsupportedError, NSFileManager, NSSearchPathDirectory, NSSearchPathDomainMask, NSURL};

use crate::RecycleBinError;

/// Returns whether the volume of `item` has a Trash.
///
/// # Errors
///
/// Returns an error when `item` is no path that macOS takes.
pub(super) fn serves(item: &Path) -> io::Result<bool> {
    let address = address_of(item)?;
    let (trash, of_the_user) = (NSSearchPathDirectory::TrashDirectory, NSSearchPathDomainMask::UserDomainMask);
    let found = NSFileManager::defaultManager().URLForDirectory_inDomain_appropriateForURL_create_error(trash, of_the_user, Some(&address), false);
    Ok(found.is_ok())
}

/// Puts `item` into the Trash and returns where it lies there.
///
/// # Errors
///
/// Returns why that was not possible. Then the item is where it was.
pub(super) fn take(item: &Path) -> Result<PathBuf, RecycleBinError> {
    let address = address_of(item)?;
    let mut place = None;
    NSFileManager::defaultManager().trashItemAtURL_resultingItemURL_error(&address, Some(&mut place)).map_err(|error| to_bin_error(&error))?;
    Ok(place.and_then(|found| found.to_file_path()).unwrap_or_default())
}

/// Returns the address of the file or folder at `item`.
///
/// # Errors
///
/// Returns an error when `item` is no path that macOS takes.
fn address_of(item: &Path) -> io::Result<objc2::rc::Retained<NSURL>> {
    NSURL::from_file_path(item).ok_or_else(|| io::ErrorKind::InvalidFilename.into())
}

/// Returns what `error` of Foundation means. A volume without a Trash does not support this.
fn to_bin_error(error: &NSError) -> RecycleBinError {
    if error.code() == NSFeatureUnsupportedError {
        RecycleBinError::Missing
    } else {
        RecycleBinError::Failed(io::Error::other(error.localizedDescription().to_string()))
    }
}
