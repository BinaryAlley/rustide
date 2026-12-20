//! The [`TemporaryFile`] type.

use std::{
    ffi::OsStr,
    fs::{self, DirBuilder, File},
    hash::{BuildHasher as _, RandomState},
    io::{self, BufRead as _, BufReader},
    path::{Path, PathBuf},
};

use crate::{
    save_note::{NotedName, SaveNote, is_temporary_name, kept_name, written_place},
    whole_file::system::create_held,
};

/// The name of the folder for a temporary file whose name cannot have its note, until its text was checked.
pub(crate) const PROGRESS_FOLDER: &str = "progress";

/// The name of the folder into which such a file goes once its text was checked. It stands for the mark in the name.
pub(crate) const COMPLETE_FOLDER: &str = "complete";

/// How many names are tried. Two names are as good as never the same, so more than a few tries mean that something else is wrong.
const MOST_TRIES: usize = 8;

/// The longest name that the usual file systems take: in UTF-16 units on Windows and in bytes elsewhere.
const LONGEST_NAME: usize = 255;

/// How much of a file is read at once to compare it.
const READ_SIZE: usize = 1 << 16;

/// A file that holds the new content of another one on the same disk until it takes its place. When it never does, dropping this deletes it.
///
/// Its name says which file it is for, what that held before and what it is to hold ([`SaveNote`]), so that a save that was cut off can be finished
/// ([`UnfinishedSave`](crate::UnfinishedSave)). As long as this lives, everybody can see that the save is running.
#[derive(Debug)]
#[must_use]
pub(crate) struct TemporaryFile {
    /// Where the file is.
    path: PathBuf,
    /// What its name, or that of the folder around it, says.
    note: SaveNote,
    /// Where the file that is saved is, as the name or the path below the folder says it.
    place: PathBuf,
    /// The file, held open to show that the save is running. It is `None` once this has nothing to do with the file any more.
    held: Option<File>,
}

impl TemporaryFile {
    /// Creates an empty file in the folder of `target`, under a name that nothing there has. It says that the file `target`, which holds `old` or is a new one,
    /// is to get the text `new`.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when no file can be created there.
    pub(crate) fn create_beside(target: &Path, old: Option<&[u8]>, new: &[u8]) -> io::Result<Self> {
        let name = target.file_name().ok_or(io::ErrorKind::InvalidFilename)?;
        Self::create_in(target.parent().unwrap_or_else(|| Path::new("")), Path::new(name), old, new)
    }

    /// Creates an empty file in `folder`, as [`Self::create_beside`] does, which says that the file at `place` is to get the text `new`. Whoever finds it has
    /// to know from which folder on `place` counts.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when no file can be created there.
    pub(crate) fn create_in(folder: &Path, place: &Path, old: Option<&[u8]>, new: &[u8]) -> io::Result<Self> {
        let random = RandomState::new();
        let note = SaveNote::new(old, new, 0);
        let mut tries = (0..MOST_TRIES).map(|attempt| {
            let [first, second, third, fourth, ..] = random.hash_one(attempt).to_be_bytes();
            Self::create(folder, place, note.with_number(u32::from_be_bytes([first, second, third, fourth])))
        });
        tries.find(|created| !is_name_taken(created)).unwrap_or_else(|| Err(io::ErrorKind::AlreadyExists.into()))
    }

    /// Returns where the file is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Reads the file again and returns whether it holds `text` and nothing else.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when the file cannot be read.
    pub(crate) fn holds(&self, text: &[u8]) -> io::Result<bool> {
        let mut rest = text;
        let mut reader = BufReader::with_capacity(READ_SIZE, File::open(&self.path)?);
        loop {
            let read = reader.fill_buf()?;
            let count = read.len();
            if count == 0 {
                return Ok(rest.is_empty());
            }
            match rest.strip_prefix(read) {
                Some(after) => rest = after,
                None => return Ok(false),
            }
            reader.consume(count);
        }
    }

