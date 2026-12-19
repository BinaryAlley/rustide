//! The [`FilesInChange`] and [`FileHold`] types.

use std::{collections::HashMap, fmt, path::Path, sync::Arc};

use async_channel::{Receiver, Sender};
use gpui::{App, Global};
use parking_lot::Mutex;
use rustide_platform::{PathDestination, part_key};

/// Ends each name in a [`FileKey`]. No name holds it.
const END_OF_NAME: char = '\0';

/// What tells whether two paths without links name the same file. Copying it costs nothing.
pub(crate) type FileKey = Arc<str>;

/// The files that Rustide is changing on disk right now, outside an editor, such as Replace All or its Undo does.
///
/// It keeps an editor and the disk from holding two versions of a file. Whoever wants to change a file that is not open holds it first, on the user interface
/// thread and after having looked that no document has it. An editor that opens it from then on waits, before it reads the file, until the change is done
/// ([`FilesInChange::settled`]). Two that want to change the same file come one after the other for the same reason.
///
/// Files are known by where their paths lead ([`PathDestination`]), so that links hide nothing. Clones know the same files.
#[derive(Debug, Clone, Default)]
pub struct FilesInChange {
    /// What is closed when a file is free again, by the file.
    held: Arc<Mutex<HashMap<FileKey, Receiver<()>>>>,
}

impl Global for FilesInChange {}

/// Keeps files from being read by editors and changed by others for as long as it lives.
pub struct FileHold {
    /// Where the files are known.
    files: FilesInChange,
    /// The files.
    keys: Vec<FileKey>,
    /// Closes its channel when it is dropped, which wakes up whoever waits.
    _open: Sender<()>,
}

impl fmt::Debug for FileHold {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("FileHold").field("keys", &self.keys).finish_non_exhaustive()
    }
}

impl FilesInChange {
    /// Returns the files that are being changed, for whoever is going to hold some or to wait for one.
    pub fn of(app: &mut App) -> Self {
        app.default_global::<Self>().clone()
    }

    /// Holds the files at `paths`, which lead there without links. What is returned ends that when it is dropped.
    ///
    /// # Errors
    ///
    /// Returns what is closed when one of the files is free that somebody else holds now. None is held then.
    pub fn try_hold<'path>(&self, paths: impl IntoIterator<Item = &'path Path>) -> Result<FileHold, Receiver<()>> {
        self.try_hold_keys(paths.into_iter().map(file_key).collect())
    }

    /// Holds the files with the keys `keys`, as [`Self::try_hold`] does.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::try_hold`] does.
    pub(crate) fn try_hold_keys(&self, keys: Vec<FileKey>) -> Result<FileHold, Receiver<()>> {
        let mut held = self.held.lock();
        if let Some(busy) = keys.iter().find_map(|key| held.get(key)) {
            return Err(busy.clone());
        }
        let (open, free) = async_channel::bounded(1);
        held.extend(keys.iter().map(|key| (FileKey::clone(key), free.clone())));
        Ok(FileHold { files: self.clone(), keys, _open: open })
    }

    /// Waits until nobody holds the file that `destination` leads to. An editor calls it right before it reads its file.
    pub async fn settled(&self, destination: &PathDestination) {
        let Some(key) = destination.path().map(file_key) else { return };
        while let Some(free) = self.holder_of(&key) {
            let _closed = free.recv().await;
        }
    }

    /// Returns what is closed when the file `key` is free, if somebody holds it.
    fn holder_of(&self, key: &FileKey) -> Option<Receiver<()>> {
        self.held.lock().get(key).cloned()
    }
}

impl Drop for FileHold {
    fn drop(&mut self) {
        let mut held = self.files.held.lock();
        for key in &self.keys {
            held.remove(key);
        }
    }
}

/// Returns what tells the file at `path`, which holds no links, from others.
pub(crate) fn file_key(path: &Path) -> FileKey {
    let mut key = String::new();
    for component in path.components() {
        key.push_str(&part_key(component));
        key.push(END_OF_NAME);
    }
    key.into()
}

#[cfg(test)]
#[path = "../tests/unit/files_in_change.rs"]
mod tests;
