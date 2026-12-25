//! The [`LeftCopies`] type.

use std::{
    cmp::Reverse,
    fs, io,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustide_platform::{HeldFolder, SaveRecovery, UnfinishedSave};

use crate::{CopyDiskState, FileFingerprint, LeftCopy, LeftCopyId, RecoveryError};

/// What the name of a copy ends with that the user has not decided about.
const COPY_END: &str = ".copy";

/// What stands before the time in the name of a copy that the user decided against.
const DECLINED_MARK: &str = ".declined-";

/// How many digits the number at the beginning of a copy's name has.
const NUMBER_DIGITS: usize = 16;

/// The copies of unsaved changes that Rustides have left behind which run no more, the newest first (RECOVER-041).
///
/// As long as this lives, no other Rustide offers or touches them (RECOVER-021); dropping it decides nothing. Everything here blocks, so it belongs on a
/// background thread (AGENTS.md rule 24).
#[derive(Debug, Default)]
pub struct LeftCopies {
    /// The folders that they are in.
    folders: Vec<HeldFolder>,
    /// The copies.
    copies: Vec<LeftCopy>,
    /// Whether a folder was left out because another Rustide runs, as far as anybody can tell.
    is_another_running: bool,
}

impl LeftCopies {
    /// Looks for the copies in the folders in `folder`, except in `own`, which is that of this Rustide. Folders in which nothing is left are removed.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unreadable`] when `folder` cannot be read. A missing one holds none, and neither does a link (RECOVER-013).
    pub(crate) fn find(folder: &Path, own: Option<&Path>) -> Result<Self, RecoveryError> {
        let mut left = Self::default();
        if !fs::symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir()) {
            return Ok(left);
        }
        let mut found = Vec::new();
        for entry in fs::read_dir(folder).map_err(|error| unreadable(&error))? {
            let path = entry.map_err(|error| unreadable(&error))?.path();
            let is_of_rustide = path.file_name().and_then(|name| name.to_str()).is_some_and(is_number);
            if is_of_rustide && own != Some(path.as_path()) && fs::symlink_metadata(&path).is_ok_and(|metadata| metadata.is_dir()) {
                left.take_folder(&path, &mut found);
            }
        }
        left.copies = found.into_iter().zip(0..).map(|((file, declined_at), number)| LeftCopy::read(LeftCopyId::new(number), file, declined_at)).collect();
        left.copies.sort_by_key(|copy| Reverse(copy.written_at()));
        Ok(left)
    }

    /// Returns the copies, the newest first, and those last that do not say their time any more. All of each was read and checked.
    pub fn copies(&self) -> &[LeftCopy] {
        &self.copies
    }

    /// Returns whether another Rustide seemed to run whose copies are not among these. One that has crashed can take a while to be gone, so it is worth looking
    /// again later (RECOVER-022).
    pub const fn is_another_running(&self) -> bool {
        self.is_another_running
    }

    /// Returns the text of the copy `id`, which is read and checked again.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Damaged`] when it is not as it was found, [`RecoveryError::Newer`] when a newer Rustide wrote it,
    /// [`RecoveryError::Unreadable`] when it cannot be read, and [`RecoveryError::Gone`] when it was removed.
    pub fn text(&self, id: LeftCopyId) -> Result<String, RecoveryError> {
        self.copy(id)?.text()
    }

    /// Compares the copy `id` with the file on the disk, and returns `None` for a document that has no file (RECOVER-033).
    ///
    /// # Errors
    ///
    /// Returns what [`Self::text`] returns.
    pub fn disk_state(&self, id: LeftCopyId) -> Result<Option<CopyDiskState>, RecoveryError> {
        let copy = self.copy(id)?;
        let text = copy.text()?;
        let Some((document, path)) = copy.document().and_then(|document| document.path.as_deref().map(|path| (document, path))) else {
            return Ok(None);
        };
        let saved = document.encoding.try_encode(&text).ok().map(|bytes| FileFingerprint::of(&bytes));
        Ok(Some(match fingerprint_if_as_long(path, [saved, document.base]) {
            Ok(None) => CopyDiskState::Changed,
            Ok(current) if current == saved => CopyDiskState::SameAsCopy,
            Ok(current) if current == document.base => CopyDiskState::Unchanged,
            Ok(Some(_)) => CopyDiskState::Changed,
            Err(error) if error.kind() == io::ErrorKind::NotFound => CopyDiskState::Missing,
            Err(error) => CopyDiskState::Unreadable { reason: error.to_string() },
        }))
    }

    /// Keeps the copy `id`, against which the user decided at `now`. It is still found, and says so ([`LeftCopy::declined_at`]), until its days are over.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unwritable`] when that cannot be kept, and [`RecoveryError::Gone`] when the copy was removed.
    pub fn decline(&mut self, id: LeftCopyId, now: SystemTime) -> Result<(), RecoveryError> {
        let copy = self.copies.iter_mut().find(|copy| copy.id() == id).ok_or(RecoveryError::Gone)?;
        let number: String = copy.file().file_name().and_then(|name| name.to_str()).ok_or(RecoveryError::Gone)?.chars().take(NUMBER_DIGITS).collect();
        let mut seconds = now.duration_since(SystemTime::UNIX_EPOCH).unwrap_or_default().as_secs();
        let mut file = copy.file().with_file_name(declined_name(&number, seconds));
        // Another copy must not be replaced, whatever has given it that name.
        while file != *copy.file() && fs::symlink_metadata(&file).is_ok() {
            seconds = seconds.saturating_add(1);
            file = copy.file().with_file_name(declined_name(&number, seconds));
        }
        fs::rename(copy.file(), &file).map_err(|error| unwritable(&error))?;
        copy.set_declined(SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)).unwrap_or(now), file);
        Ok(())
    }

    /// Removes the copy `id`, such as after its document was opened with its text and has a copy of its own again (RECOVER-042).
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unwritable`] when that is not possible, and [`RecoveryError::Gone`] when it was removed before.
    pub fn remove(&mut self, id: LeftCopyId) -> Result<(), RecoveryError> {
        let index = self.copies.iter().position(|copy| copy.id() == id).ok_or(RecoveryError::Gone)?;
        let file = self.copy(id)?.file().clone();
        remove_if_there(&file).map_err(|error| unwritable(&error))?;
        self.copies.remove(index);
        let is_last = !self.copies.iter().any(|copy| copy.file().parent() == file.parent());
        if is_last && let Some(place) = self.folders.iter().position(|folder| Some(folder.path()) == file.parent()) {
            clear_folder(self.folders.swap_remove(place));
        }
        Ok(())
    }

    /// Removes the copies against which the user decided `days` days before `now` or earlier, and returns how many. Those that the user has not decided about
    /// stay, however old they are (RECOVER-050).
    pub fn remove_expired(&mut self, now: SystemTime, days: u32) -> usize {
        let expired: Vec<LeftCopyId> = self.copies.iter().filter(|copy| copy.is_expired(now, days)).map(LeftCopy::id).collect();
        let removed = expired.into_iter().filter(|id| {
            let result = self.remove(*id);
            if let Err(error) = &result {
                tracing::warn!(%error, "a copy of unsaved changes whose days are over could not be removed");
            }
            result.is_ok()
        });
        removed.count()
    }

    /// Holds the folder at `path` when its Rustide runs no more, finishes what that was writing, and adds the copies in it to `found`.
    fn take_folder(&mut self, path: &Path, found: &mut Vec<(PathBuf, Option<SystemTime>)>) {
        let held = match HeldFolder::take(path) {
            Ok(Some(folder)) => folder,
            Ok(None) => {
                // It can also have gone since the list was read.
                self.is_another_running |= path.exists();
                return;
            }
            Err(error) => {
                tracing::warn!(%error, "nobody can tell whether a folder with copies of unsaved changes is in use");
                self.is_another_running = true;
                return;
            }
        };
        let copies = finish_copies(path).and_then(|()| copies_in(path));
        match copies {
            Ok(copies) if copies.is_empty() => clear_folder(held),
            Ok(copies) => {
                found.extend(copies);
                self.folders.push(held);
            }
            Err(error) => tracing::warn!(%error, "a folder with copies of unsaved changes cannot be read"),
        }
    }

    /// Returns the copy `id`.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Gone`] when it was removed.
    fn copy(&self, id: LeftCopyId) -> Result<&LeftCopy, RecoveryError> {
        self.copies.iter().find(|copy| copy.id() == id).ok_or(RecoveryError::Gone)
    }
}