    /// Makes the name of the file say that its text was checked.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    pub(crate) fn mark_complete(&mut self) -> io::Result<()> {
        let marked = if let Some(folder) = folder_of(&self.path) {
            // Windows does not rename a folder while a file in it is open, so the file moves instead.
            let marked = folder.join(COMPLETE_FOLDER).join(&self.place);
            create_parent(&marked)?;
            marked
        } else {
            let place = written_place(&self.place).ok_or(io::ErrorKind::InvalidFilename)?;
            self.path.with_file_name(self.note.file_name(&place, true))
        };
        fs::rename(&self.path, &marked)?;
        self.path = marked;
        Ok(())
    }

    /// Gives the file the name `target`, whether there is a file with that name or not. Nobody ever sees a part of either. On Windows the name can be missing
    /// for a moment before this returns, because the system's own renaming has such a gap now and then (FILECMD-038).
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible. Then `target` is as it was, and the temporary file is gone.
    pub(crate) fn put_in_place(self, target: &Path) -> io::Result<()> {
        fs::rename(&self.path, target)?;
        self.leave_folder();
        Ok(())
    }

    /// Lets the file go, which has another name now, and deletes the folder that was made for it.
    fn leave_folder(self) {
        let path = self.path.clone();
        drop(self.release());
        remove_folder_of(&path);
    }

    /// Does what [`Self::put_in_place`] does, where `target` is open as `replaced`, which keeps others from writing it until it is gone.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::put_in_place`] returns.
    pub(crate) fn put_in_place_of(self, replaced: File, target: &Path) -> io::Result<()> {
        if let Err(error) = fs::rename(&self.path, target) {
            // Some disks do not replace a file that is open.
            tracing::debug!(%error, path = %target.display(), "a file is let go before another one takes its place");
            drop(replaced);
            return self.put_in_place(target);
        }
        drop(replaced);
        self.leave_folder();
        Ok(())
    }

    /// Returns the file itself, which is not deleted any more. The save counts as running until it is dropped.
    pub(crate) fn release(mut self) -> Option<File> {
        self.held.take()
    }

    /// Creates the file in `folder` for the one at `place`. The error is of the kind [`io::ErrorKind::AlreadyExists`] when the name is taken.
    fn create(folder: &Path, place: &Path, note: SaveNote) -> io::Result<Self> {
        let with = |path: PathBuf, file: File| Self { path, note, place: place.to_path_buf(), held: Some(file) };
        if let Some(name) = written_place(place).map(|written| note.file_name(&written, false)).filter(|name| is_short_enough(name)) {
            let path = folder.join(name);
            match create_held(&path) {
                Ok(file) => return Ok(with(path, file)),
                // Some disks take only shorter names.
                Err(error) if error.kind() == io::ErrorKind::InvalidFilename => {}
                Err(error) => return Err(error),
            }
        }
        let own_folder = folder.join(note.folder_name());
        DirBuilder::new().create(&own_folder)?;
        let path = own_folder.join(PROGRESS_FOLDER).join(place);
        match create_parent(&path).and_then(|()| create_held(&path)) {
            Ok(file) => Ok(with(path, file)),
            Err(error) => {
                remove_folder_of(&path);
                Err(error)
            }
        }
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        let Some(file) = self.held.take() else { return };
        let removed = fs::remove_file(&self.path);
        drop(file);
        match removed {
            Ok(()) => remove_folder_of(&self.path),
            Err(error) => tracing::warn!(%error, path = %self.path.display(), "a temporary file could not be deleted"),
        }
    }
}

/// Deletes the temporary file at `path`, whose save is done and which is open as `held`, and the folder that was made for it.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be deleted.
pub(crate) fn remove_temporary_file(path: &Path, held: File) -> io::Result<()> {
    fs::remove_file(path)?;
    // On Windows the folder can still hold the file until nobody has it open.
    drop(held);
    remove_folder_of(path);
    Ok(())
}

/// Returns a path for a file that is kept although no save needs it any more: in the folder of the file at `path`, or around the folder that was made for that
/// temporary file alone. It is a temporary file for everybody, but no search for saves finds it.
pub(crate) fn kept_temporary_path(path: &Path) -> PathBuf {
    folder_of(path).unwrap_or(path).with_file_name(kept_name(RandomState::new().hash_one(0)))
}

/// Returns whether `path` is what a save keeps its new text in, which no list of files shows: a temporary file, or the folder around one whose own name could
/// not say enough. This goes by the path alone and does not look at the disk.
pub fn is_temporary_file(path: &Path) -> bool {
    name_in(path).is_some_and(is_temporary_name) || folder_of(path).is_some()
}

/// Returns the folder that was made for the temporary file at `path` alone, if there is one.
fn folder_of(path: &Path) -> Option<&Path> {
    let is_noted = |folder: &Path| matches!(name_in(folder).and_then(SaveNote::read), Some(NotedName::Folder(_)));
    path.ancestors().skip(1).find(|folder| is_noted(folder))
}

/// Deletes the folder that was made for the temporary file at `path`, which is gone. It does no harm when it stays, so a failure is only logged.
fn remove_folder_of(path: &Path) {
    if let Some(folder) = folder_of(path)
        && let Err(error) = remove_empty_folders(folder)
    {
        tracing::warn!(%error, folder = %folder.display(), "the folder of a temporary file could not be deleted");
    }
}

/// Deletes `folder` and the folders in it, as far as there is nothing else in them.
///
/// # Errors
///
/// Returns the error of the operating system when a folder cannot be deleted, such as because it is not empty.
fn remove_empty_folders(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let inner = entry?;
        if inner.file_type()?.is_dir() {
            remove_empty_folders(&inner.path())?;
        }
    }
    fs::remove_dir(folder)
}

/// Creates the folders above `path` that are missing.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
fn create_parent(path: &Path) -> io::Result<()> {
    path.parent().map_or(Ok(()), fs::create_dir_all)
}

/// Returns the name that `path` ends with, when it is text.
fn name_in(path: &Path) -> Option<&str> {
    path.file_name().and_then(OsStr::to_str)
}

/// Returns whether the usual file systems take `name`.
pub(crate) fn is_short_enough(name: &str) -> bool {
    let length = if cfg!(windows) { name.encode_utf16().count() } else { name.len() };
    length <= LONGEST_NAME
}

/// Returns whether the file was not created because its name is taken.
fn is_name_taken(created: &io::Result<TemporaryFile>) -> bool {
    created.as_ref().is_err_and(|error| error.kind() == io::ErrorKind::AlreadyExists)
}

#[cfg(test)]
#[path = "../tests/unit/temporary_file.rs"]
mod tests;
