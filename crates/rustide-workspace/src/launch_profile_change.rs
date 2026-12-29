//! The [`LaunchProfileChange`] type.

use std::path::PathBuf;

use crate::{LaunchAction, LaunchProfileKey};

/// A change of the launch profiles of a solution (REFS-059).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchProfileChange {
    /// Adds a profile that starts nothing yet.
    Create {
        /// Its name, or `None` for a new one that no other has.
        name: Option<String>,
        /// Whether it goes into the file that is shared.
        is_shared: bool,
    },
    /// Adds a copy of a profile to the same file.
    Copy {
        /// The original.
        profile: LaunchProfileKey,
        /// The name of the copy, or `None` for one made of the original's.
        name: Option<String>,
    },
    /// Gives a profile another name.
    Rename {
        /// The profile.
        profile: LaunchProfileKey,
        /// Its new name.
        new_name: String,
    },
    /// Takes a profile away.
    Delete {
        /// The profile.
        profile: LaunchProfileKey,
    },
    /// Moves a profile to the file that is shared, or to the user's own.
    Share {
        /// The profile.
        profile: LaunchProfileKey,
        /// Whether it is shared afterwards.
        is_shared: bool,
    },
    /// Says how a profile starts a project.
    SetAction {
        /// The profile.
        profile: LaunchProfileKey,
        /// The absolute path of the project file.
        project: PathBuf,
        /// How it is started, or `None` when it is not.
        action: Option<LaunchAction>,
    },
    /// Puts a project at another place in the order of starting.
    Move {
        /// The profile.
        profile: LaunchProfileKey,
        /// The absolute path of the project file.
        project: PathBuf,
        /// The place, the first being 1.
        position: usize,
    },
    /// Puts projects in an order of starting among themselves. All others that the profile has keep their places (REFS-068).
    Order {
        /// The profile.
        profile: LaunchProfileKey,
        /// The absolute paths of the project files, in the order. One that the profile does not start changes nothing.
        projects: Vec<PathBuf>,
    },
}
