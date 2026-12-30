//! The [`RecycleBin`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::RecycleBinError;
#[cfg(any(test, feature = "fixtures"))]
use crate::recycle_bin::trash_folder::TrashFolder;
#[cfg(target_os = "linux")]
use crate::recycle_bin::trash_folders::TrashFolders;

#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "linux", test, feature = "fixtures"))]
mod trash_folder;
#[cfg(target_os = "linux")]
mod trash_folders;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "macos")]
use crate::recycle_bin::macos as system;
#[cfg(windows)]
use crate::recycle_bin::windows as system;

/// Where deleted files and folders go, so that the user can bring them back: the recycle bin of Windows, the Trash of macOS, or on Linux the trash that
/// desktops share (FILEOP-052).
///
/// [`Self::take`] never deletes anything for good: when the bin does not take something, that stays where it is (FILEOP-053). Only
/// [`Self::delete_for_good`] does, for whoever was asked. A program that was given no bin has [`Self::that_takes_nothing`], which deletes nothing at all.
#[derive(Debug, Clone)]
pub struct RecycleBin {
    /// Where it is.
    place: BinPlace,
}

/// Where a [`RecycleBin`] is.
#[derive(Debug, Clone)]
enum BinPlace {
    /// Nowhere: nothing is deleted.
    Nowhere,
    /// Where the operating system has it, which does all the work.
    #[cfg(any(windows, target_os = "macos"))]
    System,
    /// In the trash folders that desktops share.
    #[cfg(target_os = "linux")]
    TrashFolders(TrashFolders),
    /// In one folder, whatever drive an item is on.
    #[cfg(any(test, feature = "fixtures"))]
    Folder(TrashFolder),
    /// Nowhere, but it says that it takes everything.
    #[cfg(any(test, feature = "fixtures"))]
    Pretended,
}

impl RecycleBin {
    /// Returns the one of the operating system.
    pub fn of_the_system() -> Self {
        #[cfg(target_os = "linux")]
        let place = BinPlace::TrashFolders(TrashFolders::of_the_user());
        #[cfg(not(target_os = "linux"))]
        let place = BinPlace::System;
        Self { place }
    }

    /// Returns one that serves nothing, takes nothing and deletes nothing for good either, for a program that must leave every file alone.
    pub const fn that_takes_nothing() -> Self {
        Self { place: BinPlace::Nowhere }
    }

    /// Returns a bin in `folder`, in the form that desktops on Linux share, which keeps nothing that is larger than `largest_item` bytes.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn in_folder(folder: &Path, largest_item: Option<u64>) -> Self {
        Self { place: BinPlace::Folder(TrashFolder::new(folder.to_path_buf(), None).with_largest_item(largest_item)) }
    }

    /// Returns a bin that says that it has taken an item, and leaves it where it is.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) const fn that_only_says_so() -> Self {
        Self { place: BinPlace::Pretended }
    }

    /// Returns a bin with the folder `home` for everything that is not below one of `drives`, which count as drives.
    #[cfg(all(target_os = "linux", any(test, feature = "fixtures")))]
    pub(crate) fn on_drives(home: &Path, drives: &[&Path]) -> Self {
        Self { place: BinPlace::TrashFolders(TrashFolders::on_drives(home, drives)) }
    }

    /// Returns what the operating system calls it, for the texts that the user reads.
    pub const fn name() -> &'static str {
        if cfg!(windows) {
            "recycle bin"
        } else if cfg!(target_os = "macos") {
            "Trash"
        } else {
            "trash"
        }
    }

    /// Returns whether there is one for the file or folder at `item`, such as there is not on many network drives. It can still be too small. This changes
    /// nothing, and blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when there is nothing at `item` or nobody can tell.
    pub fn serves(&self, item: &Path) -> io::Result<bool> {
        fs::symlink_metadata(item)?;
        match &self.place {
            BinPlace::Nowhere => Ok(false),
            #[cfg(any(windows, target_os = "macos"))]
            BinPlace::System => system::serves(item),
            #[cfg(target_os = "linux")]
            BinPlace::TrashFolders(folders) => folders.serves(item),
            #[cfg(any(test, feature = "fixtures"))]
            BinPlace::Folder(folder) => Ok(folder.can_be_made()),
            #[cfg(any(test, feature = "fixtures"))]
            BinPlace::Pretended => Ok(true),
        }
    }

    /// Puts the file or folder at `item` into it, a folder as one item and a link as the link, and returns where it lies there. This blocks, so it belongs on
    /// a background thread.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible. Then the item is where it was, as a whole.
    pub fn take(&self, item: &Path) -> Result<PathBuf, RecycleBinError> {
        fs::symlink_metadata(item)?;
        match &self.place {
            BinPlace::Nowhere => Err(RecycleBinError::Missing),
            #[cfg(any(windows, target_os = "macos"))]
            BinPlace::System => system::take(item),
            #[cfg(target_os = "linux")]
            BinPlace::TrashFolders(folders) => folders.take(item),
            #[cfg(any(test, feature = "fixtures"))]
            BinPlace::Folder(folder) => folder.take(item),
            #[cfg(any(test, feature = "fixtures"))]
            BinPlace::Pretended => Ok(item.to_path_buf()),
        }
    }

    /// Deletes the file or folder at `item` so that nothing brings it back, for what no bin takes and only after somebody has agreed to exactly that. A link
    /// goes as the link, and nothing is followed (FILEOP-056). This blocks, so it belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system, or that this one deletes nothing. A part of a folder can be gone then.
    pub fn delete_for_good(&self, item: &Path) -> io::Result<()> {
        if matches!(self.place, BinPlace::Nowhere) {
            return Err(io::ErrorKind::Unsupported.into());
        }
        let metadata = fs::symlink_metadata(item)?;
        if metadata.is_dir() {
            return fs::remove_dir_all(item);
        }
        // Windows takes a link to a folder for a folder.
        if metadata.is_symlink() && cfg!(windows) && fs::remove_dir(item).is_ok() { Ok(()) } else { fs::remove_file(item) }
    }
}
