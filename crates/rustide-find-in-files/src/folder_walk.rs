//! The [`FolderWalk`] type.

use std::{
    cmp::Reverse,
    fs::{self, DirEntry, Metadata},
    io,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

use rustide_platform::{is_hidden_folder, is_in_rustide_folder, is_temporary_file};

use crate::{
    file_to_search::{FileToSearch, TextSource},
    file_type_filter::FileTypeFilter,
    path_key::PathKey,
};

/// Goes through the files of a folder and of the folders below it, in the order of their paths. It reads a folder only when it gets there, so that a search can
/// begin with the first files of a large one.
///
/// Links to folders are not followed, and folders that are hidden or belong to the system are left out (FINDFILES-012, FINDFILES-018), as are folders named
/// `.rt` (SOLSTATE-002) and the files that the file types do not let through (FINDFILES-070). A folder that cannot be read comes as one file that counts as
/// unread, because what it holds was not searched.
#[derive(Debug)]
pub(crate) struct FolderWalk {
    /// What is still to be looked at, the next at the end.
    waiting: Vec<FoundEntry>,
    /// Which files come.
    types: FileTypeFilter,
    /// Whether the folders below the first one are gone through too.
    has_subfolders: bool,
    /// Whether nobody needs the files any more. Until one comes that fits the types, the walk can go through many folders.
    is_stopped: Arc<AtomicBool>,
}

/// Something in a folder.
#[derive(Debug)]
enum FoundEntry {
    /// A file.
    File(FileToSearch),
    /// A folder that is not left out.
    Folder(PathBuf),
}

impl FolderWalk {
    /// Creates the walk through `folder` to the files that `types` let through, which ends early once `is_stopped` is set.
    pub(crate) fn new(folder: PathBuf, types: FileTypeFilter, is_stopped: Arc<AtomicBool>) -> Self {
        Self { waiting: vec![FoundEntry::Folder(folder)], types, has_subfolders: true, is_stopped }
    }

    /// Returns the walk with the folders below its own one if it `has_subfolders`, or without them (FINDFILES-010).
    #[must_use]
    pub(crate) const fn with_subfolders(mut self, has_subfolders: bool) -> Self {
        self.has_subfolders = has_subfolders;
        self
    }

    /// Puts what `folder` holds in front of everything else.
    fn read(&mut self, folder: &Path) -> io::Result<()> {
        let mut kept_entries: Vec<(PathKey, FoundEntry)> = Vec::new();
        for entry in fs::read_dir(folder)? {
            if let Some(kept) = found_entry(&entry?, &self.types).filter(|(_, found)| self.has_subfolders || matches!(found, FoundEntry::File(_))) {
                kept_entries.push(kept);
            }
        }
        kept_entries.sort_by(|(one, _), (other, _)| Reverse(one).cmp(&Reverse(other)));
        self.waiting.extend(kept_entries.into_iter().map(|(_, entry)| entry));
        Ok(())
    }
}

impl Iterator for FolderWalk {
    type Item = FileToSearch;

    fn next(&mut self) -> Option<FileToSearch> {
        loop {
            match self.waiting.pop()? {
                FoundEntry::File(file) => return Some(file),
                FoundEntry::Folder(_) if self.is_stopped.load(Ordering::Relaxed) => return None,
                FoundEntry::Folder(folder) if is_in_rustide_folder(&folder) => {}
                FoundEntry::Folder(folder) => {
                    if let Err(error) = self.read(&folder) {
                        return Some(FileToSearch::new(&folder, TextSource::Closed(format!("The folder cannot be read: {error}."))));
                    }
                }
            }
        }
    }
}

/// Returns what `entry` is and its place among the others in its folder, or `None` when it is left out, by `types` or otherwise.
fn found_entry(entry: &DirEntry, types: &FileTypeFilter) -> Option<(PathKey, FoundEntry)> {
    let path = entry.path();
    // What a save that was cut off has left is none of the user's files (FILECMD-042).
    if is_temporary_file(&path) {
        return None;
    }
    let key = PathKey::new(&path);
    let metadata = entry.metadata();
    let is_folder = metadata.as_ref().is_ok_and(Metadata::is_dir);
    if is_folder {
        let is_shown = !types.leaves_out_folder(&key) && metadata.is_ok_and(|known| !is_hidden_folder(&path, &known));
        return is_shown.then_some((key, FoundEntry::Folder(path)));
    }
    if !types.is_searched(&key) {
        return None;
    }
    // The metadata of a link is its own, so it takes a look behind it to tell one to a folder from one to a file.
    if metadata.is_ok_and(|known| known.is_symlink()) && fs::metadata(&path).is_ok_and(|target| target.is_dir()) {
        return None;
    }
    Some((key, FoundEntry::File(FileToSearch::new(&path, TextSource::Disk))))
}

#[cfg(test)]
#[path = "../tests/unit/folder_walk.rs"]
mod tests;
