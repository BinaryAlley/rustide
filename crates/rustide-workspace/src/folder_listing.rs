//! The [`FolderListing`] type.

use std::{
    fs::{self, DirEntry},
    path::Path,
};

use rustide_platform::{PathDestination, is_in_rustide_folder, is_temporary_file};

/// The files and folders directly in a folder of the disk, as Show All Files needs them (SETOOL-024).
///
/// What Rustide itself keeps there is left out: the temporary files of saves (FILECMD-042) and the folder with the state of a solution (SOLSTATE-002).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FolderListing {
    /// The names of the files, in order.
    files: Vec<String>,
    /// The folders, in the order of their names.
    folders: Vec<ListedFolder>,
    /// Where the folder was, once every link on the way to it was followed.
    destination: Option<PathDestination>,
}

/// A folder in a [`FolderListing`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct ListedFolder {
    /// Its name.
    pub(crate) name: String,
    /// Whether anything is in it. Nothing is said to be in a link: it can lead back to a folder above it, out of the folders that an agent may see, and to
    /// where nothing is followed that changes.
    pub(crate) has_contents: bool,
}

impl FolderListing {
    /// Lists what is in `folder`. One that is not there or cannot be read counts as empty. Of the folders in it only the first entry is looked at, so nothing
    /// is read that lies deeper. This blocks, so it belongs on a background thread.
    pub fn read(folder: &Path) -> Self {
        let Ok(entries) = fs::read_dir(folder) else { return Self::default() };
        let mut listing = Self { destination: Some(PathDestination::of(folder)), ..Self::default() };
        for entry in entries.filter_map(Result::ok).filter(is_of_the_user) {
            let name = entry.file_name().to_string_lossy().into_owned();
            if fs::metadata(entry.path()).is_ok_and(|metadata| metadata.is_dir()) {
                let is_link = entry.file_type().is_ok_and(|kind| kind.is_symlink());
                let has_contents = !is_link && fs::read_dir(entry.path()).into_iter().flatten().filter_map(Result::ok).any(|inner| is_of_the_user(&inner));
                listing.folders.push(ListedFolder { name, has_contents });
            } else {
                listing.files.push(name);
            }
        }
        listing.files.sort_unstable();
        listing.folders.sort_unstable();
        listing
    }

    /// Returns the names of the files, in order.
    pub fn files(&self) -> &[String] {
        &self.files
    }

    /// Returns where the folder was when it was read, since a link on the way to it can lead out of the folders that an agent may use (FILEOP-217).
    pub const fn destination(&self) -> Option<&PathDestination> {
        self.destination.as_ref()
    }

    /// Returns the folders, in the order of their names.
    pub(crate) fn folders(&self) -> &[ListedFolder] {
        &self.folders
    }
}

/// Returns whether `entry` is one that the user knows of, and not one that Rustide itself keeps.
fn is_of_the_user(entry: &DirEntry) -> bool {
    let path = entry.path();
    !is_temporary_file(&path) && !is_in_rustide_folder(&path)
}
