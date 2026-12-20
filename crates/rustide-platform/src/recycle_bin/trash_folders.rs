//! The [`TrashFolders`] type.

use std::{
    env, fs, io,
    os::unix::fs::{MetadataExt as _, PermissionsExt as _},
    path::{Path, PathBuf},
};

use crate::{RecycleBinError, recycle_bin::trash_folder::TrashFolder};

/// The bit of a folder for everybody that keeps users from deleting what belongs to others.
const STICKY: u32 = 0o1000;

/// All folders in which the desktops on Linux keep what this user has deleted: one in the user's home for what is on the same drive, and one at the top of
/// each other drive, because nothing is copied just to be thrown away.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrashFolders {
    /// The one in the user's home, or `None` when the environment names no home.
    home: Option<PathBuf>,
    /// The top folders of the drives, or `None` to ask the operating system.
    drives: Option<Vec<PathBuf>>,
}

impl TrashFolders {
    /// Returns those of this user.
    pub(crate) fn of_the_user() -> Self {
        let folder_in = |name: &str| env::var_os(name).map(PathBuf::from).filter(|folder| folder.is_absolute());
        let data = folder_in("XDG_DATA_HOME").or_else(|| folder_in("HOME").map(|home| home.join(".local").join("share")));
        Self { home: data.map(|folder| folder.join("Trash")), drives: None }
    }

    /// Returns those with the folder `home` for everything that is not below one of `drives`, which count as drives.
    #[cfg(any(test, feature = "fixtures"))]
    pub(crate) fn on_drives(home: &Path, drives: &[&Path]) -> Self {
        Self {
            home: Some(home.to_path_buf()),
            drives: Some(drives.iter().map(|drive| fs::canonicalize(drive).unwrap_or_else(|_| drive.to_path_buf())).collect()),
        }
    }

    /// Returns whether there is a folder for `item`.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when nobody can tell on which drive it is.
    pub(crate) fn serves(&self, item: &Path) -> io::Result<bool> {
        Ok(self.folder_for(&real_path(item)?)?.is_some())
    }

    /// Moves `item` into the folder for it and returns where it is then.
    ///
    /// # Errors
    ///
    /// Returns why that was not possible. Then the item is where it was.
    pub(crate) fn take(&self, item: &Path) -> Result<PathBuf, RecycleBinError> {
        let path = real_path(item)?;
        self.folder_for(&path)?.ok_or(RecycleBinError::Missing)?.take(&path)
    }

    /// Returns the folder for the item at `path`, or `None` when there is none and none can be made.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when nobody can tell on which drive the item is.
    fn folder_for(&self, path: &Path) -> io::Result<Option<TrashFolder>> {
        let folder = path.parent().unwrap_or(path);
        let candidates = match self.drive_of(folder)? {
            None => self.home.iter().map(|home| TrashFolder::new(home.clone(), None)).collect(),
            Some(drive) => folders_on(&drive),
        };
        Ok(candidates.into_iter().find(TrashFolder::can_be_made))
    }

    /// Returns the top folder of the drive that `folder` is on, or `None` when that is the one with the user's home.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when nobody can tell.
    fn drive_of(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        if let Some(drives) = &self.drives {
            return Ok(drives.iter().find(|drive| folder.starts_with(drive)).cloned());
        }
        let device = fs::metadata(folder)?.dev();
        let is_on_it = |place: &Path| fs::metadata(place).is_ok_and(|metadata| metadata.dev() == device);
        let home = self.home.as_deref().and_then(|home| home.ancestors().find(|parent| parent.exists()));
        if home.is_some_and(is_on_it) {
            return Ok(None);
        }
        Ok(folder.ancestors().take_while(|parent| is_on_it(parent)).last().map(Path::to_path_buf))
    }
}

/// Returns the trash folders that this user can have on the drive with the top folder `drive`, the better one first. An administrator can have made one for
/// all users, which counts only as a real folder in which nobody can delete what belongs to others.
fn folders_on(drive: &Path) -> Vec<TrashFolder> {
    let user = rustix::process::getuid().as_raw();
    let shared = drive.join(".Trash");
    let is_shared = fs::symlink_metadata(&shared).is_ok_and(|metadata| metadata.is_dir() && metadata.permissions().mode() & STICKY != 0);
    let own = drive.join(format!(".Trash-{user}"));
    [is_shared.then(|| shared.join(user.to_string())), Some(own)]
        .into_iter()
        .flatten()
        .filter(|folder| fs::symlink_metadata(folder).map_or(true, |metadata| metadata.is_dir() && metadata.uid() == user))
        .map(|folder| TrashFolder::new(folder, Some(drive.to_path_buf())))
        .collect()
}

/// Returns `item` with all links on the way to it followed, but not the item itself when it is one.
///
/// # Errors
///
/// Returns the error of the operating system when its folder is not there, and an error when it is not in a folder.
fn real_path(item: &Path) -> io::Result<PathBuf> {
    let name = item.file_name().ok_or(io::ErrorKind::InvalidFilename)?;
    let parent = item.parent().filter(|folder| !folder.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    Ok(fs::canonicalize(parent)?.join(name))
}
