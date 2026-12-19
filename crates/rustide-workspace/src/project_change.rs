//! The [`ProjectChange`] type.

use std::path::PathBuf;

/// What an operation on files needs besides the change on the disk, as the kind of the project that holds them says ([`ProjectModel`](crate::ProjectModel)).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectChange {
    /// Nothing: the project follows the disk by itself.
    Nothing,
    /// These files have to be written, such as the project file that lists the project's files.
    Files {
        /// The absolute paths of the files.
        paths: Vec<PathBuf>,
    },
    /// It cannot be done.
    Impossible {
        /// Why, as a sentence for the user.
        reason: String,
    },
}
