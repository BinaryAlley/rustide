//! The [`RecoveryStore`] type.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};

use rustide_platform::{HeldFolder, write_whole_file};

use crate::{
    CopiedDocument, CopyId, FileFingerprint, LeftCopies, RecoveryError, RecoveryLimits,
    copy_content::bytes_of,
    left_copies::{clear_folder, copy_name, remove_if_there},
};

/// The name of the folder that holds the copies, in the one for what belongs to this computer (RECOVER-010).
const FOLDER_NAME: &str = "recovery";

/// The copies of documents with unsaved changes that this Rustide keeps while it runs, so that a crash loses little (RECOVER-010 to RECOVER-014).
///
/// They are in a folder of its own, which nobody else touches while this lives. Dropping this leaves them behind as a crash does, and the next Rustide finds
/// them ([`Self::find_left`]); at a normal end [`Self::remove_all`] comes before that. Everything but [`Self::new`] and [`Self::open_copy`] blocks, so it
/// belongs on a background thread (AGENTS.md rule 24).
#[derive(Debug)]
pub struct RecoveryStore {
    /// The folder that holds a folder for each Rustide.
    folder: PathBuf,
    /// How much is kept.
    limits: RecoveryLimits,
    /// The folder of this Rustide, from its first copy on.
    held: Option<HeldFolder>,
    /// The copies that are on the disk.
    copies: BTreeMap<CopyId, WrittenCopy>,
    /// The copies in a folder that this Rustide has lost, which others could offer. Each goes when its document is copied again, saved or closed.
    stranded: Vec<(CopyId, PathBuf)>,
    /// The number of the next copy.
    next_number: u64,
    /// Writes a file as a whole or not at all.
    write: fn(&Path, &[u8]) -> io::Result<()>,
}

impl RecoveryStore {
    /// Names the folder in `local_folder`, the one for what belongs to this computer. Neither has to exist, and nothing is created.
    pub fn new(local_folder: &Path) -> Self {
        let folder = local_folder.join(FOLDER_NAME);
        Self { folder, limits: RecoveryLimits::default(), held: None, copies: BTreeMap::new(), stranded: Vec::new(), next_number: 0, write: write_whole_file }
    }

    /// Returns the same store, which keeps as much as `limits` say.
    #[must_use]
    pub fn with_limits(self, limits: RecoveryLimits) -> Self {
        Self { limits, ..self }
    }

    /// Returns the folder that holds a folder for each Rustide.
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Returns a new id for a document. There is nothing on the disk before [`Self::write`].
    pub const fn open_copy(&mut self) -> CopyId {
        let id = CopyId::new(self.next_number);
        self.next_number = self.next_number.saturating_add(1);
        id
    }

    /// Writes the copy `id` of `document` with its unsaved `text` at the time `now`, in place of its earlier one, unless that is on the disk and the same. To
    /// be called for every document with unsaved changes whenever copies are due, also for those that have not changed, because a copy can have been deleted.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::TooLarge`], [`RecoveryError::AllTooLarge`] or [`RecoveryError::TooMany`] when a limit is reached, and
    /// [`RecoveryError::Unwritable`] when the disk refuses it. Then the earlier copy is as it was.
    pub fn write(&mut self, id: CopyId, document: &CopiedDocument, text: &str, now: SystemTime) -> Result<CopyOutcome, RecoveryError> {
        self.check_limits(id, text.len())?;
        let path = self.hold_folder().map_err(|error| unwritable(&error))?.join(copy_name(id.get()));
        let fingerprint = FileFingerprint::of(text.as_bytes());
        if self.copies.get(&id).is_some_and(|copy| copy.is_of(document, fingerprint) && copy.is_at(&path)) {
            return Ok(CopyOutcome::Unchanged);
        }
        if fs::symlink_metadata(&path).is_ok_and(|metadata| !metadata.is_file()) {
            return Err(RecoveryError::Unwritable { reason: "something else has the name of the copy".to_owned() });
        }
        let bytes = bytes_of(document, text, now);
        (self.write)(&path, &bytes).map_err(|error| unwritable(&error))?;
        self.copies.insert(id, WrittenCopy { document: document.clone(), text: fingerprint, text_bytes: text.len(), file_bytes: bytes.len() as u64 });
        if let Err(error) = self.remove_stranded(id) {
            tracing::warn!(%error, "an earlier copy of unsaved changes is still in a folder that is not held any more");
        }
        Ok(CopyOutcome::Written)
    }

    /// Removes the copy `id`, if there is one, because its document was saved or closed (RECOVER-006). The id can be used again.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unwritable`] when that is not possible. The copy is still there then, and this can be called again.
    pub fn remove(&mut self, id: CopyId) -> Result<(), RecoveryError> {
        if let Some(folder) = self.held.as_ref().filter(|_| self.copies.contains_key(&id)) {
            remove_if_there(&folder.path().join(copy_name(id.get()))).map_err(|error| unwritable(&error))?;
            self.copies.remove(&id);
        }
        self.remove_stranded(id).map_err(|error| unwritable(&error))
    }

