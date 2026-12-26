//! The [`PlaceQuestion`] and [`PlaceAnswer`] types.

use std::{fs, path::PathBuf};

use rustide_platform::PathSet;
use rustide_user_interface::FileAccess;

use crate::{
    creation_ground::{CreationGround, is_there},
    wanted_creation::WantedCreation,
};

/// What the second page of the dialog needs to know from the disk (NEWPROJ-106).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PlaceQuestion {
    /// Which names are taken in this folder, to suggest one that is free (NEWPROJ-021).
    TakenNames(PathBuf),
    /// Whether this can be created (NEWPROJ-029).
    Ground(Box<WantedCreation>),
}

/// What the disk says to a [`PlaceQuestion`].
#[derive(Debug)]
pub(crate) enum PlaceAnswer {
    /// The paths of what is in the folder.
    TakenNames(PathSet),
    /// Nothing is in the way.
    Free,
    /// The drive or the share of the location is not there.
    NoRoot,
    /// Something else is in the way, as this sentence says.
    InTheWay(String),
}

impl PlaceQuestion {
    /// Asks the disk on behalf of the one who has `access`. This belongs on a background thread.
    pub(crate) fn ask(&self, access: &FileAccess) -> PlaceAnswer {
        match self {
            Self::TakenNames(folder) => {
                let mut taken = PathSet::default();
                match fs::read_dir(folder) {
                    Ok(entries) => taken.extend(entries.filter_map(Result::ok).map(|entry| entry.path())),
                    // Most often the folder is made with the first project in it. Whatever else there is to say about it is said to the next question.
                    Err(error) => tracing::debug!(%error, "the folder for new projects has no names"),
                }
                PlaceAnswer::TakenNames(taken)
            }
            Self::Ground(wanted) if !wanted.project_folder.ancestors().any(is_there) => PlaceAnswer::NoRoot,
            Self::Ground(wanted) => CreationGround::check(wanted, access).map_or_else(PlaceAnswer::InTheWay, |()| PlaceAnswer::Free),
        }
    }
}
