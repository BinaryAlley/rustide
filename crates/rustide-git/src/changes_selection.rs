//! The rows that the Git Changes window has selected in its sections, for commands that act on the selected row (GITCHANGES-090).

use crate::{ChangeSection, RepositoryPath};

/// The place in the repository that a selected row of the Git Changes window stands for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum SelectedPath {
    /// The repository's top folder, which stands for all its files.
    Repository,
    /// A file or a folder in the repository.
    At(RepositoryPath),
}

impl SelectedPath {
    /// Returns the path in the repository that the row stands for, or `None` for the repository's top folder.
    pub(crate) const fn place(&self) -> Option<&RepositoryPath> {
        match self {
            Self::Repository => None,
            Self::At(path) => Some(path),
        }
    }
}

/// The paths of the selected rows of the sections that staging and unstaging act on (GITCHANGES-090).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct SelectedRows {
    /// The selected row of the section Changes.
    pub(crate) changes: Option<SelectedPath>,
    /// The selected row of the section Staged Changes.
    pub(crate) staged: Option<SelectedPath>,
    /// The selected row of the section Unmerged Changes.
    pub(crate) unmerged: Option<SelectedPath>,
    /// The section whose tree had the focus last, whose selected row commands without a path act on when their own section has none.
    pub(crate) last_focused: Option<ChangeSection>,
}
