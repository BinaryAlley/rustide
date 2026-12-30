//! The [`FileTransfer`] type.

use std::{
    ffi::OsString,
    fs::{self, File, OpenOptions},
    io::{self, ErrorKind, Read},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
};

use rustide_platform::{RecycleBin, rename_without_replacing};
use rustide_workspace::FailureReason;

use crate::{FoundEntry, FoundItem, TransferError, TransferKind, items_deletion::delete_on_disk};

/// How many bytes of a copy are compared with the original at a time.
const COMPARED_LENGTH: usize = 64 * 1024;

/// What follows the name of a file that waits beside the one that it replaces.
const WAITING_SUFFIX: &str = ".rustide-new";

/// How many names are tried for such a file.
const MOST_WAITING_NAMES: usize = 100;

/// A file that is copied or moved to another path (FILEOP-122, FILEOP-125).
///
/// No step of it can lose a text. A file that is replaced goes only when the new one lies beside it complete, and goes to the recycle bin when there is one. An
/// original on another drive goes only when the copy was read again and is the same. When a step fails, the ones before it are taken back.
#[derive(Debug, Clone)]
pub(crate) struct FileTransfer {
    /// The file as it was looked at.
    pub(crate) from: FoundEntry,
    /// The path that it gets.
    pub(crate) to: PathBuf,
    /// What is there now and goes.
    pub(crate) replaced: Option<FoundItem>,
    /// Whether the original stays.
    pub(crate) kind: TransferKind,
}

/// How a file came to the place where it was put first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Arrival {
    /// It is the original itself.
    Renamed,
    /// It is a copy, and the original is still there.
    Copied,
}

impl FileTransfer {
    /// Copies or moves the file. What it replaces goes into `bin`, or for good when that does not take it and `is_for_good` says that this was agreed to. This
    /// belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns why everything is as it was, unless [`TransferError::has_arrived`] says otherwise.
    pub(crate) fn make(&self, bin: &RecycleBin, is_for_good: bool) -> Result<(), TransferError> {
        self.make_by(rename_without_replacing, bin, is_for_good)
    }

    /// Does what [`Self::make`] says, with `rename` to give files other names, which fails with [`ErrorKind::CrossesDevices`] when they are on different
    /// drives.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::make`] does.
    pub(crate) fn make_by(&self, rename: impl Fn(&Path, &Path) -> io::Result<()>, bin: &RecycleBin, is_for_good: bool) -> Result<(), TransferError> {
        self.make_with(rename, |from, to| fs::copy(from, to), bin, is_for_good)
    }

    /// Does what [`Self::make_by`] says, with `copy` to copy a file over an empty one, which returns how many bytes it has copied.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::make`] does.
    pub(crate) fn make_with(
        &self,
        rename: impl Fn(&Path, &Path) -> io::Result<()>,
        copy: impl Fn(&Path, &Path) -> io::Result<u64>,
        bin: &RecycleBin,
        is_for_good: bool,
    ) -> Result<(), TransferError> {
        self.check_original()?;
        let place = if self.replaced.is_some() { waiting_place(&self.to)? } else { self.to.clone() };
        let arrival = match self.kind {
            TransferKind::Copy => self.copy_to(&place, copy)?,
            TransferKind::Move => match rename(self.from.path(), &place) {
                Ok(()) => Arrival::Renamed,
                Err(error) if error.kind() == ErrorKind::CrossesDevices => self.copy_to(&place, copy)?,
                Err(error) => return Err(failed(self.from.path(), &error)),
            },
        };
        if let Some(replaced) = &self.replaced {
            let is_free = delete_on_disk(replaced, bin, is_for_good).map_err(TransferError::NotReplaced);
            let settled = is_free.and_then(|()| rename_without_replacing(&place, &self.to).map_err(|error| failed(&self.to, &error)));
            if let Err(error) = settled {
                return Err(self.taken_back(&place, arrival).err().unwrap_or(error));
            }
        }
        if self.kind == TransferKind::Copy || arrival == Arrival::Renamed {
            return Ok(());
        }
        // It could have been written while it was copied.
        let is_unchanged = self.check_original().is_ok() && is_same_content(self.from.path(), &self.to).unwrap_or(false);
        if !is_unchanged {
            return Err(TransferError::OriginalLeft { reason: TransferError::Changed.to_string() });
        }
        bin.delete_for_good(self.from.path()).map_err(|error| TransferError::OriginalLeft { reason: failed(self.from.path(), &error).to_string() })
    }

