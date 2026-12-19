//! The [`SearchPlace`] type.

use std::path::{Path, PathBuf};

use rustide_workspace::NodeKey;

/// Where a search looks, once it is known which project, folder or document the current one is. Searching again looks in the same place, whatever is active by
/// then (FINDFILES-041).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SearchPlace {
    /// The files of the whole solution.
    Solution,
    /// The files of the project with this key.
    Project(NodeKey),
    /// The files in this folder and below it.
    Folder(PathBuf),
    /// Every document that is open when the search begins.
    OpenDocuments,
    /// The document of this file, or the file when it is closed.
    Document(PathBuf),
}

impl SearchPlace {
    /// Returns the folder that is searched, if it is one.
    pub(crate) fn folder(&self) -> Option<&Path> {
        match self {
            Self::Folder(folder) => Some(folder),
            Self::Solution | Self::Project(_) | Self::OpenDocuments | Self::Document(_) => None,
        }
    }
}
