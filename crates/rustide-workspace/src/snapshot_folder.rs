//! The [`SnapshotFolder`] type and the function [`delete_leftovers`].

use std::{
    fs::{self, File, OpenOptions, TryLockError},
    io,
    path::{Path, PathBuf},
    process,
};

use rustide_platform::create_new_private_folder;

/// How the name of every such folder begins. The numbers of the process and of the folder follow.
const NAME_START: &str = "rustide-heap-snapshot-";
/// The file that is locked as long as the folder is in use. The operating system ends the lock with the process, however that ends.
const LOCK_FILE_NAME: &str = "in-use.lock";
/// The file with what the runtime tells.
const HEAP_FILE_NAME: &str = "told.heap";
/// How many names are tried. Others are taken only by what a crash has left or somebody has put there.
const ATTEMPT_COUNT: u32 = 1_000;

/// A new folder that only the user can look into, for the file with what a runtime tells of its heap (MEMPROF-100). It is deleted when this is dropped. All of
/// this waits for the drive, so it is not for the UI thread.
#[derive(Debug)]
pub(crate) struct SnapshotFolder {
    /// Where it is.
    path: PathBuf,
    /// The open and locked file that shows to other Rustides that the folder is in use. It is `None` only while the folder is deleted.
    lock: Option<File>,
}

impl SnapshotFolder {
    /// Creates a folder in `parent`, the folder for temporary files.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    pub(crate) fn create_in(parent: &Path) -> io::Result<Self> {
        let mut refusal = io::Error::from(io::ErrorKind::AlreadyExists);
        for number in 0..ATTEMPT_COUNT {
            let path = parent.join(format!("{NAME_START}{}-{number}", process::id()));
            match create_new_private_folder(&path) {
                Ok(()) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
            // Another Rustide that starts now can take the folder for a leftover until it is locked, and delete it.
            match lock_new(&path.join(LOCK_FILE_NAME)) {
                Ok(lock) => return Ok(Self { path, lock: Some(lock) }),
                Err(error) => refusal = error,
            }
        }
        Err(refusal)
    }

    /// Returns where the file with what the runtime tells goes. It is not there yet.
    pub(crate) fn heap_file(&self) -> PathBuf {
        self.path.join(HEAP_FILE_NAME)
    }
}

impl Drop for SnapshotFolder {
    fn drop(&mut self) {
        drop(self.lock.take());
        if let Err(error) = delete(&self.path) {
            tracing::warn!(%error, "the folder of a heap snapshot could not be deleted");
        }
    }
}

/// Deletes the folders in `parent` that a Rustide which has crashed left there. What a running one uses stays, and so does everything with another name.
pub(crate) fn delete_leftovers(parent: &Path) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(%error, "the folder for temporary files could not be looked through");
            return;
        }
    };
    for entry in entries.flatten() {
        // The type is that of the entry itself, so a link is no folder.
        let is_folder = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_folder && entry.file_name().to_str().is_some_and(is_folder_name) && !is_in_use(&entry.path().join(LOCK_FILE_NAME)) {
            match delete(&entry.path()) {
                Ok(()) => tracing::info!("a heap snapshot that a crash had left was deleted"),
                Err(error) => tracing::debug!(%error, "a folder that looks like that of a heap snapshot stays"),
            }
        }
    }
}

/// Creates the file at `path` and locks it.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible, and one of its own when the file was deleted meanwhile.
fn lock_new(path: &Path) -> io::Result<File> {
    let file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.try_lock().map_err(io::Error::from)?;
    if path.exists() { Ok(file) } else { Err(io::ErrorKind::NotFound.into()) }
}

/// Returns whether somebody holds the lock at `path`. When there is none or it cannot be opened, nobody does.
fn is_in_use(path: &Path) -> bool {
    // It is opened for writing because not every system locks a file that is only read. Nothing is written.
    OpenOptions::new().write(true).open(path).is_ok_and(|file| matches!(file.try_lock(), Err(TryLockError::WouldBlock)))
}

/// Returns whether `name` is one that [`SnapshotFolder::create_in`] gives.
fn is_folder_name(name: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    name.strip_prefix(NAME_START).and_then(|numbers| numbers.split_once('-')).is_some_and(|(process, number)| is_number(process) && is_number(number))
}

/// Deletes the folder at `path` and the files in it that are Rustide's. When there is anything else, that and the folder stay.
///
/// # Errors
///
/// Returns the error of the operating system when the folder stays.
fn delete(path: &Path) -> io::Result<()> {
    for name in [HEAP_FILE_NAME, LOCK_FILE_NAME] {
        match fs::remove_file(path.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {}
            Err(error) => return Err(error),
        }
    }
    fs::remove_dir(path)
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_folder.rs"]
mod tests;
