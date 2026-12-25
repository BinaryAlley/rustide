//! The [`SnapshotFolder`] type and the function [`delete_leftovers`].

use std::{
    fs, io,
    path::{Path, PathBuf},
    process,
};

use rustide_platform::HeldFolder;

use crate::left_copies::remove_if_there;

/// How the name of every such folder begins. The numbers of the process and of the folder follow.
const NAME_START: &str = "rustide-heap-snapshot-";
/// The file with what the runtime tells.
const HEAP_FILE_NAME: &str = "told.heap";
/// How many names are tried. Others are taken only by what a crash has left or somebody has put there.
const ATTEMPT_COUNT: u32 = 1_000;

/// A new folder that only the user can look into, for the file with what a runtime tells of its heap (MEMPROF-100). It is deleted when this is dropped. All of
/// this waits for the drive, so it is not for the UI thread.
#[derive(Debug)]
pub(crate) struct SnapshotFolder {
    /// Where the file goes.
    heap_file: PathBuf,
    /// The folder, which shows to other Rustides that it is in use. It is `None` only while the folder is deleted.
    held: Option<HeldFolder>,
}

impl SnapshotFolder {
    /// Creates a folder in `parent`, the folder for temporary files.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible.
    pub(crate) fn create_in(parent: &Path) -> io::Result<Self> {
        for number in 0..ATTEMPT_COUNT {
            match HeldFolder::create_at(&parent.join(format!("{NAME_START}{}-{number}", process::id()))) {
                Ok(Some(held)) => return Ok(Self { heap_file: held.path().join(HEAP_FILE_NAME), held: Some(held) }),
                // Another Rustide that starts now can take the folder for a leftover until it is held, and delete it.
                Ok(None) => {}
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::AlreadyExists.into())
    }

    /// Returns where the file with what the runtime tells goes. It is not there yet.
    pub(crate) fn heap_file(&self) -> PathBuf {
        self.heap_file.clone()
    }
}

impl Drop for SnapshotFolder {
    fn drop(&mut self) {
        if let Some(Err(error)) = self.held.take().map(delete) {
            tracing::warn!(%error, "the folder of a heap snapshot could not be deleted");
        }
    }
}

/// Deletes the folders in `parent` that a Rustide which has crashed left there. What a running one uses stays, also when nobody can tell whether one does, and
/// so does everything with another name.
pub(crate) fn delete_leftovers(parent: &Path) {
    let entries = match fs::read_dir(parent) {
        Ok(entries) => entries,
        Err(error) => {
            tracing::warn!(%error, "the folder for temporary files could not be looked through");
            return;
        }
    };
    for entry in entries.flatten() {
        if !entry.file_name().to_str().is_some_and(is_folder_name) {
            continue;
        }
        match HeldFolder::take(&entry.path()).and_then(|held| held.map(delete).transpose()) {
            Ok(Some(())) => tracing::info!("a heap snapshot that a crash had left was deleted"),
            Ok(None) => {}
            Err(error) => tracing::debug!(%error, "a folder that looks like that of a heap snapshot stays"),
        }
    }
}

/// Returns whether `name` is one that [`SnapshotFolder::create_in`] gives.
fn is_folder_name(name: &str) -> bool {
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    name.strip_prefix(NAME_START).and_then(|numbers| numbers.split_once('-')).is_some_and(|(process, number)| is_number(process) && is_number(number))
}

/// Deletes the folder `held` with the file in it that is Rustide's. When there is anything else, that and the folder stay.
///
/// # Errors
///
/// Returns the error of the operating system when the folder stays.
fn delete(held: HeldFolder) -> io::Result<()> {
    remove_if_there(&held.path().join(HEAP_FILE_NAME))?;
    held.remove()
}

#[cfg(test)]
#[path = "../tests/unit/snapshot_folder.rs"]
mod tests;
