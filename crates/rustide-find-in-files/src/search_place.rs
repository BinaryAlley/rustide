//! The [`SearchPlace`] type.

use std::{path::PathBuf, slice};

use rustide_workspace::NodeKey;

use crate::searched_text_part::SearchedTextPart;

/// Where a search looks, once it is known which project, folder or document the current one is. Searching again looks in the same place, whatever is active by
/// then (FINDFILES-041).
#[derive(Debug, Clone)]
pub(crate) enum SearchPlace {
    /// The files of the whole solution.
    Solution,
    /// The files of the project with this key.
    Project(NodeKey),
    /// The files in this folder and below it.
    Folder(PathBuf),
    /// The files in these folders, which somebody named, and below them.
    Folders(Vec<PathBuf>),
    /// Every document that is open when the search begins.
    OpenDocuments,
    /// The document of this file, or the file when it is closed.
    Document(PathBuf),
    /// This part of an open document, or the text of a tool window.
    Part(SearchedTextPart),
}

impl SearchPlace {
    /// Returns the folders that are searched, if it is folders.
    pub(crate) fn folders(&self) -> &[PathBuf] {
        match self {
            Self::Folder(folder) => slice::from_ref(folder),
            Self::Folders(folders) => folders,
            Self::Solution | Self::Project(_) | Self::OpenDocuments | Self::Document(_) | Self::Part(_) => &[],
        }
    }
}