    /// Checks that the original is the file that was looked at.
    ///
    /// # Errors
    ///
    /// Returns that it is not, or why nobody can tell.
    fn check_original(&self) -> Result<(), TransferError> {
        let now = FoundEntry::all_at(self.from.path(), &AtomicBool::new(false)).map_err(|(path, error)| failed(&path, &error))?;
        if now.as_slice() == [self.from.clone()] { Ok(()) } else { Err(TransferError::Changed) }
    }

    /// Copies the original with `copy` to `place`, where nothing is, and reads the copy again.
    ///
    /// # Errors
    ///
    /// Returns why there is no copy.
    fn copy_to(&self, place: &Path, copy: impl Fn(&Path, &Path) -> io::Result<u64>) -> Result<Arrival, TransferError> {
        let from = self.from.path();
        // Nothing that has appeared there since is overwritten.
        OpenOptions::new().write(true).create_new(true).open(place).map_err(|error| failed(place, &error))?;
        let copying = || {
            copy(from, place)?;
            if self.kind == TransferKind::Move && !self.from.is_write_protected() {
                OpenOptions::new().write(true).open(place)?.sync_all()?;
            }
            is_same_content(from, place)
        };
        let error = match copying() {
            Ok(true) => return Ok(Arrival::Copied),
            Ok(false) => TransferError::Different,
            Err(error) => failed(from, &error),
        };
        remove_own(place);
        Err(error)
    }

    /// Takes back that the file came to `place` as `arrival` says.
    ///
    /// # Errors
    ///
    /// Returns where the file is now, when it cannot go back.
    fn taken_back(&self, place: &Path, arrival: Arrival) -> Result<(), TransferError> {
        match arrival {
            Arrival::Copied => remove_own(place),
            Arrival::Renamed => {
                if let Err(error) = rename_without_replacing(place, self.from.path()) {
                    tracing::warn!(path = %place.display(), %error, "a file could not go back to where it was");
                    return Err(TransferError::Beside { name: place.file_name().unwrap_or_default().to_string_lossy().into_owned() });
                }
            }
        }
        Ok(())
    }
}

/// Returns a path beside `path` where nothing is.
///
/// # Errors
///
/// Returns that there is none.
fn waiting_place(path: &Path) -> Result<PathBuf, TransferError> {
    let place = |number: usize| {
        let mut name = OsString::from(path.file_name().unwrap_or_default());
        name.push(format!("{WAITING_SUFFIX}{number}"));
        path.with_file_name(name)
    };
    (1..=MOST_WAITING_NAMES).map(place).find(|candidate| fs::symlink_metadata(candidate).is_err()).ok_or(TransferError::AlreadyExists)
}

/// Removes the copy at `place`, which this transfer has made.
fn remove_own(place: &Path) {
    if let Err(error) = fs::remove_file(place) {
        tracing::warn!(path = %place.display(), %error, "a copy that nobody needs could not be removed");
    }
}

/// Returns whether the files at `one` and `other` have the same bytes.
///
/// # Errors
///
/// Returns why one of them cannot be read.
fn is_same_content(one: &Path, other: &Path) -> io::Result<bool> {
    let (mut first, mut second) = (File::open(one)?, File::open(other)?);
    if first.metadata()?.len() != second.metadata()?.len() {
        return Ok(false);
    }
    let (mut first_bytes, mut second_bytes) = (Vec::with_capacity(COMPARED_LENGTH), Vec::with_capacity(COMPARED_LENGTH));
    let limit = u64::try_from(COMPARED_LENGTH).unwrap_or(u64::MAX);
    loop {
        first_bytes.clear();
        second_bytes.clear();
        first.by_ref().take(limit).read_to_end(&mut first_bytes)?;
        second.by_ref().take(limit).read_to_end(&mut second_bytes)?;
        if first_bytes != second_bytes {
            return Ok(false);
        }
        if first_bytes.is_empty() {
            return Ok(true);
        }
    }
}

/// Returns the error that says that something could not be done with the file at `path` because of `error`, which goes to the log.
pub(crate) fn failed(path: &Path, error: &io::Error) -> TransferError {
    tracing::warn!(path = %path.display(), %error, "a file or folder could not be copied or moved");
    if error.kind() == ErrorKind::AlreadyExists { TransferError::AlreadyExists } else { TransferError::Failed { reason: FailureReason::of(error) } }
}

#[cfg(test)]
#[path = "../tests/unit/file_transfer.rs"]
mod tests;
