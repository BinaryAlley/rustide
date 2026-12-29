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
/// ([`FilesInChange::settled`]). Two that want to change the same file come one after the other for the same reason. While a folder is being renamed,
/// everything below it is held too, and so is everything below its new name.
///
/// Files are known by where their paths lead ([`PathDestination`]), so that links hide nothing. Clones know the same files.
#[derive(Debug, Clone, Default)]
pub struct FilesInChange {
    /// How each file is held.
    held: Arc<Mutex<HashMap<FileKey, HeldFile>>>,
}

/// How a file is held.
#[derive(Debug, Clone)]
struct HeldFile {
    /// What is closed when it is free again.
    free: Receiver<()>,
    /// Whether it is being renamed, or gets this name.
    is_renamed: bool,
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
        self.try_hold_with_renames(keys, Vec::new())
    }

    /// Holds the files with the keys `keys` as [`Self::try_hold`] does, and those with the keys `renamed`, which are the old and the new names of files and
    /// folders that are being renamed. The document of such a file, or of one in such a folder, can be open. Saving it waits until this ends
    /// ([`Self::rename_end`]), so that the old file is not made again.
    ///
    /// # Errors
    ///
    /// Returns what [`Self::try_hold`] does.
    pub(crate) fn try_hold_with_renames(&self, mut keys: Vec<FileKey>, renamed: Vec<FileKey>) -> Result<FileHold, Receiver<()>> {
        let mut held = self.held.lock();
        if let Some(busy) = keys.iter().chain(&renamed).find_map(|key| holder(&held, key)) {
            return Err(busy.free.clone());
        }
        // A folder cannot get another name while something below it is being changed.
        if let Some((_, busy)) = held.iter().find(|(key, _)| renamed.iter().any(|folder| key.starts_with(folder.as_ref()))) {
            return Err(busy.free.clone());
        }
        let (open, free) = async_channel::bounded(1);
        keys.retain(|key| !renamed.contains(key));
        held.extend(keys.iter().map(|key| (FileKey::clone(key), HeldFile { free: free.clone(), is_renamed: false })));
        held.extend(renamed.iter().map(|key| (FileKey::clone(key), HeldFile { free: free.clone(), is_renamed: true })));
        keys.extend(renamed);
        Ok(FileHold { files: self.clone(), keys, _open: open })
    }

    /// Returns what is closed when the rename ends that `destination` is a name of, if there is one.
    pub(crate) fn rename_end(&self, destination: &PathDestination) -> Option<Receiver<()>> {
        let key = destination.path().map(file_key)?;
        holder(&self.held.lock(), &key).filter(|file| file.is_renamed).map(|file| file.free.clone())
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
        holder(&self.held.lock(), key).map(|file| file.free.clone())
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

/// Returns how the file `key` is held in `held`: by itself, or because a folder above it is being renamed.
fn holder<'held>(held: &'held HashMap<FileKey, HeldFile>, key: &str) -> Option<&'held HeldFile> {
    if held.is_empty() {
        return None;
    }
    // The key of a folder is what those of everything below it begin with.
    held.get(key)
        .or_else(|| key.match_indices(END_OF_NAME).filter_map(|(end, name_end)| held.get(key.get(..end + name_end.len())?)).find(|file| file.is_renamed))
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