/// Returns the name of the copy with the number `number` that the user has not decided about.
pub(crate) fn copy_name(number: u64) -> String {
    format!("{number:0NUMBER_DIGITS$x}{COPY_END}")
}

/// Removes `folder` with what copies that were begun and never finished have left in it. When something else is in it, that stays, and so does the folder.
pub(crate) fn clear_folder(folder: HeldFolder) {
    if let Err(error) = remove_unfinished(folder.path()).and_then(|()| folder.remove()) {
        tracing::debug!(%error, "a folder for copies of unsaved changes stays");
    }
}

/// Deletes the file at `path`, if there is one.
///
/// # Errors
///
/// Returns the error of the operating system when it cannot be deleted.
pub(crate) fn remove_if_there(path: &Path) -> io::Result<()> {
    fs::remove_file(path).or_else(|error| if error.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(error) })
}

/// Finishes the copies in `folder` that were being written when their Rustide ended, as far as their text is complete (RECOVER-012).
///
/// # Errors
///
/// Returns the error of the operating system when the folder cannot be read.
fn finish_copies(folder: &Path) -> io::Result<()> {
    for save in UnfinishedSave::in_folder(folder)? {
        if let SaveRecovery::Failed { reason } = save.recover() {
            tracing::warn!(reason, "a copy of unsaved changes that was being written could not be finished");
        }
    }
    Ok(())
}

