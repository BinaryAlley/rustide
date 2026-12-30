//! The [`FollowedPlace`] type.

use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use rustide_platform::PathDestination;

/// A file or folder that an operation is about, with where the folder that it is in leads. It counts for itself when it is a link (FILEOP-212).
#[derive(Debug, Clone)]
pub(crate) struct FollowedPlace {
    /// Its path.
    path: PathBuf,
    /// Where that was found to be.
    destination: PathDestination,
}

impl FollowedPlace {
    /// Finds out where each of `paths` is. This reads the disk, once for each folder, so it belongs on a background thread.
    pub(crate) fn follow_all(paths: impl IntoIterator<Item = PathBuf>) -> Vec<Self> {
        let mut folders: HashMap<PathBuf, PathDestination> = HashMap::new();
        let follow = |path: PathBuf| {
            let destination = match (path.parent(), path.file_name()) {
                (Some(folder), Some(name)) => {
                    let followed = folders.entry(folder.to_path_buf()).or_insert_with(|| PathDestination::of(folder));
                    place_in(followed, name)
                }
                _ => PathDestination::of(&path),
            };
            Self { path, destination }
        };
        paths.into_iter().map(follow).collect()
    }

    /// Returns its path.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns where it was found to be.
    pub(crate) const fn destination(&self) -> &PathDestination {
        &self.destination
    }
}

/// Returns the place of `name` in the folder `folder`. Where that is unknown or in the data of Git, so is everything in it.
fn place_in(folder: &PathDestination, name: &OsStr) -> PathDestination {
    let known = folder.path().filter(|_| !folder.is_in_git_folder());
    known.map_or_else(|| folder.clone(), |path| PathDestination::by_name(&path.join(name)))
}

#[cfg(test)]
#[path = "../tests/unit/followed_place.rs"]
mod tests;
