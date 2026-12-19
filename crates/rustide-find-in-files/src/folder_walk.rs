//! The [`FolderWalk`] type.

use std::{
    cmp::Reverse,
    fs::{self, DirEntry, Metadata},
    io,
    path::{Path, PathBuf},
};

use rustide_platform::is_hidden_folder;

use crate::{
    file_to_search::{FileToSearch, TextSource},
    path_key::PathKey,
};

/// Goes through the files of a folder and of the folders below it, in the order of their paths. It reads a folder only when it gets there, so that a search can
/// begin with the first files of a large one.
///
/// Links to folders are not followed, and folders that are hidden, belong to the system or hold the output of builds are left out (FINDFILES-012,
/// FINDFILES-018). A folder that cannot be read comes as one file that counts as unread, because what it holds was not searched.
#[derive(Debug)]
pub(crate) struct FolderWalk {
    /// What is still to be looked at, the next at the end.
    waiting: Vec<FoundEntry>,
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
    /// Creates the walk through `folder`.
    pub(crate) fn new(folder: PathBuf) -> Self {
        Self { waiting: vec![FoundEntry::Folder(folder)] }
    }

    /// Puts what `folder` holds in front of everything else.
    fn read(&mut self, folder: &Path) -> io::Result<()> {
        let mut found: Vec<(PathKey, FoundEntry)> = Vec::new();
        for entry in fs::read_dir(folder)? {
            if let Some(kept) = found_entry(&entry?) {
                found.push(kept);
            }
        }
        found.sort_by(|(one, _), (other, _)| Reverse(one).cmp(&Reverse(other)));
        self.waiting.extend(found.into_iter().map(|(_, entry)| entry));
        Ok(())
    }
}

impl Iterator for FolderWalk {
    type Item = FileToSearch;

    fn next(&mut self) -> Option<FileToSearch> {
        loop {
            match self.waiting.pop()? {
                FoundEntry::File(file) => return Some(file),
                FoundEntry::Folder(folder) => {
                    if let Err(error) = self.read(&folder) {
                        return Some(FileToSearch::new(&folder, TextSource::Closed(format!("The folder cannot be read: {error}."))));
                    }
                }
            }
        }
    }
}

/// Returns whether folders with the name `name`, in small letters, are left out of every search: those for the output of builds, and those whose names begin
/// with a dot (FINDFILES-003).
pub(crate) fn is_left_out(name: &str) -> bool {
    matches!(name, "bin" | "obj") || name.starts_with('.')
}

/// Returns what `entry` is and its place among the others in its folder, or `None` when it is left out.
fn found_entry(entry: &DirEntry) -> Option<(PathKey, FoundEntry)> {
    let path = entry.path();
    let key = PathKey::new(&path);
    let metadata = entry.metadata();
    let is_folder = metadata.as_ref().is_ok_and(Metadata::is_dir);
    if is_folder {
        let is_shown = !is_left_out(&entry.file_name().to_string_lossy().to_lowercase()) && metadata.is_ok_and(|known| !is_hidden_folder(&path, &known));
        return is_shown.then_some((key, FoundEntry::Folder(path)));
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