/// Deletes the texts in `folder`, which holds no copy any more, that were never complete.
///
/// # Errors
///
/// Returns the error of the operating system when the folder cannot be read or a file in it cannot be deleted.
fn remove_unfinished(folder: &Path) -> io::Result<()> {
    for save in UnfinishedSave::in_folder(folder)? {
        if save.recover() == SaveRecovery::Incomplete {
            fs::remove_file(save.temporary_path())?;
        }
    }
    Ok(())
}

/// Returns the files of the copies in `folder`, in the order of their names, each with the time at which the user decided against it. Links are none.
///
/// # Errors
///
/// Returns the error of the operating system when the folder cannot be read.
fn copies_in(folder: &Path) -> io::Result<Vec<(PathBuf, Option<SystemTime>)>> {
    let mut copies = Vec::new();
    for entry in fs::read_dir(folder)? {
        let file = entry?;
        if file.file_type()?.is_file()
            && let Some(declined_at) = file.file_name().to_str().and_then(read_name)
        {
            copies.push((file.path(), declined_at));
        }
    }
    copies.sort();
    Ok(copies)
}

/// Returns the name of the copy with the number `number` against which the user decided `seconds` seconds after 1970 began.
fn declined_name(number: &str, seconds: u64) -> String {
    format!("{number}{DECLINED_MARK}{seconds}")
}

/// Returns when the user decided against the copy with the name `name`, or `None` in it when the user has not, or `None` when this is not the name of a copy.
#[expect(clippy::option_option, reason = "a file that is no copy and a copy that nobody has decided about are different things here")]
fn read_name(name: &str) -> Option<Option<SystemTime>> {
    let (_, end) = name.split_at_checked(NUMBER_DIGITS).filter(|(number, _)| is_number(number))?;
    if end == COPY_END {
        return Some(None);
    }
    let seconds = end.strip_prefix(DECLINED_MARK)?.parse().ok()?;
    // A time that no clock reaches is not believed, so the user is asked again.
    Some(SystemTime::UNIX_EPOCH.checked_add(Duration::from_secs(seconds)))
}

/// Returns whether `name` is a number as Rustide writes it for its folders and copies.
fn is_number(name: &str) -> bool {
    name.len() == NUMBER_DIGITS && name.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

/// Returns the fingerprint of the file at `path`, or `None` when it is not as long as one of `expected`, because it need not be read then.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be read.
fn fingerprint_if_as_long(path: &Path, expected: [Option<FileFingerprint>; 2]) -> io::Result<Option<FileFingerprint>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "this is not a file"));
    }
    if !expected.into_iter().flatten().any(|fingerprint| fingerprint.length() == metadata.len()) {
        return Ok(None);
    }
    Ok(Some(FileFingerprint::of(&fs::read(path)?)))
}

/// Returns the error for copies that could not be read because of `error`.
fn unreadable(error: &io::Error) -> RecoveryError {
    RecoveryError::Unreadable { reason: error.to_string() }
}

/// Returns the error for a copy that could not be changed because of `error`.
fn unwritable(error: &io::Error) -> RecoveryError {
    RecoveryError::Unwritable { reason: error.to_string() }
}