    /// Removes all copies of this Rustide and its folder, because it ends normally or the user has switched the copies off. Those that others have left behind
    /// stay. The store can be used again.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unwritable`] with the first reason when some could not be removed. These are still there then.
    pub fn remove_all(&mut self) -> Result<(), RecoveryError> {
        let ids: BTreeSet<CopyId> = self.copies.keys().copied().chain(self.stranded.iter().map(|(id, _)| *id)).collect();
        let mut result = Ok(());
        for id in ids {
            let removed = self.remove(id);
            result = result.and(removed);
        }
        if self.copies.is_empty()
            && let Some(folder) = self.held.take()
        {
            clear_folder(folder);
        }
        result
    }

    /// Looks for the copies that Rustides have left behind which run no more, and holds them until the result is dropped.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::Unreadable`] when the folder cannot be read.
    pub fn find_left(&self) -> Result<LeftCopies, RecoveryError> {
        self.left_finder()()
    }

    /// Returns what does the same as [`Self::find_left`], for somebody who is not to keep this from writing meanwhile. This does not block.
    pub fn left_finder(&self) -> impl FnOnce() -> Result<LeftCopies, RecoveryError> + Send + use<> {
        let (folder, own) = (self.folder.clone(), self.held.as_ref().map(|held| held.path().to_path_buf()));
        move || LeftCopies::find(&folder, own.as_deref())
    }

    /// Checks that a text of `length` bytes is not too large for a copy, before it is put together.
    ///
    /// # Errors
    ///
    /// Returns [`RecoveryError::TooLarge`].
    pub const fn check_length(&self, length: usize) -> Result<(), RecoveryError> {
        if length > self.limits.document_bytes { Err(RecoveryError::TooLarge { limit: self.limits.document_bytes }) } else { Ok(()) }
    }

    /// Checks that a text of `length` bytes may be kept as the copy `id`.
    ///
    /// # Errors
    ///
    /// Returns which limit it is over.
    fn check_limits(&self, id: CopyId, length: usize) -> Result<(), RecoveryError> {
        let RecoveryLimits { total_bytes, copies, .. } = self.limits;
        self.check_length(length)?;
        if !self.copies.contains_key(&id) && self.copies.len() >= copies {
            return Err(RecoveryError::TooMany { limit: copies });
        }
        let others: usize = self.copies.iter().filter(|(other, _)| **other != id).map(|(_, copy)| copy.text_bytes).sum();
        if others.saturating_add(length) > total_bytes {
            return Err(RecoveryError::AllTooLarge { limit: total_bytes });
        }
        Ok(())
    }

    /// Returns the folder of this Rustide, which is made when there is none or it is gone. In the latter case all copies are gone too.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when it cannot be made.
    fn hold_folder(&mut self) -> io::Result<PathBuf> {
        if let Some(folder) = self.held.take_if(|folder| !folder.is_in_place()) {
            // When only the locked file was deleted, the copies are still there.
            match HeldFolder::take(folder.path()) {
                Ok(Some(held)) => self.held = Some(held),
                Ok(None) => self.lose_folder(folder.path()),
                Err(error) => {
                    tracing::warn!(%error, "the folder with the copies of unsaved changes is lost, so there will be a new one");
                    self.lose_folder(folder.path());
                }
            }
        }
        if let Some(folder) = &self.held {
            return Ok(folder.path().to_path_buf());
        }
        self.copies.clear();
        let folder = self.held.insert(HeldFolder::create_in(&self.folder)?);
        Ok(folder.path().to_path_buf())
    }

    /// Takes in that others can take the folder at `path` with the copies of this Rustide, which are written anew in another one.
    fn lose_folder(&mut self, path: &Path) {
        self.stranded.extend(self.copies.keys().map(|id| (*id, path.join(copy_name(id.get())))));
    }

    /// Removes the earlier files of the copy `id` from folders that were lost.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when one cannot be removed. It is still known then.
    fn remove_stranded(&mut self, id: CopyId) -> io::Result<()> {
        let mut result = Ok(());
        self.stranded.retain(|(stranded, file)| {
            let removed = if *stranded == id { remove_if_there(file) } else { return true };
            let is_left = removed.is_err();
            if is_left {
                result = removed;
            }
            is_left
        });
        result
    }
}

/// What [`RecoveryStore::write`] had to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CopyOutcome {
    /// The copy was written.
    Written,
    /// The copy held all of it already (RECOVER-003).
    Unchanged,
}

/// What is known of a copy that is on the disk.
#[derive(Debug, Clone)]
struct WrittenCopy {
    /// The document.
    document: CopiedDocument,
    /// What is kept of the text to compare it.
    text: FileFingerprint,
    /// The length of the text in bytes.
    text_bytes: usize,
    /// The length of the file in bytes.
    file_bytes: u64,
}

impl WrittenCopy {
    /// Returns whether it holds `document` with the text that `text` was made of.
    fn is_of(&self, document: &CopiedDocument, text: FileFingerprint) -> bool {
        self.text == text && self.document == *document
    }

    /// Returns whether a file of its length is at `path`.
    fn is_at(&self, path: &Path) -> bool {
        fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_file() && metadata.len() == self.file_bytes)
    }
}

/// Returns the error for a copy that could not be written or removed because of `error`.
fn unwritable(error: &io::Error) -> RecoveryError {
    RecoveryError::Unwritable { reason: error.to_string() }
}

#[cfg(test)]
#[path = "../tests/unit/recovery_store.rs"]
mod tests;
